//! A change that fits more than one place of a file. `git apply` takes the first place that looks like the
//! one the patch was made at, and says nothing: in a file of blocks alike (YAML, JSON, tests) a change
//! landed in another one (RESTOREFILE-1, STASHSAVE-4 of the search for lost work). When the block to
//! change is there once, before and now, and nothing around it changed meanwhile, its place is certain and
//! `git apply` is enough. When it is not, a stashed change is merged as `git stash apply` merges it (`git
//! merge-tree`, the same engine), a staged one is taken away from the file line by line, and what comes out
//! is written at the exact place.

use super::picked_lines::{Diff, Kind, own_apply, whole_patch};
use super::preview::{MERGE_TREE_GIT, merge_tree};
use super::working_tree_guard::{InPlace, in_place};
use super::*;
use crate::git::inproc;
use std::collections::HashMap;
use std::ops::Range;

/// A file, the change a stash has of it (`base` to `theirs`, two blobs), and what it is now.
struct Changed {
    path: String,
    base: String,
    theirs: String,
    /// As git stores it.
    ours: Vec<u8>,
}

/// A file with changes both staged and not, whose staged one fits more than one place.
struct StagedTwin {
    path: String,
    /// As it is, and without the staged change: `None` where the two clash.
    now: Vec<u8>,
    left: Option<Vec<u8>>,
    /// The permission staged and the one before, when it changed.
    modes: Option<(String, String)>,
}

/// Whether the blocks `diff` changes, of `base`, are each exactly once in it and in `now`, and in `now`
/// where they were: nothing in them changed since. A copy of a block that was then changed is there once
/// too, and is another one. `\r` before a line break doesn't count: `git apply` converts the file.
fn places_are_certain(diff: &Diff, base: &[u8], now: &[u8]) -> bool {
    let (base, now) = (with_lf(base), with_lf(now));
    let (in_base, in_now) = (Lines::of(&base), Lines::of(&now));
    let changes = inproc::changed_ranges(&base, &now);
    diff.hunks.iter().all(|hunk| {
        let from = hunk.old - 1;
        let lines = hunk.lines.iter().filter(|line| line.kind != Kind::Added);
        let block: Vec<&[u8]> = lines
            .map(|line| line.text.strip_suffix(b"\r").unwrap_or(line.text))
            .collect();
        if block.is_empty() {
            // Nothing to look for: a file that was empty.
            return now.is_empty();
        }
        let to = from + block.len();
        // The changes since, in order: those before the block move it, one in it makes it another.
        let above = changes.partition_point(|(old, _)| old.end <= from);
        let touched = changes.get(above).is_some_and(|(old, _)| old.start < to);
        let moved = above.checked_sub(1).map_or(0, |last| {
            let (old, new) = &changes[last];
            new.end as isize - old.end as isize
        });
        let Some(there) = from.checked_add_signed(moved) else {
            return false;
        };
        // `git apply` takes a block at an end of the file for one that has to be there.
        let at_the_ends = (from > 0 || there == 0)
            && (to < in_base.lines.len() || there + block.len() == in_now.lines.len());
        !touched
            && at_the_ends
            && in_base.only_place_of(&block) == Some(from)
            && in_now.only_place_of(&block) == Some(there)
    })
}

fn with_lf(text: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    if !text.contains(&b'\r') {
        return text.into();
    }
    let lines = text.split_inclusive(|byte| *byte == b'\n');
    lines
        .flat_map(|line| match line.strip_suffix(b"\r\n") {
            Some(line) => [line, b"\n"],
            None => [line, b""],
        })
        .collect::<Vec<_>>()
        .concat()
        .into()
}

