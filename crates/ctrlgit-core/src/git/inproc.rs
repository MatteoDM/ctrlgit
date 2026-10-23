//! In-process reads of commits, trees and blobs with gitoxide (`gix`).
//!
//! Every `git` process costs its startup, and on Windows machines whose antivirus inspects each
//! process start that is about a second per command, whatever the command does. The reads
//! behind a click (selecting a commit, opening a file's diff) run here instead, with output
//! shaped exactly like the `git` commands they replace so callers and parsers don't change.
//!
//! Every function returns an error rather than guess when it meets something it doesn't
//! reproduce faithfully (a `patience` diff algorithm, an external diff driver, a non-UTF-8
//! commit encoding, ...): callers then fall back to the `git` command. Setting
//! `CTRLGIT_NO_INPROC=1` forces that fallback everywhere.

use crate::types::{CommitDetail, FileChange, UntrackedFiles};
use gix::bstr::{BStr, ByteSlice};
use gix::diff::blob::unified_diff::{ConsumeHunk, ContextSize, DiffLineKind, HunkHeader};
use gix::diff::blob::{Diff, UnifiedDiff, platform::prepare_diff::Operation};
use gix::objs::tree::{EntryKind, EntryMode};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

type InprocResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

static IN_PROCESS: AtomicBool = AtomicBool::new(true);

/// Turns in-process reads on or off (the `ctrlgit.git.inProcessReads` setting).
pub fn set_enabled(enabled: bool) {
    IN_PROCESS.store(enabled, Ordering::Relaxed);
}

/// Whether reads run in process: the setting, unless `CTRLGIT_NO_INPROC` is set, which sends
/// every read through `git` like before.
pub fn enabled() -> bool {
    static NO_INPROC_ENV: OnceLock<bool> = OnceLock::new();
    let env_off = *NO_INPROC_ENV.get_or_init(|| {
        std::env::var_os("CTRLGIT_NO_INPROC").is_some_and(|v| !v.is_empty() && v != "0")
    });
    !env_off && IN_PROCESS.load(Ordering::Relaxed)
}

/// Opens `root` once and reuses it: opening reads every configuration file. Objects written
/// later (commits, fetches) are still found, since the object database rescans its packs when
/// an object is missing.
fn open(root: &str) -> InprocResult<gix::Repository> {
    static REPOS: OnceLock<Mutex<HashMap<PathBuf, gix::ThreadSafeRepository>>> = OnceLock::new();
    let key = PathBuf::from(root);
    let mut repos = REPOS.get_or_init(Default::default).lock().map_err(err)?;
    let repo = match repos.get(&key) {
        Some(repo) => repo.to_thread_local(),
        None => {
            let repo = gix::ThreadSafeRepository::open(&key).map_err(err)?;
            let local = repo.to_thread_local();
            repos.insert(key, repo);
            local
        }
    };
    drop(repos);
    let mut repo = repo;
    repo.object_cache_size_if_unset(8 * 1024 * 1024);
    Ok(repo)
}

fn lossy(bytes: &BStr) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Same result as `git show -s --format=DETAIL_FORMAT <hash>` followed by
/// `git diff-tree -r --name-status <first parent> <hash>` (and `<hash>^3` for a stash's
/// untracked files), as [`crate::repo::get_commit_detail`] builds it.
pub fn commit_detail(root: &str, hash: &str) -> InprocResult<Option<CommitDetail>> {
    let repo = open(root)?;
    let commit = repo
        .rev_parse_single(hash)
        .map_err(err)?
        .object()
        .map_err(err)?
        .peel_to_commit()
        .map_err(err)?;
    let decoded = commit.decode().map_err(err)?;
    if decoded
        .encoding
        .is_some_and(|e| !e.eq_ignore_ascii_case(b"utf-8") && !e.eq_ignore_ascii_case(b"utf8"))
    {
        return Err("commit message is not UTF-8; git re-encodes it".into());
    }
    let author = decoded.author().map_err(err)?;
    let committer = decoded.committer().map_err(err)?;
    let parents: Vec<String> = decoded.parents().map(|id| id.to_string()).collect();
    // `%B` is the raw message; parse_commit_detail trims it the same way.
    let body = lossy(decoded.message).trim().to_string();
    let subject = body.lines().next().unwrap_or("").to_string();

    let files = changed_files(&repo, parents.first().map(String::as_str), hash)?;
    let untracked = if parents.len() >= 3 {
        let spec = format!("{hash}^3");
        let files = changed_files(&repo, None, &spec)?;
        (!files.is_empty()).then_some(UntrackedFiles { hash: spec, files })
    } else {
        None
    };

    Ok(Some(CommitDetail {
        hash: commit.id.to_string(),
        parents,
        author: lossy(author.name),
        email: lossy(author.email),
        date: author.seconds(),
        subject,
        committer: lossy(committer.name),
        committer_email: lossy(committer.email),
        commit_date: committer.seconds(),
        body,
        files,
        untracked,
    }))
}

