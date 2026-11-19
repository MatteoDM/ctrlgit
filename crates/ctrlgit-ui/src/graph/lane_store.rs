//! The graph's lane layouts kept compact: on a history with hundreds of lanes open (the Linux
//! kernel keeps 500-700), each row's layout is a thousand lines, nearly all of them the lanes
//! going straight through, the same as in the row above. Kept whole, 300 000 rows of the kernel
//! held about 10 GB.
//!
//! Each row is kept as the difference from what the row above predicts: its lanes going on
//! (the top), and the top's straight lanes that are not the commit's (the bottom), plus the
//! lines that differ (a lane converging, a line to a parent). The row's layout is rebuilt from
//! the row above's, so the rows on screen are rebuilt from the nearest checkpoint, where the
//! bottom of the row above is kept whole.
//!
//! What is drawn is always the layout [`GraphLanes`](super::lanes::GraphLanes) made. As soon as
//! a row is stored, its ops are checked against its layout ([`gives`]): with the predictions
//! the view will make (the same [`predict_top`] and [`predict_bottom`], from the same lines,
//! since the rows above are rebuilt exactly), [`apply`] must give every line, in order, with
//! no copy past a prediction. A row that would not come back the same is stored whole (its
//! lines, nothing taken from the prediction). The encoding gives every row back by its
//! construction; the check keeps that true whatever a later change to it does.

use super::lanes::{GraphLine, GraphRowLayout};
use std::ops::Range;

/// Rows between two checkpoints: rows on screen are rebuilt from up to this many rows above.
const CHECKPOINT_ROWS: usize = 128;

/// Rows rebuilt around the ones asked for, so scrolling a few rows does not rebuild them all.
const WINDOW_MARGIN: usize = 24;

/// No line reaches the lane yet ([`predict_top`]).
const NO_LINE: u32 = u32::MAX;

/// One step of a row's top or bottom, applied to the prediction from the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    /// The next `n` predicted lines, as predicted.
    Copy(u32),
    /// The next `n` predicted lines are not in the row.
    Skip(u32),
    /// The row's next line is the store's next explicit line.
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RowHead {
    col: usize,
    color: usize,
    is_merge: bool,
    top_ops: u32,
    bottom_ops: u32,
}

/// Where the rows from a checkpoint on start: their ops, their lines, and the bottom of the
/// row above, whole.
#[derive(Debug, PartialEq, Eq)]
struct Checkpoint {
    op: usize,
    line: usize,
    bottom_above: Box<[GraphLine]>,
}

/// The lanes going on below a row whose bottom is `above`: one straight line per lane the
/// bottom reaches, in lane order, with the colour and the dashes of its straight line into
/// that lane when there is one, else of the first line reaching it.
fn predict_top(above: &[GraphLine], by_lane: &mut Vec<u32>, out: &mut Vec<GraphLine>) {
    by_lane.clear();
    for (index, line) in above.iter().enumerate() {
        if by_lane.len() <= line.to {
            by_lane.resize(line.to + 1, NO_LINE);
        }
        let slot = &mut by_lane[line.to];
        if *slot == NO_LINE || line.from == line.to {
            *slot = index as u32;
        }
    }
    out.clear();
    out.extend(
        by_lane
            .iter()
            .filter(|index| **index != NO_LINE)
            .map(|index| {
                let line = above[*index as usize];
                GraphLine {
                    from: line.to,
                    ..line
                }
            }),
    );
}

/// The straight lines of a row's top that go on below it, all but the commit's lane.
fn predict_bottom(top: &[GraphLine], col: usize, out: &mut Vec<GraphLine>) {
    out.clear();
    out.extend(
        top.iter()
            .filter(|line| line.from == line.to && line.from != col)
            .copied(),
    );
}

/// `predicted` changed by `ops` into `out`; how many of `lines` it took.
fn apply(
    predicted: &[GraphLine],
    ops: &[Op],
    lines: &[GraphLine],
    out: &mut Vec<GraphLine>,
) -> usize {
    out.clear();
    let (mut next, mut taken) = (0, 0);
    for op in ops {
        match *op {
            Op::Copy(n) => {
                // Never past the prediction: a row is stored compact only when `gives` found
                // every copy inside it.
                let end = (next + n as usize).min(predicted.len());
                if let Some(copied) = predicted.get(next..end) {
                    out.extend_from_slice(copied);
                }
                next = end;
            }
            Op::Skip(n) => next += n as usize,
            Op::Line => {
                if let Some(line) = lines.get(taken) {
                    out.push(*line);
                }
                taken += 1;
            }
        }
    }
    taken
}

