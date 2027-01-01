//! The commits the graph shows, in the order of its rows, shared by the reads of a repository: a
//! refresh gives again the ones it has instead of reading and keeping them twice.
//!
//! What makes that safe goes with the rows, so no caller has to remember it:
//! - a row is given again only when the walk in process read it from its object ([`WalkedAt`]). git
//!   writes other parents for the same commit where the history is cut or filtered (a path, a
//!   shallow clone, grafts, `git replace`), and a walk that followed them would miss commits;
//! - a whole list is given again only for the very history it was read of ([`HistoryRead`]), and
//!   changing it in any way but adding the page that follows forgets which one that was.

use crate::types::Row;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// Where the walk in process put a commit: the date of its committer, as git sorts it. Unknown of a
/// row git gave, which is then never given again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkedAt(i64);

/// No commit's: [`crate::git::inproc_walk::sorted_as`] gives none before 1970.
const BY_GIT: i64 = i64::MIN;

impl Default for WalkedAt {
    fn default() -> Self {
        Self(BY_GIT)
    }
}

impl WalkedAt {
    /// Public for a test of the window to call a row of git's one of the walk's.
    #[doc(hidden)]
    pub fn at(date: i64) -> Self {
        Self(date)
    }

    pub fn is_known(self) -> bool {
        self.known().is_some()
    }

    pub(crate) fn known(self) -> Option<i64> {
        (self.0 != BY_GIT).then_some(self.0)
    }
}

/// What the rows of a full read depend on, besides the objects, which never change: another one, and
/// the history is walked again. Taken before the walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HistoryKey {
    pub root: String,
    /// `HEAD`, the references, the stashes and the settings, as their files are.
    pub fingerprint: u64,
    /// The commits the references, `HEAD` and the stashes were read at: two writes in one tick of a
    /// coarse clock leave the files' dates the same.
    pub tips: u64,
    /// A shallow clone, grafts, replaced objects ([`crate::types::RepoState::cuts`]).
    pub cuts: u64,
    /// The revisions and the options walked.
    pub git_args: Vec<String>,
    pub git_stdin: String,
    /// git's own commits inside the stashes, left out.
    pub internal: Vec<String>,
    pub lookahead: usize,
}

/// The read a list of rows is of, the pages after it included.
#[derive(Debug)]
pub(crate) struct HistoryRead {
    pub key: HistoryKey,
    pub names: crate::repo::Names,
}

/// The rows of the graph. A copy shares them.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Rows {
    list: Arc<Vec<Arc<Row>>>,
    #[serde(skip)]
    read: Option<Arc<HistoryRead>>,
}

impl Rows {
    pub(crate) fn of_a_read(list: Vec<Arc<Row>>, read: Option<HistoryRead>) -> Self {
        Self {
            list: Arc::new(list),
            read: read.map(Arc::new),
        }
    }

    pub(crate) fn read(&self) -> Option<&HistoryRead> {
        self.read.as_deref()
    }

    /// Whether these are the rows of the same read as `other`, one of the two perhaps with more pages
    /// after it: the history did not move between them.
    pub fn same_history(&self, other: &Self) -> bool {
        match (&self.read, &other.read) {
            (Some(read), Some(other)) => Arc::ptr_eq(read, other),
            _ => false,
        }
    }

    /// Whether these are the very rows of `other`, each the same one in memory: what was made of them
    /// is of these too.
    pub fn are_those(&self, other: &Self) -> bool {
        self.len() == other.len() && self.go_on_from(other)
    }

    /// Whether the rows of `first` are the first of these, each the same one in memory.
    pub fn go_on_from(&self, first: &Self) -> bool {
        Arc::ptr_eq(&self.list, &first.list)
            || self.len() >= first.len()
                && (self.iter().zip(first)).all(|(row, other)| Arc::ptr_eq(row, other))
    }

    /// Adds the page that follows these rows. Where another copy is about (a refresh under way) the
    /// list is copied, not the commits.
    pub fn append(&mut self, page: Vec<Arc<Row>>) {
        Arc::make_mut(&mut self.list).extend(page);
    }

    /// The history goes on past these rows and could not be read there (a commit that is missing, a disk
    /// that did not answer): it may be at the next read, and no reference moves, so they are not given
    /// again as the whole of it.
    pub fn cut_short(&mut self) {
        self.read = None;
    }

    /// The first `count` rows, for themselves.
    pub fn first_ones(&self, count: usize) -> Self {
        self.iter().take(count).cloned().collect()
    }

    /// The list, to change it: it is of no read of the history after.
    pub fn edit(&mut self) -> &mut Vec<Arc<Row>> {
        self.read = None;
        Arc::make_mut(&mut self.list)
    }
}

impl std::ops::Deref for Rows {
    type Target = [Arc<Row>];

    fn deref(&self) -> &Self::Target {
        &self.list
    }
}

impl From<Vec<Arc<Row>>> for Rows {
    fn from(list: Vec<Arc<Row>>) -> Self {
        Self::of_a_read(list, None)
    }
}

impl From<Vec<Row>> for Rows {
    fn from(rows: Vec<Row>) -> Self {
        rows.into_iter().map(Arc::new).collect()
    }
}

impl FromIterator<Arc<Row>> for Rows {
    fn from_iter<I: IntoIterator<Item = Arc<Row>>>(rows: I) -> Self {
        Self::of_a_read(rows.into_iter().collect(), None)
    }
}

impl<'a> IntoIterator for &'a Rows {
    type Item = &'a Arc<Row>;
    type IntoIter = std::slice::Iter<'a, Arc<Row>>;

