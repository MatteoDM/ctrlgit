//! Actions on one local branch, shared by the graph's branch labels and the sidebar's branch rows:
//! the right-click menu, dragging a branch onto another one, and the menu that opens where it is
//! dropped. Only actions that can do something are offered, judged from the loaded history.

use crate::icons::*;
use crate::theme::*;
use ctrlgit_core::types::{Branch, Filter, HeldBy, RepoState, Row, Scope, Upstream};
use egui::{CornerRadius, Pos2, Response, Stroke, Ui, pos2, vec2};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// What is carried while a branch label or sidebar row is dragged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchDragPayload {
    pub name: String,
    pub remote: bool,
    /// A section dropped on, not a branch: the LOCAL header (`remote` false) or a remote's row
    /// (`remote` true, `name` the remote). A branch named `LOCAL` or like a remote is a branch.
    pub section: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BranchAction {
    Checkout(String),
    Pull,
    Push,
    ForcePushPrompt(String),
    /// Merge the branch into the checked-out one.
    MergeIntoCurrent(String),
    /// Fast-forward the checked-out branch to the branch.
    FastForwardCurrent(String),
    /// Fast-forward local branch `name` to its upstream, checked out or not
    /// ([`behind_their_upstream`]).
    FastForwardToUpstream(String),
    /// Rebase the checked-out branch onto the branch.
    RebaseCurrentOnto(String),
    /// Rebase the checked-out branch onto the branch in the interactive rebase editor.
    InteractiveRebaseCurrentOnto(String),
    CreateBranchPrompt(String),
    CreateTagPrompt(String),
    /// Add a worktree checking out the branch, or a new branch from it.
    CreateWorktreePrompt(String),
    Solo(String),
    /// Solo remote branch `origin/feat` and the local branches tracking it.
    SoloRemote(String),
    /// Ask to reset the local branch tracking this remote branch to it ("Reset Local to Here").
    ResetLocalToRemote(String),
    /// Leave solo mode and show every branch again.
    ExitSolo,
    /// Show the graph from the commit the branch is at down (`app/graph_jump.rs`).
    ShowGraphFrom(String),
    /// Toggle muting/hiding this branch from graph visualization.
    ToggleMute(String),
    RenamePrompt(String),
    CopyName(String),
    ExportArchive(String),
    /// Show what changed from `base` to `head` in the Compare tab.
    Compare {
        base: String,
        head: String,
    },
    /// Open a pull request of the branch on its service, into a branch picked next.
    CreatePullRequest(String),
    /// Compare two versions of a branch commit by commit (`git range-diff`).
    RangeDiff {
        old: String,
        new: String,
    },
    Delete(String),
    ForceDeletePrompt(String),
    /// Pick the remote branch the local branch tracks (`git branch --set-upstream-to`).
    SetUpstreamPrompt(String),
    /// Stop the local branch tracking its upstream (`git branch --unset-upstream`).
    UnsetUpstream(String),
    /// Show what merging the branch into the checked-out one, or rebasing onto it, would
    /// leave in conflict (`git merge-tree --write-tree`), then offer to run either.
    PreviewConflicts(String),
    /// `source` was dropped on branch `target` (or on a section, the LOCAL header or a remote's
    /// row: `target.section`): open the drop menu there.
    Dropped {
        source: BranchDragPayload,
        target: BranchDragPayload,
    },
}

/// An action offered by the drop menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropAction {
    FastForward {
        branch: String,
        to: String,
    },
    Merge {
        source: String,
        into: String,
    },
    Rebase {
        branch: String,
        onto: String,
    },
    /// `git rebase -i <onto>` with `branch` checked out, planned in the rebase editor.
    InteractiveRebase {
        branch: String,
        onto: String,
    },
    Push {
        local: String,
        remote: String,
        remote_branch: String,
        set_upstream: bool,
        force: bool,
    },
    Compare {
        base: String,
        head: String,
    },
    CheckoutRemote {
        remote_branch: String,
        local_name: String,
    },
    CreatePullRequest {
        head: String,
        base: String,
    },
}

impl DropAction {
    pub fn label(&self) -> String {
        match self {
            DropAction::FastForward { branch, to } => {
                format!("\u{E6A6} Fast-forward '{branch}' to '{to}'")
            }
            DropAction::Merge { source, into } => {
                format!("\u{E280} Merge '{source}' into '{into}'")
            }
            DropAction::Rebase { branch, onto } => {
                format!("\u{E026} Rebase '{branch}' onto '{onto}'")
            }
            DropAction::InteractiveRebase { branch, onto } => {
                format!("\u{E026} Interactive Rebase '{branch}' onto '{onto}'…")
            }
            DropAction::Push {
                local,
                remote,
                remote_branch,
                set_upstream,
                force,
            } => {
                let target = format!("{remote}/{remote_branch}");
                if *force {
                    format!("\u{E4E0} {}", crate::labels::force_push_to(local, &target)) // warning_item where the drop menu draws it
                } else if *set_upstream {
                    format!("\u{E2E2} Push '{local}' and set upstream to '{target}'")
                } else {
                    format!("\u{E4C0} Push '{local}' to '{target}'")
                }
            }
            DropAction::Compare { base, head } => {
                format!("\u{E30C} Compare '{head}' with '{base}'")
            }
            DropAction::CheckoutRemote {
                remote_branch,
                local_name,
            } => {
                format!(
                    "\u{E182} {}",
                    crate::labels::check_out_as(remote_branch, local_name)
                )
            }
            DropAction::CreatePullRequest { head, base } => {
                format!("\u{E288} Create Pull Request ('{head}' → '{base}')…")
            }
        }
    }

    /// The branch the action checks out, if it is not the current one.
    pub fn checks_out<'a>(&'a self, current: Option<&str>) -> Option<&'a str> {
        let branch = match self {
            DropAction::FastForward { .. } => return None,
            DropAction::Merge { into, .. } => into,
            DropAction::Rebase { branch, .. } => branch,
            DropAction::InteractiveRebase { branch, .. } => branch,
            DropAction::Push { .. } => return None,
            DropAction::Compare { .. } => return None,
            DropAction::CheckoutRemote { .. } => return None,
            DropAction::CreatePullRequest { .. } => return None,
        };
        (current != Some(branch.as_str())).then_some(branch.as_str())
    }
}

/// The drop menu, open at `pos` until an action is chosen or it is dismissed.
#[derive(Clone, Debug)]
pub struct BranchDropMenu {
    /// The repository it was opened in, the only one its actions run on.
    pub root: String,
    pub source: String,
    pub target: String,
    pub current: Option<String>,
    pub pos: Pos2,
    pub actions: Vec<DropAction>,
    /// Why some or all actions are missing.
    pub note: Option<String>,
    /// What it asked git when it opened, on a thread: once answered, the menu is made again
    /// with the answer ([`DropMenuRead`]).
    pub read: Option<DropMenuRead>,
}

/// What a drop menu asks git when it opens, on a thread, never the window's: how the two
/// branches stand when the loaded rows can't tell (a tip past them, a history merged from past
/// them: the residue of I1 of the review of 0.32), and into which of its local branches a merge
/// always makes a commit (`merge.ff=false`, `--no-ff` in `branch.<b>.mergeOptions`).
#[derive(Clone, Debug)]
pub struct DropMenuRead {
    pub source: BranchDragPayload,
    pub target: BranchDragPayload,
    pub answer: std::sync::Arc<std::sync::OnceLock<DropReadAnswer>>,
    /// Stops what still reads when the menu closes: without it each drag left a git process
    /// behind on a history it takes long to walk.
    pub stop: std::sync::Arc<StopRead>,
}

/// Set when the menu that asked is gone ([`DropMenuRead::stop`]), it stops the git process of
/// its read.
#[derive(Debug, Default)]
pub struct StopRead(pub std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for StopRead {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The answer of a [`DropMenuRead`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DropReadAnswer {
    /// The source's tip, the target's, and whether each is in the other's history
    /// (`git merge-base --is-ancestor`); `None` when it was not asked, or git could not say.
    pub histories: Option<(String, String, bool, bool)>,
    /// The local branches a merge into always commits.
    pub merge_commits: Vec<String>,
}

/// The tips of the two branches of a drop when the loaded history can't tell how they stand:
/// to be asked of git ([`DropMenuRead`]). A local branch dropped on a remote's row is asked with
/// the remote branch it stands for there (decision D7). `None` for a header, a branch gone, one
/// commit, or what the rows answer.
pub fn tips_to_ask(
    repo: &RepoState,
    ancestry: &dyn Fn(&str, &str) -> Option<bool>,
    source: &BranchDragPayload,
    target: &BranchDragPayload,
) -> Option<(String, String)> {
    if source.section || (target.section && (source.remote || !target.remote)) {
        return None;
    }
    // A local branch on a remote's row: the remote branch it stands for, if any.
    let on_row = target
        .section
        .then(|| remote_row_drop(repo, source, target).remote_branch)
        .flatten();
    let target = match &on_row {
        Some(remote_branch) => remote_branch,
        None if target.section => return None,
        None => target,
    };
    let (s, t) = (branch_hash(repo, source)?, branch_hash(repo, target)?);
    if s == t {
        return None;
    }
    let (target_behind, source_behind) = (ancestry(t, s), ancestry(s, t));
    let known = target_behind == Some(true)
        || source_behind == Some(true)
        || (target_behind == Some(false) && source_behind == Some(false));
    (!known).then(|| (s.to_string(), t.to_string()))
}

/// The ancestry of a drop with git's answer for its two tips, and `rows` for the rest.
pub fn answered_ancestry<'a>(
    answer: &'a DropReadAnswer,
    rows: &'a dyn Fn(&str, &str) -> Option<bool>,
) -> impl Fn(&str, &str) -> Option<bool> + 'a {
    move |ancestor: &str, descendant: &str| match &answer.histories {
        Some((s, t, s_in_t, _)) if ancestor == s && descendant == t => Some(*s_in_t),
        Some((s, t, _, t_in_s)) if ancestor == t && descendant == s => Some(*t_in_s),
        _ => rows(ancestor, descendant),
    }
}

/// The local branches of a drop that its fast-forwards may move: whether a merge into them
/// always commits is asked with the rest ([`DropMenuRead`]).
pub fn branches_fast_forwarded(menu: &BranchDropMenu) -> Vec<String> {
    let mut branches: Vec<String> = menu
        .actions
        .iter()
        .filter_map(|action| match action {
            DropAction::FastForward { branch, .. } => Some(branch.clone()),
            _ => None,
        })
        .collect();
    branches.dedup();
    branches
}

/// Offers *Merge '<to>' into '<b>'* after each *Fast-forward '<b>' to '<to>'* when a merge into
/// `<b>` always commits (`always`): what `git merge` does there, a merge commit, which the
/// fast-forward does not give (the roadmap's *Il trascinamento con `merge.ff=false`*). Not while
/// an operation is in progress (git refuses a merge then).
pub fn offer_merge_commits(menu: &mut BranchDropMenu, repo: &RepoState, always: &[String]) {
    if repo.operation.is_some() || always.is_empty() {
        return;
    }
    let mut at = 0;
    while at < menu.actions.len() {
        if let DropAction::FastForward { branch, to } = &menu.actions[at]
            && always.contains(branch)
        {
            let merge = DropAction::Merge {
                source: to.clone(),
                into: branch.clone(),
            };
            if !menu.actions.contains(&merge) {
                menu.actions.insert(at + 1, merge);
                at += 1;
            }
        }
        at += 1;
    }
}

pub enum DropMenuOutcome {
    Open,
    Close,
    Run(DropAction),
}

/// Whether `ancestor` is reachable from `descendant` through the loaded commits. `None` when the
/// walk reaches a commit outside the loaded history, so the answer is unknown.
pub fn is_ancestor(repo: &RepoState, ancestor: &str, descendant: &str) -> Option<bool> {
    if ancestor == descendant {
        return Some(true);
    }
    let parents: HashMap<&str, &[String]> = repo
        .rows
        .iter()
        .map(|row| (row.hash.as_str(), row.parents.as_slice()))
        .collect();
    let mut seen = HashSet::new();
    let mut stack = vec![descendant];
    let mut complete = true;
    while let Some(hash) = stack.pop() {
        if !seen.insert(hash) {
            continue;
        }
        let Some(row_parents) = parents.get(hash) else {
            complete = false;
            continue;
        };
        for parent in row_parents.iter() {
            if parent == ancestor {
                return Some(true);
            }
            stack.push(parent.as_str());
        }
    }
    complete.then_some(false)
}

/// [`is_ancestor`]'s walk over rows looked up through an index (each commit's row, as
/// [`crate::graph::full_layout::FullLayout::index_of`] makes it, or the graph's own), kept
/// when it cannot answer yet so that it goes on over the rows appended later instead of
/// walking them all again: the same answer as [`is_ancestor`] over all the rows, at each page.
///
/// It can go on because the rows are only appended to: a walk that left the rows at some
/// commits explored everything else it reaches, and walking over more rows reaches those
/// commits and what is past them, nothing more. The refresh's thread walks a history read
/// again with the index it builds anyway, beside laying it out (26 MB less at once on 285 000
/// kernel rows than a map of its own); the details panel goes on with the graph's index.
#[derive(Debug, Clone, PartialEq)]
pub struct AncestryWalk {
    ancestor: String,
    descendant: String,
    /// The rows walked, by row: their number is how many rows the walk has seen.
    seen: Vec<bool>,
    /// The commits the walk reached that the rows walked do not hold: where it goes on.
    missing: Vec<String>,
    answer: Option<bool>,
}

impl AncestryWalk {
    /// Whether `ancestor` is reachable from `descendant` through `rows`, `find` giving a
    /// commit's row (checked against the row's hash).
    pub fn new(
        rows: &[Arc<Row>],
        ancestor: &str,
        descendant: &str,
        find: impl Fn(&str) -> Option<usize>,
    ) -> Self {
        let mut walk = Self {
            ancestor: ancestor.to_string(),
            descendant: descendant.to_string(),
            seen: Vec::new(),
            missing: vec![descendant.to_string()],
            answer: None,
        };
        if ancestor == descendant {
            walk.finish(true);
        } else {
            walk.go_on(rows, find);
        }
        walk
    }

    /// [`Self::new`] looking rows up through a map of them built for this walk.
    pub fn over(rows: &[Arc<Row>], ancestor: &str, descendant: &str) -> Self {
        let index = index_of(rows);
        Self::new(rows, ancestor, descendant, |hash| index.get(hash).copied())
    }

    /// `None` until the rows walked tell: some commits reached are past them.
    pub fn answer(&self) -> Option<bool> {
        self.answer
    }

    /// How many rows the walk has gone over.
    pub fn rows_walked(&self) -> usize {
        self.seen.len()
    }

    pub fn is_for(&self, ancestor: &str, descendant: &str) -> bool {
        self.ancestor == ancestor && self.descendant == descendant
    }

    /// The commits the walk reached that the rows walked do not hold, sorted, while it has no
    /// answer: those [`not_ancestor_past`] compares.
    pub fn past(&self) -> &[String] {
        &self.missing
    }

    /// Goes on over `rows`, the rows walked with others appended, from the commits it could
    /// not find. Only the rows it had not reached are walked.
    pub fn go_on(&mut self, rows: &[Arc<Row>], find: impl Fn(&str) -> Option<usize>) {
        if self.answer.is_some() {
            return;
        }
        self.seen.resize(rows.len(), false);
        let from = std::mem::take(&mut self.missing);
        let mut stack: Vec<&str> = from.iter().map(String::as_str).collect();
        let mut missing: Vec<&str> = Vec::new();
        while let Some(hash) = stack.pop() {
            let Some(i) = find(hash).filter(|&i| rows.get(i).is_some_and(|row| row.hash == hash))
            else {
                missing.push(hash);
                continue;
            };
            if std::mem::replace(&mut self.seen[i], true) {
                continue;
            }
            for parent in rows[i].parents.iter() {
                if *parent == self.ancestor {
                    self.finish(true);
                    return;
                }
                stack.push(parent.as_str());
            }
        }
        if missing.is_empty() {
            self.finish(false);
        } else {
            missing.sort_unstable();
            missing.dedup();
            self.missing = missing.into_iter().map(str::to_string).collect();
        }
    }

    /// The answer known: what was kept to go on is freed.
    fn finish(&mut self, answer: bool) {
        self.answer = Some(answer);
        self.seen = Vec::new();
        self.missing = Vec::new();
    }
}

/// The rows in a commit's history (HEAD's), as [`is_ancestor`]'s walk from it reaches them:
/// walked once, and gone on over the rows appended like an [`AncestryWalk`], so that whether
/// any commit is in that history is a lookup ([`Self::is_ancestor`]) instead of a walk of the
/// rows. The details panel asks it of each commit selected: 55-60 ms a commit 240 000 rows
/// deep in the Linux kernel when each was walked. A row's flag: 300 KB on 300 000 rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Reachable {
    from: String,
    /// The rows walked, by row, set for those reached: their number is how many rows the walk
    /// has seen.
    reached: Vec<bool>,
    /// The commits reached that the rows walked do not hold, sorted: where the walk goes on.
    missing: Vec<String>,
}

impl Reachable {
    /// The rows of `rows` reachable from `from`, `find` giving a commit's row (checked against
    /// the row's hash).
    pub fn new(rows: &[Arc<Row>], from: &str, find: impl Fn(&str) -> Option<usize>) -> Self {
        let mut reachable = Self {
            from: from.to_string(),
            reached: Vec::new(),
            missing: vec![from.to_string()],
        };
        reachable.go_on(rows, find);
        reachable
    }

    /// [`Self::new`] looking rows up through a map of them built for this walk.
    pub fn over(rows: &[Arc<Row>], from: &str) -> Self {
        let index = index_of(rows);
        Self::new(rows, from, |hash| index.get(hash).copied())
    }

    pub fn is_from(&self, from: &str) -> bool {
        self.from == from
    }

    /// The commits reached that the rows walked do not hold, sorted.
    pub fn past(&self) -> &[String] {
        &self.missing
    }

    /// How many rows the walk has gone over.
    pub fn rows_walked(&self) -> usize {
        self.reached.len()
    }

    /// Goes on over `rows`, the rows walked with others appended, from the commits it could
    /// not find: what is past them. Only the rows it had not reached are walked.
    pub fn go_on(&mut self, rows: &[Arc<Row>], find: impl Fn(&str) -> Option<usize>) {
        if self.missing.is_empty() {
            // Every commit reached is in the rows walked: no row appended is reached.
            self.reached.resize(rows.len(), false);
            return;
        }
        self.reached.resize(rows.len(), false);
        let from = std::mem::take(&mut self.missing);
        let mut stack: Vec<&str> = from.iter().map(String::as_str).collect();
        let mut missing: Vec<&str> = Vec::new();
        while let Some(hash) = stack.pop() {
            let Some(i) = find(hash).filter(|&i| rows.get(i).is_some_and(|row| row.hash == hash))
            else {
                missing.push(hash);
                continue;
            };
            if std::mem::replace(&mut self.reached[i], true) {
                continue;
            }
            stack.extend(rows[i].parents.iter().map(String::as_str));
        }
        missing.sort_unstable();
        missing.dedup();
        self.missing = missing.into_iter().map(str::to_string).collect();
    }

