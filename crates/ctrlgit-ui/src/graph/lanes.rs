use ctrlgit_core::types::Row;
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphLine {
    pub from: usize,
    pub to: usize,
    pub color: usize,
    pub is_dashed: bool,
    pub is_stash: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRowLayout {
    pub col: usize,
    pub color: usize,
    pub is_merge: bool,
    pub top: Vec<GraphLine>,
    pub bottom: Vec<GraphLine>,
}

/// The lane allocation: each open lane waits for one commit (the parent its line goes to), and
/// commits are assigned to lanes one row at a time with correct convergence and branch continuity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphLayout {
    lanes: Vec<Option<String>>,
    colors: Vec<usize>,
    stash_lanes: Vec<bool>,
    /// Lanes drawn dashed in their own colour: the working tree's line down to HEAD.
    wip_lanes: Vec<bool>,
    next_color: usize,
    pub is_path_filtered: bool,
    /// The rows follow only first parents (`git log --first-parent`): a merge's other parents
    /// are not among them, so no line goes to them (the merge is still drawn as one).
    pub first_parent: bool,
    /// The rows are the commits a search found, not the commits between them: each is a dot in
    /// the first lane, with no line to its parents. Those are rarely among the rows, and a lane
    /// waiting for each of them would stay open to the bottom of the graph, one more per row.
    pub dots_only: bool,
}

/// How the rows given to [`GraphLanes`] were read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LaneOptions {
    /// The history of a path: every line dashed.
    pub path_filtered: bool,
    /// `--first-parent`: see [`GraphLayout::first_parent`].
    pub first_parent: bool,
    /// The commits a search found: see [`GraphLayout::dots_only`].
    pub search_results: bool,
}

impl Default for GraphLayout {
    fn default() -> Self {
        Self::new()
    }
}

impl GraphLayout {
    pub fn new() -> Self {
        Self::with_options(false)
    }

    pub fn with_options(is_path_filtered: bool) -> Self {
        Self {
            lanes: Vec::new(),
            colors: Vec::new(),
            stash_lanes: Vec::new(),
            wip_lanes: Vec::new(),
            next_color: 0,
            is_path_filtered,
            first_parent: false,
            dots_only: false,
        }
    }

    pub fn next(&mut self, hash: &str, parents: &[String], is_stash: bool) -> GraphRowLayout {
        // At most a line per open lane, and one per parent: the room taken once, not grown
        // line by line (a history with hundreds of lanes open reallocated each row ten times).
        let mut top: Vec<GraphLine> = Vec::with_capacity(self.lanes.len() + 1);
        let mut bottom: Vec<GraphLine> = Vec::with_capacity(self.lanes.len() + parents.len() + 1);

        let existing_col = self.lanes.iter().position(|l| l.as_deref() == Some(hash));
        let is_tip = existing_col.is_none();
        let col = match existing_col {
            Some(c) => {
                if is_stash {
                    self.stash_lanes[c] = true;
                }
                c
            }
            None => self.alloc(hash, is_stash),
        };
        let color = self.colors[col];

        // Scan all lanes for convergence and pass-through
        for lane in 0..self.lanes.len() {
            // Compared in place: a copy of every open lane's hash on every row was half of the
            // layout's time on a history with hundreds of lanes open (the Linux kernel).
            let awaits_this = match self.lanes[lane].as_deref() {
                Some(h) => h == hash,
                None => continue,
            };

            if is_tip && lane == col {
                continue;
            }

            let is_stash_lane = self.stash_lanes[lane];
            let is_dashed = is_stash_lane || self.wip_lanes[lane] || self.is_path_filtered;
            let line = GraphLine {
                from: lane,
                to: lane,
                color: self.colors[lane],
                is_dashed,
                is_stash: is_stash_lane,
            };

            if awaits_this {
                // This lane was waiting for the current commit -> converges into col
                top.push(GraphLine {
                    from: lane,
                    to: col,
                    color: self.colors[lane],
                    is_dashed,
                    is_stash: is_stash_lane,
                });
                self.lanes[lane] = None;
                self.stash_lanes[lane] = false;
                self.wip_lanes[lane] = false;
            } else {
                // Pass-through lane continues straight through this row
                top.push(line);
                bottom.push(line);
            }
        }
        self.lanes[col] = None;

        // Process parents (none drawn between the commits a search found)
        let linked = if self.dots_only { &[][..] } else { parents };
        for (index, parent) in linked.iter().enumerate() {
            if (is_stash || self.first_parent) && index > 0 {
                // Stash commits branch solely off their base commit (parent 0); a first-parent
                // history never walks the other parents.
                continue;
            }

            if index == 0 {
                // First parent continues straight down in the same column
                self.lanes[col] = Some(parent.clone());
                self.stash_lanes[col] = is_stash;
                self.wip_lanes[col] = false;
                bottom.push(GraphLine {
                    from: col,
                    to: col,
                    color,
                    is_dashed: is_stash || self.is_path_filtered,
                    is_stash,
                });
                continue;
            }

            // Secondary parents (for merge commits)
            let parent_lane = match self.lanes.iter().position(|l| l.as_deref() == Some(parent)) {
                Some(l) => l,
                None => self.alloc(parent, false),
            };

            bottom.push(GraphLine {
                from: col,
                to: parent_lane,
                color: self.colors[parent_lane],
                is_dashed: is_stash || self.is_path_filtered,
                is_stash,
            });
        }

        // Trim trailing empty lanes to keep graph compact
        while let Some(None) = self.lanes.last() {
            self.lanes.pop();
            self.colors.pop();
            self.stash_lanes.pop();
            self.wip_lanes.pop();
        }

        GraphRowLayout {
            col,
            color,
            is_merge: parents.len() > 1 && !is_stash,
            top,
            bottom,
        }
    }

