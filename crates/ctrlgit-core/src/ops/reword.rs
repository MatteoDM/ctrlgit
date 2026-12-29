//! Rewording a commit, and rewriting the commits after it.

use super::*;

/// The full message of a commit (subject and body).
pub fn commit_message(root: &str, hash: &str) -> AppResult<String> {
    not_an_option(hash, "revision")?;
    Ok(git_exec(
        root,
        &["log", "-1", "--encoding=UTF-8", "--format=%B", hash],
    )?
    .trim_end()
    .to_string())
}

/// What rewording `hash` involves: how many commits after it are replayed, and whether it is
/// already on a remote branch (so the branch will need a force push).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewordImpact {
    pub commits_after: usize,
    pub published: bool,
}

pub fn reword_impact(root: &str, hash: &str) -> AppResult<RewordImpact> {
    not_an_option(hash, "revision")?;
    let commits_after = git_exec(root, &["rev-list", "--count", &format!("{hash}..HEAD")])?
        .trim()
        .parse()
        .unwrap_or(0);
    let published = !git_exec(root, &["branch", "-r", "--contains", hash])
        .unwrap_or_default()
        .trim()
        .is_empty();
    Ok(RewordImpact {
        commits_after,
        published,
    })
}

/// Whether `hash` is the commit checked out (HEAD): the last commit's reword asked from its
/// dialog is an amend only while it still is.
pub fn is_head(root: &str, hash: &str) -> bool {
    if not_an_option(hash, "revision").is_err() {
        return false;
    }
    let commit = format!("{hash}^{{commit}}");
    match (
        git_exec(root, &["rev-parse", "--verify", "-q", &commit]),
        git_exec(root, &["rev-parse", "--verify", "-q", "HEAD"]),
    ) {
        (Ok(commit), Ok(head)) => commit.trim() == head.trim(),
        _ => false,
    }
}

/// How the last commit can be reworded while an operation is in progress (0.34 plan, D-B).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastCommitReword {
    /// Nothing is in progress: an amend of its message.
    Plain,
    /// A rebase stopped at an `edit` of this commit (git: "You can amend the commit now"): the
    /// new message is part of the rebase, and an abort drops it with the rest.
    AtEditStop,
}

/// Whether the last commit's message can be changed now, and how: always with nothing in
/// progress; during a rebase only at an `edit` stop of the commit `HEAD` is
/// (`rebase-merge/amend`, as the message of the phase 1 at an `edit`, or amended there since:
/// [`at_edit_stop`]); refused with the reason
/// otherwise (D-B). git itself refuses an amend during a merge or a cherry-pick; at a rebase
/// stopped on a conflict it renames the commit before the step, which may be one of the branch
/// rebased onto, and during a revert it ends the revert; at a `break` or a failed `exec` HEAD
/// is a commit the rebase already made or started from. A few small reads, one git process.
pub fn last_commit_reword(root: &str) -> AppResult<LastCommitReword> {
    let dir = Path::new(root);
    let Some(git_dir) = crate::git::gitdir::resolve_git_dirs(dir).map(|dirs| dirs.git_dir) else {
        return Ok(LastCommitReword::Plain);
    };
    let operation = crate::git::gitdir::detect_operation(dir).or_else(|| {
        git_dir
            .join("BISECT_LOG")
            .is_file()
            .then(|| "bisect".to_string())
    });
    let reason = match operation.as_deref() {
        None => return Ok(LastCommitReword::Plain),
        Some("rebase") => {
            if at_edit_stop(root, &git_dir) {
                return Ok(LastCommitReword::AtEditStop);
            }
            "A rebase is in progress and is not stopped at an 'edit' of the last commit: the last \
             commit is the one before the step being applied, or one the rebase made earlier. \
             Continue or abort the rebase first, or mark the commit 'edit' in an interactive rebase"
        }
        Some("merge") => {
            "A merge is in progress: git cannot amend the last commit during a merge. Commit or \
             abort the merge first"
        }
        Some("cherry-pick") => {
            "A cherry-pick is in progress: git cannot amend the last commit during a cherry-pick. \
             Continue or abort it first"
        }
        Some("revert") => {
            "A revert is in progress: amending the last commit would end the revert. Continue or \
             abort it first"
        }
        Some("bisect") => {
            "A bisect is in progress: the last commit is the one being tested. Reset the bisect \
             first"
        }
        Some(_) => "A 'git am' is in progress: continue or abort it first",
    };
    Err(AppError::Refused(format!(
        "{reason}; nothing was reworded."
    )))
}

