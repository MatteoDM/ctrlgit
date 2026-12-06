//! Which characters changed inside a block of replaced lines, found the way VS Code's diff
//! editor finds them: the lines matched by their text without the whitespace at their ends,
//! then one character diff over each run of unmatched lines (every line followed by its line
//! break), then the same clean-ups, so a change reads as whole words, and lines with little in
//! common come out changed as a whole.
//!
//! Ported from VS Code (MIT License, Copyright (c) 2015 - present Microsoft Corporation; the
//! full notice is `crates/ctrlgit-core/licenses/LICENSE-vscode.txt`, shipped in
//! THIRD_PARTY_LICENSES.txt), `src/vs/editor/common/diff/defaultLinesDiffComputer/`:
//! `computeDiff` and `refineDiff` in
//! `defaultLinesDiffComputer.ts`, `heuristicSequenceOptimizations.ts`, `lineSequence.ts`,
//! `linesSliceCharSequence.ts`, `algorithms/dynamicProgrammingDiffing.ts` and
//! `algorithms/myersDiffAlgorithm.ts`. Whitespace at the start and end of lines counts unless
//! asked otherwise, like VS Code's `diffEditor.ignoreTrimWhitespace`.

use gix::diff::blob::{Algorithm, Diff, InternedInput, TokenSource};
use std::collections::{HashMap, VecDeque};
use std::ops::Range;

/// A highlight that reaches this end runs on through the line break: it fills the rest of the
/// row, as VS Code's `shouldFillLineOnLineBreak` does.
pub const TO_LINE_END: usize = usize::MAX;

/// Blocks longer than this, in characters (each line's, with its line break, trimmed when
/// whitespace at the ends is ignored), are not compared: they are shown as changed as a
/// whole, as VS Code shows a comparison that ran out of time.
pub const MAX_BLOCK_CHARS: usize = 20_000;

/// The changed parts of each line of one side of a block, as byte ranges of the line.
pub type LineChanges = Vec<Vec<Range<usize>>>;

/// The changed parts of each line of a block where the lines `old` were replaced by the lines
/// `new`, as byte ranges of each line; an end of [`TO_LINE_END`] fills the row. Lines with no
/// counterpart (a block only of additions or of deletions) are changed as a whole. With
/// `ignore_trim_whitespace`, whitespace at the start and end of each line is left out of the
/// comparison.
pub fn inline_block_changes(
    old: &[&str],
    new: &[&str],
    ignore_trim_whitespace: bool,
) -> (LineChanges, LineChanges) {
    let diff = inline_block_diff(old, new, ignore_trim_whitespace);
    (diff.removed, diff.added)
}

/// What [`inline_block_diff`] finds in a block of replaced lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockDiff {
    /// The changed parts of each removed line, and of each added line.
    pub removed: LineChanges,
    pub added: LineChanges,
    /// How the two sides line up side by side, as VS Code's diff editor lines them up: the
    /// block is cut into groups that start on the same row, each given by where it ends (the
    /// removed and the added line after it). In a group the lines go side by side in order and
    /// the shorter side is padded at its end. The last group ends at the end of both sides.
    pub alignment: Vec<(usize, usize)>,
}

/// [`inline_block_changes`], and how the two sides line up (`BlockDiff::alignment`): a line
/// that starts or ends with text the other side kept goes beside its counterpart, so a line
/// inserted in the middle of a modified block takes a row of its own instead of pushing every
/// following line out of line. Ported from `computeRangeAlignment` in VS Code's
/// `diffEditorViewZones.ts`.
///
/// As VS Code does, the lines are first matched by their text without the whitespace at
/// their ends (`computeDiff`'s line alignment, in the block only), and the characters are
/// compared in each run of unmatched lines; a matched line whose whitespace changed is compared
/// on its own, unless whitespace at the ends is ignored. So a line only indented anew keeps its
/// counterpart and shows just the whitespace that changed.
pub fn inline_block_diff(old: &[&str], new: &[&str], ignore_trim_whitespace: bool) -> BlockDiff {
    let trim = ignore_trim_whitespace;
    let as_a_whole = || BlockDiff {
        removed: whole(old.len()),
        added: whole(new.len()),
        alignment: vec![(old.len(), new.len())],
    };
    if old.is_empty() || new.is_empty() {
        return as_a_whole();
    }
    let chars = |lines: &[&str]| -> usize {
        lines
            .iter()
            .map(|line| if trim { line.trim() } else { line }.chars().count() + 1)
            .sum()
    };
    if chars(old) + chars(new) > MAX_BLOCK_CHARS {
        return as_a_whole();
    }
    let mut block = BlockDiff {
        removed: vec![Vec::new(); old.len()],
        added: vec![Vec::new(); new.len()],
        alignment: Vec::new(),
    };
    // VS Code's line changes: runs of lines with changes, joined when they touch; the lines
    // matched and left as they are come between them.
    let mut groups: Vec<Group> = Vec::new();
    let mut at = (0, 0);
    let hunks = line_alignment(old, new)
        .into_iter()
        .map(|hunk| (hunk.a.start as usize, Some(hunk)));
    for (until, hunk) in hunks.chain([(old.len(), None)]) {
        for (i, j) in (at.0..until).zip(at.1..) {
            if !trim && old[i] != new[j] {
                // Equal but for the whitespace at their ends: compared on their own.
                let inner = refine(old, new, i..i + 1, j..j + 1, false, &mut block);
                Group::add(&mut groups, i..i + 1, j..j + 1, inner);
            }
        }
        let Some(hunk) = hunk else { break };
        let (a, b) = (
            hunk.a.start as usize..hunk.a.end as usize,
            hunk.b.start as usize..hunk.b.end as usize,
        );
        let inner = refine(old, new, a.clone(), b.clone(), trim, &mut block);
        at = (a.end, b.end);
        Group::add(&mut groups, a, b, inner);
    }
    // A change of whole lines only (nothing on one side) is shown as whole lines, as VS Code's
    // `diffWholeLineAddDecoration` shows it, the whitespace at their start included.
    #[allow(clippy::single_range_in_vec_init)]
    for group in &groups {
        if group.a.is_empty() || group.b.is_empty() {
            block.removed[group.a.clone()].fill(vec![0..TO_LINE_END]);
            block.added[group.b.clone()].fill(vec![0..TO_LINE_END]);
        }
    }
    block.alignment = align(&groups, old, new.len());
    block
}

#[allow(clippy::single_range_in_vec_init)]
fn whole(lines: usize) -> LineChanges {
    vec![vec![0..TO_LINE_END]; lines]
}

/// One of VS Code's line changes in a block: the lines `a` replaced by the lines `b`, and the
/// changes of characters found in them.
struct Group {
    a: Range<usize>,
    b: Range<usize>,
    inner: Vec<InnerChange>,
}