/// Whether [`apply`] gives exactly `actual` from `predicted`, `ops` and `lines`, with every
/// copy and line inside what it has: how many of `lines` it takes, compared in place.
fn gives(
    predicted: &[GraphLine],
    ops: &[Op],
    lines: &[GraphLine],
    actual: &[GraphLine],
) -> Option<usize> {
    let (mut next, mut taken, mut at) = (0, 0, 0);
    for op in ops {
        match *op {
            Op::Copy(n) => {
                let n = n as usize;
                if predicted.get(next..next + n)? != actual.get(at..at + n)? {
                    return None;
                }
                next += n;
                at += n;
            }
            Op::Skip(n) => next += n as usize,
            Op::Line => {
                if lines.get(taken)? != actual.get(at)? {
                    return None;
                }
                taken += 1;
                at += 1;
            }
        }
    }
    (at == actual.len()).then_some(taken)
}

/// The ops turning `predicted` into `actual`, appended to `ops` (explicit lines to `lines`);
/// how many ops. Exact or not, the result is checked ([`gives`]) before it is kept.
fn encode(
    predicted: &[GraphLine],
    actual: &[GraphLine],
    ops: &mut Vec<Op>,
    lines: &mut Vec<GraphLine>,
) -> u32 {
    let start = ops.len();
    // A run joins the op before it, never one of the row before.
    let push = |ops: &mut Vec<Op>, op: Op| {
        let own = ops.len() > start;
        match (ops.last_mut(), op) {
            (Some(Op::Copy(n)), Op::Copy(m)) if own => *n += m,
            (Some(Op::Skip(n)), Op::Skip(m)) if own => *n += m,
            _ => ops.push(op),
        }
    };
    let (mut next, mut k) = (0, 0);
    while k < actual.len() {
        // The lines as predicted, in one run.
        let run = predicted[next.min(predicted.len())..]
            .iter()
            .zip(&actual[k..])
            .take_while(|(p, a)| p == a)
            .count();
        if run > 0 {
            push(ops, Op::Copy(run as u32));
            next += run;
            k += run;
            continue;
        }
        let line = actual[k];
        match predicted.get(next) {
            // A predicted lane before this line's is not in the row.
            Some(p) if p.to < line.from => {
                push(ops, Op::Skip(1));
                next += 1;
            }
            // The predicted lane's line is another one (a lane converging).
            Some(p) if p.to == line.from => {
                push(ops, Op::Skip(1));
                push(ops, Op::Line);
                lines.push(line);
                next += 1;
                k += 1;
            }
            _ => {
                push(ops, Op::Line);
                lines.push(line);
                k += 1;
            }
        }
    }
    (ops.len() - start) as u32
}

/// Buffers for the predictions, reused from row to row.
#[derive(Default, Debug)]
struct Scratch {
    by_lane: Vec<u32>,
    top: Vec<GraphLine>,
    bottom: Vec<GraphLine>,
}

/// Rebuilds the row after the one whose bottom is `above` into `top` and `bottom`; `ops` and
/// `lines` are the row's own.
fn decode_row(
    above: &[GraphLine],
    head: &RowHead,
    ops: &[Op],
    lines: &[GraphLine],
    scratch: &mut Scratch,
    top: &mut Vec<GraphLine>,
    bottom: &mut Vec<GraphLine>,
) {
    let (top_ops, bottom_ops) = ops.split_at(head.top_ops as usize);
    predict_top(above, &mut scratch.by_lane, &mut scratch.top);
    let used = apply(&scratch.top, top_ops, lines, top);
    predict_bottom(top, head.col, &mut scratch.bottom);
    apply(&scratch.bottom, bottom_ops, &lines[used..], bottom);
}

