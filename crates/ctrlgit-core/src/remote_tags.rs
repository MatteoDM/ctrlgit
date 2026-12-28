//! Tags published on remotes. Git keeps no local refs for them, so after every fetch, pull and
//! clone their list is read with `git ls-remote --tags` and cached in
//! `<common git dir>/ctrlgit/remote-tags`. A tag deleted locally but still on a remote can then
//! be shown, restored or deleted there, and a local tag says whether a remote has it.

use crate::error::{AppError, AppResult};
use crate::git::exec::{git_exec, git_exec_without_prompts};
use crate::git::gitdir::resolve_git_dirs;
use crate::types::{NamedRef, RemoteTag, TagOnRemotes};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// One cached line: (remote, tag name, commit the tag points to).
type Entry = (String, String, String);

/// What the cache holds: the tags of each remote, and the remotes whose list was read at least
/// once (a remote with no tag at all is read too). A remote line is `remote<TAB>`: two fields,
/// which a CtrlGit before 0.33 skips as it skips every line that does not split in three.
///
/// A file of 0.33 or later starts with [`HEADER`] (one field: skipped before 0.33 too), and then
/// only its `remote<TAB>` lines say which lists were read: a tag pushed from CtrlGit adds a line
/// for its remote without reading that remote's list. A file without it was written by an older
/// CtrlGit, which wrote lines only for the remotes it had read.
#[derive(Default)]
struct Cache {
    entries: Vec<Entry>,
    read: BTreeSet<String>,
}

/// The first line of a cache written by CtrlGit 0.33 or later.
const HEADER: &str = "# ctrlgit remote-tags 2";

/// The file of the cache in the common Git directory.
const CACHE_FILE: &str = "ctrlgit/remote-tags";

/// Where the remote tag list of a repository is cached; shared by its linked worktrees.
pub fn cache_path(root: &Path) -> Option<PathBuf> {
    resolve_git_dirs(root).map(|dirs| dirs.common_dir.join(CACHE_FILE))
}

/// The text of the cache at `path`, when it is a regular file: read with the state, it never waits on a
/// FIFO. Hundreds of thousands of tags fit.
fn read_whole(path: &Path) -> Option<String> {
    const LIMIT: u64 = 256 << 20;
    let bytes = crate::contained::read_small_file(path, LIMIT).ok()?;
    String::from_utf8(bytes).ok()
}

fn read_cache(root: &Path) -> Cache {
    let Some(content) = cache_path(root).and_then(|path| read_whole(&path)) else {
        return Cache::default();
    };
    let mut cache = Cache::default();
    let current_format = content.lines().next() == Some(HEADER);
    for line in content.lines() {
        let mut fields = line.splitn(3, '\t');
        match (fields.next(), fields.next(), fields.next()) {
            (Some(remote), Some(tag), Some(commit)) if !tag.is_empty() => {
                if !current_format {
                    cache.read.insert(remote.to_string());
                }
                cache
                    .entries
                    .push((remote.to_string(), tag.to_string(), commit.to_string()));
            }
            (Some(remote), Some(""), None) if !remote.is_empty() => {
                cache.read.insert(remote.to_string());
            }
            _ => {}
        }
    }
    cache
}

/// Writes the cache only when it changed: its mtime is part of the history fingerprint, so a
/// fetch that finds the same tags must not cause a full refresh.
fn write_cache(root: &Path, mut cache: Cache) -> AppResult<()> {
    let dirs = resolve_git_dirs(root)
        .ok_or_else(|| AppError::General("Not a Git working tree".to_string()))?;
    let path = dirs.common_dir.join(CACHE_FILE);
    cache.entries.sort();
    cache.entries.dedup();
    let mut content = format!("{HEADER}\n");
    content.extend(cache.read.iter().map(|remote| format!("{remote}\t\n")));
    content.extend(
        cache
            .entries
            .iter()
            .map(|(remote, tag, commit)| format!("{remote}\t{tag}\t{commit}\n")),
    );
    if read_whole(&path).as_deref() == Some(content.as_str()) {
        return Ok(());
    }
    // Written unasked, after a fetch: never through a link to another file.
    crate::git::gitdir::write_own_file(&dirs.common_dir, CACHE_FILE, &content)?;
    Ok(())
}