/// Whether HEAD is the commit a rebase stopped at to edit, as it was or amended since: git writes
/// `rebase-merge/amend` when it stops at an `edit` and deletes it when the next step starts, but
/// an amend at the stop leaves it naming the commit before the amend, and git allows the next
/// amend all the same. So HEAD is that commit, or one with its parents (amended in place); after
/// a `git reset HEAD^` (a split) HEAD is the commit before, and is refused.
fn at_edit_stop(root: &str, git_dir: &Path) -> bool {
    let Ok(amend) = crate::git::gitdir::state_text(&git_dir.join("rebase-merge").join("amend"))
    else {
        return false;
    };
    let amend = amend.trim();
    if amend.is_empty() || !amend.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return false;
    }
    let Ok(head) = git_exec(root, &["rev-parse", "--verify", "-q", "HEAD"]) else {
        return false;
    };
    let head = head.trim();
    if head == amend {
        return true;
    }
    // One process for both parent lists, only when HEAD moved since the stop; the `p` keeps the
    // empty line of a root commit.
    let Ok(parents) = git_exec(root, &["show", "-s", "--format=p %P", head, amend, "--"]) else {
        return false;
    };
    let mut lines = parents.lines();
    matches!((lines.next(), lines.next(), lines.next()), (Some(a), Some(b), None) if a == b)
}

/// Changes a commit's message. HEAD is amended; for an older commit of the current branch, it
/// and every commit after it are written again with the same tree, author and message (only
/// the reworded one's message changes), their parents pointing at the new commits, and the
/// branch is moved to the new tip. Nothing is replayed: a `rebase --rebase-merges` merges
/// again, which changes the files when a merge was not what an automatic merge gives (`-s ours`,
/// a merge fixed by hand). No tree changes, so the working tree and the index are left as they
/// are and uncommitted changes need no stash.
pub fn reword_commit(root: &str, hash: &str, message: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    let message = message.trim();
    if message.is_empty() {
        return Err(AppError::General(
            "The commit message cannot be empty.".to_string(),
        ));
    }
    let target = git_exec(
        root,
        &["rev-parse", "--verify", &format!("{hash}^{{commit}}")],
    )?
    .trim()
    .to_string();
    refuse_where_history_stops(root, [target.as_str()], "Nothing was reworded")?;
    let head = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
    if target == head {
        // With an operation in progress, only at a rebase's `edit` stop of this commit (D-B).
        last_commit_reword(root)?;
        // `--only` with no paths: the message alone, whatever is staged stays staged.
        git_exec_stdin(
            root,
            &[
                "commit",
                "--amend",
                "--only",
                "--cleanup=whitespace",
                "-F",
                "-",
            ],
            message,
        )?;
        return Ok(());
    }
    let branch = current_branch_name(root).ok_or_else(|| {
        AppError::GitError("Check out a branch to reword one of its older commits.".to_string())
    })?;
    if git_exec(root, &["merge-base", "--is-ancestor", &target, &head]).is_err() {
        return Err(AppError::GitError(format!(
            "Commit {} is not part of '{branch}', so it cannot be reworded from here.",
            &target[..7.min(target.len())]
        )));
    }

    refuse_during_operation(root, "rewording a commit")?;
    // The commits are written again in UTF-8, as git's rebase writes them by default; a
    // repository that asks git for another encoding is left to git.
    if let Ok(asked) = git_exec(root, &["config", "--get", "i18n.commitEncoding"])
        && !is_utf8_name(asked.trim().as_bytes())
    {
        return Err(AppError::Refused(format!(
            "This repository writes its commits in {} (i18n.commitEncoding), which CtrlGit's \
             reword does not: reword the commit from the interactive rebase editor, where git \
             writes it; nothing was reworded.",
            asked.trim()
        )));
    }

    // The reworded commit and every commit descending from it up to HEAD, parents first.
    let mut ids = vec![target.clone()];
    ids.extend(
        git_exec(
            root,
            &[
                "rev-list",
                "--topo-order",
                "--reverse",
                "--ancestry-path",
                &format!("{target}..{head}"),
            ],
        )?
        .lines()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string),
    );
    let objects = read_commit_objects(root, &ids)?;
    let committer = git_exec(root, &["var", "GIT_COMMITTER_IDENT"])?
        .trim()
        .to_string();

    let mut new_ids: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut rewritten: Vec<(String, Vec<u8>)> = Vec::with_capacity(ids.len());
    let message = format!("{message}\n");
    for (id, object) in ids.iter().zip(&objects) {
        let new_message = (*id == target).then_some(message.as_bytes());
        let object = in_utf8(object).map_err(|encoding| {
            AppError::Refused(format!(
                "Commit {} is written in {encoding}, which CtrlGit's reword does not convert: \
                 reword it from the interactive rebase editor, where git converts it; nothing \
                 was reworded.",
                &id[..7.min(id.len())]
            ))
        })?;
        let bytes = rewrite_commit_object(&object, &new_ids, &committer, new_message);
        let new_id = compute_commit_id(&bytes, id.len())
            .unwrap_or_else(|| format!("pending-{}", rewritten.len()));
        new_ids.insert(id.clone(), new_id.clone());
        rewritten.push((new_id, bytes));
    }
    let new_head = write_commit_objects(root, rewritten)?;

    let subject = message.lines().next().unwrap_or_default();
    git_exec(
        root,
        &[
            "update-ref",
            "-m",
            &format!("reword: {subject}"),
            &format!("refs/heads/{branch}"),
            &new_head,
            &head,
        ],
    )?;
    Ok(())
}