/// `now` with the change from `before` to `after` made to it, `now` being `before` changed otherwise; `None`
/// where the two touch the same lines (the same change too: the lines taken away may be somewhere else now),
/// or meet where which is above can't be told. Two changes side by side do not clash.
fn with_the_change(before: &[u8], after: &[u8], now: &[u8]) -> Option<Vec<u8>> {
    let lines = |text: &'_ [u8]| -> Vec<Vec<u8>> {
        let lines = text.split_inclusive(|byte| *byte == b'\n');
        lines.map(<[u8]>::to_vec).collect()
    };
    let (old, new, there) = (lines(before), lines(after), lines(now));
    let theirs = inproc::changed_ranges(before, after);
    let ours = inproc::changed_ranges(before, now);
    let mut out: Vec<&[u8]> = Vec::with_capacity(there.len() + new.len());
    let (mut at, mut their, mut our) = (0, theirs.iter().peekable(), ours.iter().peekable());
    loop {
        // The next change of the two, an addition before a change of the lines it comes before.
        let key = |change: &(Range<usize>, Range<usize>)| (change.0.start, change.0.end);
        let take_theirs = match (their.peek(), our.peek()) {
            (None, None) => break,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (Some(a), Some(b)) => {
                // Lines added where the other change ends or begins, which adds some too: whose come first?
                let adds = |change: &(Range<usize>, Range<usize>)| change.1.len() > change.0.len();
                let only_adds = a.0.is_empty() || b.0.is_empty();
                let meet = a.0.start <= b.0.end && b.0.start <= a.0.end;
                let overlap = a.0.start < b.0.end && b.0.start < a.0.end;
                if overlap || meet && only_adds && adds(a) && adds(b) {
                    return None;
                }
                key(a) < key(b)
            }
        };
        let (change, from) = match take_theirs {
            true => (their.next()?, &new),
            false => (our.next()?, &there),
        };
        out.extend(old[at..change.0.start].iter().map(Vec::as_slice));
        out.extend(from[change.1.clone()].iter().map(Vec::as_slice));
        at = change.0.end;
    }
    out.extend(old[at..].iter().map(Vec::as_slice));
    // A last line with no line break that is not the last any more takes one, as the others end.
    let last = out.len().saturating_sub(1);
    let ended = |line: &&&[u8]| line.ends_with(b"\n");
    let around: Vec<&[u8]> = there.iter().chain(&old).map(Vec::as_slice).collect();
    let crlf = out.iter().rev().find(ended).or(around.iter().find(ended));
    let end: &[u8] = match crlf.is_some_and(|line| line.ends_with(b"\r\n")) {
        true => b"\r\n",
        false => b"\n",
    };
    let mut text = Vec::new();
    for (at, line) in out.into_iter().enumerate() {
        text.extend_from_slice(line);
        if at < last && !line.ends_with(b"\n") {
            text.extend_from_slice(end);
        }
    }
    Some(text)
}

/// The lines of a file, without their `\n`, and where each is.
struct Lines<'a> {
    lines: Vec<&'a [u8]>,
    places: HashMap<&'a [u8], Vec<usize>>,
}

impl<'a> Lines<'a> {
    fn of(text: &'a [u8]) -> Self {
        let text = text.strip_suffix(b"\n").unwrap_or(text);
        let lines: Vec<&[u8]> = text.split(|byte| *byte == b'\n').collect();
        let mut places: HashMap<&[u8], Vec<usize>> = HashMap::new();
        for (at, line) in lines.iter().enumerate() {
            places.entry(line).or_default().push(at);
        }
        Self { lines, places }
    }

    /// Where `block` starts, when it is there once: looked for at its rarest line.
    fn only_place_of(&self, block: &[&[u8]]) -> Option<usize> {
        let rarest = block
            .iter()
            .enumerate()
            .map(|(at, line)| (at, self.places.get(line)))
            .min_by_key(|(_, places)| places.map_or(0, Vec::len))?;
        let (at, Some(places)) = rarest else {
            return None;
        };
        let mut found = places.iter().filter_map(|place| {
            let start = place.checked_sub(at)?;
            (self.lines.get(start..start + block.len())? == block).then_some(start)
        });
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }
}

