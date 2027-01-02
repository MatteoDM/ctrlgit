//! Undo and redo of the last action that moved HEAD.

use super::*;
use std::collections::BTreeSet;

/// Tags appended to the reflog entries Undo and Redo write, so Redo knows there is something to
/// restore. Checkout entries keep git's "checkout: moving from A to B" form, which `@{-1}` reads.
const UNDO_TAG: &str = "[ctrlgit-undo]";
/// How both tags start.
pub(super) const TAG: &str = " [ctrlgit-";

const REDO_TAG: &str = "[ctrlgit-redo]";

const UNDO_RESET: &str = "ctrlgit-undo reset";

const REDO_RESET: &str = "ctrlgit-redo reset";

/// What `git reset` writes when HEAD stays where it is: a stash, Unstage All, Discard All.
const RESET_IN_PLACE: &str = "reset: moving to HEAD";

/// How many reflog entries are read to find the last one that moved HEAD.
const HEAD_ACTIONS_READ: usize = 50;

/// The last reflog entry of HEAD that Undo and Redo act on, and its position (`HEAD@{n}` is
/// the state it led to, `HEAD@{n+1}` the one before). A `reset: moving to HEAD` that left HEAD
/// on the same commit (a stash, Unstage All, Discard All) changed only files, which the reflog
/// cannot bring back: it is passed over, so it neither claims to be undone nor hides the commit
/// before it.
fn last_head_action(root: &str) -> (String, usize) {
    let count = HEAD_ACTIONS_READ.to_string();
    let log = git_exec(
        root,
        &["reflog", "-n", &count, "--format=%H%x00%gs", "HEAD", "--"],
    )
    .unwrap_or_default();
    let entries: Vec<(&str, &str)> = log
        .lines()
        .filter_map(|line| line.split_once('\0'))
        .collect();
    for (index, (commit, subject)) in entries.iter().enumerate() {
        let stayed = entries
            .get(index + 1)
            .is_some_and(|(before, _)| before == commit);
        if !(subject.trim() == RESET_IN_PLACE && stayed) {
            return (subject.trim().to_string(), index);
        }
    }
    (String::new(), 0)
}

/// The `(from, to)` of a "checkout: moving from A to B" reflog entry, without a trailing tag.
fn parse_checkout_entry(entry: &str) -> Option<(&str, &str)> {
    let rest = entry.strip_prefix("checkout: moving from ")?;
    let rest = rest
        .strip_suffix(UNDO_TAG)
        .or_else(|| rest.strip_suffix(REDO_TAG))
        .unwrap_or(rest)
        .trim_end();
    rest.split_once(" to ")
}

/// Checks out the branch a checkout entry moved away from, recording `tag` in the reflog. A
/// file git could not replace makes it an error naming it ([`checkout_step`]). Returns what it left on
/// no branch, to say.
fn reverse_checkout(root: &str, from: &str, to: &str, tag: &str) -> AppResult<Option<String>> {
    // Read in the reflog: what no branch can be named is no branch.
    not_an_option(from, "branch or commit")?;
    // On no branch, as git writes it, never what was typed: what was left there is known by it.
    let here = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .and_then(|dirs| super::detached_at(&dirs.git_dir).ok().flatten());
    let to = here.as_deref().unwrap_or(to);
    let message = format!("checkout: moving from {to} to {from} {tag}");
    let back = if tag == UNDO_TAG { " back" } else { "" };
    let whose = if from.len() >= 7 && from.chars().all(|c| c.is_ascii_hexdigit()) {
        "commit's"
    } else {
        "branch's"
    };
    checkout_name_step(
        root,
        from,
        &[("GIT_REFLOG_ACTION", message.as_str())],
        || format!("Switched{back} to '{from}'"),
        whose,
        None,
    )
    .map(|step| step.left)
}

/// `git reset --keep` to `to`, through [`checkout_step`] (a file git could not replace is named),
/// refused with a sentence when uncommitted changes are in the way.
fn keep_reset(root: &str, to: &str, env: &[(&str, &str)]) -> AppResult<()> {
    checkout_step(
        root,
        &["reset", "--keep", to],
        env,
        || "Moved the branch".to_string(),
        "branch's",
        None,
    )
    .map_err(|error| match error {
        AppError::GitError(message) if message.contains("in the middle of a merge") => {
            AppError::Refused(
                "Some files are in conflict: resolve them (or discard them) first, then Undo."
                    .to_string(),
            )
        }
        AppError::GitError(message) if crate::interactive_rebase::keep_refused(&message) => AppError::Refused(format!(
            "Your uncommitted changes touch files the branch would change back: commit or stash them first. ({})",
            message.trim()
        )),
        other => other,
    })?;
    Ok(())
}