/// The raw content of the commit objects `ids`, in that order: `git cat-file --batch`.
fn read_commit_objects(root: &str, ids: &[String]) -> AppResult<Vec<Vec<u8>>> {
    let mut input = ids.join("\n");
    input.push('\n');
    let output = crate::git::exec::git_exec_stdin_bytes(root, &["cat-file", "--batch"], &input)?;
    let mut objects = Vec::with_capacity(ids.len());
    let mut rest = output.as_slice();
    for id in ids {
        let bad = || AppError::GitError(format!("Could not read commit {id}"));
        let line_end = rest.iter().position(|b| *b == b'\n').ok_or_else(bad)?;
        let header = std::str::from_utf8(&rest[..line_end]).map_err(|_| bad())?;
        let mut fields = header.split(' ');
        let (Some(_), Some("commit"), Some(size)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(bad());
        };
        let size: usize = size.parse().map_err(|_| bad())?;
        let body_start = line_end + 1;
        let body = rest.get(body_start..body_start + size).ok_or_else(bad)?;
        objects.push(body.to_vec());
        rest = rest.get(body_start + size + 1..).unwrap_or_default();
    }
    Ok(objects)
}

/// Whether `name`, an encoding's name in a commit's header, is UTF-8 to git
/// (`is_encoding_utf8`).
fn is_utf8_name(name: &[u8]) -> bool {
    name.eq_ignore_ascii_case(b"utf-8") || name.eq_ignore_ascii_case(b"utf8")
}

/// Whether `name` is ISO-8859-1 by one of the names iconv knows it by, case ignored (the rule
/// of the 0.34 plan, phase 6a, checked against git's `utf8.c`).
fn is_latin1_name(name: &[u8]) -> bool {
    ["ISO-8859-1", "ISO8859-1", "ISO_8859-1", "LATIN1", "LATIN-1"]
        .iter()
        .any(|known| name.eq_ignore_ascii_case(known.as_bytes()))
}