/// Whether this git merges without touching the files (2.38). Without it `git apply` decides, as before.
fn can_be_merged(root: &str) -> bool {
    super::replay::git_version(root)
        .is_some_and(|(major, minor, _)| (major, minor) >= MERGE_TREE_GIT)
}

/// What [`merged`] gives.
struct Merged {
    /// The file, with conflict markers in it when the two changes clash.
    text: Vec<u8>,
    clash: bool,
    /// The blob of what the file is now.
    ours: String,
}

/// The change of a file merged into what it is now, as `git stash apply` merges it, its `merge=` attribute
/// included. Some twelve git processes.
fn merged(root: &str, file: &Changed) -> AppResult<Merged> {
    let args = ["hash-object", "-w", "--stdin", "--no-filters"];
    let now = git_exec_stdin_raw(root, &args, &file.ours)?
        .trim()
        .to_string();
    // Trees of this file alone.
    let scratch = super::patch::ScratchIndex::empty(&index_file(root)?);
    let scratch = scratch.0.to_string_lossy().into_owned();
    let env = [("GIT_INDEX_FILE", scratch.as_str())];
    let commit = |blob: &str, parent: Option<&str>| -> AppResult<String> {
        let entry = format!("100644 {blob}\t{}\0", file.path);
        let args = [WHOLE_INDEX, &["update-index", "-z", "--index-info"]].concat();
        crate::git::exec::git_exec_stdin_env(root, &args, &entry, &env)?;
        let tree = git_exec_env(root, &[WHOLE_INDEX, &["write-tree"]].concat(), &env)?;
        // Of no one, and never referred to: git collects it.
        let parent = parent.map_or_else(String::new, |parent| format!("parent {parent}\n"));
        let who = "CtrlGit <ctrlgit> 0 +0000";
        let text = format!(
            "tree {}\n{parent}author {who}\ncommitter {who}\n\nmerged to find a place\n",
            tree.trim()
        );
        let args = ["hash-object", "-w", "-t", "commit", "--stdin"];
        Ok(git_exec_stdin(root, &args, &text)?.trim().to_string())
    };
    let base = commit(&file.base, None)?;
    let ours = commit(&now, Some(&base))?;
    let theirs = commit(&file.theirs, Some(&base))?;
    let (tree, clash) = merge_tree(root, None, &ours, &theirs)?;
    let blob = format!("{tree}:{}", file.path);
    let text = git_exec_bytes(root, &["cat-file", "blob", &blob])?;
    let clash = clash.contains(&file.path);
    let sides = [("<<<<<<<", &ours), ("|||||||", &base), (">>>>>>>", &theirs)];
    Ok(Merged {
        text: if clash {
            with_names(&text, sides)
        } else {
            text
        },
        clash,
        ours: now,
    })
}

/// Before a command that writes a scratch index: no part of it shared, which would stay behind.
const WHOLE_INDEX: &[&str] = &["-c", "core.splitIndex=false"];

fn index_file(root: &str) -> AppResult<PathBuf> {
    let index = git_exec(root, &["rev-parse", "--git-path", "index"])?;
    Ok(super::patch::in_repository(root, Path::new(index.trim())))
}

/// Conflict markers with the names `git apply --3way` gives the sides, in place of the commits merged.
fn with_names(text: &[u8], sides: [(&str, &String); 3]) -> Vec<u8> {
    let names = ["ours", "base", "theirs"];
    let mut out = Vec::with_capacity(text.len());
    for line in text.split_inclusive(|byte| *byte == b'\n') {
        let named = sides
            .iter()
            .zip(names)
            .find_map(|((marker, commit), name)| {
                // `||||||| <short id>` for the base.
                let after = line.strip_prefix(marker.as_bytes())?.strip_prefix(b" ")?;
                let id = after.trim_ascii_end();
                let is_it = id.len() >= 4 && commit.as_bytes().starts_with(id);
                is_it.then(|| {
                    [marker.as_bytes(), b" ", name.as_bytes(), &after[id.len()..]].concat()
                })
            });
        out.extend_from_slice(named.as_deref().unwrap_or(line));
    }
    out
}