/// Whether each of `paths` is on disk as `commit` has it: a file with its content, through the
/// attributes' filters as git stores it; a link to its target; a submodule's folder checked out
/// at its commit (review of the 0.34, I9: a mixed reset leaves the link and the submodule a
/// commit added untracked, as it leaves files). One `git cat-file --batch-check` of
/// `<commit>:<path>`, one `git hash-object --stdin-paths` of the files, and for each submodule
/// folder one `git rev-parse HEAD` in it (a reset that added many is rare). A name these cannot
/// read as written (a line break, a leading quote), a folder that is no submodule, or anything
/// else counts as not the same.
fn files_have_their_content_at(root: &str, commit: &str, paths: &[String]) -> AppResult<bool> {
    enum OnDisk {
        File,
        Link(Vec<u8>),
        Folder,
    }
    let mut on_disk = Vec::with_capacity(paths.len());
    for path in paths {
        if path.contains(['\n', '\r']) || path.starts_with('"') {
            return Ok(false);
        }
        let full = Path::new(root).join(path);
        let Ok(meta) = std::fs::symlink_metadata(&full) else {
            return Ok(false);
        };
        on_disk.push(if meta.is_file() {
            OnDisk::File
        } else if meta.file_type().is_symlink() {
            match std::fs::read_link(&full) {
                Ok(target) => OnDisk::Link(link_target_as_git_stores_it(target)),
                Err(_) => return Ok(false),
            }
        } else if meta.is_dir() {
            OnDisk::Folder
        } else {
            return Ok(false);
        });
    }
    let mut wanted = String::new();
    for path in paths {
        wanted.push_str(&format!("{commit}:{path}\n"));
    }
    let recorded = git_exec_stdin(
        root,
        &["cat-file", "--batch-check=%(objectname) %(objecttype)"],
        &wanted,
    )?;
    let recorded: Vec<(&str, &str)> = recorded
        .lines()
        // `<id> <type>`, or `<name asked> missing`, the name maybe with spaces.
        .map(|line| line.rsplit_once(' ').unwrap_or((line, "")))
        .collect();
    if recorded.len() != paths.len() {
        return Ok(false);
    }
    let files: Vec<&str> = paths
        .iter()
        .zip(&on_disk)
        .filter(|(_, disk)| matches!(disk, OnDisk::File))
        .map(|(path, _)| path.as_str())
        .collect();
    let mut hashed = Vec::new();
    if !files.is_empty() {
        let mut names = files.join("\n");
        names.push('\n');
        hashed = git_exec_stdin(root, &["hash-object", "--stdin-paths"], &names)?
            .lines()
            .map(|line| line.trim().to_string())
            .collect();
        if hashed.len() != files.len() {
            return Ok(false);
        }
    }
    let mut hashed = hashed.into_iter();
    for ((path, disk), (id, kind)) in paths.iter().zip(&on_disk).zip(&recorded) {
        let same = match disk {
            OnDisk::File => kind == &"blob" && hashed.next().is_some_and(|hash| hash == *id),
            OnDisk::Link(target) => {
                kind == &"blob" && blob_id_of(root, id, target).as_deref() == Some(*id)
            }
            // A gitlink: git 2.4x and later name its type, older ones say `missing`; the id
            // is then asked of `rev-parse`, which does not look for the object.
            OnDisk::Folder => {
                let id = match *kind {
                    "submodule" => id.to_string(),
                    "missing" => match git_exec(
                        root,
                        &["rev-parse", "--verify", "-q", &format!("{commit}:{path}")],
                    ) {
                        Ok(id) => id.trim().to_string(),
                        Err(_) => return Ok(false),
                    },
                    _ => return Ok(false),
                };
                let folder = Path::new(root).join(path);
                std::fs::symlink_metadata(folder.join(".git")).is_ok()
                    && git_exec(&folder, &["rev-parse", "--verify", "-q", "HEAD"])
                        .is_ok_and(|head| head.trim() == id)
            }
        };
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A link's target as git stores it in the blob: its bytes, with `/` between the names.
fn link_target_as_git_stores_it(target: std::path::PathBuf) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        target.into_os_string().into_vec()
    }
    #[cfg(not(unix))]
    {
        target.to_string_lossy().replace('\\', "/").into_bytes()
    }
}

