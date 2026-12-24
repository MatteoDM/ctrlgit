//! Where things are: the two sides lined up row by row, the output's rows and where each came from,
//! and the scroll positions that keep the three zones together.

use super::*;

/// A displayed line of one side. Each side keeps its real file numbering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PaneLine {
    pub(super) text: String,
    pub(super) number: usize,
    pub(super) index_in_conflict: usize,
    pub(super) placeholder: bool,
    /// The other side has this line too, on the same row.
    pub(super) shared: bool,
}

/// One row shared by both panes. Inside a conflict the shorter side gets empty
/// rows, so the same conflict starts at the same height in A and B.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AlignedRow {
    pub(super) conflict: Option<usize>,
    /// The row above a conflict's lines, with the tick of the whole side.
    pub(super) header: bool,
    pub(super) current: Option<PaneLine>,
    pub(super) incoming: Option<PaneLine>,
}

/// One side's lines as one text, for their syntax colours: the file as that side has it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PaneText {
    pub(super) text: Arc<str>,
    /// Per row of the panes, its line in `text`, when it has one on this side.
    pub(super) line_of_row: Vec<Option<u32>>,
}

impl PaneText {
    pub(super) fn empty() -> Self {
        PaneText {
            text: Arc::from(""),
            line_of_row: Vec::new(),
        }
    }
}

/// The lines `side` shows in `rows`, one after the other.
pub(super) fn pane_text(rows: &[AlignedRow], side: Side) -> PaneText {
    let mut text = String::new();
    let mut line_of_row = Vec::with_capacity(rows.len());
    let mut count = 0;
    for row in rows {
        let line = match side {
            Side::Current => row.current.as_ref(),
            Side::Incoming => row.incoming.as_ref(),
        };
        match line.filter(|line| !line.placeholder && !row.header) {
            Some(line) => {
                text.push_str(&line.text);
                if !line.text.ends_with('\n') {
                    text.push('\n');
                }
                line_of_row.push(Some(count));
                count += 1;
            }
            None => line_of_row.push(None),
        }
    }
    PaneText {
        text: Arc::from(text),
        line_of_row,
    }
}

/// One row of a conflict: a line of each side, by its position in that side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BlockRow {
    pub(super) current: Option<usize>,
    pub(super) incoming: Option<usize>,
    /// Both lines are the same.
    pub(super) shared: bool,
}

/// The lines of a conflict's two sides, side by side: the lines they have alike on one row, so
/// what differs stands out.
pub(super) fn align_block(current: &[String], incoming: &[String]) -> Vec<BlockRow> {
    let shared = |a, b| BlockRow {
        current: Some(a),
        incoming: Some(b),
        shared: true,
    };
    let mut rows = Vec::new();
    let (mut a, mut b) = (0, 0);
    for hunk in line_hunks(&current.concat(), &incoming.concat()) {
        while a < hunk.before.start {
            rows.push(shared(a, b));
            a += 1;
            b += 1;
        }
        for offset in 0..hunk.before.len().max(hunk.after.len()) {
            rows.push(BlockRow {
                current: (offset < hunk.before.len()).then(|| hunk.before.start + offset),
                incoming: (offset < hunk.after.len()).then(|| hunk.after.start + offset),
                shared: false,
            });
        }
        a = hunk.before.end;
        b = hunk.after.end;
    }
    while a < current.len() {
        rows.push(shared(a, b));
        a += 1;
        b += 1;
    }
    rows
}

