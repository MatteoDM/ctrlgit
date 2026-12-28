//! Lines and hunks picked in a diff on screen, staged, unstaged or discarded.
//!
//! The patch is never made from the text shown: a diff shows a file in letters, without its
//! permissions, and possibly as it was a moment ago. The change is read again in the bytes of the file,
//! the lines picked are found in it, and what `git apply` gets is made from there, as `git add -p`
//! makes it. When they are not there any more nothing is changed.

use super::held_files::HELD;
use super::*;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// What is done with the lines picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineAction {
    Stage,
    Unstage,
    Discard,
}

impl LineAction {
    fn nothing_done(self) -> &'static str {
        match self {
            Self::Stage => "Nothing was staged",
            Self::Unstage => "Nothing was unstaged",
            Self::Discard => "Nothing was discarded",
        }
    }

    /// The kind of the lines that are in the version the action leaves alone: the file for a stage,
    /// `HEAD` for an unstage, the index for a discard. While that version is the same ([`Diff::same_ids`])
    /// so are their numbers there, however many lines the same action took since the diff was drawn.
    fn still(self) -> Kind {
        match self {
            Self::Stage => Kind::Added,
            Self::Unstage | Self::Discard => Kind::Removed,
        }
    }
}

/// The lines picked in the diff of a file on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedLines {
    pub action: LineAction,
    pub file: FileChange,
    /// The diff shown, as git gave it.
    diff: Arc<[u8]>,
    /// `(hunk, line)`, counted from 0 and without the `\ No newline at end of file` lines.
    lines: Picked,
    /// By hunk, the rows it is shown in ([`Self::shown_side_by_side`], [`Self::shown_unified`]).
    rows: Vec<Rows>,
    side_by_side: bool,
}

/// A hunk, and its lines from the top row down; `None` for a row shown unchanged because only whitespace
/// changed in it (`text_diff::HiddenWhitespaceMap`).
pub type Rows = (usize, Vec<Option<usize>>);

type Picked = HashSet<(usize, usize)>;

impl PickedLines {
    /// The lines `lines` of `diff`: `None` when none of them is added or removed.
    pub fn of_lines(
        action: LineAction,
        file: &FileChange,
        diff: impl Into<Arc<[u8]>>,
        lines: &HashSet<(usize, usize)>,
    ) -> Option<Self> {
        Self::of(action, file, diff.into(), |at| lines.contains(&at))
    }

    /// The hunk number `hunk` of `diff`, from 0: `None` when there is none.
    pub fn of_hunk(
        action: LineAction,
        file: &FileChange,
        diff: impl Into<Arc<[u8]>>,
        hunk: usize,
    ) -> Option<Self> {
        Self::of(action, file, diff.into(), |(at, _)| at == hunk)
    }

    fn of(
        action: LineAction,
        file: &FileChange,
        diff: Arc<[u8]>,
        picked: impl Fn((usize, usize)) -> bool,
    ) -> Option<Self> {
        let mut lines = HashSet::new();
        for (hunk, read) in Diff::read(&diff).hunks.iter().enumerate() {
            for (line, read) in read.lines.iter().enumerate() {
                if read.kind != Kind::Context && picked((hunk, line)) {
                    lines.insert((hunk, line));
                }
            }
        }
        (!lines.is_empty()).then(|| Self {
            action,
            file: file.clone(),
            diff,
            lines,
            rows: Vec::new(),
            side_by_side: false,
        })
    }

    /// The rows the lines were picked in, side by side: for each hunk they are in, the left line of a row
    /// before the right one. A line of a hunk picked in part goes where its row is. Without them the lines
    /// are paired as [`inline_block_diff`] pairs them.
    ///
    /// [`inline_block_diff`]: crate::inline_diff::inline_block_diff
    pub fn shown_side_by_side(mut self, rows: Vec<Rows>) -> Self {
        self.rows = rows;
        self.side_by_side = true;
        self
    }

    /// The rows of a unified view that hides changes of whitespace: the lines between two rows shown
    /// unchanged are paired among themselves, so none goes past a line seen above or below it.
    pub fn shown_unified(mut self, rows: Vec<Rows>) -> Self {
        self.rows = rows;
        self.side_by_side = false;
        self
    }