/// The layouts of the graph's rows (the working-tree row first when there is one), compact,
/// and the rows last asked for rebuilt whole.
#[derive(Default, Debug)]
pub struct LaneStore {
    /// The row the first one stored is: 0, but for the rows of a [`LaneStoreTail`], which go
    /// after another store's. Only where its checkpoints fall depends on it.
    first_row: usize,
    heads: Vec<RowHead>,
    ops: Vec<Op>,
    lines: Vec<GraphLine>,
    checkpoints: Vec<Checkpoint>,
    /// What the next row stored is encoded against: the prediction of its top, from the
    /// bottom of the last row (the same [`predict_top`] the view runs on the rebuilt row).
    next_top: Vec<GraphLine>,
    /// The bottom of the last row, kept only when the next row starts a checkpoint.
    checkpoint_bottom: Vec<GraphLine>,
    scratch: Scratch,
    /// Rows stored whole, their encoding not giving them back.
    whole_rows: usize,
    /// The rows rebuilt last, from `window_start`; their buffers are reused.
    window: Vec<GraphRowLayout>,
    window_start: usize,
    window_len: usize,
    /// The rows replayed from a checkpoint up to the window.
    replay: Scratch,
    replay_above: Vec<GraphLine>,
    replay_top: Vec<GraphLine>,
    replay_bottom: Vec<GraphLine>,
}

impl LaneStore {
    pub fn len(&self) -> usize {
        self.heads.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heads.is_empty()
    }

    /// Stores `layout` as the next row.
    pub fn push(&mut self, layout: &GraphRowLayout) {
        self.push_with(layout, |_, _, _| {});
    }

    /// [`Self::push`], with `tamper` given the row's ops, the store's lines and where the row's
    /// own start, before they are checked: a test makes them wrong there, to see the row kept
    /// whole.
    fn push_with(
        &mut self,
        layout: &GraphRowLayout,
        tamper: impl FnOnce(&mut [Op], &mut Vec<GraphLine>, usize),
    ) {
        let row = self.first_row + self.heads.len();
        if row.is_multiple_of(CHECKPOINT_ROWS) {
            self.checkpoints.push(Checkpoint {
                op: self.ops.len(),
                line: self.lines.len(),
                bottom_above: std::mem::take(&mut self.checkpoint_bottom).into_boxed_slice(),
            });
        }
        let (op_start, line_start) = (self.ops.len(), self.lines.len());
        let mut head = RowHead {
            col: layout.col,
            color: layout.color,
            is_merge: layout.is_merge,
            top_ops: 0,
            bottom_ops: 0,
        };
        head.top_ops = encode(&self.next_top, &layout.top, &mut self.ops, &mut self.lines);
        predict_bottom(&layout.top, layout.col, &mut self.scratch.bottom);
        head.bottom_ops = encode(
            &self.scratch.bottom,
            &layout.bottom,
            &mut self.ops,
            &mut self.lines,
        );
        tamper(&mut self.ops[op_start..], &mut self.lines, line_start);

        // What the view will rebuild, compared with the layout: the rows above are rebuilt
        // exactly, so its predictions are `next_top` and the bottom one made here from the
        // same top. The view finds a row's lines by counting its `Line` ops, so the row must
        // have exactly that many, all of them used: one more or less would shift every row
        // after it up to the next checkpoint.
        let ops = &self.ops[op_start..];
        let (top_ops, bottom_ops) = ops.split_at(head.top_ops as usize);
        let lines = &self.lines[line_start..];
        let counted = ops.iter().filter(|op| **op == Op::Line).count();
        let exact = counted == lines.len()
            && gives(&self.next_top, top_ops, lines, &layout.top).is_some_and(|used| {
                gives(
                    &self.scratch.bottom,
                    bottom_ops,
                    &lines[used..],
                    &layout.bottom,
                ) == Some(lines.len() - used)
            });
        if !exact {
            self.whole_rows += 1;
            self.ops.truncate(op_start);
            self.lines.truncate(line_start);
            self.ops.extend(std::iter::repeat_n(
                Op::Line,
                layout.top.len() + layout.bottom.len(),
            ));
            self.lines.extend_from_slice(&layout.top);
            self.lines.extend_from_slice(&layout.bottom);
            head.top_ops = layout.top.len() as u32;
            head.bottom_ops = layout.bottom.len() as u32;
        }
        self.heads.push(head);
        predict_top(
            &layout.bottom,
            &mut self.scratch.by_lane,
            &mut self.next_top,
        );
        if (row + 1).is_multiple_of(CHECKPOINT_ROWS) {
            self.checkpoint_bottom.clear();
            self.checkpoint_bottom.extend_from_slice(&layout.bottom);
        }
    }

    /// An empty tail of this store: rows pushed there are encoded as pushing them here would
    /// encode them, and [`Self::append`] adds them to it. Made where the rows are laid out on
    /// another thread (a page of commits appended to the history).
    pub fn tail(&self) -> LaneStoreTail {
        LaneStoreTail {
            from_top: self.next_top.clone(),
            from_checkpoint_bottom: self.checkpoint_bottom.clone(),
            store: LaneStore {
                first_row: self.len(),
                next_top: self.next_top.clone(),
                checkpoint_bottom: self.checkpoint_bottom.clone(),
                ..LaneStore::default()
            },
        }
    }