/// Parses `git ls-remote --tags` output into tag -> commit. Annotated tags appear twice; the
/// peeled `^{}` line names the commit.
pub fn parse_ls_remote_tags(output: &str) -> BTreeMap<String, String> {
    let mut direct = BTreeMap::new();
    let mut peeled = BTreeMap::new();
    for line in output.lines() {
        let Some((hash, reference)) = line.split_once('\t') else {
            continue;
        };
        let Some(name) = reference.strip_prefix("refs/tags/") else {
            continue;
        };
        match name.strip_suffix("^{}") {
            Some(name) => peeled.insert(name.to_string(), hash.to_string()),
            None => direct.insert(name.to_string(), hash.to_string()),
        };
    }
    direct.extend(peeled);
    direct
}

/// Re-reads the tags of every remote `git fetch --all` reads ([`skipped_by_fetch_all`]). A
/// remote that cannot be reached keeps its previous list; the call fails only when no remote
/// answered.
pub fn refresh_remote_tags(root: &str) -> AppResult<()> {
    refresh_remote_tags_except(root, &[])
}

/// The remotes `git fetch --all` leaves out: `remote.<name>.skipFetchAll`, or its older name
/// `skipDefaultUpdate`, the last of the two that git reads. A value git refuses leaves out none.
pub(crate) fn skipped_by_fetch_all(root: &str) -> HashSet<String> {
    const KEYS: [&str; 2] = [".skipfetchall", ".skipdefaultupdate"];
    let set = crate::repo::read_or_git(
        root,
        crate::git::inproc::remotes_skipped_by_fetch_all,
        &[
            "config",
            "--type=bool",
            "--get-regexp",
            r"^remote\..*\.(skipfetchall|skipdefaultupdate)$",
        ],
    )
    .unwrap_or_default();
    let mut skipped = HashSet::new();
    for line in set.lines() {
        let Some((key, value)) = line.rsplit_once(' ') else {
            continue;
        };
        let Some(remote) = key.strip_prefix("remote.").and_then(|key| {
            KEYS.iter()
                .find_map(|suffix| key.strip_suffix(suffix))
                .map(str::to_string)
        }) else {
            continue;
        };
        if value == "true" {
            skipped.insert(remote);
        } else {
            skipped.remove(&remote);
        }
    }
    skipped
}

/// [`refresh_remote_tags`] of `only` when given (the remote a pull fetched from: one
/// `ls-remote` instead of one per remote); a name that is not a remote (a URL, `.`) reads
/// nothing.
pub fn refresh_remote_tags_of(root: &str, only: Option<&str>) -> AppResult<()> {
    refresh_where(root, |remote| only.is_none_or(|only| only == remote))
}

/// [`refresh_remote_tags`] of the remotes but `failed` (those a fetch could not reach just
/// now: asking them again would wait for the same timeout); theirs stay as last read.
pub fn refresh_remote_tags_except(root: &str, failed: &[String]) -> AppResult<()> {
    let skipped = skipped_by_fetch_all(root);
    refresh_where(root, |remote| {
        !skipped.contains(remote) && !failed.iter().any(|f| f == remote)
    })
}