impl Group {
    /// Adds a change after the last one, joined to it when they touch.
    fn add(groups: &mut Vec<Group>, a: Range<usize>, b: Range<usize>, inner: Vec<InnerChange>) {
        match groups.last_mut() {
            Some(last) if last.a.end == a.start && last.b.end == b.start => {
                last.a.end = a.end;
                last.b.end = b.end;
                last.inner.extend(inner);
            }
            _ => groups.push(Group { a, b, inner }),
        }
    }
}

/// Where a change of characters starts and ends on each side, as (line in the block, column
/// in characters of the whole line), as VS Code's `translateRange` places them.
struct InnerChange {
    a: ((usize, usize), (usize, usize)),
    b: ((usize, usize), (usize, usize)),
}

/// Compares the characters of the lines `a` of `old` with the lines `b` of `new` (VS Code's
/// `refineDiff`), adds the changed parts to `block`, and returns where the changes are.
fn refine(
    old: &[&str],
    new: &[&str],
    a: Range<usize>,
    b: Range<usize>,
    trim: bool,
    block: &mut BlockDiff,
) -> Vec<InnerChange> {
    let (old, new) = (&old[a.clone()], &new[b.clone()]);
    let s1 = Slice::new(old, trim);
    let s2 = Slice::new(new, trim);
    let mut diffs = if s1.len() + s2.len() < 500 {
        dynamic_programming_diff(&s1.chars, &s2.chars, |_, _| 1.0)
    } else {
        myers_diff(&s1, &s2)
    };
    diffs = optimize_sequence_diffs(&s1, &s2, diffs);
    diffs = extend_diffs_to_entire_word(&s1, &s2, diffs);
    diffs = remove_short_matches(diffs);
    diffs = remove_very_short_matching_text_between_long_diffs(&s1, &s2, diffs);
    let shift = |((line, column), end): ((usize, usize), (usize, usize)), by: usize| {
        ((line + by, column), (end.0 + by, end.1))
    };
    diffs
        .iter()
        .map(|diff| {
            s1.translate(diff.a, old, &mut block.removed[a.clone()]);
            s2.translate(diff.b, new, &mut block.added[b.clone()]);
            InnerChange {
                a: shift(s1.position_range(diff.a), a.start),
                b: shift(s2.position_range(diff.b), b.start),
            }
        })
        .collect()
}

/// Where the groups of lines that start on the same row end (see `BlockDiff::alignment`): in
/// each line change, before the line of each change of characters that has kept text before it
/// on both sides, before the line where it ends when the removed side keeps text after it, and
/// at the end of the line change, as VS Code's `computeRangeAlignment` aligns them.
fn align(groups: &[Group], old: &[&str], new_len: usize) -> Vec<(usize, usize)> {
    let mut points: Vec<(usize, usize)> = Vec::new();
    for group in groups {
        let mut last = (group.a.start, group.b.start);
        if points.last().is_none_or(|p| *p != last) && last != (0, 0) {
            // The lines left as they are before it go side by side.
            points.push(last);
        }
        let mut first = true;
        let mut emit = |at: (usize, usize), force: bool| {
            if at.0 < last.0 || at.1 < last.1 {
                return;
            }
            if first {
                first = false;
            } else if !force && (at.0 == last.0 || at.1 == last.1) {
                // It would cut a line that is already aligned.
                return;
            }
            if at == last {
                return;
            }
            points.push(at);
            last = at;
        };
        for change in &group.inner {
            let (a, b) = (change.a.0, change.b.0);
            if a.1 > 0 && b.1 > 0 {
                // Kept text before the change on this line: the line goes beside its counterpart.
                emit((a.0, b.0), false);
            }
            let (a, b) = (change.a.1, change.b.1);
            if old.get(a.0).is_some_and(|line| a.1 < line.chars().count()) {
                // Kept text after the change: the line it ends on goes beside its counterpart.
                emit((a.0, b.0), false);
            }
        }
        emit((group.a.end, group.b.end), true);
    }
    if points.last() != Some(&(old.len(), new_len)) {
        points.push((old.len(), new_len));
    }
    points
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OffsetRange {
    start: isize,
    end: isize,
}

impl OffsetRange {
    fn new(start: isize, end: isize) -> Self {
        OffsetRange { start, end }
    }
    fn len(self) -> isize {
        self.end - self.start
    }
    fn is_empty(self) -> bool {
        self.start == self.end
    }
    fn join(self, other: Self) -> Self {
        OffsetRange::new(self.start.min(other.start), self.end.max(other.end))
    }
    /// Empty when the ranges only touch, `None` when they don't even touch.
    fn intersect(self, other: Self) -> Option<Self> {
        let (start, end) = (self.start.max(other.start), self.end.min(other.end));
        (start <= end).then_some(OffsetRange::new(start, end))
    }
    fn intersects(self, other: Self) -> bool {
        self.start.max(other.start) < self.end.min(other.end)
    }
}

/// A part of the first sequence (`a`) replaced by a part of the second (`b`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SeqDiff {
    a: OffsetRange,
    b: OffsetRange,
}

impl SeqDiff {
    fn from_pairs(start: (isize, isize), end: (isize, isize)) -> Self {
        SeqDiff {
            a: OffsetRange::new(start.0, end.0),
            b: OffsetRange::new(start.1, end.1),
        }
    }
    fn starts(self) -> (isize, isize) {
        (self.a.start, self.b.start)
    }
    fn ends(self) -> (isize, isize) {
        (self.a.end, self.b.end)
    }
    fn join(self, other: Self) -> Self {
        SeqDiff {
            a: self.a.join(other.a),
            b: self.b.join(other.b),
        }
    }
    fn delta(self, by: isize) -> Self {
        SeqDiff {
            a: OffsetRange::new(self.a.start + by, self.a.end + by),
            b: OffsetRange::new(self.b.start + by, self.b.end + by),
        }
    }
    fn delta_start(self, by: isize) -> Self {
        SeqDiff {
            a: OffsetRange::new(self.a.start + by, self.a.end),
            b: OffsetRange::new(self.b.start + by, self.b.end),
        }
    }
    fn delta_end(self, by: isize) -> Self {
        SeqDiff {
            a: OffsetRange::new(self.a.start, self.a.end + by),
            b: OffsetRange::new(self.b.start, self.b.end + by),
        }
    }
    fn intersect(self, other: Self) -> Option<Self> {
        Some(SeqDiff {
            a: self.a.intersect(other.a)?,
            b: self.b.intersect(other.b)?,
        })
    }
    fn swap(self) -> Self {
        SeqDiff {
            a: self.b,
            b: self.a,
        }
    }
}

/// The characters of a block's lines, each line followed by a line break.
struct Slice {
    chars: Vec<char>,
    /// Where each line starts; the last entry is the empty line after the block.
    line_starts: Vec<isize>,
    /// The characters of whitespace left out at the start of each line.
    trimmed: Vec<usize>,
}