    /// Adds the rows of `tail` after the last one, as if each had been pushed here: `false`,
    /// and nothing added, unless it was made from this store as it is now (no row pushed or
    /// appended since [`Self::tail`]).
    pub fn append(&mut self, tail: LaneStoreTail) -> bool {
        debug_assert_eq!(self.first_row, 0, "a tail is appended to a whole store");
        if tail.store.first_row != self.len()
            || tail.from_top != self.next_top
            || tail.from_checkpoint_bottom != self.checkpoint_bottom
        {
            return false;
        }
        let LaneStore {
            heads,
            ops,
            lines,
            checkpoints,
            next_top,
            checkpoint_bottom,
            whole_rows,
            ..
        } = tail.store;
        let (op_base, line_base) = (self.ops.len(), self.lines.len());
        self.checkpoints
            .extend(checkpoints.into_iter().map(|checkpoint| Checkpoint {
                op: op_base + checkpoint.op,
                line: line_base + checkpoint.line,
                ..checkpoint
            }));
        self.heads.extend_from_slice(&heads);
        self.ops.extend_from_slice(&ops);
        self.lines.extend_from_slice(&lines);
        self.next_top = next_top;
        self.checkpoint_bottom = checkpoint_bottom;
        self.whole_rows += whole_rows;
        true
    }

    /// The layout of row `index`, when it is among the rows [`Self::prepare`] rebuilt last.
    pub fn get(&self, index: usize) -> Option<&GraphRowLayout> {
        if index < self.window_start || index >= self.window_start + self.window_len {
            return None;
        }
        self.window.get(index - self.window_start)
    }

    /// Rebuilds the rows of `rows` (and a margin around them) unless they were the last time,
    /// so that [`Self::get`] gives them.
    pub fn prepare(&mut self, rows: Range<usize>) {
        let end = rows.end.min(self.len());
        let start = rows.start.min(end);
        if start >= self.window_start
            && end <= self.window_start + self.window_len
            && self.window_len > 0
        {
            return;
        }
        let from = start.saturating_sub(WINDOW_MARGIN);
        let to = (end + WINDOW_MARGIN).min(self.len());
        self.rebuild_window(from, to);
    }

    /// The ops and the explicit lines of `head`'s row, the first ones at `op` and `line`.
    fn row_data(&self, head: &RowHead, op: usize, line: usize) -> (&[Op], &[GraphLine]) {
        let ops = &self.ops[op..op + (head.top_ops + head.bottom_ops) as usize];
        let explicit = ops.iter().filter(|o| **o == Op::Line).count();
        (ops, &self.lines[line..line + explicit])
    }

    fn rebuild_window(&mut self, from: usize, to: usize) {
        self.window_len = 0;
        self.window_start = from;
        if from >= to {
            return;
        }
        let checkpoint = from / CHECKPOINT_ROWS;
        let Some(cp) = self.checkpoints.get(checkpoint) else {
            return;
        };
        let (mut op, mut line) = (cp.op, cp.line);
        let mut above = std::mem::take(&mut self.replay_above);
        above.clear();
        above.extend_from_slice(&cp.bottom_above);
        let (mut top, mut bottom) = (
            std::mem::take(&mut self.replay_top),
            std::mem::take(&mut self.replay_bottom),
        );
        let mut scratch = std::mem::take(&mut self.replay);
        // The rows above the window, only for the bottom of the last one.
        for row in checkpoint * CHECKPOINT_ROWS..from {
            let head = self.heads[row];
            let (ops, lines) = self.row_data(&head, op, line);
            decode_row(
                &above,
                &head,
                ops,
                lines,
                &mut scratch,
                &mut top,
                &mut bottom,
            );
            op += ops.len();
            line += lines.len();
            std::mem::swap(&mut above, &mut bottom);
        }
        // The window's rows, straight into their buffers: each from the one above it.
        let mut window = std::mem::take(&mut self.window);
        for row in from..to {
            let head = self.heads[row];
            let (ops, lines) = self.row_data(&head, op, line);
            let slot = row - from;
            if window.len() <= slot {
                window.push(GraphRowLayout {
                    col: 0,
                    color: 0,
                    is_merge: false,
                    top: Vec::new(),
                    bottom: Vec::new(),
                });
            }
            let (before, rest) = window.split_at_mut(slot);
            let out = &mut rest[0];
            let row_above = match before.last() {
                Some(previous) => &previous.bottom[..],
                None => &above[..],
            };
            decode_row(
                row_above,
                &head,
                ops,
                lines,
                &mut scratch,
                &mut out.top,
                &mut out.bottom,
            );
            out.col = head.col;
            out.color = head.color;
            out.is_merge = head.is_merge;
            op += ops.len();
            line += lines.len();
        }
        self.window = window;
        self.replay = scratch;
        self.replay_above = above;
        self.replay_top = top;
        self.replay_bottom = bottom;
        self.window_len = to - from;
    }