pub(super) fn aligned_rows(state: &ConflictEditorState) -> Vec<AlignedRow> {
    let mut rows = Vec::new();
    let mut conflict_index = 0;
    let mut current_number = 0;
    let mut incoming_number = 0;
    for piece in &state.pieces {
        match piece {
            ConflictPiece::Context(text) => {
                for line in text.split_inclusive('\n') {
                    current_number += 1;
                    incoming_number += 1;
                    let pane_line = |number| PaneLine {
                        text: line.to_string(),
                        number,
                        index_in_conflict: 0,
                        placeholder: false,
                        shared: false,
                    };
                    rows.push(AlignedRow {
                        conflict: None,
                        header: false,
                        current: Some(pane_line(current_number)),
                        incoming: Some(pane_line(incoming_number)),
                    });
                }
            }
            ConflictPiece::Conflict {
                current, incoming, ..
            } => {
                let conflict = Some(conflict_index);
                rows.push(AlignedRow {
                    conflict,
                    header: true,
                    current: None,
                    incoming: None,
                });
                let side_line =
                    |lines: &[String], index: Option<usize>, number: &mut usize, shared: bool| {
                        index.map(|index| {
                            *number += 1;
                            PaneLine {
                                text: lines[index].clone(),
                                number: *number,
                                index_in_conflict: index,
                                placeholder: false,
                                shared,
                            }
                        })
                    };
                // A side with no lines at all still gets a row to pick it by.
                let placeholder = |lines: &[String], first: bool| {
                    (lines.is_empty() && first).then(|| PaneLine {
                        text: String::new(),
                        number: 0,
                        index_in_conflict: 0,
                        placeholder: true,
                        shared: false,
                    })
                };
                for (row, block) in state.blocks[conflict_index].iter().enumerate() {
                    rows.push(AlignedRow {
                        conflict,
                        header: false,
                        current: side_line(
                            current,
                            block.current,
                            &mut current_number,
                            block.shared,
                        )
                        .or_else(|| placeholder(current, row == 0)),
                        incoming: side_line(
                            incoming,
                            block.incoming,
                            &mut incoming_number,
                            block.shared,
                        )
                        .or_else(|| placeholder(incoming, row == 0)),
                    });
                }
                if state.blocks[conflict_index].is_empty() {
                    rows.push(AlignedRow {
                        conflict,
                        header: false,
                        current: placeholder(current, true),
                        incoming: placeholder(incoming, true),
                    });
                }
                conflict_index += 1;
            }
        }
    }
    rows
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    Common,
    Side(Side),
    Unresolved(usize),
    Manual,
    /// An answer of the AI nobody reviewed yet.
    Ai(AiConfidence),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OutputRow {
    pub(super) origin: Origin,
    pub(super) text: String,
}

/// Marker lines around an unresolved conflict in the output, as git writes them.
const MARKER_CURRENT: &str = "<<<<<<< A\n";

const MARKER_SEPARATOR: &str = "=======\n";

const MARKER_INCOMING: &str = ">>>>>>> B\n";

/// Output rows built from the A/B selections, plus the rows of every conflict. A conflict with
/// nothing picked keeps both sides between conflict markers: until it is resolved it is in the
/// text, so the file cannot be saved with it silently left out.
pub(super) fn output_rows(state: &ConflictEditorState) -> (Vec<OutputRow>, Vec<Range<usize>>) {
    let mut rows = Vec::new();
    let mut ranges = Vec::new();
    let mut conflict_index = 0;
    for piece in &state.pieces {
        match piece {
            ConflictPiece::Context(text) => {
                for line in text.split_inclusive('\n') {
                    rows.push(OutputRow {
                        origin: Origin::Common,
                        text: line.to_string(),
                    });
                }
            }
            ConflictPiece::Conflict {
                current, incoming, ..
            } => {
                let start = rows.len();
                if state.is_picked(conflict_index) {
                    for choice in state
                        .choices
                        .get(conflict_index)
                        .map(Vec::as_slice)
                        .unwrap_or_default()
                    {
                        if let Some(text) = state.line_text(conflict_index, *choice) {
                            rows.push(OutputRow {
                                origin: Origin::Side(choice.side),
                                text: text.to_string(),
                            });
                        }
                    }
                } else {
                    let origin = Origin::Unresolved(conflict_index);
                    let mut push = |text: &str| {
                        let mut text = text.to_string();
                        if !text.ends_with('\n') {
                            text.push('\n');
                        }
                        rows.push(OutputRow { origin, text });
                    };
                    push(MARKER_CURRENT);
                    current.iter().for_each(|line| push(line));
                    push(MARKER_SEPARATOR);
                    incoming.iter().for_each(|line| push(line));
                    push(MARKER_INCOMING);
                }
                ranges.push(start..rows.len());
                conflict_index += 1;
            }
        }
    }
    // A side ending the file may have no final newline; another line after it would join it.
    let eol = if rows.iter().any(|row| row.text.ends_with("\r\n")) {
        "\r\n"
    } else {
        "\n"
    };
    let last = rows.len().saturating_sub(1);
    for row in &mut rows[..last] {
        if !row.text.ends_with('\n') {
            row.text.push_str(eol);
        }
    }
    (rows, ranges)
}

/// Whether a change to the lines `changed` reaches into the lines `range`. A change right before
/// or right after it does not.
fn touches(range: &Range<usize>, changed: &Range<usize>) -> bool {
    if changed.is_empty() {
        range.start < changed.start && changed.start < range.end
    } else if range.is_empty() {
        changed.start < range.start && range.start < changed.end
    } else {
        changed.start < range.end && range.start < changed.end
    }
}

/// Per conflict (by its lines in the generated output), whether a typed change reaches into it.
pub(super) fn edited_conflicts(ranges: &[Range<usize>], hunks: &[LineHunk]) -> Vec<bool> {
    ranges
        .iter()
        .map(|range| hunks.iter().any(|hunk| touches(range, &hunk.before)))
        .collect()
}

/// How the editable output lines map back to A, B or the common text.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct OutputLayout {
    /// The origin of every line of `proposal`.
    pub(super) origins: Vec<Origin>,
    /// `(line, conflict)`: the first line of each conflict still waiting for a resolution.
    pub(super) unresolved: Vec<(usize, usize)>,
    /// The lines of each conflict in the output, for navigation.
    pub(super) conflict_lines: Vec<Range<usize>>,
    /// Per conflict, whether text typed by hand changed its lines.
    pub(super) edited: Vec<bool>,
    /// Per conflict, whether it was edited by hand and has no conflict marker left.
    pub(super) resolved_by_hand: Vec<bool>,
    /// Whether a conflict marker was typed by hand, anywhere in the output.
    pub(super) typed_markers: bool,
    /// The first marker left in an Output that started from the file on disk
    /// ([`ConflictEditorState::marker_left`]).
    pub(super) marker_left: Option<(usize, String)>,
    /// The conflicts whose answer of the AI is still there as it came and was not accepted.
    pub(super) ai_review: Vec<usize>,
    /// Whether the output differs from the selections by anything else than those answers.
    pub(super) typed: bool,
    /// The conflicts in the overview ruler, in rows of the panes: the lane of what was removed
    /// while one waits for a resolution, the lane of what was added once it has one.
    pub(super) ruler_marks: Vec<RulerMark>,
}