    /// The place of each line of `diff`, the one shown, among the rows of its hunk.
    fn places(&self, diff: &Diff) -> Vec<((usize, usize), usize)> {
        let mut places = Vec::new();
        for (number, rows) in &self.rows {
            let Some(hunk) = diff.hunks.get(*number) else {
                continue;
            };
            let shown: HashSet<usize> = rows.iter().flatten().copied().collect();
            let hidden = |kind: Kind| {
                let lines = hunk.lines.iter().enumerate();
                lines
                    .filter(move |(_, line)| line.kind == kind)
                    .map(|(at, _)| at)
                    .filter(|at| !shown.contains(at))
            };
            let (mut removed, mut added) = (hidden(Kind::Removed), hidden(Kind::Added));
            let mut order = Vec::with_capacity(hunk.lines.len());
            // In the unified view, the changed lines since the last row that did not change.
            let mut since: Vec<usize> = Vec::new();
            let paired_since = |since: &mut Vec<usize>| {
                let lines = std::mem::take(since);
                let of = |kind: Kind| {
                    lines
                        .iter()
                        .copied()
                        .filter(move |at| hunk.lines[*at].kind == kind)
                };
                let (old, new): (Vec<_>, Vec<_>) =
                    (of(Kind::Removed).collect(), of(Kind::Added).collect());
                paired(&hunk.lines, &old, &new)
            };
            for row in rows {
                match row {
                    Some(line)
                        if hunk.lines.get(*line).is_some_and(|read| {
                            !self.side_by_side && read.kind != Kind::Context
                        }) =>
                    {
                        since.push(*line);
                    }
                    Some(line) => {
                        order.extend(paired_since(&mut since));
                        order.push(*line);
                    }
                    None => {
                        order.extend(paired_since(&mut since));
                        order.extend(removed.next().into_iter().chain(added.next()));
                    }
                }
            }
            order.extend(paired_since(&mut since));
            let lines = order.into_iter().enumerate();
            places.extend(lines.map(|(place, line)| ((*number, line), place)));
        }
        places
    }
}

/// Stages, unstages or discards the lines picked. An error leaves the index and the file as they were.
pub fn apply_picked_lines(root: &str, picked: &PickedLines) -> AppResult<()> {
    let (action, path) = (picked.action, picked.file.path.as_str());
    let nothing_done = action.nothing_done();
    if action == LineAction::Unstage {
        // With a branch git can't read every file looks new: a hunk would be the whole file, out of the index.
        commit_checked_out(root, nothing_done)?;
    }
    let source = match action {
        LineAction::Unstage => DiffSource::Staged,
        LineAction::Stage | LineAction::Discard => DiffSource::Unstaged,
    };
    let bytes = super::diff::diff_for_lines(root, &source, &picked.file)?;
    let now = Diff::read(&bytes);
    if action == LineAction::Discard {
        refuse_a_repository(root, path, &now)?;
    }
    // A renamed file with enough of it unstaged is two files again: other changes than those shown.
    if now.sections > 1 && picked.file.old_path.is_none() {
        return Err(AppError::Refused(format!(
            "{nothing_done}. {LINES_OF_TWO_KINDS}"
        )));
    }
    let shown = Diff::read(&picked.diff);
    let changed = || {
        AppError::Refused(format!(
            "{nothing_done}: '{path}' changed since its changes were read. They are shown again: \
             choose the lines again."
        ))
    };
    let found = find_again(&shown, &picked.lines, &now, action).ok_or_else(changed)?;
    let lines: Picked = found
        .iter()
        .filter(|(shown, _)| picked.lines.contains(shown))
        .map(|(_, now)| *now)
        .collect();
    // Each line in the order of the rows, where the hunks are picked in part.
    let rows = (!picked.rows.is_empty()).then(|| {
        let places = picked.places(&shown).into_iter();
        places
            .filter_map(|(line, place)| Some((*found.get(&line)?, place)))
            .collect()
    });
    // Another click since paired them otherwise: where the rows are now, only the diff read again says.
    let orders = in_rows(&now, &lines, rows.as_ref()).ok_or_else(changed)?;
    if now.link && !now.all_picked(&lines, |_| true) {
        return Err(AppError::Refused(format!(
            "{nothing_done}: '{path}' is a symbolic link, which leads to one place: choose the whole \
             hunk."
        )));
    }
    let mode_of_new = |mode: &str| {
        // Read as two files, `git diff` says the bit of the disk where `git add` would not.
        let counts = crate::git::inproc::executable_bit_counts(root).unwrap_or(true);
        if mode == "100755" && picked.file.status == "?" && !counts {
            "100644".to_string()
        } else {
            mode.to_string()
        }
    };
    let Some(patch) = patch_of(&now, path, &lines, &orders, action, mode_of_new) else {
        return Ok(());
    };
    match action {
        LineAction::Stage | LineAction::Unstage => {
            git_exec_stdin_raw(root, &own_apply(&["--cached"]), &patch).map(drop)
        }
        LineAction::Discard => {
            // The file is as it was when git fails, whatever git had already made of it.
            let mut held = super::held_files::hold(root, &[PathBuf::from(path)], nothing_done)?;
            super::held_files::applying(&mut held, nothing_done, || {
                git_exec_stdin_raw(root, &own_apply(&[]), &patch).map(drop)
            })
            .map_err(|failed| failed.error)
        }
    }
}

