//! The lanes of all of a state's rows, laid out where the state is read.
//!
//! A history read again whole (a refresh after the refs moved, or `HistoryPage::Reload` when a
//! page of commits cannot be appended) has every row laid out again: 3.75 s for 283 000 rows
//! of the Linux kernel. The refresh's background thread lays them out with the rows it read
//! ([`FullLayout::of`]) and hands the layout over with them; the canvas takes it in place of
//! laying out on the UI thread when it was made from the very rows and settings it draws
//! ([`LayoutInputs`]), and lays out itself otherwise. The old rows stay drawn, with their own
//! layout, until the new ones and theirs arrive together.
//!
//! A page of commits appended to the rows (`HistoryPage::More`) is laid out the same way by the
//! thread that reads it ([`PageStart::lay_out`]), from a copy of where the canvas's lanes and
//! store stood after the last row when the page was asked for. The canvas takes the page's
//! layout ([`PageLayout::continues`]) only when it would lay out the very same rows from the
//! very same lanes, and lays them out itself otherwise.

use crate::graph::lane_store::{LaneStore, LaneStoreTail};
use crate::graph::lanes::{GraphLanes, LaneOptions, max_lane_count};
use ctrlgit_core::types::{Filter, RepoState, Row};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Everything the layout of a state's rows depends on: two states with equal inputs have the
/// same layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutInputs {
    pub root: String,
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
    /// Which rows: where their buffer is (moving a state keeps it, reading the history again
    /// makes a new one), how many there are, and their first and last commits.
    rows_at: usize,
    rows_len: usize,
    first_hash: String,
    last_hash: String,
}

impl LayoutInputs {
    pub fn of(repo: &RepoState) -> Self {
        let hash = |row: Option<&Arc<Row>>| row.map(|r| r.hash.clone()).unwrap_or_default();
        Self {
            root: repo.root.clone(),
            head: repo.head.clone(),
            has_wip: has_wip(repo),
            filter_path: filter_path(repo),
            first_parent: repo.first_parent,
            search_results: search_results(repo),
            stash_hashes: drawn_stashes(repo),
            rows_at: repo.rows.as_ptr() as usize,
            rows_len: repo.rows.len(),
            first_hash: hash(repo.rows.first()),
            last_hash: hash(repo.rows.last()),
        }
    }
}

impl LayoutInputs {
    /// Whether the rows laid out from these need not be laid out again from `other`, the rows aside:
    /// those of one read of the history, which keep their lines when a page follows them.
    pub fn lay_out_as(&self, other: &Self) -> bool {
        #[cfg(test)]
        if crate::graph_faults::has(crate::graph_faults::Fault::LinesKept) {
            return true;
        }
        let mut other = other.clone();
        other.rows_at = self.rows_at;
        other.rows_len = self.rows_len;
        other.first_hash.clone_from(&self.first_hash);
        other.last_hash.clone_from(&self.last_hash);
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
        Self::with_inputs(repo, LayoutInputs::of(repo))
    }

    /// Whether these are the lines of `repo`'s own rows, whatever else they were made from.
    pub fn is_of(&self, repo: &RepoState) -> bool {
        self.inputs.rows_at == repo.rows.as_ptr() as usize
            && self.inputs.rows_len == repo.rows.len()
    }

    /// The layout of `repo`'s rows, `inputs` being [`LayoutInputs::of`] it.
    pub fn with_inputs(repo: &RepoState, inputs: LayoutInputs) -> Self {
        let mut layout = Self::without_index(repo, inputs);
        layout.hash_to_idx = Self::index_of(&repo.rows);
        layout
    }

    /// Each commit's row: [`Self::hash_to_idx`]. The refresh's thread builds it first and
    /// walks the rows with it while they are laid out ([`Self::without_index`]).
    pub fn index_of(rows: &[Arc<Row>]) -> HashMap<String, usize> {
        rows.iter()
            .enumerate()
            .map(|(i, r)| (r.hash.clone(), i))
            .collect()
    }

    /// [`Self::with_inputs`] with an empty [`Self::hash_to_idx`], for [`Self::index_of`]
    /// `repo`'s rows to be put there.
    pub fn without_index(repo: &RepoState, inputs: LayoutInputs) -> Self {
        // Each row's layout is stored compact as soon as it is made: whole, a page of a
        // history with hundreds of lanes open is a thousand lines a row.
        let mut layouts = LaneStore::default();
        let mut max_lanes = 1;
        let lanes = GraphLanes::lay_out_each(
            &repo.rows,
            inputs.head.as_deref(),
            inputs.has_wip,
            &inputs.stash_hashes,
            LaneOptions {
                path_filtered: inputs.filter_path.is_some(),
                first_parent: inputs.first_parent,
                search_results: inputs.search_results,
            },
            |layout| {
                max_lanes = max_lanes.max(max_lane_count(std::slice::from_ref(&layout)));
                layouts.push(&layout);
            },
        );
        Self {
            inputs,
            lanes,
            layouts,
            max_lanes,
            hash_to_idx: HashMap::new(),
            head_reachable: None,
        }
    }
}

