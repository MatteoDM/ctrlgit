//! In-process reads behind a full refresh, with gitoxide: the history shown in the graph.
//!
//! After every operation the whole repository state is read again; with `git` that is a
//! dozen processes and then `git log`, which on Windows machines whose antivirus inspects every
//! process start adds seconds before the graph shows the change. Like [`super::inproc`], each
//! function gives exactly what the `git` command it replaces would, or an error so the caller
//! runs that command.

use super::commit_text::{CommitText, texts_from_git};
use super::inproc::{InprocResult, err, lossy, open, require_enabled};
use super::inproc_cache::Counts;
use super::inproc_walk::{Between, Skews, sorted_as};
use crate::rows::{Known, WalkedAt};
use crate::types::{Commit, NoCommit, Row};
use gix::bstr::{BStr, ByteSlice};
use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap, HashSet};
use std::sync::Arc;

/// Where `git log` starts, in the order of its arguments.
#[derive(Debug, Clone, Copy)]
pub enum LogTip<'a> {
    /// Every reference under a prefix, like `--branches` (`refs/heads/`), `--remotes` or
    /// `--tags`, in refname order.
    Prefix(&'a str),
    /// One revision, skipped when it doesn't exist (`--ignore-missing`).
    Rev(&'a str),
    /// One revision without `--ignore-missing`: when it doesn't exist git fails, and the
    /// graph is empty.
    Required(&'a str),
}

/// Same commits, in the same order, as `git log -z --max-count=<max_count>
/// --format=LOG_FORMAT --ignore-missing <tips>` parsed by [`crate::git::parse::parse_log`].
///
/// git's default order: a queue sorted by committer date, newest first, where commits with the
/// same date leave in the order they arrived (the tips in argument order, then parents as their
/// children are shown).
pub fn log(root: &str, tips: &[LogTip<'_>], max_count: usize) -> InprocResult<Vec<Commit>> {
    LogWalk::start(root, tips)?.next(root, max_count)
}

/// The walk of [`log`], kept between reads: [`LogWalk::next`] gives the commits that follow
/// the ones already given, as `git log --skip=<given>` would, without walking those again.
#[derive(Debug, Clone, Default)]
pub struct LogWalk {
    /// (committer date, arrival order) → newest first, then first arrived.
    queue: BinaryHeap<(i64, Reverse<u64>, gix::ObjectId)>,
    /// The commits in `queue`.
    queued: HashSet<gix::ObjectId>,
    /// Every commit that reached the queue, given or still in it.
    seen: HashSet<gix::ObjectId>,
    arrival: u64,
    /// The repository was just checked by [`LogWalk::start`]; later reads check it again.
    checked: bool,
    /// Only each commit's first parent is walked (`--first-parent`).
    first_parent: bool,
    /// The parents that are not in the repository, as after a disk error: the walk goes on
    /// without them, and says so ([`Self::missing_said`]).
    missing: Vec<gix::ObjectId>,
    /// Where the dates of the commits given go backwards.
    pub(crate) skews: Skews,
}

/// A commit of the walk ([`LogWalk::next_given`]).
pub(crate) enum Given {
    /// One it had at hand, as it was.
    Known(Arc<Row>),
    /// One read from its object, or by git.
    Read(Commit, WalkedAt),
}

impl LogWalk {
    /// The walk of `git log <tips>`, before its first commit. A [`LogTip::Required`] that
    /// doesn't exist gives a walk with no commits, as git gives no output.
    pub fn start(root: &str, tips: &[LogTip<'_>]) -> InprocResult<Self> {
        Self::start_with(root, tips, false)
    }

    /// [`LogWalk::start`], and with `first_parent` the walk of `git log --first-parent <tips>`:
    /// a merge's other parents are not walked (they are still listed in its `parents`, as
    /// `%P` lists them).
    pub fn start_with(root: &str, tips: &[LogTip<'_>], first_parent: bool) -> InprocResult<Self> {
        let repo = open(root)?;
        walk_supported(&repo)?;
        let refs = repo.references().map_err(err)?;

        let mut starts = Vec::new();
        for tip in tips {
            match tip {
                LogTip::Prefix(prefix) => {
                    let mut found = Vec::new();
                    for reference in refs.prefixed(prefix.as_bytes().as_bstr()).map_err(err)? {
                        let mut reference = reference.map_err(err)?;
                        let name = reference.name().as_bstr().to_owned();
                        let id = reference.peel_to_id().map_err(err)?.detach();
                        found.push((name, id));
                    }
                    found.sort();
                    starts.extend(found.into_iter().map(|(_, id)| id));
                }
                LogTip::Rev(spec) => {
                    if let Ok(id) = repo.rev_parse_single(*spec) {
                        starts.push(id.detach());
                    }
                }
                LogTip::Required(spec) => match repo.rev_parse_single(*spec) {
                    Ok(id) => starts.push(id.detach()),
                    Err(_) => {
                        return Ok(Self {
                            checked: true,
                            first_parent,
                            ..Self::default()
                        });
                    }
                },
            }
        }

        let mut walk = Self {
            checked: true,
            first_parent,
            ..Self::default()
        };
        for id in starts {
            walk.push(&repo, id, None, &Known::default())?;
        }
        Ok(walk)
    }

    /// The walk of `git log --ignore-missing <commits>`, `commits` in full.
    pub(crate) fn of_commits(root: &str, commits: &[String]) -> InprocResult<Self> {
        let repo = open(root)?;
        walk_supported(&repo)?;
        let mut walk = Self {
            checked: true,
            ..Self::default()
        };
        for commit in commits {
            let id = gix::ObjectId::from_hex(commit.as_bytes()).map_err(err)?;
            walk.push_or_note(&repo, id, None, &Known::default())?;
        }
        Ok(walk)
    }

    /// The next `count` commits of the walk as they are stored, put in `commits`: fewer at its
    /// end, before an error, and once `stopped` says so. `repo` is one opening for the whole walk.
    pub(crate) fn next_raw(
        &mut self,
        repo: &gix::Repository,
        count: usize,
        commits: &mut Vec<(gix::ObjectId, Vec<u8>)>,
        stopped: &dyn Fn() -> bool,
    ) -> InprocResult<()> {
        while commits.len() < count && !stopped() {
            let Some((date, _, id)) = self.queue.pop() else {
                break;
            };
            self.queued.remove(&id);
            let commit = repo.find_commit(id).map_err(err)?;
            let parents: Vec<gix::ObjectId> = commit.parent_ids().map(gix::Id::detach).collect();
            let data = commit.detach().data;
            commits.push((id, data));
            for parent in parents {
                self.push_or_note(repo, parent, Some(date), &Known::default())?;
            }
        }
        Ok(())
    }

    /// The commits of the history that are not there, for the user; `None` when all are.
    pub(crate) fn missing_said(&self) -> Option<String> {
        let first = self.missing.first()?;
        Some(match self.missing.len() - 1 {
            0 => format!(
                "the commit {first} is missing from the repository: what comes before it can't be read"
            ),
            others => format!(
                "the commit {first} and {others} more are missing from the repository: what comes \
                 before them can't be read"
            ),
        })
    }

    pub(crate) fn first_missing(&self) -> Option<String> {
        self.missing.first().map(ToString::to_string)
    }

    /// [`Self::push`] of a parent: one that is not in the repository is noted, and passed over.
    fn push_or_note(
        &mut self,
        repo: &gix::Repository,
        id: gix::ObjectId,
        child: Option<i64>,
        known: &Known,
    ) -> InprocResult<()> {
        let Err(error) = self.push(repo, id, child, known) else {
            return Ok(());
        };
        // In a partial clone git would download it.
        let partial = repo
            .config_snapshot()
            .string("extensions.partialClone")
            .is_some();
        if partial || !matches!(repo.try_find_header(id), Ok(None)) {
            return Err(error);
        }
        if !self.missing.contains(&id) {
            self.missing.push(id);
        }
        Ok(())
    }

    /// The next `count` commits of the walk, fewer at its end. After an error the walk is
    /// left part way through a commit and must not be used again.
    pub fn next(&mut self, root: &str, count: usize) -> InprocResult<Vec<Commit>> {
        let given = self.next_given(root, count, &Known::default())?;
        let read = given.into_iter().filter_map(|given| match given {
            Given::Read(commit, _) => Some(commit),
            Given::Known(_) => None,
        });
        Ok(read.collect())
    }

    /// [`Self::next`], the commits of `known` given as they are and the others read: what a commit
    /// says never changes, and neither do the parents its object has.
    pub(crate) fn next_given(
        &mut self,
        root: &str,
        count: usize,
        known: &Known,
    ) -> InprocResult<Vec<Given>> {
        let repo = open(root)?;
        if !std::mem::take(&mut self.checked) {
            walk_supported(&repo)?;
        }
        let mut commits = Vec::new();
        // The commits whose text only git gives (another encoding than UTF-8 or ISO-8859-1),
        // by their place in `commits`: asked for after the walk, all in one process.
        let mut left_to_git = Vec::new();
        while commits.len() < count {
            let Some((date, _, id)) = self.queue.pop() else {
                break;
            };
            self.queued.remove(&id);
            if let Some((row, _)) = known.get(&id) {
                let walked = if self.first_parent {
                    1
                } else {
                    row.parents.len()
                };
                for parent in row.parents.iter().take(walked) {
                    let parent = gix::ObjectId::from_hex(parent.as_bytes()).map_err(err)?;
                    self.push_or_note(&repo, parent, Some(date), known)?;
                }
                commits.push(Given::Known(row.clone()));
                continue;
            }
            let commit = repo.find_commit(id).map_err(err)?;
            let decoded = commit.decode().map_err(err)?;
            let author = decoded.author().map_err(err)?;
            let parents: Vec<gix::ObjectId> = decoded.parents().collect();
            let mut row = Commit {
                hash: id.to_string(),
                parents: parents.iter().map(ToString::to_string).collect(),
                author: String::new(),
                email: String::new(),
                date: author.seconds(),
                subject: String::new(),
                description: String::new(),
            };
            match CommitText::of(&commit.data) {
                Some(text) => {
                    let message = text.text(decoded.message);
                    row.author = lossy(&text.text(author.name));
                    row.email = lossy(&text.text(author.email));
                    row.subject = subject(message.as_ref());
                    row.description =
                        crate::git::parse::description_preview(&lossy(body(message.as_ref())));
                }
                None => left_to_git.push(commits.len()),
            }
            commits.push(Given::Read(row, WalkedAt::at(date)));
            let walked = if self.first_parent { 1 } else { parents.len() };
            for parent in parents.into_iter().take(walked) {
                self.push_or_note(&repo, parent, Some(date), known)?;
            }
        }
        if !left_to_git.is_empty() {
            let mut rows: Vec<&mut Commit> = Vec::with_capacity(left_to_git.len());
            let mut left_to_git = left_to_git.into_iter().peekable();
            for (at, given) in commits.iter_mut().enumerate() {
                if let Given::Read(row, _) = given
                    && left_to_git.next_if_eq(&at).is_some()
                {
                    rows.push(row);
                }
            }
            let ids: Vec<String> = rows.iter().map(|row| row.hash.clone()).collect();
            let mut texts = texts_from_git(root, &ids)?;
            for row in rows {
                let text = texts.remove(&row.hash).ok_or("a commit git did not give")?;
                row.author = text.author;
                row.email = text.email;
                row.subject = text.subject;
                row.description = text.description;
            }
        }
        Ok(commits)
    }

    /// Whether the walk already gave the commit `hash`.
    pub fn gave(&self, hash: &str) -> bool {
        gix::ObjectId::from_hex(hash.as_bytes())
            .is_ok_and(|id| self.seen.contains(&id) && !self.queued.contains(&id))
    }

    /// Puts `id` in the queue, once; `child`, the date of the commit it is a parent of.
    fn push(
        &mut self,
        repo: &gix::Repository,
        id: gix::ObjectId,
        child: Option<i64>,
        known: &Known,
    ) -> InprocResult<()> {
        // One still in the queue is no newer than the child just taken from it.
        let (id, new, date) = if let Some((_, date)) = known.get(&id) {
            let new = self.seen.insert(id);
            if !new && self.queued.contains(&id) {
                return Ok(());
            }
            (id, new, date)
        } else {
            let Some(commit) = peel_to_commit(repo, id)? else {
                return Ok(()); // a tag of a tree or blob: not part of the history
            };
            let new = self.seen.insert(commit.id);
            if !new && self.queued.contains(&commit.id) {
                return Ok(());
            }
            let date = sorted_as(commit.committer().map_err(err)?.seconds());
            (commit.id, new, date)
        };
        if let Some(child) = child {
            self.skews.note(child, date);
        }
        if new {
            self.queue.push((date, Reverse(self.arrival), id));
            self.queued.insert(id);
            self.arrival += 1;
        }
        Ok(())
    }
}

/// One commit of a range, as `git log -z --encoding=UTF-8 --format=%H%x1f%P%x1f%s%x1f%b` writes
/// it ([`range_commits`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeCommit {
    pub id: String,
    pub parents: Vec<String>,
    /// `%s`: the first paragraph, its lines joined with spaces.
    pub subject: String,
    /// `%b`: what follows the subject's paragraph.
    pub body: String,
}

/// The commits `head` has and `base` lacks (`git log <head> --not <base>`; both full commit
/// ids), at most `max + 1` of them, so a caller tells "more than `max`" apart. Which commits
/// past `max` are read, and their order, are not git's: a caller orders them itself and uses
/// only the count past `max`.
pub fn range_commits(
    root: &str,
    base: &str,
    head: &str,
    max: usize,
) -> InprocResult<Vec<RangeCommit>> {
    let repo = open(root)?;
    walk_supported(&repo)?;
    let head = gix::ObjectId::from_hex(head.as_bytes()).map_err(err)?;
    let base = gix::ObjectId::from_hex(base.as_bytes()).map_err(err)?;
    let super::inproc_walk::Walked::Commits(commits) =
        super::inproc_walk::rev_list(&repo, &[head], &[base], None)?
    else {
        return Err("a walk without a cap stopped".into());
    };
    let mut out = Vec::new();
    for id in commits {
        if out.len() > max {
            break;
        }
        let commit = repo.find_commit(id).map_err(err)?;
        let decoded = commit.decode().map_err(err)?;
        let text = CommitText::of(&commit.data)
            .ok_or("a commit in an encoding git converts; git reads the range")?;
        let message = text.text(decoded.message);
        out.push(RangeCommit {
            id: id.to_string(),
            parents: decoded.parents().map(|id| id.to_string()).collect(),
            subject: subject(message.as_ref()),
            body: lossy(body_without_leading_blank_lines(message.as_ref())),
        });
    }
    Ok(out)
}

/// `%b` as `git log --format` prints it: [`body`] without the blank lines between the subject's
/// paragraph and the next (git's `skip_blank_lines`).
pub(crate) fn body_without_leading_blank_lines(message: &BStr) -> &BStr {
    let rest = body(message);
    let blank = |line: &[u8]| line.iter().all(|b| b" \t\n\r".contains(b));
    let skip: usize = rest
        .lines_with_terminator()
        .take_while(|line| blank(line))
        .map(<[u8]>::len)
        .sum();
    rest[skip..].as_bstr()
}

/// One entry of a tree, as `git ls-tree -z --full-tree` writes it: its mode (`100644`,
/// `040000`), its type (`blob`, `tree`, `commit`), its object id and its path from the root.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TreeEntry {
    pub path: String,
    pub mode: String,
    pub kind: String,
    pub id: String,
}

/// The entries directly in each folder of `dirs` (`""` for the root, `.github`) of the tree of
/// `commit` (a full id): `git ls-tree -z --full-tree <commit>` for the root and
/// `git ls-tree -z --full-tree <commit> -- <dir>/…` for the others. A folder the tree lacks,
/// or a path that is not a folder, has none. Sorted by path; a path that is not UTF-8 is left to
/// git.
pub fn tree_entries(root: &str, commit: &str, dirs: &[&str]) -> InprocResult<Vec<TreeEntry>> {
    let repo = open(root)?;
    let id = gix::ObjectId::from_hex(commit.as_bytes()).map_err(err)?;
    let tree = repo.find_commit(id).map_err(err)?.tree().map_err(err)?;
    let mut out = Vec::new();
    for dir in dirs {
        let dir = dir.trim_matches('/');
        let folder = if dir.is_empty() {
            tree.clone()
        } else {
            match tree.lookup_entry_by_path(dir).map_err(err)? {
                Some(entry) if entry.mode().is_tree() => {
                    entry.object().map_err(err)?.try_into_tree().map_err(err)?
                }
                // `git ls-tree -- sub/` of a submodule lists the submodule itself.
                Some(entry) if entry.mode().is_commit() => {
                    out.push(TreeEntry {
                        path: dir.to_string(),
                        mode: "160000".to_string(),
                        kind: "commit".to_string(),
                        id: entry.object_id().to_string(),
                    });
                    continue;
                }
                _ => continue,
            }
        };
        let decoded = folder.decode().map_err(err)?;
        for entry in &decoded.entries {
            let name =
                std::str::from_utf8(entry.filename).map_err(|_| "a path that is not UTF-8")?;
            use gix::objs::tree::EntryKind;
            // The canonical modes git prints, whatever an old tree recorded (`100664`).
            let (mode, kind) = match entry.mode.kind() {
                EntryKind::Tree => ("040000", "tree"),
                EntryKind::Blob => ("100644", "blob"),
                EntryKind::BlobExecutable => ("100755", "blob"),
                EntryKind::Link => ("120000", "blob"),
                EntryKind::Commit => ("160000", "commit"),
            };
            out.push(TreeEntry {
                path: if dir.is_empty() {
                    name.to_string()
                } else {
                    format!("{dir}/{name}")
                },
                mode: mode.to_string(),
                kind: kind.to_string(),
                id: entry.oid.to_string(),
            });
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Whether the repository at `root` has the commit `id` (a full one): `git cat-file -e
/// <id>^{commit}`, but that a partial clone never downloads it (git does, with what the
/// repository's settings say to run).
pub fn has_commit(root: &str, id: &str) -> InprocResult<bool> {
    let repo = open(root)?;
    let id = gix::ObjectId::from_hex(id.as_bytes()).map_err(err)?;
    let found = repo.try_find_object(id).map_err(err)?;
    Ok(found.is_some_and(|object| object.kind == gix::objs::Kind::Commit))
}

/// What `id` (a full one) is, through tags, when it is no commit: the headers of one object and of
/// the tags before it. As [`has_commit`], it downloads nothing.
pub fn no_commit(root: &str, id: &str) -> InprocResult<Option<NoCommit>> {
    use gix::objs::Kind;
    let repo = open(root)?;
    let mut id = gix::ObjectId::from_hex(id.as_bytes()).map_err(err)?;
    loop {
        let Some(header) = repo.try_find_header(id).map_err(err)? else {
            return Ok(Some(NoCommit::Missing));
        };
        match header.kind() {
            Kind::Commit => return Ok(None),
            Kind::Tree => return Ok(Some(NoCommit::Folder)),
            Kind::Blob => return Ok(Some(NoCommit::File)),
            Kind::Tag => {
                let tag = repo.find_tag(id).map_err(err)?;
                id = tag.target_id().map_err(err)?.detach();
            }
        }
    }
}

/// The gitlinks of `commit` (a full id), `(path, commit)`: those `git ls-tree -r -z` lists. An
/// error when a tree of it is not here (a partial clone), or for a path that is not UTF-8.
pub fn commit_gitlinks(root: &str, commit: &str) -> InprocResult<Vec<(String, String)>> {
    let repo = open(root)?;
    nothing_replaced(&repo)?;
    let id = gix::ObjectId::from_hex(commit.as_bytes()).map_err(err)?;
    let tree = repo.find_commit(id).map_err(err)?.tree().map_err(err)?;
    let entries = tree.traverse().breadthfirst.files().map_err(err)?;
    let mut links = Vec::new();
    for entry in entries.iter().filter(|entry| entry.mode.is_commit()) {
        let path = std::str::from_utf8(&entry.filepath).map_err(|_| "a path that is not UTF-8")?;
        links.push((path.to_string(), entry.oid.to_string()));
    }
    links.sort();
    Ok(links)
}

/// Those of `paths` that are gitlinks in the commit `from` and where the commit `to` has a file
/// or a link, at that path or at a folder above it.
pub fn gitlinks_replaced(
    root: &str,
    from: &str,
    to: &str,
    paths: &[String],
) -> InprocResult<Vec<String>> {
    let repo = open(root)?;
    nothing_replaced(&repo)?;
    let tree = |commit: &str| -> InprocResult<gix::Tree<'_>> {
        let id = gix::ObjectId::from_hex(commit.as_bytes()).map_err(err)?;
        repo.find_commit(id).map_err(err)?.tree().map_err(err)
    };
    let (from, to) = (tree(from)?, tree(to)?);
    let mode =
        |tree: &gix::Tree<'_>, path: &str| -> InprocResult<Option<gix::objs::tree::EntryMode>> {
            let entry = tree.lookup_entry_by_path(path).map_err(err)?;
            Ok(entry.map(|entry| entry.mode()))
        };
    let mut replaced = Vec::new();
    for path in paths {
        if !mode(&from, path)?.is_some_and(|mode| mode.is_commit()) {
            continue;
        }
        let above = path.match_indices('/').map(|(at, _)| &path[..at]);
        for place in above.chain([path.as_str()]) {
            match mode(&to, place)? {
                Some(mode) if mode.is_tree() => {}
                Some(mode) if mode.is_commit() => break,
                Some(_) => {
                    replaced.push(path.clone());
                    break;
                }
                None => break,
            }
        }
    }
    Ok(replaced)
}

/// What a commit has at a path where a repository is in the working tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtPath {
    Gitlink(String),
    /// A file or a link, there or at a folder above it.
    File,
    /// A folder, or nothing.
    Other,
}

/// What each of `commits` (full ids, or a tree's) has at each of `paths`, by commit then by path. The trees of
/// the folders `paths` are in are read once for all the commits that share them: a long series
/// costs its commits, not its commits times the paths. An error with replaced objects, which may
/// have come since the repository was opened.
pub fn at_paths(
    root: &str,
    commits: &[&str],
    paths: &[String],
) -> InprocResult<Vec<std::rc::Rc<[AtPath]>>> {
    let repo = open(root)?;
    nothing_replaced(&repo)?;
    // By folder, the places in `paths` of those in it.
    let mut folders: std::collections::BTreeMap<&str, Vec<usize>> = Default::default();
    for (at, path) in paths.iter().enumerate() {
        folders
            .entry(path.rsplit_once('/').map_or("", |(folder, _)| folder))
            .or_default()
            .push(at);
    }
    let folders: Vec<(&str, Vec<usize>)> = folders.into_iter().collect();
    type Whole = std::rc::Rc<[AtPath]>;
    let mut of_folder: HashMap<(gix::ObjectId, usize), Vec<AtPath>> = HashMap::new();
    let mut of_tree: HashMap<gix::ObjectId, Whole> = HashMap::new();
    let mut found = Vec::with_capacity(commits.len());
    for commit in commits {
        let id = gix::ObjectId::from_hex(commit.as_bytes()).map_err(err)?;
        let object = repo.find_object(id).map_err(err)?;
        let tree = object.peel_to_tree().map_err(err)?;
        if let Some(whole) = of_tree.get(&tree.id) {
            found.push(whole.clone());
            continue;
        }
        let mut whole = vec![AtPath::Other; paths.len()];
        for (number, (folder, inside)) in folders.iter().enumerate() {
            let mut here = Some(tree.clone());
            let mut above_is_a_file = false;
            for part in folder.split('/').filter(|part| !part.is_empty()) {
                let Some(tree) = here.take() else { break };
                match tree.lookup_entry([part]).map_err(err)? {
                    Some(entry) if entry.mode().is_tree() => {
                        here = Some(entry.object().map_err(err)?.into_tree());
                    }
                    Some(entry) if !entry.mode().is_commit() => above_is_a_file = true,
                    _ => {}
                }
            }
            let Some(tree) = here else {
                if above_is_a_file {
                    for at in inside {
                        whole[*at] = AtPath::File;
                    }
                }
                continue;
            };
            let key = (tree.id, number);
            if let std::collections::hash_map::Entry::Vacant(folder) = of_folder.entry(key) {
                let mut there = Vec::with_capacity(inside.len());
                for at in inside {
                    let name = paths[*at].rsplit('/').next().unwrap_or_default();
                    there.push(match tree.lookup_entry([name]).map_err(err)? {
                        Some(entry) if entry.mode().is_commit() => {
                            AtPath::Gitlink(entry.object_id().to_string())
                        }
                        Some(entry) if !entry.mode().is_tree() => AtPath::File,
                        _ => AtPath::Other,
                    });
                }
                folder.insert(there);
            }
            for (at, there) in inside.iter().zip(&of_folder[&key]) {
                whole[*at] = there.clone();
            }
        }
        let whole: Whole = whole.into();
        of_tree.insert(tree.id, whole.clone());
        found.push(whole);
    }
    Ok(found)
}

/// The commits `ids` (in full) as they are stored, in their order.
pub(crate) fn raw_commits(
    root: &str,
    ids: &[String],
) -> InprocResult<Vec<(gix::ObjectId, Vec<u8>)>> {
    let repo = open(root)?;
    nothing_replaced(&repo)?;
    ids.iter()
        .map(|id| {
            let id = gix::ObjectId::from_hex(id.as_bytes()).map_err(err)?;
            Ok((id, repo.find_commit(id).map_err(err)?.detach().data))
        })
        .collect()
}

/// The commits whose id begins with `start`, and those the tags with such an id are on, by id: what
/// `git rev-parse --disambiguate=<start>` lists and `git log --no-walk` shows. Files and folders are
/// passed over.
pub(crate) fn commits_beginning(root: &str, start: &str) -> InprocResult<Vec<String>> {
    let repo = open(root)?;
    nothing_replaced(&repo)?;
    let digits = start.to_ascii_lowercase();
    let prefix = gix::hash::Prefix::from_hex(&digits).map_err(err)?;
    let mut ids = HashSet::new();
    repo.objects
        .lookup_prefix(prefix, Some(&mut ids))
        .map_err(err)?;
    let mut ids: Vec<gix::ObjectId> = ids.into_iter().collect();
    ids.sort_unstable();
    let mut commits: Vec<String> = Vec::new();
    for id in ids {
        if let Some(commit) = peel_to_commit(&repo, id)? {
            let hash = commit.id.to_string();
            if !commits.contains(&hash) {
                commits.push(hash);
            }
        }
    }
    Ok(commits)
}

/// The commits `tips` reach and none of `hidden` does, objects that are no commit passed over:
/// [`super::inproc_walk::rev_list_skewed`]. Given up with an error once `stop` is set.
pub(crate) fn commits_not_in(
    root: &str,
    tips: &[String],
    hidden: &[String],
    skews: &Skews,
    stop: &std::sync::atomic::AtomicBool,
) -> InprocResult<Between> {
    let repo = open(root)?;
    walk_supported(&repo)?;
    let commits = |ids: &[String]| -> InprocResult<Vec<gix::ObjectId>> {
        let mut commits = Vec::with_capacity(ids.len());
        for id in ids {
            let id = gix::ObjectId::from_hex(id.as_bytes()).map_err(err)?;
            match repo.try_find_header(id).map_err(err)? {
                Some(header) if header.kind() == gix::objs::Kind::Commit => commits.push(id),
                Some(header) if header.kind() == gix::objs::Kind::Tag => {
                    return Err("a tag that was not peeled".into());
                }
                Some(_) => {}
                None => return Err(format!("commit {id} is missing")),
            }
        }
        Ok(commits)
    };
    let stopped = || stop.load(std::sync::atomic::Ordering::Relaxed);
    let (tips, hidden) = (commits(tips)?, commits(hidden)?);
    super::inproc_walk::rev_list_skewed(&repo, &tips, &hidden, skews, &stopped)
}

/// The commits `tip` reaches and none of `hidden` does, oldest first, each with its parents: `git
/// rev-list --reverse --parents <tip> --not <hidden>`. An error where git's walk has other parents
/// than the commits record.
pub fn commits_between(
    root: &str,
    tip: &str,
    hidden: &[&str],
) -> InprocResult<Vec<(String, Vec<String>)>> {
    let repo = open(root)?;
    walk_supported(&repo)?;
    let id = |id: &str| gix::ObjectId::from_hex(id.as_bytes()).map_err(err);
    let hidden = hidden
        .iter()
        .map(|hidden| id(hidden))
        .collect::<InprocResult<Vec<_>>>()?;
    let walked = crate::git::inproc_walk::rev_list(&repo, &[id(tip)?], &hidden, None)?;
    let crate::git::inproc_walk::Walked::Commits(commits) = walked else {
        return Err("too many commits".into());
    };
    let mut found = Vec::with_capacity(commits.len());
    for commit in commits.into_iter().rev() {
        let parents = repo.find_commit(commit).map_err(err)?;
        let parents = parents.parent_ids().map(|id| id.to_string()).collect();
        found.push((commit.to_string(), parents));
    }
    Ok(found)
}

/// The parents of `commit` (a full id).
pub fn parents_of(root: &str, commit: &str) -> InprocResult<Vec<String>> {
    let repo = open(root)?;
    walk_supported(&repo)?;
    let id = gix::ObjectId::from_hex(commit.as_bytes()).map_err(err)?;
    let commit = repo.find_commit(id).map_err(err)?;
    Ok(commit.parent_ids().map(|id| id.to_string()).collect())
}

/// An error where git's walk gives other parents than the commits record: a shallow clone,
/// grafts or replace refs.
pub(crate) fn walk_supported(repo: &gix::Repository) -> InprocResult<()> {
    nothing_cut(repo)?;
    nothing_replaced(repo)
}

/// An error where a file says that commits have other parents: a shallow clone, grafts.
fn nothing_cut(repo: &gix::Repository) -> InprocResult<()> {
    let common = repo.common_dir();
    if common.join("shallow").exists() || repo.git_dir().join("shallow").exists() {
        return Err("shallow clone: git hides the cut-off parents".into());
    }
    if common.join("info").join("grafts").exists() {
        return Err("grafts".into());
    }
    Ok(())
}

/// An error with replaced objects (`git replace`).
fn nothing_replaced(repo: &gix::Repository) -> InprocResult<()> {
    let refs = repo.references().map_err(err)?;
    if refs
        .prefixed(b"refs/replace/".as_bstr())
        .map_err(err)?
        .next()
        .is_some()
    {
        return Err("replace refs change parents".into());
    }
    if repo.objects.store_ref().replacements().next().is_some() {
        return Err("objects put back since the repository was opened with others for them".into());
    }
    Ok(())
}

/// The objects git reads in place of others, `(object, what is read for it)`.
pub(crate) fn replaced(root: &str) -> InprocResult<Vec<(String, String)>> {
    let repo = open(root)?;
    let refs = repo.references().map_err(err)?;
    let mut found = Vec::new();
    for reference in refs.prefixed(b"refs/replace/".as_bstr()).map_err(err)? {
        let reference = reference.map_err(err)?;
        let name = reference.name().as_bstr().to_string();
        // One that names another reference is none to gitoxide.
        let read_for_it = reference.target().try_id().map(|id| id.to_string());
        found.push((name, read_for_it.unwrap_or_default()));
    }
    Ok(found)
}

/// An error where the objects read in place of others are not those `repo` was opened with: gitoxide
/// takes them then, and reads the commits by them until it is opened again
/// ([`super::inproc::follow_the_replaced`]).
pub(crate) fn replaced_as_opened(repo: &gix::Repository) -> InprocResult<()> {
    if repo.config_snapshot().boolean("core.useReplaceRefs") == Some(false) {
        return Ok(());
    }
    let refs = repo.references().map_err(err)?;
    let prefix = b"refs/replace/".as_bstr();
    let found = refs.prefixed(prefix).map_err(err)?.filter_map(Result::ok);
    let now: BTreeSet<_> = found
        .filter_map(|reference| {
            let object = reference.name().as_bstr().strip_prefix(prefix.as_bytes())?;
            let read_for_it = reference.target().try_id()?.to_owned();
            Some((gix::ObjectId::from_hex(object).ok()?, read_for_it))
        })
        .collect();
    if now != repo.objects.store_ref().replacements().collect() {
        return Err("objects replaced, or put back, since the repository was opened".into());
    }
    Ok(())
}

/// The commit `id` points to, through tags; `None` for a tag of something else.
fn peel_to_commit(
    repo: &gix::Repository,
    id: gix::ObjectId,
) -> InprocResult<Option<gix::Commit<'_>>> {
    let object = repo.find_object(id).map_err(err)?;
    match object.peel_tags_to_end().map_err(err)? {
        object if object.kind == gix::object::Kind::Commit => Ok(Some(object.into_commit())),
        _ => Ok(None),
    }
}

/// `%s`: the first paragraph after any blank lines, its lines without trailing whitespace and
/// joined with spaces (git's `format_subject`).
pub(crate) fn subject(message: &BStr) -> String {
    let blank = |line: &[u8]| line.iter().all(|b| b" \t\n\r".contains(b));
    let lines = message
        .lines_with_terminator()
        .skip_while(|line| blank(line))
        .take_while(|line| !blank(line))
        .map(|line| {
            let end = line
                .iter()
                .rposition(|b| !b" \t\n\r".contains(b))
                .map_or(0, |i| i + 1);
            &line[..end]
        });
    let mut out = Vec::new();
    for (i, line) in lines.enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        out.extend_from_slice(line);
    }
    lossy(out.as_bstr())
}

/// `%b`: what follows the paragraph of the subject (git's `skip_blank_lines` around it).
fn body(message: &BStr) -> &BStr {
    let blank = |line: &[u8]| line.iter().all(|b| b" \t\n\r".contains(b));
    let mut offset = 0;
    let mut in_subject = false;
    for line in message.lines_with_terminator() {
        if in_subject && blank(line) {
            break;
        }
        in_subject |= !blank(line);
        offset += line.len();
    }
    message[offset..].as_bstr()
}

/// Whether `head` names a branch with no commit yet. gitoxide says so also of a branch whose file
/// Windows refuses to open (held by another program): looked for again in the files, and an error
/// when it is there.
fn unborn(repo: &gix::Repository, head: &gix::Head<'_>) -> InprocResult<bool> {
    use crate::git::gitdir::{BranchInFiles, GitDirs, branch_in_files};
    if !head.is_unborn() {
        return Ok(false);
    }
    let branch = head.referent_name().ok_or("a HEAD that names nothing")?;
    let dirs = GitDirs {
        git_dir: repo.git_dir().to_path_buf(),
        common_dir: repo.common_dir().to_path_buf(),
    };
    match branch_in_files(&dirs, branch.as_bstr()) {
        BranchInFiles::Missing => Ok(true),
        _ => Err("the branch checked out can't be read".into()),
    }
}

/// `git rev-parse --verify --quiet HEAD`: the checked-out commit, `None` on an unborn branch.
pub fn head_commit(root: &str) -> InprocResult<Option<String>> {
    let repo = open(root)?;
    let mut head = repo.head().map_err(err)?;
    if unborn(&repo, &head)? {
        return Ok(None);
    }
    Ok(Some(head.peel_to_commit().map_err(err)?.id.to_string()))
}

/// `git symbolic-ref --quiet HEAD` with `refs/heads/` removed: the current branch, `None`
/// when detached.
pub fn head_branch(root: &str) -> InprocResult<Option<String>> {
    let repo = open(root)?;
    Ok(repo
        .head_name()
        .map_err(err)?
        .map(|name| name.as_bstr().to_string().replace("refs/heads/", ""))
        .filter(|name| !name.is_empty()))
}

/// `git for-each-ref --format=REF_FORMAT` limited to branches, remote branches and tags, the
/// refs [`crate::git::parse::parse_refs`] reads, with the same upstream and `[ahead N, behind
/// M]` / `[gone]` tracking columns.
pub fn refs_output(root: &str) -> InprocResult<String> {
    let repo = open(root)?;
    let head = repo.head_name().map_err(err)?;
    let platform = repo.references().map_err(err)?;
    let mut refs = Vec::new();
    for prefix in ["refs/heads/", "refs/remotes/", "refs/tags/"] {
        for reference in platform
            .prefixed(prefix.as_bytes().as_bstr())
            .map_err(err)?
        {
            refs.push(reference.map_err(err)?);
        }
    }
    refs.sort_by(|a, b| a.name().as_bstr().cmp(b.name().as_bstr()));

    // Counted once for the two commits: without a commit-graph a branch far from its upstream takes
    // seconds, and the history waits for them.
    let mode = super::inproc_cache::read_mode();
    let cuts = super::gitdir::cuts_of(root);
    let before = super::inproc_cache::ahead_behind(root, cuts);
    let mut counted = Counts::new();
    let mut looked = false;
    let mut far = |tip: gix::ObjectId, upstream: gix::ObjectId| -> InprocResult<(usize, usize)> {
        let both = (tip, upstream);
        let counts = match before.get(&both).or(counted.get(&both)) {
            Some(counts) => *counts,
            None => {
                if tip != upstream && !std::mem::replace(&mut looked, true) {
                    // The parents left out can be there all the same: only git counts without them.
                    nothing_cut(&repo)?;
                    replaced_as_opened(&repo)?;
                }
                BRANCHES_COUNTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                super::inproc_walk::ahead_behind(&repo, tip, upstream)?
            }
        };
        counted.insert(both, counts);
        Ok(counts)
    };
    let mut out = String::new();
    for mut reference in refs {
        let name = reference.name().to_owned();
        // `%(objectname)`: through symbolic refs, but not through tags.
        let target = reference.follow_to_object().map_err(err)?.detach();
        // `%(*objectname)`: what an annotated tag points to, through nested tags.
        let object = repo.find_object(target).map_err(err)?;
        let kind = object.kind;
        let (deref, deref_kind) = match kind {
            gix::object::Kind::Tag => {
                let tagged = object.peel_tags_to_end().map_err(err)?;
                (tagged.id.to_string(), tagged.kind.to_string())
            }
            _ => (String::new(), String::new()),
        };
        let (mut upstream, mut remote, mut remote_ref, mut track) =
            (String::new(), String::new(), String::new(), String::new());
        if name.category() == Some(gix::reference::Category::LocalBranch)
            && let Some(info) = upstream_of(&repo, name.as_ref(), target, &mut far)?
        {
            (upstream, remote, remote_ref, track) = info;
        }
        let is_head = if head.as_ref() == Some(&name) {
            "*"
        } else {
            " "
        };
        out.push_str(&format!(
            "{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\x1f{}\n",
            name.as_bstr(),
            target,
            deref,
            upstream,
            remote,
            remote_ref,
            track,
            is_head,
            kind,
            deref_kind
        ));
    }
    if counted != *before {
        super::inproc_cache::put_ahead_behind(root, mode, cuts, counted);
    }
    Ok(out)
}

static BRANCHES_COUNTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How many branches were counted against their upstream so far, for tests that check a refresh does
/// not count again what did not move.
#[doc(hidden)]
pub fn branches_counted() -> usize {
    BRANCHES_COUNTED.load(std::sync::atomic::Ordering::Relaxed)
}

/// `%(upstream)`, `%(upstream:remotename)`, `%(upstream:remoteref)` and `%(upstream:track)` of
/// a local branch, or `None` when it has no upstream.
fn upstream_of(
    repo: &gix::Repository,
    branch: &gix::refs::FullNameRef,
    tip: gix::ObjectId,
    far: &mut dyn FnMut(gix::ObjectId, gix::ObjectId) -> InprocResult<(usize, usize)>,
) -> InprocResult<Option<(String, String, String, String)>> {
    use gix::remote::Direction;
    let short = branch.shorten();
    let config = repo.config_snapshot();
    let section = |key: &str| config.string(format!("branch.{short}.{key}").as_str());
    let (Some(remote), Some(merge)) = (section("remote"), section("merge")) else {
        return Ok(None);
    };
    let tracking = if remote.as_slice() == b"." {
        // A local upstream: the merge ref itself.
        repo.branch_remote_ref_name(branch, Direction::Fetch)
    } else {
        repo.branch_remote_tracking_ref_name(branch, Direction::Fetch)
    };
    let tracking = match tracking {
        None => return Ok(None),
        Some(name) => name.map_err(err)?,
    };
    let track = match repo.try_find_reference(tracking.as_ref()).map_err(err)? {
        None => "[gone]".to_string(),
        Some(mut upstream) => {
            let upstream = upstream.peel_to_id().map_err(err)?.detach();
            // As git counts them (`git rev-list --left-right tip...upstream`), walked as git
            // walks it: gix's walk with hidden tips counted commits the other side has when dates
            // are out of order (code review of 2026-11-25, M27).
            let (ahead, behind) = far(tip, upstream)?;
            match (ahead, behind) {
                (0, 0) => String::new(),
                (a, 0) => format!("[ahead {a}]"),
                (0, b) => format!("[behind {b}]"),
                (a, b) => format!("[ahead {a}, behind {b}]"),
            }
        }
    };
    Ok(Some((
        tracking.as_bstr().to_string(),
        remote.to_string(),
        merge.to_string(),
        track,
    )))
}

/// `git stash list -z --format=STASH_FORMAT`: `%H`, `stash@{N}`, the reflog message, the
/// author date and the parents of each stash, newest first.
pub fn stash_output(root: &str) -> InprocResult<String> {
    let repo = open(root)?;
    let Some(stash) = repo.try_find_reference("refs/stash").map_err(err)? else {
        return Ok(String::new());
    };
    let mut log = stash.log_iter();
    let Some(entries) = log.rev().map_err(err)? else {
        return Ok(String::new());
    };
    let mut out = String::new();
    for (n, entry) in entries.enumerate() {
        let entry = entry.map_err(err)?;
        if entry.new_oid.is_null() {
            return Err("a stash reflog entry without a commit".into());
        }
        let commit = repo.find_commit(entry.new_oid).map_err(err)?;
        let decoded = commit.decode().map_err(err)?;
        let parents: Vec<String> = decoded.parents().map(|id| id.to_string()).collect();
        out.push_str(&format!(
            "{}\x1fstash@{{{n}}}\x1f{}\x1f{}\x1f{}\0",
            entry.new_oid,
            entry.message,
            decoded.author().map_err(err)?.seconds(),
            parents.join(" ")
        ));
    }
    Ok(out)
}

/// `git worktree list --porcelain -z` for a repository without linked worktrees, the common
/// case; with linked worktrees git lists them.
pub fn worktree_output(root: &str) -> InprocResult<String> {
    let repo = open(root)?;
    let linked = repo.common_dir().join("worktrees");
    if std::fs::read_dir(&linked).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err("linked worktrees".into());
    }
    if repo.is_bare() {
        return Err("bare repository".into());
    }
    let workdir = repo.workdir().ok_or("no working tree")?;
    let path = crate::git::discover::canonical_path(workdir).map_err(err)?;
    let path = path.to_str().ok_or("non-UTF-8 path")?.replace('\\', "/");
    let mut head = repo.head().map_err(err)?;
    let id = match unborn(&repo, &head)? {
        true => gix::ObjectId::null(repo.object_hash()),
        false => head.peel_to_commit().map_err(err)?.id,
    };
    let branch = match repo.head_name().map_err(err)? {
        Some(name) => format!("branch {}", name.as_bstr()),
        None => "detached".to_string(),
    };
    Ok(format!("worktree {path}\0HEAD {id}\0{branch}\0\0"))
}

/// `git remote`: the names of the configured remotes, sorted.
pub fn remote_output(root: &str) -> InprocResult<String> {
    let repo = super::inproc::open_without_references(root)?;
    let common = repo.common_dir();
    // git also reads a remote from each file in these; old `git init` templates leave
    // `branches` there empty.
    let defines_remotes = |dir: std::path::PathBuf| {
        dir.exists() && std::fs::read_dir(&dir).map_or(true, |mut entries| entries.next().is_some())
    };
    if defines_remotes(common.join("remotes")) || defines_remotes(common.join("branches")) {
        return Err("remotes defined outside the configuration".into());
    }
    let config = repo.config_snapshot();
    let mut names: Vec<String> = Vec::new();
    if let Some(sections) = config.plumbing().sections_by_name("remote") {
        for section in sections {
            let Some(name) = section.header().subsection_name() else {
                continue;
            };
            if section.body().num_values() == 0 {
                continue;
            }
            let name = name.to_string();
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names.sort();
    Ok(names.into_iter().map(|name| name + "\n").collect())
}

/// `git remote -v`: the names and URLs of the configured remotes.
pub fn remote_v_output(root: &str) -> InprocResult<String> {
    let repo = super::inproc::open_without_references(root)?;
    let common = repo.common_dir();
    let defines_remotes = |dir: std::path::PathBuf| {
        dir.exists() && std::fs::read_dir(&dir).map_or(true, |mut entries| entries.next().is_some())
    };
    if defines_remotes(common.join("remotes")) || defines_remotes(common.join("branches")) {
        return Err("remotes defined outside the configuration".into());
    }
    let config = repo.config_snapshot();
    let mut names: Vec<String> = Vec::new();
    if let Some(sections) = config.plumbing().sections_by_name("remote") {
        for section in sections {
            let Some(name) = section.header().subsection_name() else {
                continue;
            };
            if section.body().num_values() == 0 {
                continue;
            }
            let name = name.to_string();
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names.sort();
    let mut out = String::new();
    for name in &names {
        if let Some(fetch_url) = config.string(&format!("remote.{name}.url")) {
            let fetch_str = fetch_url.to_str().map_err(|_| "remote url is not UTF-8")?;
            out.push_str(&format!(
                "{name}	{fetch_str} (fetch)
"
            ));
            let push_str = config
                .string(&format!("remote.{name}.pushurl"))
                .and_then(|p| p.to_str().ok().map(|s| s.to_string()))
                .unwrap_or_else(|| fetch_str.to_string());
            out.push_str(&format!(
                "{name}	{push_str} (push)
"
            ));
        }
    }
    Ok(out)
}

/// `git config --get-regexp` of [`crate::git::parse::IDENTITY_CONFIG_PATTERN`] (the identity and
/// how commits are signed), reduced to the values in effect.
pub fn identity_output(root: &str) -> InprocResult<String> {
    let repo = super::inproc::open_without_references(root)?;
    let config = repo.config_snapshot();
    let mut out = String::new();
    for key in [
        "user.name",
        "user.email",
        "user.signingkey",
        "gpg.format",
        "commit.template",
        "core.commentchar",
        "core.commentstring",
        "core.hookspath",
        "mailmap.blob",
        "mailmap.file",
    ] {
        if let Some(value) = config.string(key) {
            out.push_str(&format!("{key} {value}\n"));
        }
    }
    // A value git would refuse as a boolean: git answers, and says what it reads.
    if let Some(sign) = config.try_boolean("commit.gpgsign").map_err(err)? {
        out.push_str(&format!("commit.gpgsign {sign}\n"));
    }
    Ok(out)
}

/// `git config --type=bool --get <key>`: the value in effect across the files git reads
/// (system, global, XDG, local, worktree, includes). A value git would refuse as a boolean is
/// an error, so the caller asks git and shows what git says.
pub fn config_bool(root: &str, key: &str) -> InprocResult<Option<bool>> {
    let repo = super::inproc::open_without_references(root)?;
    repo.config_snapshot().try_boolean(key).map_err(err)
}

/// `git for-each-ref --format=%(refname) %(objectname) refs/bisect`.
pub fn bisect_output(root: &str) -> InprocResult<String> {
    let repo = open(root)?;
    let platform = repo.references().map_err(err)?;
    let mut refs = Vec::new();
    for reference in platform.prefixed(b"refs/bisect/".as_bstr()).map_err(err)? {
        let reference = reference.map_err(err)?;
        let id = reference
            .target()
            .try_id()
            .ok_or("symbolic bisect ref")?
            .to_owned();
        refs.push(format!("{} {id}\n", reference.name().as_bstr()));
    }
    refs.sort();
    Ok(refs.concat())
}

/// `git rev-parse --show-superproject-working-tree` for a repository with no other repository
/// above it: empty. Inside another one (a submodule), git answers.
pub fn superproject_output(root: &str) -> InprocResult<String> {
    require_enabled()?;
    let root = std::path::Path::new(root);
    if !root.join(".git").is_dir()
        || root
            .ancestors()
            .skip(1)
            .any(|dir| dir.join(".git").exists())
    {
        return Err("possibly a submodule".into());
    }
    Ok(String::new())
}

/// `git config -z --file .gitmodules --get-regexp ^submodule\.`: every `submodule.*` entry of
/// the working tree's `.gitmodules`, in file order, section and key names in lower case, each
/// `key\nvalue\0`. Entries without a value are left out; [`crate::git::parse`] ignores them
/// anyway.
pub fn gitmodules_output(root: &str) -> InprocResult<String> {
    require_enabled()?;
    let path = std::path::Path::new(root).join(".gitmodules");
    let file =
        gix::config::File::from_path_no_includes(path, gix::config::Source::Local).map_err(err)?;
    gitmodules_listing_of(&file)
}

/// [`gitmodules_output`] of the `.gitmodules` the commit `reference` (a full name, such as
/// `refs/heads/main`, or a full id) points to has, as `git config -z --blob <reference>:.gitmodules
/// --get-regexp ^submodule\.` lists it; `None` when that commit has no `.gitmodules` file.
pub fn gitmodules_at(root: &str, reference: &str) -> InprocResult<Option<String>> {
    require_enabled()?;
    let repo = open(root)?;
    let id = match gix::ObjectId::from_hex(reference.as_bytes()) {
        Ok(id) => id,
        Err(_) => {
            let Some(mut found) = repo.try_find_reference(reference).map_err(err)? else {
                return Err(format!("no reference '{reference}'"));
            };
            found.peel_to_id().map_err(err)?.detach()
        }
    };
    let tree = repo.find_commit(id).map_err(err)?.tree().map_err(err)?;
    let Some(entry) = tree.lookup_entry_by_path(".gitmodules").map_err(err)? else {
        return Ok(None);
    };
    if !entry.mode().is_blob() {
        return Ok(None);
    }
    gitmodules_of_blob(&repo, entry.object_id()).map(Some)
}

/// [`gitmodules_at`] for the `.gitmodules` that is `blob`.
pub(crate) fn gitmodules_of_blob(
    repo: &gix::Repository,
    blob: gix::ObjectId,
) -> InprocResult<String> {
    let blob = repo.find_object(blob).map_err(err)?;
    let file = gix::config::File::from_bytes_no_includes(
        &blob.data,
        gix::config::file::Metadata::from(gix::config::Source::Local),
        Default::default(),
    )
    .map_err(err)?;
    gitmodules_listing_of(&file)
}

/// The `submodule.*` entries of a `.gitmodules` file, as [`gitmodules_output`] lists them.
fn gitmodules_listing_of(file: &gix::config::File) -> InprocResult<String> {
    let mut out = String::new();
    for section in file.sections() {
        let header = section.header();
        if !header.name().eq_ignore_ascii_case(b"submodule") {
            continue;
        }
        let prefix = match header.subsection_name() {
            Some(name) => {
                let name = name.to_str().map_err(|_| "submodule name is not UTF-8")?;
                format!("submodule.{name}.")
            }
            None => "submodule.".to_string(),
        };
        let body = section.body();
        for (key, value) in body {
            if value.is_empty() {
                // The iterator gives `key` (no value, which git prints alone and the parser
                // skips) and `key =` (an empty value) alike; tell them apart when it can.
                if body.values(&key).len() > 1 {
                    return Err("repeated key with an empty value".into());
                }
                if body.value_implicit(&key) == Some(None) {
                    continue;
                }
            }
            let value = value.to_str().map_err(|_| "value is not UTF-8")?;
            out.push_str(&format!("{prefix}{}\n{value}\0", key.to_ascii_lowercase()));
        }
    }
    Ok(out)
}

/// A checked-out submodule's remotes, read from its own configuration file (`config` in its
/// git directory) alone: one file read per submodule on a full refresh, not the opening of a
/// repository with every configuration file it reads. `head_branch` is the branch checked out
/// there. A remote set up in an included or global file is not seen.
pub fn submodule_remote_setup(
    root: &std::path::Path,
    head_branch: Option<&str>,
) -> InprocResult<crate::git::submodule_url::RemoteSetup> {
    require_enabled()?;
    let dirs = crate::git::gitdir::resolve_git_dirs(root).ok_or("not a repository")?;
    let file = gix::config::File::from_path_no_includes(
        dirs.common_dir.join("config"),
        gix::config::Source::Local,
    )
    .map_err(err)?;
    let mut remotes: Vec<(String, Option<String>)> = Vec::new();
    for section in file.sections_by_name("remote").into_iter().flatten() {
        let Some(name) = section.header().subsection_name() else {
            continue;
        };
        let name = lossy(name);
        if !remotes.iter().any(|(known, _)| *known == name) {
            let url = file
                .string(format!("remote.{name}.url").as_str())
                .map(|value| lossy(value.as_ref()));
            remotes.push((name, url));
        }
    }
    let branch_remote = head_branch
        .and_then(|branch| file.string(format!("branch.{branch}.remote").as_str()))
        .map(|value| lossy(value.as_ref()));
    Ok(crate::git::submodule_url::RemoteSetup {
        remotes,
        branch_remote,
    })
}

/// Where the submodule checked out in `folder` is and how far from the commit `recorded`, as
/// `git -C <folder> rev-parse --verify HEAD` and `git rev-list --left-right --count
/// <recorded>...<HEAD>` say it. Its Git folder is opened with its own configuration file only:
/// nothing of the user's changes the answer.
///
/// Left to git: a folder whose `.git` git does not take (it may look above), a format gitoxide
/// does not read, a history git walks differently (shallow, with grafts or replace refs), and a
/// commit missing from a partial clone, which git may fetch.
pub fn submodule_position(
    folder: &std::path::Path,
    recorded: Option<&str>,
) -> InprocResult<crate::git::parse::SubmodulePosition> {
    use crate::git::exec::{DotGit, dot_git_of, git_directory};
    require_enabled()?;
    let dirs = crate::git::gitdir::resolve_git_dirs(folder).ok_or("not a repository")?;
    if dot_git_of(folder) != DotGit::Taken || git_directory(&dirs.git_dir) != Some(true) {
        return Err("git does not take its .git".into());
    }
    crate::git::gitdir::refuse_a_file_never_read(folder).map_err(err)?;
    // The Git folder itself, its path resolved: from the submodule's folder gitoxide joins the
    // `../../.git/modules/…` of its `.git` file, longer than Windows allows in a deep folder.
    let repo = gix::open_opts(
        &dirs.git_dir,
        gix::open::Options::isolated().open_path_as_is(true),
    )
    .map_err(err)?;
    let config = repo.config_snapshot();
    let mut position = crate::git::parse::SubmodulePosition::default();
    let Some(head) = super::inproc::commit_checked_out(folder)? else {
        return Ok(position);
    };
    position.head = Some(head.to_string());
    let Some(recorded) = recorded else {
        return Ok(position);
    };
    let recorded = gix::ObjectId::from_hex(recorded.as_bytes()).map_err(err)?;
    if recorded == head {
        position.ahead_behind = Some((0, 0));
        return Ok(position);
    }
    if repo.find_commit(head).is_err() {
        return Err("the commit checked out is not there".into());
    }
    if !repo.has_object(recorded) {
        // An included file, not read here, may say so too.
        let partial = config.string("extensions.partialClone").is_some()
            || ["include", "includeIf"]
                .iter()
                .any(|section| config.plumbing().sections_by_name(section).is_some())
            || config
                .plumbing()
                .sections_by_name("remote")
                .into_iter()
                .flatten()
                .any(|remote| remote.contains_value_name("promisor"));
        if partial {
            return Err("a commit missing from a partial clone".into());
        }
        position.recorded_missing = true;
        return Ok(position);
    }
    walk_supported(&repo)?;
    let (behind, ahead) = super::inproc_walk::ahead_behind(&repo, recorded, head)?;
    let count = |commits: usize| i32::try_from(commits).map_err(err);
    position.ahead_behind = Some((count(ahead)?, count(behind)?));
    Ok(position)
}

/// The commits recorded for `paths` in `HEAD` where they are gitlinks (submodules), as
/// `git ls-tree -z HEAD -- <paths>` lists them; empty on an unborn branch.
/// The paths among `paths` that are gitlinks (submodules) in the index of the repository at
/// `root`, at any stage: the folders git treats as submodules there.
pub fn index_gitlinks(root: &str, paths: &[&str]) -> InprocResult<HashSet<String>> {
    require_enabled()?;
    let repo = open(root)?;
    let index = super::inproc::index_of(&repo)?;
    let wanted: HashSet<&[u8]> = paths.iter().map(|path| path.as_bytes()).collect();
    Ok(index
        .entries()
        .iter()
        .filter(|entry| entry.mode == gix::index::entry::Mode::COMMIT)
        .map(|entry| entry.path(&index))
        .filter(|path| wanted.contains(path.as_bytes()))
        .map(|path| path.to_str_lossy().into_owned())
        .collect())
}

/// The paths among `paths` (from the top, slash-separated) that the index of the repository at
/// `root` tracks: an entry at any stage, or a folder of a sparse index above it. One read of the
/// index, then a lookup per path. With `core.ignoreCase` a path the index has in another case
/// is tracked too (a case-insensitive file system finds the tracked `docs/guide.md` at
/// `Docs/guide.md`). Each path found maps to the index's own spelling of it.
pub fn index_tracks(root: &str, paths: &[String]) -> InprocResult<HashMap<String, String>> {
    require_enabled()?;
    let repo = open(root)?;
    let index = super::inproc::index_of(&repo)?;
    let sparse_folder_above = |path: &str| {
        path.match_indices('/').any(|(at, _)| {
            let folder = &path[..=at];
            [folder, folder.trim_end_matches('/')].iter().any(|name| {
                index
                    .entry_by_path(name.as_bytes().as_bstr())
                    .is_some_and(|entry| entry.mode == gix::index::entry::Mode::DIR)
            })
        })
    };
    let mut tracked: HashMap<String, String> = paths
        .iter()
        .filter(|path| {
            index.entry_range(path.as_bytes().as_bstr()).is_some()
                || (index.is_sparse() && sparse_folder_above(path))
        })
        .map(|path| (path.clone(), path.clone()))
        .collect();
    if tracked.len() < paths.len() && repo.filesystem_options().map_err(err)?.ignore_case {
        tracked.extend(tracked_in_another_case(
            paths.iter().filter(|path| !tracked.contains_key(*path)),
            index.entries().iter().map(|entry| {
                let path = entry.path(&index).to_str_lossy();
                if entry.mode == gix::index::entry::Mode::DIR && !path.ends_with('/') {
                    Cow::Owned(format!("{path}/"))
                } else {
                    path
                }
            }),
        ));
    }
    Ok(tracked)
}

/// The names in the index of the repository at `root`, at any stage, of the files at `paths` (from the
/// top, slash-separated, their bytes compared as they are) and under them, each followed by a NUL,
/// as `git ls-files -z -- <paths>` prints them.
pub fn index_names_under(root: &str, paths: &[String]) -> InprocResult<Vec<u8>> {
    require_enabled()?;
    let repo = open(root)?;
    let index = super::inproc::index_of(&repo)?;
    if index.is_sparse() {
        return Err("a sparse index".into());
    }
    let mut names = Vec::new();
    for path in paths {
        if index.entry_range(path.as_bytes().as_bstr()).is_some() {
            names.extend_from_slice(path.as_bytes());
            names.push(0);
        }
        let folder = format!("{path}/");
        if let Some(under) = index.prefixed_entries(folder.as_bytes().as_bstr()) {
            for entry in under {
                names.extend_from_slice(entry.path(&index));
                names.push(0);
            }
        }
    }
    Ok(names)
}

/// The paths among `paths` that one of `tracked` names in another case, or that lie under a
/// folder of `tracked` (a folder entry of a sparse index, ending with `/`) named in another
/// case, each with that spelling. Folded to Unicode lowercase, a superset of the ASCII folding
/// git does: the caller checks on disk that the path is the tracked file.
pub(crate) fn tracked_in_another_case<'a, T: AsRef<str>>(
    paths: impl Iterator<Item = &'a String>,
    tracked: impl Iterator<Item = T>,
) -> Vec<(String, String)> {
    let mut wanted: HashMap<String, Vec<&'a String>> = HashMap::new();
    for path in paths {
        wanted.entry(path.to_lowercase()).or_default().push(path);
    }
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut folders: HashMap<String, String> = HashMap::new();
    for entry in tracked {
        let entry = entry.as_ref();
        let folded = entry.to_lowercase();
        if folded.ends_with('/') {
            folders.insert(folded, entry.to_string());
        } else if let Some(originals) = wanted.remove(&folded) {
            found.extend(
                originals
                    .into_iter()
                    .map(|path| (path.clone(), entry.to_string())),
            );
        }
    }
    if !folders.is_empty() {
        for (path, originals) in wanted {
            let folder = path
                .match_indices('/')
                .find_map(|(at, _)| folders.get(&path[..=at]));
            if let Some(folder) = folder {
                found.extend(
                    originals
                        .into_iter()
                        .map(|path| (path.clone(), folder.clone())),
                );
            }
        }
    }
    found
}

/// In a sparse checkout whose git clears the Skip Worktree bit of every file it finds on disk as
/// it reads the index (`core.sparseCheckout` on, `sparse.expectFilesOutsideOfPatterns` not), the
/// files among `paths` (from the top) whose entry in the index file still has the bit: what git
/// lists and discards as any file while it is there, and leaves out once it is gone. `None`
/// outside such a sparse checkout, with no read of the index. A path under a folder a sparse
/// index keeps as one entry is an error (the caller asks git, which expands it): whether the
/// folder has that file is in the tree, not in the index.
pub fn skip_worktree_in_index_file(
    root: &str,
    paths: &[String],
) -> InprocResult<Option<Vec<String>>> {
    require_enabled()?;
    let repo = open(root)?;
    let config = repo.config_snapshot();
    if config.try_boolean("core.sparseCheckout").map_err(err)? != Some(true)
        || config
            .try_boolean("sparse.expectFilesOutsideOfPatterns")
            .map_err(err)?
            == Some(true)
    {
        return Ok(None);
    }
    let index = super::inproc::index_of(&repo)?;
    let mut marked = Vec::new();
    for path in paths {
        match index.entry_by_path(path.as_bytes().as_bstr()) {
            Some(entry) => {
                if entry
                    .flags
                    .contains(gix::index::entry::Flags::SKIP_WORKTREE)
                {
                    marked.push(path.clone());
                }
            }
            None => {
                let in_a_sparse_folder = path.match_indices('/').any(|(at, _)| {
                    let folder = &path[..=at];
                    [folder, folder.trim_end_matches('/')].iter().any(|name| {
                        index
                            .entry_by_path(name.as_bytes().as_bstr())
                            .is_some_and(|entry| entry.mode == gix::index::entry::Mode::DIR)
                    })
                });
                if in_a_sparse_folder {
                    return Err("a path in a folder of the sparse index".into());
                }
            }
        }
    }
    Ok(Some(marked))
}

/// What a `git reset --hard` to `HEAD` could take along that git saves nowhere first
/// ([`lost_by_a_reset`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LostByAReset {
    Nothing,
    /// A file marked *Assume Unchanged* that is not as the index knows it, or something else
    /// where a tracked file, folder or submodule is.
    Something,
    /// Nothing of those, in a sparse checkout, where the changes of a file out of its folders
    /// would go too: whether there are any changes at all is still to look at.
    ChangesOutOfTheCone,
}

/// Looks for what a `git reset --hard` would take along in the working tree at `root`: one read of
/// the index, a `stat` of each file marked *Assume Unchanged* and of each submodule, and the
/// listing of each tracked folder on disk, on several threads (never a `stat` of every file).
pub(crate) fn lost_by_a_reset(root: &str) -> InprocResult<LostByAReset> {
    use gix::index::entry::{Flags, Mode};
    use std::sync::atomic::{AtomicBool, Ordering};
    require_enabled()?;
    let repo = open(root)?;
    let sparse = repo
        .config_snapshot()
        .try_boolean("core.sparseCheckout")
        .map_err(err)?
        == Some(true);
    let index = super::inproc::index_of(&repo)?;
    let index: &gix::index::State = &index;
    let on_disk = |path: &[u8]| {
        gix::path::from_byte_slice(path)
            .map(|path| std::path::Path::new(root).join(path))
            .map_err(err)
    };
    let mut folders: HashSet<&[u8]> = HashSet::from([&b""[..]]);
    let mut last: &[u8] = b"";
    for entry in index.entries() {
        let path: &[u8] = entry.path(index);
        if entry.flags.contains(Flags::ASSUME_VALID) {
            let same = std::fs::symlink_metadata(on_disk(path)?).is_ok_and(|found| {
                let modified = found.modified().ok().and_then(|time| {
                    let time = time.duration_since(std::time::UNIX_EPOCH).ok()?;
                    u32::try_from(time.as_secs()).ok()
                });
                !found.is_dir()
                    && found.len() == u64::from(entry.stat.size)
                    && modified == Some(entry.stat.mtime.secs)
            });
            if !same {
                return Ok(LostByAReset::Something);
            }
        }
        if entry.mode == Mode::COMMIT
            && std::fs::symlink_metadata(on_disk(path)?).is_ok_and(|found| !found.is_dir())
        {
            return Ok(LostByAReset::Something);
        }
        let folder = path.iter().rposition(|b| *b == b'/').unwrap_or(0);
        if path[..folder] == *last {
            continue;
        }
        last = &path[..folder];
        let mut above = last;
        while folders.insert(above) {
            above = &above[..above.iter().rposition(|b| *b == b'/').unwrap_or(0)];
        }
    }
    let list: Vec<&[u8]> = folders.iter().copied().collect();
    let (found, failed) = (AtomicBool::new(false), AtomicBool::new(false));
    // Whether a tracked folder, or a file tracked in it, has something else in its place.
    let replaced = |folder: &[u8]| -> InprocResult<bool> {
        let entries = match std::fs::read_dir(on_disk(folder)?) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => return Ok(true),
            Err(error) => return Err(err(error)),
        };
        for entry in entries {
            let entry = entry.map_err(err)?;
            let kind = entry.file_type().map_err(err)?;
            if kind.is_file() {
                // In a tracked folder's place: its own listing says so.
                continue;
            }
            let name = entry.file_name();
            let Ok(name) = gix::path::os_str_into_bstr(&name) else {
                continue;
            };
            let mut path = folder.to_vec();
            if !path.is_empty() {
                path.push(b'/');
            }
            path.extend_from_slice(name);
            let tracked_as_a_file = || {
                index
                    .entry_by_path(path.as_bstr())
                    .is_some_and(|entry| entry.mode != Mode::COMMIT && entry.mode != Mode::DIR)
            };
            let other = if kind.is_dir() {
                tracked_as_a_file()
            } else {
                folders.contains(path.as_slice())
            };
            if other {
                return Ok(true);
            }
        }
        Ok(false)
    };
    let look = |folders: &[&[u8]]| {
        for folder in folders {
            if found.load(Ordering::Relaxed) || failed.load(Ordering::Relaxed) {
                return;
            }
            match replaced(folder) {
                Ok(false) => {}
                Ok(true) => found.store(true, Ordering::Relaxed),
                Err(_) => failed.store(true, Ordering::Relaxed),
            }
        }
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    if list.len() < 64 || threads == 1 {
        look(&list);
    } else {
        std::thread::scope(|scope| {
            for part in list.chunks(list.len().div_ceil(threads)) {
                scope.spawn(|| look(part));
            }
        });
    }
    if failed.load(Ordering::Relaxed) {
        return Err("a tracked folder could not be read".into());
    }
    Ok(if found.load(Ordering::Relaxed) {
        LostByAReset::Something
    } else if sparse {
        LostByAReset::ChangesOutOfTheCone
    } else {
        LostByAReset::Nothing
    })
}

/// Every gitlink of the index of the repository at `root` at stage 0, with the commit it
/// records: `git ls-files -s` lines of mode `160000`, in one pass over the index.
pub fn index_gitlinks_with_ids(root: &str) -> InprocResult<Vec<(String, String)>> {
    Ok(index_gitlinks_at_every_stage(root)?
        .into_iter()
        .filter(|(_, _, stage)| *stage == 0)
        .map(|(path, id, _)| (path, id))
        .collect())
}

/// Every gitlink of the index, `(path, commit, stage)`: those of `git ls-files -s`.
pub fn index_gitlinks_at_every_stage(root: &str) -> InprocResult<Vec<(String, String, u32)>> {
    require_enabled()?;
    let repo = open(root)?;
    let index = super::inproc::index_of(&repo)?;
    Ok(index
        .entries()
        .iter()
        .filter(|entry| entry.mode == gix::index::entry::Mode::COMMIT)
        .map(|entry| {
            (
                entry.path(&index).to_str_lossy().into_owned(),
                entry.id.to_string(),
                entry.stage_raw(),
            )
        })
        .collect())
}

pub fn gitlinks(
    root: &str,
    paths: &[&str],
) -> InprocResult<std::collections::HashMap<String, String>> {
    let repo = open(root)?;
    let mut head = repo.head().map_err(err)?;
    if unborn(&repo, &head)? {
        return Ok(Default::default());
    }
    let tree = head.peel_to_commit().map_err(err)?.tree().map_err(err)?;
    let mut out = std::collections::HashMap::new();
    for &path in paths {
        if let Some(entry) = tree.lookup_entry_by_path(path).map_err(err)?
            && entry.mode().is_commit()
        {
            out.insert(path.to_string(), entry.object_id().to_string());
        }
    }
    Ok(out)
}
