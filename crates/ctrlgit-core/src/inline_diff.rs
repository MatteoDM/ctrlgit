//! Which characters changed inside a block of replaced lines, found the way VS Code's diff
//! editor finds them: one character diff over the whole block (every line followed by its line
//! break), then the same clean-ups, so a change reads as whole words, and lines with little in
//! common come out changed as a whole.
//!
//! Ported from VS Code (MIT License, Copyright (c) Microsoft Corporation),
//! `src/vs/editor/common/diff/defaultLinesDiffComputer/`: `refineDiff` in
//! `defaultLinesDiffComputer.ts`, `heuristicSequenceOptimizations.ts`,
//! `linesSliceCharSequence.ts` and `algorithms/dynamicProgrammingDiffing.ts`. Whitespace at the
//! start and end of lines counts unless asked otherwise, like VS Code's
//! `diffEditor.ignoreTrimWhitespace`.

use gix::diff::blob::{Algorithm, Diff, InternedInput, TokenSource};
use std::collections::VecDeque;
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
pub fn inline_block_diff(old: &[&str], new: &[&str], ignore_trim_whitespace: bool) -> BlockDiff {
    #[allow(clippy::single_range_in_vec_init)]
    let whole = |lines: &[&str]| {
        lines
            .iter()
            .map(|_| vec![0..TO_LINE_END])
            .collect::<Vec<_>>()
    };
    let as_a_whole = || BlockDiff {
        removed: whole(old),
        added: whole(new),
        alignment: vec![(old.len(), new.len())],
    };
    if old.is_empty() || new.is_empty() {
        return as_a_whole();
    }
    let s1 = Slice::new(old, ignore_trim_whitespace);
    let s2 = Slice::new(new, ignore_trim_whitespace);
    if s1.len() + s2.len() > MAX_BLOCK_CHARS as isize {
        return as_a_whole();
    }
    let mut diffs = if s1.len() + s2.len() < 500 {
        dynamic_programming_diff(&s1, &s2)
    } else {
        myers_diff(&s1, &s2)
    };
    diffs = optimize_sequence_diffs(&s1, &s2, diffs);
    diffs = extend_diffs_to_entire_word(&s1, &s2, diffs);
    diffs = remove_short_matches(diffs);
    diffs = remove_very_short_matching_text_between_long_diffs(&s1, &s2, diffs);

    let (mut removed, mut added) = (vec![Vec::new(); old.len()], vec![Vec::new(); new.len()]);
    for diff in &diffs {
        s1.translate(diff.a, old, &mut removed);
        s2.translate(diff.b, new, &mut added);
    }
    let alignment = align(&s1, &s2, old, new, &diffs);
    BlockDiff { removed, added, alignment }
}

/// Where the groups of lines that start on the same row end (see `BlockDiff::alignment`):
/// before the line of each change that has kept text before it on both sides, and before the
/// line where it ends when the removed side keeps text after it, as VS Code aligns them.
fn align(s1: &Slice, s2: &Slice, old: &[&str], new: &[&str], diffs: &[SeqDiff]) -> Vec<(usize, usize)> {
    // The line and the column (in characters of the whole line, trimmed whitespace included)
    // of an offset; the line is the side's length past its last line break.
    let position = |slice: &Slice, offset: isize| {
        let line = slice.line_of(offset);
        let column = match slice.trimmed.get(line) {
            Some(lead) => (offset - slice.line_starts[line]) as usize + lead,
            None => 0,
        };
        (line, column)
    };
    let mut points: Vec<(usize, usize)> = Vec::new();
    let (mut last, mut first) = ((0, 0), true);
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
    for diff in diffs {
        let (a, b) = (position(s1, diff.a.start), position(s2, diff.b.start));
        if a.1 > 0 && b.1 > 0 {
            // Kept text before the change on this line: the line goes beside its counterpart.
            emit((a.0, b.0), false);
        }
        let (a, b) = (position(s1, diff.a.end), position(s2, diff.b.end));
        if old.get(a.0).is_some_and(|line| a.1 < line.chars().count()) {
            // Kept text after the change: the line it ends on goes beside its counterpart.
            emit((a.0, b.0), false);
        }
    }
    emit((old.len(), new.len()), true);
    if points.last() != Some(&(old.len(), new.len())) {
        points.push((old.len(), new.len()));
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
            // right at the start of the line.
            let lead = self.trimmed[line];
            let end = if range.end > break_at {
                TO_LINE_END
            } else if to == 0 {
                byte(0)
            } else {
                byte(to as usize + lead)
            };
            let start = byte(from + lead);
            if start < end {
                push_range(&mut out[line], start..end);
            }
        }
    }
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