    /// The working-tree row on top, its line down to `parents` (HEAD) dashed in the colour of
    /// the lane it continues, through every row until HEAD.
    pub fn next_working_tree(&mut self, parents: &[String]) -> GraphRowLayout {
        let mut layout = self.next("WORKTREE", parents, false);
        // Among the commits a search found, the working tree's row is a dot of its own too.
        if !parents.is_empty() && !self.dots_only {
            self.wip_lanes[layout.col] = true;
            for line in &mut layout.bottom {
                line.is_dashed = true;
            }
        }
        layout
    }

    fn alloc(&mut self, hash: &str, is_stash: bool) -> usize {
        let lane = match self.lanes.iter().position(|l| l.is_none()) {
            Some(idx) => {
                self.lanes[idx] = Some(hash.to_string());
                self.colors[idx] = self.next_color;
                self.stash_lanes[idx] = is_stash;
                self.wip_lanes[idx] = false;
                idx
            }
            None => {
                let idx = self.lanes.len();
                self.lanes.push(Some(hash.to_string()));
                self.colors.push(self.next_color);
                self.stash_lanes.push(is_stash);
                self.wip_lanes.push(false);
                idx
            }
        };
        // The commits a search found are drawn as one line's dots, in one colour.
        if !self.dots_only {
            self.next_color += 1;
        }
        lane
    }
}

pub fn compute_graph_lanes(
    rows: &[Arc<Row>],
    head: Option<&str>,
    has_wip: bool,
    stash_hashes: &HashSet<String>,
) -> Vec<GraphRowLayout> {
    GraphLanes::lay_out(rows, head, has_wip, stash_hashes).1
}

/// The lanes of the graph's rows, kept after laying them out so that rows appended to the
/// history continue from where the last ones left the lanes: the same layouts as laying out
/// all the rows at once. Two equal `GraphLanes` lay out the same rows the same way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphLanes {
    layout: GraphLayout,
    /// HEAD, when the working-tree row waits for it and it is not among the rows laid out:
    /// once it comes, the working-tree row above links to it and everything is laid out again.
    wip_waits_for: Option<String>,
}

