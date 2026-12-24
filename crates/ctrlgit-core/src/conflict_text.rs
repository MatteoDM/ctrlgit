//! The conflicts of a file, read from the markers git writes, and the same conflicts with
//! nothing taken out of them.
//!
//! By default git shrinks a conflict: the lines that open or close both sides alike are moved
//! out of it. Two functions added at the same place then read as one conflict without their
//! closing `}`, which stays outside once, so keeping both sides loses it. Blank lines go the
//! same way, and a long shared stretch splits the conflict in two, which keeping both sides
//! interleaves. [`widen_conflicts`] merges the file's three versions again, keeping each side
//! of a conflict whole as `git merge-file --diff3` does, in this process: opening a conflict
//! starts no git.

use crate::text_diff::{LineHunk, line_hunks};
use std::borrow::Cow;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictPiece {
    Context(String),
    Conflict {
        current: Vec<String>,
        base: Vec<String>,
        incoming: Vec<String>,
    },
}

/// The conflicts of a file as git wrote them in the working tree, with markers of its default
/// size, 7.
pub fn parse_conflict_pieces(text: &str) -> Vec<ConflictPiece> {
    parse_conflict_pieces_of_size(text, 7)
}

/// Whether `line` is git's marker made of `mark` for markers of `size`. Of the default size a
/// longer run is taken too, as before the size was read.
fn is_marker(line: &str, mark: char, size: usize) -> bool {
    let run = line.chars().take_while(|c| *c == mark).count();
    match (mark, size) {
        ('=', _) => run == size && line.len() == size,
        (_, 7) => run >= 7,
        _ => run == size && line[run..].chars().next().is_none_or(char::is_whitespace),
    }
}

/// [`parse_conflict_pieces`] of a file whose `conflict-marker-size` attribute is `size`.
pub fn parse_conflict_pieces_of_size(text: &str, size: usize) -> Vec<ConflictPiece> {
    let mut pieces = Vec::new();
    let mut context = String::new();
    let mut current = Vec::new();
    let mut base = Vec::new();
    let mut incoming = Vec::new();
    let mut side = None;
    let mut has_base = false;
    // Where the conflict being read starts, and the next line.
    let (mut opened, mut at) = (0, 0);

    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let marker = line.trim_end_matches(['\r', '\n']);
        if side.is_none() && is_marker(marker, '<', size) {
            opened = start;
            if !context.is_empty() {
                pieces.push(ConflictPiece::Context(std::mem::take(&mut context)));
            }
            side = Some(0_u8);
            has_base = false;
        } else if side == Some(0) && is_marker(marker, '|', size) {
            side = Some(1);
            has_base = true;
        } else if side.is_some_and(|side| side < 2) && is_marker(marker, '=', size) {
            side = Some(2);
        } else if side == Some(2) && is_marker(marker, '>', size) {
            pieces.push(ConflictPiece::Conflict {
                current: std::mem::take(&mut current),
                base: if has_base {
                    std::mem::take(&mut base)
                } else {
                    Vec::new()
                },
                incoming: std::mem::take(&mut incoming),
            });
            side = None;
            has_base = false;
        } else if let Some(active_side) = side {
            match active_side {
                0 => current.push(line.to_string()),
                1 => base.push(line.to_string()),
                _ => incoming.push(line.to_string()),
            }
        } else {
            context.push_str(line);
        }
    }

    if side.is_some() {
        // Never closed: a marker left in a file resolved by hand. The text, as it is.
        context.push_str(&text[opened..]);
    }
    if !context.is_empty() {
        pieces.push(ConflictPiece::Context(context));
    }

    pieces
}

/// The file with every conflict resolved to one side.
fn one_side(pieces: &[ConflictPiece], current: bool) -> String {
    let mut text = String::new();
    for piece in pieces {
        match piece {
            ConflictPiece::Context(context) => text.push_str(context),
            ConflictPiece::Conflict {
                current: ours,
                incoming,
                ..
            } => {
                text.extend(
                    if current { ours } else { incoming }
                        .iter()
                        .map(String::as_str),
                );
            }
        }
    }
    text
}

/// The lines of a side a stretch `range` of the base became, with `hunks` the changes of that
/// side inside it and `shift` how much longer that side is than the base up to there.
fn side_range(hunks: &[LineHunk], range: &Range<usize>, shift: &mut isize) -> Range<usize> {
    let moved = |line: usize, shift: isize| (line as isize + shift) as usize;
    let (Some(first), Some(last)) = (hunks.first(), hunks.last()) else {
        return moved(range.start, *shift)..moved(range.end, *shift);
    };
    let start = first.after.start - (first.before.start - range.start);
    *shift = last.after.end as isize - last.before.end as isize;
    start..moved(range.end, *shift)
}