/// The longest common subsequence, preferring long runs of equal characters (O(n·m), used for
/// short blocks).
fn dynamic_programming_diff(s1: &Slice, s2: &Slice) -> Vec<SeqDiff> {
    let (n, m) = (s1.chars.len(), s2.chars.len());
    let at = |i: usize, j: usize| i * m + j;
    let mut lcs = vec![0i32; n * m];
    let mut directions = vec![0u8; n * m];
    let mut lengths = vec![0i32; n * m];
    for i in 0..n {
        for j in 0..m {
            let horizontal = if i == 0 { 0 } else { lcs[at(i - 1, j)] };
            let vertical = if j == 0 { 0 } else { lcs[at(i, j - 1)] };
            let extended = if s1.chars[i] == s2.chars[j] {
                let mut score = if i == 0 || j == 0 {
                    0
                } else {
                    lcs[at(i - 1, j - 1)]
                };
                if i > 0 && j > 0 && directions[at(i - 1, j - 1)] == 3 {
                    // Prefer consecutive diagonals.
                    score += lengths[at(i - 1, j - 1)];
                }
                score + 1
            } else {
                -1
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

/// Myers' diff of the characters, for longer blocks.
fn myers_diff(s1: &Slice, s2: &Slice) -> Vec<SeqDiff> {
    let input = InternedInput::new(Chars(&s1.chars), Chars(&s2.chars));
    let diff = Diff::compute(Algorithm::Myers, &input);
    diff.hunks()
        .map(|hunk| SeqDiff {
            a: OffsetRange::new(hunk.before.start as isize, hunk.before.end as isize),
            b: OffsetRange::new(hunk.after.start as isize, hunk.after.end as isize),
        })
        .collect()
}

fn optimize_sequence_diffs(s1: &Slice, s2: &Slice, diffs: Vec<SeqDiff>) -> Vec<SeqDiff> {
    let diffs = join_sequence_diffs_by_shifting(s1, s2, diffs);
    // Sometimes, calling this twice improves the result.
    let diffs = join_sequence_diffs_by_shifting(s1, s2, diffs);
    shift_sequence_diffs(s1, s2, diffs)
}

fn join_sequence_diffs_by_shifting(s1: &Slice, s2: &Slice, diffs: Vec<SeqDiff>) -> Vec<SeqDiff> {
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
                if s1.at(current.a.start - d) != s1.at(current.a.end - d)
                    || s2.at(current.b.start - d) != s2.at(current.b.end - d)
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
                if s1.at(current.a.start + d) != s1.at(current.a.end + d)
                    || s2.at(current.b.start + d) != s2.at(current.b.end + d)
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

fn shift_sequence_diffs(s1: &Slice, s2: &Slice, mut diffs: Vec<SeqDiff>) -> Vec<SeqDiff> {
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

fn shift_diff_to_better_position(
    diff: SeqDiff,
    s1: &Slice,
    s2: &Slice,
    valid1: OffsetRange,
    valid2: OffsetRange,
) -> SeqDiff {
    const MAX_SHIFT: isize = 100;
    let mut before = 1;
    while diff.a.start - before >= valid1.start
        && diff.b.start - before >= valid2.start
        && s2.at(diff.b.start - before) == s2.at(diff.b.end - before)
        && before < MAX_SHIFT
    {
        before += 1;
    }
    before -= 1;
    let mut after = 0;
    while diff.a.start + after < valid1.end
        && diff.b.end + after < valid2.end
        && s2.at(diff.b.start + after) == s2.at(diff.b.end + after)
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
    fn rows<'a>(old: &[&'a str], new: &[&'a str], trim: bool) -> Vec<(Option<&'a str>, Option<&'a str>)> {
        let diff = inline_block_diff(old, new, trim);
        let mut rows = Vec::new();
        let mut from = (0, 0);
        for &(a, b) in &diff.alignment {
            for k in 0..(a - from.0).max(b - from.1) {
                rows.push((old.get(from.0 + k).filter(|_| from.0 + k < a).copied(), new.get(from.1 + k).filter(|_| from.1 + k < b).copied()));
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
        let new = ["fn foo(a: i32, b: i32) {", "    // add b", "    let x = a + b;"];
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
        assert_eq!(inline_block_diff(&old, &new, false).alignment.last(), Some(&(2, 3)));
        assert_eq!(rows(&old, &new, false)[0], (Some(old[0]), Some(new[0])));
        assert_eq!(rows(&old, &new, false).len(), 3);
        let long = "x".repeat(MAX_BLOCK_CHARS);
        assert_eq!(inline_block_diff(&[&long], &["y"], false).alignment, [(1, 1)]);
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