/// Where the change of one file goes ([`place`]).
pub(super) enum Placed {
    /// `git apply` puts it there: its blocks are there once each, where they were, or this git can't merge
    /// it (`can_merge` false), or there is nothing to merge it with.
    AsItIs { can_merge: bool },
    /// The patch of what the merge gives, at its place.
    At(Vec<u8>),
    /// It clashes with what the file is now.
    Clash(Clash),
}

/// A file left in conflict: what to write, and the mode and the blob of its three versions.
pub(super) struct Clash {
    patch: Vec<u8>,
    path: String,
    base: (String, String),
    ours: String,
    theirs: (String, String),
}

impl Clash {
    /// Leaves the conflict to resolve, as `git stash apply` does: the markers in the file, its versions in
    /// the index, `rerere` told. The file has to be as it is in the index, as for git: else what was not
    /// staged would be under the markers alone.
    pub(super) fn leave(&self, root: &str, nothing_done: &str) -> AppResult<()> {
        let pathspec = format!(":(literal){}", self.path);
        let listed = git_exec(root, &["ls-files", "-s", "--", &pathspec])?;
        let mut words = listed.split([' ', '\t']);
        let (mode, id) = (words.next().unwrap_or_default(), words.next());
        if id != Some(self.ours.as_str()) {
            let why = match id {
                Some(_) => "it has changes that are not staged. Stage or stash them",
                None => "it is not in the index. Stage it",
            };
            return Err(AppError::GitError(format!(
                "The stashed changes of '{}' do not apply to the file as it is now: they clash with it, \
                 and {why}, then apply the file again.",
                self.path
            )));
        }
        let none = "0".repeat(self.ours.len());
        let mut entries = format!("0 {none}\t{}\0", self.path);
        let ours = (mode.to_string(), self.ours.clone());
        for (stage, (mode, id)) in (1..).zip([&self.base, &ours, &self.theirs]) {
            entries.push_str(&format!("{mode} {id} {stage}\t{}\0", self.path));
        }
        let mut held = super::held_files::hold(root, &[PathBuf::from(&self.path)], nothing_done)?;
        super::held_files::applying(&mut held, nothing_done, || {
            // Empty for a file git does not merge (`-merge`): it stays as it is, in conflict.
            if !self.patch.is_empty() {
                git_exec_stdin_raw(root, &own_apply(&[]), &self.patch)?;
            }
            git_exec_stdin(root, &["update-index", "-z", "--index-info"], &entries).map(drop)
        })
        .map_err(|failed| failed.error)?;
        if let Err(error) = super::conflict::rerere_run(root) {
            log::warn!("git rerere after the conflict of a stashed file: {error}");
        }
        Ok(())
    }
}