fn tree_of<'r>(repo: &'r gix::Repository, spec: Option<&str>) -> InprocResult<gix::Tree<'r>> {
    match spec {
        None => Ok(repo.empty_tree()),
        Some(spec) => repo
            .rev_parse_single(spec)
            .map_err(err)?
            .object()
            .map_err(err)?
            .peel_to_tree()
            .map_err(err),
    }
}

/// `git diff-tree -r --name-status` between two revisions (`None` is the empty tree), without
/// rename detection, in the order git lists them.
fn changed_files(
    repo: &gix::Repository,
    from: Option<&str>,
    to: &str,
) -> InprocResult<Vec<FileChange>> {
    let old = tree_of(repo, from)?;
    let new = tree_of(repo, Some(to))?;
    let mut recorder = gix::diff::tree::Recorder::default();
    gix::diff::tree(
        gix::objs::TreeRefIter::from_bytes(&old.data, old.id.kind()),
        gix::objs::TreeRefIter::from_bytes(&new.data, new.id.kind()),
        gix::diff::tree::State::default(),
        &repo.objects,
        &mut recorder,
    )
    .map_err(err)?;

    use gix::diff::tree::recorder::Change;
    // The recorder lists a directory's entries after its siblings; git walks depth first, which
    // is the byte order of the full paths.
    let mut records = recorder.records;
    let path_of = |change: &Change| match change {
        Change::Addition { path, .. }
        | Change::Deletion { path, .. }
        | Change::Modification { path, .. } => path.clone(),
    };
    records.sort_by_cached_key(path_of);
    let mut out = Vec::new();
    for change in records {
        let (status, mode, path) = match change {
            Change::Addition {
                entry_mode, path, ..
            } => ("A", entry_mode, path),
            Change::Deletion {
                entry_mode, path, ..
            } => ("D", entry_mode, path),
            Change::Modification {
                previous_entry_mode,
                entry_mode,
                path,
                ..
            } => {
                if previous_entry_mode.is_tree() != entry_mode.is_tree() {
                    // A file replaced by a directory or the reverse: git lists a deletion and
                    // additions; leave that rare case to git.
                    return Err("type change between file and directory".into());
                }
                (
                    modification_status(previous_entry_mode, entry_mode),
                    entry_mode,
                    path,
                )
            }
        };
        if mode.is_tree() {
            continue;
        }
        out.push(FileChange {
            status: status.to_string(),
            path: lossy(path.as_bstr()),
            old_path: None,
        });
    }
    Ok(out)
}

/// `M`, or `T` when the kind of entry changed (file, symlink, submodule); an executable bit
/// alone is still `M`, like git.
fn modification_status(before: EntryMode, after: EntryMode) -> &'static str {
    let kind = |mode: EntryMode| match mode.kind() {
        EntryKind::BlobExecutable => EntryKind::Blob,
        other => other,
    };
    if kind(before) == kind(after) {
        "M"
    } else {
        "T"
    }
}

