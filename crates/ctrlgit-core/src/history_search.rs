//! The search of the whole history (`graph.filter-search`, the funnel): every commit the graph can
//! show is looked at with the one comparison of [`crate::commit_search`], and what is found is
//! given as it is met ([`search`]). It is a job of its own, never part of a refresh: when the
//! history moves, what was found is brought up to date with the new commits alone ([`catch_up`]),
//! and the rows past the first page are read by their hash ([`found_rows`]).
//!
//! In process a thread walks the history in the order of `git log` and others compare. git reads
//! it instead where the walk would not be git's (a shallow clone, grafts, replaced objects), where
//! gitoxide does not open the repository, with in-process reads off, and for the commits of a path.
//! Both give their commits to the same comparison, so both find the same.

use crate::commit_search::{CommitSearchQuery, OUTSIDE_THE_GRAPH, SearchedCommit};
use crate::error::{AppError, AppResult};
use crate::git::commit_text::CommitText;
use crate::git::exec::{GIT_CANCELLED, git_exec, git_exec_stream_until};
use crate::git::inproc::lossy;
use crate::git::inproc_state::{LogWalk, body_without_leading_blank_lines, subject};
use crate::git::inproc_walk::{Between, Skews, sorted_as};
use crate::git::parse::{FIELD_SEP, description_preview};
use crate::repo::{GraphView, Names};
use crate::types::{Commit, Row, Scope};
use gix::bstr::ByteSlice;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// The fewest characters of a hash looked for outside the commits the graph shows: fewer, and
/// a word such as `dead` or `2026` brings back commits nobody asked for.
const LOST_HASH_CHARS: usize = 7;

/// `git log` of the commits looked at: the names in the commit and those of `.mailmap`, the
/// message last (it can hold the separator).
const SEARCH_FORMAT: &str = "%H%x1f%P%x1f%an%x1f%ae%x1f%aN%x1f%aE%x1f%at%x1f%ct%x1f%s%x1f%b";
const SEARCH_FIELDS: usize = 10;
/// `git log` of the commits named and no other, in the order given.
const NO_WALK: &str = "--no-walk=unsorted";

/// How often what was found meanwhile is given.
const NEWS_EVERY: Duration = Duration::from_millis(50);

/// The commits looked at together by one thread; the first blocks are smaller, for what is found
/// at the top to show at once.
const BLOCK: usize = 256;

/// The threads that compare, beside the one that walks.
const COMPARING: usize = 2;

/// The git processes started for commits in encodings only git converts; past them git reads all
/// that is left of the history, in one.
const TEXTS_FROM_GIT: usize = 8;

/// The commits found, in the order of the graph: what tells each apart and little more, as a
/// question can find most of a history (32 bytes a commit).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hits {
    /// The bytes of a hash: 20, or 32 in a SHA-256 repository.
    width: usize,
    ids: Vec<u8>,
    /// The date each is listed by: its committer's, or an older one that came before it in the
    /// walk, as a commit dated after its child comes right under it.
    committed: Vec<i64>,
    /// How many commits the walk gave before it.
    down: Vec<u32>,
}

/// [`Hits::committed`] of the commits found by their hash: they are the first of all, whatever their
/// date is.
const FIRST: i64 = i64::MAX;
/// [`Hits::down`] of a commit found by its hash that the graph does not show.
const OUTSIDE: u32 = u32::MAX;
/// Of one that came after the search, whose place was not counted.
const NOT_COUNTED: u32 = u32::MAX - 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitPlace {
    /// After about this many others in the graph's whole history.
    Down(usize),
    NotCounted,
    /// Found by its hash: the graph does not show it.
    Outside,
}

impl Hits {
    pub fn len(&self) -> usize {
        self.committed.len()
    }

    pub fn is_empty(&self) -> bool {
        self.committed.is_empty()
    }

    fn id(&self, at: usize) -> &[u8] {
        &self.ids[at * self.width..(at + 1) * self.width]
    }

    pub fn hash(&self, at: usize) -> String {
        hex(self.id(at))
    }

    pub fn place(&self, at: usize) -> HitPlace {
        match self.down[at] {
            OUTSIDE => HitPlace::Outside,
            NOT_COUNTED => HitPlace::NotCounted,
            down => HitPlace::Down(down as usize),
        }
    }

    /// Where the commit `hash` is among them.
    pub fn position(&self, hash: &str) -> Option<usize> {
        let id = bytes(hash)?;
        (id.len() == self.width)
            .then(|| self.ids.chunks_exact(self.width).position(|has| *has == id))
            .flatten()
    }

    fn push(&mut self, hash: &str, committed: i64, down: u32) {
        let Some(id) = bytes(hash) else { return };
        self.push_id(&id, committed, down);
    }

    fn push_id(&mut self, id: &[u8], committed: i64, down: u32) {
        if self.width == 0 {
            self.width = id.len();
        }
        if id.len() == self.width {
            self.ids.extend_from_slice(id);
            self.committed.push(committed);
            self.down.push(down);
        }
    }

    /// Those found after these.
    pub fn append(&mut self, more: &Hits) {
        if self.width == 0 {
            self.width = more.width;
        }
        self.ids.extend_from_slice(&more.ids);
        self.committed.extend_from_slice(&more.committed);
        self.down.extend_from_slice(&more.down);
    }
}

fn hex(id: &[u8]) -> String {
    let mut text = String::with_capacity(id.len() * 2);
    for byte in id {
        for digit in [byte >> 4, byte & 15] {
            text.push(char::from_digit(u32::from(digit), 16).unwrap_or('0'));
        }
    }
    text
}

fn bytes(hash: &str) -> Option<Vec<u8>> {
    let digits = hash.as_bytes();
    let digit = |b: u8| char::from(b).to_digit(16);
    (digits.len().is_multiple_of(2) && !digits.is_empty())
        .then(|| {
            digits
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u8::try_from(digit(pair[0])? * 16 + digit(pair[1])?).ok())
                .collect()
        })
        .flatten()
}