    fn into_iter(self) -> Self::IntoIter {
        self.list.iter()
    }
}

/// What the window shows when it asks for a refresh, for the read not to begin from nothing.
#[derive(Debug, Clone, Default)]
pub struct Shown {
    /// The rows of the graph, those behind the commits of a search included.
    pub rows: Rows,
    pub has_more: bool,
    /// Where they end: the commits read past them.
    pub history: Option<crate::repo::HistoryCursor>,
}

impl Shown {
    /// The commits a read of `limit` rows can have at hand: the first rows, and those read past them.
    pub(crate) fn known(&self, limit: usize) -> Known {
        let past = self
            .history
            .iter()
            .flat_map(|cursor| cursor.past_the_rows());
        Known::of(self.rows.iter().take(limit), past)
    }
}

/// The commits a walk has at hand, by their id.
#[derive(Default)]
pub(crate) struct Known(HashMap<gix::ObjectId, Arc<Row>>);

impl Known {
    /// Those of `rows` and `past` that a walk in process read.
    fn of<'a>(
        rows: impl ExactSizeIterator<Item = &'a Arc<Row>>,
        past: impl Iterator<Item = &'a Arc<Row>>,
    ) -> Self {
        let mut known = HashMap::with_capacity(rows.len());
        known.extend(rows.chain(past).filter_map(|row| {
            row.walked_at.known()?;
            let id = gix::ObjectId::from_hex(row.hash.as_bytes()).ok()?;
            Some((id, row.clone()))
        }));
        Self(known)
    }

    /// The commit `id` and the date the walk sorts it by.
    pub fn get(&self, id: &gix::ObjectId) -> Option<(&Arc<Row>, i64)> {
        let row = self.0.get(id)?;
        Some((row, row.walked_at.known()?))
    }
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

    use super::*;
    use crate::types::RepoState;

    fn row(hash: &str) -> Arc<Row> {
        Arc::new(Row {
            hash: hash.to_string(),
            parents: Vec::new(),
            author: "".into(),
            email: "".into(),
            date: 0,
            subject: String::new(),
            description: String::new(),
            walked_at: WalkedAt::default(),
        })
    }

    fn read() -> HistoryRead {
        HistoryRead {
            key: HistoryKey {
                root: "/repo".into(),
                fingerprint: 1,
                tips: 1,
                cuts: 1,
                git_args: Vec::new(),
                git_stdin: String::new(),
                internal: Vec::new(),
                lookahead: 1,
            },
            names: crate::repo::Names::default(),
        }
    }

    /// *Previous File* and *Next File* went by a copy of the whole state, every commit loaded in it: a
    /// copy has the list itself.
    #[test]
    fn diff_step_file__a_copy_of_the_state_copies_no_commit() {
        let state = RepoState {
            rows: vec![row("a"), row("b")].into(),
            ..RepoState::default()
        };
        let copy = state.clone();
        assert_eq!(copy.rows.as_ptr(), state.rows.as_ptr());
    }

    /// Which read a list is of goes with it, and is lost by whatever changes it but a page more.
    #[test]
    fn repo_refresh__a_list_changed_is_of_no_read() {
        let rows = Rows::of_a_read(vec![row("a"), row("b")], Some(read()));
        assert!(rows.same_history(&rows.clone()));
        let mut paged = rows.clone();
        paged.append(vec![row("c")]);
        assert!(paged.same_history(&rows));
        assert_eq!(
            (rows.len(), paged.len()),
            (2, 3),
            "the other copy is as it was"
        );
        let again = Rows::of_a_read(rows.to_vec(), Some(read()));
        assert!(!again.same_history(&rows), "read twice, with the same key");
        let mut edited = rows.clone();
        edited.edit().pop();
        assert!(!edited.same_history(&rows));
        assert!(!rows.first_ones(2).same_history(&rows));
        let mut cut = rows.clone();
        cut.cut_short();
        assert!(!cut.same_history(&rows));
        assert!(!Rows::default().same_history(&Rows::default()));
    }

    /// What was made of some rows is of others only when they are the same ones in memory: not of rows
    /// with the same ids read again.
    #[test]
    fn graph_show__rows_are_those_of_another_list_one_by_one() {
        let rows = Rows::from(vec![row("a"), row("b")]);
        let copy: Rows = rows.iter().cloned().collect();
        assert!(copy.are_those(&rows) && rows.clone().are_those(&rows));
        let mut paged = rows.clone();
        paged.append(vec![row("c")]);
        assert!(paged.go_on_from(&rows) && !rows.go_on_from(&paged));
        assert!(!paged.are_those(&rows));
        let again = Rows::from(vec![row("a"), row("b")]);
        assert!(!again.are_those(&rows) && !again.go_on_from(&rows));
        assert!(rows.go_on_from(&Rows::default()));
    }

    /// Only a commit the walk in process read is at hand for it.
    #[test]
    fn repo_refresh__a_row_of_git_is_not_at_hand() {
        let hash = |digit: &str| digit.repeat(40);
        let walked = Arc::new(Row {
            walked_at: WalkedAt::at(7),
            ..Row::clone(&row(&hash("a")))
        });
        let shown = Shown {
            rows: vec![walked, row(&hash("b"))].into(),
            ..Shown::default()
        };
        let known = shown.known(10);
        let id = |digit: &str| gix::ObjectId::from_hex(hash(digit).as_bytes()).expect("an id");
        assert_eq!(known.get(&id("a")).map(|(_, date)| date), Some(7));
        assert!(known.get(&id("b")).is_none());
        assert!(shown.known(0).get(&id("a")).is_none(), "past the rows read");
    }
}