    /// Every row's layout, rebuilt: for tests and checks, never for drawing.
    pub fn to_vec(&self) -> Vec<GraphRowLayout> {
        let mut scratch = Scratch::default();
        let mut out: Vec<GraphRowLayout> = Vec::with_capacity(self.len());
        let (mut op, mut line) = (0, 0);
        for head in &self.heads {
            let (ops, lines) = self.row_data(head, op, line);
            let mut layout = GraphRowLayout {
                col: head.col,
                color: head.color,
                is_merge: head.is_merge,
                top: Vec::new(),
                bottom: Vec::new(),
            };
            let above = out.last().map_or(&[][..], |row| &row.bottom[..]);
            decode_row(
                above,
                head,
                ops,
                lines,
                &mut scratch,
                &mut layout.top,
                &mut layout.bottom,
            );
            op += ops.len();
            line += lines.len();
            out.push(layout);
        }
        out
    }

    /// Rows stored whole because their encoding did not give them back.
    pub fn whole_rows(&self) -> usize {
        self.whole_rows
    }

    /// The heap the store holds, in bytes.
    pub fn heap_bytes(&self) -> usize {
        let line = std::mem::size_of::<GraphLine>();
        let lines = |v: &Vec<GraphLine>| v.capacity() * line;
        self.heads.capacity() * std::mem::size_of::<RowHead>()
            + self.ops.capacity() * std::mem::size_of::<Op>()
            + lines(&self.lines)
            + self
                .checkpoints
                .iter()
                .map(|c| c.bottom_above.len() * line)
                .sum::<usize>()
            + lines(&self.next_top)
            + lines(&self.checkpoint_bottom)
            + self
                .window
                .iter()
                .map(|w| lines(&w.top) + lines(&w.bottom))
                .sum::<usize>()
            + lines(&self.replay_above)
            + lines(&self.replay_top)
            + lines(&self.replay_bottom)
            + self.checkpoints.capacity() * std::mem::size_of::<Checkpoint>()
            + self.window.capacity() * std::mem::size_of::<GraphRowLayout>()
            + [&self.scratch, &self.replay]
                .iter()
                .map(|s| s.by_lane.capacity() * 4 + lines(&s.top) + lines(&s.bottom))
                .sum::<usize>()
    }
}

/// Rows stored after the last row of a [`LaneStore`], away from it ([`LaneStore::tail`]), to
/// be added to it by [`LaneStore::append`].
#[derive(Debug)]
pub struct LaneStoreTail {
    store: LaneStore,
    /// What the store's next row was to be encoded against when the tail was made: it is
    /// appended only to a store still there.
    from_top: Vec<GraphLine>,
    from_checkpoint_bottom: Vec<GraphLine>,
}

impl LaneStoreTail {
    /// Stores `layout` as the next row.
    pub fn push(&mut self, layout: &GraphRowLayout) {
        self.store.push(layout);
    }

    pub fn len(&self) -> usize {
        self.store.len()
    }

    pub fn is_empty(&self) -> bool {
        self.store.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::lanes::{GraphLanes, LaneOptions};
    use ctrlgit_core::types::{GraphRow, Row};
    use std::collections::HashSet;

    struct Rng(u64);
    impl Rng {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }
    }

    fn row(hash: String, parents: Vec<String>) -> Row {
        Row {
            hash,
            parents,
            author: String::new(),
            email: String::new(),
            date: 0,
            subject: String::new(),
            description: String::new(),
            graph: GraphRow {
                col: 0,
                color: 0,
                top: Vec::new(),
                bottom: Vec::new(),
            },
        }
    }