impl GraphLanes {
    /// The layouts of `rows`, after the working-tree row when `has_wip`.
    pub fn lay_out(
        rows: &[Arc<Row>],
        head: Option<&str>,
        has_wip: bool,
        stash_hashes: &HashSet<String>,
    ) -> (Self, Vec<GraphRowLayout>) {
        Self::lay_out_with_filter(rows, head, has_wip, stash_hashes, false)
    }

    /// The layouts of `rows`, after the working-tree row when `has_wip`, with path filter option.
    pub fn lay_out_with_filter(
        rows: &[Arc<Row>],
        head: Option<&str>,
        has_wip: bool,
        stash_hashes: &HashSet<String>,
        is_path_filtered: bool,
    ) -> (Self, Vec<GraphRowLayout>) {
        let options = LaneOptions {
            path_filtered: is_path_filtered,
            ..LaneOptions::default()
        };
        Self::lay_out_with_options(rows, head, has_wip, stash_hashes, options)
    }

    /// The layouts of `rows`, after the working-tree row when `has_wip`, read as `options` say.
    pub fn lay_out_with_options(
        rows: &[Arc<Row>],
        head: Option<&str>,
        has_wip: bool,
        stash_hashes: &HashSet<String>,
        options: LaneOptions,
    ) -> (Self, Vec<GraphRowLayout>) {
        let mut layouts = Vec::with_capacity(rows.len() + if has_wip { 1 } else { 0 });
        let lanes = Self::lay_out_each(rows, head, has_wip, stash_hashes, options, |layout| {
            layouts.push(layout)
        });
        (lanes, layouts)
    }

    /// [`Self::lay_out_with_options`], each row's layout handed to `each` as soon as it is made
    /// instead of all of them kept: a history with hundreds of lanes open holds a thousand
    /// lines a row.
    pub fn lay_out_each(
        rows: &[Arc<Row>],
        head: Option<&str>,
        has_wip: bool,
        stash_hashes: &HashSet<String>,
        options: LaneOptions,
        mut each: impl FnMut(GraphRowLayout),
    ) -> Self {
        let mut lanes = Self::above(rows, head, has_wip, options, &mut each);
        lanes.next_rows(rows, stash_hashes, each);
        lanes
    }

    /// The lanes as they stand above the first of `rows`: after the working-tree row, given to `each`,
    /// when `has_wip`. [`Self::next_rows`] goes on.
    pub fn above(
        rows: &[Arc<Row>],
        head: Option<&str>,
        has_wip: bool,
        options: LaneOptions,
        each: impl FnOnce(GraphRowLayout),
    ) -> Self {
        let mut layout = GraphLayout::with_options(options.path_filtered);
        layout.first_parent = options.first_parent;
        layout.dots_only = options.search_results;
        let mut lanes = Self {
            layout,
            wip_waits_for: None,
        };
        if has_wip {
            let parents = match head {
                Some(h) if rows.iter().any(|r| r.hash == h) => vec![h.to_string()],
                Some(h) => {
                    lanes.wip_waits_for = Some(h.to_string());
                    Vec::new()
                }
                None => Vec::new(),
            };
            each(lanes.layout.next_working_tree(&parents));
        }
        lanes
    }

    /// The layouts of `rows`, appended to the rows laid out so far; `None` when the rows above
    /// would change too and all of them must be laid out again.
    pub fn extend(
        &mut self,
        rows: &[Arc<Row>],
        stash_hashes: &HashSet<String>,
    ) -> Option<Vec<GraphRowLayout>> {
        let mut layouts = Vec::with_capacity(rows.len());
        self.extend_each(rows, stash_hashes, |layout| layouts.push(layout))
            .then_some(layouts)
    }

    /// [`Self::extend`], each row's layout handed to `each` as soon as it is made; `false`, and
    /// nothing laid out, when all the rows must be laid out again.
    pub fn extend_each(
        &mut self,
        rows: &[Arc<Row>],
        stash_hashes: &HashSet<String>,
        each: impl FnMut(GraphRowLayout),
    ) -> bool {
        if self.wait_for_one_of(rows) {
            return false;
        }
        self.next_rows(rows, stash_hashes, each);
        true
    }