/// The id git gives a blob of `data`, in the hash of `like` (an id of the same repository):
/// SHA-1 here, any other hash by `git hash-object` (one process per link, in a repository of
/// SHA-256 only: counter-review of the 0.34 phase 9b); `None` when it cannot be worked out.
fn blob_id_of(root: &str, like: &str, data: &[u8]) -> Option<String> {
    if like.len() == 40 {
        return gix::objs::compute_hash(gix::hash::Kind::Sha1, gix::objs::Kind::Blob, data)
            .ok()
            .map(|id| id.to_string());
    }
    let text = std::str::from_utf8(data).ok()?;
    git_exec_stdin(root, &["hash-object", "--stdin"], text)
        .ok()
        .map(|id| id.trim().to_string())
}

/// Where the branch checked out was before the drop that is its last reflog entry
/// ([`crate::interactive_rebase::DROP_REFLOG_ACTION`]): the branch's own reflog has one entry
/// for the whole drop, rebase or reset, and the one before it is the old tip.
fn before_drop(root: &str) -> AppResult<(String, i64)> {
    let cannot = || {
        AppError::Refused(
            "Cannot undo the drop: the branch's history of moves no longer says where it was."
                .to_string(),
        )
    };
    let branch = git_exec(root, &["symbolic-ref", "--quiet", "HEAD"])
        .map(|name| name.trim().to_string())
        .map_err(|_| cannot())?;
    let head = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
    let log = git_exec(
        root,
        &[
            "reflog",
            "show",
            "-n",
            "2",
            "--date=unix",
            "--format=%H%x00%gs%x00%gd",
            &branch,
        ],
    )
    .map_err(|_| cannot())?;
    let entries = reflog_entries(&log);
    match entries[..] {
        [(tip, subject, when), (before, _, _)]
            if tip == head
                && subject.starts_with(crate::interactive_rebase::DROP_REFLOG_ACTION) =>
        {
            Ok((before.to_string(), when))
        }
        _ => Err(cannot()),
    }
}

/// The entries of a reflog read with `--date=unix --format=%H%x00%gs%x00%gd`: commit, subject,
/// and when (the seconds in `<ref>@{<seconds>}`; 0 when not read).
fn reflog_entries(log: &str) -> Vec<(&str, &str, i64)> {
    log.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\0');
            let commit = parts.next()?;
            let subject = parts.next()?;
            let when = parts
                .next()
                .and_then(|selector| selector.rsplit_once("@{"))
                .and_then(|(_, rest)| rest.trim_end_matches('}').parse().ok())
                .unwrap_or(0);
            Some((commit, subject, when))
        })
        .collect()
}

/// How far apart in time the move of the branch checked out and that of a branch it took along
/// may be: written by the same command, a second or two apart (a rebase's `update-ref` lines
/// at its end, with the branch's own `(finish)` entry; `update-ref` right after a reset).
const SAME_MOVE_SECONDS: i64 = 60;

/// The reflog subject git writes for a branch an `update-ref` line of a rebase moved
/// (`--update-refs`, the drop's stacked branches), whatever `GIT_REFLOG_ACTION` says.
const REWRITTEN_DURING_REBASE: &str = "rewritten during rebase";