impl Slice {
    fn new(lines: &[&str], trim: bool) -> Self {
        let mut slice = Slice {
            chars: Vec::new(),
            line_starts: vec![0],
            trimmed: Vec::with_capacity(lines.len()),
        };
        for line in lines {
            let text = if trim { line.trim() } else { line };
            let leading = if trim {
                line.len() - line.trim_start().len()
            } else {
                0
            };
            slice.trimmed.push(line[..leading].chars().count());
            slice.chars.extend(text.chars());
            slice.chars.push('\n');
            slice.line_starts.push(slice.chars.len() as isize);
        }
        slice
    }

    fn len(&self) -> isize {
        self.chars.len() as isize
    }

    /// The character at `offset`; `None` outside, so two offsets outside compare equal, as in
    /// JavaScript.
    fn at(&self, offset: isize) -> Option<char> {
        usize::try_from(offset)
            .ok()
            .and_then(|i| self.chars.get(i).copied())
    }

    fn text(&self, range: OffsetRange) -> String {
        let clamp = |o: isize| o.clamp(0, self.len()) as usize;
        self.chars[clamp(range.start)..clamp(range.end).max(clamp(range.start))]
            .iter()
            .collect()
    }

    /// The line and the column (in characters of the whole line, whitespace left out
    /// included) of an offset, as VS Code's `translateOffset`: an end (`left`) right at the
    /// start of a line stays before the whitespace left out there. The line past the last line
    /// break is the side's length.
    fn position(&self, offset: isize, left: bool) -> (usize, usize) {
        let line = self.line_of(offset);
        let in_line = (offset - self.line_starts[line]) as usize;
        let lead = match self.trimmed.get(line) {
            Some(lead) if !(left && in_line == 0) => *lead,
            _ => 0,
        };
        (line, in_line + lead)
    }

    /// Where a range starts and ends, as VS Code's `translateRange`.
    fn position_range(&self, range: OffsetRange) -> ((usize, usize), (usize, usize)) {
        let (start, end) = (
            self.position(range.start, false),
            self.position(range.end, true),
        );
        if end < start {
            (end, end)
        } else {
            (start, end)
        }
    }

    fn line_of(&self, offset: isize) -> usize {
        self.line_starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1)
    }

    fn count_lines_in(&self, range: OffsetRange) -> isize {
        self.line_of(range.end) as isize - self.line_of(range.start) as isize
    }

    fn extend_to_full_lines(&self, range: OffsetRange) -> OffsetRange {
        let start = self
            .line_starts
            .iter()
            .rev()
            .find(|s| **s <= range.start)
            .copied()
            .unwrap_or(0);
        let end = self
            .line_starts
            .iter()
            .find(|s| range.end <= **s)
            .copied()
            .unwrap_or(self.len());
        OffsetRange::new(start, end)
    }

    fn find_word_containing(&self, offset: isize) -> Option<OffsetRange> {
        if !self.at(offset).is_some_and(is_word_char) {
            return None;
        }
        let mut start = offset;
        while start > 0 && self.at(start - 1).is_some_and(is_word_char) {
            start -= 1;
        }
        let mut end = offset;
        while end < self.len() && self.at(end).is_some_and(is_word_char) {
            end += 1;
        }
        Some(OffsetRange::new(start, end))
    }

    /// Adds the characters `range` covers to the lines they are on, as byte ranges; a range
    /// that covers a line's line break fills the rest of that row.
    fn translate(&self, range: OffsetRange, lines: &[&str], out: &mut [Vec<Range<usize>>]) {
        if range.is_empty() {
            return;
        }
        let first = self.line_of(range.start);
        let last = self.line_of(range.end - 1);
        for line in first..=last.min(lines.len().saturating_sub(1)) {
            let line_start = self.line_starts[line];
            let break_at = self.line_starts[line + 1] - 1;
            let from = (range.start.max(line_start) - line_start) as usize;
            let to = range.end.min(break_at + 1) - line_start;
            let text = lines[line];
            let byte = |chars: usize| {
                text.char_indices()
                    .nth(chars)
                    .map_or(text.len(), |(i, _)| i)
            };
            // Positions in the line count the whitespace left out at its start, except an end
            // right at the start of the line; a range that began on a line above takes the
            // whole line from its start, whitespace included, as VS Code's one range does.
            let lead = self.trimmed[line];
            let end = if range.end > break_at {
                TO_LINE_END
            } else if to == 0 {
                byte(0)
            } else {
                byte(to as usize + lead)
            };
            let start = if line == first { byte(from + lead) } else { 0 };
            if start < end {
                push_range(&mut out[line], start..end);
            }
        }
    }
}

/// What VS Code's clean-ups of a diff (`optimizeSequenceDiffs`) need of the characters or the
/// lines compared: its `ISequence`.
trait Sequence {
    fn len(&self) -> isize;
    /// What is compared at `offset`; `None` outside, so two offsets outside compare equal, as
    /// in JavaScript.
    fn element(&self, offset: isize) -> Option<u32>;
    /// Whether the elements at both offsets are the same, not only compared as the same.
    fn strongly_equal(&self, a: isize, b: isize) -> bool;
    /// How good a place it is for a change to start or end, after `length` elements.
    fn boundary_score(&self, length: isize) -> i32;
}

impl Sequence for Slice {
    fn len(&self) -> isize {
        self.chars.len() as isize
    }

    fn element(&self, offset: isize) -> Option<u32> {
        self.at(offset).map(u32::from)
    }

    fn strongly_equal(&self, a: isize, b: isize) -> bool {
        self.at(a) == self.at(b)
    }

    fn boundary_score(&self, length: isize) -> i32 {
        let prev = category(if length > 0 {
            self.at(length - 1)
        } else {
            None
        });
        let next = category(if length < self.len() {
            self.at(length)
        } else {
            None
        });
        if prev == Category::LineBreakCr && next == Category::LineBreakLf {
            return 0;
        }
        if prev == Category::LineBreakLf {
            // Prefer the line break before the change.
            return 150;
        }
        let mut score = 0;
        if prev != next {
            score += 10;
            if prev == Category::WordLower && next == Category::WordUpper {
                score += 1;
            }
        }
        score + category_score(prev) + category_score(next)
    }
}

/// The lines of a block, compared by their text without the whitespace at their ends: VS
/// Code's `LineSequence`.
struct Lines<'a> {
    lines: &'a [&'a str],
    trimmed: Vec<u32>,
}