    /// [`is_ancestor`]`(ancestor, from)` over `rows`, the rows walked with any others appended,
    /// `find` giving a commit's row as for the walk. `None` when only the rows not walked yet
    /// can tell ([`Self::go_on`] first): a commit reached is in the history of `from`
    /// whatever is appended, one not reached is not only once every commit reached is in the
    /// rows walked.
    pub fn is_ancestor(
        &self,
        rows: &[Arc<Row>],
        ancestor: &str,
        find: impl Fn(&str) -> Option<usize>,
    ) -> Option<Option<bool>> {
        let reached = ancestor == self.from
            || find(ancestor)
                .filter(|&i| rows.get(i).is_some_and(|row| row.hash == ancestor))
                .is_some_and(|i| self.reached.get(i) == Some(&true))
            || self
                .missing
                .binary_search_by(|hash| hash.as_str().cmp(ancestor))
                .is_ok();
        if reached {
            Some(Some(true))
        } else if self.missing.is_empty() {
            // Nothing reached is past the rows walked, nor past any row appended to them.
            Some(Some(false))
        } else {
            (self.reached.len() == rows.len()).then_some(None)
        }
    }
}

/// Whether the rows prove that `ancestor` is not in the history of a commit whose walk over them
/// did not meet it and reached `past_of_descendant` past them (sorted), `past_of_ancestor`
/// being the commits past the rows that the walk from `ancestor` reaches (sorted): it is not
/// when every commit past the rows the first walk reaches, the second reaches too. A path from
/// the descendant to `ancestor` would leave the rows at one of those commits, which is in the
/// history of `ancestor`: `ancestor` would be in its own history. A history loaded in part
/// cannot reach the roots, so the walk alone never says "no" there: two branches that diverged
/// in the first rows were "not known" (the review of 0.32, I1).
pub fn not_ancestor_past(
    ancestor: &str,
    past_of_descendant: &[String],
    past_of_ancestor: &[String],
) -> bool {
    past_of_descendant
        .binary_search_by(|hash| hash.as_str().cmp(ancestor))
        .is_err()
        && past_of_descendant
            .iter()
            .all(|hash| past_of_ancestor.binary_search(hash).is_ok())
}

/// Whether each row's parents are its parents, the edges [`not_ancestor_past`] needs: not in
/// a history filtered by path, read with `--parents`, where git gives the nearest commits shown
/// and its simplification drops the side of a merge that took nothing of it for the path (a
/// commit merged with `-s ours` is then reached by no row of the branch that merged it). The
/// other filters, `--first-parent` included, list the parents themselves.
pub fn rows_hold_the_parents(repo: &RepoState) -> bool {
    !matches!(repo.filter, Some(Filter::Path { .. }))
}

/// What the loaded rows tell of whether `ancestor` is in `descendant`'s history: [`is_ancestor`]'s
/// walk and, where it reaches commits past the rows, "no" when [`not_ancestor_past`] proves it
/// ([`rows_hold_the_parents`]: not over a history filtered by path). `None` when they can't
/// tell: a commit not in the rows, or one of the two having reached through the rows a commit
/// past them that the other does not (their base past the rows, or a history merged into one
/// of them that forked there).
pub fn rows_tell(repo: &RepoState, ancestor: &str, descendant: &str) -> Option<bool> {
    let index = index_of(&repo.rows);
    let find = |hash: &str| index.get(hash).copied();
    let walk = AncestryWalk::new(&repo.rows, ancestor, descendant, find);
    if !rows_hold_the_parents(repo) {
        return walk.answer();
    }
    walk.answer().or_else(|| {
        let from_ancestor = Reachable::new(&repo.rows, ancestor, find);
        not_ancestor_past(ancestor, walk.past(), from_ancestor.past()).then_some(false)
    })
}

/// [`rows_tell`]'s answers over the rows the graph holds, kept beside its map of them
/// (`GraphCanvasState::is_ancestor`, which asks only while that map is the rows'): the menus
/// that ask them are drawn every frame they are open, some once per branch, and the details
/// panel asks it of each commit selected, while a walk with a map of the rows built for it
/// takes 55-155 ms on 120 000-300 000 kernel rows. Whether a commit is in HEAD's history is a
/// lookup in the rows reachable from HEAD ([`Reachable`]: found by the refresh's thread beside
/// the layout, or here once, and gone on over the pages appended); any other pair is walked
/// with the graph's map once for the rows held, at most [`Self::MAX_ANSWERS`] answers kept.
/// Where the walk reaches commits past the rows, the commits past them that the ancestor's walk
/// reaches are found once per commit for the rows held ([`Self::MAX_PASTS`] kept), and compared
/// ([`not_ancestor_past`]).
#[derive(Debug, Default)]
pub struct Ancestry {
    head: RefCell<Option<Reachable>>,
    /// By descendant, then ancestor.
    answers: RefCell<HashMap<String, HashMap<String, Option<bool>>>>,
    kept: Cell<usize>,
    /// By commit, the commits past the rows its walk reaches, sorted.
    pasts: RefCell<HashMap<String, Vec<String>>>,
    /// How many walks started from scratch over the rows on this thread (not counting a
    /// [`Reachable`] going on over rows appended, nor the walks of [`Self::pasts`]): what the
    /// tests watch.
    walks: Cell<usize>,
    /// How many walks found what a commit reaches past the rows ([`Self::pasts`]).
    past_walks: Cell<usize>,
}

impl Ancestry {
    pub const MAX_ANSWERS: usize = 10_000;
    /// What the walks of this many commits reach past the rows: a few hundred commits each at
    /// most (the lanes open where the rows end: 500-700 in the Linux kernel).
    pub const MAX_PASTS: usize = 256;

    /// For rows read again, `head` being the rows reachable from their HEAD when the
    /// refresh's thread found them.
    pub fn new(head: Option<Reachable>, walks: usize) -> Self {
        Self {
            head: RefCell::new(head),
            walks: Cell::new(walks),
            ..Self::default()
        }
    }

    /// Rows were appended to the ones answered for: an answer may change (one that the rows
    /// could not tell), the rows reachable from HEAD go on over them when next asked.
    pub fn rows_appended(&mut self) {
        self.answers.get_mut().clear();
        self.kept.set(0);
        self.pasts.get_mut().clear();
    }

    pub fn walks(&self) -> usize {
        self.walks.get()
    }

    pub fn past_walks(&self) -> usize {
        self.past_walks.get()
    }

    /// [`rows_tell`] itself, with a map of the rows built for it, counted with the walks: for
    /// rows the graph has no map of yet.
    pub fn walk_over(&self, repo: &RepoState, ancestor: &str, descendant: &str) -> Option<bool> {
        if ancestor != descendant {
            self.walks.set(self.walks.get() + 1);
        }
        rows_tell(repo, ancestor, descendant)
    }

    /// [`rows_tell`] over `repo`'s rows, `index` holding each of their row: the proof past the
    /// rows only where they hold the parents ([`rows_hold_the_parents`]).
    pub fn is_ancestor_in(
        &self,
        repo: &RepoState,
        index: &HashMap<String, usize>,
        ancestor: &str,
        descendant: &str,
    ) -> Option<bool> {
        self.answer(
            &repo.rows,
            repo.head.as_deref(),
            index,
            ancestor,
            descendant,
            rows_hold_the_parents(repo),
        )
    }

    /// [`rows_tell`] over `rows` that hold the parents, `index` holding each of their row,
    /// `head` their HEAD.
    pub fn is_ancestor(
        &self,
        rows: &[Arc<Row>],
        head: Option<&str>,
        index: &HashMap<String, usize>,
        ancestor: &str,
        descendant: &str,
    ) -> Option<bool> {
        self.answer(rows, head, index, ancestor, descendant, true)
    }

    /// [`Self::is_ancestor`], proving "no" past the rows only with `prove`.
    fn answer(
        &self,
        rows: &[Arc<Row>],
        head: Option<&str>,
        index: &HashMap<String, usize>,
        ancestor: &str,
        descendant: &str,
        prove: bool,
    ) -> Option<bool> {
        if ancestor == descendant {
            return Some(true);
        }
        let find = |hash: &str| index.get(hash).copied();
        // What HEAD's walk reaches past the rows, when it does not tell.
        let mut past_of_head: Option<Vec<String>> = None;
        if head == Some(descendant) {
            let mut kept = self.head.borrow_mut();
            let reachable = match kept
                .as_mut()
                .filter(|r| r.is_from(descendant) && r.rows_walked() <= rows.len())
            {
                Some(reachable) => reachable,
                None => {
                    self.walks.set(self.walks.get() + 1);
                    kept.insert(Reachable::new(rows, descendant, find))
                }
            };
            if reachable.rows_walked() < rows.len() {
                reachable.go_on(rows, find);
            }
            match reachable.is_ancestor(rows, ancestor, find) {
                Some(Some(answer)) => return Some(answer),
                Some(None) => past_of_head = Some(reachable.past().to_vec()),
                None => {}
            }
        }
        if let Some(answer) = self
            .answers
            .borrow()
            .get(descendant)
            .and_then(|answers| answers.get(ancestor))
        {
            return *answer;
        }
        let answer = match past_of_head {
            Some(_) if !prove => None,
            Some(past) => self.proven_not(rows, find, ancestor, descendant, &past),
            None => {
                self.walks.set(self.walks.get() + 1);
                let walk = AncestryWalk::new(rows, ancestor, descendant, find);
                match walk.answer() {
                    Some(answer) => Some(answer),
                    None if !prove => None,
                    None => {
                        self.keep_past(descendant, walk.past().to_vec());
                        self.proven_not(rows, find, ancestor, descendant, walk.past())
                    }
                }
            }
        };
        self.keep_answer(ancestor, descendant, answer);
        answer
    }

    fn keep_answer(&self, ancestor: &str, descendant: &str, answer: Option<bool>) {
        let mut answers = self.answers.borrow_mut();
        if self.kept.get() >= Self::MAX_ANSWERS {
            answers.clear();
            self.kept.set(0);
        }
        answers
            .entry(descendant.to_string())
            .or_default()
            .insert(ancestor.to_string(), answer);
        self.kept.set(self.kept.get() + 1);
    }

    fn keep_past(&self, commit: &str, past: Vec<String>) {
        let mut pasts = self.pasts.borrow_mut();
        if pasts.len() >= Self::MAX_PASTS && !pasts.contains_key(commit) {
            pasts.clear();
        }
        pasts.insert(commit.to_string(), past);
    }

    /// `Some(false)` when [`not_ancestor_past`] proves that `ancestor` is not in the history
    /// of `descendant`, whose walk did not meet it and reached `past_of_descendant` past the
    /// rows; `None` when it can't. What `ancestor` reaches past the rows is walked once for the
    /// rows held (HEAD's is the rows reachable from it, already walked); that walk also answers
    /// whether `descendant` is in the history of `ancestor`, which a drop asks next, kept.
    fn proven_not(
        &self,
        rows: &[Arc<Row>],
        find: impl Fn(&str) -> Option<usize> + Copy,
        ancestor: &str,
        descendant: &str,
        past_of_descendant: &[String],
    ) -> Option<bool> {
        if !self.pasts.borrow().contains_key(ancestor) {
            let head = self.head.borrow();
            let past = match head
                .as_ref()
                .filter(|r| r.is_from(ancestor) && r.rows_walked() == rows.len())
            {
                Some(reachable) => reachable.past().to_vec(),
                None => {
                    self.past_walks.set(self.past_walks.get() + 1);
                    let reachable = Reachable::new(rows, ancestor, find);
                    let reverse = match reachable.is_ancestor(rows, descendant, find) {
                        Some(Some(answer)) => Some(answer),
                        _ => not_ancestor_past(descendant, reachable.past(), past_of_descendant)
                            .then_some(false),
                    };
                    self.keep_answer(descendant, ancestor, reverse);
                    reachable.past().to_vec()
                }
            };
            drop(head);
            self.keep_past(ancestor, past);
        }
        let pasts = self.pasts.borrow();
        let past_of_ancestor = pasts.get(ancestor).map_or(&[][..], Vec::as_slice);
        not_ancestor_past(ancestor, past_of_descendant, past_of_ancestor).then_some(false)
    }
}

/// Each of `rows`' row by hash, for a walk that has no index of the rows at hand.
fn index_of(rows: &[Arc<Row>]) -> HashMap<&str, usize> {
    rows.iter()
        .enumerate()
        .map(|(i, row)| (row.hash.as_str(), i))
        .collect()
}

/// The local branch that tracks remote branch `remote_name` (`origin/feat`) and points elsewhere:
/// the one "Reset Local to Here" moves.
pub fn local_to_reset<'a>(repo: &'a RepoState, remote_name: &str) -> Option<&'a Branch> {
    let remote = repo
        .remote_branches
        .iter()
        .find(|rb| rb.name == remote_name)?;
    let name = ctrlgit_core::ops::local_name_of_remote_branch(remote_name);
    repo.branches.iter().find(|b| {
        b.name == name
            && b.hash != remote.hash
            && b.upstream
                .as_ref()
                .is_some_and(|u| u.name == remote_name && !u.gone)
    })
}

/// Whether a remote of the repository is on a service where a pull request opens in the
/// browser (GitHub, GitLab, Bitbucket, Azure DevOps, and the servers of the accounts of Settings).
fn pull_requests_slot() -> egui::Id {
    egui::Id::unique("ctrlgit_pull_requests_on")
}

/// Says the menus whether pull requests are on in Settings, for this frame.
pub fn publish_pull_requests(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(pull_requests_slot(), on));
}

/// Whether pull requests are on, as the app published it (on when it didn't).
pub fn pull_requests_on(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(pull_requests_slot()))
        .unwrap_or(true)
}

pub fn has_forge_remote(repo: &RepoState) -> bool {
    repo.remote_details.iter().any(|remote| {
        [&remote.fetch_url, &remote.push_url]
            .into_iter()
            .flatten()
            .any(|url| ctrlgit_core::forge::parse_forge_url(url).is_some())
    })
}

/// Why nothing can be checked out in `repo` now, for the menus and the dialogs that offer it: a
/// merge, a rebase or another operation is stopped (never a bisect), and git would forget it or
/// go on with it on the branch checked out (`ops::refuse_checkout_during_operation`).
pub fn checkout_off(repo: &RepoState) -> Option<String> {
    operation_called(repo).map(ctrlgit_core::ops::no_checkout_during)
}

/// Why `then` ("stash", "pull", "merge") does not run in `repo` now: an operation is stopped, and
/// git would forget it, or start another one over it (`ops::not_during`). Never a bisect.
pub fn off_during_an_operation(repo: &RepoState, then: &str) -> Option<String> {
    operation_called(repo).map(|kind| ctrlgit_core::ops::not_during(kind, then))
}

/// [`off_during_an_operation`] for a stash, which runs between two commits of a series of
/// cherry-picks or reverts: git says to stash the changes that stop the next one; and at a stop of a
/// rebase whose commit is in the branch.
pub fn stash_off(repo: &RepoState) -> Option<String> {
    let between = |detail: &ctrlgit_core::types::OperationDetail| detail.between_two_picks;
    off_but_at_an_applied_step(repo, "stash")
        .filter(|_| !repo.operation_detail.as_ref().is_some_and(between))
}

/// [`off_during_an_operation`] for a reset and a commit for another one, which run at a stop of a
/// rebase whose commit is in the branch: there a commit is split.
pub fn off_but_at_an_applied_step(repo: &RepoState, then: &str) -> Option<String> {
    let applied = repo
        .operation_detail
        .as_ref()
        .is_some_and(|detail| detail.step_applied);
    off_during_an_operation(repo, then).filter(|_| !applied)
}

/// Why the bisect in `repo` takes no answer and does not end now: a merge, a rebase or another
/// operation begun during it is stopped (`bisect::step_off`).
pub fn bisect_off(repo: &RepoState) -> Option<String> {
    let beside = |detail: &ctrlgit_core::types::OperationDetail| detail.leaves_the_bisect_on;
    operation_called(repo)
        .filter(|_| !repo.operation_detail.as_ref().is_some_and(beside))
        .map(ctrlgit_core::bisect::no_step_during)
}

/// The operation stopped in `repo` as a message calls it: a cherry-pick of the graph, which git
/// sees as a rebase, is a cherry-pick (`ops::stopped_operation`).
pub fn operation_called(repo: &RepoState) -> Option<&str> {
    let kind = repo.operation.as_deref()?;
    let picking = |detail: &ctrlgit_core::types::OperationDetail| detail.picking;
    if kind == "rebase" && repo.operation_detail.as_ref().is_some_and(picking) {
        return Some("cherry-pick");
    }
    Some(kind)
}

