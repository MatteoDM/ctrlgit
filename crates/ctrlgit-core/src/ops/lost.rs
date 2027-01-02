//! Commits nothing reaches any more: a stash dropped or cleared, the commits of a branch deleted
//! once its reflog expired, found with `git fsck` and brought back as a branch or a stash.

use super::*;
use crate::git::exec::GIT_NOT_STARTED;

/// A commit no branch, tag, stash or reflog reaches (a "dangling" one: the tip of what was
/// lost, whose history comes with it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LostCommit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    /// The commit's date, in seconds.
    pub date: i64,
    pub subject: String,
    /// A stash `git stash` made (its message "WIP on …" or "On …", its second parent the index
    /// commit "index on …"), which `git stash store` can put back in the list.
    pub stash: bool,
    /// The annotated tag deleted that held it, and the tag's own id: `git tag <name> <id>` brings it
    /// back with its message. git names the tag then, never the commit.
    pub tag: Option<(String, String)>,
}

/// What a search for lost commits found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LostSearch {
    /// Newest first.
    pub commits: Vec<LostCommit>,
    /// Why some may be missing: git found the repository damaged, in its words (the first of
    /// them). It names what it found all the same, unless the damage stopped it.
    pub incomplete: Option<String>,
}

/// The commits `git fsck` finds dangling, newest first. `--connectivity-only` reads no file's
/// content, so it costs a walk of the history rather than of every object; on a very large
/// repository it still takes a while, and `cancel` stops it. Commits a reflog still holds are
/// not lost: the Reflog Explorer lists them.
///
/// git exits with an error for any damage, a branch's file emptied by a power cut or an `origin/HEAD`
/// whose branch the server renamed, after it has named the dangling commits (2.35 to 2.56): what it
/// named is kept, and [`LostSearch::incomplete`] says why there may be more.
pub fn lost_commits(root: &str, cancel: &AtomicBool) -> AppResult<LostSearch> {
    let mut output = Vec::new();
    let ran = git_exec_stream(
        root,
        &["fsck", "--connectivity-only", "--no-progress", "--dangling"],
        &[],
        cancel,
        &mut |bytes| output.extend_from_slice(bytes),
    );
    if cancel.load(Ordering::Relaxed) {
        return Err(AppError::General(
            crate::git::exec::GIT_CANCELLED.to_string(),
        ));
    }
    let incomplete = match ran {
        Ok(()) => None,
        Err(AppError::GitError(said)) if !said.starts_with(GIT_NOT_STARTED) => {
            Some(damage_said(&said))
        }
        Err(error) => return Err(error),
    };
    let output = String::from_utf8_lossy(&output);
    let mut hashes = parse_dangling_commits(&output);
    let tags = tagged(root, &parse_dangling(&output, "dangling tag "))?;
    for (commit, _, _) in &tags {
        if !hashes.contains(commit) {
            hashes.push(commit.clone());
        }
    }
    if hashes.is_empty() {
        return Ok(LostSearch {
            commits: Vec::new(),
            incomplete,
        });
    }
    let mut commits = describe_commits(root, &hashes)?;
    for (commit, name, id) in tags {
        if let Some(lost) = commits.iter_mut().find(|lost| lost.hash == commit) {
            lost.tag.get_or_insert((name, id));
        }
    }
    let index_commits: Vec<String> = commits
        .iter()
        .filter(|commit| looks_like_a_stash(&commit.subject) && commit.parents.len() >= 2)
        .map(|commit| commit.parents[1].clone())
        .collect();
    if !index_commits.is_empty() {
        let indexes = describe_commits(root, &index_commits)?;
        for commit in &mut commits {
            commit.stash = looks_like_a_stash(&commit.subject)
                && commit.parents.get(1).is_some_and(|second| {
                    indexes.iter().any(|index| {
                        &index.hash == second && index.subject.starts_with("index on ")
                    })
                });
        }
    }
    commits.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.hash.cmp(&b.hash)));
    Ok(LostSearch {
        commits,
        incomplete,
    })
}