    /// A history of `n` commits: up to 4 parents, most near, some far, some not loaded.
    fn random_rows(rng: &mut Rng, n: usize) -> Vec<Row> {
        (0..n)
            .map(|i| {
                let count = match rng.below(20) {
                    0 => 0,
                    1..=4 => 2,
                    5 => 3 + rng.below(2) as usize,
                    _ => 1,
                };
                let parents = (0..count)
                    .map(|_| {
                        let reach = if rng.below(10) == 0 { 400 } else { 12 };
                        let parent = i + 1 + rng.below(reach) as usize;
                        if rng.below(40) == 0 {
                            format!("missing{parent}")
                        } else {
                            format!("h{parent}")
                        }
                    })
                    .collect();
                row(format!("h{i}"), parents)
            })
            .collect()
    }

    fn stored(layouts: &[GraphRowLayout]) -> LaneStore {
        let mut store = LaneStore::default();
        for layout in layouts {
            store.push(layout);
        }
        store
    }

    /// The rows rebuilt for the view, `len` at a time from `start` on, are the layouts.
    fn assert_windows(
        store: &mut LaneStore,
        layouts: &[GraphRowLayout],
        start: usize,
        len: usize,
        what: &str,
    ) {
        let mut at = start;
        while at < layouts.len() {
            let end = (at + len).min(layouts.len());
            store.prepare(at..end);
            for (index, layout) in layouts.iter().enumerate().take(end).skip(at) {
                assert_eq!(store.get(index), Some(layout), "{what}: row {index}");
            }
            at = end;
        }
    }

    #[test]
    fn every_row_is_rebuilt_as_laid_out_whatever_the_history_and_options() {
        for seed in 1..=8u64 {
            let mut rng = Rng(seed * 7919);
            let rows = random_rows(&mut rng, 2_000);
            let stashes: HashSet<String> = rows
                .iter()
                .filter(|_| rng.below(60) == 0)
                .map(|r| r.hash.clone())
                .collect();
            let head = format!("h{}", rng.below(30));
            let cases = [
                ("plain", None, false, false, false, false),
                (
                    "working tree",
                    Some(head.as_str()),
                    true,
                    false,
                    false,
                    false,
                ),
                (
                    "working tree waiting for HEAD",
                    Some("h999999"),
                    true,
                    false,
                    false,
                    false,
                ),
                ("path", Some(head.as_str()), true, true, false, false),
                (
                    "first parent",
                    Some(head.as_str()),
                    true,
                    false,
                    true,
                    false,
                ),
                (
                    "search results",
                    Some(head.as_str()),
                    true,
                    false,
                    false,
                    true,
                ),
            ];
            for (what, head, wip, path_filtered, first_parent, search_results) in cases {
                let options = LaneOptions {
                    path_filtered,
                    first_parent,
                    search_results,
                };
                let (_, layouts) =
                    GraphLanes::lay_out_with_options(&rows, head, wip, &stashes, options);
                let mut store = stored(&layouts);
                let what = format!("seed {seed}, {what}");
                assert_eq!(store.whole_rows(), 0, "{what}: every row kept compact");
                assert_eq!(store.to_vec(), layouts, "{what}");
                assert_windows(&mut store, &layouts, 0, 40, &what);
                // From the middle of a checkpoint's rows, and jumping back up.
                assert_windows(&mut store, &layouts, 700, 37, &what);
                store.prepare(10..50);
                assert_eq!(store.get(30), Some(&layouts[30]), "{what}: back up");
                let whole: usize = layouts
                    .iter()
                    .map(|l| {
                        std::mem::size_of::<GraphRowLayout>()
                            + (l.top.len() + l.bottom.len()) * std::mem::size_of::<GraphLine>()
                    })
                    .sum();
                // Rows without lines (the dots of search results) leave little to compact:
                // kept smaller all the same.
                let ratio = if search_results { 1 } else { 3 };
                assert!(
                    store.heap_bytes() * ratio < whole,
                    "{what}: {} bytes kept for {whole} laid out",
                    store.heap_bytes()
                );
            }
        }
    }

    #[test]
    fn any_layout_is_rebuilt_exactly_even_one_no_lane_algorithm_makes() {
        let mut rng = Rng(42);
        let line = |rng: &mut Rng| GraphLine {
            from: rng.below(6) as usize,
            to: rng.below(6) as usize,
            color: rng.below(4) as usize,
            is_dashed: rng.below(2) == 0,
            is_stash: rng.below(5) == 0,
        };
        // Lines in any order, repeated, lanes out of order: the prediction is then mostly
        // wrong, which costs room, never a line.
        let layouts: Vec<GraphRowLayout> = (0..700)
            .map(|_| GraphRowLayout {
                col: rng.below(6) as usize,
                color: rng.below(4) as usize,
                is_merge: rng.below(3) == 0,
                top: (0..rng.below(8)).map(|_| line(&mut rng)).collect(),
                bottom: (0..rng.below(8)).map(|_| line(&mut rng)).collect(),
            })
            .collect();
        let mut store = stored(&layouts);
        assert_eq!(store.to_vec(), layouts);
        assert_windows(&mut store, &layouts, 0, 50, "unpredictable rows");
        assert_windows(&mut store, &layouts, 300, 17, "unpredictable rows");
    }