/// The menu of remote branch `name` at commit `hash`, shared by its graph label and its sidebar
/// row: checkout, Reset Local to Here, how the checked-out branch can take it in, and the
/// graph's view of it. What is specific to each place (delete, tags) is added by the caller.
pub fn remote_branch_menu(
    ui: &mut Ui,
    repo: &RepoState,
    ancestry: &dyn Fn(&str, &str) -> Option<bool>,
    name: &str,
    hash: &str,
    muted: bool,
) -> Option<BranchAction> {
    let mut action = None;
    let mut item = |ui: &mut Ui, text: egui::WidgetText, hover: &str, chosen: BranchAction| {
        let mut button = ui.button(text);
        if !hover.is_empty() {
            button = button.on_hover_text(hover);
        }
        if button.clicked() {
            action = Some(chosen);
            crate::popup::close(ui);
        }
    };
    let mut preview_action = None;
    // What the actions that run git name it: in full when a local branch or a tag has its name.
    let revision = branch_revision(repo, name, true);
    let local = ctrlgit_core::ops::local_name_of_remote_branch(name);
    let local_exists = repo.branches.iter().any(|b| b.name == local);
    let checkout_label = if local_exists {
        format!("\u{E182} {}", crate::labels::check_out(local))
    } else {
        format!("\u{E182} {}", crate::labels::check_out_as(name, local))
    };
    crate::buttons::ui_or_why(ui, checkout_off(repo).as_deref(), |ui| {
        item(
            ui,
            checkout_label.into(),
            "",
            BranchAction::Checkout(revision.clone()),
        );
    });
    if let Some(branch) = local_to_reset(repo, name) {
        item(
            ui,
            egui::RichText::new(format!("\u{E038} Reset Local '{}' to Here…", branch.name))
                .color(warning())
                .into(),
            "Move the local branch to this remote branch, dropping commits only it has: after a rebase or force push on the remote",
            BranchAction::ResetLocalToRemote(revision.clone()),
        );
    }
    if let (Some(current), Some(head)) = (repo.branch.as_deref(), repo.head.as_deref()) {
        let behind = head != hash && ancestry(head, hash) != Some(false);
        let contained = ancestry(hash, head) == Some(true);
        if behind {
            crate::buttons::ui_or_why(
                ui,
                off_during_an_operation(repo, "fast-forward").as_deref(),
                |ui| {
                    item(
                        ui,
                        format!("\u{E6A6} Fast-forward '{current}' to '{name}'").into(),
                        "git merge --ff-only",
                        BranchAction::FastForwardCurrent(revision.clone()),
                    );
                },
            );
        }
        if !contained {
            crate::buttons::ui_or_why(
                ui,
                off_during_an_operation(repo, "merge").as_deref(),
                |ui| {
                    item(
                        ui,
                        format!("\u{E280} Merge '{name}' into '{current}'").into(),
                        "",
                        BranchAction::MergeIntoCurrent(revision.clone()),
                    );
                },
            );
            if !behind {
                crate::buttons::ui_or_why(
                    ui,
                    off_during_an_operation(repo, "rebase").as_deref(),
                    |ui| {
                        item(
                            ui,
                            format!("\u{E026} Rebase '{current}' onto '{name}'").into(),
                            "",
                            BranchAction::RebaseCurrentOnto(revision.clone()),
                        );
                    },
                );
            }
        }
        // The current branch's commits the remote branch lacks, rewritten onto it: its own
        // since the remote branch too.
        if head != hash && ancestry(head, hash) != Some(true) {
            crate::buttons::ui_or_why(
                ui,
                off_during_an_operation(repo, "rebase").as_deref(),
                |ui| {
                    item(
                        ui,
                        format!("\u{E026} Interactive Rebase '{current}' onto '{name}'…").into(),
                        "git rebase -i",
                        BranchAction::InteractiveRebaseCurrentOnto(revision.clone()),
                    );
                },
            );
        }
        if !contained {
            preview_action = preview_conflicts_item(ui, &revision);
        }
        if head != hash {
            item(
                ui,
                format!("\u{E0A0} Compare '{name}' with '{current}'").into(),
                "",
                BranchAction::Compare {
                    base: branch_revision(repo, current, false),
                    head: revision.clone(),
                },
            );
        }
    }
    ui.separator();
    item(
        ui,
        "\u{E3D4} Create Branch Here…".into(),
        "",
        BranchAction::CreateBranchPrompt(revision.clone()),
    );
    item(
        ui,
        "\u{E478} Create Tag Here…".into(),
        "",
        BranchAction::CreateTagPrompt(revision.clone()),
    );
    item(
        ui,
        "\u{E25E} Create Worktree...".into(),
        "",
        BranchAction::CreateWorktreePrompt(revision.clone()),
    );
    if is_solo_ref(repo, &remote_solo_ref(name)) {
        item(
            ui,
            "\u{E4F6} Show All Branches (exit solo)".into(),
            "",
            BranchAction::ExitSolo,
        );
    } else {
        item(
            ui,
            crate::labels::solo_in_graph(name).into(),
            "",
            BranchAction::SoloRemote(name.to_string()),
        );
    }
    if let Some(tip) = repo
        .remote_branches
        .iter()
        .find(|branch| branch.name == name)
    {
        item(
            ui,
            crate::app::SHOW_GRAPH_FROM_HERE_ITEM.into(),
            "",
            BranchAction::ShowGraphFrom(tip.hash.clone()),
        );
    }
    item(
        ui,
        crate::labels::hide_in_graph("Branch", name, muted).into(),
        "",
        BranchAction::ToggleMute(name.to_string()),
    );
    ui.separator();
    item(
        ui,
        "\u{E1CA} Copy Branch Name".into(),
        "",
        BranchAction::CopyName(name.to_string()),
    );
    action.or(preview_action)
}

/// How an action names branch `name`, a remote branch when `remote`, to git so that it means
/// that branch: its full name when something git takes first has the same name — a local branch
/// for a remote branch (`origin/feat`: git takes the local branch `origin/feat`, with only a
/// warning, "refname 'origin/feat' is ambiguous"), a tag for either — and `name` otherwise, so
/// that hooks, the reflog and merge messages read what they read from git itself. From the loaded
/// state, no git; the stash's `refs/stash`, which git takes before a branch or tag `stash`, is
/// one of them while there is a stash. A local branch's full name is only for reads (Compare):
/// `git checkout refs/heads/b` detaches HEAD, and the actions (`ops::checkout`, `ops::merge`,
/// `ops::named_revision`) take the branch `b` over a tag `b`, and over any `refs/b`, as they run.
pub fn branch_revision(repo: &RepoState, name: &str, remote: bool) -> String {
    let local = || repo.branches.iter().any(|branch| branch.name == name);
    let tag = || repo.tags.iter().any(|tag| tag.name == name) || is_the_stash(repo, name);
    revision_of(name, remote, local, tag)
}

/// How an action names tag `name` to git so that it means the tag: `refs/tags/<name>` when a
/// local branch has its name (`git checkout b` and `git worktree add <path> b` take the branch,
/// and so does `ops::named_revision` for every other action) or the stash does (`refs/stash`
/// comes first for git); `name` otherwise. From the loaded state, no git.
pub fn tag_revision(repo: &RepoState, name: &str) -> String {
    if repo.branches.iter().any(|branch| branch.name == name) || is_the_stash(repo, name) {
        format!("refs/tags/{name}")
    } else {
        name.to_string()
    }
}

/// Whether `name` is `stash` while the repository has one: `refs/stash` is what git reads.
fn is_the_stash(repo: &RepoState, name: &str) -> bool {
    name == "stash" && !repo.stashes.is_empty()
}

/// [`branch_revision`] of many branches, as a list draws them every frame (Compare's picker):
/// the names of the local branches and the tags are gathered once, not walked for each branch.
pub struct BranchRevisions<'a> {
    locals: HashSet<&'a str>,
    tags: HashSet<&'a str>,
    stash: bool,
}

impl<'a> BranchRevisions<'a> {
    pub fn new(repo: &'a RepoState) -> Self {
        Self {
            locals: repo.branches.iter().map(|b| b.name.as_str()).collect(),
            tags: repo.tags.iter().map(|t| t.name.as_str()).collect(),
            stash: !repo.stashes.is_empty(),
        }
    }

    pub fn revision(&self, name: &str, remote: bool) -> String {
        revision_of(
            name,
            remote,
            || self.locals.contains(name),
            || self.tags.contains(name) || (self.stash && name == "stash"),
        )
    }
}

fn revision_of(
    name: &str,
    remote: bool,
    local: impl Fn() -> bool,
    tag: impl Fn() -> bool,
) -> String {
    if remote {
        if local() || tag() {
            return format!("refs/remotes/{name}");
        }
    } else if tag() {
        return format!("refs/heads/{name}");
    }
    name.to_string()
}

/// [`branch_revision`] of the branch `payload` carries.
fn payload_revision(repo: &RepoState, payload: &BranchDragPayload) -> String {
    if payload.remote {
        branch_revision(repo, &payload.name, true)
    } else {
        payload.name.clone()
    }
}

fn branch_hash<'a>(repo: &'a RepoState, payload: &BranchDragPayload) -> Option<&'a str> {
    if payload.remote {
        repo.remote_branches
            .iter()
            .find(|rb| rb.name == payload.name)
            .map(|rb| rb.hash.as_str())
    } else {
        repo.branches
            .iter()
            .find(|b| b.name == payload.name)
            .map(|b| b.hash.as_str())
    }
}

/// What git calls `branch`'s upstream, for a fast-forward to it ([`behind_their_upstream`]):
/// the remote branch, or the local branch of a branch that tracks one here
/// (`branch.<b>.remote = .`, whose upstream is named `main`, not `origin/main`).
pub fn upstream_revision(repo: &RepoState, upstream: &Upstream) -> String {
    BranchRevisions::new(repo).revision(&upstream.name, upstream.remote != ".")
}

/// The local branches a fast-forward brings up to their upstream: behind it with no commit of
/// their own, as the last refresh counted them, the upstream still there. Left out: a branch
/// checked out in another worktree, which git refuses to move from here, and, during an
/// operation, the branch checked out and the branch being rebased (as the drop menu leaves
/// them out). Read from the refresh's state: nothing runs.
pub fn behind_their_upstream(repo: &RepoState) -> impl Iterator<Item = (&Branch, &Upstream)> {
    let rebased = repo
        .operation_detail
        .as_ref()
        .filter(|detail| detail.kind == "rebase")
        .map(|detail| detail.source.as_str());
    repo.branches
        .iter()
        .filter_map(|branch| Some((branch, branch.upstream.as_ref()?)))
        .filter(move |(branch, upstream)| {
            let here = repo.branch.as_deref() == Some(branch.name.as_str());
            !upstream.gone
                && upstream.behind > 0
                && upstream.ahead == 0
                && (here || checked_out_elsewhere(repo, &branch.name).is_none())
                && !(repo.operation.is_some() && (here || rebased == Some(branch.name.as_str())))
                && !moved_by_the_rebase_here(repo, &branch.name)
        })
}

/// The folder of the other worktree where local branch `branch` is checked out, if it is, with
/// what holds it there when that worktree's HEAD is detached: a rebase or a bisect of it, which
/// git counts as checked out there too, or a rebase that moves it at its end (`--update-refs`);
/// `None` for a branch simply checked out. git refuses to move it with a fetch (the
/// fast-forward of a branch not checked out), and but for the last to check it out here, and so
/// to rebase or merge into it ([`HeldBy::refuses_checkout`]). What refuses most is said first.
/// From the loaded state, no git.
pub fn checked_out_elsewhere<'a>(
    repo: &'a RepoState,
    branch: &str,
) -> Option<(&'a str, Option<HeldBy>)> {
    let others = || repo.worktrees.iter().filter(|worktree| !worktree.current);
    let holding = |checkout: bool| {
        others().find_map(|worktree| {
            worktree
                .held_branches
                .iter()
                .find(|held| held.name == branch && held.by.refuses_checkout() == checkout)
                .map(|held| (worktree.path.as_str(), Some(held.by)))
        })
    };
    others()
        .find(|worktree| worktree.branch.as_deref() == Some(branch))
        .map(|worktree| (worktree.path.as_str(), None))
        .or_else(|| holding(true))
        .or_else(|| holding(false))
}

/// Whether a rebase in progress in the worktree shown moves local branch `branch` at its end
/// (`--update-refs`): git refuses to fetch into it meanwhile.
fn moved_by_the_rebase_here(repo: &RepoState, branch: &str) -> bool {
    repo.worktrees
        .iter()
        .filter(|worktree| worktree.current)
        .flat_map(|worktree| &worktree.held_branches)
        .any(|held| held.name == branch && held.by == HeldBy::UpdateRefs)
}

/// Adds `note` to what the drop menu says, after what it already says.
fn add_note(menu: &mut BranchDropMenu, note: String) {
    menu.note = Some(match menu.note.take() {
        Some(earlier) => format!("{earlier}\n{note}"),
        None => note,
    });
}

/// Offers *Rebase 'branch' onto 'onto'*.
fn offer_rebase(menu: &mut BranchDropMenu, branch: &str, onto: &str) {
    menu.actions.push(DropAction::Rebase {
        branch: branch.to_string(),
        onto: onto.to_string(),
    });
}

/// Offers *Interactive Rebase 'branch' onto 'onto'…* when `branch` has commits `onto` lacks
/// (`contained`: whether `branch` is contained in `onto`, from the loaded history; unknown offers
/// it, and the plan says when there is nothing to rebase).
fn offer_interactive_rebase(
    menu: &mut BranchDropMenu,
    branch: &str,
    onto: &str,
    contained: Option<bool>,
) {
    if contained == Some(true) {
        return;
    }
    menu.actions.push(DropAction::InteractiveRebase {
        branch: branch.to_string(),
        onto: onto.to_string(),
    });
}

/// What `action` does to a local branch that git refuses while that branch is checked out in
/// another worktree, as the note says it ("fast-forward it", "merge into it", "rebase it"), and that
/// branch. The fast-forward of the branch checked out here is `git merge --ff-only`; of another
/// one, a fetch into it, which git refuses for a branch checked out elsewhere.
fn changes_branch(action: &DropAction) -> Option<(&str, &'static str)> {
    match action {
        DropAction::FastForward { branch, .. } => Some((branch.as_str(), "fast-forward it")),
        DropAction::Merge { into, .. } => Some((into.as_str(), "merge into it")),
        DropAction::Rebase { branch, .. } | DropAction::InteractiveRebase { branch, .. } => {
            Some((branch.as_str(), "rebase it"))
        }
        DropAction::Push { .. }
        | DropAction::Compare { .. }
        | DropAction::CheckoutRemote { .. }
        | DropAction::CreatePullRequest { .. } => None,
    }
}

/// Leaves out the actions on a branch checked out in another worktree, which git would refuse
/// (to check it out, or to fetch into it), and says why once per branch, with what was left out:
/// *'a' is checked out in the worktree at '…': merge into it or rebase it there.* A branch a
/// rebase or a bisect holds there is said so: *'a' is being rebased in the worktree at '…':
/// finish the rebase there to merge into it or rebase it.*
fn leave_out_branches_checked_out_elsewhere(menu: &mut BranchDropMenu, repo: &RepoState) {
    // (branch, its folder, what holds it, what was left out) in the order the menu offered them.
    type LeftOut = (String, String, Option<HeldBy>, Vec<&'static str>);
    let mut left_out: Vec<LeftOut> = Vec::new();
    menu.actions.retain(|action| {
        let Some((branch, verb)) = changes_branch(action) else {
            return true;
        };
        // A branch checked out here as well (`git worktree add -f`) is changed here.
        if repo.branch.as_deref() == Some(branch) {
            return true;
        }
        let Some((folder, held)) = checked_out_elsewhere(repo, branch) else {
            return true;
        };
        // A branch a rebase there moves at its end is checked out, merged into and rebased
        // here as git does it; only the fetch into it is refused.
        if held.is_some_and(|by| !by.refuses_checkout()) && verb != "fast-forward it" {
            return true;
        }
        match left_out.iter_mut().find(|(name, ..)| *name == branch) {
            Some((.., verbs)) if !verbs.contains(&verb) => verbs.push(verb),
            Some(_) => {}
            None => left_out.push((branch.to_string(), folder.to_string(), held, vec![verb])),
        }
        false
    });
    for (branch, folder, held, mut verbs) in left_out {
        let order = |verb: &&str| {
            ["fast-forward it", "merge into it", "rebase it"]
                .iter()
                .position(|known| known == verb)
        };
        verbs.sort_by_key(order);
        let said = match verbs.split_last() {
            Some((last, [])) => last.to_string(),
            Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
            None => continue,
        };
        let note = match held {
            None => {
                format!("'{branch}' is checked out in the worktree at '{folder}': {said} there.")
            }
            Some(by) => format!(
                "'{branch}' is {} in the worktree at '{folder}': finish the {} there to {said}.",
                by.being(),
                by.operation()
            ),
        };
        add_note(menu, note);
    }
}

/// The actions that make sense after dropping `source` on branch or target `target`. An action
/// on a branch checked out in another worktree is left out, and the menu says why.
pub fn drop_menu_for(
    repo: &RepoState,
    ancestry: &dyn Fn(&str, &str) -> Option<bool>,
    source: &BranchDragPayload,
    target: &BranchDragPayload,
    pos: Pos2,
) -> BranchDropMenu {
    let mut menu = drop_menu_offers(repo, ancestry, source, target, pos);
    leave_out_branches_checked_out_elsewhere(&mut menu, repo);
    leave_out_during_an_operation(&mut menu, repo);
    menu
}

/// With a merge, rebase, cherry-pick or revert in progress here, what checks out, merges or
/// rebases is left out (git refuses it until the operation ends), with the fast-forward of the
/// branch checked out (a merge) or of the branch being rebased (its tip would be replaced when the
/// rebase ends), and the note says why (minor 19 of the review of 0.32). A push, a comparison, a
/// pull request and the fast-forward of another branch stay.
fn leave_out_during_an_operation(menu: &mut BranchDropMenu, repo: &RepoState) {
    let Some(kind) = operation_called(repo) else {
        return;
    };
    let rebased = repo
        .operation_detail
        .as_ref()
        .filter(|detail| detail.kind == "rebase")
        .map(|detail| detail.source.as_str());
    let offered = menu.actions.len();
    menu.actions.retain(|action| match action {
        DropAction::Merge { .. }
        | DropAction::Rebase { .. }
        | DropAction::InteractiveRebase { .. }
        | DropAction::CheckoutRemote { .. } => false,
        DropAction::FastForward { branch, .. } => {
            repo.branch.as_deref() != Some(branch.as_str())
                && rebased != Some(branch.as_str())
                && !moved_by_the_rebase_here(repo, branch)
        }
        _ => true,
    });
    if menu.actions.len() < offered {
        add_note(
            menu,
            format!(
                "{} is in progress: finish or abort it first to merge, rebase or check out.",
                ctrlgit_core::ops::an_operation(kind)
            ),
        );
    }
}

/// What a local branch dropped on a remote's row stands for there ([`drop_menu_offers`]).
pub(crate) struct RemoteRowDrop<'a> {
    /// Whether the branch tracks a branch of that remote.
    pub tracked: bool,
    /// The name of the branch there: the one it tracks, else its own.
    pub name_there: &'a str,
    /// That remote branch, when the remote has it.
    pub remote_branch: Option<BranchDragPayload>,
}

/// [`RemoteRowDrop`] of local branch `source` dropped on the row of remote `target`.
pub(crate) fn remote_row_drop<'a>(
    repo: &'a RepoState,
    source: &'a BranchDragPayload,
    target: &BranchDragPayload,
) -> RemoteRowDrop<'a> {
    let tracked = repo
        .branches
        .iter()
        .find(|b| b.name == source.name)
        .and_then(|b| b.upstream.as_ref())
        .filter(|upstream| upstream.remote == target.name);
    let name_there = tracked.map_or(source.name.as_str(), |upstream| upstream.branch.as_str());
    let on_remote = format!("{}/{}", target.name, name_there);
    let remote_branch = repo
        .remote_branches
        .iter()
        .any(|rb| rb.name == on_remote)
        .then_some(BranchDragPayload {
            name: on_remote,
            remote: true,
            section: false,
        });
    RemoteRowDrop {
        tracked: tracked.is_some(),
        name_there,
        remote_branch,
    }
}