/// Matches the edited output against the one built from the selections, line by line: lines
/// kept keep their origin, the changed ones are marked as typed by hand, and each conflict is
/// found again around them.
pub(super) fn output_layout(state: &ConflictEditorState) -> OutputLayout {
    let (rows, ranges) = output_rows(state);
    let lines = split_lines(Some(&state.proposal));
    let hunks = if state.has_manual_edits() {
        line_hunks(&state.generated_proposal, &state.proposal)
    } else {
        Vec::new()
    };
    let origin_of = |row: usize| rows.get(row).map_or(Origin::Manual, |row| row.origin);
    let mut origins = Vec::with_capacity(lines.len());
    let mut kept = 0;
    for hunk in &hunks {
        let unchanged = hunk.after.start - origins.len();
        origins.extend((0..unchanged).map(|offset| origin_of(kept + offset)));
        origins.extend(hunk.after.clone().map(|_| Origin::Manual));
        kept = hunk.before.end;
    }
    let unchanged = lines.len().saturating_sub(origins.len());
    origins.extend((0..unchanged).map(|offset| origin_of(kept + offset)));

    // Where a generated line position lands in the output. A conflict's first line skips text
    // typed right before it, its end stops before text typed right after it.
    let position = |line: usize, end: bool| -> usize {
        let mut moved = line as isize;
        for hunk in &hunks {
            if hunk.before.start < line && line < hunk.before.end {
                return if end {
                    hunk.after.end
                } else {
                    hunk.after.start
                };
            }
            let before = if end {
                hunk.before.end < line || (hunk.before.end == line && !hunk.before.is_empty())
            } else {
                hunk.before.end <= line
            };
            if !before {
                break;
            }
            moved += hunk.after.len() as isize - hunk.before.len() as isize;
        }
        moved.max(0) as usize
    };
    let edited = edited_conflicts(&ranges, &hunks);
    let conflict_lines: Vec<Range<usize>> = ranges
        .iter()
        .map(|range| {
            let start = position(range.start, false).min(lines.len());
            start..position(range.end, true).clamp(start, lines.len())
        })
        .collect();
    let mut marker_left = None;
    let (resolved_by_hand, typed_markers) = if state.disk_text {
        let marks: Vec<usize> = (0..lines.len())
            .filter(|line| state.is_marker_left(&lines[*line]))
            .collect();
        marker_left = marks
            .first()
            .map(|line| (line + 1, lines[*line].trim_end().to_string()));
        let marked = |range: &Range<usize>| marks.iter().any(|line| range.contains(line));
        (
            conflict_lines
                .iter()
                .zip(&edited)
                .map(|(range, edited)| *edited && !marked(range))
                .collect(),
            hunks.iter().any(|hunk| marked(&hunk.after)),
        )
    } else {
        let marked = |range: &Range<usize>| has_conflict_markers(&lines[range.clone()].concat());
        (
            conflict_lines
                .iter()
                .zip(&edited)
                .map(|(range, edited)| *edited && !marked(range))
                .collect(),
            hunks.iter().any(|hunk| marked(&hunk.after)),
        )
    };
    let unresolved = (0..ranges.len())
        .filter(|conflict| !edited[*conflict] && !state.is_picked(*conflict))
        .map(|conflict| (conflict_lines[conflict].start, conflict))
        .collect();
    let mut ai_review = Vec::new();
    for note in state
        .ai
        .notes
        .iter()
        .filter(|note| note.answer.text.is_some() && !note.accepted)
    {
        let conflict = note.answer.number - 1;
        let Some(range) = conflict_lines
            .get(conflict)
            .filter(|_| edited.get(conflict) == Some(&true))
        else {
            continue;
        };
        if let Some(found) = placed_lines(&lines, range, &note.placed) {
            origins[found].fill(Origin::Ai(note.answer.confidence));
            ai_review.push(conflict);
        }
    }
    let typed = origins.contains(&Origin::Manual)
        || edited
            .iter()
            .enumerate()
            .any(|(conflict, edited)| *edited && !ai_review.contains(&conflict))
        || (ai_review.is_empty() && state.has_manual_edits());
    let mut layout = OutputLayout {
        origins,
        unresolved,
        conflict_lines,
        edited,
        resolved_by_hand,
        typed_markers,
        marker_left,
        ai_review,
        typed,
        ruler_marks: Vec::with_capacity(state.conflict_rows.len()),
    };
    for (conflict, rows) in state.conflict_rows.iter().enumerate() {
        let kind = if state.resolved_in(&layout, conflict) {
            MarkKind::Added
        } else {
            MarkKind::Removed
        };
        layout.ruler_marks.push(RulerMark {
            top: rows.start as f32,
            bottom: rows.end as f32,
            kind,
        });
    }
    layout
}