/// The local branches other than the one checked out that the move of HEAD from `before` to
/// `after`, at `when` (the seconds of its reflog entry), took along, and where each was: those
/// whose last reflog entry is such a move (its subject one of `moved_by` exactly: the branch
/// checked out gets `…: updating HEAD` or `… (finish): …`, never these), written within
/// [`SAME_MOVE_SECONDS`] of it (an earlier drop's move is not this one's), still on the commit it
/// left them on, from a commit `before` has, to one between the two tips' merge base and `after`. A drop moves its stacked
/// branches so ([`crate::interactive_rebase::DROP_REFLOG_ACTION`] on the reset path, git's
/// [`REWRITTEN_DURING_REBASE`] on the rebase's), and Undo and Redo move them back the same way
/// (code review of 2026-11-25, B2). A branch moved since, or checked out in another worktree,
/// stays where it is. A handful of git commands: the candidates are only the branches between
/// the merge base and `after`. A drop of the root commit rewrites the history from its root,
/// which then has no merge base with the one before: the candidates are the branches `before`
/// does not hold, which `--update-refs` may also have left on the empty commit git starts a
/// rewritten root from, outside `after` (code review 2026-11-26, B5). Those of an unrelated
/// history (`gh-pages`) are among them, and fail the reflog check.
fn branches_moved_along(
    root: &str,
    before: &str,
    after: &str,
    moved_by: &[&str],
    when: i64,
) -> AppResult<Vec<(String, String, String)>> {
    // Exit 1, with nothing said, for two histories with no commit in common.
    let base = git_exec(root, &["merge-base", before, after])
        .ok()
        .map(|base| base.trim().to_string());
    let current = git_exec(root, &["symbolic-ref", "--quiet", "HEAD"])
        .map(|name| name.trim().to_string())
        .unwrap_or_default();
    // `%(worktreepath)`: the worktree a branch is checked out in, from the same list `git worktree
    // list` reads but without its `locked` files, which an unlock deleting meanwhile made it die.
    let mut args = vec![
        "for-each-ref",
        "--format=%(refname)%00%(objectname)%00%(worktreepath)",
    ];
    match &base {
        Some(base) => args.extend(["--contains", base.as_str(), "--merged", after]),
        None => args.extend(["--no-merged", before]),
    }
    args.push("refs/heads");
    let listed = match git_exec(root, &args) {
        Ok(listed) => listed,
        Err(error) if base.is_some() => return Err(error),
        // `before` or `after` not a commit: nothing to take along.
        Err(_) => return Ok(Vec::new()),
    };
    // A branch checked out in another worktree stays where it is: moving it would change the
    // commit under that worktree's files. So does one a rebase or a bisect holds there (HEAD
    // detached, so `%(worktreepath)` leaves it out), which git counts as checked out there.
    let held = if listed.trim().is_empty() {
        Default::default()
    } else {
        crate::repo::held_branches(root)
    };
    let candidates: Vec<(&str, &str)> = listed
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\0');
            let name = fields.next()?;
            let tip = fields.next()?;
            let worktree = fields.next().unwrap_or("");
            (name != current && worktree.is_empty() && !held.contains_key(name))
                .then_some((name, tip))
        })
        .collect();
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let mut moved = Vec::new();
    for (name, tip) in candidates {
        let Ok(log) = git_exec(
            root,
            &[
                "reflog",
                "show",
                "-n",
                "2",
                "--date=unix",
                "--format=%H%x00%gs%x00%gd",
                name,
            ],
        ) else {
            continue;
        };
        let entries = reflog_entries(&log);
        let [(last, subject, moved_at), (was, _, _)] = entries[..] else {
            continue;
        };
        if last != tip
            || !moved_by.contains(&subject.trim())
            || (moved_at - when).abs() > SAME_MOVE_SECONDS
        {
            continue;
        }
        // Moved by an earlier rewrite, which `before` does not hold: not this move's.
        if git_exec(root, &["merge-base", "--is-ancestor", was, before]).is_err() {
            continue;
        }
        moved.push((name.to_string(), was.to_string(), tip.to_string()));
    }
    Ok(moved)
}

/// The stacked branches Undo or Redo moved with the branch checked out (short names), and those
/// it could not move, with git's reason.
#[derive(Debug, Default)]
struct Along {
    moved: Vec<String>,
    left: Vec<(String, String)>,
}

/// Puts each branch of `moved` ([`branches_moved_along`]) back where it was, only while it is
/// still where it was found (`update-ref <ref> <was> <tip>`), recording `reflog` as the move.
/// Each on its own: HEAD has moved already, so one git refuses (a lock, a branch moved a moment
/// ago) is said, never an Undo said failed.
fn move_branches_back(root: &str, moved: &[(String, String, String)], reflog: &str) -> Along {
    let mut along = Along::default();
    for (name, was, tip) in moved {
        let short = name.trim_start_matches("refs/heads/").to_string();
        match git_exec(root, &["update-ref", "-m", reflog, name, was, tip]) {
            Ok(_) => along.moved.push(short),
            Err(error) => along
                .left
                .push((short, error.to_string().trim().to_string())),
        }
    }
    along.moved.sort();
    along
}

