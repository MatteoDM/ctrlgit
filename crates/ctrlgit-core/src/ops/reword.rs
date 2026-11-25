//! Rewording a commit, and rewriting the commits after it.

use super::*;

/// The full message of a commit (subject and body).
pub fn commit_message(root: &str, hash: &str) -> AppResult<String> {
    not_an_option(hash, "revision")?;
    Ok(git_exec(root, &["log", "-1", "--format=%B", hash])?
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
    let head = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
    if target == head {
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
        let bytes = rewrite_commit_object(object, &new_ids, &committer, new_message);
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

/// `object` (a commit's raw content) with its parents replaced by their rewritten ids, the
/// committer set to `committer` (as a rebase does), its signature dropped (it signed the old
/// content), and, when given, a new UTF-8 message (without the old `encoding` header).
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
        } else if line.starts_with(b"gpgsig")
            || (new_message.is_some() && line.starts_with(b"encoding "))
        {
            skipping = true;
        } else {
            out.extend_from_slice(line);
            out.push(b'\n');
        }
    }
    out.push(b'\n');
    out.extend_from_slice(new_message.unwrap_or(message));
    out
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