/// The unified diff of one path between two revisions (`None` is the empty tree), as
/// `git diff -U5 --no-color --no-ext-diff --submodule=short <from> <to> -- <path>` prints it.
pub fn tree_file_diff(
    root: &str,
    from: Option<&str>,
    to: &str,
    path: &str,
) -> InprocResult<String> {
    let repo = open(root)?;
    let old_tree = tree_of(&repo, from)?;
    let new_tree = tree_of(&repo, Some(to))?;
    let old = old_tree.lookup_entry_by_path(path).map_err(err)?;
    let new = new_tree.lookup_entry_by_path(path).map_err(err)?;
    let old = old.map(|e| (e.object_id(), e.mode()));
    let new = new.map(|e| (e.object_id(), e.mode()));
    let (old, new) = match (old, new) {
        (None, None) => return Ok(String::new()),
        (Some((old_id, _)), Some((new_id, _))) if old_id == new_id => {
            // Same content; git prints only a mode change, which carries no hunk.
            return Err("mode-only change".into());
        }
        pair => pair,
    };
    if old.is_some_and(|(_, m)| m.is_tree()) || new.is_some_and(|(_, m)| m.is_tree()) {
        return Err("path is a directory on one side".into());
    }
    let is_gitlink =
        |side: Option<(gix::ObjectId, EntryMode)>| side.is_some_and(|(_, m)| m.is_commit());
    if is_gitlink(old) || is_gitlink(new) {
        if old.is_some() && new.is_some() && is_gitlink(old) != is_gitlink(new) {
            return Err("type change to or from a submodule".into());
        }
        return Ok(submodule_diff(
            &repo,
            path,
            old.map(|s| s.0),
            new.map(|s| s.0),
        ));
    }
    if let (Some((_, old_mode)), Some((_, new_mode))) = (old, new)
        && old_mode.is_link() != new_mode.is_link()
    {
        return Err("type change between file and symlink".into());
    }

    let mut cache = repo.diff_resource_cache_for_tree_diff().map_err(err)?;
    let null = gix::ObjectId::null(repo.object_hash());
    let blob_kind =
        |side: Option<(gix::ObjectId, EntryMode)>| side.map_or(EntryKind::Blob, |(_, m)| m.kind());
    let rela_path: &BStr = path.as_bytes().as_bstr();
    cache
        .set_resource(
            old.map_or(null, |s| s.0),
            blob_kind(old),
            rela_path,
            gix::diff::blob::ResourceKind::OldOrSource,
            &repo.objects,
        )
        .map_err(err)?;
    cache
        .set_resource(
            new.map_or(null, |s| s.0),
            blob_kind(new),
            rela_path,
            gix::diff::blob::ResourceKind::NewOrDestination,
            &repo.objects,
        )
        .map_err(err)?;
    let prepared = cache.prepare_diff().map_err(err)?;

    let mut out = file_header(&repo, path, old, new);
    match prepared.operation {
        Operation::SourceOrDestinationIsBinary => {
            let a = if old.is_some() {
                format!("a/{path}")
            } else {
                "/dev/null".into()
            };
            let b = if new.is_some() {
                format!("b/{path}")
            } else {
                "/dev/null".into()
            };
            out.push_str(&format!("Binary files {a} and {b} differ\n"));
            Ok(out)
        }
        Operation::ExternalCommand { .. } => Err("an external diff driver is configured".into()),
        Operation::InternalDiff { algorithm } => {
            if prepared.old_or_new_is_derived {
                return Err("a textconv filter is configured".into());
            }
            out.push_str(&if old.is_some() {
                format!("--- a/{path}\n")
            } else {
                "--- /dev/null\n".into()
            });
            out.push_str(&if new.is_some() {
                format!("+++ b/{path}\n")
            } else {
                "+++ /dev/null\n".into()
            });
            let old_data = prepared.old.data.as_slice().unwrap_or_default();
            let new_data = prepared.new.data.as_slice().unwrap_or_default();
            out.push_str(&unified_hunks(algorithm, old_data, new_data)?);
            Ok(out)
        }
    }
}

/// The `diff --git` header lines. The UI skips them, so they only need to look like git's.
fn file_header(
    repo: &gix::Repository,
    path: &str,
    old: Option<(gix::ObjectId, EntryMode)>,
    new: Option<(gix::ObjectId, EntryMode)>,
) -> String {
    let short = |id: Option<gix::ObjectId>| {
        id.unwrap_or_else(|| gix::ObjectId::null(repo.object_hash()))
            .to_hex_with_len(7)
            .to_string()
    };
    let mut out = format!("diff --git a/{path} b/{path}\n");
    match (old, new) {
        (None, Some((id, mode))) => {
            out.push_str(&format!(
                "new file mode {}\nindex {}..{}\n",
                mode.kind().as_octal_str(),
                short(None),
                short(Some(id))
            ));
        }
        (Some((id, mode)), None) => {
            out.push_str(&format!(
                "deleted file mode {}\nindex {}..{}\n",
                mode.kind().as_octal_str(),
                short(Some(id)),
                short(None)
            ));
        }
        (Some((old_id, old_mode)), Some((new_id, new_mode))) => {
            if old_mode == new_mode {
                out.push_str(&format!(
                    "index {}..{} {}\n",
                    short(Some(old_id)),
                    short(Some(new_id)),
                    new_mode.kind().as_octal_str()
                ));
            } else {
                out.push_str(&format!(
                    "old mode {}\nnew mode {}\nindex {}..{}\n",
                    old_mode.kind().as_octal_str(),
                    new_mode.kind().as_octal_str(),
                    short(Some(old_id)),
                    short(Some(new_id))
                ));
            }
        }
        (None, None) => {}
    }
    out
}

