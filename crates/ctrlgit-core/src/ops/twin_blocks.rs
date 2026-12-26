//! A change that fits more than one place of a file. `git apply` takes the first place that looks like the
//! one the patch was made at, and says nothing: in a file of blocks alike (YAML, JSON, tests) a change
//! landed in another one (RESTOREFILE-1, STASHSAVE-4 of the search for lost work). When the block to
//! change is there once, before and now, and nothing around it changed meanwhile, its place is certain and
//! `git apply` is enough. When it is not, the change is merged as `git stash apply` merges it (`git
//! merge-tree`, the same engine), and what comes out is written at the exact place.

use super::picked_lines::{Diff, Kind, own_apply, whole_patch};
use super::preview::{MERGE_TREE_GIT, merge_tree_env};
use super::*;
use crate::git::inproc;
use std::collections::HashMap;

/// A file, the change made to it somewhere else (`base` to `theirs`, two blobs), and what it is now.
struct Changed {
    path: String,
    base: String,
    theirs: String,
    /// As git stores it.
    ours: Vec<u8>,
    /// The permission before and after the change, when it changes it.
    modes: Option<(String, String)>,
}

/// Whether the blocks `diff` changes, of `base`, are each exactly once in it and in `now`, and in `now`
/// where they were: nothing in them changed since. A copy of a block that was then changed is there once
/// too, and is another one.
fn places_are_certain(diff: &Diff, base: &[u8], now: &[u8]) -> bool {
    let (in_base, in_now) = (Lines::of(base), Lines::of(now));
    let changes = inproc::changed_ranges(base, now);
    diff.hunks.iter().all(|hunk| {
        let from = hunk.old - 1;
        let lines = hunk.lines.iter().filter(|line| line.kind != Kind::Added);
        let block: Vec<&[u8]> = lines.map(|line| line.text).collect();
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
        !touched
            && in_base.only_place_of(&block) == Some(from)
            && in_now.only_place_of(&block) == from.checked_add_signed(moved)
    })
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
    /// Each file, with conflict markers in it when it is one of `clash`.
    files: Vec<Vec<u8>>,
    /// The files where the two changes clash.
    clash: Vec<String>,
    /// The blobs of what the files are now.
    ours: Vec<String>,
}

/// How the files are merged.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MergedAs {
    /// Under their names: a `merge=` attribute counts, as for `git stash apply`.
    Files,
    /// As text, whatever `.gitattributes` says: to take a change away, `merge=union` would keep both.
    Text,
}