impl Sequence for Lines<'_> {
    fn len(&self) -> isize {
        self.lines.len() as isize
    }

    fn element(&self, offset: isize) -> Option<u32> {
        usize::try_from(offset)
            .ok()
            .and_then(|i| self.trimmed.get(i).copied())
    }

    fn strongly_equal(&self, a: isize, b: isize) -> bool {
        let line = |o: isize| usize::try_from(o).ok().and_then(|i| self.lines.get(i));
        line(a) == line(b)
    }

    /// A change is best between the lines indented the least.
    fn boundary_score(&self, length: isize) -> i32 {
        let indentation = |o: isize| {
            usize::try_from(o)
                .ok()
                .and_then(|i| self.lines.get(i))
                .map_or(0, |line| {
                    line.bytes()
                        .take_while(|b| matches!(b, b' ' | b'\t'))
                        .count() as i32
                })
        };
        let before = if length == 0 {
            0
        } else {
            indentation(length - 1)
        };
        let after = if length == self.len() {
            0
        } else {
            indentation(length)
        };
        1000 - (before + after)
    }
}

/// Which lines of a block replaced which, the lines matched by their text without the
/// whitespace at their ends, as VS Code's `computeDiff` matches the lines of a file: the
/// longest run of matched lines preferred, exactly equal lines more than lines equal but for
/// their whitespace, and long lines more than short ones.
fn line_alignment(old: &[&str], new: &[&str]) -> Vec<SeqDiff> {
    fn ids<'a>(ids: &mut HashMap<&'a str, u32>, lines: &[&'a str]) -> Vec<u32> {
        lines
            .iter()
            .map(|line| {
                let next = ids.len() as u32;
                *ids.entry(line.trim()).or_insert(next)
            })
            .collect()
    }
    let mut known = HashMap::new();
    let s1 = Lines {
        lines: old,
        trimmed: ids(&mut known, old),
    };
    let s2 = Lines {
        lines: new,
        trimmed: ids(&mut known, new),
    };
    let whole = || vec![SeqDiff::from_pairs((0, 0), (s1.len(), s2.len()))];
    let diffs = if old.len() + new.len() < 1700 {
        dynamic_programming_diff(&s1.trimmed, &s2.trimmed, |i, j| {
            if old[i] != new[j] {
                0.99
            } else if new[j].is_empty() {
                0.1
            } else {
                1.0 + (1.0 + new[j].encode_utf16().count() as f64).ln()
            }
        })
    } else {
        vscode_myers_diff(&s1.trimmed, &s2.trimmed).unwrap_or_else(whole)
    };
    let diffs = optimize_sequence_diffs(&s1, &s2, diffs);
    remove_very_short_matching_lines_between_diffs(&s1, diffs)
}

/// Joins changes of lines separated by matched lines with at most four characters other than
/// whitespace, when one of them is longer than five lines.
fn remove_very_short_matching_lines_between_diffs(
    s1: &Lines,
    mut diffs: Vec<SeqDiff>,
) -> Vec<SeqDiff> {
    if diffs.is_empty() {
        return diffs;
    }
    for _ in 0..=10 {
        let mut repeat = false;
        let mut result = vec![diffs[0]];
        for &current in &diffs[1..] {
            let last = *result.last().expect("not empty");
            let between = &s1.lines[last.a.end as usize..current.a.start as usize];
            let text: usize = between
                .iter()
                .map(|line| line.chars().filter(|c| !c.is_whitespace()).count())
                .sum();
            if text <= 4
                && (last.a.len() + last.b.len() > 5 || current.a.len() + current.b.len() > 5)
            {
                repeat = true;
                *result.last_mut().expect("not empty") = last.join(current);
            } else {
                result.push(current);
            }
        }
        diffs = result;
        if !repeat {
            break;
        }
    }
    diffs
}

fn push_range(ranges: &mut Vec<Range<usize>>, range: Range<usize>) {
    if let Some(last) = ranges.last_mut()
        && last.end >= range.start
    {
        last.end = last.end.max(range.end);
        return;
    }
    ranges.push(range);
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Category {
    WordLower,
    WordUpper,
    WordNumber,
    End,
    Other,
    Separator,
    Space,
    LineBreakCr,
    LineBreakLf,
}

fn category(c: Option<char>) -> Category {
    match c {
        None => Category::End,
        Some('\n') => Category::LineBreakLf,
        Some('\r') => Category::LineBreakCr,
        Some(' ' | '\t') => Category::Space,
        Some('a'..='z') => Category::WordLower,
        Some('A'..='Z') => Category::WordUpper,
        Some('0'..='9') => Category::WordNumber,
        Some(',' | ';') => Category::Separator,
        Some(_) => Category::Other,
    }
}

fn category_score(category: Category) -> i32 {
    match category {
        Category::WordLower | Category::WordUpper | Category::WordNumber => 0,
        Category::End | Category::LineBreakCr | Category::LineBreakLf => 10,
        Category::Other => 2,
        Category::Separator => 30,
        Category::Space => 3,
    }
}

/// The longest common subsequence, preferring long runs of equal elements (O(n·m), used for
/// short sequences); `score` is what a pair of equal elements is worth.
fn dynamic_programming_diff<T: PartialEq>(
    x: &[T],
    y: &[T],
    score: impl Fn(usize, usize) -> f64,
) -> Vec<SeqDiff> {
    let (n, m) = (x.len(), y.len());
    if n == 0 || m == 0 {
        return vec![SeqDiff::from_pairs((0, 0), (n as isize, m as isize))];
    }
    let at = |i: usize, j: usize| i * m + j;
    let mut lcs = vec![0f64; n * m];
    let mut directions = vec![0u8; n * m];
    let mut lengths = vec![0u32; n * m];
    for i in 0..n {
        for j in 0..m {
            let horizontal = if i == 0 { 0.0 } else { lcs[at(i - 1, j)] };
            let vertical = if j == 0 { 0.0 } else { lcs[at(i, j - 1)] };
            let extended = if x[i] == y[j] {
                let mut extended = if i == 0 || j == 0 {
                    0.0
                } else {
                    lcs[at(i - 1, j - 1)]
                };
                if i > 0 && j > 0 && directions[at(i - 1, j - 1)] == 3 {
                    // Prefer consecutive diagonals.
                    extended += f64::from(lengths[at(i - 1, j - 1)]);
                }
                extended + score(i, j)
            } else {
                -1.0
            };
            let best = horizontal.max(vertical).max(extended);
            if best == extended {
                let previous = if i > 0 && j > 0 {
                    lengths[at(i - 1, j - 1)]
                } else {
                    0
                };
                lengths[at(i, j)] = previous + 1;
                directions[at(i, j)] = 3;
            } else if best == horizontal {
                directions[at(i, j)] = 1;
            } else {
                directions[at(i, j)] = 2;
            }
            lcs[at(i, j)] = best;
        }
    }
    let mut result = Vec::new();
    let (mut last1, mut last2) = (n as isize, m as isize);
    let mut report = |s1: isize, s2: isize, result: &mut Vec<SeqDiff>| {
        if s1 + 1 != last1 || s2 + 1 != last2 {
            result.push(SeqDiff {
                a: OffsetRange::new(s1 + 1, last1),
                b: OffsetRange::new(s2 + 1, last2),
            });
        }
        last1 = s1;
        last2 = s2;
    };
    let (mut i, mut j) = (n as isize - 1, m as isize - 1);
    while i >= 0 && j >= 0 {
        match directions[at(i as usize, j as usize)] {
            3 => {
                report(i, j, &mut result);
                i -= 1;
                j -= 1;
            }
            1 => i -= 1,
            _ => j -= 1,
        }
    }
    report(-1, -1, &mut result);
    result.reverse();
    result
}

struct Chars<'a>(&'a [char]);