/// The history a question is asked of: that of the graph a refresh read.
#[derive(Debug, Clone)]
struct Searched {
    view: GraphView,
    /// The commits it starts from.
    tips: Vec<String>,
    /// The names on each commit: branches, tags, stashes (also by what they say).
    names: HashMap<String, Vec<String>>,
    /// Git's own commits inside the stashes: never found.
    internal: HashSet<String>,
    /// The stashes shown only if the commit they were made on is (solo): `(stash, base)`.
    if_based: Vec<(String, String)>,
}

impl Searched {
    fn of(view: &GraphView) -> Self {
        let view = view.on_its_refs();
        let soloed = matches!(view.scope, Some(Scope::Refs { .. }));
        let stashes = view.stashes.iter().filter(|_| soloed);
        Self {
            tips: view.starts(),
            names: view.names_by_commit(),
            internal: view.internal_stash_commits(),
            if_based: stashes
                .filter_map(|stash| Some((stash.hash.clone(), stash.parent_hash.clone()?)))
                .collect(),
            view,
        }
    }

    /// Whether the answer over `self` can be brought to `to` by what changed between them.
    fn differs_only_by_its_commits(&self, to: &Self) -> bool {
        self.view.path.is_none()
            && self.view.shows_as(&to.view)
            && self.view.mailmap.stamp() == to.view.mailmap.stamp()
            && self.view.cuts == to.view.cuts
    }
}

/// How a search ended, and what [`catch_up`] and [`found_rows`] go on from.
#[derive(Debug, Clone)]
pub struct SearchAnswer {
    searched: Arc<Searched>,
    /// Of the commits walked, those a stash was made on, and the stashes a branch has.
    met: HashSet<String>,
    /// The commits with the hash asked for: the first of those found, given before the walk, and where
    /// it put them ([`Self::place_the_named`]).
    by_hash: Vec<Named>,
    /// Part of the history could not be read, after what was found.
    pub error: Option<String>,
    /// The commits looked at.
    pub walked: usize,
    /// Where the dates of the history go backwards.
    skews: Skews,
}

/// A commit that begins with the hash asked for.
#[derive(Debug, Clone)]
struct Named {
    commit: Commit,
    /// [`Hits::down`].
    down: u32,
}

impl SearchAnswer {
    /// How many of the commits found are not among those the graph shows.
    pub fn outside(&self) -> usize {
        self.by_hash
            .iter()
            .filter(|one| one.down == OUTSIDE)
            .count()
    }

    /// The commits asked for by their hash were given at once, before it was known where the graph has
    /// them: `hits` says it from here on, and the rows given back, of those it does not show, do too.
    pub fn place_the_named(&self, hits: &mut Hits) -> Vec<Arc<Row>> {
        let names = Names::default();
        let mut outside = Vec::new();
        for one in &self.by_hash {
            if let Some(at) = hits.position(&one.commit.hash) {
                hits.down[at] = one.down;
            }
            if one.down == OUTSIDE {
                outside.push(names.row(one.said()));
            }
        }
        outside
    }
}

impl Named {
    /// The commit as its row says it.
    fn said(&self) -> Commit {
        let mut commit = self.commit.clone();
        if self.down == OUTSIDE {
            commit.description = OUTSIDE_THE_GRAPH.to_string();
        }
        commit
    }

    fn looked(&self) -> Looked {
        Looked {
            hash: self.commit.hash.clone(),
            committed: FIRST,
            down: self.down,
            commit: Some(self.said()),
        }
    }
}

/// What a search found since it last said.
#[derive(Debug, Default)]
pub struct Found {
    /// The first of them all, as many as the list shows: those whose row was asked for.
    pub rows: Vec<Arc<Row>>,
    pub hits: Hits,
    /// The commits looked at so far.
    pub walked: usize,
}

/// Looks at every commit `view` can show, the newest first, and gives those `query` finds to
/// `news` as they are met, each after the ones before: `list` of them with their row, the others
/// counted. A commit asked for by its hash is given first of all, before the walk comes to it. `stop` ends it at once, git too, with the error [`crate::git::exec::is_cancelled`]
/// knows.
pub fn search(
    root: &str,
    query: &CommitSearchQuery,
    view: &GraphView,
    list: usize,
    stop: &AtomicBool,
    news: &mut dyn FnMut(Found),
) -> AppResult<SearchAnswer> {
    let searched = Arc::new(Searched::of(view));
    let mut answer = SearchAnswer {
        searched: searched.clone(),
        met: HashSet::new(),
        by_hash: Vec::new(),
        error: None,
        walked: 0,
        skews: Skews::default(),
    };
    if query.finds_nothing() {
        return Ok(answer);
    }
    if let Some(why) = &view.alone_unread {
        answer.error = Some(why.clone());
        return Ok(answer);
    }
    let look = Look::new(root, query, &searched, list, stop);
    // A commit asked for by its hash is found also where the graph does not show it: reset away,
    // of a hidden branch or of another program's refs. Which ones there are is read first, and the
    // walk tells whether it goes through them.
    let mut error = match look.named() {
        Ok(commits) => {
            answer.by_hash = commits;
            None
        }
        Err(error) => Some(why(error)),
    };
    let named = answer.by_hash.iter().map(|one| one.commit.hash.clone());
    let watched: HashSet<String> = named
        .chain(
            searched
                .view
                .stashes
                .iter()
                .filter_map(|s| s.parent_hash.clone()),
        )
        .chain(searched.if_based.iter().map(|(stash, _)| stash.clone()))
        .collect();
    let look = Look { watched, ..look };
    let mut out = Given {
        news,
        look: &look,
        rows: 0,
        hits: 0,
        waiting: Found::default(),
        said: Instant::now(),
        met: HashSet::new(),
        named: HashMap::new(),
        oldest: i64::MAX,
        skews: Skews::default(),
    };
    for one in &answer.by_hash {
        out.take(one.looked());
    }
    let named = answer.by_hash.iter();
    out.named = named.map(|one| (one.commit.hash.clone(), None)).collect();
    if !out.named.is_empty() {
        out.say();
    }
    // The graph is searched also when that failed, a tag whose commit is missing: others name it.
    if let Some(said) = look.walk(&mut out) {
        error = Some(said);
    }
    if !stopped(stop) {
        let based = searched.if_based.iter();
        let based: Vec<String> = based
            // Not one a branch is on: it was walked.
            .filter(|(stash, base)| out.met.contains(base) && !out.met.contains(stash))
            .map(|(stash, _)| stash.clone())
            .collect();
        match look.these_of_the_path(&based) {
            Ok(found) => found.into_iter().for_each(|one| out.take(one)),
            Err(failed) => error = error.or(Some(why(failed))),
        }
    }
    // The handle that walked holds the objects it read, for nobody.
    crate::git::inproc::release_idle_handles();
    if stopped(stop) {
        return Err(AppError::GitError(GIT_CANCELLED.to_string()));
    }
    for one in &mut answer.by_hash {
        let hash = &one.commit.hash;
        one.down = match out.named.get(hash).copied().flatten() {
            Some(down) => down,
            None if out.met.contains(hash) => NOT_COUNTED,
            None => OUTSIDE,
        };
    }
    out.say();
    answer.walked = out.waiting.walked;
    answer.skews = out.skews;
    answer.met = out.met;
    answer.error = error;
    Ok(answer)
}