/// `", and 'a' and 'b' with it"`: the stacked branches Undo or Redo moved with the branch, and
/// those it could not.
fn along_note(along: &Along) -> String {
    let quoted: Vec<String> = along.moved.iter().map(|name| format!("'{name}'")).collect();
    let mut note = match quoted.as_slice() {
        [] => String::new(),
        [one] => format!(", and {one} with it"),
        [rest @ .., last] => format!(", and {} and {last} with it", rest.join(", ")),
    };
    for (name, error) in &along.left {
        note.push_str(&format!("; '{name}' could not be moved back ({error})"));
    }
    note
}

fn was_undo(entry: &str) -> bool {
    entry.ends_with(UNDO_TAG) || entry.starts_with(UNDO_RESET)
}

/// How a reflog move of HEAD is reversed, recorded after `ctrlgit-undo reset` / `ctrlgit-redo
/// reset` in the entry so Redo (and an Undo after a Redo) moves back the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeadMove {
    /// A commit or amend: `reset --soft`, so its changes come back staged and the rest of the
    /// staging area is left as it is.
    Commit,
    /// A reset undone or redone by a CtrlGit before 0.34, which did not record how: `reset
    /// --keep` only, refused when local changes are in the way (it fell back to `reset --mixed`,
    /// which left the files of a hard reset and still said it was done: RS1).
    Reset,
    /// A drop of commits: `reset --keep` only, refused when local changes are in the way. A
    /// `--mixed` would leave the commits' changes in the working tree as if they were the
    /// user's own.
    Keep,
    /// A reset that left the index and the files (`--soft`): `reset --soft`, the index and the
    /// files as they are.
    ResetSoft,
    /// A reset that left the files (`--mixed`): the index entries of the files the move changes
    /// put back (`reset <commit> -- <them>`), then `reset --soft`; the files and the rest of the
    /// index as they are.
    ResetMixed,
    /// A reset that wrote the files (`--hard`, `--keep`): `reset --keep`, which writes them back,
    /// refused when local changes are in the way.
    ResetHard,
}