/// `git apply` of a patch CtrlGit made, read from the standard input, with `flags`: its bytes as they
/// are, whatever `apply.whitespace` and `apply.ignoreWhitespace` say (they are for the patches the user
/// is given). Every `git apply` but those of a user's patch goes through here
/// (`tests/patches_keep_their_bytes.rs`).
pub(super) fn own_apply<'a>(flags: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["-c", HELD, "apply"];
    args.extend(flags);
    args.extend(["--whitespace=nowarn", "--no-ignore-whitespace", "-"]);
    args
}

/// A discard of the lines of a gitlink (a submodule's entry, or an embedded repository's: a
/// `Subproject commit <id>` line) is refused: `git apply --reverse` of one exits 0 and leaves the
/// repository at its commit, so the discard would be said done while nothing changed (code
/// review 2026-11-25, M24). The diff view offers no hunk buttons for one ([`is_gitlink_diff`]);
/// this keeps any other way from saying it. Only a change whose every line is such a commit
/// (`-dirty` after it when there is work inside), on a folder that is a repository: a text file with
/// such lines is discarded as any other.
fn refuse_a_repository(root: &str, path: &str, diff: &Diff) -> AppResult<()> {
    let mut changed = diff
        .hunks
        .iter()
        .flat_map(|hunk| &hunk.lines)
        .filter(|line| line.kind != Kind::Context)
        .peekable();
    if changed.peek().is_none()
        || !changed.all(|line| is_commit_line(&String::from_utf8_lossy(line.text)))
        || !Path::new(root).join(path).join(".git").exists()
    {
        return Ok(());
    }
    Err(AppError::Refused(format!(
        "Nothing was discarded: '{path}' is a repository recorded at a commit (a submodule, or an \
         embedded repository), and its change is the commit it is at, not lines. Discard \
         Submodule Changes\u{2026} puts a submodule back; in an embedded repository, check out \
         the commit recorded"
    )))
}

/// `line` (without its `+`, `-` or ` `) is a gitlink's line in a diff, `Subproject commit <id>`,
/// with `-dirty` after the id when the repository has work inside.
pub(super) fn is_commit_line(line: &str) -> bool {
    line.strip_prefix("Subproject commit ").is_some_and(|id| {
        let id = id.trim_end();
        let id = id.strip_suffix("-dirty").unwrap_or(id);
        matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Context,
    Removed,
    Added,
}

/// A line of a hunk, without its marker and its `\n`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Line<'a> {
    pub(super) kind: Kind,
    pub(super) text: &'a [u8],
    /// `false` for the last line of a file with no line break at its end.
    ended: bool,
    /// Its number in the old and in the new version, from 1: in the one it is not in, the number of
    /// the line after it.
    old: usize,
    new: usize,
}

impl Line<'_> {
    fn same_text(&self, other: &Line) -> bool {
        self.text == other.text && self.ended == other.ended
    }

    /// Its number in the version `action` leaves alone.
    fn still_at(&self, action: LineAction) -> usize {
        match action {
            LineAction::Stage => self.new,
            LineAction::Unstage | LineAction::Discard => self.old,
        }
    }
}

pub(super) struct Hunk<'a> {
    /// Its first line in each version, from 1; of an empty side, the line it would be.
    pub(super) old: usize,
    new: usize,
    pub(super) lines: Vec<Line<'a>>,
}

/// The diff of one file, borrowed from its bytes.
#[derive(Default)]
pub(super) struct Diff<'a> {
    /// `diff --git` headers: two for a file that became a link.
    pub(super) sections: usize,
    /// The mode of a file the change creates, or deletes.
    created: Option<String>,
    deleted: Option<String>,
    pub(super) link: bool,
    /// The blobs of the two versions, cut as git cuts them.
    ids: Option<(String, String)>,
    pub(super) hunks: Vec<Hunk<'a>>,
}

impl<'a> Diff<'a> {
    /// Lines end at `\n` only: a `\r` before it is the file's. What a hunk holds is told by the
    /// counts of its header, so a line of the file that looks like a header is a line.
    pub(super) fn read(diff: &'a [u8]) -> Self {
        let mut read = Self::default();
        let (mut old_left, mut new_left) = (0usize, 0usize);
        let (mut old, mut new) = (0, 0);
        let body = diff.strip_suffix(b"\n").unwrap_or(diff);
        for line in body.split(|byte| *byte == b'\n') {
            if line.starts_with(b"\\") {
                if let Some(last) = read.hunks.last_mut().and_then(|hunk| hunk.lines.last_mut()) {
                    last.ended = false;
                }
                continue;
            }
            if old_left == 0 && new_left == 0 {
                if let Some(((old_at, old_count), (new_at, new_count))) = hunk_header(line) {
                    (old, new, old_left, new_left) = (old_at, new_at, old_count, new_count);
                    read.hunks.push(Hunk {
                        old,
                        new,
                        lines: Vec::new(),
                    });
                } else {
                    read.header(line);
                }
                continue;
            }
            let (kind, text) = match line.first() {
                Some(b'+') => (Kind::Added, &line[1..]),
                Some(b'-') => (Kind::Removed, &line[1..]),
                Some(b' ') => (Kind::Context, &line[1..]),
                // `diff.suppressBlankEmpty`.
                _ => (Kind::Context, line),
            };
            if let Some(hunk) = read.hunks.last_mut() {
                hunk.lines.push(Line {
                    kind,
                    text,
                    ended: true,
                    old,
                    new,
                });
            }
            if kind != Kind::Added {
                old += 1;
                old_left = old_left.saturating_sub(1);
            }
            if kind != Kind::Removed {
                new += 1;
                new_left = new_left.saturating_sub(1);
            }
        }
        read
    }

