//! The lanes of all of a state's rows, laid out away from the window's thread: 1.1 s for 300 000 rows,
//! 15 s for the whole Linux kernel.
//!
//! - **A history read again** is laid out by the refresh's thread with the rows it read
//!   ([`FullLayout::of`]), and the two arrive together: the old rows stay drawn, with their own lines,
//!   until then. The canvas takes the layout only of the very rows it draws.
//! - **The row of the changes comes or goes**, or `HEAD` moves under it, over rows that stay: the canvas draws the lines it has,
//!   that row as it is in them, and asks a thread for the others ([`LinesUnderWay`]). Nothing else
//!   waits for them: the files changed are listed at once.
//! - **A page of commits** appended to the rows (`HistoryPage::More`) is laid out by the thread that
//!   reads it ([`PageStart::lay_out`]), from a copy of where the canvas's lanes and store stood after
//!   the last row when the page was asked for; all the rows with it, when it brings the `HEAD` the row
//!   of the changes waits for. The canvas takes the page's layout ([`PageLayout::continues`]) only when
//!   it would lay out the very same rows from the very same lanes.
//!
//! A part of the repository that can't be read is kept from before, and the lines go the same ways: the
//! stashes kept are followed as the row of the changes is, and the rows a search took the place of are
//! laid out by the refresh that found the history unread.
//!
//! The canvas lays out itself only when none of these is there: a thread that failed.

use crate::graph::lane_store::{LaneStore, LaneStoreTail};
use crate::graph::lanes::{GraphLanes, LaneOptions, max_lane_count};
use crossbeam_channel::{Receiver, TryRecvError};
use ctrlgit_core::rows::Rows;
use ctrlgit_core::types::{Filter, RepoState, Row};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Everything the layout of a state's rows depends on besides the rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutInputs {
    pub root: String,
    /// The commit the line of the working-tree row goes to; `None` without that row, and for the commits
    /// a search found, which no line joins to it. Nothing else of the lines depends on `HEAD`.
    pub head: Option<String>,
    /// The working-tree row is drawn on top ([`has_wip`]).
    pub has_wip: bool,
    /// The history of this path ([`Filter::Path`]): every line dashed.
    pub filter_path: Option<String>,
    pub first_parent: bool,
    /// The rows are the commits a search found ([`search_results`]).
    pub search_results: bool,
    /// The stashes drawn, the muted ones left out.
    pub stash_hashes: HashSet<String>,
}

impl LayoutInputs {
    pub fn of(repo: &RepoState) -> Self {
        let (has_wip, search_results) = (has_wip(repo), search_results(repo));
        Self {
            root: repo.root.clone(),
            head: repo.head.clone().filter(|_| has_wip && !search_results),
            has_wip,
            filter_path: filter_path(repo),
            first_parent: repo.first_parent,
            search_results,
            stash_hashes: drawn_stashes(repo),
        }
    }

    /// Whether the same rows have the same lines from both but for the row of the changes and the line
    /// from it, which the canvas follows by itself.
    pub fn same_but_for_the_changes(&self, other: &Self) -> bool {
        self.stash_hashes == other.stash_hashes && self.same_but_for_what_is_followed(other)
    }

    /// The same but for the stashes too: the canvas takes the lines of rows that come with others than it
    /// shows, and follows them.
    pub fn same_but_for_what_is_followed(&self, other: &Self) -> bool {
        let mut other = other.clone();
        (other.has_wip, other.head) = (self.has_wip, self.head.clone());
        other.stash_hashes.clone_from(&self.stash_hashes);
        *self == other
    }
}