/// What was found, brought to the history of now ([`catch_up`]).
#[derive(Debug)]
pub struct CaughtUp {
    pub hits: Hits,
    /// The rows of those found now, by their hash, among the first the list shows.
    pub rows: HashMap<String, Arc<Row>>,
    /// The commits the history has no more.
    pub gone: HashSet<String>,
    pub answer: SearchAnswer,
}

/// The answer of a [`search`] over the history `view` has now: only the commits that came since
/// are looked at, and those a branch, a tag or a stash came to or left; the ones gone are taken
/// out. `shown` rows are listed. `None` when the whole history is to be searched again: another
/// scope, path or `.mailmap`, a history cut elsewhere, an answer that did not reach the end, or a
/// commit dated before its parent where what moved changes the order of others.
pub fn catch_up(
    root: &str,
    query: &CommitSearchQuery,
    (answer, hits): (&SearchAnswer, &Hits),
    view: &GraphView,
    shown: usize,
    stop: &AtomicBool,
) -> AppResult<Option<CaughtUp>> {
    let (from, to) = (&answer.searched, Arc::new(Searched::of(view)));
    if answer.error.is_some() || !from.differs_only_by_its_commits(&to) {
        return Ok(None);
    }
    let set = |tips: &[String]| tips.iter().cloned().collect::<HashSet<String>>();
    let (old_tips, new_tips) = (set(&from.tips), set(&to.tips));
    let only = |tips: &[String], others: &HashSet<String>| -> Vec<String> {
        tips.iter()
            .filter(|tip| !others.contains(*tip))
            .cloned()
            .collect()
    };
    let read = |tips: &[String], hidden: &[String]| -> AppResult<Option<(Vec<String>, bool)>> {
        let read = commits_between(root, tips, hidden, &answer.skews, stop)?;
        Ok(read.map(|read| {
            let commits = read.commits.iter().map(ToString::to_string);
            (commits.collect(), read.in_order)
        }))
    };
    // Where a commit is dated before its parent, one that comes or goes moves others in the graph.
    let Some((came, true)) = read(&only(&to.tips, &old_tips), &from.tips)? else {
        return Ok(None);
    };
    let Some((gone, true)) = read(&only(&from.tips, &new_tips), &to.tips)? else {
        return Ok(None);
    };
    let gone: HashSet<String> = gone.into_iter().collect();
    let came_set = set(&came);
    let still = |hash: &String| old_tips.contains(hash) && !gone.contains(hash);
    let here = |hash: &String| new_tips.contains(hash) || came_set.contains(hash) || still(hash);

    // What is looked at again: the names on it, or its being git's own, changed.
    let mut again: HashSet<String> = came_set.clone();
    let names = from.names.keys().chain(to.names.keys());
    again.extend(
        names
            .filter(|hash| from.names.get(*hash) != to.names.get(*hash))
            .chain(from.internal.symmetric_difference(&to.internal))
            .cloned(),
    );
    let solo: HashSet<&String> = (from.if_based.iter().chain(&to.if_based))
        .map(|(stash, _)| stash)
        .collect();
    again.extend(solo.iter().map(|stash| (*stash).clone()));
    // Not at a tip then nor now (a tag in the middle of the branch shown alone, a stash a branch goes
    // on from), nor the bases of the stashes made since: whether the history has them is asked of it, all at once.
    let bases_now = (to.view.stashes.iter()).filter_map(|stash| stash.parent_hash.as_ref());
    let asked: Vec<String> = (again.iter().chain(bases_now))
        .filter(|hash| !here(hash) && !gone.contains(*hash))
        .cloned()
        .collect::<HashSet<String>>()
        .into_iter()
        .collect();
    let Some((outside, _)) = read(&asked, &to.tips)? else {
        return Ok(None);
    };
    let outside = set(&outside);
    let asked = set(&asked);
    let here = |hash: &String| here(hash) || (asked.contains(hash) && !outside.contains(hash));
    let stashes = to.if_based.iter().map(|(stash, _)| stash.clone());
    let met: HashSet<String> = (to.view.stashes.iter())
        .filter_map(|stash| stash.parent_hash.clone())
        .chain(stashes)
        .filter(|commit| here(commit))
        .collect();
    let based = |hash: &String| {
        to.if_based
            .iter()
            .any(|(stash, base)| stash == hash && met.contains(base))
    };
    let look_at: Vec<String> = again
        .iter()
        .filter(|hash| !to.internal.contains(*hash))
        .filter(|hash| here(hash) || based(hash))
        .cloned()
        .collect();

    let look = Look::new(root, query, &to, usize::MAX, stop);
    // Those asked for by their hash are first whatever came or went, one made since among them.
    let mut by_hash = look.named()?;
    for one in &mut by_hash {
        let hash = &one.commit.hash;
        let was = (hits.position(hash)).map_or(OUTSIDE, |at| hits.down[at]);
        // In solo a stash comes and goes with the commit it was made on, and is no tip of the walk.
        let shown = match solo.contains(hash) {
            true => here(hash) || based(hash),
            false => here(hash) || (was != OUTSIDE && !gone.contains(hash)),
        };
        one.down = match shown {
            true if was < NOT_COUNTED && !came_set.contains(hash) => {
                let came = u32::try_from(came.len()).unwrap_or(u32::MAX);
                was.saturating_add(came).min(NOT_COUNTED)
            }
            true => NOT_COUNTED,
            false => OUTSIDE,
        };
    }
    let named: HashSet<String> = (by_hash.iter().map(|one| one.commit.hash.clone())).collect();
    let mut found = look.these(&look_at)?;
    found.retain(|one| !named.contains(&one.hash));
    if stopped(stop) {
        return Err(AppError::GitError(GIT_CANCELLED.to_string()));
    }
    // The stashes the history does not have are listed after it. Of the others, one listed before
    // stays where it was, and the rest go by their date: of one second, those that came are first, as
    // the walk had them, and those there already last (git's own commit inside a stash dropped).
    let (mut stashes, found): (Vec<Looked>, Vec<Looked>) =
        (found.into_iter()).partition(|one| solo.contains(&one.hash) && !here(&one.hash));
    stashes.sort_by_key(|one| (to.if_based.iter()).position(|(stash, _)| *stash == one.hash));
    let mut known: HashSet<Vec<u8>> = (found.iter())
        .filter(|one| !came_set.contains(&one.hash))
        // A stash was listed after the history, but where a branch had it.
        .filter(|one| !solo.contains(&one.hash) || answer.met.contains(&one.hash))
        .filter_map(|one| bytes(&one.hash))
        .collect();
    if !known.is_empty() {
        let listed = (0..hits.len()).filter(|at| hits.down[*at] != OUTSIDE);
        let listed: HashSet<&[u8]> = listed.map(|at| hits.id(at)).collect();
        known.retain(|id| listed.contains(id.as_slice()));
    }
    let (listed, mut found): (Vec<Looked>, Vec<Looked>) =
        (found.into_iter()).partition(|one| bytes(&one.hash).is_some_and(|id| known.contains(&id)));
    // One known but not listed (a name on it matches now) can have been walked later than its date
    // says.
    let late = |date: i64| answer.skews.on_the_way_to(date) != date;
    if (found.iter()).any(|one| !came_set.contains(&one.hash) && late(one.committed)) {
        return Ok(None);
    }
    let mut listed: HashMap<Vec<u8>, Looked> = (listed.into_iter())
        .filter_map(|one| Some((bytes(&one.hash)?, one)))
        .collect();
    let walked: HashMap<&str, usize> = (came.iter().enumerate())
        .map(|(at, hash)| (hash.as_str(), at))
        .collect();
    found.sort_by_cached_key(|one| {
        let came = walked.get(one.hash.as_str()).copied();
        let was = (came.is_none() && solo.contains(&one.hash)).then(|| hits.position(&one.hash));
        let at = (
            came.unwrap_or(usize::MAX),
            was.flatten().unwrap_or(usize::MAX),
        );
        (std::cmp::Reverse(one.committed), at, one.hash.clone())
    });
    let left_out: HashSet<Vec<u8>> = (gone.iter().chain(&again))
        .filter_map(|hash| bytes(hash))
        .collect();
    let (mut merged, mut rows) = (Hits::default(), HashMap::new());
    let mut newer = found.into_iter().peekable();
    let mut take = |one: Looked, down: u32, merged: &mut Hits| {
        merged.push(&one.hash, one.committed, down);
        if merged.len() <= shown.max(1) {
            rows.extend(one.commit.map(|commit| (one.hash, look.row(commit))));
        }
    };
    for one in &by_hash {
        take(one.looked(), one.down, &mut merged);
    }
    let later = u32::try_from(came.len()).unwrap_or(u32::MAX);
    for at in 0..hits.len() {
        let (committed, down) = (hits.committed[at], hits.down[at]);
        let looked_again = listed.remove(hits.id(at));
        if down == OUTSIDE || looked_again.is_none() && left_out.contains(hits.id(at)) {
            continue;
        }
        // Given above.
        if committed == FIRST {
            continue;
        }
        let before = |one: &Looked| match one.committed == committed {
            true => came_set.contains(&one.hash),
            false => one.committed > committed,
        };
        while let Some(one) = newer.next_if(before) {
            take(one, NOT_COUNTED, &mut merged);
        }
        let down = match down {
            NOT_COUNTED => NOT_COUNTED,
            down => down.saturating_add(later).min(NOT_COUNTED),
        };
        match looked_again {
            Some(one) => take(Looked { committed, ..one }, down, &mut merged),
            None => merged.push_id(hits.id(at), committed, down),
        }
    }
    (newer.chain(stashes)).for_each(|one| take(one, NOT_COUNTED, &mut merged));
    let walked = (answer.walked + came.len()).saturating_sub(gone.len());
    // A stash a branch left is still shown with the commit it was made on.
    let gone = gone.into_iter().filter(|hash| !based(hash)).collect();
    Ok(Some(CaughtUp {
        hits: merged,
        rows,
        answer: SearchAnswer {
            searched: to.clone(),
            met,
            by_hash,
            error: None,
            walked,
            skews: answer.skews.clone(),
        },
        gone,
    }))
}