/// [`drop_menu_for`] before the actions on a branch checked out elsewhere are left out.
fn drop_menu_offers(
    repo: &RepoState,
    ancestry: &dyn Fn(&str, &str) -> Option<bool>,
    source: &BranchDragPayload,
    target: &BranchDragPayload,
    pos: Pos2,
) -> BranchDropMenu {
    let mut menu = BranchDropMenu {
        root: repo.root.clone(),
        source: source.name.clone(),
        target: target.name.clone(),
        current: repo.branch.clone(),
        pos,
        actions: Vec::new(),
        note: None,
        read: None,
    };

    // A remote branch dropped on the LOCAL header: a local branch tracking it.
    if target.section && !target.remote {
        if source.remote {
            menu.actions.push(DropAction::CheckoutRemote {
                remote_branch: branch_revision(repo, &source.name, true),
                local_name: ctrlgit_core::ops::local_name_of_remote_branch(&source.name)
                    .to_string(),
            });
        }
        return menu;
    }

    // A local branch dropped on a remote's row: as if on the branch it tracks there, whatever
    // its name (decision D7 of Matteo, 14/12/2026), else on the remote branch of its name there;
    // pushed to the one it tracks when that is gone (without *set upstream*: it tracks it
    // already, minor 21 of the review of 0.32), or published with its name.
    if target.section {
        if source.remote {
            return menu;
        }
        let RemoteRowDrop {
            tracked,
            name_there,
            remote_branch,
        } = remote_row_drop(repo, source, target);
        if let Some(remote_branch) = remote_branch {
            let mut onto = drop_menu_offers(repo, ancestry, source, &remote_branch, pos);
            onto.target = menu.target;
            return onto;
        }
        offer_push(&mut menu, &source.name, &target.name, name_there, false);
        if !tracked {
            offer_push(&mut menu, &source.name, &target.name, name_there, true);
        }
        return menu;
    }

    let (Some(source_hash), Some(target_hash)) =
        (branch_hash(repo, source), branch_hash(repo, target))
    else {
        menu.note = Some("This branch no longer exists.".to_string());
        return menu;
    };

    // `s` and `t` are what the menu says; `s_rev` and `t_rev` what the actions that run git
    // name: a remote branch in full when a local branch or a tag has its name.
    let (s, t) = (source.name.clone(), target.name.clone());
    let (s_rev, t_rev) = (
        payload_revision(repo, source),
        payload_revision(repo, target),
    );
    // What Compare reads: a local branch in full when a tag has its name.
    let compare = DropAction::Compare {
        base: branch_revision(repo, &target.name, target.remote),
        head: branch_revision(repo, &source.name, source.remote),
    };
    let target_behind = ancestry(target_hash, source_hash);
    let source_behind = ancestry(source_hash, target_hash);
    let relation = if source_hash == target_hash {
        Relation::Same
    } else if target_behind == Some(true) {
        Relation::TargetBehind
    } else if source_behind == Some(true) {
        Relation::SourceBehind
    } else if target_behind == Some(false) && source_behind == Some(false) {
        Relation::Diverged
    } else {
        Relation::Unknown
    };
    if relation == Relation::Same {
        add_note(
            &mut menu,
            format!("'{s}' and '{t}' point at the same commit."),
        );
    }
    let (diverged, unknown) = (
        relation == Relation::Diverged,
        relation == Relation::Unknown,
    );

    match (source.remote, target.remote) {
        // A local branch dropped on a remote branch: bring it up to date, publish it there, or
        // replace that remote branch with it.
        (false, true) => {
            let (remote, remote_branch) = split_remote(repo, &t);
            if relation == Relation::SourceBehind || unknown {
                menu.actions.push(DropAction::FastForward {
                    branch: s.clone(),
                    to: t_rev.clone(),
                });
            }
            if diverged || unknown {
                menu.actions.push(DropAction::Merge {
                    source: t_rev.clone(),
                    into: s.clone(),
                });
                offer_rebase(&mut menu, &s, &t_rev);
            }
            if relation == Relation::TargetBehind || unknown {
                offer_push(&mut menu, &s, &remote, &remote_branch, false);
            }
            if !tracks(repo, &s, &t) && relation != Relation::SourceBehind && !diverged {
                offer_push(&mut menu, &s, &remote, &remote_branch, true);
            }
            if relation != Relation::Same {
                offer_interactive_rebase(&mut menu, &s, &t_rev, source_behind);
            }
            if diverged {
                add_note(
                    &mut menu,
                    format!("'{s}' and '{t}' have diverged: merge or rebase first, or force push."),
                );
            }
            // Not when it is only behind: the lease refuses the commits it never had, which is
            // all of them unless it once held that tip (counter-review of phase 3).
            if diverged || unknown {
                menu.actions.push(DropAction::Push {
                    local: s.clone(),
                    remote,
                    remote_branch,
                    set_upstream: false,
                    force: true,
                });
            }
            if relation != Relation::Same {
                menu.actions.push(compare);
            }
            if relation != Relation::Same
                && relation != Relation::SourceBehind
                && !published_as(repo, &s, &t)
            {
                menu.actions
                    .push(DropAction::CreatePullRequest { head: s, base: t });
            }
        }
        // A remote branch dropped on a local branch: bring the local one up to date, integrate
        // the remote one, or push the local one there.
        (true, false) => {
            let (remote, remote_branch) = split_remote(repo, &s);
            if relation == Relation::TargetBehind || unknown {
                menu.actions.push(DropAction::FastForward {
                    branch: t.clone(),
                    to: s_rev.clone(),
                });
            }
            if diverged || unknown {
                menu.actions.push(DropAction::Merge {
                    source: s_rev.clone(),
                    into: t.clone(),
                });
                offer_rebase(&mut menu, &t, &s_rev);
            }
            if relation == Relation::SourceBehind || unknown {
                offer_push(&mut menu, &t, &remote, &remote_branch, false);
            }
            if !tracks(repo, &t, &s)
                && !matches!(relation, Relation::TargetBehind | Relation::Diverged)
            {
                offer_push(&mut menu, &t, &remote, &remote_branch, true);
            }
            if relation != Relation::Same {
                offer_interactive_rebase(&mut menu, &t, &s_rev, target_behind);
                menu.actions.push(DropAction::Compare {
                    base: branch_revision(repo, &s, true),
                    head: branch_revision(repo, &t, false),
                });
            }
            if relation != Relation::Same
                && relation != Relation::TargetBehind
                && !published_as(repo, &t, &s)
            {
                menu.actions
                    .push(DropAction::CreatePullRequest { head: t, base: s });
            }
        }
        // Two remote branches: nothing here changes them.
        (true, true) => {
            if relation == Relation::SourceBehind {
                add_note(&mut menu, format!("'{t}' already contains '{s}'."));
            }
            if relation != Relation::Same {
                menu.actions.push(compare);
            }
            if relation != Relation::Same && relation != Relation::SourceBehind {
                menu.actions
                    .push(DropAction::CreatePullRequest { head: s, base: t });
            }
        }
        // Two local branches: the one behind is fast-forwarded, whichever was dragged; diverged
        // ones are merged or rebased either way.
        (false, false) => {
            if relation == Relation::TargetBehind || unknown {
                menu.actions.push(DropAction::FastForward {
                    branch: t.clone(),
                    to: s.clone(),
                });
            }
            if relation == Relation::SourceBehind || unknown {
                menu.actions.push(DropAction::FastForward {
                    branch: s.clone(),
                    to: t.clone(),
                });
            }
            if diverged || unknown {
                menu.actions.push(DropAction::Merge {
                    source: s.clone(),
                    into: t.clone(),
                });
                offer_rebase(&mut menu, &t, &s);
                offer_rebase(&mut menu, &s, &t);
            }
            if relation != Relation::Same {
                offer_interactive_rebase(&mut menu, &t, &s, target_behind);
                offer_interactive_rebase(&mut menu, &s, &t, source_behind);
            }
        }
    }
    menu
}

/// How the two branches of a drop stand: the source dropped, the target dropped on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Relation {
    Same,
    /// The target is an ancestor of the source: it can be fast-forwarded to it.
    TargetBehind,
    /// The source is an ancestor of the target.
    SourceBehind,
    Diverged,
    /// The loaded history cannot tell: every action is offered, and git refuses what cannot run.
    Unknown,
}

/// The remote and the branch on it of remote branch `name` (`origin/feature/x`).
fn split_remote(repo: &RepoState, name: &str) -> (String, String) {
    ctrlgit_core::ops::split_remote_branch(&repo.remotes, name).unwrap_or_else(|| {
        name.split_once('/')
            .map(|(r, b)| (r.to_string(), b.to_string()))
            .unwrap_or_else(|| ("origin".to_string(), name.to_string()))
    })
}

/// Whether local branch `branch` tracks remote branch `remote_branch` already.
fn tracks(repo: &RepoState, branch: &str, remote_branch: &str) -> bool {
    repo.branches
        .iter()
        .find(|b| b.name == branch)
        .and_then(|b| b.upstream.as_ref())
        .is_some_and(|upstream| upstream.name == remote_branch)
}

/// A branch a pull request goes into rather than comes from: the main line of a project.
pub(crate) fn is_main_line(branch: &str) -> bool {
    matches!(
        branch,
        "main" | "master" | "develop" | "development" | "dev" | "trunk"
    ) || branch.starts_with("release/")
}

/// Whether the local `branch` is published as `remote_branch`: a pull request of one into the
/// other would be of a branch towards itself. As the window of the pull request reads it
/// (`open_create_pull_request`): its upstream, but for a branch that tracks the main line under
/// another name, which is published under its own; with no upstream the branch of its name, when
/// there is one remote it can be pushed to.
fn published_as(repo: &RepoState, branch: &str, remote_branch: &str) -> bool {
    let Some(local) = repo.branches.iter().find(|b| b.name == branch) else {
        return false;
    };
    match &local.upstream {
        Some(upstream) => {
            upstream.name == remote_branch
                && (upstream.branch == local.name || !is_main_line(&upstream.branch))
        }
        None => repo.remotes.len() == 1 && split_remote(repo, remote_branch).1 == local.name,
    }
}

/// Offers *Push 'local' to 'remote/remote_branch'* (`set_upstream`: *… and set upstream to …*).
fn offer_push(
    menu: &mut BranchDropMenu,
    local: &str,
    remote: &str,
    remote_branch: &str,
    set_upstream: bool,
) {
    menu.actions.push(DropAction::Push {
        local: local.to_string(),
        remote: remote.to_string(),
        remote_branch: remote_branch.to_string(),
        set_upstream,
        force: false,
    });
}

/// Draws the drop menu as a popup at its position.
pub fn render_drop_menu(ctx: &egui::Context, menu: &BranchDropMenu) -> DropMenuOutcome {
    let mut outcome = DropMenuOutcome::Open;
    // A popup of the panels' layer, not a free area: egui then shows none of their tooltips
    // while it is open, as for a context menu. The row dropped on kept the pointer, and its
    // tooltip came up over the menu after the release (the targeted review of 0.32, minor 10).
    let area = egui::Popup::new(
        egui::Id::unique("branch_drop_menu"),
        ctx.clone(),
        egui::PopupAnchor::Position(menu.pos),
        egui::LayerId::background(),
    )
    .kind(egui::PopupKind::Menu)
    .open(true)
    .gap(0.0)
    .frame(egui::Frame::NONE)
    .show(|ui| {
        egui::Frame::menu(ui.style()).show(ui, |ui| {
            // As every menu that names what it acts on: as wide as its longest entry up to 420
            // points (less in a narrow window), the names cut with "…" and whole on hover, so a
            // long branch name keeps it inside the window (review of the 0.33, minor 2).
            crate::popup::within_window(ui, |ui| render_drop_menu_body(ui, menu, &mut outcome));
        });
    });
    let pressed_outside = ctx.input(|i| i.pointer.any_pressed())
        && !area.is_some_and(|area| area.response.contains_pointer());
    if matches!(outcome, DropMenuOutcome::Open)
        && (pressed_outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)))
    {
        outcome = DropMenuOutcome::Close;
    }
    outcome
}

/// The drop menu's title, its actions, its note and *Cancel*; a click sets `outcome`.
fn render_drop_menu_body(ui: &mut Ui, menu: &BranchDropMenu, outcome: &mut DropMenuOutcome) {
    ui.set_min_width(240.0);
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(crate::theme::icon_size(), egui::Sense::hover());
        paint_codicon(ui.painter(), icon, Codicon::GitMerge, accent());
        ui.label(
            egui::RichText::new(format!("'{}' → '{}'", menu.source, menu.target))
                .font(font_heading()),
        );
    });
    ui.separator();
    // Same look as egui's context menus: frameless rows highlighted on hover,
    // spanning the menu's width.
    egui::containers::menu::menu_style(ui.style_mut());
    ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
        for action in &menu.actions {
            // A force push in the warning's color, as in every menu (B2).
            let text: egui::WidgetText = if matches!(action, DropAction::Push { force: true, .. }) {
                crate::buttons::warning_item(action.label(), true).into()
            } else {
                action.label().into()
            };
            let mut button = ui.button(text);
            if let Some(branch) = action.checks_out(menu.current.as_deref()) {
                button = button.on_hover_text(format!("Checks out '{branch}' first"));
            }
            if button.clicked() {
                *outcome = DropMenuOutcome::Run(action.clone());
            }
        }
        if let Some(note) = &menu.note {
            // Out of the justified layout: egui spreads every wrapped line of a
            // label there across the width, and a line broken before a long
            // worktree path came out letter-spaced (seen in the real window). Wrapped,
            // not cut as the entries are.
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(note)
                            .font(font_small())
                            .color(text_dim()),
                    )
                    .wrap(),
                );
            });
        }
        ui.separator();
        if ui.button("Cancel").clicked() {
            *outcome = DropMenuOutcome::Close;
        }
    });
}

/// Makes `resp` a drag source for `name`, a drop target when it is a local branch, and returns
/// the branch dropped on it this frame. Highlights `rect` while a droppable branch hovers it.
pub fn branch_drag_and_drop(
    ui: &Ui,
    resp: &Response,
    rect: egui::Rect,
    name: &str,
    remote: bool,
) -> Option<BranchDragPayload> {
    resp.dnd_set_drag_payload(BranchDragPayload {
        name: name.to_string(),
        remote,
        section: false,
    });
    // Not on itself; a local branch named like a remote branch is another branch.
    let droppable = |payload: &BranchDragPayload| payload.name != name || payload.remote != remote;
    if resp
        .dnd_hover_payload::<BranchDragPayload>()
        .is_some_and(|payload| droppable(&payload))
    {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(crate::theme::RADIUS_ROW),
            Stroke::new(2.0, accent()),
            egui::epaint::StrokeKind::Inside,
        );
    }
    resp.dnd_release_payload::<BranchDragPayload>()
        .filter(|payload| droppable(payload))
        .map(|payload| (*payload).clone())
}

/// Paints the dragged branch next to the pointer, wherever it is.
pub fn paint_drag_ghost(ctx: &egui::Context) {
    let Some(payload) = egui::DragAndDrop::payload::<BranchDragPayload>(ctx) else {
        return;
    };
    let Some(pointer) = ctx.pointer_latest_pos() else {
        return;
    };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("branch_drag_ghost"),
    ));
    let galley = painter.layout_no_wrap(payload.name.clone(), font_small(), text_bright());
    let rect = egui::Rect::from_min_size(
        pointer + vec2(14.0, 6.0),
        vec2(galley.size().x + 30.0, 20.0),
    );
    painter.rect_filled(
        rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        bg_selected(),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        Stroke::new(1.0, accent()),
        egui::epaint::StrokeKind::Inside,
    );
    let icon = egui::Rect::from_min_size(
        pos2(rect.left() + 5.0, rect.center().y - 6.0),
        vec2(12.0, 12.0),
    );
    let icon_kind = if payload.remote {
        Codicon::Cloud
    } else {
        Codicon::GitBranch
    };
    paint_codicon(&painter, icon, icon_kind, accent());
    painter.galley(
        pos2(icon.right() + 6.0, rect.center().y - galley.size().y / 2.0),
        galley,
        text_bright(),
    );
}

/// The ref solo mode walks for local branch `name`.
pub fn local_solo_ref(name: &str) -> String {
    format!("refs/heads/{name}")
}

/// The ref solo mode walks for remote branch `name` (`origin/topic`).
pub fn remote_solo_ref(name: &str) -> String {
    format!("refs/remotes/{name}")
}

/// The branch name `solo_ref` shows in the graph: `topic` or `origin/topic`.
pub fn solo_ref_name(solo_ref: &str) -> &str {
    solo_ref
        .strip_prefix("refs/heads/")
        .or_else(|| solo_ref.strip_prefix("refs/remotes/"))
        .unwrap_or(solo_ref)
}

/// Whether `full_ref` (`refs/heads/…` or `refs/remotes/…`) is a branch of the loaded refs.
pub fn branch_ref_exists(repo: &RepoState, full_ref: &str) -> bool {
    if let Some(name) = full_ref.strip_prefix("refs/heads/") {
        repo.branches.iter().any(|b| b.name == name)
    } else if let Some(name) = full_ref.strip_prefix("refs/remotes/") {
        repo.remote_branches.iter().any(|b| b.name == name)
    } else {
        false
    }
}

/// The refs solo mode on `solo_ref` walks, `solo_ref` first: with a local branch its upstream,
/// with a remote branch the local branches tracking it, so commits not yet pulled or pushed
/// stay in view.
pub fn solo_refs(repo: &RepoState, solo_ref: &str) -> Vec<String> {
    let mut refs = vec![solo_ref.to_string()];
    let upstream_ref = |branch: &Branch| {
        branch.upstream.as_ref().map(|up| {
            if up.remote == "." {
                local_solo_ref(&up.name)
            } else {
                remote_solo_ref(&up.name)
            }
        })
    };
    if let Some(name) = solo_ref.strip_prefix("refs/heads/") {
        refs.extend(
            repo.branches
                .iter()
                .filter(|b| b.name == name)
                .filter_map(upstream_ref),
        );
    } else if solo_ref.starts_with("refs/remotes/") {
        refs.extend(
            repo.branches
                .iter()
                .filter(|b| upstream_ref(b).as_deref() == Some(solo_ref))
                .map(|b| local_solo_ref(&b.name)),
        );
    }
    let mut seen = HashSet::new();
    refs.retain(|r| seen.insert(r.clone()) && (r == solo_ref || branch_ref_exists(repo, r)));
    refs
}

/// The commit the graph is shown from, with what comes before it alone ([`Scope::From`]).
pub fn shown_from(repo: &RepoState) -> Option<&str> {
    match repo.scope.as_ref() {
        Some(Scope::From { commit }) => Some(commit),
        _ => None,
    }
}

