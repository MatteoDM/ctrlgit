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

#[cfg(test)]
mod tests {
    use super::*;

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
