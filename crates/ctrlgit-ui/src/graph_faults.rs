//! Faults put into the graph on purpose, one at a time, to show that the proof of the graph drawn
//! (`app/e2e_tests/graph_shown.rs`) sees them: built only for the tests, so the app has none. A new
//! way of reading or drawing the graph adds the fault it could have here, and the test
//! `graph_lanes__the_proof_sees_every_fault` runs it.

use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// A page of commits that comes after the rows were read again is appended all the same.
    LatePage,
    /// A full read loses one of its rows.
    RowLost,
    /// A row of a full read has another commit for its first parent.
    OtherParent,
    /// The rows are read again and the graph is not told: it keeps the lines it had, unless its
    /// own check (the count of the rows, the first one, `HEAD`, the row of the changes) says no.
    OldLines,
    /// [`Self::OldLines`], with the graph's own check off too.
    OldLinesUnchecked,
    /// The lines are right, and the window leaves one of each row's out.
    LineNotPainted,
    /// The history moved, and the rows of before are kept until the refresh after this one.
    OldRowsOnce,
    /// A full read, one in four, brings only the first rows, and drops the pages loaded.
    PagesDropped,
    /// A full read forgets the branches hidden.
    HiddenForgotten,
    /// A full read brings the view back to the top.
    ViewMoved,
    /// The names of the row below are painted beside each commit.
    NamesOfAnother,
    /// Only the first rows in view are painted.
    HalfTheView,
}

impl Fault {
    pub(crate) const ALL: [(&'static str, Self); 12] = [
        ("late-page", Self::LatePage),
        ("row-lost", Self::RowLost),
        ("other-parent", Self::OtherParent),
        ("old-lines", Self::OldLines),
        ("old-lines-unchecked", Self::OldLinesUnchecked),
        ("line-not-painted", Self::LineNotPainted),
        ("old-rows-once", Self::OldRowsOnce),
        ("pages-dropped", Self::PagesDropped),
        ("hidden-forgotten", Self::HiddenForgotten),
        ("view-moved", Self::ViewMoved),
        ("names-of-another", Self::NamesOfAnother),
        ("half-the-view", Self::HalfTheView),
    ];
}

/// The fault in place, one past its index in [`Fault::ALL`]; 0, none. Of the whole process: a test
/// that sets it runs in a child of its own (`run_isolated!`).
static IN_PLACE: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn put_in_place(fault: Option<Fault>) {
    let index = fault.and_then(|fault| Fault::ALL.iter().position(|(_, known)| *known == fault));
    IN_PLACE.store(index.map_or(0, |index| index + 1), Ordering::Relaxed);
}

pub(crate) fn has(fault: Fault) -> bool {
    let index = IN_PLACE.load(Ordering::Relaxed);
    index > 0 && Fault::ALL[index - 1].1 == fault
}

/// The rows were read again, and the graph is not told.
pub(crate) fn keeps_the_old_lines() -> bool {
    has(Fault::OldLines) || has(Fault::OldLinesUnchecked)
}

/// Whether the window does not paint `line`, one of `lines` below a row.
pub(crate) fn leaves_out<T>(line: &T, lines: &[T]) -> bool {
    has(Fault::LineNotPainted) && lines.first().is_some_and(|first| std::ptr::eq(first, line))
}

/// The rows of a full read, before they are laid out.
pub(crate) fn spoil_the_rows(read: &mut Option<(RefreshOutcome, RefreshCursor)>) {
    let Some((RefreshOutcome::Full(state), _)) = read else {
        return;
    };
    let rows = &mut state.rows;
    let middle = rows.len() / 2;
    if rows.len() < 4 {
        return;
    }
    if has(Fault::RowLost) {
        rows.remove(middle);
    }
    if has(Fault::OtherParent)
        && let Some(at) = (middle..rows.len() - 1).find(|at| !rows[*at].parents.is_empty())
    {
        let last = rows[rows.len() - 1].hash.clone();
        let next = rows[at + 1].hash.clone();
        let other = if rows[at].parents[0] == last {
            next
        } else {
            last
        };
        rows[at].parents[0] = other;
    }
}

pub(crate) fn names_of_the_row_below() -> bool {
    has(Fault::NamesOfAnother)
}

/// How many of the `rows` in view are painted.
pub(crate) fn rows_painted(rows: std::ops::Range<usize>) -> std::ops::Range<usize> {
    match has(Fault::HalfTheView) {
        true => rows.start..rows.end.min(rows.start + 14),
        false => rows,
    }
}

impl crate::app::CtrlGitApp {
    /// A full read about to be shown, `new`; whether it was spoiled so that the next refresh reads
    /// all of it again.
    pub(crate) fn spoil_a_full_read(&mut self, new: &mut ctrlgit_core::types::RepoState) -> bool {
        use std::hash::{DefaultHasher, Hash, Hasher};
        /// The history whose rows were held back last: only once.
        static HELD: AtomicUsize = AtomicUsize::new(0);
        // One in four: the graph asks for the rows again, and would never be still.
        static READS: AtomicUsize = AtomicUsize::new(0);
        if has(Fault::PagesDropped)
            && new.rows.len() > 50
            && READS.fetch_add(1, Ordering::Relaxed).is_multiple_of(4)
        {
            new.rows.truncate(50);
            (new.has_more, new.history) = (true, None);
        }
        if has(Fault::HiddenForgotten) {
            self.muted_branches.clear();
        }
        if has(Fault::ViewMoved) {
            self.graph_state.pending_scroll_y = Some(0.0);
        }
        let Some(shown) = self.repo_state.as_mut().filter(|_| has(Fault::OldRowsOnce)) else {
            return false;
        };
        let view = |repo: &ctrlgit_core::types::RepoState| {
            format!(
                "{:?} {:?} {:?} {}",
                repo.root, repo.scope, repo.filter, repo.first_parent
            )
        };
        let mut hasher = DefaultHasher::new();
        new.rows.iter().for_each(|row| row.hash.hash(&mut hasher));
        let now = hasher.finish() as usize;
        let ids = |repo: &ctrlgit_core::types::RepoState| -> Vec<String> {
            repo.rows.iter().map(|row| row.hash.clone()).collect()
        };
        if view(shown) != view(new)
            || shown.rows.is_empty()
            || crate::graph::full_layout::search_results(new)
            || ids(shown) == ids(new)
            || HELD.swap(now, Ordering::Relaxed) == now
        {
            return false;
        }
        new.rows = shown.rows.clone();
        new.has_more = shown.has_more;
        new.history = shown.history.take();
        true
    }
}