/// The rows of `hits[range]`, found in `view`, read again by their hash: a page of the list, without a
/// search.
pub fn found_rows(
    root: &str,
    query: &CommitSearchQuery,
    view: &GraphView,
    hits: &Hits,
    range: std::ops::Range<usize>,
) -> AppResult<Vec<Arc<Row>>> {
    let never = AtomicBool::new(false);
    let searched = Searched::of(view);
    let look = Look::new(root, query, &searched, usize::MAX, &never);
    let wanted: Vec<String> = range.clone().map(|at| hits.hash(at)).collect();
    let mut rows: HashMap<String, Arc<Row>> = look
        .rows_of(&wanted)?
        .into_iter()
        .map(|row| (row.hash.clone(), row))
        .collect();
    range
        .zip(wanted)
        .map(|(at, hash)| {
            let mut row = (rows.remove(&hash)).ok_or_else(|| {
                AppError::General(format!("the commit {hash} is not there any more"))
            })?;
            if hits.place(at) == HitPlace::Outside {
                Arc::make_mut(&mut row).description = OUTSIDE_THE_GRAPH.to_string();
            }
            Ok(row)
        })
        .collect()
}

fn why(error: AppError) -> String {
    crate::unread::why_of(error)
}

fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed)
}

/// The gits of searches that are still running ([`wait_for_its_git`]).
static GITS: AtomicUsize = AtomicUsize::new(0);