    #[test]
    fn a_row_whose_encoding_does_not_give_it_back_is_kept_whole() {
        let rows = random_rows(&mut Rng(5), 900);
        let (_, layouts) = GraphLanes::lay_out(&rows, Some("h3"), true, &HashSet::new());
        let mut store = LaneStore::default();
        for (index, layout) in layouts.iter().enumerate() {
            // Every seventh row's encoding broken: a copy run one line short.
            store.push_with(layout, |ops, _, _| {
                if index % 7 == 3
                    && let Some(Op::Copy(n)) = ops.iter_mut().find(|op| matches!(op, Op::Copy(_)))
                {
                    *n -= 1;
                }
            });
        }
        assert!(
            store.whole_rows() > 50,
            "{} rows kept whole",
            store.whole_rows()
        );
        assert_eq!(store.to_vec(), layouts);
        assert_windows(&mut store, &layouts, 0, 45, "rows kept whole");
        assert_windows(&mut store, &layouts, 500, 23, "rows kept whole");
    }

    /// Everything a store encoded, to compare two of them.
    fn encoded(
        store: &LaneStore,
    ) -> (
        &[RowHead],
        &[Op],
        &[GraphLine],
        &[Checkpoint],
        &[GraphLine],
        &[GraphLine],
        usize,
    ) {
        (
            &store.heads,
            &store.ops,
            &store.lines,
            &store.checkpoints,
            &store.next_top,
            &store.checkpoint_bottom,
            store.whole_rows,
        )
    }

    /// Pushes `layout`, its encoding broken when `broken` (it is kept whole).
    fn push_maybe_broken(store: &mut LaneStore, layout: &GraphRowLayout, broken: bool) {
        store.push_with(layout, |ops, _, _| {
            if broken && let Some(Op::Copy(n)) = ops.iter_mut().find(|op| matches!(op, Op::Copy(_)))
            {
                *n -= 1;
            }
        });
    }

    #[test]
    fn rows_stored_in_a_tail_and_appended_are_stored_as_pushed_in_place() {
        let rows = random_rows(&mut Rng(41), 900);
        let (_, layouts) = GraphLanes::lay_out(&rows, Some("h3"), true, &HashSet::new());
        // Some rows kept whole, to see them counted after the append too.
        let broken = |index: usize| index % 97 == 5;
        let mut in_place = LaneStore::default();
        for (index, layout) in layouts.iter().enumerate() {
            push_maybe_broken(&mut in_place, layout, broken(index));
        }
        assert!(in_place.whole_rows() > 0);
        // Pages cut anywhere: on a checkpoint, next to one, empty, the whole history.
        let cuts = [0, 1, 127, 128, 129, 300, 384, 500, 899, layouts.len()];
        for (start, end) in cuts.iter().zip(cuts.iter().skip(1)).map(|(a, b)| (*a, *b)) {
            for (from, to) in [(start, end), (start, layouts.len()), (0, end)] {
                let mut store = LaneStore::default();
                for (index, layout) in layouts[..from].iter().enumerate() {
                    push_maybe_broken(&mut store, layout, broken(index));
                }
                let mut tail = store.tail();
                for (index, layout) in layouts.iter().enumerate().take(to).skip(from) {
                    push_maybe_broken(&mut tail.store, layout, broken(index));
                }
                assert_eq!(tail.len(), to - from);
                assert!(store.append(tail), "rows {from}..{to}");
                // The rest pushed in place after the append.
                for (index, layout) in layouts.iter().enumerate().skip(to) {
                    push_maybe_broken(&mut store, layout, broken(index));
                }
                assert_eq!(
                    encoded(&store),
                    encoded(&in_place),
                    "rows {from}..{to} appended"
                );
                assert_windows(&mut store, &layouts, 0, 61, "appended");
            }
        }
    }