/// Merges `current` and `incoming`, both changed from `base`, as `git merge-file --diff3` does:
/// changes that touch are a conflict, unless they are the same, and it keeps all of each side.
fn merge_keeping_sides_whole(base: &str, current: &str, incoming: &str) -> Vec<ConflictPiece> {
    let lines = |text: &'_ str| {
        text.split_inclusive('\n')
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let (base_lines, current_lines, incoming_lines) =
        (lines(base), lines(current), lines(incoming));
    let (ours, theirs) = (line_hunks(base, current), line_hunks(base, incoming));
    let mut pieces = Vec::new();
    let mut context = String::new();
    let (mut next_ours, mut next_theirs) = (0, 0);
    let (mut shift_ours, mut shift_theirs) = (0, 0);
    let mut done = 0;
    loop {
        let start = match (ours.get(next_ours), theirs.get(next_theirs)) {
            (Some(a), Some(b)) => a.before.start.min(b.before.start),
            (Some(hunk), None) | (None, Some(hunk)) => hunk.before.start,
            (None, None) => break,
        };
        // The stretch of the base both sides' changes reach, each change touching the next.
        let (first_ours, first_theirs) = (next_ours, next_theirs);
        let mut end = start;
        loop {
            let mut grown = false;
            for (hunks, next) in [(&ours, &mut next_ours), (&theirs, &mut next_theirs)] {
                while let Some(hunk) = hunks.get(*next).filter(|hunk| hunk.before.start <= end) {
                    end = end.max(hunk.before.end);
                    *next += 1;
                    grown = true;
                }
            }
            if !grown {
                break;
            }
        }
        base_lines[done..start]
            .iter()
            .for_each(|line| context.push_str(line));
        done = end;
        let stretch = start..end;
        let (changed_ours, changed_theirs) = (
            &ours[first_ours..next_ours],
            &theirs[first_theirs..next_theirs],
        );
        let side_ours = &current_lines[side_range(changed_ours, &stretch, &mut shift_ours)];
        let side_theirs = &incoming_lines[side_range(changed_theirs, &stretch, &mut shift_theirs)];
        if changed_theirs.is_empty() || side_ours == side_theirs {
            side_ours.iter().for_each(|line| context.push_str(line));
        } else if changed_ours.is_empty() {
            side_theirs.iter().for_each(|line| context.push_str(line));
        } else {
            if !context.is_empty() {
                pieces.push(ConflictPiece::Context(std::mem::take(&mut context)));
            }
            pieces.push(ConflictPiece::Conflict {
                current: side_ours.to_vec(),
                base: base_lines[stretch].to_vec(),
                incoming: side_theirs.to_vec(),
            });
        }
    }
    base_lines[done..]
        .iter()
        .for_each(|line| context.push_str(line));
    if !context.is_empty() {
        pieces.push(ConflictPiece::Context(context));
    }
    pieces
}