/// Where the change of the file at `path` that `patch` makes goes (`git diff-tree -p --full-index`, of that
/// file alone). No git process when it is certain, unless `by_merging`: `git apply` refused it there.
pub(super) fn place(root: &str, path: &str, patch: &[u8], by_merging: bool) -> AppResult<Placed> {
    let diff = Diff::read(patch);
    let header = String::from_utf8_lossy(patch);
    let header = || header.lines().take_while(|line| !line.starts_with("@@"));
    let after = |start: &str| header().find_map(|line| line.strip_prefix(start));
    // `index <id>..<id> <mode>`, or without the mode when it changed.
    let index = after("index ").unwrap_or_default();
    let (ids, mode) = index.split_once(' ').unwrap_or((index, "100644"));
    let modes = after("old mode ").zip(after("new mode "));
    let one_side = after("new file mode ").or(after("deleted file mode "));
    let alone = Placed::AsItIs { can_merge: false };
    let (Some((base, theirs)), 1, false, None) =
        (ids.split_once(".."), diff.sections, diff.link, one_side)
    else {
        return Ok(alone);
    };
    let on_disk = std::fs::symlink_metadata(Path::new(root).join(path));
    if diff.hunks.is_empty() || !on_disk.is_ok_and(|meta| meta.is_file()) || !can_be_merged(root) {
        return Ok(alone);
    }
    let (before, ours) = (blobs(root, &[base])?, file_as_stored(root, path)?);
    if !by_merging && places_are_certain(&diff, &before[0], &ours) {
        return Ok(Placed::AsItIs { can_merge: true });
    }
    let file = Changed {
        path: path.to_string(),
        base: base.to_string(),
        theirs: theirs.to_string(),
        ours,
    };
    let merged = merged(root, &file)?;
    let clean = !merged.clash;
    if clean && merged.text == file.ours && modes.is_none() {
        return Err(AppError::Refused(format!(
            "Nothing was applied: '{path}' already has the stashed changes."
        )));
    }
    let patch = whole_patch(path, &file.ours, &merged.text, modes)?;
    if clean {
        return Ok(Placed::At(patch));
    }
    let (old, new) = modes.unwrap_or((mode, mode));
    Ok(Placed::Clash(Clash {
        patch,
        path: file.path,
        base: (old.to_string(), file.base),
        ours: merged.ours,
        theirs: (new.to_string(), file.theirs),
    }))
}

/// The file at `path` as git stores it, without a process when it can. Otherwise added to a copy of the
/// index: what git does with `\r\n` depends on the version there.
fn file_as_stored(root: &str, path: &str) -> AppResult<Vec<u8>> {
    if inproc::enabled() {
        match inproc::file_as_stored(root, path) {
            Ok(stored) => return Ok(stored),
            Err(e) => log::debug!("in-process read of {path} fell back to git: {e}"),
        }
    }
    let scratch = super::patch::ScratchIndex::copy_of(&index_file(root)?)?;
    let scratch = scratch.0.to_string_lossy().into_owned();
    let env = [("GIT_INDEX_FILE", scratch.as_str())];
    let pathspec = format!(":(literal){path}");
    let add = [WHOLE_INDEX, &["add", "-f", "--", &pathspec]].concat();
    git_exec_env(root, &add, &env)?;
    let listed = git_exec_env(root, &["ls-files", "-s", "--", &pathspec], &env)?;
    let id = listed.split(' ').nth(1).unwrap_or_default();
    git_exec_bytes(root, &["cat-file", "blob", id])
}

pub(super) fn blobs(root: &str, ids: &[&str]) -> AppResult<Vec<Vec<u8>>> {
    if inproc::enabled() {
        match inproc::blob_bytes(root, ids) {
            Ok(blobs) => return Ok(blobs),
            Err(e) => log::debug!("in-process read of blobs fell back to git: {e}"),
        }
    }
    ids.iter()
        .map(|id| git_exec_bytes(root, &["cat-file", "blob", id]))
        .collect()
}

/// The files whose staged change is not all that is in them, for *Stash Staged Changes Only*, which takes
/// it back from the files with `git apply`. One git process.
#[derive(Default)]
struct StagedAndNot {
    /// Changed in the last commit's version, and again since: [`staged_twins`] looks at them.
    changed: std::collections::HashSet<Vec<u8>>,
    /// The others too: new (a renamed one by its new name) and changed since, deleted since, or
    /// deleted from the index with a file there again. git takes back all of such a file, or nothing.
    all: Vec<String>,
}