impl<'a> TokenSource for Chars<'a> {
    type Token = char;
    type Tokenizer = std::iter::Copied<std::slice::Iter<'a, char>>;
    fn tokenize(&self) -> Self::Tokenizer {
        self.0.iter().copied()
    }
    fn estimate_tokens(&self) -> u32 {
        self.0.len() as u32
    }
}

/// The most differences [`vscode_myers_diff`] looks for: it takes about D² steps and keeps up
/// to D²/2 runs of equal elements (16 bytes each) for D differences, so very different long
/// blocks are left to a diff in linear space (some 15 ms and 32 MB at most).
const MAX_DIFFERENCES: isize = 2_000;

/// Myers' diff of the characters, for longer blocks: VS Code's `MyersDiffAlgorithm`, which
/// takes the first of equally short paths that it meets, so the same characters are marked.
/// Past [`MAX_DIFFERENCES`], gix's Myers (another of the shortest paths, at times a longer
/// one).
fn myers_diff(s1: &Slice, s2: &Slice) -> Vec<SeqDiff> {
    if let Some(diffs) = vscode_myers_diff(&s1.chars, &s2.chars) {
        return diffs;
    }
    let input = InternedInput::new(Chars(&s1.chars), Chars(&s2.chars));
    let diff = Diff::compute(Algorithm::Myers, &input);
    diff.hunks()
        .map(|hunk| SeqDiff {
            a: OffsetRange::new(hunk.before.start as isize, hunk.before.end as isize),
            b: OffsetRange::new(hunk.after.start as isize, hunk.after.end as isize),
        })
        .collect()
}

/// A run of equal characters, from `(x, y)`, after the snakes of the path before it.
struct Snake {
    prev: Option<u32>,
    x: u32,
    y: u32,
    len: u32,
}

/// VS Code's greedy O(ND) Myers, `None` past [`MAX_DIFFERENCES`].
fn vscode_myers_diff<T: PartialEq>(x: &[T], y: &[T]) -> Option<Vec<SeqDiff>> {
    let (n, m) = (x.len() as isize, y.len() as isize);
    if n == 0 || m == 0 {
        return Some(vec![SeqDiff::from_pairs((0, 0), (n, m))]);
    }
    let after_snake = |mut i: isize, mut j: isize| {
        while i < n && j < m && x[i as usize] == y[j as usize] {
            i += 1;
            j += 1;
        }
        i
    };
    // Diagonal k (x - y) is at k + offset; diagonals never reached read as 0 and no path, as
    // VS Code's arrays do.
    let offset = m + 2;
    let mut v = vec![0isize; (n + m + 5) as usize];
    let mut paths: Vec<Option<u32>> = vec![None; v.len()];
    let mut snakes: Vec<Snake> = Vec::new();
    let at = |k: isize| (k + offset) as usize;
    v[at(0)] = after_snake(0, 0);
    if v[at(0)] > 0 {
        snakes.push(Snake {
            prev: None,
            x: 0,
            y: 0,
            len: v[at(0)] as u32,
        });
        paths[at(0)] = Some(0);
    }
    let mut d = 0isize;
    let mut k;
    'search: loop {
        d += 1;
        if d > MAX_DIFFERENCES {
            return None;
        }
        let lower = -d.min(m + d % 2);
        let upper = d.min(n + d % 2);
        k = lower;
        while k <= upper {
            let top = if k == upper { -1 } else { v[at(k + 1)] };
            let left = if k == lower { -1 } else { v[at(k - 1)] + 1 };
            let i = top.max(left).min(n);
            let j = i - k;
            if i > n || j > m {
                k += 2;
                continue;
            }
            let end = after_snake(i, j);
            v[at(k)] = end;
            let last = if i == top {
                paths[at(k + 1)]
            } else {
                paths[at(k - 1)]
            };
            paths[at(k)] = if end != i {
                snakes.push(Snake {
                    prev: last,
                    x: i as u32,
                    y: j as u32,
                    len: (end - i) as u32,
                });
                Some(snakes.len() as u32 - 1)
            } else {
                last
            };
            if end == n && end - k == m {
                break 'search;
            }
            k += 2;
        }
    }
    let mut result = Vec::new();
    let (mut last1, mut last2) = (n, m);
    let mut path = paths[at(k)];
    loop {
        let snake = path.map(|p| &snakes[p as usize]);
        let (end1, end2) =
            snake.map_or((0, 0), |s| ((s.x + s.len) as isize, (s.y + s.len) as isize));
        if end1 != last1 || end2 != last2 {
            result.push(SeqDiff::from_pairs((end1, end2), (last1, last2)));
        }
        let Some(snake) = snake else { break };
        (last1, last2) = (snake.x as isize, snake.y as isize);
        path = snake.prev;
    }
    result.reverse();
    Some(result)
}

fn optimize_sequence_diffs<S: Sequence>(s1: &S, s2: &S, diffs: Vec<SeqDiff>) -> Vec<SeqDiff> {
    let diffs = join_sequence_diffs_by_shifting(s1, s2, diffs);
    // Sometimes, calling this twice improves the result.
    let diffs = join_sequence_diffs_by_shifting(s1, s2, diffs);
    shift_sequence_diffs(s1, s2, diffs)
}

fn join_sequence_diffs_by_shifting<S: Sequence>(
    s1: &S,
    s2: &S,
    diffs: Vec<SeqDiff>,
) -> Vec<SeqDiff> {
    if diffs.is_empty() {
        return diffs;
    }
    // First move them all to the left as much as possible and join them if possible.
    let mut result = vec![diffs[0]];
    for &diff in &diffs[1..] {
        let previous = *result.last().expect("not empty");
        let mut current = diff;
        if current.a.is_empty() || current.b.is_empty() {
            let length = current.a.start - previous.a.end;
            let mut d = 1;
            while d <= length {
                if s1.element(current.a.start - d) != s1.element(current.a.end - d)
                    || s2.element(current.b.start - d) != s2.element(current.b.end - d)
                {
                    break;
                }
                d += 1;
            }
            d -= 1;
            if d == length {
                *result.last_mut().expect("not empty") = SeqDiff {
                    a: OffsetRange::new(previous.a.start, current.a.end - length),
                    b: OffsetRange::new(previous.b.start, current.b.end - length),
                };
                continue;
            }
            current = current.delta(-d);
        }
        result.push(current);
    }

    // Then move them all to the right and join them again if possible.
    let mut joined = Vec::with_capacity(result.len());
    for i in 0..result.len() - 1 {
        let next = result[i + 1];
        let mut current = result[i];
        if current.a.is_empty() || current.b.is_empty() {
            let length = next.a.start - current.a.end;
            let mut d = 0;
            while d < length {
                if !s1.strongly_equal(current.a.start + d, current.a.end + d)
                    || !s2.strongly_equal(current.b.start + d, current.b.end + d)
                {
                    break;
                }
                d += 1;
            }
            if d == length {
                result[i + 1] = SeqDiff {
                    a: OffsetRange::new(current.a.start + length, next.a.end),
                    b: OffsetRange::new(current.b.start + length, next.b.end),
                };
                continue;
            }
            if d > 0 {
                current = current.delta(d);
            }
        }
        joined.push(current);
    }
    joined.push(*result.last().expect("not empty"));
    joined
}