/// The panes and the output scroll as one. The line in view in one is the line in view in the
/// others: the context lines they share stay together, and a conflict, which can be longer in
/// one than in the other, passes in both at once.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct OutputSync {
    /// How far the panes can scroll, and the output.
    pub(super) pane_range: f32,
    pub(super) output_range: f32,
    /// Where the output wants the panes.
    pub(super) pane_target: Option<f32>,
    /// How far the panes were scrolled by hand in this frame.
    pub(super) panes_moved: f32,
    /// The height of a line of the output, once it has been laid out.
    pub(super) line_height: f32,
    /// What the panes and the output show of their content, and the output's sideways scroll.
    pub(super) pane_view: Vec2,
    pub(super) output_view: Vec2,
    pub(super) output_x: f32,
    /// Where the overview ruler is on screen.
    pub(super) ruler: Option<egui::Rect>,
    /// How tall the panes and the output were: a new size moves them with nobody scrolling.
    pub(super) pane_height: f32,
    pub(super) output_height: f32,
    /// How far the output and the panes can scroll sideways.
    pub(super) output_range_x: f32,
    pub(super) pane_range_x: f32,
    /// Where the Output's caret was last frame (its character index), while it has the focus:
    /// a caret moved under the fixed gutter is scrolled clear of it.
    pub(super) last_caret: Option<usize>,
    /// Where the output wants the panes sideways.
    pub(super) pane_target_x: Option<f32>,
    /// The panes were scrolled sideways by hand in this frame.
    pub(super) panes_moved_x: bool,
    /// Where a search match wants the output, down and sideways.
    pub(super) output_reveal: (Option<f32>, Option<f32>),
    /// Where the output was last, and how many lines it had.
    pub(super) output_y: f32,
    pub(super) output_lines: usize,
    /// How far the output is from where the panes would put it. A conflict is centred in each on
    /// its own and a pick changes the output's length: this keeps the next scroll from jumping,
    /// and fades as it goes on.
    pub(super) off_by: f32,
    /// `off_by` has to be measured again.
    pub(super) off_by_stale: bool,
}

