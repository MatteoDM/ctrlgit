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

struct Lines<'a>(&'a [&'a str]);

impl<'a> gix::diff::blob::TokenSource for Lines<'a> {
    type Token = &'a str;
    type Tokenizer = std::iter::Copied<std::slice::Iter<'a, &'a str>>;
    fn tokenize(&self) -> Self::Tokenizer {
        self.0.iter().copied()
    }
    fn estimate_tokens(&self) -> u32 {
        self.0.len() as u32
    }
}

/// `diff` (a unified diff) without the changes that are only whitespace at the start or end
/// of lines, as VS Code's `diffEditor.ignoreTrimWhitespace` shows them: inside each run of
/// removed and added lines, the lines equal once trimmed become context lines (with the new
/// text), and hunks left without changes are dropped. Line numbers stay right; the result
/// is for reading, not for applying.
pub fn hide_trim_whitespace_changes(diff: &str) -> String {
    let lines: Vec<&str> = diff.split_inclusive('\n').collect();
    let mut out = String::with_capacity(diff.len());
    let mut at = 0;
    // Everything before the first hunk is the file header.
    while at < lines.len() && !lines[at].starts_with("@@") {
        out.push_str(lines[at]);
        at += 1;
    }
    let mut kept_hunk = false;
    while at < lines.len() {
        // A hunk: its header, then lines up to the next header or file header.
        let header = lines[at];
        at += 1;
        let mut body = String::new();
        let mut changed = false;
        while at < lines.len() && !lines[at].starts_with("@@") && !lines[at].starts_with("diff ") {
            if !lines[at].starts_with('-') && !lines[at].starts_with('+') {
                body.push_str(lines[at]);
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
            let removed: Vec<&str> = lines[start..middle].iter().map(|l| l[1..].trim()).collect();
            let added_lines: Vec<&str> = lines[middle..at].iter().filter(|l| l.starts_with('+')).copied().collect();
            let added: Vec<&str> = added_lines.iter().map(|l| l[1..].trim()).collect();
            let input = InternedInput::new(Lines(&removed), Lines(&added));
            let block = Diff::compute(Algorithm::Myers, &input);
            // Between the changes, the lines are equal once trimmed: one context line each.
            let context = |from: usize, to: usize, body: &mut String| {
                for line in &added_lines[from..to] {
                    body.push(' ');
                    body.push_str(&line[1..]);
                }
            };
            let mut new_at = 0;
            for hunk in block.hunks() {
                context(new_at, hunk.after.start as usize, &mut body);
                for line in &lines[start + hunk.before.start as usize..start + hunk.before.end as usize] {
                    body.push_str(line);
                }
                for line in &added_lines[hunk.after.start as usize..hunk.after.end as usize] {
                    body.push_str(line);
                }
                changed = true;
                new_at = hunk.after.end as usize;
            }
            context(new_at, added.len(), &mut body);
            // "\ No newline at end of file" stays after the lines it follows.
            for line in &lines[middle..at] {
                if line.starts_with('\\') {
                    body.push_str(line);
                }
            }
        }
        if changed {
            out.push_str(header);
            out.push_str(&body);
            kept_hunk = true;
        }
        // A combined diff of several files: copy the next file's header.
        while at < lines.len() && !lines[at].starts_with("@@") {
            out.push_str(lines[at]);
            at += 1;
        }
    }
    if kept_hunk { out } else { String::new() }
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
        assert_eq!(hide_trim_whitespace_changes("--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a \n+ a\n"), "");
        // Real changes are untouched.
        let real = "@@ -1,2 +1,2 @@\n-one\n+two\n same\n\\ No newline at end of file\n";
        assert_eq!(hide_trim_whitespace_changes(real), real);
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
}