fn shift_sequence_diffs<S: Sequence>(s1: &S, s2: &S, mut diffs: Vec<SeqDiff>) -> Vec<SeqDiff> {
    for i in 0..diffs.len() {
        let previous = i.checked_sub(1).map(|p| diffs[p]);
        let next = diffs.get(i + 1).copied();
        let diff = diffs[i];
        let valid1 = OffsetRange::new(
            previous.map_or(0, |p| p.a.end + 1),
            next.map_or(s1.len(), |n| n.a.start - 1),
        );
        let valid2 = OffsetRange::new(
            previous.map_or(0, |p| p.b.end + 1),
            next.map_or(s2.len(), |n| n.b.start - 1),
        );
        if diff.a.is_empty() {
            diffs[i] = shift_diff_to_better_position(diff, s1, s2, valid1, valid2);
        } else if diff.b.is_empty() {
            diffs[i] = shift_diff_to_better_position(diff.swap(), s2, s1, valid2, valid1).swap();
        }
    }
    diffs
}

fn shift_diff_to_better_position<S: Sequence>(
    diff: SeqDiff,
    s1: &S,
    s2: &S,
    valid1: OffsetRange,
    valid2: OffsetRange,
) -> SeqDiff {
    const MAX_SHIFT: isize = 100;
    let mut before = 1;
    while diff.a.start - before >= valid1.start
        && diff.b.start - before >= valid2.start
        && s2.strongly_equal(diff.b.start - before, diff.b.end - before)
        && before < MAX_SHIFT
    {
        before += 1;
    }
    before -= 1;
    let mut after = 0;
    while diff.a.start + after < valid1.end
        && diff.b.end + after < valid2.end
        && s2.strongly_equal(diff.b.start + after, diff.b.end + after)
        && after < MAX_SHIFT
    {
        after += 1;
    }
    if before == 0 && after == 0 {
        return diff;
    }
    let (mut best_delta, mut best_score) = (0, -1);
    for delta in -before..=after {
        let score = s1.boundary_score(diff.a.start + delta)
            + s2.boundary_score(diff.b.start + delta)
            + s2.boundary_score(diff.b.end + delta);
        if score > best_score {
            best_score = score;
            best_delta = delta;
        }
    }
    diff.delta(best_delta)
}

/// The equal parts between `diffs`.
fn invert(diffs: &[SeqDiff], len1: isize) -> Vec<SeqDiff> {
    (0..=diffs.len())
        .map(|i| {
            let before = i.checked_sub(1).map(|p| diffs[p]);
            let after = diffs.get(i);
            SeqDiff::from_pairs(
                before.map_or((0, 0), |b| b.ends()),
                after.map_or_else(
                    || (len1, before.map_or(0, |b| b.b.end - b.a.end) + len1),
                    |a| a.starts(),
                ),
            )
        })
        .collect()
}

/// Widens a change that cuts into a word to the whole word, when most of the word changed.
fn extend_diffs_to_entire_word(s1: &Slice, s2: &Slice, diffs: Vec<SeqDiff>) -> Vec<SeqDiff> {
    let mut equal: VecDeque<SeqDiff> = invert(&diffs, s1.len()).into();
    let mut additional = Vec::new();
    let mut last_point = (0, 0);

    let mut scan_word = |pair: (isize, isize), mapping: SeqDiff, equal: &mut VecDeque<SeqDiff>| {
        if pair.0 < last_point.0 || pair.1 < last_point.1 {
            return;
        }
        let (Some(w1), Some(w2)) = (
            s1.find_word_containing(pair.0),
            s2.find_word_containing(pair.1),
        ) else {
            return;
        };
        let mut word = SeqDiff { a: w1, b: w2 };
        let Some(equal_part) = word.intersect(mapping) else {
            return;
        };
        let (mut equal1, mut equal2) = (equal_part.a.len(), equal_part.b.len());
        // The words don't touch the equal parts before, already done, but may touch later ones.
        while let Some(&next) = equal.front() {
            if !(next.a.intersects(word.a) || next.b.intersects(word.b)) {
                break;
            }
            let (Some(v1), Some(v2)) = (
                s1.find_word_containing(next.a.start),
                s2.find_word_containing(next.b.start),
            ) else {
                break;
            };
            let v = SeqDiff { a: v1, b: v2 };
            if let Some(part) = v.intersect(next) {
                equal1 += part.a.len();
                equal2 += part.b.len();
            }
            word = word.join(v);
            if word.a.end >= next.a.end {
                // The word extends beyond the next equal part.
                equal.pop_front();
            } else {
                break;
            }
        }
        if 3 * (equal1 + equal2) < 2 * (word.a.len() + word.b.len()) {
            additional.push(word);
        }
        last_point = word.ends();
    };

    while let Some(next) = equal.pop_front() {
        if next.a.is_empty() {
            continue;
        }
        scan_word(next.starts(), next, &mut equal);
        // The equal part isn't empty, so one before its end is a character equal on both sides.
        scan_word((next.a.end - 1, next.b.end - 1), next, &mut equal);
    }
    merge_sequence_diffs(diffs, additional)
}

fn merge_sequence_diffs(first: Vec<SeqDiff>, second: Vec<SeqDiff>) -> Vec<SeqDiff> {
    let (mut first, mut second): (VecDeque<_>, VecDeque<_>) = (first.into(), second.into());
    let mut result: Vec<SeqDiff> = Vec::new();
    loop {
        let next = match (first.front(), second.front()) {
            (None, None) => break,
            (Some(a), b) if b.is_none_or(|b| a.a.start < b.a.start) => first.pop_front(),
            _ => second.pop_front(),
        }
        .expect("one of them has one");
        match result.last_mut() {
            Some(last) if last.a.end >= next.a.start => *last = last.join(next),
            _ => result.push(next),
        }
    }
    result
}

