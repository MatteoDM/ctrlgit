//! The lanes of all of a state's rows, laid out where the state is read.
//!
//! A history read again whole (a refresh after the refs moved, or `HistoryPage::Reload` when a
//! page of commits cannot be appended) has every row laid out again: 3.75 s for 283 000 rows
//! of the Linux kernel. The refresh's background thread lays them out with the rows it read
//! ([`FullLayout::of`]) and hands the layout over with them; the canvas takes it in place of
//! laying out on the UI thread when it was made from the very rows and settings it draws
//! ([`LayoutInputs`]), and lays out itself otherwise. The old rows stay drawn, with their own
//! layout, until the new ones and theirs arrive together.

use crate::graph::lane_store::LaneStore;
use crate::graph::lanes::{GraphLanes, LaneOptions, max_lane_count};
use ctrlgit_core::types::{Filter, RepoState};
use std::collections::{HashMap, HashSet};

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
        let hash = |row: Option<&ctrlgit_core::types::Row>| {
            row.map(|r| r.hash.clone()).unwrap_or_default()
        };
        Self {
            root: repo.root.clone(),
            head: repo.head.clone(),
            has_wip: has_wip(repo),
            filter_path: filter_path(repo),
            first_parent: repo.first_parent,
            stash_hashes: repo
                .stashes
                .iter()
                .filter(|s| !crate::branch_menu::is_stash_muted(repo, &s.r#ref, &s.hash))
                .map(|s| s.hash.clone())
                .collect(),
            rows_at: repo.rows.as_ptr() as usize,
            rows_len: repo.rows.len(),
            first_hash: hash(repo.rows.first()),
            last_hash: hash(repo.rows.last()),
        }
    }
}

/// The path the history is filtered to, if it is.
pub fn filter_path(repo: &RepoState) -> Option<String> {
    match &repo.filter {
        Some(Filter::Path { path, .. }) => Some(path.clone()),
        _ => None,
    }
}

/// Whether the graph has the working-tree row on top: there are changes, under the path
/// when the history is filtered to one.
pub fn has_wip(repo: &RepoState) -> bool {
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
}

impl FullLayout {
    /// The layout of `repo`'s rows, on the thread that read them.
    pub fn of(repo: &RepoState) -> Self {
        Self::with_inputs(repo, LayoutInputs::of(repo))
    }

    /// The layout of `repo`'s rows, `inputs` being [`LayoutInputs::of`] it.
    pub fn with_inputs(repo: &RepoState, inputs: LayoutInputs) -> Self {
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
            },
            |layout| {
                max_lanes = max_lanes.max(max_lane_count(std::slice::from_ref(&layout)));
                layouts.push(&layout);
            },
        );
        let hash_to_idx = repo
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.hash.clone(), i))
            .collect();
        Self {
            inputs,
            lanes,
            layouts,
            max_lanes,
            hash_to_idx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::GraphCanvasState;
    use ctrlgit_core::types::{FileChange, GraphRow, Row, Scope, Stash};

    fn row(hash: &str, parents: &[&str]) -> Row {
        Row {
            hash: hash.to_string(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author: String::new(),
            email: String::new(),
            date: 0,
            subject: String::new(),
            description: String::new(),
            graph: GraphRow {
                col: 0,
                color: 0,
                top: vec![],
                bottom: vec![],
            },
        }
    }

    /// A stash on `c3`, a merge of a side branch, and the history they share.
    fn rows() -> Vec<Row> {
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
            rows: rows(),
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
        vec![
            ("plain", state()),
            ("working-tree row", wip),
            ("working-tree row waiting for HEAD", wip_head_below),
            ("stash muted", muted),
            ("path filter", path),
            ("first parent", first_parent),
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
            longer.rows.truncate(4);
            let mut canvas = GraphCanvasState {
                layout_ahead: Some(FullLayout::of(&longer)),
                ..Default::default()
            };
            canvas.update_cache(&longer);
            longer.rows.extend(rows().into_iter().skip(4));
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
        other_rows.rows[2] = row("g2", &["f1"]);
        other_rows.rows[1] = row("m1", &["c3", "g2"]);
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
}