/// The change of each file merged into what it is now. Some ten git processes whatever the files, and two
/// for each.
fn merged(root: &str, files: &[Changed], how: MergedAs) -> AppResult<Merged> {
    let mut now = Vec::new();
    for file in files {
        let args = ["hash-object", "-w", "--stdin", "--no-filters"];
        let blob = git_exec_stdin_raw(root, &args, &file.ours)?;
        now.push(blob.trim().to_string());
    }
    // Trees of these files alone.
    let name = |at: usize| match how {
        MergedAs::Files => files[at].path.clone(),
        MergedAs::Text => format!("ctrlgit-{at}"),
    };
    let scratch = super::patch::ScratchIndex::empty(&index_file(root)?);
    let scratch = scratch.0.to_string_lossy().into_owned();
    let env = [("GIT_INDEX_FILE", scratch.as_str())];
    let commit = |blobs: &[&str], parent: Option<&str>| -> AppResult<String> {
        let mut entries = String::new();
        for (at, blob) in blobs.iter().enumerate() {
            entries.push_str(&format!("100644 {blob}\t{}\0", name(at)));
        }
        let args = [WHOLE_INDEX, &["update-index", "-z", "--index-info"]].concat();
        crate::git::exec::git_exec_stdin_env(root, &args, &entries, &env)?;
        let tree = git_exec_env(root, &["write-tree"], &env)?;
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
    let blobs = |of: fn(&Changed) -> &String| -> Vec<&str> {
        files.iter().map(|file| of(file).as_str()).collect()
    };
    let base = commit(&blobs(|file| &file.base), None)?;
    let ours: Vec<&str> = now.iter().map(String::as_str).collect();
    let ours = commit(&ours, Some(&base))?;
    let theirs = commit(&blobs(|file| &file.theirs), Some(&base))?;
    // From Git 2.41 the attributes come from here: an empty tree, which every repository has.
    let no_attributes = match base.len() {
        40 => EMPTY_TREE_SHA1,
        _ => "6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321",
    };
    let attributes = [("GIT_ATTR_SOURCE", no_attributes)];
    let attributes: &[(&str, &str)] = match how {
        MergedAs::Files => &[],
        MergedAs::Text => &attributes,
    };
    let (tree, clash) = merge_tree_env(root, None, &ours, &theirs, attributes)?;
    let mut merged = Vec::new();
    let mut clashing = Vec::new();
    for (at, file) in files.iter().enumerate() {
        let blob = format!("{tree}:{}", name(at));
        let text = git_exec_bytes(root, &["cat-file", "blob", &blob])?;
        if !clash.contains(&name(at)) {
            merged.push(text);
            continue;
        }
        clashing.push(file.path.clone());
        let sides = [("<<<<<<<", &ours), ("|||||||", &base), (">>>>>>>", &theirs)];
        merged.push(with_names(&text, sides));
    }
    Ok(Merged {
        files: merged,
        clash: clashing,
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
        modes: modes.map(|(old, new)| (old.to_string(), new.to_string())),
    };
    let merged = merged(root, std::slice::from_ref(&file), MergedAs::Files)?;
    let clean = merged.clash.is_empty();
    if clean && merged.files[0] == file.ours && modes.is_none() {
        return Err(AppError::Refused(format!(
            "Nothing was applied: '{path}' already has the stashed changes."
        )));
    }
    let patch = whole_patch(path, &file.ours, &merged.files[0], modes)?;
    if clean {
        return Ok(Placed::At(patch));
    }
    let (old, new) = modes.unwrap_or((mode, mode));
    Ok(Placed::Clash(Clash {
        patch,
        path: file.path,
        base: (old.to_string(), file.base),
        ours: merged.ours[0].clone(),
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

/// The files with changes both staged and not, whose staged change fits more than one place: *Stash
/// Staged Changes Only* takes it back from the file with `git apply`. Empty when git's own stash is safe.
/// One git process, two when a file has both.
fn staged_twins(root: &str) -> AppResult<Vec<Changed>> {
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
    let both: std::collections::HashSet<&[u8]> = listed
        .split(|byte| *byte == 0)
        .filter_map(|entry| entry.strip_prefix(b"MM "))
        .collect();
    if both.is_empty() || !can_be_merged(root) {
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
    while let (Some(change), Some(path)) = (fields.next(), fields.next()) {
        if !both.contains(path) {
            continue;
        }
        // `:<mode> <mode> <id> <id> <status>`
        let change = String::from_utf8_lossy(change);
        let change: Vec<&str> = change.trim_start_matches(':').split(' ').collect();
        let &[before, mode, head, staged, _] = &change[..] else {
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
            twins.push(Changed {
                path: path.to_string(),
                base: staged.to_string(),
                theirs: head.to_string(),
                ours,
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
    let twins = staged_twins(root)?;
    if twins.is_empty() {
        return Ok(None);
    }
    let merged = merged(root, &twins, MergedAs::Text)?;
    if !merged.clash.is_empty() {
        let names: Vec<&String> = merged.clash.iter().collect();
        return Err(AppError::Refused(format!(
            "{NOTHING_DONE}: in {} the staged changes and the others touch the same lines, or a block \
             that is there more than once, and git could take the wrong one away. Stage the rest of \
             the file too, or stash all the changes.",
            super::working_tree_guard::quoted_names(&names)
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
    for (file, left) in twins.iter().zip(&merged.files) {
        let modes = file.modes.as_ref();
        let modes = modes.map(|(old, new)| (old.as_str(), new.as_str()));
        patch.extend(whole_patch(&file.path, &file.ours, left, modes)?);
    }

    let head = git_exec(
        root,
        &["log", "-1", "--no-show-signature", "--format=%h %s", "HEAD"],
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
