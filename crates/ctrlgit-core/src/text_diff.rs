//! Line diffs between two texts held in memory, such as an editor's output and the text it was
//! generated from.

use gix::diff::blob::{Algorithm, Diff, InternedInput};
use std::ops::Range;

/// A changed region: the lines `before` of the first text became the lines `after` of the second.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineHunk {
    pub before: Range<usize>,
    pub after: Range<usize>,
}

/// Where `after` differs from `before`, in order. Lines are split after each `\n` and compared
/// with their line ending, the way `str::split_inclusive('\n')` cuts them.
pub fn line_hunks(before: &str, after: &str) -> Vec<LineHunk> {
    let input = InternedInput::new(before, after);
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    diff.postprocess_lines(&input);
    diff.hunks()
        .map(|hunk| LineHunk {
            before: hunk.before.start as usize..hunk.before.end as usize,
            after: hunk.after.start as usize..hunk.after.end as usize,
        })
        .collect()
}

/// For each line of `new`, the one of `old` it is, if it is still there: in order, and in a time that grows
/// with the lines alone, where a diff's grows with the changes too. The lines equal at the top and at the
/// bottom are the same; so are those there once in both, in order, and their neighbours as far as they are
/// equal; what is left between two of them is matched in order.
pub fn kept_lines(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
    use std::collections::HashMap;
    let mut was = vec![None; new.len()];
    let same = |(old, new): &(&&str, &&str)| old == new;
    let top = old.iter().zip(new).take_while(same).count();
    let below = old[top..].iter().rev().zip(new[top..].iter().rev());
    let bottom = below.take_while(same).count();
    let (old_end, new_end) = (old.len() - bottom, new.len() - bottom);
    (0..top).for_each(|at| was[at] = Some(at));
    (0..bottom).for_each(|at| was[new_end + at] = Some(old_end + at));

    // The lines there once in both, the longest run of them in the same order.
    let places = |lines: &[&'_ str], range: Range<usize>| {
        let mut places: HashMap<String, Vec<usize>> = HashMap::new();
        for at in range {
            places.entry(lines[at].to_string()).or_default().push(at);
        }
        places
    };
    let (in_old, in_new) = (places(old, top..old_end), places(new, top..new_end));
    let once = |places: &HashMap<String, Vec<usize>>, line: &str| match places.get(line)?[..] {
        [at] => Some(at),
        _ => None,
    };
    let pairs: Vec<(usize, usize)> = (top..new_end)
        .filter_map(|at| {
            once(&in_new, new[at])?;
            Some((at, once(&in_old, new[at])?))
        })
        .collect();
    // `ends[k]`: the pair a run of `k + 1` ends with, the smallest in `old`.
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![None; pairs.len()];
    for (index, (_, place)) in pairs.iter().enumerate() {
        let length = ends.partition_point(|end| pairs[*end].1 < *place);
        before[index] = length.checked_sub(1).map(|last| ends[last]);
        match ends.get_mut(length) {
            Some(end) => *end = index,
            None => ends.push(index),
        }
    }
    let mut next = ends.last().copied();
    while let Some(index) = next {
        was[pairs[index].0] = Some(pairs[index].1);
        next = before[index];
    }

    // Their neighbours, down and then up; `free` keeps a line of `old` to one of `new`.
    let mut free = vec![true; old.len()];
    was.iter().flatten().for_each(|at| free[*at] = false);
    for at in top + 1..new_end {
        if let (None, Some(above)) = (was[at], was[at - 1])
            && free.get(above + 1) == Some(&true)
            && old[above + 1] == new[at]
        {
            was[at] = Some(above + 1);
            free[above + 1] = false;
        }
    }
    for at in (top..new_end).rev() {
        if let (None, Some(Some(under))) = (was[at], was.get(at + 1).copied())
            && under > 0
            && free[under - 1]
            && old[under - 1] == new[at]
        {
            was[at] = Some(under - 1);
            free[under - 1] = false;
        }
    }

    // What is left, in order between the lines matched.
    let mut from = top;
    let mut at = top;
    while at < new_end {
        if let Some(place) = was[at] {
            from = place + 1;
            at += 1;
            continue;
        }
        let end = (at..new_end)
            .find(|at| was[*at].is_some())
            .unwrap_or(new_end);
        let to = was.get(end).copied().flatten().unwrap_or(old_end);
        for at in at..end {
            let Some(places) = in_old.get(new[at]) else {
                continue;
            };
            let place = places.get(places.partition_point(|place| *place < from));
            if let Some(&place) = place.filter(|place| **place < to) {
                was[at] = Some(place);
                from = place + 1;
            }
        }
        at = end;
    }
    was
}

