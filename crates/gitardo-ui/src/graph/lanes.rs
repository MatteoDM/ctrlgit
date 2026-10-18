use gitardo_core::types::Row;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphLine {
    pub from: usize,
    pub to: usize,
    pub color: usize,
}

#[derive(Debug, Clone)]
pub struct GraphRowLayout {
    pub col: usize,
    pub color: usize,
    pub is_merge: bool,
    pub top: Vec<GraphLine>,
    pub bottom: Vec<GraphLine>,
}

// Backward compatibility alias for canvas
pub type RowLayout = GraphRowLayout;
pub type LaneConnection = GraphLine;

/// Faithful port of the battle-tested Git Graph / VS Code lane allocation algorithm.
/// Assigns commits to lanes one row at a time with correct convergence and branch continuity.
pub struct GraphLayout {
    lanes: Vec<Option<String>>,
    colors: Vec<usize>,
    next_color: usize,
}

impl Default for GraphLayout {
    fn default() -> Self {
        Self::new()
    }
}

impl GraphLayout {
    pub fn new() -> Self {
        Self {
            lanes: Vec::new(),
            colors: Vec::new(),
            next_color: 0,
        }
    }

    pub fn next(&mut self, hash: &str, parents: &[String]) -> GraphRowLayout {
        let mut top: Vec<GraphLine> = Vec::new();
        let mut bottom: Vec<GraphLine> = Vec::new();

        let existing_col = self.lanes.iter().position(|l| l.as_deref() == Some(hash));
        let is_tip = existing_col.is_none();
        let col = match existing_col {
            Some(c) => c,
            None => self.alloc(hash),
        };
        let color = self.colors[col];

        // Scan all lanes for convergence and pass-through
        for lane in 0..self.lanes.len() {
            let awaited = match &self.lanes[lane] {
                Some(h) => h.clone(),
                None => continue,
            };

            if is_tip && lane == col {
                continue;
            }

            let line = GraphLine {
                from: lane,
                to: lane,
                color: self.colors[lane],
            };

            if awaited == hash {
                // This lane was waiting for the current commit -> converges into col
                top.push(GraphLine {
                    from: lane,
                    to: col,
                    color: self.colors[lane],
                });
                self.lanes[lane] = None;
            } else {
                // Pass-through lane continues straight through this row
                top.push(line);
                bottom.push(line);
            }
        }
        self.lanes[col] = None;

        // Process parents
        for (index, parent) in parents.iter().enumerate() {
            if index == 0 {
                // First parent continues straight down in the same column
                self.lanes[col] = Some(parent.clone());
                bottom.push(GraphLine {
                    from: col,
                    to: col,
                    color,
                });
                continue;
            }

            // Secondary parents (for merge commits)
            let parent_lane = match self.lanes.iter().position(|l| l.as_deref() == Some(parent)) {
                Some(l) => l,
                None => self.alloc(parent),
            };

            bottom.push(GraphLine {
                from: col,
                to: parent_lane,
                color: self.colors[parent_lane],
            });
        }

        // Trim trailing empty lanes to keep graph compact
        while let Some(None) = self.lanes.last() {
            self.lanes.pop();
            self.colors.pop();
        }

        GraphRowLayout {
            col,
            color,
            is_merge: parents.len() > 1,
            top,
            bottom,
        }
    }

    fn alloc(&mut self, hash: &str) -> usize {
        let lane = match self.lanes.iter().position(|l| l.is_none()) {
            Some(idx) => {
                self.lanes[idx] = Some(hash.to_string());
                self.colors[idx] = self.next_color;
                idx
            }
            None => {
                let idx = self.lanes.len();
                self.lanes.push(Some(hash.to_string()));
                self.colors.push(self.next_color);
                idx
            }
        };
        self.next_color += 1;
        lane
    }
}

pub fn compute_graph_lanes(rows: &[Row]) -> Vec<GraphRowLayout> {
    let mut layout = GraphLayout::new();
    rows.iter().map(|row| layout.next(&row.hash, &row.parents)).collect()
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
        let r1 = layout.next("c3", &["c2".into()]);
        assert_eq!(r1.col, 0);
        assert_eq!(r1.color, 0);

        let r2 = layout.next("c2", &["c1".into()]);
        assert_eq!(r2.col, 0);
        assert_eq!(r2.color, 0);

        let r3 = layout.next("c1", &[]);
        assert_eq!(r3.col, 0);
    }

    #[test]
    fn test_merge_and_convergence() {
        let mut layout = GraphLayout::new();
        // Merge commit m1 with parents c2 and f1
        let rm = layout.next("m1", &["c2".into(), "f1".into()]);
        assert_eq!(rm.col, 0);
        assert!(rm.is_merge);
        assert_eq!(rm.bottom.len(), 2);
        // Second parent f1 allocated on lane 1
        assert_eq!(rm.bottom[1].from, 0);
        assert_eq!(rm.bottom[1].to, 1);

        // Commit c2 on main line
        let rc2 = layout.next("c2", &["c1".into()]);
        assert_eq!(rc2.col, 0);

        // Feature branch commit f1 (converges into lane 1)
        let rf1 = layout.next("f1", &["c1".into()]);
        assert_eq!(rf1.col, 1);

        // Base commit c1 where both branches converge
        let rc1 = layout.next("c1", &[]);
        assert_eq!(rc1.col, 0);
        // rc1 should have top lines showing convergence from lane 1 to 0
        let has_convergence = rc1.top.iter().any(|line| line.from == 1 && line.to == 0);
        assert!(has_convergence, "Expected convergence line from lane 1 into col 0 at base commit");
    }
}