/// Where the rows laid out stand, for a page of commits appended to them to be laid out on
/// another thread ([`crate::graph::GraphCanvasState::page_start`]).
pub struct PageStart {
    pub(crate) lanes: GraphLanes,
    pub(crate) store: LaneStoreTail,
    /// The stashes drawn ([`LayoutInputs::stash_hashes`]).
    pub(crate) stash_hashes: HashSet<String>,
}

impl PageStart {
    /// The layout of `rows`, appended to the rows this start was taken after: what
    /// [`GraphLanes::extend_each`] would make of them there. `None` when all the rows are to be
    /// laid out again (HEAD, which the working-tree row waits for, is among them).
    pub fn lay_out(self, rows: &[Arc<Row>]) -> Option<PageLayout> {
        let Self {
            lanes: lanes_before,
            mut store,
            stash_hashes,
        } = self;
        let mut lanes = lanes_before.clone();
        let mut max_lanes = 1;
        let laid_out = lanes.extend_each(rows, &stash_hashes, |layout| {
            max_lanes = max_lanes.max(max_lane_count(std::slice::from_ref(&layout)));
            store.push(&layout);
        });
        laid_out.then(|| PageLayout {
            lanes_before,
            stash_hashes,
            rows: rows
                .iter()
                .map(|row| (row.hash.clone(), row.parents.clone()))
                .collect(),
            lanes,
            layouts: store,
            max_lanes,
        })
    }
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

    /// The canvas of `repo` laid out on its own thread.
    fn laid_out_here(repo: &RepoState) -> GraphCanvasState {
        let mut canvas = GraphCanvasState::default();
        canvas.update_cache(repo);
        assert_eq!(canvas.full_layouts_here, 1);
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
            canvas.update_cache(&repo);
            assert_eq!(
                canvas.full_layouts_here, 0,
                "{what}: taken, not laid out again"
            );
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
            canvas.update_cache(&longer);
            longer.rows.append(rows().into_iter().skip(4).collect());
            canvas.update_cache(&longer);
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
        canvas.update_cache(&made_for);
        assert_eq!(canvas.max_lanes, 99, "the very state it was made from");

        let mut others = states();
        others.retain(|(what, _)| *what != "plain");
        // The same count, first and last commits and HEAD, other commits between them.
        let mut other_rows = state();
        other_rows.rows.edit()[2] = row("g2", &["f1"]);
        other_rows.rows.edit()[1] = row("m1", &["c3", "g2"]);
        others.push(("other rows", other_rows));
        // The same rows, read again: a layout is only taken with the rows it was made from.
        others.push(("the rows read again", state()));
        let mut moved_head = state();
        moved_head.head = Some("c3".into());
        others.push(("HEAD elsewhere", moved_head));
        let mut other_repo = state();
        other_repo.root = "/other".into();
        others.push(("another repository", other_repo));
        for (what, repo) in others {
            let mut canvas = GraphCanvasState {
                layout_ahead: Some(ahead()),
                ..Default::default()
            };
            canvas.update_cache(&repo);
            assert_eq!(canvas.full_layouts_here, 1, "{what}: laid out again");
            assert!(canvas.layout_ahead.is_none(), "{what}: dropped");
            assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)), "{what}");
        }

        // Changed after the layout was made: the working tree read again since.
        let mut repo = state();
        let mut canvas = GraphCanvasState {
            layout_ahead: Some(FullLayout::of(&repo)),
            ..Default::default()
        };
        repo.changes = 1;
        canvas.update_cache(&repo);
        assert_eq!(canvas.full_layouts_here, 1);
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&repo)));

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
    fn page_after(laid_out: &RepoState, rows: &[Arc<Row>]) -> Option<PageLayout> {
        let mut canvas = GraphCanvasState::default();
        canvas.update_cache(laid_out);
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
                canvas.update_cache(&shorter);
                let start = canvas.page_start(&shorter).expect("all the rows laid out");
                let page = start.lay_out(&repo.rows[cut..]);
                let made = page.is_some();
                canvas.page_ahead = page;
                canvas.update_cache(&repo);
                assert!(canvas.page_ahead.is_none(), "{what}");
                assert_eq!(canvas.pages_laid_out_here, 0, "{what}: taken");
                // The working-tree row waiting for HEAD on the page: everything laid out
                // again, as without a page ahead.
                let full_layouts = if made { 1 } else { 2 };
                assert_eq!(canvas.full_layouts_here, full_layouts, "{what}");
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
        let marked = |page: Option<PageLayout>| {
            let mut page = page.expect("laid out");
            page.max_lanes = 99;
            page
        };
        let canvas_with = |page: PageLayout| {
            let mut canvas = GraphCanvasState::default();
            canvas.update_cache(&shorter);
            canvas.page_ahead = Some(page);
            canvas
        };

        let mut canvas = canvas_with(marked(page_after(&shorter, &repo.rows[cut..])));
        canvas.update_cache(&repo);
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
            canvas.update_cache(&repo);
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
        moved.head = Some("c3".into());
        canvas.update_cache(&moved);
        assert!(canvas.page_ahead.is_none());
        assert_eq!(drawn(&canvas), drawn(&laid_out_here(&moved)));
    }
}