fn staged_and_not(root: &str) -> AppResult<StagedAndNot> {
    let listed = git_exec_bytes(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=no",
            "--ignore-submodules=all",
            "--no-renames",
        ],
    )?;
    let entries = || listed.split(|byte| *byte == 0);
    let added: std::collections::HashSet<&[u8]> = entries()
        .filter_map(|entry| entry.strip_prefix(b"A")?.get(2..))
        .collect();
    // Whether one of the folders of `path` is a file or a link now, and staged.
    let staged_over = |path: &[u8]| {
        (path.iter().enumerate()).any(|(at, byte)| *byte == b'/' && added.contains(&path[..at]))
    };
    let mut found = StagedAndNot::default();
    for entry in entries() {
        let &[staged, not, b' ', ref path @ ..] = entry else {
            continue;
        };
        let name = String::from_utf8_lossy(path);
        // Not one seen through a link staged where its folder was: git takes the link away first. One that
        // is not staged stays, and git puts nothing back through it.
        let there = || match in_place(Path::new(root), &name) {
            InPlace::There => true,
            InPlace::Gone => false,
            InPlace::Hidden => !staged_over(path),
        };
        if staged == b' ' || (not == b' ' && !(staged == b'D' && there())) {
            continue;
        }
        if (staged, not) == (b'M', b'M') {
            found.changed.insert(path.to_vec());
        }
        found.all.push(name.into_owned());
    }
    Ok(found)
}

/// Of `both`, those whose staged change git could not take back from the file, but for the `twins`, which
/// CtrlGit takes back itself: `git stash push --staged` saved its stash, then left every file as it was.
/// Asked to git with the patch it would use, changing nothing: two processes, only with such a file.
fn staged_and_stuck(root: &str, both: &[String], twins: &[StagedTwin]) -> AppResult<Vec<String>> {
    let others: Vec<&String> = both
        .iter()
        .filter(|path| twins.iter().all(|twin| &twin.path != *path))
        .collect();
    if others.is_empty() {
        return Ok(Vec::new());
    }
    let mut stuck = Vec::new();
    for batch in command_line_batches(&literal_pathspecs(
        &others
            .iter()
            .map(|path| path.to_string())
            .collect::<Vec<_>>(),
    )) {
        let mut args = vec!["diff-index", "--cached", "-p"];
        args.extend(super::patch::PATCH_OPTIONS);
        args.extend(["-U1", "--full-index", "--no-renames", "HEAD", "--"]);
        args.extend(batch.iter().map(String::as_str));
        let patch = git_exec_bytes(root, &args)?;
        if patch.is_empty() {
            continue;
        }
        let check = own_apply(&["--reverse", "--check"]);
        let Err(error) = git_exec_stdin_raw(root, &check, &patch) else {
            continue;
        };
        let said = git_message(&error);
        if crate::git::exec::is_cancelled(&said) {
            return Err(error);
        }
        let of_these = |path: &&&String| batch.contains(&format!(":(literal){path}"));
        let before = stuck.len();
        // `error: <path>: patch does not apply`, `…: already exists in working directory`.
        let named = |path: &&&String| said.contains(&format!("{path}: "));
        stuck.extend(
            others
                .iter()
                .filter(of_these)
                .filter(named)
                .map(|path| path.to_string()),
        );
        if stuck.len() == before {
            stuck.extend(others.iter().filter(of_these).map(|path| path.to_string()));
        }
    }
    Ok(stuck)
}