    /// Whether the working-tree row waits for one of `rows`, `HEAD`: once it comes the line to it goes
    /// through the rows above, and all of them are laid out again.
    pub fn wait_for_one_of(&self, rows: &[Arc<Row>]) -> bool {
        (self.wip_waits_for.as_ref()).is_some_and(|head| rows.iter().any(|row| row.hash == *head))
    }

    /// The layouts of `rows`, which follow those laid out so far and bring nothing the working-tree row
    /// waits for.
    pub fn next_rows(
        &mut self,
        rows: &[Arc<Row>],
        stash_hashes: &HashSet<String>,
        mut each: impl FnMut(GraphRowLayout),
    ) {
        for row in rows {
            let is_stash = stash_hashes.contains(&row.hash);
            each(self.layout.next(&row.hash, &row.parents, is_stash));
        }
    }
}

pub fn max_lane_count(layouts: &[GraphRowLayout]) -> usize {
    let mut max = 0;
    for l in layouts {
        max = max.max(l.col);
        for line in &l.top {
            max = max.max(line.from).max(line.to);
        }
        for line in &l.bottom {
            max = max.max(line.from).max(line.to);
        }
    }
    max + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_linear_history() {
        let mut layout = GraphLayout::new();
        let r1 = layout.next("c3", &["c2".into()], false);
        assert_eq!(r1.col, 0);
        assert_eq!(r1.color, 0);

        let r2 = layout.next("c2", &["c1".into()], false);
        assert_eq!(r2.col, 0);
        assert_eq!(r2.color, 0);

        let r3 = layout.next("c1", &[], false);
        assert_eq!(r3.col, 0);
    }

    #[test]
    fn test_merge_and_convergence() {
        let mut layout = GraphLayout::new();
        // Merge commit m1 with parents c2 and f1
        let rm = layout.next("m1", &["c2".into(), "f1".into()], false);
        assert_eq!(rm.col, 0);
        assert!(rm.is_merge);
        assert_eq!(rm.bottom.len(), 2);
        // Second parent f1 allocated on lane 1
        assert_eq!(rm.bottom[1].from, 0);
        assert_eq!(rm.bottom[1].to, 1);

        // Commit c2 on main line
        let rc2 = layout.next("c2", &["c1".into()], false);
        assert_eq!(rc2.col, 0);

        // Feature branch commit f1 (converges into lane 1)
        let rf1 = layout.next("f1", &["c1".into()], false);
        assert_eq!(rf1.col, 1);

        // Base commit c1 where both branches converge
        let rc1 = layout.next("c1", &[], false);
        assert_eq!(rc1.col, 0);
        // rc1 should have top lines showing convergence from lane 1 to 0
        let has_convergence = rc1.top.iter().any(|line| line.from == 1 && line.to == 0);
        assert!(
            has_convergence,
            "Expected convergence line from lane 1 into col 0 at base commit"
        );
    }

    #[test]
    fn test_wip_connection() {
        let rows = vec![
            Arc::new(Row {
                hash: "c2".into(),
                parents: vec!["c1".into()],
                author: "".into(),
                email: "".into(),
                date: 0,
                subject: "".into(),
                description: String::new(),
                walked_at: Default::default(),
            }),
            Arc::new(Row {
                hash: "c1".into(),
                parents: vec![],
                author: "".into(),
                email: "".into(),
                date: 0,
                subject: "".into(),
                description: String::new(),
                walked_at: Default::default(),
            }),
        ];
        let layouts = compute_graph_lanes(&rows, Some("c2"), true, &HashSet::new());
        assert_eq!(layouts.len(), 3);
        // WIP at row 0
        assert_eq!(layouts[0].col, 0);
        assert_eq!(layouts[0].bottom.len(), 1);
        assert_eq!(layouts[0].bottom[0].from, 0);
        assert_eq!(layouts[0].bottom[0].to, 0);

        // Commit c2 at row 1 connects from WIP at row 0
        assert_eq!(layouts[1].col, 0);
        assert_eq!(layouts[1].top.len(), 1);
        assert_eq!(layouts[1].top[0].from, 0);
        assert_eq!(layouts[1].top[0].to, 0);
    }

    fn row(hash: &str, parents: &[&str]) -> Arc<Row> {
        Arc::new(Row {
            hash: hash.into(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author: "".into(),
            email: "".into(),
            date: 0,
            subject: "".into(),
            description: String::new(),
            walked_at: Default::default(),
        })
    }

    #[test]
    fn rows_appended_in_pages_get_the_layouts_of_laying_out_all_at_once() {
        // Two branches merged, a stash, a side branch left open across the pages.
        let rows = vec![
            row("s1", &["m1", "i1"]),
            row("m1", &["c4", "f2"]),
            row("c4", &["c3"]),
            row("f2", &["f1"]),
            row("x2", &["x1"]),
            row("c3", &["c2"]),
            row("f1", &["c2"]),
            row("c2", &["c1"]),
            row("x1", &["c1"]),
            row("c1", &[]),
        ];
        let stashes: HashSet<String> = ["s1".to_string()].into();
        for has_wip in [false, true] {
            let all = compute_graph_lanes(&rows, Some("m1"), has_wip, &stashes);
            // The working-tree row links to HEAD (m1, the second row) once it is laid out.
            let first = if has_wip { 2 } else { 1 };
            for page in first..rows.len() {
                let (mut lanes, mut layouts) =
                    GraphLanes::lay_out(&rows[..page], Some("m1"), has_wip, &stashes);
                for chunk in rows[page..].chunks(page) {
                    layouts.extend(lanes.extend(chunk, &stashes).expect("rows appended"));
                }
                assert_eq!(layouts, all, "pages of {page} rows, wip {has_wip}");
            }
        }
    }

    #[test]
    fn the_working_tree_row_waiting_for_head_lays_everything_out_again_when_it_comes() {
        let rows = [row("c3", &["c2"]), row("c2", &["c1"]), row("c1", &[])];
        let (mut lanes, _) = GraphLanes::lay_out(&rows[..1], Some("c2"), true, &HashSet::new());
        assert!(lanes.extend(&rows[1..], &HashSet::new()).is_none());
        // Without a working-tree row, or with HEAD already laid out, the rows just continue.
        let (mut lanes, _) = GraphLanes::lay_out(&rows[..1], Some("c2"), false, &HashSet::new());
        assert!(lanes.extend(&rows[1..], &HashSet::new()).is_some());
        let (mut lanes, _) = GraphLanes::lay_out(&rows[..1], Some("c3"), true, &HashSet::new());
        assert!(lanes.extend(&rows[1..], &HashSet::new()).is_some());
    }

    #[test]
    fn the_working_tree_line_is_dashed_down_to_head_in_its_lane_colour() {
        // A newer branch tip comes before HEAD (c2): the line passes through its row.
        let rows = [row("t1", &["c1"]), row("c2", &["c1"]), row("c1", &[])];
        let (_, layouts) = GraphLanes::lay_out(&rows, Some("c2"), true, &HashSet::new());
        let wip = &layouts[0];
        assert!(wip.bottom.iter().all(|l| l.is_dashed && !l.is_stash));
        let through = layouts[1]
            .top
            .iter()
            .find(|l| l.from == wip.col)
            .expect("the line passes t1");
        assert!(through.is_dashed);
        let into_head = layouts[2]
            .top
            .iter()
            .find(|l| l.from == wip.col)
            .expect("the line reaches c2");
        assert!(into_head.is_dashed && !into_head.is_stash);
        assert_eq!(into_head.color, wip.color);
        assert_eq!(
            layouts[2].color, wip.color,
            "HEAD continues the working tree's colour"
        );
        // Below HEAD its own line is solid again.
        assert!(layouts[2].bottom.iter().all(|l| !l.is_dashed));
    }

    #[test]
    fn test_stash_dashed_lines() {
        let mut layout = GraphLayout::new();
        // Stash commit branching off c1
        let rs = layout.next("s1", &["c1".into(), "index_tree".into()], true);
        assert!(!rs.is_merge);
        assert_eq!(rs.bottom.len(), 1);
        assert!(rs.bottom[0].is_dashed);

        // Regular commit c2 passing by
        let rc2 = layout.next("c2", &["c1".into()], false);
        // The pass-through for stash lane must be dashed
        assert!(rc2.bottom.iter().any(|l| l.is_dashed));

        // Base commit c1
        let rc1 = layout.next("c1", &[], false);
        // Top line connecting stash into c1 must be dashed
        assert!(rc1.top.iter().any(|l| l.is_dashed));
    }

    #[test]
    fn test_path_filter_dashed_bezier_lines() {
        let rows = vec![row("c3", &["c2"]), row("c2", &["c1"]), row("c1", &[])];
        let (_lanes, layouts) =
            GraphLanes::lay_out_with_filter(&rows, None, false, &HashSet::new(), true);
        assert_eq!(layouts.len(), 3);
        // c3 bottom line to c2 must be dashed and not stash
        assert!(layouts[0].bottom[0].is_dashed);
        assert!(!layouts[0].bottom[0].is_stash);
        // c2 top line from c3 must be dashed
        assert!(layouts[1].top[0].is_dashed);
        assert!(!layouts[1].top[0].is_stash);
        // c2 bottom line to c1 must be dashed
        assert!(layouts[1].bottom[0].is_dashed);
        assert!(!layouts[1].bottom[0].is_stash);
    }

    #[test]
    fn a_first_parent_history_draws_its_merges_without_a_lane_for_what_they_merged() {
        // `git log --first-parent`: the merge m lists f1 as its second parent, never walked.
        let rows = vec![row("m", &["b", "f1"]), row("b", &["a"]), row("a", &[])];
        let options = LaneOptions {
            first_parent: true,
            ..LaneOptions::default()
        };
        let (_lanes, layouts) =
            GraphLanes::lay_out_with_options(&rows, None, false, &HashSet::new(), options);
        assert!(layouts[0].is_merge, "the merge is still drawn as one");
        assert_eq!(layouts[0].bottom.len(), 1, "{:?}", layouts[0]);
        assert_eq!(max_lane_count(&layouts), 1, "no lane waits for f1");
        assert!(layouts.iter().all(|l| l.col == 0));

        // Without the option, f1 gets a lane of its own that stays open to the bottom.
        let (_lanes, layouts) = GraphLanes::lay_out_with_options(
            &rows,
            None,
            false,
            &HashSet::new(),
            LaneOptions::default(),
        );
        assert_eq!(max_lane_count(&layouts), 2);
    }

    #[test]
    fn the_commits_a_search_found_are_dots_in_one_lane_without_lines() {
        // Their parents are not among them (a cherry-pick and its source, a merge, commits of
        // other branches): no lane waits for any of them.
        let rows = vec![
            row("p2", &["x2"]),
            row("p1", &["x1"]),
            row("m", &["x3", "x4"]),
            row("c2", &["c1"]),
            row("c1", &[]),
        ];
        let options = LaneOptions {
            search_results: true,
            ..LaneOptions::default()
        };
        for has_wip in [false, true] {
            let (_lanes, layouts) = GraphLanes::lay_out_with_options(
                &rows,
                Some("p1"),
                has_wip,
                &HashSet::new(),
                options,
            );
            assert_eq!(layouts.len(), rows.len() + usize::from(has_wip));
            assert_eq!(max_lane_count(&layouts), 1, "wip {has_wip}: {layouts:?}");
            for layout in &layouts {
                assert_eq!((layout.col, layout.color), (0, 0), "{layout:?}");
                assert!(
                    layout.top.is_empty() && layout.bottom.is_empty(),
                    "{layout:?}"
                );
            }
            // A merge is still drawn as one.
            let merge = usize::from(has_wip) + 2;
            assert!(layouts[merge].is_merge);
        }

        // Without the option, each of them opens a lane that stays open to the bottom.
        let (_lanes, layouts) = GraphLanes::lay_out_with_options(
            &rows,
            None,
            false,
            &HashSet::new(),
            LaneOptions::default(),
        );
        assert!(max_lane_count(&layouts) > 3);
    }
}