/// Waits for the gits of the searches stopped to be over, until `until`: as the window closes, where
/// they would go on without it.
pub fn wait_for_its_git(until: Instant) {
    while GITS.load(Ordering::Relaxed) > 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Runs git on a thread of its own and gives what it writes to `on_output`. Once `stop` is set it
/// returns, without waiting for git to end: on Windows a process alone takes 50 ms and more to
/// start, and can't be stopped before.
fn git_until(
    root: &str,
    args: Vec<String>,
    input: String,
    stop: &AtomicBool,
    on_output: &mut dyn FnMut(&[u8]),
) -> AppResult<()> {
    enum Said {
        Wrote(Vec<u8>),
        Ended(AppResult<()>),
    }
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            GITS.fetch_sub(1, Ordering::Relaxed);
        }
    }
    if stopped(stop) {
        return Ok(());
    }
    let (said, news) = mpsc::sync_channel(16);
    let (root, over) = (root.to_string(), Arc::new(AtomicBool::new(false)));
    let ended = over.clone();
    GITS.fetch_add(1, Ordering::Relaxed);
    let running = Running;
    std::thread::Builder::new()
        .name("ctrlgit-search-git".into())
        .spawn(move || {
            let _running = running;
            let result = git_exec_stream_until(
                &root,
                &args,
                &[],
                Some(input.as_bytes()),
                &|| ended.load(Ordering::Relaxed),
                &mut |written| {
                    let _ = said.send(Said::Wrote(written.to_vec()));
                },
            );
            let _ = said.send(Said::Ended(result));
        })?;
    loop {
        match news.recv_timeout(Duration::from_millis(5)) {
            Ok(Said::Wrote(written)) => on_output(&written),
            Ok(Said::Ended(result)) => return result,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(AppError::General("reading from git failed".to_string()));
            }
        }
        if stopped(stop) {
            over.store(true, Ordering::Relaxed);
            return Ok(());
        }
    }
}

/// `git rev-list <tips> --not <hidden>`, in the order of the walk; `in_order`, as
/// [`crate::git::inproc_walk::Between`]. `None` where git reads the history and the dates of
/// `hidden`'s go backwards somewhere (`skews`): git is wrong of those.
fn commits_between(
    root: &str,
    tips: &[String],
    hidden: &[String],
    skews: &Skews,
    stop: &AtomicBool,
) -> AppResult<Option<Between>> {
    let nothing = Between {
        commits: Vec::new(),
        in_order: true,
    };
    if tips.is_empty() {
        return Ok(Some(nothing));
    }
    match crate::git::inproc_state::commits_not_in(root, tips, hidden, skews, stop) {
        Ok(commits) => return Ok(Some(commits)),
        Err(_) if stopped(stop) => return Err(AppError::GitError(GIT_CANCELLED.to_string())),
        Err(error) => log::debug!("in-process rev-list fell back to git: {error}"),
    }
    if !skews.is_empty() {
        return Ok(None);
    }
    let input: String = (tips.iter().map(|tip| format!("{tip}\n")))
        .chain(hidden.iter().map(|tip| format!("^{tip}\n")))
        .collect();
    let mut out = Vec::new();
    let args = [
        "rev-list",
        "--ignore-missing",
        "--timestamp",
        "--parents",
        "--boundary",
        "--stdin",
    ]
    .map(str::to_string);
    git_until(root, args.to_vec(), input, stop, &mut |bytes| {
        out.extend_from_slice(bytes);
    })?;
    let out = String::from_utf8_lossy(&out);
    // `<date> <commit> <parents>`, the commits hidden that are a parent of these after them, with a
    // dash before their id.
    let mut dates: HashMap<&str, i64> = HashMap::new();
    let mut commits: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in out.lines() {
        let mut words = line.split(' ');
        let (Some(date), Some(id)) = (words.next(), words.next()) else {
            continue;
        };
        dates.insert(id.trim_start_matches('-'), date.parse().unwrap_or(0));
        if !id.starts_with('-') {
            commits.push((id, words.collect()));
        }
    }
    let in_order = commits
        .iter()
        .all(|(id, parents)| parents.iter().all(|p| dates.get(p) <= dates.get(id)));
    let ids = commits
        .iter()
        .map(|(id, _)| gix::ObjectId::from_hex(id.as_bytes()));
    Ok(Some(Between {
        commits: (ids.collect::<Result<_, _>>()).map_err(|e| AppError::General(e.to_string()))?,
        in_order,
    }))
}

/// A commit found.
struct Looked {
    hash: String,
    committed: i64,
    down: u32,
    /// Made while the list still wants rows.
    commit: Option<Commit>,
}

/// What a commit says, from its object or from git: the same for the comparison.
struct Fields<'a> {
    hash: &'a str,
    parents: Vec<String>,
    author: &'a str,
    email: &'a str,
    mapped: Option<(&'a str, &'a str)>,
    date: i64,
    committed: i64,
    subject: &'a str,
    body: &'a str,
}

/// The commits of a block, in the order of the walk.
struct Block {
    number: usize,
    /// How many the walk gave before it.
    first: usize,
    commits: Vec<(gix::ObjectId, Vec<u8>)>,
}

/// What a block had.
struct Compared {
    /// The committer's date of each, in the order of the walk.
    dates: Vec<i64>,
    /// In that order too, each after `first` of the walk.
    found: Vec<Looked>,
    first: usize,
    met: Vec<String>,
}

/// The dates of the commits git gave, by the start of their id: each is told from its parents' where
/// the walk goes by the two, whichever is first.
#[derive(Default)]
struct Dates {
    given: HashMap<u64, i64>,
    /// The parents not come to yet, with the oldest of their children.
    awaited: HashMap<u64, i64>,
}