/// The files `changed` both in the index and since, whose staged change fits more than one place: *Stash
/// Staged Changes Only* takes it back from the file with `git apply`. Empty when git's own stash is safe.
/// One git process, with such a file.
fn staged_twins(
    root: &str,
    changed: &std::collections::HashSet<Vec<u8>>,
) -> AppResult<Vec<StagedTwin>> {
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    let args = [
        "diff-index",
        "--cached",
        "--raw",
        "-z",
        "--no-abbrev",
        "--no-renames",
        "HEAD",
        "--",
    ];
    let raw = git_exec_bytes(root, &args)?;
    let mut fields = raw.split(|byte| *byte == 0);
    let mut twins = Vec::new();
    while let (Some(entry), Some(path)) = (fields.next(), fields.next()) {
        if !changed.contains(path) {
            continue;
        }
        // `:<mode> <mode> <id> <id> <status>`
        let entry = String::from_utf8_lossy(entry);
        let entry: Vec<&str> = entry.trim_start_matches(':').split(' ').collect();
        let &[before, mode, head, staged, _] = &entry[..] else {
            continue;
        };
        let Ok(path) = std::str::from_utf8(path) else {
            continue;
        };
        if !mode.starts_with("100") || !before.starts_with("100") {
            continue;
        }
        let blobs = blobs(root, &[staged, head])?;
        let ours = file_as_stored(root, path)?;
        // With one line around each change, as `git stash push --staged` makes its patch.
        let back = inproc::hunks_between(&blobs[0], &blobs[1], 1)?;
        if !places_are_certain(&Diff::read(&back), &blobs[0], &ours) {
            twins.push(StagedTwin {
                path: path.to_string(),
                left: with_the_change(&blobs[0], &blobs[1], &ours),
                now: ours,
                modes: (mode != before).then(|| (mode.to_string(), before.to_string())),
            });
        }
    }
    Ok(twins)
}

/// `git stash push --staged` where git could take the staged change back from another block of a file:
/// `None` when it can't, and git's own is run. The same stash, but each of those files is left as the
/// merge has it, or nothing is stashed.
pub(super) fn stash_staged(root: &str, message: Option<&str>) -> AppResult<Option<()>> {
    const NOTHING_DONE: &str = "Nothing was stashed";
    let both = staged_and_not(root)?;
    let twins = staged_twins(root, &both.changed)?;
    let stuck = staged_and_stuck(root, &both.all, &twins)?;
    let clash = twins.iter().filter(|file| file.left.is_none());
    let clash: Vec<&String> = clash.map(|file| &file.path).collect();
    if stuck.is_empty() && twins.is_empty() {
        return Ok(None);
    }
    if !clash.is_empty() {
        return Err(AppError::Refused(format!(
            "{NOTHING_DONE}: in {} the staged changes and the others touch the same lines, and git could \
             take the wrong ones away. Stage the rest of the file too, or stash all the changes.",
            super::working_tree_guard::quoted_names(&clash)
        )));
    }
    if !stuck.is_empty() {
        return Err(AppError::Refused(format!(
            "{NOTHING_DONE}: git can't take the staged version of {} back from the files as they are now. \
             Stage the rest too, unstage it, or stash all the changes.",
            super::working_tree_guard::quoted_names(&stuck.iter().collect::<Vec<_>>())
        )));
    }
    let tree = git_exec(root, &["write-tree"])?.trim().to_string();
    // From what is staged back to `HEAD`, for the other files as git makes it.
    let mut args = vec!["diff-tree", "-p"];
    args.extend(super::patch::PATCH_OPTIONS);
    args.extend([
        "-U1",
        "--full-index",
        "--no-renames",
        &tree,
        "HEAD",
        "--",
        ".",
    ]);
    let but: Vec<String> = twins
        .iter()
        .map(|file| format!(":(exclude,literal){}", file.path))
        .collect();
    args.extend(but.iter().map(String::as_str));
    let mut patch = git_exec_bytes(root, &args)?;
    for file in &twins {
        let left = file.left.as_deref().unwrap_or_default();
        let modes = file.modes.as_ref();
        let modes = modes.map(|(old, new)| (old.as_str(), new.as_str()));
        patch.extend(whole_patch(&file.path, &file.now, left, modes)?);
    }

    let head = git_exec(
        root,
        &[
            "log",
            "-1",
            "--no-show-signature",
            "--format=%h %s",
            "HEAD",
            "--",
        ],
    )?;
    let branch = git_exec(root, &["symbolic-ref", "-q", "--short", "HEAD"])
        .map(|branch| branch.trim().to_string())
        .unwrap_or_else(|_| "(no branch)".to_string());
    let on = format!("{branch}: {}", head.trim());
    let message = match message {
        Some(message) => format!("On {branch}: {message}"),
        None => format!("WIP on {on}"),
    };
    let index = stash_commit(root, &tree, &["HEAD"], &format!("index on {on}"))?;
    let stash = stash_commit(root, &tree, &["HEAD", &index], &message)?;

    // The files first, then the list: when one of the two fails every file is as it was.
    let paths = super::held_files::paths_of(&patch);
    let mut held = super::held_files::hold(root, &paths, NOTHING_DONE)?;
    super::held_files::applying(&mut held, NOTHING_DONE, || {
        if !patch.is_empty() {
            git_exec_stdin_raw(root, &own_apply(&[]), &patch)?;
        }
        git_exec(root, &["stash", "store", "-q", "-m", &message, &stash])
    })
    .map_err(|failed| failed.error)?;
    git_exec(root, &["reset", "-q"]).map_err(|error| {
        super::partial::stash_saved_but_not_cleaned(&git_message(&error), false)
    })?;
    Ok(Some(()))
}