/// The refs the loaded graph is in solo mode on, the soloed one first; `None` outside solo mode.
pub fn solo_scope_refs(repo: &RepoState) -> Option<&[String]> {
    match &repo.scope {
        Some(Scope::Refs { refs }) => Some(refs),
        _ => None,
    }
}

/// Whether the graph is in solo mode on `full_ref`.
pub fn is_solo_ref(repo: &RepoState, full_ref: &str) -> bool {
    solo_scope_refs(repo)
        .and_then(|refs| refs.first())
        .is_some_and(|r| r == full_ref)
}

/// Whether the graph is in solo mode on local branch `name`.
pub fn is_solo(repo: &RepoState, name: &str) -> bool {
    is_solo_ref(repo, &local_solo_ref(name))
}

/// The branches currently muted in the loaded graph; `None` when no branches are muted.
pub fn muted_scope_branches(repo: &RepoState) -> Option<&[String]> {
    match &repo.scope {
        Some(Scope::Muted { muted_branches, .. }) => Some(muted_branches),
        _ => None,
    }
}

/// The tags muted one by one in the loaded graph (shown again one by one when all are
/// hidden); `None` when nothing is hidden.
pub fn muted_scope_tags(repo: &RepoState) -> Option<&[String]> {
    match &repo.scope {
        Some(Scope::Muted { muted_tags, .. }) => Some(muted_tags),
        _ => None,
    }
}

/// The stashes muted one by one in the loaded graph (shown again one by one when all are
/// hidden); `None` when nothing is hidden.
pub fn muted_scope_stashes(repo: &RepoState) -> Option<&[String]> {
    match &repo.scope {
        Some(Scope::Muted { muted_stashes, .. }) => Some(muted_stashes),
        _ => None,
    }
}

/// Whether the branch is muted in the graph.
pub fn is_muted(repo: &RepoState, name: &str) -> bool {
    muted_scope_branches(repo).is_some_and(|branches| branches.iter().any(|b| b == name))
}

/// Whether tags are hidden in the loaded graph scope.
pub fn is_tags_hidden(repo: &RepoState) -> bool {
    match &repo.scope {
        Some(Scope::Muted { hide_tags, .. }) => *hide_tags,
        _ => false,
    }
}

/// Whether stashes are hidden in the loaded graph scope.
pub fn is_stashes_hidden(repo: &RepoState) -> bool {
    match &repo.scope {
        Some(Scope::Muted { hide_stashes, .. }) => *hide_stashes,
        _ => false,
    }
}

/// Whether the stash is muted in the graph: listed, or all stashes hidden and not listed.
pub fn is_stash_muted(repo: &RepoState, stash_ref: &str, stash_hash: &str) -> bool {
    is_stashes_hidden(repo)
        != muted_scope_stashes(repo)
            .is_some_and(|stashes| stashes.iter().any(|s| s == stash_ref || s == stash_hash))
}

/// The right-click menu of local branch `branch`, with the actions that apply to it now.
pub fn local_branch_menu(
    ui: &mut Ui,
    repo: &RepoState,
    ancestry: &dyn Fn(&str, &str) -> Option<bool>,
    branch: &Branch,
) -> Option<BranchAction> {
    let mut action = None;
    let mut preview_action = None;
    let name = &branch.name;
    let mut item = |ui: &mut Ui, text: egui::WidgetText, chosen: BranchAction| {
        if ui.button(text).clicked() {
            action = Some(chosen);
            crate::popup::close(ui);
        }
    };
    ui.set_min_width(240.0);
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(crate::theme::icon_size(), egui::Sense::hover());
        paint_codicon(ui.painter(), icon, Codicon::GitBranch, accent());
        ui.label(egui::RichText::new(name).font(font_heading()))
            .on_hover_text(name);
    });
    ui.separator();

    if branch.current {
        if branch.upstream.is_some() {
            let pull = ctrlgit_core::ops::PullMode::from_setting(&repo.default_pull);
            crate::buttons::ui_or_why(ui, off_during_an_operation(repo, "pull").as_deref(), |ui| {
                item(
                    ui,
                    format!("\u{E20C} {}", pull.label()).into(),
                    BranchAction::Pull,
                );
            });
        }
        let push_label = branch.upstream.as_ref().map_or_else(
            || "\u{E4C0} Push and set upstream".to_string(),
            |upstream| format!("\u{E4C0} Push to {}", upstream.name),
        );
        item(ui, push_label.into(), BranchAction::Push);
        if let Some(upstream) = &branch.upstream {
            item(
                ui,
                crate::buttons::warning_item(
                    format!("\u{E4E0} {}", crate::labels::force_push_branch(name)),
                    true,
                )
                .into(),
                BranchAction::ForcePushPrompt(name.clone()),
            );
            if !upstream.gone {
                item(
                    ui,
                    format!("\u{E0A0} Compare with '{}'", upstream.name).into(),
                    BranchAction::Compare {
                        base: branch_revision(repo, &upstream.name, true),
                        head: branch_revision(repo, name, false),
                    },
                );
            }
        }
    } else {
        crate::buttons::ui_or_why(ui, checkout_off(repo).as_deref(), |ui| {
            item(
                ui,
                format!("\u{E182} {}", crate::labels::CHECK_OUT_BRANCH).into(),
                BranchAction::Checkout(name.clone()),
            );
        });
        // Behind its upstream with nothing of its own: brought up to date without a checkout
        // (the targeted review of 0.32, minor 22).
        if let Some((_, upstream)) =
            behind_their_upstream(repo).find(|(behind, _)| behind.name == *name)
        {
            item(
                ui,
                format!("\u{E6A6} Fast-forward '{name}' to '{}'", upstream.name).into(),
                BranchAction::FastForwardToUpstream(name.clone()),
            );
        }
        if let (Some(current), Some(head)) = (repo.branch.as_deref(), repo.head.as_deref()) {
            let current_behind = ancestry(head, &branch.hash);
            let merged = ancestry(&branch.hash, head);
            if current_behind != Some(false) && head != branch.hash {
                crate::buttons::ui_or_why(
                    ui,
                    off_during_an_operation(repo, "fast-forward").as_deref(),
                    |ui| {
                        item(
                            ui,
                            format!("\u{E6A6} Fast-forward '{current}' to '{name}'").into(),
                            BranchAction::FastForwardCurrent(name.clone()),
                        );
                    },
                );
            }
            // The current branch's commits the branch lacks, rewritten onto it: offered when
            // there are some, its own since the branch included.
            let interactive = current_behind != Some(true) && head != branch.hash;
            let interactive_label =
                format!("\u{E026} Interactive Rebase '{current}' onto '{name}'…");
            if merged != Some(true) {
                crate::buttons::ui_or_why(
                    ui,
                    off_during_an_operation(repo, "merge").as_deref(),
                    |ui| {
                        item(
                            ui,
                            format!("\u{E280} Merge '{name}' into '{current}'").into(),
                            BranchAction::MergeIntoCurrent(name.clone()),
                        );
                    },
                );
                if current_behind != Some(true) {
                    crate::buttons::ui_or_why(
                        ui,
                        off_during_an_operation(repo, "rebase").as_deref(),
                        |ui| {
                            item(
                                ui,
                                format!("\u{E026} Rebase '{current}' onto '{name}'").into(),
                                BranchAction::RebaseCurrentOnto(name.clone()),
                            );
                        },
                    );
                }
                if interactive {
                    crate::buttons::ui_or_why(
                        ui,
                        off_during_an_operation(repo, "rebase").as_deref(),
                        |ui| {
                            item(
                                ui,
                                interactive_label.into(),
                                BranchAction::InteractiveRebaseCurrentOnto(name.clone()),
                            );
                        },
                    );
                }
                preview_action = preview_conflicts_item(ui, name);
            } else {
                ui.label(
                    egui::RichText::new(format!("'{current}' already contains '{name}'"))
                        .font(font_small())
                        .color(text_dim()),
                );
                if interactive {
                    crate::buttons::ui_or_why(
                        ui,
                        off_during_an_operation(repo, "rebase").as_deref(),
                        |ui| {
                            item(
                                ui,
                                interactive_label.into(),
                                BranchAction::InteractiveRebaseCurrentOnto(name.clone()),
                            );
                        },
                    );
                }
            }
            item(
                ui,
                format!("\u{E0A0} Compare '{name}' with '{current}'").into(),
                BranchAction::Compare {
                    base: branch_revision(repo, current, false),
                    head: branch_revision(repo, name, false),
                },
            );
        }
    }
    // A branch of a repository on GitHub, GitLab, Bitbucket or Azure DevOps: its pull request
    // (a branch the server lacks is published first, from the window). Not with pull requests
    // off in Settings.
    if has_forge_remote(repo) && pull_requests_on(ui.ctx()) {
        item(
            ui,
            "\u{E0A0} Create Pull Request…".into(),
            BranchAction::CreatePullRequest(name.clone()),
        );
    }
    let upstream_action = upstream_items(ui, repo, branch);
    // The branch before its last rewrite (a rebase, an amend), or as its remote has it,
    // commit by commit.
    item(
        ui,
        "\u{E0A0} Range-Diff with Previous Version…".into(),
        BranchAction::RangeDiff {
            old: format!("{name}@{{1}}"),
            new: name.clone(),
        },
    );
    if let Some(upstream) = branch.upstream.as_ref().filter(|u| !u.gone) {
        item(
            ui,
            format!("\u{E0A0} Range-Diff with '{}'…", upstream.name).into(),
            BranchAction::RangeDiff {
                old: branch_revision(repo, &upstream.name, true),
                new: name.clone(),
            },
        );
    }
    ui.separator();
    item(
        ui,
        "\u{E3D4} Create Branch Here…".into(),
        BranchAction::CreateBranchPrompt(name.clone()),
    );
    item(
        ui,
        "\u{E478} Create Tag Here…".into(),
        BranchAction::CreateTagPrompt(name.clone()),
    );
    item(
        ui,
        "\u{E25E} Create Worktree...".into(),
        BranchAction::CreateWorktreePrompt(name.clone()),
    );
    if is_solo(repo, name) {
        item(
            ui,
            "\u{E4F6} Show All Branches (exit solo)".into(),
            BranchAction::ExitSolo,
        );
    } else {
        item(
            ui,
            crate::labels::solo_in_graph(name).into(),
            BranchAction::Solo(name.clone()),
        );
    }
    if let Some(tip) = repo.branches.iter().find(|branch| branch.name == *name) {
        item(
            ui,
            crate::app::SHOW_GRAPH_FROM_HERE_ITEM.into(),
            BranchAction::ShowGraphFrom(tip.hash.clone()),
        );
    }
    item(
        ui,
        crate::labels::hide_in_graph("Branch", name, is_muted(repo, name)).into(),
        BranchAction::ToggleMute(name.clone()),
    );
    ui.separator();
    item(
        ui,
        "\u{E3B4} Rename Branch...".into(),
        BranchAction::RenamePrompt(name.clone()),
    );
    item(
        ui,
        "\u{E1CA} Copy Branch Name".into(),
        BranchAction::CopyName(name.clone()),
    );
    item(
        ui,
        "\u{E00C} Export Branch as Archive...".into(),
        BranchAction::ExportArchive(name.clone()),
    );
    if !branch.current {
        ui.separator();
        // Red, and asked first (`ctrlgit.confirm.deleteBranch`), wherever it is offered
        // (interface review 0.33, X2).
        item(
            ui,
            crate::buttons::danger_item("\u{E4A6} Delete Branch...", true).into(),
            BranchAction::Delete(name.clone()),
        );
        item(
            ui,
            egui::RichText::new("\u{E4A6} Force Delete (-D)...")
                .color(danger())
                .into(),
            BranchAction::ForceDeletePrompt(name.clone()),
        );
    }
    action.or(upstream_action).or(preview_action)
}

/// The menu entry that previews the conflicts of a merge or a rebase with a branch.
pub const PREVIEW_CONFLICTS: &str = "\u{E0A0} Preview Merge and Rebase Conflicts...";

/// Why the conflict preview can't run with the git CtrlGit runs (older than 2.38), set by the
/// window once its git check has read the version, so a menu says it before anything runs.
static CONFLICT_PREVIEW_UNAVAILABLE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn set_conflict_preview_unavailable(reason: Option<String>) {
    if let Ok(mut unavailable) = CONFLICT_PREVIEW_UNAVAILABLE.lock() {
        *unavailable = reason;
    }
}

/// *Preview Merge and Rebase Conflicts...* of `branch` against the one checked out: greyed out,
/// saying why, when git is too old for it.
fn preview_conflicts_item(ui: &mut Ui, branch: &str) -> Option<BranchAction> {
    let unavailable = CONFLICT_PREVIEW_UNAVAILABLE
        .lock()
        .ok()
        .and_then(|reason| reason.clone());
    let button = ui.add_enabled(unavailable.is_none(), egui::Button::new(PREVIEW_CONFLICTS));
    let button = match unavailable {
        Some(reason) => button.on_disabled_hover_text(reason),
        None => button.on_hover_text(
            "What a merge or a rebase would leave in conflict (git merge-tree), without touching your files",
        ),
    };
    if button.clicked() {
        crate::popup::close(ui);
        return Some(BranchAction::PreviewConflicts(branch.to_string()));
    }
    None
}

/// The menu entry that sets or changes the upstream of a local branch.
pub const SET_UPSTREAM: &str = "\u{E2E2} Set Upstream...";
/// The menu entry that stops a local branch tracking its upstream.
pub const UNSET_UPSTREAM: &str = "\u{E4F6} Unset Upstream";