impl HeadMove {
    fn tag(self) -> &'static str {
        match self {
            HeadMove::Commit => "commit",
            HeadMove::Reset => "reset",
            HeadMove::Keep => "keep",
            HeadMove::ResetSoft => "soft",
            HeadMove::ResetMixed => "mixed",
            HeadMove::ResetHard => "hard",
        }
    }

    /// The move recorded in an entry Undo or Redo wrote: the first word after
    /// `ctrlgit-undo reset` / `ctrlgit-redo reset`.
    fn of_entry(entry: &str) -> Self {
        let rest = entry
            .strip_prefix(UNDO_RESET)
            .or_else(|| entry.strip_prefix(REDO_RESET))
            .unwrap_or_default();
        let tag = rest
            .split(|c: char| c.is_whitespace() || c == ':')
            .find(|word| !word.is_empty())
            .unwrap_or_default();
        [
            HeadMove::Reset,
            HeadMove::Keep,
            HeadMove::ResetSoft,
            HeadMove::ResetMixed,
            HeadMove::ResetHard,
        ]
        .into_iter()
        .find(|head_move| head_move.tag() == tag)
        .unwrap_or(HeadMove::Commit)
    }

    /// How to undo the reset that led to `HEAD` from `before`, read from the files it changes
    /// (`git diff` of the two commits; the reflog does not say the mode): the index has them as
    /// `before` has them, a `--soft` reset ([`HeadMove::ResetSoft`]); else the working tree has
    /// them so, a `--mixed` reset whose files nobody touched since ([`HeadMove::ResetMixed`]);
    /// else the reset wrote them ([`HeadMove::ResetHard`]: `reset --keep`, refused when a file
    /// was changed since, a `--mixed` reset's included, which cannot be told from a hard one).
    /// Two `git diff`s, a third of the working tree when the index differs, and for files of
    /// `before` the index does not have (a mixed reset leaves them untracked) one `git cat-file`
    /// and one `git hash-object` of them.
    fn of_reset(root: &str, before: &str) -> AppResult<Self> {
        let names = |out: String| -> BTreeSet<String> {
            out.split('\0')
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect()
        };
        let changed = names(git_exec(
            root,
            &[
                "diff",
                "--name-only",
                "-z",
                "--no-renames",
                "--ignore-submodules=none",
                before,
                "HEAD",
                "--",
            ],
        )?);
        let staged = names(git_exec(
            root,
            &[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--no-renames",
                "--ignore-submodules=none",
                before,
            ],
        )?);
        if changed.is_disjoint(&staged) {
            return Ok(HeadMove::ResetSoft);
        }
        // `<status>\0<path>\0` for each file of the working tree that differs from `before`.
        let worktree = git_exec(
            root,
            &[
                "diff",
                "--name-status",
                "-z",
                "--no-renames",
                "--ignore-submodules=dirty",
                before,
            ],
        )?;
        let mut fields = worktree.split('\0').filter(|field| !field.is_empty());
        let mut absent = Vec::new();
        while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
            if !changed.contains(path) {
                continue;
            }
            // `D`: not in the index or not on disk. A file the reset took out of the index is
            // untracked on disk: the same only with `before`'s content.
            if status != "D" {
                return Ok(HeadMove::ResetHard);
            }
            absent.push(path.to_string());
        }
        if absent.is_empty() || files_have_their_content_at(root, before, &absent)? {
            Ok(HeadMove::ResetMixed)
        } else {
            Ok(HeadMove::ResetHard)
        }
    }

    /// Moves HEAD back to where it was before the reflog entry `at` (`HEAD@{at+1}`), writing
    /// `<action> <tag>` in the reflog. A drop (`Keep`) takes back along the stacked branches the
    /// move being reversed took (their last entry `<reversed> keep`, the Undo or Redo before):
    /// their short names.
    fn run(self, root: &str, action: &str, at: usize, reversed: &str) -> AppResult<Along> {
        let reflog = format!("{action} {}", self.tag());
        let env = [("GIT_REFLOG_ACTION", reflog.as_str())];
        let before = format!("HEAD@{{{}}}", at + 1);
        refuse_files_in_conflict(root, if action == REDO_RESET { "Redo" } else { "Undo" })?;
        match self {
            HeadMove::Commit => {
                git_exec_env(root, &["reset", "--soft", &before], &env)?;
                Ok(Along::default())
            }
            HeadMove::ResetSoft => {
                git_exec_env(root, &["reset", "--soft", &before], &env)?;
                Ok(Along::default())
            }
            HeadMove::ResetMixed => {
                // The index entries first, in one command (a failure leaves the index as it
                // was), named literally and as bytes; HEAD moves last, so a failure leaves the
                // branch where it was.
                let changed = git_exec_bytes(
                    root,
                    &[
                        "diff",
                        "--name-only",
                        "-z",
                        "--no-renames",
                        "--ignore-submodules=none",
                        &before,
                        "HEAD",
                        "--",
                    ],
                )?;
                if !changed.is_empty() {
                    crate::git::exec::git_exec_stdin_raw(
                        root,
                        &[
                            "--literal-pathspecs",
                            "reset",
                            "-q",
                            before.as_str(),
                            "--pathspec-from-file=-",
                            "--pathspec-file-nul",
                        ],
                        &changed,
                    )?;
                }
                git_exec_env(root, &["reset", "--soft", &before], &env)?;
                Ok(Along::default())
            }
            HeadMove::Reset | HeadMove::ResetHard => {
                keep_reset(root, &before, &env)?;
                Ok(Along::default())
            }
            HeadMove::Keep => {
                let target = git_exec(root, &["rev-parse", &before])?.trim().to_string();
                let after = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
                let moved_by = format!("{reversed} {}", self.tag());
                // When the move reversed was written: the time of `HEAD@{at}`.
                let count = (at + 1).to_string();
                let when = git_exec(
                    root,
                    &[
                        "reflog",
                        "show",
                        "-n",
                        &count,
                        "--date=unix",
                        "--format=%H%x00%gs%x00%gd",
                        "HEAD",
                        "--",
                    ],
                )?;
                let when = reflog_entries(&when).last().map_or(0, |entry| entry.2);
                let stacked =
                    branches_moved_along(root, &target, &after, &[moved_by.as_str()], when)?;
                keep_reset(root, &target, &env)?;
                Ok(move_branches_back(root, &stacked, &reflog))
            }
        }
    }
}