/// `--submodule=short`: the gitlink's commit as a one-line file.
fn submodule_diff(
    repo: &gix::Repository,
    path: &str,
    old: Option<gix::ObjectId>,
    new: Option<gix::ObjectId>,
) -> String {
    let mode = EntryMode::from(EntryKind::Commit);
    let mut out = file_header(
        repo,
        path,
        old.map(|id| (id, mode)),
        new.map(|id| (id, mode)),
    );
    out.push_str(&if old.is_some() {
        format!("--- a/{path}\n")
    } else {
        "--- /dev/null\n".into()
    });
    out.push_str(&if new.is_some() {
        format!("+++ b/{path}\n")
    } else {
        "+++ /dev/null\n".into()
    });
    let range = |side: Option<gix::ObjectId>| if side.is_some() { "1" } else { "0,0" };
    out.push_str(&format!("@@ -{} +{} @@\n", range(old), range(new)));
    if let Some(id) = old {
        out.push_str(&format!("-Subproject commit {id}\n"));
    }
    if let Some(id) = new {
        out.push_str(&format!("+Subproject commit {id}\n"));
    }
    out
}

/// Hunks with 5 lines of context, in git's format: `@@ -a,b +c,d @@ <function>` headers where a
/// count of 1 is omitted and an empty side starts at the line before, and
/// `\ No newline at end of file` after a last line without one.
pub(crate) fn unified_hunks(
    algorithm: gix::diff::blob::Algorithm,
    old: &[u8],
    new: &[u8],
) -> InprocResult<String> {
    let input = gix::diff::blob::InternedInput::new(
        gix::diff::blob::sources::byte_lines(old),
        gix::diff::blob::sources::byte_lines(new),
    );
    let mut diff = Diff::compute(algorithm, &input);
    diff.postprocess_lines(&input);
    let old_lines: Vec<&[u8]> = old.lines_with_terminator().collect();
    let sink = GitHunks {
        out: Vec::new(),
        old_lines,
    };
    let out = UnifiedDiff::new(&diff, &input, sink, ContextSize::symmetrical(5))
        .consume()
        .map_err(err)?;
    String::from_utf8(out).or_else(|e| Ok(String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

struct GitHunks<'a> {
    out: Vec<u8>,
    /// Lines of the old side, searched backwards for the hunk's function name.
    old_lines: Vec<&'a [u8]>,
}

impl GitHunks<'_> {
    /// git's default function-name rule: the closest line above the hunk that starts with a
    /// letter, `_` or `$`, cut to 80 bytes, without trailing whitespace.
    fn function_name(&self, first_line: usize) -> Option<&[u8]> {
        self.old_lines[..first_line.min(self.old_lines.len())]
            .iter()
            .rev()
            .find(|line| {
                line.first()
                    .is_some_and(|&c| c.is_ascii_alphabetic() || c == b'_' || c == b'$')
            })
            .map(|line| line[..line.len().min(80)].trim_end())
    }
}

impl ConsumeHunk for GitHunks<'_> {
    type Out = Vec<u8>;

    fn consume_hunk(
        &mut self,
        header: HunkHeader,
        lines: &[(DiffLineKind, &[u8])],
    ) -> std::io::Result<()> {
        let range = |start: u32, len: u32| match len {
            0 => format!("{},0", start.saturating_sub(1)),
            1 => start.to_string(),
            _ => format!("{start},{len}"),
        };
        self.out.extend_from_slice(
            format!(
                "@@ -{} +{} @@",
                range(header.before_hunk_start, header.before_hunk_len),
                range(header.after_hunk_start, header.after_hunk_len)
            )
            .as_bytes(),
        );
        if header.before_hunk_len > 0 || header.before_hunk_start > 1 {
            let first_line = (header.before_hunk_start as usize).saturating_sub(1);
            if let Some(name) = self.function_name(first_line) {
                let name = name.to_vec();
                self.out.push(b' ');
                self.out.extend_from_slice(&name);
            }
        }
        self.out.push(b'\n');
        for &(kind, line) in lines {
            self.out.push(kind.to_prefix() as u8);
            self.out.extend_from_slice(line);
            if !line.ends_with(b"\n") {
                self.out
                    .extend_from_slice(b"\n\\ No newline at end of file\n");
            }
        }
        Ok(())
    }

    fn finish(self) -> Self::Out {
        self.out
    }
}