    fn header(&mut self, line: &[u8]) {
        let line = String::from_utf8_lossy(line);
        if line.starts_with("diff ") {
            // With a name in it, which may end as the mode of a link does.
            self.sections += 1;
            return;
        }
        if let Some(mode) = line.strip_prefix("new file mode ") {
            self.created = Some(mode.to_string());
        } else if let Some(mode) = line.strip_prefix("deleted file mode ") {
            self.deleted = Some(mode.to_string());
        } else if let Some(index) = line.strip_prefix("index ") {
            let ids = index.split(' ').next().unwrap_or_default();
            self.ids = ids
                .split_once("..")
                .map(|(old, new)| (old.to_string(), new.to_string()));
        } else {
            return;
        }
        self.link |= line.ends_with(" 120000");
    }

    /// Whether the old and the new version of `other` are the same blobs, cut at a length git chooses; `None`
    /// when a diff does not say.
    fn same_ids(&self, other: &Diff) -> Option<(bool, bool)> {
        let same = |a: &str, b: &str| {
            let length = a.len().min(b.len());
            a[..length] == b[..length]
        };
        let (ours, theirs) = (self.ids.as_ref()?, other.ids.as_ref()?);
        Some((same(&ours.0, &theirs.0), same(&ours.1, &theirs.1)))
    }

    /// The blocks of changed lines of each hunk, in order, and whether each is of one kind.
    fn blocks(&self) -> Vec<Vec<(Range<usize>, bool)>> {
        let of = |read: &Hunk| {
            let mut blocks: Vec<(Range<usize>, bool)> = Vec::new();
            for (at, line) in read.lines.iter().enumerate() {
                if line.kind == Kind::Context {
                    continue;
                }
                match blocks.last_mut() {
                    Some((block, one_kind)) if block.end == at => {
                        block.end = at + 1;
                        *one_kind &= line.kind == read.lines[block.start].kind;
                    }
                    _ => blocks.push((at..at + 1, true)),
                }
            }
            blocks
        };
        self.hunks.iter().map(of).collect()
    }

    /// Whether `lines` has every changed line of the kinds `of`.
    fn all_picked(&self, lines: &Picked, of: impl Fn(Kind) -> bool) -> bool {
        self.hunks.iter().enumerate().all(|(hunk, read)| {
            read.lines.iter().enumerate().all(|(line, read)| {
                read.kind == Kind::Context || !of(read.kind) || lines.contains(&(hunk, line))
            })
        })
    }

    /// The lines at `lines`, and where they are.
    fn numbered(&self) -> impl Iterator<Item = ((usize, usize), &Line<'a>)> {
        self.hunks.iter().enumerate().flat_map(|(hunk, read)| {
            read.lines
                .iter()
                .enumerate()
                .map(move |(line, read)| ((hunk, line), read))
        })
    }
}

/// Where a hunk starts in the old and in the new version, and how many lines it has there: git gives an
/// empty side the line before.
type Side = (usize, usize);

fn hunk_header(line: &[u8]) -> Option<(Side, Side)> {
    let line = line.strip_prefix(b"@@ -")?;
    let mut parts = line.split(|byte| *byte == b' ');
    let side = |part: &[u8]| {
        let part = std::str::from_utf8(part).ok()?;
        let (at, count) = part.split_once(',').unwrap_or((part, "1"));
        let (at, count): Side = (at.parse().ok()?, count.parse().ok()?);
        Some((if count == 0 { at + 1 } else { at }, count))
    };
    let old = side(parts.next()?)?;
    let new = side(parts.next()?.strip_prefix(b"+")?)?;
    Some((old, new))
}

/// The part of `diff` that is the file copied, `diff` itself when it has none.
pub(super) fn section_of_the_copy(diff: &[u8]) -> &[u8] {
    let mut starts = Vec::new();
    let (mut old_left, mut new_left) = (0usize, 0usize);
    let (mut at, mut copy) = (0, None);
    for line in diff.split_inclusive(|byte| *byte == b'\n') {
        match line.first() {
            Some(b'\\') => {}
            first if (old_left, new_left) != (0, 0) => {
                old_left -= usize::from(first != Some(&b'+') && old_left > 0);
                new_left -= usize::from(first != Some(&b'-') && new_left > 0);
            }
            _ => {
                if let Some(((_, old), (_, new))) = hunk_header(line) {
                    (old_left, new_left) = (old, new);
                } else if line.starts_with(b"diff --git ") {
                    starts.push(at);
                } else if line.starts_with(b"copy to ") {
                    copy = starts.len().checked_sub(1);
                }
            }
        }
        at += line.len();
    }
    let Some(copy) = copy else {
        return diff;
    };
    let end = starts.get(copy + 1).copied().unwrap_or(diff.len());
    &diff[starts[copy]..end]
}