/// Files in conflict with no operation in progress (a stash applied in conflict): `git reset
/// --soft` refuses them only once a mixed reset's index entries were written, and `--keep` with
/// git's own words. One `git ls-files -u`, which reads the index only.
fn refuse_files_in_conflict(root: &str, then: &str) -> AppResult<()> {
    if git_exec(root, &["ls-files", "-u", "-z"])?.is_empty() {
        Ok(())
    } else {
        Err(AppError::Refused(format!(
            "Some files are in conflict: resolve them (or discard them) first, then {then}."
        )))
    }
}

/// Undo and Redo move HEAD back along the reflog, which a merge, rebase, cherry-pick, revert or
/// bisect in progress also uses: moving it would throw the operation away (its `MERGE_HEAD`,
/// the resolved conflicts) and leave the branch one commit behind.
pub(super) fn refuse_during_operation(root: &str, what: &str) -> AppResult<()> {
    let dir = Path::new(root);
    let operation = crate::git::gitdir::detect_operation(dir).or_else(|| {
        crate::git::gitdir::resolve_git_dirs(dir)
            .is_some_and(|dirs| dirs.git_dir.join("BISECT_LOG").is_file())
            .then(|| "bisect".to_string())
    });
    match operation {
        Some(kind) => Err(AppError::GitError(format!(
            "{} is in progress: finish or abort it before {what}.",
            an_operation(&kind)
        ))),
        None => Ok(()),
    }
}

/// "A rebase", "A cherry-pick", "A git am": the operation `kind`
/// ([`crate::git::gitdir::detect_operation`]) as a sentence starts with it.
pub fn an_operation(kind: &str) -> String {
    // `am` is said as the command: "An am" reads as nothing.
    let kind = if kind == "am" { "git am" } else { kind };
    let article = if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "An"
    } else {
        "A"
    };
    format!("{article} {kind}")
}

/// Why nothing is checked out while operation `kind` is stopped, and the way out: what the menus
/// say on an entry that is off, and [`refuse_checkout_during_operation`] when one gets that far.
pub fn no_checkout_during(kind: &str) -> String {
    super::not_during(kind, "check out")
}

/// The operation stopped in `root` as the window calls it: a cherry-pick of the graph, which git
/// sees as a rebase, is a cherry-pick. A few probes, no git process.
pub fn stopped_operation(root: &str) -> Option<String> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    let kind = crate::git::gitdir::detect_operation(Path::new(root))?;
    if kind == "rebase" && crate::interactive_rebase::is_cherry_pick_in_progress(&git_dir) {
        return Some("cherry-pick".to_string());
    }
    Some(kind)
}

/// Refuses to check anything out while a merge, rebase, cherry-pick, revert or `git am` is
/// stopped, before git runs. `git checkout` does it without a word: a merge is forgotten (its
/// commit then has one parent), and a rebase or a series of commits goes on, at *Continue*, on
/// the branch just checked out. `git switch` refuses, as this does. Never for a bisect, which is
/// made of checkouts and from which git goes back to its branch. A few probes, no git process.
pub(crate) fn refuse_checkout_during_operation(root: &str) -> AppResult<()> {
    refuse_during_an_operation(root, "check out")
}

/// `" (it is already on origin/main: pushing it again needs a force push)"` when `commit` is
/// on a remote branch, else nothing.
fn published_note(root: &str, commit: &str) -> String {
    let remotes = git_exec(
        root,
        &[
            "branch",
            "-r",
            "--contains",
            commit,
            "--format=%(refname:short)",
        ],
    )
    .unwrap_or_default();
    let short = &commit[..7.min(commit.len())];
    match remotes.lines().map(str::trim).find(|name| !name.is_empty()) {
        Some(remote) => {
            format!(" ({short} is already on {remote}: pushing again needs a force push)")
        }
        None => String::new(),
    }
}