fn refresh_where(root: &str, read: impl Fn(&str) -> bool) -> AppResult<()> {
    let remotes: Vec<String> = git_exec(root, &["remote"])?
        .lines()
        .map(str::trim)
        // One whose name git would take for an option is never asked.
        .filter(|remote| !remote.is_empty() && !remote.starts_with('-'))
        .map(str::to_string)
        .collect();
    let to_read: Vec<&String> = remotes.iter().filter(|remote| read(remote)).collect();
    if to_read.is_empty() {
        return Ok(());
    }

    let root_path = Path::new(root);
    let mut cache = read_cache(root_path);
    let mut first_error = None;
    let mut answered = 0;
    for remote in to_read {
        // Read after every fetch, the background one too: it never asks.
        let output = git_exec_without_prompts(root, &["ls-remote", "--tags", remote.as_str()]);
        match output {
            Ok(output) => {
                answered += 1;
                cache.read.insert(remote.clone());
                cache
                    .entries
                    .retain(|(cached_remote, _, _)| cached_remote != remote);
                cache.entries.extend(
                    parse_ls_remote_tags(&output)
                        .into_iter()
                        .map(|(tag, commit)| (remote.clone(), tag, commit)),
                );
            }
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    // Forget remotes that were removed from the configuration.
    let known: HashSet<&String> = remotes.iter().collect();
    cache
        .entries
        .retain(|(remote, _, _)| known.contains(remote));
    cache.read.retain(|remote| known.contains(remote));
    write_cache(root_path, cache)?;

    match first_error {
        Some(error) if answered == 0 => Err(error),
        _ => Ok(()),
    }
}

/// Records that `tag` now exists on `remote` (after pushing it).
pub fn remember_remote_tag(root: &str, remote: &str, tag: &str, commit: &str) -> AppResult<()> {
    remember_remote_tags(root, remote, &[(tag.to_string(), commit.to_string())])
}

/// Records that `remote` now has each `(tag, commit)`, in one read and one write of the list:
/// the tags a push sent.
pub fn remember_remote_tags(root: &str, remote: &str, tags: &[(String, String)]) -> AppResult<()> {
    if tags.is_empty() {
        return Ok(());
    }
    let root_path = Path::new(root);
    let mut cache = read_cache(root_path);
    let named: std::collections::HashSet<&str> = tags.iter().map(|(t, _)| t.as_str()).collect();
    cache
        .entries
        .retain(|(r, t, _)| !(r == remote && named.contains(t.as_str())));
    cache.entries.extend(
        tags.iter()
            .map(|(tag, commit)| (remote.to_string(), tag.clone(), commit.clone())),
    );
    write_cache(root_path, cache)
}

/// Records that `tag` was deleted from `remote`.
pub fn forget_remote_tag(root: &str, remote: &str, tag: &str) -> AppResult<()> {
    let root_path = Path::new(root);
    let mut cache = read_cache(root_path);
    cache.entries.retain(|(r, t, _)| !(r == remote && t == tag));
    write_cache(root_path, cache)
}

/// What the remotes' tag lists say about this repository's tags, from one read of the cache.
#[derive(Debug, Default)]
pub struct RemoteTagsSeen {
    /// Tags on a remote and not here ([`RepoState::remote_only_tags`](crate::types::RepoState)).
    pub remote_only: Vec<RemoteTag>,
    /// Local tags a remote has, by name.
    pub on_remotes: BTreeMap<String, TagOnRemotes>,
    /// The remotes whose list was read at least once.
    pub read: Vec<String>,
}

/// Tags that exist on at least one remote but not locally, sorted by name.
pub fn remote_only_tags(root: &str, local_tags: &[NamedRef]) -> Vec<RemoteTag> {
    remote_tags_seen(root, local_tags).remote_only
}

/// The cache read once and set against `local_tags` (their `hash` the commit, peeled): the tags
/// only on a remote, the local tags a remote has on the same commit or on another, and which
/// remotes were read. No git: the list was read after the last fetch, pull or clone.
pub fn remote_tags_seen(root: &str, local_tags: &[NamedRef]) -> RemoteTagsSeen {
    let local: HashMap<&str, &str> = local_tags
        .iter()
        .map(|tag| (tag.name.as_str(), tag.hash.as_str()))
        .collect();
    let cache = read_cache(Path::new(root));
    let mut on_remotes: BTreeMap<String, TagOnRemotes> = BTreeMap::new();
    let mut by_name: BTreeMap<String, (String, BTreeSet<String>)> = BTreeMap::new();
    for (remote, tag, commit) in cache.entries {
        if let Some(here) = local.get(tag.as_str()) {
            let seen = on_remotes.entry(tag).or_default();
            if *here == commit {
                seen.same_commit.push(remote);
            } else {
                seen.other_commit.push((remote, commit));
            }
            continue;
        }
        let entry = by_name
            .entry(tag)
            .or_insert_with(|| (commit, BTreeSet::new()));
        entry.1.insert(remote);
    }
    let remote_only = by_name
        .into_iter()
        .map(|(name, (hash, remotes))| RemoteTag {
            name,
            hash,
            remotes: remotes.into_iter().collect(),
        })
        .collect();
    RemoteTagsSeen {
        remote_only,
        on_remotes,
        read: cache.read.into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_ls_remote_tags;

    #[test]
    fn annotated_tags_resolve_to_their_commit() {
        let output = "1111\trefs/tags/v1.0\n\
                      2222\trefs/tags/v2.0\n\
                      3333\trefs/tags/v2.0^{}\n\
                      4444\trefs/heads/main\n";
        let tags = parse_ls_remote_tags(output);
        assert_eq!(tags.len(), 2);
        assert_eq!(tags["v1.0"], "1111");
        assert_eq!(tags["v2.0"], "3333");
    }
}