/// Joins changes separated by at most two unchanged characters.
fn remove_short_matches(diffs: Vec<SeqDiff>) -> Vec<SeqDiff> {
    let mut result: Vec<SeqDiff> = Vec::new();
    for diff in diffs {
        match result.last_mut() {
            Some(last) if diff.a.start - last.a.end <= 2 || diff.b.start - last.b.end <= 2 => {
                *last = last.join(diff);
            }
            _ => result.push(diff),
        }
    }
    result
}

/// Joins long changes separated by a little unchanged text on one line, and marks a few
/// characters left at either end of a long change's lines as changed too.
fn remove_very_short_matching_text_between_long_diffs(
    s1: &Slice,
    s2: &Slice,
    diffs: Vec<SeqDiff>,
) -> Vec<SeqDiff> {
    let mut diffs = diffs;
    if diffs.is_empty() {
        return diffs;
    }
    let should_join = |before: SeqDiff, after: SeqDiff| {
        let unchanged = OffsetRange::new(before.a.end, after.a.start);
        if s1.count_lines_in(unchanged) > 5 || unchanged.len() > 500 {
            return false;
        }
        let text = s1.text(unchanged);
        let text = text.trim();
        if text.chars().count() > 20 || text.contains(['\n', '\r']) {
            return false;
        }
        const MAX: f64 = (2 * 40 + 50) as f64;
        let cap = |v: isize| (v as f64).min(MAX);
        let size = |diff: SeqDiff| {
            let one = cap(s1.count_lines_in(diff.a) * 40 + diff.a.len()).powf(1.5);
            let two = cap(s2.count_lines_in(diff.b) * 40 + diff.b.len()).powf(1.5);
            (one + two).powf(1.5)
        };
        size(before) + size(after) > MAX.powf(1.5).powf(1.5) * 1.3
    };
    for _ in 0..=10 {
        let mut repeat = false;
        let mut result = vec![diffs[0]];
        for &current in &diffs[1..] {
            let last = *result.last().expect("not empty");
            if should_join(last, current) {
                repeat = true;
                *result.last_mut().expect("not empty") = last.join(current);
            } else {
                result.push(current);
            }
        }
        diffs = result;
        if !repeat {
            break;
        }
    }

    // Short prefixes and suffixes of a long change's lines count as changed.
    let mut result: Vec<SeqDiff> = Vec::new();
    for (i, &current) in diffs.iter().enumerate() {
        let mut diff = current;
        let should_mark = |text: &str| {
            !text.is_empty()
                && text.trim().chars().count() <= 3
                && current.a.len() + current.b.len() > 100
        };
        let full = s1.extend_to_full_lines(current.a);
        let prefix = s1.text(OffsetRange::new(full.start, current.a.start));
        if should_mark(&prefix) {
            diff = diff.delta_start(-(prefix.chars().count() as isize));
        }
        let suffix = s1.text(OffsetRange::new(current.a.end, full.end));
        if should_mark(&suffix) {
            diff = diff.delta_end(suffix.chars().count() as isize);
        }
        let available = SeqDiff::from_pairs(
            i.checked_sub(1).map_or((0, 0), |p| diffs[p].ends()),
            diffs
                .get(i + 1)
                .map_or((isize::MAX, isize::MAX), |n| n.starts()),
        );
        let Some(clipped) = diff.intersect(available) else {
            continue;
        };
        match result.last_mut() {
            Some(last) if clipped.starts() == last.ends() => *last = last.join(clipped),
            _ => result.push(clipped),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed<'a>(lines: &[&'a str], ranges: &[Vec<Range<usize>>]) -> Vec<Vec<&'a str>> {
        lines
            .iter()
            .zip(ranges)
            .map(|(line, ranges)| {
                ranges
                    .iter()
                    .map(|r| &line[r.start..r.end.min(line.len())])
                    .collect()
            })
            .collect()
    }

    /// The rows of a block side by side: (removed line, added line) by the alignment.
    fn rows<'a>(
        old: &[&'a str],
        new: &[&'a str],
        trim: bool,
    ) -> Vec<(Option<&'a str>, Option<&'a str>)> {
        let diff = inline_block_diff(old, new, trim);
        let mut rows = Vec::new();
        let mut from = (0, 0);
        for &(a, b) in &diff.alignment {
            for k in 0..(a - from.0).max(b - from.1) {
                rows.push((
                    old.get(from.0 + k).filter(|_| from.0 + k < a).copied(),
                    new.get(from.1 + k).filter(|_| from.1 + k < b).copied(),
                ));
            }
            from = (a, b);
        }
        rows
    }

    #[test]
    fn a_line_inserted_inside_a_modified_block_takes_its_own_row() {
        // Paired by position, `let` went beside the comment and everything after it slid down
        // a row; VS Code keeps each line beside its counterpart.
        let old = ["fn foo(a: i32) {", "    let x = a + 1;"];
        let new = [
            "fn foo(a: i32, b: i32) {",
            "    // add b",
            "    let x = a + b;",
        ];
        assert_eq!(
            rows(&old, &new, false),
            [
                (Some(old[0]), Some(new[0])),
                (None, Some(new[1])),
                (Some(old[1]), Some(new[2])),
            ]
        );
        // A line removed in the middle: the padding is on the right, where it is missing.
        assert_eq!(
            rows(&new, &old, false),
            [
                (Some(new[0]), Some(old[0])),
                (Some(new[1]), None),
                (Some(new[2]), Some(old[1])),
            ]
        );
    }

    #[test]
    fn unrelated_lines_and_long_blocks_go_side_by_side_in_order() {
        let old = ["alpha beta gamma", "delta"];
        let new = ["one two three", "four", "five"];
        assert_eq!(
            inline_block_diff(&old, &new, false).alignment.last(),
            Some(&(2, 3))
        );
        assert_eq!(rows(&old, &new, false)[0], (Some(old[0]), Some(new[0])));
        assert_eq!(rows(&old, &new, false).len(), 3);
        let long = "x".repeat(MAX_BLOCK_CHARS);
        assert_eq!(
            inline_block_diff(&[&long], &["y"], false).alignment,
            [(1, 1)]
        );
        assert_eq!(inline_block_diff(&[], &["y"], false).alignment, [(0, 1)]);
    }

    #[test]
    fn marks_the_words_that_changed() {
        let old = ["let total = price * quantity;"];
        let new = ["let total = price * amount + tax;"];
        let (removed, added) = inline_block_changes(&old, &new, false);
        assert_eq!(changed(&old, &removed), [["quantity"]]);
        assert_eq!(changed(&new, &added), [["amount + tax"]]);
        assert!(removed[0].iter().all(|r| r.end != TO_LINE_END));
    }

    #[test]
    fn a_number_is_marked_as_a_whole_word() {
        let old = ["pub const RULER_W: f32 = 14.0;"];
        let new = ["pub const RULER_W: f32 = 16.0;"];
        let (removed, added) = inline_block_changes(&old, &new, false);
        assert_eq!(changed(&old, &removed), [["14"]]);
        assert_eq!(changed(&new, &added), [["16"]]);
    }

    #[test]
    fn lines_with_little_in_common_are_changed_to_their_end() {
        let old = [
            "        self.config.show_sidebar = !self.config.show_sidebar;",
            "        let _ = save_config(&self.config);",
        ];
        let new = ["        self.toggle_sidebar();"];
        let (removed, added) = inline_block_changes(&old, &new, false);
        let share = |line: &str, ranges: &[Range<usize>]| {
            ranges
                .iter()
                .map(|r| r.end.min(line.len()) - r.start)
                .sum::<usize>() as f32
                / line.len() as f32
        };
        // Almost all of the old lines is marked, and the mark runs on through the line break.
        assert!(
            removed[0].last().is_some_and(|r| r.end == TO_LINE_END),
            "{removed:?}"
        );
        for (line, ranges) in old.iter().zip(&removed) {
            assert!(share(line, ranges) > 0.6, "{line}: {ranges:?}");
        }
        assert!(share(new[0], &added[0]) > 0.2, "{added:?}");

        // Nothing in common: the whole text is marked (the line breaks are the same).
        let (removed, added) =
            inline_block_changes(&["alpha beta gamma"], &["one two three"], false);
        assert_eq!(removed, vec![vec![0..16]]);
        assert_eq!(added, vec![vec![0..13]]);
    }

    #[test]
    fn whitespace_at_the_ends_can_be_left_out() {
        let old = ["    let a = 1;"];
        let new = ["\tlet a = 2;  "];
        let (removed, added) = inline_block_changes(&old, &new, false);
        // Changes one character apart are joined (`removeShortMatches`).
        assert_eq!(changed(&old, &removed), [["    ", "1;"]]);
        assert_eq!(changed(&new, &added), [["\t", "2;  "]]);
        let (removed, added) = inline_block_changes(&old, &new, true);
        assert_eq!(changed(&old, &removed), [["1"]]);
        assert_eq!(changed(&new, &added), [["2"]]);
        let (removed, added) = inline_block_changes(&["  same"], &["same  "], true);
        assert_eq!((removed, added), (vec![vec![]], vec![vec![]]));
    }

    #[test]
    fn lines_without_counterpart_are_changed_as_a_whole() {
        let (removed, added) = inline_block_changes(&["gone", "too"], &[], false);
        assert_eq!(removed, vec![vec![0..TO_LINE_END], vec![0..TO_LINE_END]]);
        assert!(added.is_empty());
        let (removed, added) = inline_block_changes(&[], &["new"], false);
        assert!(removed.is_empty());
        assert_eq!(added, vec![vec![0..TO_LINE_END]]);
    }

    #[test]
    fn same_lines_have_no_changes_and_ranges_are_bytes() {
        let (removed, added) = inline_block_changes(&["same"], &["same"], false);
        assert_eq!((removed, added), (vec![vec![]], vec![vec![]]));
        let old = ["è più bello"];
        let new = ["è già più bello"];
        let (_, added) = inline_block_changes(&old, &new, false);
        assert_eq!(
            changed(&new, &added)[0]
                .iter()
                .map(|s| s.trim())
                .collect::<Vec<_>>(),
            ["già"]
        );
    }

    #[test]
    fn a_line_only_indented_anew_keeps_its_counterpart() {
        // VS Code matches the lines by their text without the whitespace at their ends first:
        // `run(a, b);` keeps its row and shows only the indentation it gained.
        let old = ["if ready {", "    run(a, b);"];
        let new = ["if ready && ok {", "        run(a, b);", "    log();"];
        let (removed, added) = inline_block_changes(&old, &new, false);
        assert_eq!(changed(&old, &removed), [Vec::<&str>::new(), vec![]]);
        assert_eq!(
            changed(&new, &added),
            [vec!["&& ok "], vec!["    "], vec!["    log();"]]
        );
        assert_eq!(
            rows(&old, &new, false),
            [
                (Some(old[0]), Some(new[0])),
                (Some(old[1]), Some(new[1])),
                (None, Some(new[2]))
            ]
        );
        // Whitespace at the ends ignored, the line has no change.
        let (_, added) = inline_block_changes(&old, &new, true);
        assert_eq!(
            changed(&new, &added),
            [vec!["&& ok "], vec![], vec!["    log();"]]
        );
    }

    #[test]
    fn a_change_running_over_lines_marks_them_from_their_start() {
        // Whitespace at the ends ignored, the lines after the first one of a change are marked
        // from their start, indentation included, as VS Code's single range covers them.
        let old = ["    foo();"];
        let new = ["    bar(", "        first,", "    );"];
        let (removed, added) = inline_block_changes(&old, &new, true);
        assert_eq!(changed(&old, &removed), [["foo("]]);
        assert_eq!(added[1], vec![0..TO_LINE_END]);
        assert_eq!(
            changed(&new, &added),
            [vec!["bar("], vec!["        first,"], vec![]]
        );
    }

    #[test]
    fn myers_takes_the_path_vs_code_takes() {
        // What VS Code's `MyersDiffAlgorithm` answers for the same characters.
        let diffs = |a: &str, b: &str| {
            let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
            vscode_myers_diff(&a, &b)
                .expect("few differences")
                .iter()
                .map(|d| (d.a.start, d.a.end, d.b.start, d.b.end))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            diffs("abcabba", "cbabac"),
            [(0, 2, 0, 0), (3, 3, 1, 2), (5, 6, 4, 4), (7, 7, 5, 6)]
        );
        assert_eq!(
            diffs("the quick brown fox", "a quick brown dog"),
            [(0, 3, 0, 1), (16, 17, 14, 15), (18, 19, 16, 17)]
        );
        assert_eq!(diffs("xaxbx", "axbxa"), [(0, 1, 0, 0), (5, 5, 4, 5)]);
        // Too many differences: left to the diff in linear space.
        let (a, b) = (vec!['a'; 2_100], vec!['b'; 2_100]);
        assert!(vscode_myers_diff(&a, &b).is_none());
    }

    #[test]
    fn long_blocks_use_myers_and_stay_consistent() {
        let old: Vec<String> = (0..40)
            .map(|i| format!("    let value_{i} = compute({i}, \"old\");"))
            .collect();
        let new: Vec<String> = (0..40)
            .map(|i| format!("    let value_{i} = compute({i}, \"new\");"))
            .collect();
        let old: Vec<&str> = old.iter().map(String::as_str).collect();
        let new: Vec<&str> = new.iter().map(String::as_str).collect();
        let (removed, added) = inline_block_changes(&old, &new, false);
        assert_eq!(changed(&old, &removed)[7], ["old"]);
        assert_eq!(changed(&new, &added)[7], ["new"]);
    }
}