/// Undoes the last thing that moved HEAD, when CtrlGit can put it back exactly: a commit or
/// amend (its changes come back staged), a reset (the way [`HeadMove::of_reset`] reads, refused
/// when a file it wrote was changed since; one run in a terminal too), a branch checkout, or a
/// drop of commits (`reset --keep` to the tip before it, the stacked branches it moved put back
/// too). Anything else — a
/// merge, pull, rebase, cherry-pick or revert, the first commit, or anything while one of those
/// is in progress — is refused with the reason, since moving HEAD back would leave its changes
/// in the working tree as if they were the user's own.
pub fn undo(root: &str) -> AppResult<String> {
    crate::git::exec::refuse_a_repository_gone(Path::new(root))?;
    refuse_during_operation(root, "undoing")?;
    let (last, at) = last_head_action(root);
    if was_undo(&last) {
        return Err(AppError::GitError(
            "The last action was an undo; use Redo to restore it.".to_string(),
        ));
    }
    if let Some((from, to)) = parse_checkout_entry(&last) {
        let left = reverse_checkout(root, from, to, UNDO_TAG)?;
        return Ok(super::and_left("Undid branch checkout", left.as_deref()));
    }
    if last.starts_with(crate::interactive_rebase::DROP_REFLOG_ACTION) {
        let (before, when) = before_drop(root)?;
        let after = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
        let stacked = branches_moved_along(
            root,
            &before,
            &after,
            &[
                crate::interactive_rebase::DROP_REFLOG_ACTION,
                REWRITTEN_DURING_REBASE,
            ],
            when,
        )?;
        let reflog = format!("{UNDO_RESET} {}", HeadMove::Keep.tag());
        keep_reset(root, &before, &[("GIT_REFLOG_ACTION", reflog.as_str())])?;
        let along = move_branches_back(root, &stacked, &reflog);
        return Ok(format!(
            "Undid the drop: the branch is back at {}{}",
            &before[..7.min(before.len())],
            along_note(&along)
        ));
    }
    let head_move = if last.starts_with("commit:") || last.starts_with("commit (amend):") {
        HeadMove::Commit
    } else if last.starts_with("reset:") {
        HeadMove::of_reset(root, &format!("HEAD@{{{}}}", at + 1))?
    } else if last.starts_with(REDO_RESET) {
        HeadMove::of_entry(&last)
    } else {
        let what = last.split(':').next().unwrap_or("").trim();
        let what = if what.is_empty() {
            "the last change"
        } else {
            what
        };
        return Err(AppError::GitError(format!(
            "Cannot undo \"{what}\": only a commit, an amend, a reset, a checkout or a drop of commits can be undone. \
             Use Reset on a commit of the graph to move the branch."
        )));
    };
    let head = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
    let along = head_move.run(root, UNDO_RESET, at, REDO_RESET)?;
    Ok(match head_move {
        HeadMove::Commit => format!(
            "Undid the last commit; its changes are staged{}",
            published_note(root, &head)
        ),
        HeadMove::Reset | HeadMove::ResetSoft | HeadMove::ResetMixed | HeadMove::ResetHard => {
            "Undid the reset".to_string()
        }
        // A drop redone, undone again.
        HeadMove::Keep => format!("Undid the drop{}", along_note(&along)),
    })
}

/// Whether the last HEAD movement was an Undo that Redo can restore.
pub fn can_redo(root: &str) -> bool {
    was_undo(&last_head_action(root).0)
}

/// Restores what the last Undo reverted. Fails when the last HEAD movement was not an Undo.
pub fn redo(root: &str) -> AppResult<String> {
    crate::git::exec::refuse_a_repository_gone(Path::new(root))?;
    refuse_during_operation(root, "redoing")?;
    let (last, at) = last_head_action(root);
    if !was_undo(&last) {
        return Err(AppError::GitError(
            "Nothing to redo: the last action was not an undo.".to_string(),
        ));
    }
    if let Some((from, to)) = parse_checkout_entry(&last) {
        let left = reverse_checkout(root, from, to, REDO_TAG)?;
        Ok(super::and_left("Redid branch checkout", left.as_deref()))
    } else {
        let head_move = HeadMove::of_entry(&last);
        let along = head_move.run(root, REDO_RESET, at, UNDO_RESET)?;
        Ok(match head_move {
            HeadMove::Keep => format!("Redid the drop{}", along_note(&along)),
            HeadMove::Commit
            | HeadMove::Reset
            | HeadMove::ResetSoft
            | HeadMove::ResetMixed
            | HeadMove::ResetHard => "Redid the undone commit / reset".to_string(),
        })
    }
}