/// How many files, or versions of one, `diff` has a header for.
pub(super) fn sections(diff: &[u8]) -> usize {
    Diff::read(diff).sections
}

/// Whether each line of `text`, a diff read in another encoding, is the same line of `diff`: an encoding
/// that takes two bytes for a letter, or that switches, may take a line break or a marker for text.
pub(super) fn same_lines(diff: &[u8], text: &str) -> bool {
    let marker = |line: &[u8]| {
        line.first()
            .copied()
            .filter(|first| b"+- \\@".contains(first))
    };
    let mut bytes = diff.split(|byte| *byte == b'\n');
    let mut shown = text.as_bytes().split(|byte| *byte == b'\n');
    loop {
        match (bytes.next(), shown.next()) {
            (None, None) => return true,
            (Some(bytes), Some(shown)) if marker(bytes) == marker(shown) => {}
            _ => return false,
        }
    }
}

/// The lines of `now` that the changed lines of the hunks `lines` are in are: the same text at the same
/// place of the version the action leaves alone, which must be the one the diff was read from. Another
/// click of the same action since moved nothing there, so two quick ones on two blocks both find theirs.
/// `None` when it is another version (a file saved, a discard before a stage: a block like the one picked
/// could be at its place), when one of `lines` is not there, or it can't be told which one it is.
fn find_again<'a>(
    shown: &Diff<'a>,
    lines: &Picked,
    now: &Diff<'a>,
    action: LineAction,
) -> Option<HashMap<(usize, usize), (usize, usize)>> {
    // Or, when only that version changed (a log that grows), the other is the same and so are both numbers
    // of each line: a block moved into the place of the one picked has another in the other version.
    let by_both = match (shown.same_ids(now), action) {
        (None, _) => false,
        (Some((_, new)), LineAction::Stage) if new => false,
        (Some((old, _)), LineAction::Unstage | LineAction::Discard) if old => false,
        (Some((old, new)), _) if old || new => true,
        _ => return None,
    };
    let still = action.still();
    let stays = |line: &Line| line.kind == Kind::Context || line.kind == still;
    // The lines that version has, in order of their number, as the diff has them; and the others, by the
    // place they are at there and their text: equal ones are told apart by their order.
    let mut in_it = Vec::new();
    let mut beside: HashMap<(usize, &[u8], bool), Vec<(usize, usize)>> = HashMap::new();
    for (at, line) in now.numbered() {
        let number = line.still_at(action);
        if stays(line) {
            in_it.push((number, at, line));
        } else {
            let key = (number, line.text, line.ended);
            beside.entry(key).or_default().push(at);
        }
    }
    let line_at = |number: usize| {
        in_it
            .binary_search_by_key(&number, |(number, ..)| *number)
            .ok()
            .map(|found| (in_it[found].1, in_it[found].2))
    };
    // Whether these lines, a block of changes shown, are one now: lines removed and added of another beside
    // them would pair with theirs. Lines only added, or only removed, are in the order they have.
    let blocks_now = now.blocks();
    let is_a_block = |mut lines: Vec<(usize, usize)>| {
        lines.sort_unstable();
        let (Some(&(hunk, from)), Some(&(last_hunk, to))) = (lines.first(), lines.last()) else {
            return true;
        };
        let blocks = &blocks_now[hunk];
        let at = blocks.partition_point(|(block, _)| block.end <= from);
        hunk == last_hunk
            && blocks.get(at).is_some_and(|(block, one_kind)| {
                let whole = *block == (from..to + 1) && lines.len() == block.len();
                whole || *one_kind && block.contains(&to)
            })
    };
    let mut found = HashMap::with_capacity(lines.len());
    for (hunk, read) in shown.hunks.iter().enumerate() {
        let picked = |line: usize| lines.contains(&(hunk, line));
        if !(0..read.lines.len()).any(picked) {
            continue;
        }
        let mut shown_beside: HashMap<_, Vec<usize>> = HashMap::new();
        for (at, line) in read.lines.iter().enumerate() {
            let number = line.still_at(action);
            if !stays(line) {
                let key = (number, line.text, line.ended);
                shown_beside.entry(key).or_default().push(at);
                continue;
            }
            match line_at(number) {
                Some((_, there)) if !there.same_text(line) => return None,
                Some((_, there)) if picked(at) && there.kind != still => return None,
                None if picked(at) => return None,
                Some((there, now)) if now.kind == still => {
                    found.insert((hunk, at), there);
                }
                _ => {}
            }
        }
        for (key, equal) in shown_beside {
            match beside.get(&key).filter(|there| there.len() == equal.len()) {
                Some(there) => {
                    let both = equal.iter().zip(there);
                    found.extend(both.map(|(at, there)| ((hunk, *at), *there)));
                }
                // One less, or one more: which one it is can't be told.
                None if equal.iter().any(|at| picked(*at)) => return None,
                None => {}
            }
        }
        // The block of changes a line was picked in is all there: once some of its lines are staged, the
        // others are paired otherwise, and only the diff read again says where they go.
        let mut block = 0..0;
        for (at, line) in read.lines.iter().enumerate() {
            if line.kind != Kind::Context {
                block.end = at + 1;
                if at + 1 < read.lines.len() {
                    continue;
                }
            }
            if block.clone().any(picked) {
                let there: Option<Vec<_>> = block
                    .clone()
                    .map(|at| found.get(&(hunk, at)).copied())
                    .collect();
                if !is_a_block(there?) {
                    return None;
                }
            }
            block = at + 1..at + 1;
        }
    }
    let numbers = |diff: &Diff, at: &(usize, usize)| {
        let line = &diff.hunks[at.0].lines[at.1];
        (line.old, line.new)
    };
    if by_both {
        let in_place = |(before, after)| numbers(shown, before) == numbers(now, after);
        return found.iter().all(in_place).then_some(found);
    }
    // The version the action changes is another: by the same action on other lines, which leaves some of the
    // changes shown, in their order, and no other. After anything else (another program put a section like the
    // one picked in its place) the lines found may not be the ones picked: only the diff read again tells.
    let changes = |diff: &Diff<'a>| -> Vec<Line<'a>> {
        let lines = diff.numbered().map(|(_, line)| *line);
        lines.filter(|line| line.kind != Kind::Context).collect()
    };
    let same = |a: &Line, b: &Line| {
        a.kind == b.kind && a.still_at(action) == b.still_at(action) && a.same_text(b)
    };
    let (before, after) = (changes(shown), changes(now));
    let mut left = before.iter();
    let some_of_them = after.iter().all(|line| left.any(|shown| same(shown, line)));
    // Or all of them, and lines added since at the end of the file (a log that grows).
    let grew = || {
        let added = after.len().saturating_sub(before.len());
        let all = added > 0 && before.iter().zip(&after).all(|(a, b)| same(a, b));
        let end = now.hunks.last().map_or(&[][..], |hunk| &hunk.lines);
        let end = end.len().checked_sub(added).map(|at| &end[at..]);
        all && end.is_some_and(|end| !end.iter().any(stays))
    };
    (some_of_them || grew()).then_some(found)
}