/// A commit of a stash, by the user; by *git* when they have not said who they are, as `git stash` does.
fn stash_commit(root: &str, tree: &str, parents: &[&str], message: &str) -> AppResult<String> {
    let mut args = vec!["commit-tree", tree];
    parents
        .iter()
        .for_each(|parent| args.extend(["-p", parent]));
    args.extend(["-m", message]);
    let git = [
        ("GIT_AUTHOR_NAME", "git"),
        ("GIT_AUTHOR_EMAIL", "git@stash"),
        ("GIT_COMMITTER_NAME", "git"),
        ("GIT_COMMITTER_EMAIL", "git@stash"),
    ];
    git_exec(root, &args)
        .or_else(|error| git_exec_env(root, &args, &git).map_err(|_| error))
        .map(|id| id.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_made_beside_another_or_not_at_all() {
        let made = |before: &str, after: &str, now: &str| {
            let made = with_the_change(before.as_bytes(), after.as_bytes(), now.as_bytes());
            made.map(|text| String::from_utf8(text).unwrap())
        };
        let some = |text: &str| Some(text.to_string());
        assert_eq!(
            made("a\nB\nc\n", "a\nb\nc\n", "a\n\nB\nc\n"),
            some("a\n\nb\nc\n")
        );
        assert_eq!(
            made("a\nB\nc\n", "a\nb\nc\n", "A\nB\nC\n"),
            some("A\nb\nC\n")
        );
        assert_eq!(made("a\nB\nc\n", "a\nb\nc\n", "a\nX\nc\n"), None);
        // Taken away here already, or moved.
        assert_eq!(made("a\nB\nc\nd\n", "a\nb\nc\nd\n", "a\nb\nc\nD\n"), None);
        assert_eq!(made("a\nX\nb\nc\n", "a\nb\nc\n", "a\nb\nc\nX\n"), None);
        // `b` was above or below `N`?
        assert_eq!(made("a\nc\n", "a\nb\nc\n", "a\nN\nc\n"), None);
        assert_eq!(made("a\nc\n", "a\nb\nc\n", "A\nN\nc\n"), None);
        // The last line of the file, not the last any more.
        assert_eq!(
            made("a\r\nb\r\n", "a\r\nb", "a\r\nb\r\nm\r\n"),
            some("a\r\nb\r\nm\r\n")
        );
        assert_eq!(made("a\nb\nc\n", "a\nb", "a\nb\nc\nm"), some("a\nb\nm"));
        assert_eq!(made("b\r\n", "b", "b\r\nm"), some("b\r\nm"));
        assert_eq!(made("", "", "x\n"), some("x\n"));
    }
}