/// A pane row and the output line that goes with it, at both ends of the file and of each
/// conflict. Between two of them the text runs alike or, within a conflict, evenly.
fn scroll_anchors(
    conflict_rows: &[Range<usize>],
    rows: usize,
    lines: &OutputLayout,
) -> Vec<(f32, f32)> {
    let mut anchors = Vec::with_capacity(2 * conflict_rows.len() + 2);
    anchors.push((0.0, 0.0));
    for (rows, lines) in conflict_rows.iter().zip(&lines.conflict_lines) {
        anchors.push((rows.start as f32, lines.start as f32));
        anchors.push((rows.end as f32, lines.end as f32));
    }
    anchors.push((rows as f32, lines.origins.len() as f32));
    anchors
}

/// The value at `at` of the line through `points`, sorted by their first number. Where it jumps,
/// the value before the jump.
pub(super) fn along(points: &[(f32, f32)], at: f32) -> f32 {
    let next = points.partition_point(|point| point.0 < at);
    let before = next
        .checked_sub(1)
        .map_or((0.0, 0.0), |index| points[index]);
    let Some(point) = points.get(next) else {
        return before.1;
    };
    let run = point.0 - before.0;
    if run > 0.0 {
        before.1 + (at - before.0) / run * (point.1 - before.1)
    } else {
        before.1
    }
}

/// `scroll_anchors` the other way round, to look an output line up in with `along`.
pub(super) fn output_anchors(
    conflict_rows: &[Range<usize>],
    rows: usize,
    lines: &OutputLayout,
) -> Vec<(f32, f32)> {
    scroll_anchors(conflict_rows, rows, lines)
        .into_iter()
        .map(|(row, line)| (line, row))
        .collect()
}

/// How far through its range a scroll offset is.
pub(super) fn scrolled(offset: f32, range: f32) -> f32 {
    if range > 0.0 {
        (offset / range).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Where the output goes for the panes at `pane_y`. A view shows a stretch of its text and has
/// no single line to line up, so the line that counts moves with the scroll, from the top of the
/// view to its bottom: both ends of the file meet, and files alike scroll in proportion.
pub(super) fn output_y_for(state: &ConflictEditorState, layout: &OutputLayout, pane_y: f32) -> f32 {
    let (rows, lines) = (state.rows.len() as f32, layout.origins.len() as f32);
    let anchors = scroll_anchors(&state.conflict_rows, state.rows.len(), layout);
    let line = along(
        &anchors,
        scrolled(pane_y, state.output_sync.pane_range) * rows,
    );
    scrolled(line, lines) * state.output_sync.output_range
}

/// Where the panes go for the output at `output_y`.
pub(super) fn pane_y_for(state: &ConflictEditorState, layout: &OutputLayout, output_y: f32) -> f32 {
    let (rows, lines) = (state.rows.len() as f32, layout.origins.len() as f32);
    let anchors = output_anchors(&state.conflict_rows, state.rows.len(), layout);
    let row = along(
        &anchors,
        scrolled(output_y, state.output_sync.output_range) * lines,
    );
    scrolled(row, rows) * state.output_sync.pane_range
}