/// The lines of each hunk in the order the patch has them. In a run of removed lines and the added lines
/// after it what is picked or left of a row goes where the row is, not after the rest of the run: the
/// place each line has in `rows`, `None` when one has none there; without `rows`, as [`inline_block_diff`]
/// pairs them.
///
/// [`inline_block_diff`]: crate::inline_diff::inline_block_diff
fn in_rows(
    diff: &Diff,
    picked: &Picked,
    rows: Option<&HashMap<(usize, usize), usize>>,
) -> Option<Vec<Vec<usize>>> {
    let hunks = diff.hunks.iter().enumerate();
    hunks
        .map(|(number, hunk)| hunk_in_rows(number, &hunk.lines, picked, rows))
        .collect()
}

fn hunk_in_rows(
    number: usize,
    lines: &[Line],
    picked: &Picked,
    rows: Option<&HashMap<(usize, usize), usize>>,
) -> Option<Vec<usize>> {
    let mut order = Vec::with_capacity(lines.len());
    let mut at = 0;
    while at < lines.len() {
        let run = |from: usize, kind: Kind| {
            from + lines[from..]
                .iter()
                .take_while(|line| line.kind == kind)
                .count()
        };
        let added = run(at, Kind::Removed);
        let end = run(added, Kind::Added);
        if end == at {
            order.push(at);
            at += 1;
            continue;
        }
        let of_the_run = || (at..end).filter(|line| picked.contains(&(number, *line)));
        // Picked whole, or not at all, the order changes nothing.
        if added == at || added == end || [0, end - at].contains(&of_the_run().count()) {
            order.extend(at..end);
        } else {
            order.extend(match rows {
                Some(rows) => as_shown(number, at..added, added..end, rows)?,
                None => {
                    let (old, new): (Vec<_>, Vec<_>) =
                        ((at..added).collect(), (added..end).collect());
                    paired(lines, &old, &new)
                }
            });
        }
        at = end;
    }
    Some(order)
}