struct Lines<'a>(&'a [&'a [u8]]);

impl<'a> gix::diff::blob::TokenSource for Lines<'a> {
    type Token = &'a [u8];
    type Tokenizer = std::iter::Copied<std::slice::Iter<'a, &'a [u8]>>;
    fn tokenize(&self) -> Self::Tokenizer {
        self.0.iter().copied()
    }
    fn estimate_tokens(&self) -> u32 {
        self.0.len() as u32
    }
}

/// `diff` (a unified diff) without the changes that are only whitespace at the start or end
/// of lines: inside each run of removed and added lines, the lines equal once trimmed become
/// context lines (with the new text), and hunks left without changes are dropped. Line numbers
/// stay right; the result is for reading, not for applying.
pub fn hide_trim_whitespace_changes(diff: &str) -> String {
    hide_trim_whitespace_changes_mapped(diff).0
}

/// For each hunk of a diff shown by [`hide_trim_whitespace_changes`], for each of its lines,
/// the line of the original diff it is: `(hunk, line)`, counted as the diff view and
/// `ops::PickedLines` count them (without `\ No newline` lines). `None` for the
/// whitespace-only changes shown as context lines. 12 bytes a line: the map lives as long as
/// the diff is open.
pub type HiddenWhitespaceMap = Vec<Vec<Option<(u32, u32)>>>;

/// A body line the diff view and the selected-lines patch count as a line of the hunk: all
/// but "\\ No newline at end of file" (`--- x` inside a hunk is a removed line `-- x`).
fn is_counted_line(line: &str) -> bool {
    !line.starts_with('\\')
}

/// [`hide_trim_whitespace_changes`], with where each shown line comes from in `diff`, so that
/// lines selected in what is shown can be staged, unstaged or discarded from `diff` itself.
pub fn hide_trim_whitespace_changes_mapped(diff: &str) -> (String, HiddenWhitespaceMap) {
    hide_trim_whitespace_changes_of(diff, None)
}

/// [`hide_trim_whitespace_changes_mapped`] of a diff whose text is not what git gave: with `bytes`, which
/// is, two lines are equal when their bytes are. Read as UTF-8, `perch\xe9` and `perch\xe8` are drawn alike.
pub fn hide_trim_whitespace_changes_of(
    diff: &str,
    bytes: Option<&[u8]>,
) -> (String, HiddenWhitespaceMap) {
    let lines: Vec<&str> = diff.split_inclusive('\n').collect();
    let bytes: Option<Vec<&[u8]>> = bytes
        .map(|bytes| bytes.split_inclusive(|byte| *byte == b'\n').collect())
        .filter(|bytes: &Vec<&[u8]>| bytes.len() == lines.len());
    // A line without its marker and the whitespace at its ends.
    let trimmed = |at: usize| match &bytes {
        Some(bytes) => bytes[at].get(1..).unwrap_or_default().trim_ascii(),
        None => lines[at][1..].trim().as_bytes(),
    };
    let mut out = String::with_capacity(diff.len());
    let mut map: HiddenWhitespaceMap = Vec::new();
    let mut at = 0;
    // Everything before the first hunk is the file header.
    while at < lines.len() && !lines[at].starts_with("@@") {
        out.push_str(lines[at]);
        at += 1;
    }
    let mut kept_hunk = false;
    let mut raw_hunk = 0u32;
    while at < lines.len() {
        // A hunk: its header, then lines up to the next header or file header.
        let header = lines[at];
        at += 1;
        let mut body = String::new();
        let mut hunk_map: Vec<Option<(u32, u32)>> = Vec::new();
        // The next counted line of this hunk in `diff`.
        let mut raw_line = 0usize;
        let mut changed = false;
        // Adds a line to the body; `raw` is its index in `diff`'s hunk, when it is one there.
        let emit = |body: &mut String,
                    hunk_map: &mut Vec<Option<(u32, u32)>>,
                    text: &str,
                    raw: Option<usize>| {
            body.push_str(text);
            if is_counted_line(text) {
                hunk_map.push(raw.map(|line| (raw_hunk, line as u32)));
            }
        };
        while at < lines.len() && !lines[at].starts_with("@@") && !lines[at].starts_with("diff ") {
            if !lines[at].starts_with('-') && !lines[at].starts_with('+') {
                let raw = is_counted_line(lines[at]).then_some(raw_line);
                raw_line += usize::from(raw.is_some());
                emit(&mut body, &mut hunk_map, lines[at], raw);
                at += 1;
                continue;
            }
            let start = at;
            while at < lines.len() && lines[at].starts_with('-') {
                at += 1;
            }
            let middle = at;
            while at < lines.len() && (lines[at].starts_with('+') || lines[at].starts_with('\\')) {
                at += 1;
            }
            // Each line's index in `diff`'s hunk.
            let raw_index: Vec<Option<usize>> = lines[start..at]
                .iter()
                .map(|line| {
                    let raw = is_counted_line(line).then_some(raw_line);
                    raw_line += usize::from(raw.is_some());
                    raw
                })
                .collect();
            let raw_of = |index: usize| raw_index[index - start];
            let removed: Vec<&[u8]> = (start..middle).map(trimmed).collect();
            let added_at: Vec<usize> = (middle..at)
                .filter(|&i| lines[i].starts_with('+'))
                .collect();
            let added: Vec<&[u8]> = added_at.iter().map(|&i| trimmed(i)).collect();
            let input = InternedInput::new(Lines(&removed), Lines(&added));
            let block = Diff::compute(Algorithm::Myers, &input);
            // Between the changes, the lines are equal once trimmed: one context line each.
            let context = |from: usize,
                           to: usize,
                           body: &mut String,
                           hunk_map: &mut Vec<Option<(u32, u32)>>| {
                for &i in &added_at[from..to] {
                    emit(body, hunk_map, &format!(" {}", &lines[i][1..]), None);
                }
            };
            let mut new_at = 0;
            for hunk in block.hunks() {
                context(new_at, hunk.after.start as usize, &mut body, &mut hunk_map);
                // `i` indexes both `lines` and `raw_of`.
                #[allow(clippy::needless_range_loop)]
                for i in start + hunk.before.start as usize..start + hunk.before.end as usize {
                    emit(&mut body, &mut hunk_map, lines[i], raw_of(i));
                }
                for &i in &added_at[hunk.after.start as usize..hunk.after.end as usize] {
                    emit(&mut body, &mut hunk_map, lines[i], raw_of(i));
                }
                changed = true;
                new_at = hunk.after.end as usize;
            }
            context(new_at, added.len(), &mut body, &mut hunk_map);
            // "\ No newline at end of file" stays after the lines it follows.
            for line in &lines[middle..at] {
                if line.starts_with('\\') {
                    body.push_str(line);
                }
            }
        }
        raw_hunk += 1;
        if changed {
            out.push_str(header);
            out.push_str(&body);
            hunk_map.shrink_to_fit();
            map.push(hunk_map);
            kept_hunk = true;
        }
        // A combined diff of several files: copy the next file's header.
        while at < lines.len() && !lines[at].starts_with("@@") {
            out.push_str(lines[at]);
            at += 1;
        }
    }
    if kept_hunk {
        (out, map)
    } else {
        (String::new(), Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_only_changes_at_line_ends_become_context() {
        let diff = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,4 +1,4 @@\n keep\n-    indented\n-old value\n+\tindented  \n+new value\n tail\n@@ -20,2 +20,2 @@\n-x  \n+x\n same\n";
        let hidden = hide_trim_whitespace_changes(diff);
        assert_eq!(
            hidden,
            "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,4 +1,4 @@\n keep\n \tindented  \n-old value\n+new value\n tail\n"
        );
        // Nothing but whitespace changed: nothing is left.
        assert_eq!(
            hide_trim_whitespace_changes("--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a \n+ a\n"),
            ""
        );
        // Real changes are untouched.
        let real = "@@ -1,2 +1,2 @@\n-one\n+two\n same\n\\ No newline at end of file\n";
        assert_eq!(hide_trim_whitespace_changes(real), real);
    }

    #[test]
    fn shown_lines_map_back_to_the_lines_of_the_original_diff() {
        let diff = "--- a/f\n+++ b/f\n@@ -1,1 +1,1 @@\n-a \n+ a\n@@ -5,4 +5,4 @@\n keep\n-    indented\n-old value\n+\tindented  \n+new value\n tail\n";
        let (shown, map) = hide_trim_whitespace_changes_mapped(diff);
        assert_eq!(
            shown,
            "--- a/f\n+++ b/f\n@@ -5,4 +5,4 @@\n keep\n \tindented  \n-old value\n+new value\n tail\n"
        );
        // The first hunk is gone; the indentation change is a context line with no change behind it.
        assert_eq!(
            map,
            vec![vec![
                Some((1, 0)),
                None,
                Some((1, 2)),
                Some((1, 4)),
                Some((1, 5))
            ]]
        );
    }

    #[test]
    fn lines_that_look_like_file_headers_are_lines_of_the_hunk() {
        // `--- x` and `+++ y` inside a hunk are the removed `-- x` and the added `++ y`.
        let diff = "--- a/q.sql\n+++ b/q.sql\n@@ -1,3 +1,3 @@\n a\n--- old\n+++ new\n b\n";
        let (shown, map) = hide_trim_whitespace_changes_mapped(diff);
        assert_eq!(shown, diff);
        assert_eq!(
            map,
            vec![vec![Some((0, 0)), Some((0, 1)), Some((0, 2)), Some((0, 3))]]
        );
    }

    #[test]
    fn reports_each_changed_region_separately() {
        let hunks = line_hunks("a\nb\nc\nd\ne\n", "a\nB\nc\nd\nx\ne\n");
        assert_eq!(
            hunks,
            vec![
                LineHunk {
                    before: 1..2,
                    after: 1..2
                },
                LineHunk {
                    before: 4..4,
                    after: 4..5
                },
            ]
        );
        assert!(line_hunks("same\n", "same\n").is_empty());
    }

    #[test]
    fn a_missing_final_newline_is_a_change() {
        assert_eq!(
            line_hunks("a\nb\n", "a\nb"),
            vec![LineHunk {
                before: 1..2,
                after: 1..2
            }]
        );
    }

    /// Two letters that are not UTF-8 are drawn alike: a change of one is a change.
    #[test]
    fn a_change_of_bytes_drawn_alike_is_not_hidden() {
        let bytes = b"--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n-caf\xe9\n-  tea\n+caf\xe8\n+tea\n";
        let text = String::from_utf8_lossy(bytes).into_owned();
        let (shown, map) = hide_trim_whitespace_changes_of(&text, Some(bytes));
        assert!(
            shown.contains("-caf\u{fffd}\n+caf\u{fffd}\n tea\n"),
            "{shown}"
        );
        assert_eq!(map, [[Some((0, 0)), Some((0, 2)), None]]);
        assert!(!hide_trim_whitespace_changes(&text).contains("@@"));
    }

    #[test]
    fn the_lines_still_there_are_found_in_order() {
        let kept = |old: &str, new: &str| {
            let (old, new): (Vec<&str>, Vec<&str>) =
                (old.split(' ').collect(), new.split(' ').collect());
            let was = kept_lines(&old, &new);
            let found: Vec<usize> = was.iter().flatten().copied().collect();
            assert!(found.is_sorted_by(|a, b| a < b), "{was:?}");
            assert!(
                was.iter()
                    .zip(&new)
                    .all(|(was, new)| was.is_none_or(|at| old[at] == *new))
            );
            was
        };
        // `_` stands for an empty line, there twice: the one added above is not the one below.
        assert_eq!(
            kept("t a b _ m e", "t _ a b _ M e"),
            [Some(0), None, Some(1), Some(2), Some(3), None, Some(5)]
        );
        assert_eq!(kept("a b c", "c a b"), [None, Some(0), Some(1)]);
        assert_eq!(kept("x x y x x", "x y x"), [Some(0), Some(2), Some(4)]);
        assert_eq!(kept("a", "b"), [None]);
        assert_eq!(
            kept("} } } z", "} } z }"),
            [Some(0), Some(1), None, Some(2)]
        );
        // One line of three changed, in a file as long as they come: at once.
        let old: Vec<String> = (0..300_000).map(|n| format!("line {n}")).collect();
        let new: Vec<String> = old
            .iter()
            .enumerate()
            .map(|(n, line)| {
                if n % 3 == 0 {
                    format!("{line}!")
                } else {
                    line.clone()
                }
            })
            .collect();
        let (old, new): (Vec<&str>, Vec<&str>) = (
            old.iter().map(String::as_str).collect(),
            new.iter().map(String::as_str).collect(),
        );
        assert_eq!(kept_lines(&old, &new).iter().flatten().count(), 200_000);
    }
}