impl Dates {
    fn walked(&mut self, fields: &Fields, skews: &mut Skews) {
        let key = |hash: &str| u64::from_str_radix(hash.get(..16)?, 16).ok();
        let (Some(own), date) = (key(fields.hash), fields.committed) else {
            return;
        };
        if let Some(child) = self.awaited.remove(&own) {
            skews.note(child, date);
        }
        self.given.insert(own, date);
        for parent in fields.parents.iter().filter_map(|parent| key(parent)) {
            match self.given.get(&parent) {
                Some(given) => skews.note(date, *given),
                None => {
                    let oldest = self.awaited.entry(parent).or_insert(date);
                    *oldest = date.min(*oldest);
                }
            }
        }
    }
}

/// Where a search's findings go: to the window, in the order of the walk.
struct Given<'a, 'b> {
    news: &'a mut dyn FnMut(Found),
    look: &'a Look<'b>,
    /// Given so far.
    rows: usize,
    hits: usize,
    waiting: Found,
    said: Instant,
    /// The commits watched that were walked ([`Look::watched`]).
    met: HashSet<String>,
    /// The commits given first, by their hash, and where the walk came to them.
    named: HashMap<String, Option<u32>>,
    /// The oldest date the walk came by.
    oldest: i64,
    /// [`SearchAnswer::skews`].
    skews: Skews,
}

impl Given<'_, '_> {
    fn take(&mut self, one: Looked) {
        if let Some(down) = self.named.get_mut(&one.hash) {
            *down = Some(one.down);
            return;
        }
        self.waiting.hits.push(&one.hash, one.committed, one.down);
        // The rows are those of the first found: none after one without.
        if self.rows == self.hits
            && self.rows < self.look.list
            && let Some(commit) = one.commit
        {
            self.waiting.rows.push(self.look.row(commit));
            self.rows += 1;
            self.look.listed.store(self.rows, Ordering::Relaxed);
        }
        self.hits += 1;
    }

    fn block(&mut self, block: Compared) {
        self.waiting.walked += block.dates.len();
        self.met.extend(block.met);
        let first = self.hits == 0 && !block.found.is_empty();
        let mut found = block.found.into_iter().peekable();
        for (at, date) in block.dates.into_iter().enumerate() {
            self.oldest = self.oldest.min(date);
            while let Some(mut one) = found.next_if(|one| one.down as usize == block.first + at) {
                one.committed = self.oldest;
                self.take(one);
            }
        }
        if first || self.said.elapsed() >= NEWS_EVERY {
            self.say();
        }
    }

    fn say(&mut self) {
        let walked = self.waiting.walked;
        (self.news)(std::mem::take(&mut self.waiting));
        self.waiting.walked = walked;
        self.said = Instant::now();
    }
}

/// How the commits are looked at, by every thread of a search.
struct Look<'a> {
    root: &'a str,
    query: &'a CommitSearchQuery,
    searched: &'a Searched,
    list: usize,
    /// The rows given so far: past [`Self::list`] none is made.
    listed: AtomicUsize,
    stop: &'a AtomicBool,
    /// The commits to say whether the walk met.
    watched: HashSet<String>,
    /// The git processes started for texts only git converts.
    asked_git: AtomicUsize,
    names: Names,
}

impl<'a> Look<'a> {
    fn new(
        root: &'a str,
        query: &'a CommitSearchQuery,
        searched: &'a Searched,
        list: usize,
        stop: &'a AtomicBool,
    ) -> Self {
        Self {
            root,
            query,
            searched,
            list,
            listed: AtomicUsize::new(0),
            stop,
            watched: HashSet::new(),
            asked_git: AtomicUsize::new(0),
            names: Names::default(),
        }
    }

    fn row(&self, commit: Commit) -> Arc<Row> {
        self.names.row(commit)
    }

    /// The commit `fields` say, when the question finds it.
    fn at(&self, fields: &Fields, down: usize) -> Option<Looked> {
        if self.searched.internal.contains(fields.hash) {
            return None;
        }
        let commit = self.searched_commit(fields);
        self.query.matches(&commit).then(|| Looked {
            hash: fields.hash.to_string(),
            committed: fields.committed,
            down: u32::try_from(down).unwrap_or(NOT_COUNTED).min(NOT_COUNTED),
            commit: (self.listed.load(Ordering::Relaxed) < self.list)
                .then(|| self.commit(fields, &commit)),
        })
    }

    fn searched_commit<'f>(&'f self, fields: &'f Fields) -> SearchedCommit<'f> {
        SearchedCommit {
            hash: fields.hash,
            subject: fields.subject,
            author: fields.author,
            email: fields.email,
            date: fields.date,
            mapped: fields.mapped,
            body: fields.body,
            refs: (self.searched.names.get(fields.hash)).map_or(&[], Vec::as_slice),
        }
    }

    fn commit(&self, fields: &Fields, commit: &SearchedCommit) -> Commit {
        Commit {
            hash: fields.hash.to_string(),
            parents: fields.parents.clone(),
            author: fields.author.to_string(),
            email: fields.email.to_string(),
            date: fields.date,
            subject: fields.subject.to_string(),
            description: (self.query.found_in(commit))
                .unwrap_or_else(|| description_preview(fields.body)),
        }
    }

    /// Looks at the whole history; why it did not reach the end.
    fn walk(&self, out: &mut Given) -> Option<String> {
        let from = match self.searched.view.path {
            Some(_) => 0,
            None => match self.walk_in_process(out) {
                Ok((missing, skews)) => {
                    out.skews = skews;
                    return missing;
                }
                Err(from) => from,
            },
        };
        if stopped(self.stop) {
            return None;
        }
        let mut args = vec!["--ignore-missing".to_string()];
        // The dates of those before are not at hand.
        let mut skews = match from {
            0 => Skews::default(),
            _ => Skews::everywhere(),
        };
        if from > 0 {
            args.push(format!("--skip={from}"));
        }
        let mut dates = Dates::default();
        let mut down = from;
        let ended = self.log(&args, &self.searched.tips, &mut |fields| {
            let met = self.watched.contains(fields.hash);
            dates.walked(fields, &mut skews);
            out.block(Compared {
                dates: vec![fields.committed],
                first: down,
                found: self.at(fields, down).into_iter().collect(),
                met: met.then(|| fields.hash.to_string()).into_iter().collect(),
            });
            down += 1;
        });
        out.skews = skews;
        ended.err().map(why)
    }