/// The lines of a run in the order of the rows they are shown in: `None` when one is in none, or they are
/// not in the order the file has them.
fn as_shown(
    number: usize,
    removed: Range<usize>,
    added: Range<usize>,
    rows: &HashMap<(usize, usize), usize>,
) -> Option<Vec<usize>> {
    let run = removed.start..added.end;
    let mut order: Vec<(usize, usize)> = run
        .map(|line| Some((*rows.get(&(number, line))?, line)))
        .collect::<Option<_>>()?;
    order.sort_unstable();
    let lines = || order.iter().map(|(_, line)| *line);
    let in_order = lines().filter(|line| removed.contains(line)).is_sorted()
        && lines().filter(|line| added.contains(line)).is_sorted();
    in_order.then(|| lines().collect())
}

/// The lines `removed` and `added`, each changed one beside the one it was.
fn paired(lines: &[Line], removed: &[usize], added: &[usize]) -> Vec<usize> {
    let texts = |places: &[usize]| -> Vec<String> {
        let texts = places
            .iter()
            .map(|at| String::from_utf8_lossy(lines[*at].text));
        texts.map(|text| text.into_owned()).collect()
    };
    let (old, new) = (texts(removed), texts(added));
    let old: Vec<&str> = old.iter().map(String::as_str).collect();
    let new: Vec<&str> = new.iter().map(String::as_str).collect();
    let mut order = Vec::with_capacity(old.len() + new.len());
    let mut from = (0, 0);
    for to in crate::inline_diff::inline_block_diff(&old, &new, false).alignment {
        for row in 0..(to.0 - from.0).max(to.1 - from.1) {
            order.extend((from.0 + row < to.0).then(|| removed[from.0 + row]));
            order.extend((from.1 + row < to.1).then(|| added[from.1 + row]));
        }
        from = to;
    }
    order
}

/// The patch that makes the change `lines` of `diff` alone, or, for an unstage or a discard, that takes
/// it back: always the way it is applied, as older versions of git give a file made again by `git apply
/// --reverse` another permission. `None` when it changes nothing.
fn patch_of(
    diff: &Diff,
    path: &str,
    lines: &Picked,
    orders: &[Vec<usize>],
    action: LineAction,
    mode_of_new: impl Fn(&str) -> String,
) -> Option<Vec<u8>> {
    let staging = action == LineAction::Stage;
    // What the patch removes is the lines the version it changes has and the other has not.
    let removes = if staging { Kind::Removed } else { Kind::Added };
    // When some lines of a file that goes stay (part of a deletion staged, part of a new file unstaged
    // or discarded), it is changed.
    let (made, goes) = match staging {
        true => (&diff.created, &diff.deleted),
        false => (&diff.deleted, &diff.created),
    };
    let goes = goes
        .as_deref()
        .filter(|_| diff.all_picked(lines, |kind| kind == removes));
    let mut hunks = Vec::new();
    // How many lines the hunks before add, less those they remove.
    let mut grown = 0isize;
    for (at, hunk) in diff.hunks.iter().enumerate() {
        let mut kept: Vec<(Kind, &Line)> = Vec::new();
        for &line in &orders[at] {
            let read = &hunk.lines[line];
            let picked = lines.contains(&(at, line));
            kept.push(match read.kind {
                Kind::Context => (Kind::Context, read),
                kind if kind == removes && picked => (Kind::Removed, read),
                // It stays as it is.
                kind if kind == removes => (Kind::Context, read),
                _ if picked => (Kind::Added, read),
                _ => continue,
            });
        }
        if kept.iter().all(|(kind, _)| *kind == Kind::Context) {
            continue;
        }
        let kept = with_line_breaks(kept);
        let count = |side: Kind| {
            kept.iter()
                .filter(|line| line.kind == Kind::Context || line.kind == side)
                .count()
        };
        let (old_count, new_count) = (count(Kind::Removed), count(Kind::Added));
        // Where the hunk picked is, after the hunks before it: git looks there first, and so takes no
        // other that looks like it.
        let old = if staging { hunk.old } else { hunk.new };
        let new = old.saturating_add_signed(grown);
        grown += new_count as isize - old_count as isize;
        let side = |at: usize, count: usize| {
            let at = if count == 0 { at.saturating_sub(1) } else { at };
            format!("{at},{count}")
        };
        let (old, new) = (side(old, old_count), side(new, new_count));
        hunks.extend_from_slice(format!("@@ -{old} +{new} @@\n").as_bytes());
        for line in kept {
            hunks.push(match line.kind {
                Kind::Context => b' ',
                Kind::Removed => b'-',
                Kind::Added => b'+',
            });
            hunks.extend_from_slice(line.text);
            hunks.extend_from_slice(line.end);
        }
    }
    if hunks.is_empty() {
        return None;
    }
    let (old, new) = (patch_path("a/", path), patch_path("b/", path));
    let mut patch = format!("diff --git {old} {new}\n");
    if let Some(mode) = made {
        patch.push_str(&format!("new file mode {}\n", mode_of_new(mode)));
    }
    if let Some(mode) = goes {
        patch.push_str(&format!("deleted file mode {mode}\n"));
    }
    // The tab ends the name, as git writes one with a space in it.
    let side = |gone: bool, name: &str| match gone {
        true => "/dev/null\n".to_string(),
        false => format!("{name}\t\n"),
    };
    patch.push_str(&format!("--- {}", side(made.is_some(), &old)));
    patch.push_str(&format!("+++ {}", side(goes.is_some(), &new)));
    let mut patch = patch.into_bytes();
    patch.extend_from_slice(&hunks);
    Some(patch)
}

