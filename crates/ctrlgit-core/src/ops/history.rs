//! Reading history: blame, files at a revision, a file's history, the reflog, commit search.

use super::*;

pub fn get_blame(root: &str, file_path: &str) -> AppResult<String> {
    let output = git_exec(root, &["blame", "--line-porcelain", "--", file_path])?;
    Ok(output)
}

/// Where a commit is under the newest ones, for the graph to reach it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitDown {
    /// After this many others.
    After(usize),
    /// Past the limit given.
    Farther,
    /// In the history of no branch, tag or `HEAD`: rewritten, or reset away.
    Nowhere,
}

/// How far down the history of the branches, the tags and `HEAD` the commit `hash` is, looking no
/// farther than `most`: `git rev-list --boundary`, whose last lines name it when a commit listed
/// is its child. `is_tip`: a branch, a tag or `HEAD` is on it, and nothing need be.
pub fn commit_down(root: &str, hash: &str, is_tip: bool, most: usize) -> AppResult<CommitDown> {
    not_an_option(hash, "commit")?;
    let hidden = format!("^{hash}");
    let args = [
        "rev-list",
        "--boundary",
        "--branches",
        "--remotes",
        "--tags",
        "--ignore-missing",
        "HEAD",
        &hidden,
    ];
    let enough = AtomicBool::new(false);
    let boundary = format!("-{hash}");
    let (mut before, mut seen) = (0, is_tip);
    let mut rest = String::new();
    git_exec_stream(root, &args, &[], &enough, &mut |bytes| {
        rest.push_str(&String::from_utf8_lossy(bytes));
        while let Some(end) = rest.find('\n') {
            let line = &rest[..end];
            seen |= line == boundary;
            before += usize::from(!line.starts_with('-'));
            rest.drain(..=end);
        }
        if before > most {
            enough.store(true, Ordering::Relaxed);
        }
    })?;
    Ok(if before > most {
        CommitDown::Farther
    } else if seen {
        CommitDown::After(before)
    } else {
        CommitDown::Nowhere
    })
}

/// The last 100 commits whose message (or author, or hash) contains `query` as text.
pub fn search_commits(root: &str, query: &str, mode: &str) -> AppResult<Vec<String>> {
    let mut args = vec!["log", "--format=%H", "-n", "100", "--fixed-strings"];
    let pattern;
    match mode {
        "author" => {
            pattern = format!("--author={}", query);
            args.push(&pattern);
        }
        "hash" => {
            args.push(query);
        }
        _ => {
            pattern = format!("--grep={}", query);
            args.push(&pattern);
        }
    }

    let output = git_exec(root, &args).unwrap_or_default();
    let hashes: Vec<String> = output
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(hashes)
}

/// Blame of the working-tree file `file_path`, remembered until `HEAD` or the file changes.
pub fn get_file_blame(root: &str, file_path: &str) -> AppResult<FileBlameResult> {
    get_file_blame_with(root, file_path, false)
}