/// `object` (a commit's raw content) in UTF-8, as git's rebase and amend write a commit they
/// write again (`repo_logmsg_reencode` to `i18n.commitEncoding`, UTF-8 by default): without its
/// `encoding` header, and, when that header says ISO-8859-1, every byte read as the character of
/// its value, as iconv converts it (authors, committer, message and the other headers, the whole
/// object as git converts it). With no header, or one naming UTF-8, the bytes stay; git then
/// fixes the invalid ones as it writes ([`fix_invalid_utf8`]). Any other encoding, or an
/// ISO-8859-1 commit holding a NUL (which git cuts there), is the encoding's name as the error:
/// left to git.
pub(super) fn in_utf8(object: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>, String> {
    let headers_end = object
        .windows(2)
        .position(|pair| pair == b"\n\n")
        .unwrap_or(object.len());
    // git takes the first `encoding` header, wherever it is among the headers.
    let mut at = 0;
    let mut header = None;
    for line in object[..headers_end].split(|b| *b == b'\n') {
        if let Some(name) = line.strip_prefix(b"encoding ") {
            header = Some((at, at + line.len() + 1, name));
            break;
        }
        at += line.len() + 1;
    }
    let Some((start, end, name)) = header else {
        return Ok(std::borrow::Cow::Borrowed(object));
    };
    let latin1 = is_latin1_name(name);
    if !latin1 && !is_utf8_name(name) {
        let name = String::from_utf8_lossy(name);
        return Err(if name.is_empty() {
            "an encoding with no name".to_string()
        } else {
            name.into_owned()
        });
    }
    let end = end.min(object.len());
    let rest = object[..start].iter().chain(&object[end..]);
    if !latin1 {
        return Ok(std::borrow::Cow::Owned(rest.copied().collect()));
    }
    if object.contains(&0) {
        return Err("ISO-8859-1 with a NUL byte".to_string());
    }
    let mut out = Vec::with_capacity(object.len() + 16);
    for &byte in rest {
        if byte < 0x80 {
            out.push(byte);
        } else {
            out.push(0xc0 | (byte >> 6));
            out.push(0x80 | (byte & 0x3f));
        }
    }
    Ok(std::borrow::Cow::Owned(out))
}

/// The offset of the first byte git does not take as UTF-8 in `bytes`, from `find_invalid_utf8`
/// of git's `commit.c`: a sequence of more than 4 bytes or too short, an overlong one, a
/// surrogate, a code point past U+10FFFF, U+xxFFFE and U+xxFFFF, U+FDD0 to U+FDEF.
fn first_invalid_utf8(bytes: &[u8]) -> Option<usize> {
    const MAX: [u32; 4] = [0x7f, 0x7ff, 0xffff, 0x10ffff];
    let mut at = 0;
    while at < bytes.len() {
        let first = bytes[at];
        if first < 0x80 {
            at += 1;
            continue;
        }
        let bad = Some(at);
        let mut c = first;
        let mut more = 0usize;
        while c & 0x40 != 0 {
            c <<= 1;
            more += 1;
        }
        if !(1..=3).contains(&more) || bytes.len() - at - 1 < more {
            return bad;
        }
        // The lead byte's own bits, from `c` shifted past its length bits, as git does.
        let mut code = u32::from((c & 0x7f) >> more);
        for next in &bytes[at + 1..=at + more] {
            if next & 0xc0 != 0x80 {
                return bad;
            }
            code = (code << 6) | u32::from(next & 0x3f);
        }
        if code < MAX[more - 1] + 1 || code > MAX[more] {
            return bad;
        }
        if code & 0x1f_f800 == 0xd800
            || code & 0xfffe == 0xfffe
            || (0xfdd0..=0xfdef).contains(&code)
        {
            return bad;
        }
        at += more + 1;
    }
    None
}

/// `bytes` as git writes a commit in UTF-8 (`verify_utf8` of `commit.c`, run on every commit a
/// rebase or an amend writes): each byte it does not take as UTF-8 is read as ISO-8859-1, and
/// git warns "commit message did not conform to UTF-8". Valid bytes come back as they are.
pub(super) fn fix_invalid_utf8(bytes: Vec<u8>) -> Vec<u8> {
    let Some(mut bad) = first_invalid_utf8(&bytes) else {
        return bytes;
    };
    let mut out = Vec::with_capacity(bytes.len() + 16);
    let mut from = 0;
    loop {
        out.extend_from_slice(&bytes[from..bad]);
        let byte = bytes[bad];
        out.push(0xc0 + (byte >> 6));
        out.push(0x80 + (byte & 0x3f));
        from = bad + 1;
        match first_invalid_utf8(&bytes[from..]) {
            Some(next) => bad = from + next,
            None => break,
        }
    }
    out.extend_from_slice(&bytes[from..]);
    out
}

/// `object` (a commit's raw content, in UTF-8: [`in_utf8`]) with its parents replaced by their
/// rewritten ids, the committer set to `committer` (as a rebase does), its signature dropped (it
/// signed the old content), when given a new UTF-8 message, and its bytes as git writes them in
/// UTF-8 ([`fix_invalid_utf8`]).
pub(super) fn rewrite_commit_object(
    object: &[u8],
    new_ids: &std::collections::HashMap<String, String>,
    committer: &str,
    new_message: Option<&[u8]>,
) -> Vec<u8> {
    let split = object
        .windows(2)
        .position(|pair| pair == b"\n\n")
        .unwrap_or(object.len());
    let (headers, message) = (
        &object[..split],
        object.get(split + 2..).unwrap_or_default(),
    );
    let mut out = Vec::with_capacity(object.len() + 64);
    let mut skipping = false;
    for line in headers.split(|b| *b == b'\n') {
        if line.starts_with(b" ") {
            // A continuation of a multi-line header (a signature, a merged tag).
            if !skipping {
                out.extend_from_slice(line);
                out.push(b'\n');
            }
            continue;
        }
        skipping = false;
        if let Some(parent) = line.strip_prefix(b"parent ") {
            let parent = String::from_utf8_lossy(parent);
            let parent = new_ids
                .get(parent.as_ref())
                .map_or(parent.as_ref(), String::as_str);
            out.extend_from_slice(format!("parent {parent}\n").as_bytes());
        } else if line.starts_with(b"committer ") {
            out.extend_from_slice(format!("committer {committer}\n").as_bytes());
        } else if line.starts_with(b"gpgsig") {
            skipping = true;
        } else {
            out.extend_from_slice(line);
            out.push(b'\n');
        }
    }
    out.push(b'\n');
    out.extend_from_slice(new_message.unwrap_or(message));
    fix_invalid_utf8(out)
}

/// The id git will give the commit object `bytes`, computed in process so a chain of commits
/// can be written with one `git hash-object`; `None` for an unknown hash (by id length).
fn compute_commit_id(bytes: &[u8], hex_len: usize) -> Option<String> {
    let kind = match hex_len {
        40 => gix::hash::Kind::Sha1,
        _ => return None,
    };
    gix::objs::compute_hash(kind, gix::objs::Kind::Commit, bytes)
        .ok()
        .map(|id| id.to_string())
}

/// Writes the rewritten commits (each with the id computed for it, or `pending-<n>` when it
/// could not be computed) into the object database, and returns the id of the last one. With
/// every id known, one `git hash-object` writes them all and its ids are checked against the
/// computed ones; otherwise each is written in turn and the ids are patched into its children.
fn write_commit_objects(root: &str, commits: Vec<(String, Vec<u8>)>) -> AppResult<String> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .ok_or_else(|| AppError::GitError("Could not find the .git directory".to_string()))?
        .git_dir;
    let work_dir = git_dir.join("ctrlgit-reword");
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir)?;
    let result = (|| {
        let all_known = commits.iter().all(|(id, _)| !id.starts_with("pending-"));
        if all_known {
            let mut paths = String::new();
            for (index, (_, bytes)) in commits.iter().enumerate() {
                let file = work_dir.join(format!("commit-{index}"));
                std::fs::write(&file, bytes)?;
                paths.push_str(&file.to_string_lossy());
                paths.push('\n');
            }
            let written = git_exec_stdin(
                root,
                &[
                    "hash-object",
                    "-w",
                    "-t",
                    "commit",
                    "--no-filters",
                    "--stdin-paths",
                ],
                &paths,
            )?;
            let written: Vec<&str> = written.lines().map(str::trim).collect();
            let expected: Vec<&str> = commits.iter().map(|(id, _)| id.as_str()).collect();
            if written != expected {
                return Err(AppError::GitError(
                    "The rewritten commits did not get the expected ids; nothing was changed."
                        .to_string(),
                ));
            }
            return Ok(expected.last().map(|id| id.to_string()).unwrap_or_default());
        }
        let mut replaced: Vec<(String, String)> = Vec::new();
        let mut last = String::new();
        for (index, (pending, bytes)) in commits.into_iter().enumerate() {
            let mut bytes = bytes;
            for (from, to) in &replaced {
                let needle = format!("parent {from}\n");
                let replacement = format!("parent {to}\n");
                bytes = replace_bytes(&bytes, needle.as_bytes(), replacement.as_bytes());
            }
            let file = work_dir.join(format!("commit-{index}"));
            std::fs::write(&file, &bytes)?;
            let id = git_exec(
                root,
                &[
                    "hash-object",
                    "-w",
                    "-t",
                    "commit",
                    "--no-filters",
                    &file.to_string_lossy(),
                ],
            )?
            .trim()
            .to_string();
            replaced.push((pending, id.clone()));
            last = id;
        }
        Ok(last)
    })();
    let _ = std::fs::remove_dir_all(&work_dir);
    result
}

fn replace_bytes(haystack: &[u8], needle: &[u8], replacement: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(haystack.len());
    let mut at = 0;
    while at < haystack.len() {
        if haystack[at..].starts_with(needle) {
            out.extend_from_slice(replacement);
            at += needle.len();
        } else {
            out.push(haystack[at]);
            at += 1;
        }
    }
    out
}