/// The patch that makes the file at `path`, as git stores it, `to` in place of `from`: every change at
/// its place, whatever looks like it elsewhere. `modes`: the permission too.
pub(super) fn whole_patch(
    path: &str,
    from: &[u8],
    to: &[u8],
    modes: Option<(&str, &str)>,
) -> AppResult<Vec<u8>> {
    let hunks = crate::git::inproc::hunks_between(from, to, 3)?;
    let diff = Diff::read(&hunks);
    let all: Picked = diff.numbered().map(|(at, _)| at).collect();
    let mode = |mode: &str| mode.to_string();
    let action = LineAction::Stage;
    let orders = in_rows(&diff, &all, None).unwrap_or_default();
    let patch = patch_of(&diff, path, &all, &orders, action, mode).unwrap_or_default();
    let Some((old, new)) = modes else {
        return Ok(patch);
    };
    let (a, b) = (patch_path("a/", path), patch_path("b/", path));
    let header = format!("diff --git {a} {b}\n");
    let rest = patch.strip_prefix(header.as_bytes()).unwrap_or_default();
    let mut with_mode = format!("{header}old mode {old}\nnew mode {new}\n").into_bytes();
    with_mode.extend_from_slice(rest);
    Ok(with_mode)
}

/// A line of a patch: its text, and what follows it.
struct PatchLine<'a> {
    kind: Kind,
    text: &'a [u8],
    end: &'static [u8],
}

const ENDED: &[u8] = b"\n";
const NOT_ENDED: &[u8] = b"\n\\ No newline at end of file\n";

/// `lines` as the patch has them. A last line with no line break that is not the last one any more, in
/// what the patch makes, takes one, as the lines around it end: else the next line would be joined to it.
fn with_line_breaks<'a>(lines: Vec<(Kind, &Line<'a>)>) -> Vec<PatchLine<'a>> {
    let last = lines.iter().rposition(|(kind, _)| *kind != Kind::Removed);
    let crlf = lines
        .iter()
        .rev()
        .find(|(_, line)| line.ended)
        .is_some_and(|(_, line)| line.text.ends_with(b"\r"));
    let mut out = Vec::with_capacity(lines.len() + 1);
    for (at, (kind, line)) in lines.iter().enumerate() {
        let text = line.text;
        let mut put = |kind: Kind, end: &'static [u8]| out.push(PatchLine { kind, text, end });
        if line.ended {
            put(*kind, ENDED);
        } else if *kind == Kind::Removed || Some(at) == last {
            put(*kind, NOT_ENDED);
        } else {
            if *kind == Kind::Context {
                put(Kind::Removed, NOT_ENDED);
            }
            let crlf = crlf && !text.ends_with(b"\r");
            put(Kind::Added, if crlf { b"\r\n" } else { ENDED });
        }
    }
    out
}

/// A path in the header of a patch as git writes it: between double quotes, with C escapes, when
/// it has a tab, a newline, another control character, a double quote or a backslash; as it is
/// otherwise. Unquoted, `git apply` reads a name only up to a tab, so `a\tb.txt` became `a`.
pub(super) fn patch_path(prefix: &str, path: &str) -> String {
    if !path
        .chars()
        .any(|c| c.is_control() || c == '"' || c == '\\')
    {
        return format!("{prefix}{path}");
    }
    let mut quoted = format!("\"{prefix}");
    for c in path.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\t' => quoted.push_str("\\t"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            c if c.is_control() => {
                let mut bytes = [0; 4];
                for byte in c.encode_utf8(&mut bytes).bytes() {
                    quoted.push_str(&format!("\\{byte:03o}"));
                }
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// The patch of the lines `picked` of `diff`, for the tests of its form.
#[cfg(test)]
pub(super) fn patch_of_text(
    diff: &str,
    path: &str,
    picked: impl Fn((usize, usize)) -> bool,
    action: LineAction,
) -> Option<String> {
    let file = FileChange {
        status: "M".to_string(),
        path: path.to_string(),
        old_path: None,
    };
    let picked = PickedLines::of(action, &file, Arc::from(diff.as_bytes()), picked)?;
    let mode = |mode: &str| mode.to_string();
    let diff = Diff::read(&picked.diff);
    let orders = in_rows(&diff, &picked.lines, None)?;
    let patch = patch_of(&diff, path, &picked.lines, &orders, action, mode)?;
    Some(String::from_utf8(patch).expect("a patch of text"))
}