    /// [`Self::walk`] without git: what of the history is missing, or how many commits were
    /// looked at before one only git reads.
    fn walk_in_process(&self, out: &mut Given) -> Result<(Option<String>, Skews), usize> {
        let declined = |error: String| -> usize {
            log::debug!("in-process search fell back to git: {error}");
            0
        };
        let mut walk = LogWalk::of_commits(self.root, &self.searched.tips).map_err(declined)?;
        let over = AtomicBool::new(false);
        let ended = || over.load(Ordering::Relaxed) || stopped(self.stop);
        std::thread::scope(|scope| {
            let (to_compare, blocks) = mpsc::sync_channel::<Block>(4 * COMPARING);
            let blocks = Arc::new(Mutex::new(blocks));
            let (done, compared) = mpsc::channel::<(usize, Result<Compared, usize>)>();
            let walker = scope.spawn(|| {
                let to_compare = to_compare;
                let (mut number, mut first) = (0, 0);
                let repo = crate::git::inproc::open(self.root).map_err(declined)?;
                loop {
                    let size = BLOCK.min(16 << number.min(8));
                    let mut commits = Vec::with_capacity(size);
                    let read = walk.next_raw(&repo, size, &mut commits, &ended);
                    let (count, whole) = (commits.len(), commits.len() == size);
                    let block = Block {
                        number,
                        first,
                        commits,
                    };
                    let sent = to_compare.send(block).is_ok();
                    first += count;
                    number += 1;
                    if let Err(error) = read {
                        log::debug!("in-process search goes on with git: {error}");
                        return Err(first);
                    }
                    if !sent || !whole || ended() {
                        return Ok((walk.missing_said(), walk.skews));
                    }
                }
            });
            for _ in 0..COMPARING {
                let (blocks, done) = (blocks.clone(), done.clone());
                scope.spawn(move || {
                    loop {
                        let next = blocks
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .recv();
                        let Ok(block) = next else { return };
                        if stopped(self.stop) {
                            return;
                        }
                        let result = self.compare(&block).map_err(|error| {
                            log::debug!("in-process search goes on with git: {error}");
                            block.first
                        });
                        if done.send((block.number, result)).is_err() {
                            return;
                        }
                    }
                });
            }
            drop((blocks, done));
            // In the order of the walk, whichever thread was first.
            let (mut next, mut early) = (0, BTreeMap::new());
            let mut git_from = None;
            'blocks: for (number, result) in compared {
                early.insert(number, result);
                while let Some(result) = early.remove(&next) {
                    match result {
                        Ok(block) => out.block(block),
                        Err(from) => {
                            git_from = Some(from);
                            over.store(true, Ordering::Relaxed);
                            break 'blocks;
                        }
                    }
                    next += 1;
                }
                if stopped(self.stop) {
                    break;
                }
            }
            // Those given are not to be given again.
            let walked = walker.join().unwrap_or(Err(out.waiting.walked));
            match git_from {
                Some(from) => Err(from),
                None => walked,
            }
        })
    }

    fn compare(&self, block: &Block) -> AppResult<Compared> {
        let mut compared = Compared {
            dates: vec![0; block.commits.len()],
            first: block.first,
            found: Vec::new(),
            met: Vec::new(),
        };
        self.read_each(&block.commits, &mut |at, fields| {
            if self.watched.contains(fields.hash) {
                compared.met.push(fields.hash.to_string());
            }
            compared.dates[at] = fields.committed;
            compared.found.extend(self.at(fields, block.first + at));
        })?;
        compared.found.sort_by_key(|one| one.down);
        Ok(compared)
    }

    /// What each of `commits` says, with its place among them: from its object, or all together
    /// from git for those in an encoding only git converts.
    fn read_each(
        &self,
        commits: &[(gix::ObjectId, Vec<u8>)],
        each: &mut dyn FnMut(usize, &Fields),
    ) -> AppResult<()> {
        let mut left_to_git = Vec::new();
        let wrong = |error: String| AppError::General(error);
        for (at, (id, data)) in commits.iter().enumerate() {
            let hash = id.to_string();
            let Some(text) = CommitText::of(data) else {
                left_to_git.push((hash, at));
                continue;
            };
            let commit = gix::objs::CommitRef::from_bytes(data, id.kind())
                .map_err(|error| wrong(error.to_string()))?;
            let author = commit.author().map_err(|error| wrong(error.to_string()))?;
            let committer = commit
                .committer()
                .map_err(|error| wrong(error.to_string()))?;
            let (name, email) = (
                lossy(&text.text(author.name)),
                lossy(&text.text(author.email)),
            );
            let mapped = self.searched.view.mailmap.mapped(&name, &email);
            // git reads a commit as far as a NUL.
            let end = commit.message.find_byte(0).unwrap_or(commit.message.len());
            let message = text.text(&commit.message[..end]);
            each(
                at,
                &Fields {
                    hash: &hash,
                    parents: commit.parents().map(|id| id.to_string()).collect(),
                    author: &name,
                    email: &email,
                    mapped: mapped.as_ref().map(|(name, email)| (&**name, &**email)),
                    date: author.seconds(),
                    committed: sorted_as(committer.seconds()),
                    subject: &subject(message.as_ref()),
                    body: &message_body(message.as_ref()),
                },
            );
        }
        if left_to_git.is_empty() {
            return Ok(());
        }
        if self.asked_git.fetch_add(1, Ordering::Relaxed) >= TEXTS_FROM_GIT {
            return Err(wrong(
                "many commits in an encoding git converts".to_string(),
            ));
        }
        let places: HashMap<String, usize> = left_to_git.into_iter().collect();
        let ids: Vec<String> = places.keys().cloned().collect();
        self.log(&[NO_WALK.to_string()], &ids, &mut |fields| {
            if let Some(at) = places.get(fields.hash) {
                each(*at, fields);
            }
        })
    }

    /// Those of the commits `ids` the question finds.
    fn these(&self, ids: &[String]) -> AppResult<Vec<Looked>> {
        let mut found = Vec::new();
        self.read_these(ids, &mut |fields| {
            found.extend(self.at(fields, NOT_COUNTED as usize));
        })?;
        Ok(found)
    }

    /// [`Self::these`], under a path only those that change something of it, as the graph shows them.
    fn these_of_the_path(&self, ids: &[String]) -> AppResult<Vec<Looked>> {
        if ids.is_empty() || self.searched.view.path.is_none() {
            return self.these(ids);
        }
        let mut found = Vec::new();
        let path = self.searched.view.path.as_deref();
        let mut args = vec![NO_WALK.to_string()];
        if self.searched.view.first_parent {
            // What a merge, as a stash is, changes of its first parent.
            args.push("--first-parent".to_string());
        }
        self.log_of(&args, ids, path, &mut |fields| {
            found.extend(self.at(fields, NOT_COUNTED as usize));
        })?;
        Ok(found)
    }

    /// The rows of the commits `ids`, found before.
    fn rows_of(&self, ids: &[String]) -> AppResult<Vec<Arc<Row>>> {
        let mut rows = Vec::new();
        self.read_these(ids, &mut |fields| {
            rows.push(self.row(self.commit(fields, &self.searched_commit(fields))));
        })?;
        Ok(rows)
    }

    fn read_these(&self, ids: &[String], each: &mut dyn FnMut(&Fields)) -> AppResult<()> {
        if ids.is_empty() {
            return Ok(());
        }
        match crate::git::inproc_state::raw_commits(self.root, ids) {
            Ok(commits) => self.read_each(&commits, &mut |_, fields| each(fields)),
            Err(error) => {
                log::debug!("in-process read of commits fell back to git: {error}");
                self.log(&[NO_WALK.to_string()], ids, each)
            }
        }
    }

    /// The commits the repository has for the hash asked for, when it is one or the start of one, a
    /// tag's commit too: the files and folders of that name are passed over. Where the graph has them
    /// is not known yet.
    fn named(&self) -> AppResult<Vec<Named>> {
        let asked = self.query.only_a_hash();
        let Some(hash) = asked.filter(|hash| hash.len() >= LOST_HASH_CHARS) else {
            return Ok(Vec::new());
        };
        let mut commits = Vec::new();
        let mut each = |fields: &Fields| {
            commits.push(Named {
                commit: self.commit(fields, &self.searched_commit(fields)),
                down: NOT_COUNTED,
            });
        };
        let read = crate::git::inproc::enabled()
            .then(|| crate::git::inproc_state::commits_beginning(self.root, hash));
        match read {
            Some(Ok(ids)) => self.read_these(&ids, &mut each)?,
            other => {
                if let Some(Err(error)) = other {
                    log::debug!("in-process read of a commit by its id fell back to git: {error}");
                }
                let out = git_exec(self.root, &["rev-parse", &format!("--disambiguate={hash}")])?;
                let ids: Vec<String> = out.lines().map(|line| line.trim().to_string()).collect();
                if !ids.is_empty() {
                    self.log(&[NO_WALK.to_string()], &ids, &mut each)?;
                }
            }
        }
        Ok(commits)
    }

    /// Each commit `git log <args>` lists from `tips`, as it writes them.
    fn log(
        &self,
        args: &[String],
        tips: &[String],
        each: &mut dyn FnMut(&Fields),
    ) -> AppResult<()> {
        // The commits asked for one by one are read whatever they change.
        let walks = !args.iter().any(|arg| arg == NO_WALK);
        let path = self.searched.view.path.as_deref().filter(|_| walks);
        self.log_of(args, tips, path, each)
    }

    fn log_of(
        &self,
        args: &[String],
        tips: &[String],
        path: Option<&str>,
        each: &mut dyn FnMut(&Fields),
    ) -> AppResult<()> {
        let mut log = vec![
            "log".to_string(),
            "-z".to_string(),
            "--encoding=UTF-8".to_string(),
            format!("--format={SEARCH_FORMAT}"),
        ];
        log.extend(args.iter().cloned());
        log.push("--stdin".to_string());
        if let Some(path) = path {
            log.extend(["--".to_string(), path.to_string()]);
        }
        let input: String = tips.iter().map(|tip| format!("{tip}\n")).collect();
        // The end of the last piece git wrote, whose commit is not whole yet.
        let mut rest: Vec<u8> = Vec::new();
        let mut one = |record: &[u8]| {
            let record = String::from_utf8_lossy(record);
            if let Some(fields) = fields_of(record.trim_start_matches('\n')) {
                each(&fields);
            }
        };
        let ended = git_until(self.root, log, input, self.stop, &mut |written| {
            let mut written = written;
            while let Some(end) = written.iter().position(|b| *b == 0) {
                if stopped(self.stop) {
                    return;
                }
                if rest.is_empty() {
                    one(&written[..end]);
                } else {
                    rest.extend_from_slice(&written[..end]);
                    one(&rest);
                    rest.clear();
                }
                written = &written[end + 1..];
            }
            rest.extend_from_slice(written);
        });
        if ended.is_ok() && !rest.is_empty() && !stopped(self.stop) {
            one(&rest);
        }
        ended
    }
}

/// `%b` as git writes it.
fn message_body(message: &gix::bstr::BStr) -> String {
    lossy(body_without_leading_blank_lines(message).as_bstr())
}

/// A commit as [`SEARCH_FORMAT`] writes it.
fn fields_of(record: &str) -> Option<Fields<'_>> {
    let mut fields = record.splitn(SEARCH_FIELDS, FIELD_SEP);
    let mut field = || fields.next().unwrap_or_default();
    let (hash, parents) = (field(), field());
    let (author, email, name, address) = (field(), field(), field(), field());
    let (date, committed, subject, body) = (field(), field(), field(), field());
    (!hash.is_empty()).then(|| Fields {
        hash,
        parents: parents.split_whitespace().map(str::to_string).collect(),
        author,
        email,
        mapped: ((name, address) != (author, email)).then_some((name, address)),
        date: date.parse().unwrap_or(0),
        // git writes none for a date before 1970, which it sorts first.
        committed: committed.parse().unwrap_or(sorted_as(-1)),
        subject,
        body,
    })
}