/// The conflicts of `working`, which git wrote from these three versions, with each side
/// whole, when that is the same merge: taking either side everywhere gives the same file.
/// Otherwise (the file was edited since git wrote it, by a filter or by hand) `None`: what is
/// in the working tree wins.
pub fn widen_conflicts(
    working: &str,
    base: &str,
    current: &str,
    incoming: &str,
) -> Option<Vec<ConflictPiece>> {
    // The versions are as committed; the working tree may have them with CRLF.
    let as_working = |text| -> Cow<'_, str> {
        if working.contains("\r\n") && !str::contains(text, "\r\n") {
            Cow::Owned(text.replace('\n', "\r\n"))
        } else {
            Cow::Borrowed(text)
        }
    };
    let (base, current, incoming) = (as_working(base), as_working(current), as_working(incoming));
    let written = parse_conflict_pieces(working);
    let whole = merge_keeping_sides_whole(&base, &current, &incoming);
    let conflicted = whole
        .iter()
        .any(|piece| matches!(piece, ConflictPiece::Conflict { .. }));
    let same = [true, false]
        .iter()
        .all(|current| one_side(&written, *current) == one_side(&whole, *current));
    (conflicted && same).then_some(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conflict(current: &[&str], base: &[&str], incoming: &[&str]) -> ConflictPiece {
        let lines = |lines: &[&str]| lines.iter().map(|line| line.to_string()).collect();
        ConflictPiece::Conflict {
            current: lines(current),
            base: lines(base),
            incoming: lines(incoming),
        }
    }

    #[test]
    fn a_line_of_equals_in_the_incoming_side_is_kept() {
        let text = "<<<<<<< a\nours\n=======\ntitle\n=======\n>>>>>>> b\n";
        assert_eq!(
            parse_conflict_pieces(text),
            vec![conflict(&["ours\n"], &[], &["title\n", "=======\n"])]
        );
    }

    #[test]
    fn the_lines_git_moved_out_of_a_conflict_go_back_in() {
        let working = "top\n\n<<<<<<< HEAD\nfn a() {\n=======\nfn b() {\n>>>>>>> feature\n}\n";
        assert_eq!(
            widen_conflicts(
                working,
                "top\n",
                "top\n\nfn a() {\n}\n",
                "top\n\nfn b() {\n}\n"
            ),
            Some(vec![
                ConflictPiece::Context("top\n".to_string()),
                conflict(
                    &["\n", "fn a() {\n", "}\n"],
                    &[],
                    &["\n", "fn b() {\n", "}\n"]
                ),
            ])
        );
    }

    #[test]
    fn a_file_edited_since_git_wrote_it_keeps_its_own_conflicts() {
        let working = "edited\n<<<<<<< HEAD\na\n=======\nb\n>>>>>>> feature\n";
        assert_eq!(
            widen_conflicts(working, "top\n", "top\na\n", "top\nb\n"),
            None
        );
    }

    #[test]
    fn a_working_tree_with_crlf_keeps_its_line_endings() {
        let working = "top\r\n<<<<<<< HEAD\r\na\r\n=======\r\nb\r\n>>>>>>> feature\r\nend\r\n";
        assert_eq!(
            widen_conflicts(working, "top\n", "top\na\nend\n", "top\nb\nend\n"),
            Some(vec![
                ConflictPiece::Context("top\r\n".to_string()),
                conflict(&["a\r\n", "end\r\n"], &[], &["b\r\n", "end\r\n"]),
            ])
        );
    }

    #[test]
    fn a_merge_without_conflicts_leaves_the_file_as_it_is() {
        assert_eq!(
            widen_conflicts("<<<<<<< a\nx\n=======\nx\n>>>>>>> b\n", "", "x\n", "x\n"),
            None
        );
    }

    #[test]
    fn changes_apart_merge_by_themselves_and_touching_ones_conflict() {
        let base = "1\n2\n3\n4\n5\n";
        assert_eq!(
            merge_keeping_sides_whole(base, "one\n2\n3\n4\n5\n", "1\n2\n3\n4\nfive\n"),
            vec![ConflictPiece::Context("one\n2\n3\n4\nfive\n".to_string())]
        );
        assert_eq!(
            merge_keeping_sides_whole(base, "1\ntwo\n3\n4\n5\n", "1\n2\nthree\n4\n5\n"),
            vec![
                ConflictPiece::Context("1\n".to_string()),
                conflict(&["two\n", "3\n"], &["2\n", "3\n"], &["2\n", "three\n"]),
                ConflictPiece::Context("4\n5\n".to_string()),
            ]
        );
    }

    #[test]
    fn the_same_change_on_both_sides_is_no_conflict() {
        assert_eq!(
            merge_keeping_sides_whole("a\nb\n", "a\nB\nours\n", "a\nB\n"),
            vec![
                ConflictPiece::Context("a\n".to_string()),
                conflict(&["B\n", "ours\n"], &["b\n"], &["B\n"]),
            ]
        );
        assert_eq!(
            merge_keeping_sides_whole("a\nb\n", "a\nB\n", "a\nB\n"),
            vec![ConflictPiece::Context("a\nB\n".to_string())]
        );
    }

    #[test]
    fn lines_added_and_removed_before_a_conflict_keep_it_in_place() {
        assert_eq!(
            merge_keeping_sides_whole(
                "gone\nkeep\nx\n",
                "keep\nours\n",
                "new\ngone\nkeep\ntheirs\n"
            ),
            vec![
                conflict(&[], &["gone\n"], &["new\n", "gone\n"]),
                ConflictPiece::Context("keep\n".to_string()),
                conflict(&["ours\n"], &["x\n"], &["theirs\n"]),
            ]
        );
    }
}