/// The first line of what `git fsck` said of the damage, and the command that repairs the common
/// one: the server renamed its default branch, and `refs/remotes/<remote>/HEAD` names the old one.
fn damage_said(said: &str) -> String {
    let first = said
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let first = first
        .strip_prefix("error: ")
        .or_else(|| first.strip_prefix("fatal: "))
        .unwrap_or(first);
    let remote = first
        .strip_prefix("refs/remotes/")
        .and_then(|rest| rest.split_once("/HEAD: "))
        .map(|(remote, _)| remote);
    match remote {
        Some(remote) => format!(
            "refs/remotes/{remote}/HEAD names a branch that is gone (git remote set-head {remote} \
             --auto repairs it)"
        ),
        None => first.to_string(),
    }
}

/// The commits of `git fsck`'s "dangling commit <id>" lines (blobs and trees left out).
pub fn parse_dangling_commits(output: &str) -> Vec<String> {
    parse_dangling(output, "dangling commit ")
}

fn parse_dangling(output: &str, what: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| line.trim().strip_prefix(what))
        .map(str::trim)
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_string)
        .collect()
}

/// Of the tags `ids`, deleted, each that led to a commit: that commit, the tag's name and its id. A tag
/// only another tag names is in that one. Two git commands, none without a tag.
fn tagged(root: &str, ids: &[String]) -> AppResult<Vec<(String, String, String)>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let input = ids.join("\n") + "\n";
    let bodies = git_exec_stdin(root, &["cat-file", "--batch"], &input)?;
    let peeled: String = ids.iter().map(|id| format!("{id}^{{commit}}\n")).collect();
    let commits = git_exec_stdin(root, &["cat-file", "--batch-check"], &peeled)?;
    Ok(ids
        .iter()
        .zip(commits.lines())
        .filter_map(|(id, commit)| {
            let (commit, _) = commit.split_once(" commit ")?;
            // `<id> tag <size>`, then the tag: `object …`, `type …`, `tag <name>`.
            let body = bodies.split_once(&format!("{id} tag "))?.1;
            let name = body
                .lines()
                .skip(1)
                .take_while(|line| !line.is_empty())
                .find_map(|line| line.strip_prefix("tag "))?;
            Some((commit.to_string(), name.to_string(), id.clone()))
        })
        .collect())
}

/// A message `git stash` writes: "WIP on <branch>: …" or, with a message, "On <branch>: …".
fn looks_like_a_stash(subject: &str) -> bool {
    (subject.starts_with("WIP on ") || subject.starts_with("On ")) && subject.contains(": ")
}

/// One `git log --no-walk --stdin` for all of `hashes`: their parents, author, date and subject.
fn describe_commits(root: &str, hashes: &[String]) -> AppResult<Vec<LostCommit>> {
    let input = hashes.join("\n") + "\n";
    let output = git_exec_stdin(
        root,
        &[
            "log",
            "--no-walk=unsorted",
            "--stdin",
            "--encoding=UTF-8",
            "--format=%H%x00%P%x00%an%x00%at%x00%s%x00",
        ],
        &input,
    )?;
    Ok(output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\0');
            let hash = fields.next()?.trim().to_string();
            if hash.is_empty() {
                return None;
            }
            let parents = fields
                .next()?
                .split_whitespace()
                .map(str::to_string)
                .collect();
            let author = fields.next()?.to_string();
            let date = fields.next()?.trim().parse().unwrap_or(0);
            let subject = fields.next().unwrap_or_default().to_string();
            Some(LostCommit {
                hash,
                parents,
                author,
                date,
                subject,
                stash: false,
                tag: None,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dangling_commits_are_read_from_fsck() {
        let output = "dangling blob 1111111111111111111111111111111111111111\n\
                      dangling commit 2222222222222222222222222222222222222222\n\
                      dangling tree 3333333333333333333333333333333333333333\n\
                      dangling commit 4444444444444444444444444444444444444444\n\
                      notice: HEAD points to an unborn branch (main)\n";
        assert_eq!(
            parse_dangling_commits(output),
            [
                "2222222222222222222222222222222222222222",
                "4444444444444444444444444444444444444444"
            ]
        );
        assert!(parse_dangling_commits("").is_empty());
    }

    #[test]
    fn stash_messages_are_told_from_others() {
        assert!(looks_like_a_stash("WIP on main: 1a2b3c4 base"));
        assert!(looks_like_a_stash("On feature/x: my message"));
        assert!(!looks_like_a_stash("Only a commit"));
        assert!(!looks_like_a_stash("On the road"));
    }
}
