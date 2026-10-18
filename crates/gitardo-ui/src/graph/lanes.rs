use std::collections::HashMap;
use gitardo_core::types::Row;

#[derive(Debug, Clone)]
pub struct LaneConnection {
    pub from_col: usize,
    pub to_col: usize,
    pub color_idx: usize,
}

#[derive(Debug, Clone)]
pub struct RowLayout {
    pub col: usize,
    pub color_idx: usize,
    pub is_merge: bool,
    /// Lines passing through or originating/ending at this row
    /// From top of the row (y_top) to commit dot (y_center)
    pub top_lines: Vec<LaneConnection>,
    /// From commit dot (y_center) to bottom of the row (y_bottom)
    pub bottom_lines: Vec<LaneConnection>,
    /// Active pass-through lanes on other columns
    pub passthrough_lanes: Vec<usize>,
}

pub fn compute_graph_lanes(rows: &[Row]) -> Vec<RowLayout> {
    if rows.is_empty() {
        return Vec::new();
    }

    let mut layouts: Vec<RowLayout> = Vec::with_capacity(rows.len());
    let mut active_lanes: Vec<Option<String>> = Vec::new();
    let mut commit_to_col: HashMap<String, usize> = HashMap::new();

    // Map each hash to its index in rows for fast parent lookup
    let hash_to_row_idx: HashMap<&str, usize> = rows
        .iter()
        .enumerate()
        .map(|(idx, r)| (r.hash.as_str(), idx))
        .collect();

    for row in rows {
        let hash = &row.hash;
        let is_merge = row.parents.len() > 1;

        // Find or assign column for current commit
        let col = if let Some(&c) = commit_to_col.get(hash) {
            c
        } else {
            // Find first available slot in active_lanes or append
            let slot = active_lanes
                .iter()
                .position(|lane| lane.is_none())
                .unwrap_or(active_lanes.len());
            if slot < active_lanes.len() {
                active_lanes[slot] = Some(hash.clone());
            } else {
                active_lanes.push(Some(hash.clone()));
            }
            slot
        };

        // Free this lane slot since we reached the commit
        if col < active_lanes.len() {
            active_lanes[col] = None;
        }

        let mut bottom_lines = Vec::new();

        // Connect to parents
        for (p_idx, parent_hash) in row.parents.iter().enumerate() {
            // Only trace if parent is in the loaded rows
            if hash_to_row_idx.contains_key(parent_hash.as_str()) {
                let parent_col = if let Some(&pc) = commit_to_col.get(parent_hash) {
                    pc
                } else if p_idx == 0 && col < active_lanes.len() && active_lanes[col].is_none() {
                    // First parent can inherit the same column if free
                    active_lanes[col] = Some(parent_hash.clone());
                    commit_to_col.insert(parent_hash.clone(), col);
                    col
                } else {
                    // Assign to next free lane
                    let slot = active_lanes
                        .iter()
                        .position(|lane| lane.is_none())
                        .unwrap_or(active_lanes.len());
                    if slot < active_lanes.len() {
                        active_lanes[slot] = Some(parent_hash.clone());
                    } else {
                        active_lanes.push(Some(parent_hash.clone()));
                    }
                    commit_to_col.insert(parent_hash.clone(), slot);
                    slot
                };

                bottom_lines.push(LaneConnection {
                    from_col: col,
                    to_col: parent_col,
                    color_idx: if p_idx == 0 { col } else { parent_col },
                });
            }
        }

        // Collect pass-through lanes
        let mut passthroughs = Vec::new();
        for (l_idx, lane_opt) in active_lanes.iter().enumerate() {
            if lane_opt.is_some() && l_idx != col {
                passthroughs.push(l_idx);
            }
        }

        // Top line connects from child commit to this commit
        let mut top_lines = Vec::new();
        top_lines.push(LaneConnection {
            from_col: col,
            to_col: col,
            color_idx: col,
        });

        layouts.push(RowLayout {
            col,
            color_idx: col,
            is_merge,
            top_lines,
            bottom_lines,
            passthrough_lanes: passthroughs,
        });
    }

    layouts
}