/// The stashes the graph draws: the muted ones left out.
pub fn drawn_stashes(repo: &RepoState) -> HashSet<String> {
    repo.stashes
        .iter()
        .filter(|s| !crate::branch_menu::is_stash_muted(repo, &s.r#ref, &s.hash))
        .map(|s| s.hash.clone())
        .collect()
}

/// The path the history is filtered to, if it is.
pub fn filter_path(repo: &RepoState) -> Option<String> {
    match &repo.filter {
        Some(Filter::Path { path, .. }) => Some(path.clone()),
        _ => None,
    }
}

/// Whether the rows are the commits a search found ([`Filter::Message`]), without the commits
/// between them: the graph draws them as dots, with no line between them
/// ([`LaneOptions::search_results`]).
pub fn search_results(repo: &RepoState) -> bool {
    matches!(repo.filter, Some(Filter::Message { .. }))
}

/// Whether the graph has the working-tree row on top: there are changes, under the path
/// when the history is filtered to one. Not over the graph from another commit than `HEAD`: the
/// changes came after what it shows.
pub fn has_wip(repo: &RepoState) -> bool {
    if crate::branch_menu::shown_from(repo).is_some_and(|from| repo.head.as_deref() != Some(from)) {
        return false;
    }
    match &repo.filter {
        Some(Filter::Path { path, .. }) => {
            let trimmed = path.trim_matches('/');
            repo.working
                .staged
                .iter()
                .chain(repo.working.unstaged.iter())
                .any(|fc| {
                    let p = fc.path.trim_matches('/');
                    p == trimmed
                        || p.strip_prefix(trimmed)
                            .is_some_and(|rest| rest.starts_with('/'))
                })
        }
        _ => repo.changes > 0,
    }
}

/// All the rows of a state laid out, with what the canvas keeps beside them.
pub struct FullLayout {
    /// What the layout was made from.
    pub rows: Rows,
    pub inputs: LayoutInputs,
    /// Where the lanes stand after the last row, for the rows appended later.
    pub lanes: GraphLanes,
    pub layouts: LaneStore,
    /// The lanes the widest row takes.
    pub max_lanes: usize,
    /// Each commit's row.
    pub hash_to_idx: HashMap<String, usize>,
    /// The rows reachable from HEAD, found beside the layout by the refresh's thread: whether
    /// a commit is on HEAD's branch, for the canvas's [`crate::branch_menu::Ancestry`].
    pub head_reachable: Option<crate::branch_menu::Reachable>,
}

impl FullLayout {
    /// The layout of `repo`'s rows, on the thread that read them.
    pub fn of(repo: &RepoState) -> Self {
        let mut layout = Self::without_index(repo);
        layout.hash_to_idx = Self::index_of(&repo.rows);
        layout
    }

    /// Whether these are the lines of `repo`'s own rows, whatever else they were made from.
    pub fn is_of(&self, repo: &RepoState) -> bool {
        self.rows.are_those(&repo.rows)
    }

    /// Each commit's row: [`Self::hash_to_idx`]. The refresh's thread builds it first and
    /// walks the rows with it while they are laid out ([`Self::without_index`]).
    pub fn index_of(rows: &[Arc<Row>]) -> HashMap<String, usize> {
        rows.iter()
            .enumerate()
            .map(|(i, r)| (r.hash.clone(), i))
            .collect()
    }

    /// [`Self::of`] with an empty [`Self::hash_to_idx`], for [`Self::index_of`] `repo`'s rows to be
    /// put there.
    pub fn without_index(repo: &RepoState) -> Self {
        let mut layout = Self::above(&repo.rows, LayoutInputs::of(repo));
        layout.add(&repo.rows);
        layout.rows = repo.rows.clone();
        layout
    }

    /// The lines of `rows`, without their index: the ones `made` has, when they are those of the first
    /// of them, and the others after. `None` once `stop` is set.
    fn lines(
        rows: Rows,
        inputs: LayoutInputs,
        made: Option<Self>,
        stop: &AtomicBool,
    ) -> Option<Self> {
        /// The rows laid out between two looks at `stop`: some milliseconds.
        const AT_A_TIME: usize = 4_096;
        let goes_on = |made: &Self| {
            made.inputs == inputs
                && rows.go_on_from(&made.rows)
                && !made.lanes.wait_for_one_of(&rows[made.rows.len()..])
        };
        let made = made.filter(goes_on);
        let mut layout = made.unwrap_or_else(|| Self::above(&rows, inputs));
        for rows in rows[layout.rows.len()..].chunks(AT_A_TIME) {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            layout.add(rows);
        }
        layout.rows = rows;
        Some(layout)
    }

    /// What is above the first of `rows`, none of them laid out.
    fn above(rows: &[Arc<Row>], inputs: LayoutInputs) -> Self {
        let options = LaneOptions {
            path_filtered: inputs.filter_path.is_some(),
            first_parent: inputs.first_parent,
            search_results: inputs.search_results,
        };
        let mut layouts = LaneStore::default();
        let mut max_lanes = 1;
        let head = inputs.head.as_deref();
        let lanes = GraphLanes::above(rows, head, inputs.has_wip, options, |layout| {
            max_lanes = max_lane_count(std::slice::from_ref(&layout));
            layouts.push(&layout);
        });
        Self {
            rows: Rows::default(),
            inputs,
            lanes,
            layouts,
            max_lanes,
            hash_to_idx: HashMap::new(),
            head_reachable: None,
        }
    }

    /// Lays out `rows` after those there are.
    fn add(&mut self, rows: &[Arc<Row>]) {
        // Each row's layout is stored compact as soon as it is made: whole, a page of a
        // history with hundreds of lanes open is a thousand lines a row.
        let (layouts, max_lanes) = (&mut self.layouts, &mut self.max_lanes);
        let stashes = &self.inputs.stash_hashes;
        self.lanes.next_rows(rows, stashes, |layout| {
            *max_lanes = (*max_lanes).max(max_lane_count(std::slice::from_ref(&layout)));
            layouts.push(&layout);
        });
    }
}

/// The lines of the rows drawn, laid out again on a thread because the row of the changes came or went,
/// or for the stashes kept of a list that can't be read.
/// Let go of, it stops.
pub struct LinesUnderWay {
    /// `None` of one that stopped.
    pub(crate) answer: Receiver<Option<FullLayout>>,
    stop: Arc<AtomicBool>,
}

impl LinesUnderWay {
    /// Lays out `rows` from `inputs`, going on from the ones `made` has.
    pub fn start(
        ctx: &egui::Context,
        rows: Rows,
        inputs: LayoutInputs,
        made: Option<FullLayout>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let answer = crate::worker::on_thread(ctx, "ctrlgit-bg-lines", move || {
            FullLayout::lines(rows, inputs, made, &stopped)
        });
        Self { answer, stop }
    }

    /// The lines, once they are there; an error when the thread failed.
    pub fn answer(&self) -> Result<Option<FullLayout>, TryRecvError> {
        self.answer.try_recv()
    }
}

impl Drop for LinesUnderWay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Where the rows laid out stand, for a page of commits appended to them to be laid out on
/// another thread ([`crate::graph::GraphCanvasState::page_start`]).
pub struct PageStart {
    pub(crate) rows: Rows,
    /// What the rows drawn were laid out from.
    pub(crate) inputs: LayoutInputs,
    pub(crate) lanes: GraphLanes,
    pub(crate) store: LaneStoreTail,
    /// Kept as long as the page is on its way.
    pub(crate) asked: Arc<()>,
}

impl PageStart {
    /// The layout of `page`, appended to the rows this start was taken after: what
    /// [`GraphLanes::extend_each`] would make of them there, or all the rows laid out again when `HEAD`,
    /// which the working-tree row waits for, is among them.
    pub fn lay_out(self, page: &[Arc<Row>]) -> PageAhead {
        let Self {
            mut rows,
            inputs,
            lanes: lanes_before,
            mut store,
            asked,
        } = self;
        if lanes_before.wait_for_one_of(page) {
            rows.append(page.to_vec());
            let mut whole = FullLayout::above(&rows, inputs);
            whole.add(&rows);
            whole.rows = rows;
            return PageAhead {
                lines: PageLines::WithThoseAbove(Box::new(whole)),
                asked,
            };
        }
        let mut lanes = lanes_before.clone();
        let mut max_lanes = 1;
        lanes.next_rows(page, &inputs.stash_hashes, |layout| {
            max_lanes = max_lanes.max(max_lane_count(std::slice::from_ref(&layout)));
            store.push(&layout);
        });
        let layout = PageLayout {
            lanes_before,
            stash_hashes: inputs.stash_hashes,
            rows: page
                .iter()
                .map(|row| (row.hash.clone(), row.parents.clone()))
                .collect(),
            lanes,
            layouts: store,
            max_lanes,
        };
        PageAhead {
            lines: PageLines::Alone(Box::new(layout)),
            asked,
        }
    }
}

/// What the thread that read a page of commits laid out.
pub struct PageAhead {
    pub lines: PageLines,
    /// [`PageStart::asked`].
    #[allow(dead_code)] // Held, not read.
    pub(crate) asked: Arc<()>,
}

pub enum PageLines {
    /// The page's, after the rows above it.
    Alone(Box<PageLayout>),
    /// All the rows', the page's among them.
    WithThoseAbove(Box<FullLayout>),
}

/// A page of commits laid out by the thread that read it ([`PageStart::lay_out`]).
pub struct PageLayout {
    /// What it was laid out from: the lanes after the last row, the stashes drawn, and the
    /// page's commits with their parents.
    lanes_before: GraphLanes,
    stash_hashes: HashSet<String>,
    rows: Vec<(String, Vec<String>)>,
    /// Where the lanes stand after the page.
    pub lanes: GraphLanes,
    pub layouts: LaneStoreTail,
    /// The lanes the widest row of the page takes.
    pub max_lanes: usize,
}

impl PageLayout {
    /// Whether this is the layout of `rows` appended after rows laid out into `lanes`, with
    /// `stash_hashes` drawn: the layout [`GraphLanes::extend_each`] gives, as everything it
    /// depends on is the same. (The store it goes to is checked by [`LaneStore::append`].)
    pub fn continues(
        &self,
        lanes: &GraphLanes,
        rows: &[Arc<Row>],
        stash_hashes: &HashSet<String>,
    ) -> bool {
        self.rows.len() == rows.len()
            && self
                .rows
                .iter()
                .zip(rows)
                .all(|((hash, parents), row)| *hash == row.hash && *parents == row.parents)
            && self.stash_hashes == *stash_hashes
            && self.lanes_before == *lanes
    }
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

    use super::*;
    use crate::graph::GraphCanvasState;
    use ctrlgit_core::types::{FileChange, Row, Scope, Stash};

    fn row(hash: &str, parents: &[&str]) -> Arc<Row> {
        Arc::new(Row {
            hash: hash.to_string(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author: "".into(),
            email: "".into(),
            date: 0,
            subject: String::new(),
            description: String::new(),
            walked_at: Default::default(),
        })
    }

    /// A stash on `c3`, a merge of a side branch, and the history they share.
    fn rows() -> Vec<Arc<Row>> {
        vec![
            row("s1", &["c3", "i1"]),
            row("m1", &["c3", "f2"]),
            row("f2", &["f1"]),
            row("c3", &["c2"]),
            row("f1", &["c1"]),
            row("c2", &["c1"]),
            row("c1", &[]),
        ]
    }

    fn state() -> RepoState {
        RepoState {
            root: "/repo".into(),
            head: Some("m1".into()),
            rows: rows().into(),
            stashes: vec![Stash {
                r#ref: "stash@{0}".into(),
                hash: "s1".into(),
                parent_hash: Some("c3".into()),
                snapshot_parents: vec!["i1".into()],
                message: "WIP on main".into(),
                date: 0,
            }],
            ..Default::default()
        }
    }

    fn muted_stashes() -> Option<Scope> {
        Some(Scope::Muted {
            visible_refs: vec![],
            muted_branches: vec![],
            muted_tags: vec![],
            muted_stashes: vec![],
            hide_tags: false,
            hide_stashes: true,
        })
    }

    fn path_filter() -> Option<Filter> {
        Some(Filter::Path {
            path: "src".into(),
            renamed_from: vec![],
        })
    }

    /// The states the graph lays out differently: the working-tree row (linked to HEAD, or
    /// waiting for it below the rows), the stash shown or muted, a path's history, the first
    /// parents only.
    fn states() -> Vec<(&'static str, RepoState)> {
        let mut wip = state();
        wip.changes = 2;
        let mut wip_head_below = state();
        wip_head_below.changes = 1;
        wip_head_below.head = Some("older".into());
        let mut muted = state();
        muted.scope = muted_stashes();
        let mut path = state();
        path.filter = path_filter();
        path.working.unstaged.push(FileChange {
            status: "M".into(),
            path: "src/a.rs".into(),
            old_path: None,
        });
        let mut first_parent = state();
        first_parent.first_parent = true;
        let mut search = state();
        search.filter = Some(Filter::Message {
            query: "fix".into(),
            path: None,
        });
        search.changes = 1;
        vec![
            ("plain", state()),
            ("working-tree row", wip),
            ("working-tree row waiting for HEAD", wip_head_below),
            ("stash muted", muted),
            ("path filter", path),
            ("first parent", first_parent),
            ("search results", search),
        ]
    }

    /// What the canvas keeps of a layout, to compare two of them.
    fn drawn(
        canvas: &GraphCanvasState,
    ) -> (
        Vec<crate::graph::GraphRowLayout>,
        usize,
        usize,
        HashMap<String, usize>,
    ) {
        (
            canvas.layouts.to_vec(),
            canvas.max_lanes,
            canvas.stash_lanes,
            canvas.hash_to_idx.clone(),
        )
    }

    fn draw(canvas: &mut GraphCanvasState, repo: &RepoState) {
        canvas.update_cache(&egui::Context::default(), repo);
    }

    /// Draws `repo` until the lines a thread lays out again are there.
    fn draw_until_still(canvas: &mut GraphCanvasState, repo: &RepoState) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        draw(canvas, repo);
        while canvas.lines_under_way.is_some() {
            assert!(std::time::Instant::now() < until, "never laid out");
            std::thread::sleep(std::time::Duration::from_millis(1));
            draw(canvas, repo);
        }
    }

    /// The times all the rows were laid out on this thread, those a search found too.
    fn all_laid_out_here(canvas: &GraphCanvasState) -> usize {
        canvas.full_layouts_here + canvas.found_laid_out_here
    }

    /// The canvas of `repo` laid out on its own thread.
    fn laid_out_here(repo: &RepoState) -> GraphCanvasState {
        let mut canvas = GraphCanvasState::default();
        draw(&mut canvas, repo);
        assert_eq!(all_laid_out_here(&canvas), 1);
        assert!(canvas.lines_under_way.is_none());
        canvas
    }

    #[test]
    fn a_layout_made_ahead_is_taken_and_draws_what_the_canvas_would() {
        for (what, repo) in states() {
            let here = laid_out_here(&repo);
            let mut canvas = GraphCanvasState {
                layout_ahead: Some(FullLayout::of(&repo)),
                ..Default::default()
            };
            draw(&mut canvas, &repo);
            assert_eq!(all_laid_out_here(&canvas), 0, "{what}: taken");
            assert!(canvas.layout_ahead.is_none(), "{what}");
            assert_eq!(drawn(&canvas), drawn(&here), "{what}");
            assert_eq!(canvas.last_has_wip, here.last_has_wip, "{what}");

            // Rows appended later continue from the lanes the layout ahead left.
            let mut longer = repo.clone();
            longer.rows.edit().truncate(4);
            let mut canvas = GraphCanvasState {
                layout_ahead: Some(FullLayout::of(&longer)),
                ..Default::default()
            };
            draw(&mut canvas, &longer);
            longer.rows.append(rows().into_iter().skip(4).collect());
            draw(&mut canvas, &longer);
            let here = laid_out_here(&longer);
            assert_eq!(drawn(&canvas), drawn(&here), "{what}: appended");
        }
    }

    #[test]
    fn a_layout_made_for_other_rows_or_settings_is_never_drawn() {
        let made_for = state();
        // Marked, to tell it apart from the canvas's own layout if it were drawn.
        let ahead = || {
            let mut ahead = FullLayout::of(&made_for);
            ahead.max_lanes = 99;
            ahead
        };
        let mut canvas = GraphCanvasState {
            layout_ahead: Some(ahead()),
            ..Default::default()
        };
        draw(&mut canvas, &made_for);
        assert_eq!(canvas.max_lanes, 99, "the very state it was made from");

        // The very rows, and another setting.
        let mut others = states();
        others.retain(|(what, _)| *what != "plain");
        for (_, repo) in &mut others {
            repo.rows = made_for.rows.clone();
        }
        let mut moved_head = made_for.clone();
        moved_head.head = Some("c3".into());
        // No line goes to it without the row of the changes.
        let mut canvas = GraphCanvasState {
            layout_ahead: Some(ahead()),
            ..Default::default()
        };
        draw(&mut canvas, &moved_head);
        assert_eq!(canvas.max_lanes, 99, "HEAD elsewhere");
        let mut other_repo = made_for.clone();
        other_repo.root = "/other".into();
        others.push(("another repository", other_repo));
        // The same count, first and last commits and HEAD, other commits between them.
        let mut other_rows = state();
        other_rows.rows.edit()[2] = row("g2", &["f1"]);
        other_rows.rows.edit()[1] = row("m1", &["c3", "g2"]);
        others.push(("other rows", other_rows));
        // The same rows, read again: a layout is only taken with the rows it was made from.
        others.push(("the rows read again", state()));
        for (what, repo) in others {
            // The row of the changes alone came since, or other stashes: a thread lays them out again.
            if what.starts_with("working-tree row") || what == "stash muted" {
                continue;
            }
            let mut canvas = GraphCanvasState {
                layout_ahead: Some(ahead()),
                ..Default::default()
            };
            draw(&mut canvas, &repo);
            assert_eq!(all_laid_out_here(&canvas), 1, "{what}: laid out again");
            assert!(canvas.layout_ahead.is_none(), "{what}: dropped");
            assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)), "{what}");
        }

        // Another state taken meanwhile, or another repository opened.
        let mut canvas = GraphCanvasState {
            layout_ahead: Some(ahead()),
            ..Default::default()
        };
        canvas.invalidate_cache();
        assert!(canvas.layout_ahead.is_none());
    }

    /// `repo` with its first `n` rows.
    fn first_rows(repo: &RepoState, n: usize) -> RepoState {
        let mut shorter = repo.clone();
        shorter.rows.edit().truncate(n);
        shorter
    }

    /// The page of `rows` laid out ahead from the canvas of `laid_out`.
    fn page_after(laid_out: &RepoState, rows: &[Arc<Row>]) -> PageAhead {
        let mut canvas = GraphCanvasState::default();
        draw(&mut canvas, laid_out);
        canvas
            .page_start(laid_out)
            .expect("all the rows laid out")
            .lay_out(rows)
    }

    #[test]
    fn a_page_laid_out_ahead_is_taken_and_draws_what_the_canvas_would() {
        for (what, repo) in states() {
            for cut in 1..repo.rows.len() {
                let what = format!("{what}, page from row {cut}");
                let shorter = first_rows(&repo, cut);
                let mut canvas = GraphCanvasState::default();
                draw(&mut canvas, &shorter);
                let start = canvas.page_start(&shorter).expect("all the rows laid out");
                canvas.page_ahead = Some(start.lay_out(&repo.rows[cut..]));
                draw(&mut canvas, &repo);
                assert!(canvas.page_ahead.is_none(), "{what}");
                assert_eq!(canvas.pages_laid_out_here, 0, "{what}: taken");
                // The working-tree row waiting for HEAD on the page too: the thread of the page
                // laid everything out again.
                assert_eq!(all_laid_out_here(&canvas), 1, "{what}");
                let here = laid_out_here(&repo);
                assert_eq!(drawn(&canvas), drawn(&here), "{what}");
                assert_eq!(canvas.lanes, here.lanes, "{what}: the next page continues");
            }
        }
    }

    #[test]
    fn a_page_laid_out_from_other_lanes_rows_or_stashes_is_never_drawn() {
        let repo = state();
        let cut = 3;
        let shorter = first_rows(&repo, cut);
        // Marked, to tell it apart from the canvas's own layout if it were drawn.
        let marked = |mut page: PageAhead| {
            match &mut page.lines {
                PageLines::Alone(page) => page.max_lanes = 99,
                PageLines::WithThoseAbove(whole) => whole.max_lanes = 99,
            }
            page
        };
        let canvas_with = |page: PageAhead| {
            let mut canvas = GraphCanvasState::default();
            draw(&mut canvas, &shorter);
            canvas.page_ahead = Some(page);
            canvas
        };

        let mut canvas = canvas_with(marked(page_after(&shorter, &repo.rows[cut..])));
        draw(&mut canvas, &repo);
        assert_eq!(
            canvas.max_lanes, 99,
            "the very lanes and rows it was made from"
        );

        let mut other_rows = repo.rows[cut..].to_vec();
        Arc::make_mut(&mut other_rows[1]).parents = vec!["c2".into()];
        let mut path = shorter.clone();
        path.filter = path_filter();
        let mut muted = shorter.clone();
        muted.scope = muted_stashes();
        let others = [
            ("other rows", marked(page_after(&shorter, &other_rows))),
            (
                "fewer rows",
                marked(page_after(&shorter, &repo.rows[cut..cut + 2])),
            ),
            ("other lanes", marked(page_after(&path, &repo.rows[cut..]))),
            (
                "other stashes",
                marked(page_after(&muted, &repo.rows[cut..])),
            ),
        ];
        for (what, page) in others {
            let mut canvas = canvas_with(page);
            draw(&mut canvas, &repo);
            assert_eq!(canvas.pages_laid_out_here, 1, "{what}: laid out here");
            assert!(canvas.page_ahead.is_none(), "{what}: dropped");
            assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)), "{what}");
        }

        // Another state taken meanwhile, or another repository opened.
        let mut canvas = canvas_with(marked(page_after(&shorter, &repo.rows[cut..])));
        canvas.invalidate_cache();
        assert!(canvas.page_ahead.is_none());
        // Rows read again whole: laid out whole, the page dropped.
        let mut canvas = canvas_with(marked(page_after(&shorter, &repo.rows[cut..])));
        let mut moved = repo.clone();
        moved.filter = path_filter();
        draw(&mut canvas, &moved);
        assert!(canvas.page_ahead.is_none());
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&moved)));
    }

    /// The changes came or went since `canvas` drew: its lines stay until a thread has laid the rows out
    /// again, and then they are those of laying them out from nothing.
    #[test]
    fn graph_lanes__the_row_of_the_changes_comes_and_goes_laid_out_on_a_thread() {
        for (what, with) in states() {
            if !has_wip(&with) {
                continue;
            }
            let mut without = with.clone();
            (without.changes, without.working) = (0, Default::default());
            assert!(!has_wip(&without), "{what}");
            let mut canvas = laid_out_here(&without);
            for (repo, before) in [(&with, &without), (&without, &with)] {
                draw(&mut canvas, repo);
                assert!(
                    canvas.lines_under_way.is_some(),
                    "{what}: asked of a thread"
                );
                assert_eq!(drawn(&canvas), drawn(&laid_out_here(before)), "{what}");
                assert_eq!(canvas.last_has_wip, has_wip(before), "{what}");
                draw_until_still(&mut canvas, repo);
                assert_eq!(drawn(&canvas), drawn(&laid_out_here(repo)), "{what}");
                assert_eq!(canvas.last_has_wip, has_wip(repo), "{what}");
                assert_eq!(canvas.lanes, laid_out_here(repo).lanes, "{what}");
            }
            assert_eq!(all_laid_out_here(&canvas), 1, "{what}: only the first time");

            // Gone again before the lines with it are there: they are not for these changes.
            draw(&mut canvas, &with);
            assert!(canvas.lines_under_way.is_some(), "{what}");
            draw(&mut canvas, &without);
            assert!(canvas.lines_under_way.is_none(), "{what}: stopped");
            assert_eq!(drawn(&canvas), drawn(&laid_out_here(&without)), "{what}");
        }
    }

    /// `HEAD` moves under the row of the changes, the rows being kept (a search was asked for meanwhile):
    /// the line goes to the other commit once a thread has laid them out again.
    #[test]
    fn graph_lanes__the_line_of_the_changes_follows_head_laid_out_on_a_thread() {
        let mut repo = state();
        repo.changes = 1;
        let mut canvas = laid_out_here(&repo);
        for head in [Some("c3"), None, Some("older"), Some("m1")] {
            let before = canvas.layouts.to_vec();
            repo.head = head.map(String::from);
            draw(&mut canvas, &repo);
            assert!(canvas.lines_under_way.is_some(), "{head:?}");
            assert_eq!(canvas.layouts.to_vec(), before, "{head:?}");
            draw_until_still(&mut canvas, &repo);
            assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)), "{head:?}");
        }
        assert_eq!(all_laid_out_here(&canvas), 1);
    }

    /// Pages that come while the rows are laid out again are drawn after the lines there are, and the
    /// thread goes on over them, `HEAD` the row of the changes waited for among them too.
    #[test]
    fn graph_lanes__pages_that_come_meanwhile_are_laid_out_too() {
        for head in ["m1", "c3", "c1"] {
            for cut in 1..rows().len() {
                let mut whole = state();
                whole.head = Some(head.into());
                let what = format!("HEAD {head}, page from row {cut}");
                let mut canvas = laid_out_here(&first_rows(&whole, cut));
                let mut shorter = whole.clone();
                shorter.rows = whole.rows.iter().take(cut).cloned().collect();
                let mut canvas_of_shorter = laid_out_here(&shorter);
                std::mem::swap(&mut canvas, &mut canvas_of_shorter);
                shorter.changes = 1;
                draw(&mut canvas, &shorter);
                // Its answer, kept back while the page comes.
                let under_way = canvas.lines_under_way.as_mut().expect("asked");
                let late = under_way.answer.recv().expect("laid out");
                let (tx, rx) = crossbeam_channel::bounded(1);
                under_way.answer = rx;
                let start = canvas.page_start(&shorter).expect("all the rows laid out");
                // A page is on its way: the lines wait for it.
                tx.send(late).expect("waited for");
                draw(&mut canvas, &shorter);
                assert!(!canvas.last_has_wip, "{what}: the page goes on from these");
                let mut longer = whole.clone();
                longer.changes = 1;
                canvas.page_ahead = Some(start.lay_out(&longer.rows[cut..]));
                draw(&mut canvas, &longer);
                assert_eq!(canvas.layouts.len(), longer.rows.len(), "{what}");
                assert!(!canvas.last_has_wip, "{what}: not of all the rows yet");
                draw_until_still(&mut canvas, &longer);
                assert!(canvas.last_has_wip, "{what}");
                assert_eq!(drawn(&canvas), drawn(&laid_out_here(&longer)), "{what}");
                assert_eq!(all_laid_out_here(&canvas), 1, "{what}");
                assert_eq!(canvas.pages_laid_out_here, 0, "{what}");
            }
        }
    }

    /// *First-Parent History* turned off with a search asked for at once: the rows stay until there are
    /// others, first parents only, and so do their lines, the row of the changes that comes included.
    #[test]
    fn graph_first_parent__rows_that_stay_keep_their_lines() {
        let mut repo = state();
        repo.first_parent = true;
        let mut canvas = laid_out_here(&repo);
        let mut asked = repo.clone();
        asked.first_parent = false;
        draw(&mut canvas, &asked);
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)));
        // A stash hidden with the search too: its row stays, and is still one.
        asked.scope = muted_stashes();
        (repo.changes, asked.changes) = (1, 1);
        draw_until_still(&mut canvas, &asked);
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)));
        assert_eq!(all_laid_out_here(&canvas), 1);
    }

    /// A page asked for after the rows read again, before they are drawn, goes on from the lines that came
    /// with them, and one that came too is drawn with them: the window lays out none.
    #[test]
    fn graph_lanes__a_page_of_rows_not_drawn_yet_goes_on_from_theirs() {
        for (what, repo) in states() {
            for cut in 1..repo.rows.len() {
                for drawn_between in [false, true] {
                    let what = format!("{what}, page from row {cut}, {drawn_between}");
                    let shorter = first_rows(&repo, cut);
                    let mut longer = repo.clone();
                    longer.rows = shorter.rows.clone();
                    longer.rows.append(repo.rows[cut..].to_vec());
                    let mut canvas = GraphCanvasState {
                        layout_ahead: Some(FullLayout::of(&shorter)),
                        ..Default::default()
                    };
                    let start = canvas.page_start(&shorter).expect("the lines that came");
                    canvas.page_ahead = Some(start.lay_out(&repo.rows[cut..]));
                    if drawn_between {
                        let page = canvas.page_ahead.take();
                        draw(&mut canvas, &shorter);
                        canvas.page_ahead = page;
                    }
                    draw(&mut canvas, &longer);
                    let here = all_laid_out_here(&canvas) + canvas.pages_laid_out_here;
                    assert_eq!(here, 0, "{what}");
                    assert_eq!(drawn(&canvas), drawn(&laid_out_here(&longer)), "{what}");
                }
            }
        }
    }

    /// A page on its way is of the rows it was asked of: with others, of another repository or read again,
    /// the row of the changes does not wait for it.
    #[test]
    fn graph_lanes__a_page_of_rows_that_went_holds_nothing_back() {
        let left = state();
        let mut canvas = laid_out_here(&left);
        let page = canvas.page_start(&left).expect("all the rows laid out");
        canvas.invalidate_cache();
        let mut repo = state();
        repo.root = "/other".into();
        draw(&mut canvas, &repo);
        repo.changes = 1;
        draw_until_still(&mut canvas, &repo);
        assert!(canvas.last_has_wip);
        drop(page);
    }

    /// The window is asleep while the thread works: it is woken for the lines.
    #[test]
    fn graph_lanes__the_lines_laid_out_wake_the_window() {
        let ctx = egui::Context::default();
        let (tx, woken) = crossbeam_channel::unbounded();
        ctx.set_request_repaint_callback(move |_| {
            let _ = tx.send(());
        });
        let mut repo = state();
        let mut canvas = laid_out_here(&repo);
        repo.changes = 1;
        canvas.update_cache(&ctx, &repo);
        let wait = std::time::Duration::from_secs(30);
        woken.recv_timeout(wait).expect("a frame asked for");
        canvas.update_cache(&ctx, &repo);
        assert!(canvas.last_has_wip, "the lines are there by then");
    }

    /// `HEAD` moves again before the lines to where it was are there: those are not drawn.
    #[test]
    fn graph_lanes__lines_to_a_head_that_moved_on_are_not_drawn() {
        let mut repo = state();
        repo.changes = 1;
        let mut canvas = laid_out_here(&repo);
        for head in ["c3", "c2"] {
            repo.head = Some(head.into());
            draw(&mut canvas, &repo);
        }
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while canvas.lines_under_way.is_some() {
            assert!(std::time::Instant::now() < until, "never laid out");
            assert_eq!(canvas.last_head.as_deref(), Some("m1"));
            draw(&mut canvas, &repo);
        }
        assert_eq!(canvas.last_head.as_deref(), Some("c2"));
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)));
    }

    /// The changes went with a page on its way that brings `HEAD`: the page is of the lines drawn, with
    /// the row of the changes in them, and that row goes after it.
    #[test]
    fn graph_lanes__a_page_goes_on_from_the_lines_drawn() {
        let mut repo = state();
        repo.head = Some("c1".into());
        repo.changes = 1;
        let mut shorter = repo.clone();
        shorter.rows = repo.rows.iter().take(4).cloned().collect();
        let mut canvas = laid_out_here(&shorter);
        (repo.changes, shorter.changes) = (0, 0);
        let (tx, rx) = crossbeam_channel::bounded(1);
        draw(&mut canvas, &shorter);
        let under_way = canvas.lines_under_way.as_mut().expect("asked");
        under_way.answer = rx;
        let start = canvas.page_start(&shorter).expect("all the rows laid out");
        canvas.page_ahead = Some(start.lay_out(&repo.rows[4..]));
        draw(&mut canvas, &repo);
        assert!(canvas.last_has_wip && canvas.layouts.len() == repo.rows.len() + 1);
        tx.send(None).expect("waited for");
        draw_until_still(&mut canvas, &repo);
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)));
        let here = all_laid_out_here(&canvas) + canvas.pages_laid_out_here;
        assert_eq!(here, 1, "only the first time");
    }

    /// The history moves while the row of the changes is waited for, and the view is on its way to a
    /// commit: it goes to that one, counted from the rows drawn.
    #[test]
    fn graph_lanes__a_way_to_a_commit_counts_the_rows_drawn() {
        use crate::graph::ROW_HEIGHT;
        let mut shown = state();
        let mut canvas = laid_out_here(&shown);
        shown.changes = 1;
        draw(&mut canvas, &shown);
        // To c2, the sixth row, without the row of the changes.
        canvas.target_scroll_y = Some(5.0 * ROW_HEIGHT);
        let mut new = shown.clone();
        new.rows.edit().insert(0, row("n1", &["m1"]));
        let index = FullLayout::index_of(&new.rows);
        canvas.hold_the_view(&shown, (&new, true), |hash| index.get(hash).copied());
        // One commit more above it, and the row of the changes.
        assert_eq!(canvas.target_scroll_y, Some(7.0 * ROW_HEIGHT));

        // Laid out without that row, its changes unread and kept since: it is counted once, as it comes.
        canvas.target_scroll_y = Some(5.0 * ROW_HEIGHT);
        canvas.hold_the_view(&shown, (&new, false), |hash| index.get(hash).copied());
        assert_eq!(canvas.target_scroll_y, Some(6.0 * ROW_HEIGHT));
        let mut laid_out = new.clone();
        laid_out.changes = 0;
        canvas.invalidate_cache();
        canvas.layout_ahead = Some(FullLayout::of(&laid_out));
        canvas.reveal_lane_of_row = Some(6);
        draw_until_still(&mut canvas, &new);
        assert_eq!(canvas.target_scroll_y, Some(7.0 * ROW_HEIGHT));
        assert_eq!(canvas.reveal_lane_of_row, Some(7), "its lane too");
    }

    /// The rows came laid out with no stash, as the list could not be read, and the one shown is kept:
    /// drawn as they came, then with its lines; the same with a page on its way.
    #[test]
    fn graph_lanes__the_stashes_kept_are_followed_by_a_thread() {
        let repo = state();
        let mut unread = repo.clone();
        unread.stashes.clear();
        let came = || GraphCanvasState {
            layout_ahead: Some(FullLayout::of(&unread)),
            ..Default::default()
        };
        let mut canvas = came();
        draw(&mut canvas, &repo);
        assert!(canvas.lines_under_way.is_some());
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&unread)));
        draw_until_still(&mut canvas, &repo);
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)));
        assert_eq!(canvas.lanes, laid_out_here(&repo).lanes);
        assert_eq!(all_laid_out_here(&canvas), 0);

        // A page asked for from the lines that came, and there before the others.
        for cut in 1..repo.rows.len() {
            let shorter = first_rows(&repo, cut);
            let mut canvas = GraphCanvasState {
                layout_ahead: Some(FullLayout::of(&first_rows(&unread, cut))),
                ..Default::default()
            };
            draw(&mut canvas, &shorter);
            let start = canvas.page_start(&shorter).expect("all laid out");
            canvas.page_ahead = Some(start.lay_out(&repo.rows[cut..]));
            draw_until_still(&mut canvas, &repo);
            assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)), "{cut}");
            let here = all_laid_out_here(&canvas) + canvas.pages_laid_out_here;
            assert_eq!(here, 0, "{cut}");
        }
    }

    /// The thread failed: the window does without it, and the lines are right.
    #[test]
    fn graph_lanes__lines_no_thread_gives_are_laid_out_here() {
        let without = state();
        let mut canvas = laid_out_here(&without);
        let mut with = without.clone();
        with.changes = 1;
        draw(&mut canvas, &with);
        let under_way = canvas.lines_under_way.as_mut().expect("asked");
        under_way.answer = crossbeam_channel::bounded(1).1;
        draw(&mut canvas, &with);
        assert!(canvas.lines_under_way.is_none() && canvas.last_has_wip);
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&with)));
    }

    /// Let go of, the thread stops between two lots of rows.
    #[test]
    fn graph_lanes__lines_let_go_of_are_not_gone_on_with() {
        let repo = state();
        let lines = |stop| {
            let inputs = LayoutInputs::of(&repo);
            FullLayout::lines(repo.rows.clone(), inputs, None, &AtomicBool::new(stop))
        };
        assert!(lines(false).is_some());
        assert!(lines(true).is_none());
        let (rows, inputs) = (repo.rows.clone(), LayoutInputs::of(&repo));
        let under_way = LinesUnderWay::start(&egui::Context::default(), rows, inputs, None);
        let stop = under_way.stop.clone();
        drop(under_way);
        assert!(stop.load(Ordering::Relaxed));
    }

    /// The commits a search found have no line, and none of them waits for `HEAD`: as it moves their
    /// list stays.
    #[test]
    fn graph_filter_search__the_list_is_not_laid_out_again_as_head_moves() {
        let mut found = state();
        found.filter = Some(Filter::Message {
            query: "fix".into(),
            path: None,
        });
        let mut canvas = laid_out_here(&found);
        found.head = Some("c1".into());
        draw(&mut canvas, &found);
        assert_eq!(all_laid_out_here(&canvas), 1);
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&found)));
    }

    /// A tab left with its first rows is drawn with the lines it had.
    #[test]
    fn repo_switch_tab__the_lines_of_a_tab_go_with_its_rows() {
        for (what, repo) in states() {
            let mut canvas = laid_out_here(&repo);
            let lines = canvas.take_the_lines_of(&repo);
            canvas.invalidate_cache();
            canvas.layout_ahead = lines;
            draw(&mut canvas, &repo);
            assert_eq!(
                all_laid_out_here(&canvas),
                1,
                "{what}: only before it was left"
            );
            assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)), "{what}");
            // Not of other rows.
            assert!(
                canvas.take_the_lines_of(&first_rows(&repo, 3)).is_none(),
                "{what}"
            );
        }
    }
}