/// [`get_file_blame`], with `-w -M` when `ignore_whitespace_and_moves` (the
/// `ctrlgit.blame.ignoreWhitespaceAndMoves` setting): whitespace-only changes and lines moved
/// within the file keep the commit that wrote them.
pub fn get_file_blame_with(
    root: &str,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<FileBlameResult> {
    crate::git::inproc::config_checked_once(|| {
        file_blame_with(root, file_path, ignore_whitespace_and_moves)
    })
}

fn file_blame_with(
    root: &str,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<FileBlameResult> {
    use crate::git::inproc_cache;
    if let Some(blame) = inproc_cache::file_blame(root, file_path, ignore_whitespace_and_moves) {
        return Ok(blame);
    }
    // Read the key first: a commit or an edit while git runs then misses the cache.
    let key = inproc_cache::blame_cache_key(root, file_path, ignore_whitespace_and_moves);
    let blame = read_file_blame(root, file_path, ignore_whitespace_and_moves)?;
    if let Some(key) = key {
        inproc_cache::put_file_blame(key, &blame);
    }
    Ok(blame)
}

fn read_file_blame(
    root: &str,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<FileBlameResult> {
    // A file missing from the disk is blamed as `HEAD` has it, as the file view shows it: without
    // a revision git refuses (*Cannot lstat*).
    let missing = std::fs::symlink_metadata(std::path::Path::new(root).join(file_path))
        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound);
    let commit = missing.then_some("HEAD");
    let (lines, content) = run_blame(root, commit, file_path, ignore_whitespace_and_moves)?;
    Ok(FileBlameResult {
        path: file_path.to_string(),
        revision: None,
        lines,
        content,
    })
}

/// `git blame --line-porcelain`: who wrote each line, and the lines themselves, which git repeats
/// after a tab. The file is not read again beside it: it is the text git blamed (a symbolic
/// link's target, never the file it leads to, which may be `/dev/zero` or out of the repository),
/// and bytes that are not UTF-8 are shown as U+FFFD.
fn run_blame(
    root: &str,
    commit: Option<&str>,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<(Vec<BlameLine>, Vec<String>)> {
    let mut args = vec!["blame", "--line-porcelain"];
    if ignore_whitespace_and_moves {
        args.extend(["-w", "-M"]);
    }
    args.extend(commit);
    args.extend(["--", file_path]);
    let raw = git_exec(root, &args)?;
    let content = raw
        .lines()
        .filter_map(|line| line.strip_prefix('\t'))
        .map(str::to_string)
        .collect();
    Ok((parse_blame(&raw), content))
}

/// Why a file has no blame to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlameFailure {
    /// Its text is over the limit asked for: this many bytes.
    TooLarge(u64),
    /// No commit has the file yet: it is untracked, or nothing is committed.
    NotCommitted,
    /// What git said.
    Git(String),
}

/// The blame a view shows of `file_path`: the working tree's, or as committed in `rev`
/// ([`get_file_blame_with`], [`get_file_blame_at`]), of a file of at most `max_bytes` when a
/// limit is given. git writes about 400 bytes for each line, so a file over the limit is not
/// blamed at all.
pub fn blame_to_show(
    root: &str,
    rev: Option<&str>,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
    max_bytes: Option<u64>,
) -> Result<FileBlameResult, BlameFailure> {
    if let Some(max) = max_bytes
        && let Some(size) = file_size(root, rev, file_path).filter(|size| *size > max)
    {
        return Err(BlameFailure::TooLarge(size));
    }
    match rev {
        Some(rev) => get_file_blame_at(root, rev, file_path, ignore_whitespace_and_moves),
        None => get_file_blame_with(root, file_path, ignore_whitespace_and_moves),
    }
    .map_err(|error| {
        // git's own words, in English whatever the user's language (`exec.rs`, `LC_MESSAGES`):
        // "no such path 'a.txt' in HEAD", and before the first commit "no such ref: HEAD".
        let said = error.to_string();
        if rev.is_none() && (said.contains("no such path") || said.contains("no such ref: HEAD")) {
            BlameFailure::NotCommitted
        } else {
            BlameFailure::Git(said)
        }
    })
}

/// Blame of `file_path` as committed in `rev`: what a commit's diff shows, which need not be
/// what the working tree has, or even have the file. Remembered, as a commit never changes.
pub fn get_file_blame_at(
    root: &str,
    rev: &str,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<FileBlameResult> {
    not_an_option(rev, "revision")?;
    use crate::git::inproc_cache;
    crate::git::inproc::config_checked_once(|| {
        let commit = checked_commit(root, rev)?;
        if let Some(blame) =
            inproc_cache::file_blame_at(root, &commit, file_path, ignore_whitespace_and_moves)
        {
            return Ok(blame);
        }
        let mode = inproc_cache::read_mode();
        let blame = read_file_blame_at(root, &commit, file_path, ignore_whitespace_and_moves)?;
        inproc_cache::put_file_blame_at(root, mode, &commit, &blame, ignore_whitespace_and_moves);
        Ok(blame)
    })
}

fn read_file_blame_at(
    root: &str,
    commit: &str,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<FileBlameResult> {
    let (lines, content) = run_blame(root, Some(commit), file_path, ignore_whitespace_and_moves)?;
    Ok(FileBlameResult {
        path: file_path.to_string(),
        revision: Some(commit.to_string()),
        lines,
        content,
    })
}

/// The files git tracks, as they are named on disk: not quoted (`-z`), each once (a file in
/// conflict has several stages), and without submodules, which are folders of their own
/// repository (mode `160000`). In a sparse checkout, only those in the working tree: the files
/// left out (`skip-worktree`, tagged `S` by `-t`) are not on disk.
pub fn get_repo_files(root: &str) -> AppResult<Vec<String>> {
    let output = git_exec(root, &["ls-files", "--stage", "-t", "-z"])?;
    let mut files: Vec<String> = output
        .split('\0')
        .filter_map(|entry| {
            let (meta, path) = entry.split_once('\t')?;
            let (tag, meta) = meta.split_once(' ')?;
            (tag != "S" && !meta.starts_with("160000") && !path.is_empty())
                .then(|| path.to_string())
        })
        .collect();
    files.dedup();
    Ok(files)
}

pub fn get_file_content(root: &str, file_path: &str) -> AppResult<String> {
    get_file_bytes(root, file_path).map(lossy_utf8)
}

/// A file's bytes: the working tree copy, or the committed one when it isn't on disk. The working
/// tree's copy only as a regular file inside the repository: a symbolic link is followed while
/// it stays inside, and one to a file outside or to a device (`/dev/zero`, read until memory ran
/// out) is refused with the reason (`contained`).
pub fn get_file_bytes(root: &str, file_path: &str) -> AppResult<Vec<u8>> {
    use crate::contained::{Refusal, read_regular_file_within};
    match read_regular_file_within(root, file_path, u64::MAX) {
        Ok(bytes) => Ok(bytes),
        Err(Refusal::Missing) => git_exec_bytes(root, &["show", &format!("HEAD:{}", file_path)]),
        Err(refusal) => Err(AppError::Refused(refusal.describe(file_path))),
    }
}

/// A file read for a view that shows it whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileToShow {
    Bytes(Vec<u8>),
    /// Over the limit asked for, and so not read: its size in bytes.
    TooLarge(u64),
}

/// The bytes of `file_path` to show: the working tree's, or `HEAD`'s when it is not on the disk
/// ([`get_file_bytes`]), or as committed in `rev`. With a limit, a file over `max_bytes` is not
/// read. Never on the window's thread: a read of any size, and `git show` for a file missing
/// from the disk.
pub fn file_to_show(
    root: &str,
    rev: Option<&str>,
    file_path: &str,
    max_bytes: Option<u64>,
) -> AppResult<FileToShow> {
    use crate::contained::{Refusal, read_regular_file_within};
    if let Some(rev) = rev {
        not_an_option(rev, "revision")?;
    } else {
        match read_regular_file_within(root, file_path, max_bytes.unwrap_or(u64::MAX)) {
            Ok(bytes) => return Ok(FileToShow::Bytes(bytes)),
            Err(Refusal::TooLarge(size)) => return Ok(FileToShow::TooLarge(size)),
            Err(Refusal::Missing) => {}
            Err(refusal) => return Err(AppError::Refused(refusal.describe(file_path))),
        }
    }
    let rev = rev.unwrap_or("HEAD");
    if let Some(max) = max_bytes
        && let Some(size) = size_in_commit(root, rev, file_path).filter(|size| *size > max)
    {
        return Ok(FileToShow::TooLarge(size));
    }
    crate::repo::read_file_raw_bytes(root, Some(rev), file_path).map(FileToShow::Bytes)
}

/// How many bytes `file_path` has in the working tree (`HEAD`'s when it is not on the disk), or
/// in `rev`; `None` when that can't be told without reading it.
pub fn file_size(root: &str, rev: Option<&str>, file_path: &str) -> Option<u64> {
    use crate::contained::{Refusal, metadata_within};
    if rev.is_none() {
        match metadata_within(root, file_path) {
            Ok((_, meta)) => return Some(meta.len()),
            Err(Refusal::Missing) => {}
            Err(_) => return None,
        }
    }
    size_in_commit(root, rev.unwrap_or("HEAD"), file_path)
}

/// The size of `file_path`'s blob in `rev`, from its header: in process, or with
/// `git cat-file -s`.
fn size_in_commit(root: &str, rev: &str, file_path: &str) -> Option<u64> {
    use crate::git::inproc;
    not_an_option(rev, "revision").ok()?;
    if inproc::enabled()
        && let Ok(size) = inproc::tree_file_sizes(root, None, rev, file_path)
    {
        return Some(size);
    }
    git_exec(root, &["cat-file", "-s", &format!("{rev}:{file_path}")])
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Whether `commit` is in the history of `descendant` (`git merge-base --is-ancestor`), as
/// the commit menu asks when the rows loaded can't tell. Anything git refuses (an unknown
/// commit, a name that would be an option) is a no.
pub fn is_in_history_of(root: &str, commit: &str, descendant: &str) -> bool {
    not_an_option(commit, "commit").is_ok()
        && not_an_option(descendant, "commit").is_ok()
        && git_exec(root, &["merge-base", "--is-ancestor", commit, descendant]).is_ok()
}

/// The commit `rev` names, after refusing what git would take for an option.
fn checked_commit(root: &str, rev: &str) -> AppResult<String> {
    resolve_commit(root, not_an_option(rev, "revision")?)
}

/// Where to read a file's history from, for the commit `at` on screen, `None` for the working
/// tree: `HEAD` when it holds that commit, or else the newest local branch that does, or else
/// the newest remote one, or else the commit itself (a stash, a commit left behind by a reset).
/// A file only another branch has has no history from `HEAD`, and `at` alone would leave out
/// the commits after it. The other branches that hold it are given to choose from.
pub fn file_history_start(root: &str, at: Option<&str>) -> AppResult<FileHistoryStart> {
    if let Some(value) = at {
        not_an_option(value, "revision")?;
    }
    let head = || FileHistoryStart {
        rev: "HEAD".to_string(),
        branches: Vec::new(),
    };
    let Some(at) = at else { return Ok(head()) };
    let commit = checked_commit(root, at)?;
    if git_exec(root, &["merge-base", "--is-ancestor", &commit, "HEAD"]).is_ok() {
        return Ok(head());
    }
    let refs = git_exec(
        root,
        &[
            "for-each-ref",
            "--contains",
            &commit,
            "--sort=-committerdate",
            "--format=%(committerdate:unix) %(objectname) %(refname)",
            "refs/heads",
            "refs/remotes",
        ],
    )
    .unwrap_or_default();
    // `origin/HEAD` only names one of the others.
    let refs = refs.lines().filter_map(|line| {
        let mut fields = line.splitn(3, ' ');
        Some((fields.next()?, fields.next()?, fields.next()?))
    });
    let refs =
        refs.filter(|(_, _, name)| !(name.starts_with("refs/remotes/") && name.ends_with("/HEAD")));
    let (mut branches, mut remote): (Vec<_>, Vec<_>) =
        refs.partition(|(_, _, name)| name.starts_with("refs/heads/"));
    bring_the_furthest_first(
        root,
        if branches.is_empty() {
            &mut remote
        } else {
            &mut branches
        },
    );
    branches.extend(remote);
    let rev = branches
        .first()
        .map_or(commit.as_str(), |(_, _, name)| *name)
        .to_string();
    Ok(FileHistoryStart {
        rev,
        branches: branches
            .into_iter()
            .map(|(_, _, name)| name.to_string())
            .collect(),
    })
}

/// Of the branches (date, commit, name) that share the newest date, puts first the one that has
/// the others behind it. Commits made in one second, as a rebase makes them, would otherwise go
/// by name, and a branch further back hides the commits after it.
fn bring_the_furthest_first(root: &str, branches: &mut [(&str, &str, &str)]) {
    let tied = branches
        .iter()
        .take_while(|branch| branch.0 == branches[0].0)
        .count();
    if tied < 2 {
        return;
    }
    let mut args = vec!["rev-list", "--topo-order", "-n1"];
    args.extend(branches[..tied].iter().map(|branch| branch.1));
    let Ok(furthest) = git_exec(root, &args) else {
        return;
    };
    if let Some(found) = branches[..tied]
        .iter()
        .position(|branch| branch.1 == furthest.trim())
    {
        branches[..=found].rotate_right(1);
    }
}

/// The commits that changed `path` seen from `rev`, newest first and followed across renames
/// (`git log --follow`), the History of a file, handed to `on_entries` as git
/// finds them: there is no limit to wait for, and it can take long to reach the first commits
/// of a file. `cancel` ends the walk.
pub fn read_file_history(
    root: &str,
    rev: &str,
    path: &str,
    cancel: &AtomicBool,
    on_entries: &mut dyn FnMut(Vec<FileHistoryEntry>),
) -> AppResult<()> {
    not_an_option(rev, "revision")?;
    let mut parser = FileHistoryParser::new(path);
    git_exec_stream(
        root,
        &[
            // The paths listed are not quoted ("café.txt" would come out as
            // "caf\303\251.txt", a file that doesn't exist): on the command line, not in
            // `GIT_CONFIG_*`, which would replace the credential helper CtrlGit gives git there
            // (following renames reads contents, which a partial clone fetches) and the user's
            // own `GIT_CONFIG_*` entries.
            "-c",
            "core.quotePath=false",
            "log",
            "--follow",
            "-M",
            "--no-color",
            "--encoding=UTF-8",
            "--format=%x1e%H%x00%P%x00%an%x00%ae%x00%at%x00%s",
            "--name-status",
            rev,
            "--",
            path,
        ],
        // A path is a path, not a pattern.
        &[("GIT_LITERAL_PATHSPECS", "1")],
        cancel,
        &mut |bytes| {
            let entries = parser.feed(bytes);
            if !entries.is_empty() {
                on_entries(entries);
            }
        },
    )?;
    let last = parser.finish();
    if !last.is_empty() && !cancel.load(Ordering::Relaxed) {
        on_entries(last);
    }
    Ok(())
}

/// [`read_file_history`] from [`file_history_start`], all of it at once.
pub fn file_history(root: &str, path: &str, at: Option<&str>) -> AppResult<Vec<FileHistoryEntry>> {
    if let Some(value) = at {
        not_an_option(value, "revision")?;
    }
    let start = file_history_start(root, at)?;
    let mut history = Vec::new();
    read_file_history(
        root,
        &start.rev,
        path,
        &AtomicBool::new(false),
        &mut |entries| history.extend(entries),
    )?;
    Ok(history)
}

/// What separates the commits in the file history's format.
const FILE_HISTORY_SEPARATOR: u8 = 0x1e;

/// Reads `git log --follow --name-status` as it arrives. A commit is taken as soon as its line
/// of changes is there, not when the next one starts: that can be the whole walk away.
pub(super) struct FileHistoryParser {
    /// The file's path in the commits seen so far, which a merge (listed without its changes)
    /// inherits from the commit after it.
    current: String,
    /// Output not taken yet.
    pending: Vec<u8>,
}

impl FileHistoryParser {
    pub(super) fn new(path: &str) -> Self {
        Self {
            current: path.to_string(),
            pending: Vec::new(),
        }
    }

    pub(super) fn feed(&mut self, bytes: &[u8]) -> Vec<FileHistoryEntry> {
        self.pending.extend_from_slice(bytes);
        let mut entries = Vec::new();
        let mut taken = 0;
        while let Some((start, end)) = next_file_history_record(&self.pending[taken..]) {
            let record =
                String::from_utf8_lossy(&self.pending[taken + start..taken + end]).into_owned();
            taken += end;
            entries.extend(self.parse(&record));
        }
        self.pending.drain(..taken);
        entries
    }

    /// What is left at the end of the output: a commit without changes.
    pub(super) fn finish(&mut self) -> Vec<FileHistoryEntry> {
        let rest = String::from_utf8_lossy(&std::mem::take(&mut self.pending)).into_owned();
        let record = rest.trim_matches(|c| c == '\n' || c == char::from(FILE_HISTORY_SEPARATOR));
        self.parse(record).into_iter().collect()
    }

    fn parse(&mut self, record: &str) -> Option<FileHistoryEntry> {
        let (header, changes) = record.split_once('\n').unwrap_or((record, ""));
        let fields: Vec<&str> = header.splitn(6, '\0').collect();
        let [hash, parents, author, email, date, subject] = fields[..] else {
            return None;
        };
        let (mut status, mut old_path) = (String::new(), None);
        if let Some(line) = changes.lines().find(|l| !l.trim().is_empty()) {
            let parts: Vec<&str> = line.split('\t').collect();
            status = parts[0].chars().take(1).collect();
            match parts[..] {
                [_, old, new] => {
                    old_path = Some(old.to_string());
                    self.current = new.to_string();
                }
                [_, file] => self.current = file.to_string(),
                _ => {}
            }
        }
        let entry = FileHistoryEntry {
            hash: hash.to_string(),
            parents: parents.split_whitespace().map(str::to_string).collect(),
            author: author.to_string(),
            email: email.to_string(),
            date: date.trim().parse().unwrap_or(0),
            subject: subject.to_string(),
            status,
            path: self.current.clone(),
            old_path: old_path.clone(),
        };
        // Older commits know the file by its name before the rename.
        if let Some(old) = old_path {
            self.current = old;
        }
        Some(entry)
    }
}

/// Where the first whole record of `bytes` starts and ends: a commit's line, then its line of
/// changes or, a merge, the next commit's separator.
fn next_file_history_record(bytes: &[u8]) -> Option<(usize, usize)> {
    let is_gap = |b: &u8| *b == FILE_HISTORY_SEPARATOR || *b == b'\n';
    let start = bytes.iter().position(|b| !is_gap(b))?;
    let header_end = start + bytes[start..].iter().position(|b| *b == b'\n')? + 1;
    let changes = header_end + bytes[header_end..].iter().position(|b| *b != b'\n')?;
    if bytes[changes] == FILE_HISTORY_SEPARATOR {
        return Some((start, changes));
    }
    let end = changes + bytes[changes..].iter().position(|b| *b == b'\n')? + 1;
    Some((start, end))
}

/// A file's bytes as committed in `rev` (`git show <rev>:<path>`).
pub fn file_at_revision(root: &str, rev: &str, file_path: &str) -> AppResult<Vec<u8>> {
    not_an_option(rev, "revision")?;
    if rev.starts_with('-') {
        return Err(AppError::General(format!("'{rev}' is not a revision")));
    }
    git_exec_bytes(root, &["show", &format!("{rev}:{file_path}")])
}

/// Reads reflog entries for the given target reference (defaults to "HEAD").
pub fn read_reflog(
    root: &str,
    target_ref: Option<&str>,
    max_count: usize,
) -> AppResult<Vec<ReflogEntry>> {
    let target = target_ref.unwrap_or("HEAD");
    let count_str = max_count.to_string();
    let format = "%gd%x00%h%x00%H%x00%gs%x00%gn%x00";
    let args = [
        "reflog",
        "show",
        "--date=unix",
        "-n",
        &count_str,
        &format!("--format={format}"),
        target,
        "--",
    ];
    let out = git_exec(root, &args)?;
    Ok(crate::git::parse::parse_reflog(&out, target))
}