    #[test]
    fn a_tail_is_appended_only_to_the_store_as_it_was_made_from() {
        let rows = random_rows(&mut Rng(43), 400);
        let (_, layouts) = GraphLanes::lay_out(&rows, None, false, &HashSet::new());
        let fill = |n: usize| stored(&layouts[..n]);
        let tail_of = |store: &LaneStore, from: usize| {
            let mut tail = store.tail();
            for layout in &layouts[from..from + 50] {
                tail.push(layout);
            }
            tail
        };

        // A row stored since the tail was made.
        let mut store = fill(200);
        let tail = tail_of(&store, 200);
        store.push(&layouts[200]);
        let before = encoded(&store).0.len();
        assert!(!store.append(tail));
        assert_eq!(encoded(&store).0.len(), before, "nothing added");

        // Another store with as many rows.
        let other_rows = random_rows(&mut Rng(44), 400);
        let (_, other) = GraphLanes::lay_out(&other_rows, None, false, &HashSet::new());
        let mut store = stored(&other[..200]);
        assert!(!store.append(tail_of(&fill(200), 200)));
        assert_eq!(store.to_vec(), other[..200].to_vec());

        // The store emptied and filled again up to the same row: the same rows, appended.
        let mut store = fill(200);
        let tail = tail_of(&store, 200);
        store = fill(200);
        assert!(store.append(tail));
        assert_eq!(store.to_vec(), layouts[..250].to_vec());
    }

    #[test]
    fn a_row_with_a_line_more_or_less_than_its_ops_is_kept_whole() {
        let rows = random_rows(&mut Rng(9), 700);
        let (_, layouts) = GraphLanes::lay_out(&rows, Some("h2"), true, &HashSet::new());
        let mut store = LaneStore::default();
        for (index, layout) in layouts.iter().enumerate() {
            store.push_with(layout, |_, lines, start| match index % 11 {
                // A line no op takes: the rows after it would read their lines one late.
                4 => lines.push(GraphLine {
                    from: 0,
                    to: 0,
                    color: 0,
                    is_dashed: false,
                    is_stash: false,
                }),
                // A line an op takes, gone: the row would read the next row's first line.
                8 if lines.len() > start => {
                    lines.pop();
                }
                _ => {}
            });
        }
        assert!(
            store.whole_rows() > 50,
            "{} rows kept whole",
            store.whole_rows()
        );
        assert_eq!(store.to_vec(), layouts);
        assert_windows(&mut store, &layouts, 0, 41, "lines miscounted");
        assert_windows(&mut store, &layouts, 250, 29, "lines miscounted");
    }

    #[test]
    fn rows_stored_while_others_are_shown_leave_those_and_join_them() {
        let rows = random_rows(&mut Rng(11), 1_200);
        let (_, layouts) = GraphLanes::lay_out(&rows, Some("h1"), true, &HashSet::new());
        let mut store = LaneStore::default();
        // A page at a time, the rows in view asked for between pages, as the canvas does.
        for page in layouts.chunks(500) {
            let shown = store.len().saturating_sub(30)..store.len();
            store.prepare(shown.clone());
            for layout in page {
                store.push(layout);
            }
            for row in shown.clone() {
                assert_eq!(store.get(row), Some(&layouts[row]), "row {row} still shown");
            }
            // The rows in view now reach into the page just stored.
            let across = shown.start..(shown.end + 40).min(store.len());
            store.prepare(across.clone());
            for row in across {
                assert_eq!(
                    store.get(row),
                    Some(&layouts[row]),
                    "row {row} across the pages"
                );
            }
        }
        assert_eq!(store.to_vec(), layouts);
    }

    #[test]
    fn rows_outside_the_last_rebuilt_ones_are_not_given() {
        let rows = random_rows(&mut Rng(3), 600);
        let (_, layouts) = GraphLanes::lay_out(&rows, None, false, &HashSet::new());
        let mut store = stored(&layouts);
        assert_eq!(store.get(0), None, "nothing rebuilt yet");
        store.prepare(500..520);
        assert_eq!(store.get(500), Some(&layouts[500]));
        assert_eq!(store.get(0), None, "far above the rows asked for");
        store.prepare(590..700);
        assert_eq!(store.get(599), Some(&layouts[599]));
        assert_eq!(store.get(600), None, "past the last row");
    }

    #[test]
    fn an_empty_store_gives_nothing() {
        let mut store = LaneStore::default();
        store.prepare(0..40);
        assert!(store.is_empty());
        assert_eq!(store.get(0), None);
        assert!(store.to_vec().is_empty());
    }
}