/// The upstream of `branch`, set or changed without a push, and taken away: *Set Upstream...*
/// when the repository has a remote, *Unset Upstream* when the branch tracks one.
fn upstream_items(ui: &mut Ui, repo: &RepoState, branch: &Branch) -> Option<BranchAction> {
    let mut action = None;
    if !repo.remotes.is_empty() {
        let hover = match &branch.upstream {
            Some(upstream) => format!(
                "Track another remote branch instead of '{}' (git branch --set-upstream-to); nothing is pushed",
                upstream.name
            ),
            None => "Track a remote branch (git branch --set-upstream-to); nothing is pushed"
                .to_string(),
        };
        if ui.button(SET_UPSTREAM).on_hover_text(hover).clicked() {
            action = Some(BranchAction::SetUpstreamPrompt(branch.name.clone()));
            crate::popup::close(ui);
        }
    }
    if let Some(upstream) = &branch.upstream {
        let hover = format!(
            "Stop tracking '{}' (git branch --unset-upstream); both branches stay",
            upstream.name
        );
        if ui.button(UNSET_UPSTREAM).on_hover_text(hover).clicked() {
            action = Some(BranchAction::UnsetUpstream(branch.name.clone()));
            crate::popup::close(ui);
        }
    }
    action
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;
    use ctrlgit_core::types::Row;

    fn row(hash: &str, parents: &[&str]) -> Arc<Row> {
        Arc::new(Row {
            hash: hash.into(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author: "".into(),
            email: "".into(),
            date: 0,
            subject: String::new(),
            description: String::new(),
            walked_at: Default::default(),
        })
    }

    fn branch(name: &str, hash: &str, current: bool) -> Branch {
        Branch {
            name: name.into(),
            hash: hash.into(),
            current,
            upstream: None,
        }
    }

    /// main: a <- b ; feature: b <- c ; other: a <- d (diverged from main).
    fn repo() -> RepoState {
        RepoState {
            branch: Some("main".into()),
            head: Some("b".into()),
            branches: vec![
                branch("main", "b", true),
                branch("feature", "c", false),
                branch("other", "d", false),
                branch("old", "a", false),
            ],
            rows: vec![
                row("c", &["b"]),
                row("d", &["a"]),
                row("b", &["a"]),
                row("a", &[]),
            ]
            .into(),
            ..RepoState::default()
        }
    }

    fn local(name: &str) -> BranchDragPayload {
        BranchDragPayload {
            name: name.into(),
            remote: false,
            section: false,
        }
    }

    fn remote(name: &str) -> BranchDragPayload {
        BranchDragPayload {
            name: name.into(),
            remote: true,
            section: false,
        }
    }

    /// The LOCAL header, as a drop target.
    fn local_header() -> BranchDragPayload {
        BranchDragPayload {
            name: "LOCAL".into(),
            remote: false,
            section: true,
        }
    }

    /// The row of remote `name`, as a drop target.
    fn remote_row(name: &str) -> BranchDragPayload {
        BranchDragPayload {
            name: name.into(),
            remote: true,
            section: true,
        }
    }

    fn tracking(mut branch: Branch, remote: &str, name: &str) -> Branch {
        branch.upstream = Some(ctrlgit_core::types::Upstream {
            name: name.into(),
            remote: remote.into(),
            branch: name.rsplit('/').next().unwrap_or(name).into(),
            ahead: 0,
            behind: 0,
            gone: false,
        });
        branch
    }

    #[test]
    fn solo_walks_the_branch_and_its_counterpart() {
        let mut repo = repo();
        repo.branches[1] = tracking(branch("feature", "c", false), "origin", "origin/feature");
        repo.branches[2] = tracking(branch("other", "d", false), ".", "main");
        repo.branches[3] = tracking(branch("old", "a", false), "origin", "origin/gone");
        repo.remote_branches = vec![
            ctrlgit_core::types::NamedRef {
                name: "origin/feature".into(),
                hash: "e".into(),
            },
            ctrlgit_core::types::NamedRef {
                name: "origin/main".into(),
                hash: "b".into(),
            },
        ];

        assert_eq!(
            solo_refs(&repo, "refs/heads/feature"),
            ["refs/heads/feature", "refs/remotes/origin/feature"]
        );
        assert_eq!(
            solo_refs(&repo, "refs/heads/other"),
            ["refs/heads/other", "refs/heads/main"]
        );
        assert_eq!(
            solo_refs(&repo, "refs/heads/main"),
            ["refs/heads/main"],
            "no upstream"
        );
        assert_eq!(
            solo_refs(&repo, "refs/heads/old"),
            ["refs/heads/old"],
            "upstream deleted"
        );
        assert_eq!(
            solo_refs(&repo, "refs/remotes/origin/feature"),
            ["refs/remotes/origin/feature", "refs/heads/feature"]
        );
        assert_eq!(
            solo_refs(&repo, "refs/remotes/origin/main"),
            ["refs/remotes/origin/main"]
        );

        repo.scope = Some(Scope::Refs {
            refs: solo_refs(&repo, "refs/heads/feature"),
        });
        assert!(is_solo(&repo, "feature"));
        assert!(!is_solo(&repo, "main"));
        assert!(
            !is_solo_ref(&repo, "refs/remotes/origin/feature"),
            "the counterpart is not soloed"
        );
        assert_eq!(
            solo_ref_name("refs/remotes/origin/feature"),
            "origin/feature"
        );
        assert_eq!(solo_ref_name("refs/heads/feature"), "feature");
    }

    #[test]
    fn ancestry_is_read_from_the_loaded_history() {
        let repo = repo();
        assert_eq!(is_ancestor(&repo, "a", "c"), Some(true));
        assert_eq!(is_ancestor(&repo, "c", "a"), Some(false));
        assert_eq!(is_ancestor(&repo, "d", "c"), Some(false));
        let mut truncated = repo.clone();
        truncated.rows.edit().pop();
        Arc::make_mut(&mut truncated.rows.edit()[2]).parents = vec!["unloaded".into()];
        assert_eq!(
            is_ancestor(&truncated, "x", "b"),
            None,
            "unknown past the loaded history"
        );
    }

    #[test]
    fn ancestry_walked_with_the_rows_index_is_the_same_walk() {
        // Histories of 60 commits with merges, parents past the rows (a history loaded in
        // part), parents listed twice and a commit listed twice: every pair gives what
        // `is_ancestor` gives.
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        for _ in 0..40 {
            let count = 60;
            let mut rows: Vec<Arc<Row>> = (0..count)
                .map(|i| {
                    let parents = (0..next(3))
                        .map(|_| match next(10) {
                            0 => format!("past{}", next(5)),
                            _ => format!("c{}", (i + 1 + next(8)).min(count + 2)),
                        })
                        .collect::<Vec<_>>();
                    let mut row = Row::clone(&repo().rows[0]);
                    row.hash = format!("c{i}");
                    row.parents = parents;
                    Arc::new(row)
                })
                .collect();
            if next(2) == 0 {
                let again = rows[next(count)].clone();
                rows.push(again);
            }
            let repo = RepoState {
                rows: rows.into(),
                ..RepoState::default()
            };
            let index = crate::graph::full_layout::FullLayout::index_of(&repo.rows);
            let hashes: Vec<String> = (0..count + 3)
                .map(|i| format!("c{i}"))
                .chain(["past1".to_string()])
                .collect();
            for ancestor in &hashes {
                for descendant in &hashes {
                    let walk = AncestryWalk::new(&repo.rows, ancestor, descendant, |hash| {
                        index.get(hash).copied()
                    });
                    let walked = is_ancestor(&repo, ancestor, descendant);
                    assert_eq!(walk.answer(), walked, "{ancestor} from {descendant}");
                    assert_eq!(
                        AncestryWalk::over(&repo.rows, ancestor, descendant).answer(),
                        walked,
                        "{ancestor} from {descendant}, with a map of its own"
                    );
                }
            }
        }
    }

    /// Histories of `count` commits with merges, parents listed before their children (clock
    /// skew), parents past the rows (a history loaded in part) and parents listed twice; a
    /// commit listed again at the end when `again`. The hashes asked about: every commit, two
    /// past the rows, and one never named.
    fn generated_history(
        next: &mut impl FnMut(usize) -> usize,
        count: usize,
        again: bool,
    ) -> (Vec<Arc<Row>>, Vec<String>) {
        let mut rows: Vec<Arc<Row>> = (0..count)
            .map(|i| {
                let parents = (0..next(3))
                    .map(|_| match next(20) {
                        0 => format!("past{}", next(3)),
                        1 => format!("c{}", i.saturating_sub(1 + next(5))),
                        _ => format!("c{}", (i + 1 + next(30)).min(count + 2)),
                    })
                    .collect::<Vec<_>>();
                let mut row = Row::clone(&repo().rows[0]);
                row.hash = format!("c{i}");
                row.parents = parents;
                Arc::new(row)
            })
            .collect();
        if again {
            let again = rows[next(count)].clone();
            rows.push(again);
        }
        let hashes = (0..count + 3)
            .map(|i| format!("c{i}"))
            .chain(["past1".to_string(), "nowhere".to_string()])
            .collect();
        (rows, hashes)
    }

    fn xorshift(mut seed: u64) -> impl FnMut(usize) -> usize {
        move |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        }
    }

    #[test]
    fn the_rows_reachable_from_a_commit_answer_as_is_ancestor() {
        // Every commit (and some not in the rows) as HEAD, every other as the one asked about:
        // a lookup in the rows reachable from HEAD gives what walking from it gives, whether
        // they are found with an index of the rows or a map of their own, a commit listed
        // twice included.
        let mut next = xorshift(0x5851_f42d_4c95_7f2d);
        for round in 0..40 {
            let (rows, hashes) = generated_history(&mut next, 80, round % 2 == 0);
            let repo = RepoState {
                rows: rows.into(),
                ..RepoState::default()
            };
            let index = crate::graph::full_layout::FullLayout::index_of(&repo.rows);
            let find = |hash: &str| index.get(hash).copied();
            for from in &hashes {
                let reachable = Reachable::new(&repo.rows, from, find);
                assert_eq!(reachable, Reachable::over(&repo.rows, from));
                assert!(reachable.is_from(from));
                assert_eq!(reachable.rows_walked(), repo.rows.len());
                for ancestor in &hashes {
                    assert_eq!(
                        reachable.is_ancestor(&repo.rows, ancestor, find),
                        Some(is_ancestor(&repo, ancestor, from)),
                        "{ancestor} from {from}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_rows_reachable_gone_on_over_each_page_answer_as_is_ancestor_over_the_rows_so_far() {
        // Histories loaded in pages of random sizes, each commit once (as the graph's map of
        // the rows must hold them for the panel and menus to use it): after each page, the
        // rows reachable from HEAD found on the first page and gone on over each one answer
        // what `is_ancestor` over the rows so far answers; before going on over a page, an
        // answer they give is already that one.
        let mut next = xorshift(0x2127_599b_f432_5c37);
        for _ in 0..40 {
            let (rows, hashes) = generated_history(&mut next, 120, false);
            let mut ends = vec![rows.len()];
            for _ in 0..next(6) {
                ends.push(1 + next(rows.len()));
            }
            ends.sort_unstable();
            ends.dedup();
            for _ in 0..6 {
                let from = &hashes[next(hashes.len())];
                let mut reachable: Option<Reachable> = None;
                for &end in &ends {
                    let repo = RepoState {
                        rows: rows[..end].to_vec().into(),
                        ..RepoState::default()
                    };
                    let index = crate::graph::full_layout::FullLayout::index_of(&repo.rows);
                    let find = |hash: &str| index.get(hash).copied();
                    let reachable = match reachable.as_mut() {
                        Some(behind) => {
                            for ancestor in &hashes {
                                if let Some(answer) = behind.is_ancestor(&repo.rows, ancestor, find)
                                {
                                    assert_eq!(
                                        answer,
                                        is_ancestor(&repo, ancestor, from),
                                        "{ancestor} from {from} over {end} rows, not gone on"
                                    );
                                }
                            }
                            behind.go_on(&repo.rows, find);
                            behind
                        }
                        None => reachable.insert(Reachable::new(&repo.rows, from, find)),
                    };
                    assert_eq!(reachable.rows_walked(), end);
                    for ancestor in &hashes {
                        assert_eq!(
                            reachable.is_ancestor(&repo.rows, ancestor, find),
                            Some(is_ancestor(&repo, ancestor, from)),
                            "{ancestor} from {from} over {end} rows of {ends:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_graphs_answers_are_the_rows_and_each_pair_is_walked_once_for_the_rows() {
        // HEAD at random, rows loaded in pages: whatever pair is asked, in any order and again,
        // the answer is `rows_tell`'s over the rows so far. A pair asked again over the same
        // rows is not walked again, nor is HEAD's history once found, over the pages appended,
        // nor what a commit reaches past the rows.
        let mut next = xorshift(0x1405_7b7e_f767_814f);
        for _ in 0..30 {
            let (rows, hashes) = generated_history(&mut next, 90, false);
            let head = hashes[next(hashes.len())].clone();
            let mut ends = vec![rows.len()];
            for _ in 0..next(5) {
                ends.push(1 + next(rows.len()));
            }
            ends.sort_unstable();
            ends.dedup();
            let mut ancestry = Ancestry::default();
            for (page, &end) in ends.iter().enumerate() {
                if page > 0 {
                    ancestry.rows_appended();
                }
                let repo = RepoState {
                    rows: rows[..end].to_vec().into(),
                    head: Some(head.clone()),
                    ..RepoState::default()
                };
                let index = crate::graph::full_layout::FullLayout::index_of(&repo.rows);
                // Whether each commit is in HEAD's history: one walk on the first page, none
                // on the pages appended.
                let walks = ancestry.walks();
                for ancestor in &hashes {
                    assert_eq!(
                        ancestry.is_ancestor(&repo.rows, Some(&head), &index, ancestor, &head),
                        rows_tell(&repo, ancestor, &head),
                        "{ancestor} from HEAD {head} over {end} rows"
                    );
                }
                assert_eq!(ancestry.walks() - walks, usize::from(page == 0));
                let pairs: Vec<(&String, &String)> = (0..300)
                    .map(|_| {
                        let ancestor = &hashes[next(hashes.len())];
                        let descendant = match next(3) {
                            0 => &head,
                            _ => &hashes[next(hashes.len())],
                        };
                        (ancestor, descendant)
                    })
                    .collect();
                for (ancestor, descendant) in &pairs {
                    assert_eq!(
                        ancestry.is_ancestor(&repo.rows, Some(&head), &index, ancestor, descendant),
                        rows_tell(&repo, ancestor, descendant),
                        "{ancestor} from {descendant} over {end} rows, HEAD {head}"
                    );
                }
                let (walks, past_walks) = (ancestry.walks(), ancestry.past_walks());
                for (ancestor, descendant) in &pairs {
                    assert_eq!(
                        ancestry.is_ancestor(&repo.rows, Some(&head), &index, ancestor, descendant),
                        rows_tell(&repo, ancestor, descendant),
                        "{ancestor} from {descendant} asked again"
                    );
                }
                assert_eq!(ancestry.walks(), walks, "answered without walking again");
                assert_eq!(
                    ancestry.past_walks(),
                    past_walks,
                    "nor walking past the rows"
                );
                assert_eq!(
                    ancestry.walk_over(&repo, pairs[0].0, pairs[0].1),
                    rows_tell(&repo, pairs[0].0, pairs[0].1)
                );
            }
        }
    }

    #[test]
    fn an_ancestry_walk_going_on_over_each_page_appended_answers_as_walking_all_the_rows() {
        // Histories of 120 commits loaded in pages of random sizes, with merges, parents
        // listed before their children (clock skew), parents past every page and a commit
        // listed again in a later page: after each page, a walk started on the first rows and
        // gone on over each page gives what `is_ancestor` over the rows so far gives, and a
        // walk that answered stays as it was.
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        for _ in 0..30 {
            let count: usize = 120;
            let mut rows: Vec<Arc<Row>> = (0..count)
                .map(|i| {
                    let parents = (0..next(3))
                        .map(|_| match next(20) {
                            0 => format!("past{}", next(3)),
                            1 => format!("c{}", i.saturating_sub(1 + next(5))),
                            _ => format!("c{}", (i + 1 + next(30)).min(count + 2)),
                        })
                        .collect::<Vec<_>>();
                    let mut row = Row::clone(&repo().rows[0]);
                    row.hash = format!("c{i}");
                    row.parents = parents;
                    Arc::new(row)
                })
                .collect();
            if next(2) == 0 {
                let again = rows[next(count / 2)].clone();
                rows.push(again);
            }
            let mut ends = vec![rows.len()];
            for _ in 0..next(6) {
                ends.push(1 + next(rows.len()));
            }
            ends.sort_unstable();
            ends.dedup();
            let hashes: Vec<String> = (0..count + 3)
                .map(|i| format!("c{i}"))
                .chain(["past1".to_string()])
                .collect();
            for _ in 0..40 {
                let ancestor = &hashes[next(hashes.len())];
                let descendant = &hashes[next(hashes.len())];
                let mut walk: Option<AncestryWalk> = None;
                for &end in &ends {
                    let repo = RepoState {
                        rows: rows[..end].to_vec().into(),
                        ..RepoState::default()
                    };
                    let index = crate::graph::full_layout::FullLayout::index_of(&repo.rows);
                    let find = |hash: &str| index.get(hash).copied();
                    let before = walk.as_ref().and_then(AncestryWalk::answer);
                    let walk = match walk.take() {
                        Some(mut walk_on) => {
                            walk_on.go_on(&repo.rows, find);
                            walk.insert(walk_on)
                        }
                        None => {
                            walk.insert(AncestryWalk::new(&repo.rows, ancestor, descendant, find))
                        }
                    };
                    assert_eq!(
                        walk.answer(),
                        is_ancestor(&repo, ancestor, descendant),
                        "{ancestor} from {descendant} over {end} rows of {ends:?}"
                    );
                    if before.is_some() {
                        assert_eq!(walk.answer(), before, "an answer is kept");
                    }
                    assert!(walk.is_for(ancestor, descendant));
                    if walk.answer().is_none() {
                        assert_eq!(walk.rows_walked(), end);
                    } else {
                        assert_eq!(walk.rows_walked(), 0, "nothing kept once answered");
                    }
                }
            }
        }
    }

    #[test]
    fn drop_menu_offers_only_applicable_actions() {
        let repo = repo();
        // main is behind feature: fast-forward (a merge would be the same fast-forward), and
        // feature's own commits rewritten onto main in the interactive rebase.
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &local("main"),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            vec![
                DropAction::FastForward {
                    branch: "main".into(),
                    to: "feature".into()
                },
                DropAction::InteractiveRebase {
                    branch: "feature".into(),
                    onto: "main".into()
                },
            ]
        );
        // Diverged branches: no fast-forward, merge and both rebases.
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("other"),
            &local("main"),
            Pos2::ZERO,
        );
        assert!(
            !menu
                .actions
                .iter()
                .any(|a| matches!(a, DropAction::FastForward { .. }))
        );
        assert_eq!(menu.actions.len(), 5);
        assert_eq!(
            menu.actions[3..],
            [
                DropAction::InteractiveRebase {
                    branch: "main".into(),
                    onto: "other".into()
                },
                DropAction::InteractiveRebase {
                    branch: "other".into(),
                    onto: "main".into()
                },
            ]
        );
        // The branch dragged is behind: it is the one fast-forwarded; main's own commits can
        // still be rewritten onto it.
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("old"),
            &local("main"),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            [
                DropAction::FastForward {
                    branch: "old".into(),
                    to: "main".into()
                },
                DropAction::InteractiveRebase {
                    branch: "main".into(),
                    onto: "old".into()
                }
            ]
        );
        assert_eq!(menu.note, None);
    }

    #[test]
    fn a_branch_checked_out_in_another_worktree_is_not_offered_to_rebase_and_the_menu_says_why() {
        let mut repo = repo();
        repo.worktrees = vec![ctrlgit_core::types::Worktree {
            path: "/work/other-worktree".into(),
            hash: "d".into(),
            branch: Some("other".into()),
            current: false,
            main: false,
            prunable: false,
            changes: None,
            locked: None,
            operation: None,
            held_branches: Vec::new(),
        }];
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("other"),
            &local("main"),
            Pos2::ZERO,
        );
        assert!(
            !menu.actions.contains(&DropAction::InteractiveRebase {
                branch: "other".into(),
                onto: "main".into()
            }),
            "{:?}",
            menu.actions
        );
        assert!(menu.actions.contains(&DropAction::InteractiveRebase {
            branch: "main".into(),
            onto: "other".into()
        }));
        // Nor rebased without the editor: git refuses to check it out here too. The other
        // rebase stays, and the note is said once for both.
        assert!(
            !menu.actions.contains(&DropAction::Rebase {
                branch: "other".into(),
                onto: "main".into()
            }),
            "{:?}",
            menu.actions
        );
        assert!(menu.actions.contains(&DropAction::Rebase {
            branch: "main".into(),
            onto: "other".into()
        }));
        assert_eq!(
            menu.note.as_deref(),
            Some(
                "'other' is checked out in the worktree at '/work/other-worktree': rebase it there."
            )
        );
        // Dropped on a remote branch it has diverged from: both notes are said (counter-review
        // of 2026-12-05, 5).
        repo.remotes = vec!["origin".into()];
        repo.remote_branches = vec![ctrlgit_core::types::NamedRef {
            name: "origin/main".into(),
            hash: "b".into(),
        }];
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("other"),
            &remote("origin/main"),
            Pos2::ZERO,
        );
        assert!(
            !menu.actions.iter().any(|a| matches!(
                a,
                DropAction::InteractiveRebase { .. }
                    | DropAction::Rebase { .. }
                    | DropAction::Merge { .. }
            )),
            "{:?}",
            menu.actions
        );
        let note = menu.note.unwrap_or_default();
        assert!(
            note.contains("have diverged")
                && note.matches("checked out in the worktree").count() == 1
                && note.contains(": merge into it or rebase it there."),
            "{note}"
        );
    }

    /// *Merge into* and *Fast-forward* of a branch checked out in another worktree: git refuses to
    /// check it out here for the merge, and to fetch into it for the fast-forward ("refusing to
    /// fetch into branch … checked out at …"). They are left out and said once, with the rebases;
    /// the same actions on the branch checked out here stay.
    #[test]
    fn a_branch_checked_out_in_another_worktree_is_not_offered_to_merge_into_or_fast_forward() {
        let mut repo = repo();
        repo.worktrees = vec![ctrlgit_core::types::Worktree {
            path: "/work/old-worktree".into(),
            hash: "a".into(),
            branch: Some("old".into()),
            current: false,
            main: false,
            prunable: false,
            changes: None,
            locked: None,
            operation: None,
            held_branches: Vec::new(),
        }];
        // old is behind feature: its fast-forward is left out, the interactive rebase of
        // feature onto old stays.
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &local("old"),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            [DropAction::InteractiveRebase {
                branch: "feature".into(),
                onto: "old".into()
            }]
        );
        assert_eq!(
            menu.note.as_deref(),
            Some(
                "'old' is checked out in the worktree at '/work/old-worktree': fast-forward it there."
            )
        );

        // other, checked out there, has diverged from main: merging into it and rebasing it are
        // said together; main, checked out here, is still rebased onto it.
        repo.worktrees[0].branch = Some("other".into());
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("main"),
            &local("other"),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            [
                DropAction::Rebase {
                    branch: "main".into(),
                    onto: "other".into()
                },
                DropAction::InteractiveRebase {
                    branch: "main".into(),
                    onto: "other".into()
                },
            ]
        );
        assert_eq!(
            menu.note.as_deref(),
            Some(
                "'other' is checked out in the worktree at '/work/old-worktree': merge into it or rebase it there."
            )
        );

        // The branch checked out there is the one fast-forwarded to: main, checked out here, can
        // take it.
        repo.worktrees[0].branch = Some("feature".into());
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &local("main"),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            [DropAction::FastForward {
                branch: "main".into(),
                to: "feature".into()
            }]
        );
        assert_eq!(
            menu.note.as_deref(),
            Some(
                "'feature' is checked out in the worktree at '/work/old-worktree': rebase it there."
            )
        );

        // The branch checked out here, checked out there as well (`git worktree add -f`): git
        // changes it here, so nothing is left out.
        repo.worktrees[0].branch = Some("main".into());
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &local("main"),
            Pos2::ZERO,
        );
        assert!(
            menu.actions.contains(&DropAction::FastForward {
                branch: "main".into(),
                to: "feature".into()
            }),
            "{:?}",
            menu.actions
        );
        assert_eq!(menu.note, None);
    }

    /// A branch a rebase or a bisect holds in another worktree: `git worktree list` says that
    /// worktree is detached, but git refuses to check the branch out here (merge into it, rebase
    /// it) and to fetch into it (fast-forward it), as for a branch checked out there. The menu
    /// leaves those out and says it is being rebased or bisected there.
    #[test]
    fn a_branch_being_rebased_or_bisected_in_another_worktree_is_left_out_as_checked_out_there() {
        let mut repo = repo();
        repo.worktrees = vec![ctrlgit_core::types::Worktree {
            path: "/work/other-worktree".into(),
            hash: "a".into(),
            branch: None,
            current: false,
            main: false,
            prunable: false,
            changes: None,
            locked: None,
            operation: Some("rebase".into()),
            held_branches: vec![ctrlgit_core::types::HeldBranch {
                name: "other".into(),
                by: HeldBy::Rebase,
            }],
        }];
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("main"),
            &local("other"),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            [
                DropAction::Rebase {
                    branch: "main".into(),
                    onto: "other".into()
                },
                DropAction::InteractiveRebase {
                    branch: "main".into(),
                    onto: "other".into()
                },
            ]
        );
        assert_eq!(
            menu.note.as_deref(),
            Some(
                "'other' is being rebased in the worktree at '/work/other-worktree': finish the rebase there to merge into it or rebase it."
            )
        );

        // A bisect of `old` there: fast-forwarding it is left out.
        repo.worktrees[0].operation = None;
        repo.worktrees[0].held_branches = vec![ctrlgit_core::types::HeldBranch {
            name: "old".into(),
            by: HeldBy::Bisect,
        }];
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &local("old"),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            [DropAction::InteractiveRebase {
                branch: "feature".into(),
                onto: "old".into()
            }]
        );
        assert_eq!(
            menu.note.as_deref(),
            Some(
                "'old' is being bisected in the worktree at '/work/other-worktree': finish the bisect there to fast-forward it."
            )
        );
        // The worktree open here holds nothing elsewhere.
        repo.worktrees[0].current = true;
        assert_eq!(checked_out_elsewhere(&repo, "old"), None);
    }

    /// A branch a rebase with `--update-refs` moves at its end, in another worktree: git refuses
    /// to fetch into it, not to rebase it or merge into it, so only the fast-forward is left out,
    /// and said. Held twice in a worktree (a rebase of one branch during a bisect of another),
    /// both count; what refuses most is said. In the worktree shown, its rebase moving the
    /// branch leaves out the fast-forward too.
    #[test]
    #[allow(non_snake_case)]
    fn worktree_branch_held__a_branch_a_rebase_moves_elsewhere_is_only_not_fast_forwarded() {
        use ctrlgit_core::types::HeldBranch;
        let mut repo = repo();
        repo.worktrees = vec![ctrlgit_core::types::Worktree {
            path: "/work/other-worktree".into(),
            hash: "a".into(),
            branch: None,
            current: false,
            main: false,
            prunable: false,
            changes: None,
            locked: None,
            operation: Some("rebase".into()),
            held_branches: vec![
                HeldBranch {
                    name: "feature".into(),
                    by: HeldBy::Rebase,
                },
                HeldBranch {
                    name: "old".into(),
                    by: HeldBy::UpdateRefs,
                },
                HeldBranch {
                    name: "other".into(),
                    by: HeldBy::UpdateRefs,
                },
            ],
        }];
        let drop = |repo: &RepoState, source: &str, target: &str| {
            drop_menu_for(
                repo,
                &|a, d| is_ancestor(repo, a, d),
                &local(source),
                &local(target),
                Pos2::ZERO,
            )
        };
        let menu = drop(&repo, "main", "old");
        assert!(
            !menu
                .actions
                .iter()
                .any(|action| matches!(action, DropAction::FastForward { .. })),
            "{:?}",
            menu.actions
        );
        assert_eq!(
            menu.note.as_deref(),
            Some(
                "'old' is being moved by a rebase in the worktree at '/work/other-worktree': finish the rebase there to fast-forward it."
            )
        );
        let menu = drop(&repo, "other", "main");
        assert!(
            menu.actions.iter().any(
                |action| matches!(action, DropAction::Rebase { branch, .. } if branch == "other")
            ),
            "rebased here as git does: {:?}",
            menu.actions
        );
        assert_eq!(menu.note, None);

        // A bisect of `old` too: it refuses the checkout, and is the one said.
        repo.worktrees[0].held_branches.push(HeldBranch {
            name: "old".into(),
            by: HeldBy::Bisect,
        });
        assert_eq!(
            checked_out_elsewhere(&repo, "old"),
            Some(("/work/other-worktree", Some(HeldBy::Bisect)))
        );

        // The rebase is in the worktree shown: `old` is not fast-forwarded here either.
        repo.worktrees[0]
            .held_branches
            .retain(|held| held.by != HeldBy::Bisect);
        repo.worktrees[0].current = true;
        repo.operation = Some("rebase".into());
        assert!(moved_by_the_rebase_here(&repo, "old"));
        let menu = drop(&repo, "main", "old");
        assert!(
            !menu
                .actions
                .iter()
                .any(|action| matches!(action, DropAction::FastForward { .. })),
            "{:?}",
            menu.actions
        );
    }

    /// A tag beside a local branch of its name, or named `stash` while there is a stash, is named
    /// in full for every action (`git checkout b` takes the branch, `git checkout stash` the
    /// stash); so is a branch named `stash` for Compare. Alone, each keeps its name.
    #[test]
    #[allow(non_snake_case)]
    fn tag_checkout__a_tag_beside_a_branch_or_the_stash_of_its_name_is_named_in_full() {
        let mut repo = repo();
        repo.branches.push(branch("b", "c", false));
        repo.branches.push(branch("stash", "c", false));
        let tag = |name: &str| ctrlgit_core::types::NamedRef {
            name: name.into(),
            hash: "a".into(),
        };
        repo.tags = vec![tag("b"), tag("v1"), tag("stash")];
        assert_eq!(tag_revision(&repo, "b"), "refs/tags/b");
        assert_eq!(tag_revision(&repo, "v1"), "v1");
        assert_eq!(branch_revision(&repo, "stash", false), "refs/heads/stash");
        repo.branches.retain(|b| b.name != "stash");
        repo.tags.retain(|t| t.name != "stash" && t.name != "b");
        repo.branches.push(branch("stash", "c", false));
        assert_eq!(
            branch_revision(&repo, "stash", false),
            "stash",
            "no stash yet"
        );
        repo.stashes.push(ctrlgit_core::types::Stash {
            r#ref: "stash@{0}".into(),
            hash: "e".into(),
            parent_hash: None,
            snapshot_parents: Vec::new(),
            message: "WIP".into(),
            date: 0,
        });
        assert_eq!(branch_revision(&repo, "stash", false), "refs/heads/stash");
        assert_eq!(
            BranchRevisions::new(&repo).revision("stash", false),
            "refs/heads/stash"
        );
        repo.tags.push(tag("stash"));
        repo.branches.retain(|b| b.name != "stash");
        assert_eq!(tag_revision(&repo, "stash"), "refs/tags/stash");
    }

    /// A local branch `origin/feature` beside the remote branch `origin/feature`: git takes the
    /// local one for `origin/feature`, so what acts on the remote branch names it in full, and a
    /// drop on the local branch is a drop on a local branch. A tag has a branch named in full for
    /// Compare only.
    #[test]
    fn a_remote_branch_beside_a_local_branch_of_its_name_is_named_in_full() {
        let mut repo = repo();
        repo.branches.push(branch("origin/feature", "c", false));
        repo.remote_branches = vec![
            ctrlgit_core::types::NamedRef {
                name: "origin/feature".into(),
                hash: "d".into(),
            },
            ctrlgit_core::types::NamedRef {
                name: "origin/main".into(),
                hash: "b".into(),
            },
        ];
        repo.tags = vec![ctrlgit_core::types::NamedRef {
            name: "feature".into(),
            hash: "a".into(),
        }];
        assert_eq!(
            branch_revision(&repo, "origin/feature", true),
            "refs/remotes/origin/feature"
        );
        assert_eq!(branch_revision(&repo, "origin/main", true), "origin/main");
        assert_eq!(
            branch_revision(&repo, "origin/feature", false),
            "origin/feature"
        );
        assert_eq!(
            branch_revision(&repo, "feature", false),
            "refs/heads/feature"
        );
        assert_eq!(branch_revision(&repo, "main", false), "main");
        let ancestry = |a: &str, d: &str| is_ancestor(&repo, a, d);
        let drop = |source: &BranchDragPayload, target: &BranchDragPayload| {
            drop_menu_for(&repo, &ancestry, source, target, Pos2::ZERO)
        };

        // The remote branch (d, diverged from main) onto main.
        let menu = drop(&remote("origin/feature"), &local("main"));
        let full = "refs/remotes/origin/feature".to_string();
        for action in [
            DropAction::Merge {
                source: full.clone(),
                into: "main".into(),
            },
            DropAction::Rebase {
                branch: "main".into(),
                onto: full.clone(),
            },
            DropAction::Compare {
                base: full.clone(),
                head: "main".into(),
            },
        ] {
            assert!(
                menu.actions.contains(&action),
                "{action:?}: {:?}",
                menu.actions
            );
        }
        assert_eq!(menu.source, "origin/feature", "said by its name");

        // main onto the remote branch: the remote branch's Rebase and Merge, its Push.
        let menu = drop(&local("main"), &remote("origin/feature"));
        assert!(menu.actions.contains(&DropAction::Rebase {
            branch: "main".into(),
            onto: full.clone(),
        }));
        assert!(menu.actions.iter().any(
            |a| matches!(a, DropAction::Push { remote_branch, .. } if remote_branch == "feature")
        ));

        // main onto the local branch `origin/feature` (c, ahead of main): a local branch, no
        // Push to a remote; main, behind it, is fast-forwarded to it.
        let menu = drop(&local("main"), &local("origin/feature"));
        assert!(
            !menu
                .actions
                .iter()
                .any(|a| matches!(a, DropAction::Push { .. })),
            "{:?}",
            menu.actions
        );
        assert!(menu.actions.contains(&DropAction::FastForward {
            branch: "main".into(),
            to: "origin/feature".into(),
        }));
        assert_eq!(menu.note, None);

        // The remote branch onto the LOCAL section: checked out as `feature` from it.
        let menu = drop(&remote("origin/feature"), &local_header());
        assert_eq!(
            menu.actions,
            [DropAction::CheckoutRemote {
                remote_branch: full,
                local_name: "feature".into(),
            }]
        );
    }

    #[test]
    fn drop_menu_offers_push_for_local_onto_remote() {
        let mut repo = repo();
        repo.remotes = vec!["origin".into()];
        repo.remote_branches = vec![
            ctrlgit_core::types::NamedRef {
                name: "origin/main".into(),
                hash: "b".into(),
            },
            ctrlgit_core::types::NamedRef {
                name: "origin/feature".into(),
                hash: "a".into(),
            },
        ];

        // feature (hash c) dropped onto origin/feature (hash a): origin/feature is behind, offers push and push -u
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &remote("origin/feature"),
            Pos2::ZERO,
        );
        assert!(menu.actions.iter().any(|a| matches!(
            a,
            DropAction::Push {
                set_upstream: false,
                force: false,
                ..
            }
        )));
        assert!(menu.actions.iter().any(|a| matches!(
            a,
            DropAction::Push {
                set_upstream: true,
                force: false,
                ..
            }
        )));
        assert!(
            menu.actions
                .iter()
                .any(|a| matches!(a, DropAction::Compare { .. }))
        );

        // feature (hash c) dropped onto origin/main (hash b): origin/main is behind c, offers fast-forward push
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &remote("origin/main"),
            Pos2::ZERO,
        );
        assert!(menu.actions.iter().any(|a| matches!(
            a,
            DropAction::Push {
                set_upstream: false,
                ..
            }
        )));

        // local dropped onto remote group ("origin")
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &remote_row("origin"),
            Pos2::ZERO,
        );
        assert!(
            menu.actions
                .iter()
                .any(|a| matches!(a, DropAction::Push { .. }))
        );

        // remote branch dropped onto "LOCAL" section header offers checkout
        let remote_payload = BranchDragPayload {
            name: "origin/feature".into(),
            remote: true,
            section: false,
        };
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &remote_payload,
            &local_header(),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            vec![DropAction::CheckoutRemote {
                remote_branch: "origin/feature".into(),
                local_name: "feature".into(),
            }]
        );

        // remote branch dropped onto local branch: when origin/main (hash b) is dropped on old (hash a, behind b)
        let remote_main = BranchDragPayload {
            name: "origin/main".into(),
            remote: true,
            section: false,
        };
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &remote_main,
            &local("old"),
            Pos2::ZERO,
        );
        assert!(
            menu.actions
                .iter()
                .any(|a| matches!(a, DropAction::FastForward { .. })
                    || matches!(a, DropAction::Merge { .. }))
        );
    }

    fn remote_ref(name: &str, hash: &str) -> ctrlgit_core::types::NamedRef {
        ctrlgit_core::types::NamedRef {
            name: name.into(),
            hash: hash.into(),
        }
    }

    /// Two branches on one commit: the note alone, but for the upstream a local branch could
    /// still be given; no merge, rebase, compare or pull request that would do nothing.
    #[test]
    fn branch_drag_and_drop__two_branches_on_one_commit_offer_only_the_note() {
        let mut repo = repo();
        repo.remotes = vec!["origin".into()];
        repo.remote_branches = vec![
            remote_ref("origin/main", "b"),
            remote_ref("origin/twin", "b"),
        ];
        repo.branches.push(branch("twin", "b", false));
        let same = |menu: &BranchDropMenu| {
            menu.note
                .as_deref()
                .is_some_and(|note| note.ends_with("point at the same commit."))
        };
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("main"),
            &remote("origin/main"),
            Pos2::ZERO,
        );
        assert!(same(&menu));
        assert_eq!(
            menu.actions,
            [DropAction::Push {
                local: "main".into(),
                remote: "origin".into(),
                remote_branch: "main".into(),
                set_upstream: true,
                force: false,
            }]
        );
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &remote("origin/main"),
            &local("main"),
            Pos2::ZERO,
        );
        assert!(same(&menu));
        assert_eq!(
            menu.actions,
            [DropAction::Push {
                local: "main".into(),
                remote: "origin".into(),
                remote_branch: "main".into(),
                set_upstream: true,
                force: false,
            }],
            "either way"
        );
        repo.branches[0] = tracking(branch("main", "b", true), "origin", "origin/main");
        for (source, target) in [
            (local("main"), remote("origin/main")),
            (remote("origin/main"), local("main")),
            (remote("origin/twin"), remote("origin/main")),
            (local("twin"), local("main")),
        ] {
            let menu = drop_menu_for(
                &repo,
                &|a, d| is_ancestor(&repo, a, d),
                &source,
                &target,
                Pos2::ZERO,
            );
            assert!(
                menu.actions.is_empty() && same(&menu),
                "{source:?} onto {target:?}: {menu:?}"
            );
        }
    }

    /// A local branch ahead of the remote branch it tracks: pushed there, with no *set upstream*
    /// and no merge or rebase that would do nothing; its own commits can be rewritten.
    #[test]
    fn branch_drag_and_drop__a_branch_ahead_of_its_upstream_is_pushed_without_set_upstream() {
        let mut repo = repo();
        repo.remotes = vec!["origin".into()];
        repo.remote_branches = vec![remote_ref("origin/main", "a")];
        repo.branches[0] = tracking(branch("main", "b", true), "origin", "origin/main");
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("main"),
            &remote("origin/main"),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            [
                DropAction::Push {
                    local: "main".into(),
                    remote: "origin".into(),
                    remote_branch: "main".into(),
                    set_upstream: false,
                    force: false,
                },
                DropAction::InteractiveRebase {
                    branch: "main".into(),
                    onto: "origin/main".into(),
                },
                DropAction::Compare {
                    base: "origin/main".into(),
                    head: "main".into(),
                },
            ]
        );
        assert_eq!(menu.note, None);
    }

    /// A pull request of a branch towards itself is never offered (0.34 plan, phase 8): not onto
    /// the branch it is published as, dragged either way, nor onto the one of its name a first
    /// push would make it. Onto any other one it is, and for a branch that only tracks the main
    /// line, which is published under its own name.
    #[test]
    fn branch_drag_and_drop__a_branch_and_the_one_it_is_published_as_offer_no_pull_request() {
        let mut repo = repo();
        repo.remotes = vec!["origin".into()];
        repo.remote_branches = vec![
            remote_ref("origin/main", "a"),
            remote_ref("origin/mine", "a"),
            remote_ref("origin/topic", "a"),
        ];
        repo.branches = vec![
            tracking(branch("main", "b", true), "origin", "origin/main"),
            tracking(branch("local-name", "b", false), "origin", "origin/mine"),
            tracking(branch("from-main", "b", false), "origin", "origin/main"),
            branch("topic", "b", false),
        ];
        let offered = |repo: &RepoState, local_name: &str, remote_name: &str| {
            [
                (local(local_name), remote(remote_name)),
                (remote(remote_name), local(local_name)),
            ]
            .map(|(source, target)| {
                drop_menu_for(
                    repo,
                    &|a, d| is_ancestor(repo, a, d),
                    &source,
                    &target,
                    Pos2::ZERO,
                )
                .actions
                .iter()
                .any(|action| matches!(action, DropAction::CreatePullRequest { .. }))
            })
        };
        for (local_name, remote_name, expected) in [
            ("main", "origin/main", false),
            ("local-name", "origin/mine", false),
            ("topic", "origin/topic", false),
            ("local-name", "origin/main", true),
            ("from-main", "origin/main", true),
            ("topic", "origin/main", true),
        ] {
            assert_eq!(
                offered(&repo, local_name, remote_name),
                [expected; 2],
                "{local_name} and {remote_name}"
            );
        }
        // A fork: `topic` has no upstream, and which remote its push goes to is not known here.
        repo.remotes.push("upstream".into());
        repo.remote_branches.push(remote_ref("upstream/topic", "a"));
        assert_eq!(offered(&repo, "topic", "upstream/topic"), [true; 2]);
    }

    /// A local branch named `LOCAL` or like a remote is a branch as a drop target, not the LOCAL
    /// header or the remote's row.
    #[test]
    fn branch_drag_and_drop__a_branch_named_like_a_section_is_a_branch() {
        let mut repo = repo();
        repo.remotes = vec!["origin".into()];
        repo.branches.push(branch("LOCAL", "a", false));
        repo.branches.push(branch("origin", "a", false));
        for name in ["LOCAL", "origin"] {
            let menu = drop_menu_for(
                &repo,
                &|a, d| is_ancestor(&repo, a, d),
                &local("main"),
                &local(name),
                Pos2::ZERO,
            );
            assert_eq!(
                menu.actions.first(),
                Some(&DropAction::FastForward {
                    branch: name.into(),
                    to: "main".into(),
                }),
                "{name}: {:?}",
                menu.actions
            );
            assert!(!menu.actions.iter().any(|a| matches!(
                a,
                DropAction::Push { .. } | DropAction::CheckoutRemote { .. }
            )));
        }
    }

    /// A remote branch already in the one it is dropped on: Compare, and no pull request with
    /// nothing in it.
    #[test]
    fn branch_drag_and_drop__a_remote_branch_contained_in_the_target_offers_no_pull_request() {
        let mut repo = repo();
        repo.remotes = vec!["origin".into()];
        repo.remote_branches = vec![
            remote_ref("origin/main", "b"),
            remote_ref("origin/old", "a"),
        ];
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &remote("origin/old"),
            &remote("origin/main"),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            [DropAction::Compare {
                base: "origin/main".into(),
                head: "origin/old".into(),
            }]
        );
        assert_eq!(
            menu.note.as_deref(),
            Some("'origin/main' already contains 'origin/old'.")
        );
    }

    /// History the window has not loaded: every way is offered, and git refuses what cannot run
    /// (a fast-forward that is not one).
    #[test]
    fn branch_drag_and_drop__an_unknown_history_offers_both_fast_forwards_and_the_merge() {
        let repo = repo();
        let menu = drop_menu_for(
            &repo,
            &|_, _| None,
            &local("feature"),
            &local("other"),
            Pos2::ZERO,
        );
        for action in [
            DropAction::FastForward {
                branch: "other".into(),
                to: "feature".into(),
            },
            DropAction::FastForward {
                branch: "feature".into(),
                to: "other".into(),
            },
            DropAction::Merge {
                source: "feature".into(),
                into: "other".into(),
            },
            DropAction::Rebase {
                branch: "other".into(),
                onto: "feature".into(),
            },
        ] {
            assert!(
                menu.actions.contains(&action),
                "{action:?}: {:?}",
                menu.actions
            );
        }
    }

    /// Histories of `count` commits with merges, each commit's parents older than it (none past
    /// the history) and listed in rows by age with some neighbours swapped (clock skew): the
    /// whole history and the order of its rows.
    fn whole_history(next: &mut impl FnMut(usize) -> usize, count: usize) -> Vec<Arc<Row>> {
        let mut rows: Vec<Arc<Row>> = (0..count)
            .map(|i| {
                let parents: Vec<String> = match count - 1 - i {
                    0 => Vec::new(),
                    older => (0..1 + usize::from(next(4) == 0))
                        .map(|_| format!("c{}", i + 1 + next(older.min(12))))
                        .collect(),
                };
                let mut row = Row::clone(&row("", &[]));
                row.hash = format!("c{i}");
                row.parents = parents;
                Arc::new(row)
            })
            .collect();
        for _ in 0..count / 10 {
            let i = next(count - 1);
            rows.swap(i, i + 1);
        }
        rows
    }

    #[test]
    fn the_rows_say_no_only_where_the_whole_history_does() {
        // Pages of a whole history: what the rows so far tell (`rows_tell`, the walk and the
        // proof past the rows) is what the whole history tells, every pair; and the proof says
        // "no" where the walk alone could not.
        let mut next = xorshift(0x6c62_272e_07bb_0142);
        let mut proven = 0;
        for _ in 0..30 {
            let count = 70;
            let rows = whole_history(&mut next, count);
            let whole = RepoState {
                rows: rows.clone().into(),
                ..RepoState::default()
            };
            let hashes: Vec<String> = (0..count).map(|i| format!("c{i}")).collect();
            for _ in 0..3 {
                let end = 1 + next(count);
                let page = RepoState {
                    rows: rows[..end].to_vec().into(),
                    ..RepoState::default()
                };
                for ancestor in &hashes {
                    for descendant in &hashes {
                        let told = rows_tell(&page, ancestor, descendant);
                        if let Some(told) = told {
                            assert_eq!(
                                Some(told),
                                is_ancestor(&whole, ancestor, descendant),
                                "{ancestor} from {descendant} over {end} rows"
                            );
                        }
                        if told == Some(false) && is_ancestor(&page, ancestor, descendant).is_none()
                        {
                            proven += 1;
                        }
                    }
                }
            }
        }
        assert!(proven > 1000, "the proof said no {proven} times");
    }

    /// Two branches whose tips are the first rows, diverged from a commit below, `main` going
    /// on past the rows: `x` and `y` with base `m0`, `m19` the last row and `m20` not loaded.
    /// `far` forked from `p`, a commit past the rows that `main`'s rows do not reach.
    fn diverged_atop_a_page() -> RepoState {
        let mut rows = vec![row("far", &["p"]), row("x", &["m0"]), row("y", &["m0"])];
        rows.extend((0..20).map(|i| row(&format!("m{i}"), &[&format!("m{}", i + 1)])));
        RepoState {
            branch: Some("main".into()),
            head: Some("m0".into()),
            branches: vec![
                branch("main", "m0", true),
                branch("x", "x", false),
                branch("y", "y", false),
                branch("far", "far", false),
            ],
            rows: rows.into(),
            ..RepoState::default()
        }
    }

    #[test]
    fn branch_drag_and_drop__branches_diverged_atop_a_page_of_the_history_are_said_diverged() {
        // The graph's answers (its map of the rows): `x` and `y` diverged, as over the whole
        // history; `main` behind `x`. `far`, forked past the rows, is not known (the
        // remainder: git would have to say it).
        let repo = diverged_atop_a_page();
        let index = crate::graph::full_layout::FullLayout::index_of(&repo.rows);
        let ancestry = Ancestry::default();
        let graph =
            |a: &str, d: &str| ancestry.is_ancestor(&repo.rows, repo.head.as_deref(), &index, a, d);
        assert_eq!(graph("x", "y"), Some(false));
        assert_eq!(graph("y", "x"), Some(false));
        assert_eq!(graph("m0", "x"), Some(true));
        assert_eq!(graph("x", "m0"), Some(false));
        assert_eq!(graph("far", "x"), None);
        assert_eq!(graph("x", "far"), None);
        let menu = drop_menu_for(&repo, &graph, &local("x"), &local("y"), Pos2::ZERO);
        assert!(
            !menu
                .actions
                .iter()
                .any(|action| matches!(action, DropAction::FastForward { .. })),
            "{:?}",
            menu.actions
        );
        assert!(menu.actions.contains(&DropAction::Merge {
            source: "x".into(),
            into: "y".into(),
        }));
        let menu = drop_menu_for(&repo, &graph, &local("x"), &local("main"), Pos2::ZERO);
        assert_eq!(
            menu.actions.first(),
            Some(&DropAction::FastForward {
                branch: "main".into(),
                to: "x".into(),
            })
        );
        // A walk past the rows for the ancestor of the first pair asked each way (`x`, `far`),
        // which answers the other way too: none for HEAD (its history) or for a commit walked
        // from already.
        assert_eq!(ancestry.past_walks(), 2);
        // Without the graph's map, the same answers.
        assert_eq!(ancestry.walk_over(&repo, "x", "y"), Some(false));
        assert_eq!(ancestry.walk_over(&repo, "far", "x"), None);
        // Rows filtered by path have rewritten parents: nothing proven past them, with the
        // graph's map or without.
        let filtered = RepoState {
            filter: Some(Filter::Path {
                path: "f.txt".into(),
                renamed_from: Vec::new(),
            }),
            ..repo.clone()
        };
        let ancestry = Ancestry::default();
        assert_eq!(ancestry.is_ancestor_in(&filtered, &index, "x", "y"), None);
        assert_eq!(ancestry.is_ancestor_in(&filtered, &index, "x", "m0"), None);
        assert_eq!(
            ancestry.is_ancestor_in(&filtered, &index, "m0", "x"),
            Some(true)
        );
        assert_eq!(ancestry.walk_over(&filtered, "x", "y"), None);
        assert_eq!(ancestry.past_walks(), 0);
    }

    /// D7 (Matteo, 14/12/2026): a branch tracking a branch of another name, dropped on its
    /// remote's row, acts as dropped on that branch; not published with its own name.
    #[test]
    fn branch_drag_and_drop__a_remote_row_acts_on_the_branch_tracked_there_whatever_its_name() {
        let mut repo = repo();
        repo.remotes = vec!["origin".into(), "fork".into()];
        repo.remote_branches = vec![remote_ref("origin/trunk", "b")];
        repo.branches[1] = tracking(branch("feature", "c", false), "origin", "origin/trunk");
        let on_row = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &remote_row("origin"),
            Pos2::ZERO,
        );
        let on_branch = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &remote("origin/trunk"),
            Pos2::ZERO,
        );
        assert_eq!(on_row.actions, on_branch.actions);
        assert_eq!(on_row.target, "origin");
        assert!(on_row.actions.iter().any(|a| matches!(
            a,
            DropAction::Push { remote_branch, set_upstream: false, force: false, .. }
                if remote_branch == "trunk"
        )));
        // Another remote, which it tracks nothing on: published there with its own name.
        let on_fork = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &remote_row("fork"),
            Pos2::ZERO,
        );
        let targets: Vec<(&str, bool)> = on_fork
            .actions
            .iter()
            .filter_map(|a| match a {
                DropAction::Push {
                    remote_branch,
                    set_upstream,
                    ..
                } => Some((remote_branch.as_str(), *set_upstream)),
                _ => None,
            })
            .collect();
        assert_eq!(targets, [("feature", false), ("feature", true)]);
    }

    /// Minor 21 of the review of 0.32: a branch whose upstream is gone from the remote, dropped on
    /// that remote's row, is pushed back there without *… and set upstream* (it tracks it).
    #[test]
    fn branch_drag_and_drop__a_branch_whose_upstream_is_gone_is_pushed_there_without_set_upstream()
    {
        let mut repo = repo();
        repo.remotes = vec!["origin".into()];
        let mut feature = tracking(branch("feature", "c", false), "origin", "origin/feature");
        if let Some(upstream) = feature.upstream.as_mut() {
            upstream.gone = true;
        }
        repo.branches[1] = feature;
        let menu = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &remote_row("origin"),
            Pos2::ZERO,
        );
        assert_eq!(
            menu.actions,
            [DropAction::Push {
                local: "feature".into(),
                remote: "origin".into(),
                remote_branch: "feature".into(),
                set_upstream: false,
                force: false,
            }]
        );
    }

    /// Minor 22 of the review of 0.32: the branches *Fast-forward Branch to Its Upstream…* lists
    /// are behind with nothing of their own, the upstream still there, not checked out in another
    /// worktree; during an operation, not the branch checked out nor the one being rebased.
    #[test]
    fn branch_fast_forward__behind_their_upstream_leaves_out_what_git_would_refuse() {
        let mut repo = repo();
        let behind = |name: &str, hash: &str, current: bool, ahead: i32, gone: bool| {
            let mut b = tracking(
                branch(name, hash, current),
                "origin",
                &format!("origin/{name}"),
            );
            if let Some(upstream) = b.upstream.as_mut() {
                upstream.behind = 2;
                upstream.ahead = ahead;
                upstream.gone = gone;
            }
            b
        };
        repo.branches = vec![
            behind("main", "b", true, 0, false),
            behind("feature", "c", false, 0, false),
            behind("other", "d", false, 0, false),
            behind("own", "a", false, 1, false),
            behind("gone", "a", false, 0, true),
            branch("untracked", "a", false),
            behind("rebased", "a", false, 0, false),
        ];
        repo.worktrees = vec![ctrlgit_core::types::Worktree {
            path: "/work/other-worktree".into(),
            hash: "d".into(),
            branch: Some("other".into()),
            current: false,
            main: false,
            prunable: false,
            changes: None,
            locked: None,
            operation: None,
            held_branches: Vec::new(),
        }];
        let names = |repo: &RepoState| -> Vec<String> {
            behind_their_upstream(repo)
                .map(|(b, _)| b.name.clone())
                .collect()
        };
        assert_eq!(names(&repo), ["main", "feature", "rebased"]);
        repo.operation = Some("rebase".into());
        repo.operation_detail = Some(ctrlgit_core::types::OperationDetail {
            kind: "rebase".into(),
            source: "rebased".into(),
            target: "main".into(),
            ..Default::default()
        });
        assert_eq!(names(&repo), ["feature"]);
    }

    /// Minor 19 of the review of 0.32: with a rebase stopped, the drop menu offers no merge,
    /// rebase or checkout (git would refuse them) and says why; a push stays.
    #[test]
    fn branch_drag_and_drop__an_operation_in_progress_leaves_out_merge_rebase_and_checkout() {
        let mut repo = repo();
        repo.operation = Some("rebase".into());
        let diverged = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("other"),
            &local("main"),
            Pos2::ZERO,
        );
        assert!(diverged.actions.is_empty(), "{:?}", diverged.actions);
        assert_eq!(
            diverged.note.as_deref(),
            Some(
                "A rebase is in progress: finish or abort it first to merge, rebase or check out."
            )
        );
        // `main` (checked out) is behind `feature`: its fast-forward is a merge, left out.
        let behind = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("feature"),
            &local("main"),
            Pos2::ZERO,
        );
        assert!(
            !behind
                .actions
                .iter()
                .any(|a| matches!(a, DropAction::FastForward { branch, .. } if branch == "main")),
            "{:?}",
            behind.actions
        );
        // `old` (not checked out) behind `main`: moved with a fetch, still offered.
        let other = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("main"),
            &local("old"),
            Pos2::ZERO,
        );
        assert!(
            other
                .actions
                .iter()
                .any(|a| matches!(a, DropAction::FastForward { branch, .. } if branch == "old"))
        );
        let header = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &remote("origin/x"),
            &local_header(),
            Pos2::ZERO,
        );
        assert!(header.actions.is_empty());
        assert!(header.note.is_some());

        repo.operation = None;
        let free = drop_menu_for(
            &repo,
            &|a, d| is_ancestor(&repo, a, d),
            &local("other"),
            &local("main"),
            Pos2::ZERO,
        );
        assert!(
            free.actions
                .iter()
                .any(|a| matches!(a, DropAction::Merge { .. }))
        );
    }

    /// The residue of I1 of the review of 0.32: what the rows can't tell is asked of git, and
    /// its answer makes the menu of branches one behind the other, or diverged.
    #[test]
    fn branch_drag_and_drop__tips_the_rows_cannot_place_are_asked_and_answered() {
        let repo = repo();
        let unknown = |_: &str, _: &str| None;
        assert_eq!(
            tips_to_ask(&repo, &unknown, &local("old"), &local("main")),
            Some(("a".to_string(), "b".to_string()))
        );
        let rows = |a: &str, d: &str| is_ancestor(&repo, a, d);
        assert_eq!(
            tips_to_ask(&repo, &rows, &local("old"), &local("main")),
            None
        );
        // Dropped on a remote's row, the branch is asked with the remote branch it tracks there
        // (decision D7), not left to the rows (the counter-review of phase 4).
        let mut tracking_repo = repo.clone();
        tracking_repo.remote_branches = vec![remote_ref("origin/trunk", "b")];
        tracking_repo.branches[3] = tracking(branch("old", "a", false), "origin", "origin/trunk");
        assert_eq!(
            tips_to_ask(
                &tracking_repo,
                &unknown,
                &local("old"),
                &remote_row("origin")
            ),
            Some(("a".to_string(), "b".to_string()))
        );
        assert_eq!(
            tips_to_ask(
                &tracking_repo,
                &unknown,
                &local("old"),
                &remote_row("upstream")
            ),
            None,
            "a remote without that branch: a push, nothing to ask"
        );
        // `old` (a) is behind `main` (b): git says so.
        let answer = DropReadAnswer {
            histories: Some(("a".into(), "b".into(), true, false)),
            merge_commits: Vec::new(),
        };
        let ancestry = answered_ancestry(&answer, &unknown);
        let menu = drop_menu_for(&repo, &ancestry, &local("old"), &local("main"), Pos2::ZERO);
        let answered_by_rows =
            drop_menu_for(&repo, &rows, &local("old"), &local("main"), Pos2::ZERO);
        assert_eq!(menu.actions, answered_by_rows.actions);
        // Diverged: one commit each.
        let answer = DropReadAnswer {
            histories: Some(("d".into(), "b".into(), false, false)),
            merge_commits: Vec::new(),
        };
        let ancestry = answered_ancestry(&answer, &unknown);
        let menu = drop_menu_for(
            &repo,
            &ancestry,
            &local("other"),
            &local("main"),
            Pos2::ZERO,
        );
        assert!(
            !menu
                .actions
                .iter()
                .any(|a| matches!(a, DropAction::FastForward { .. })),
            "{:?}",
            menu.actions
        );
        assert!(
            menu.actions
                .iter()
                .any(|a| matches!(a, DropAction::Merge { .. }))
        );
    }

    /// `merge.ff=false` (or `--no-ff` in the branch's options): next to the fast-forward of a
    /// branch behind, the merge that commits, as `git merge` would do there.
    #[test]
    fn branch_drag_and_drop__a_merge_that_always_commits_is_offered_beside_the_fast_forward() {
        let repo = repo();
        let rows = |a: &str, d: &str| is_ancestor(&repo, a, d);
        let mut menu = drop_menu_for(&repo, &rows, &local("main"), &local("old"), Pos2::ZERO);
        assert_eq!(branches_fast_forwarded(&menu), ["old"]);
        offer_merge_commits(&mut menu, &repo, &["old".to_string()]);
        assert_eq!(
            &menu.actions[..2],
            [
                DropAction::FastForward {
                    branch: "old".into(),
                    to: "main".into(),
                },
                DropAction::Merge {
                    source: "main".into(),
                    into: "old".into(),
                },
            ]
        );
        let mut plain = drop_menu_for(&repo, &rows, &local("main"), &local("old"), Pos2::ZERO);
        offer_merge_commits(&mut plain, &repo, &[]);
        assert!(
            !plain
                .actions
                .iter()
                .any(|a| matches!(a, DropAction::Merge { .. }))
        );
    }
}
