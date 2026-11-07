//! Tags published on remotes. Git keeps no local refs for them, so after every fetch their list
//! is read with `git ls-remote --tags` and cached in `<common git dir>/ctrlgit/remote-tags`.
//! A tag deleted locally but still on a remote can then be shown, restored or deleted there.

use crate::error::{AppError, AppResult};
use crate::git::exec::{git_exec, git_exec_without_prompts};
use crate::git::gitdir::resolve_git_dirs;
use crate::types::{NamedRef, RemoteTag};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// One cached line: (remote, tag name, commit the tag points to).
type Entry = (String, String, String);

/// Where the remote tag list of a repository is cached; shared by its linked worktrees.
pub fn cache_path(root: &Path) -> Option<PathBuf> {
    resolve_git_dirs(root).map(|dirs| dirs.common_dir.join("ctrlgit").join("remote-tags"))
}

fn read_entries(root: &Path) -> Vec<Entry> {
    let Some(content) = cache_path(root).and_then(|path| fs::read_to_string(path).ok()) else {
        return Vec::new();
    };
    content
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            Some((
                fields.next()?.to_string(),
                fields.next()?.to_string(),
                fields.next()?.to_string(),
            ))
        })
        .collect()
}

/// Writes the cache only when it changed: its mtime is part of the history fingerprint, so a
/// fetch that finds the same tags must not cause a full refresh.
fn write_entries(root: &Path, mut entries: Vec<Entry>) -> AppResult<()> {
    let path =
        cache_path(root).ok_or_else(|| AppError::General("Not a Git working tree".to_string()))?;
    entries.sort();
    entries.dedup();
    let content: String = entries
        .iter()
        .map(|(remote, tag, commit)| format!("{remote}\t{tag}\t{commit}\n"))
        .collect();
    if fs::read_to_string(&path).ok().as_deref() == Some(content.as_str()) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, content)?;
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

/// Re-reads the tags of every remote. A remote that cannot be reached keeps its previous list;
/// the call fails only when no remote answered.
pub fn refresh_remote_tags(root: &str) -> AppResult<()> {
    let remotes: Vec<String> = git_exec(root, &["remote"])?
        .lines()
        .map(str::trim)
        .filter(|remote| !remote.is_empty())
        .map(str::to_string)
        .collect();
    if remotes.is_empty() {
        return Ok(());
    }

    let root_path = Path::new(root);
    let mut entries = read_entries(root_path);
    let mut first_error = None;
    let mut answered = 0;
    for remote in &remotes {
        // Read after every fetch, the background one too: it never asks.
        let output = git_exec_without_prompts(root, &["ls-remote", "--tags", remote.as_str()]);
        match output {
            Ok(output) => {
                answered += 1;
                entries.retain(|(cached_remote, _, _)| cached_remote != remote);
                entries.extend(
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
    entries.retain(|(remote, _, _)| known.contains(remote));
    write_entries(root_path, entries)?;

    match first_error {
        Some(error) if answered == 0 => Err(error),
        _ => Ok(()),
    }
}

/// Records that `tag` now exists on `remote` (after pushing it).
pub fn remember_remote_tag(root: &str, remote: &str, tag: &str, commit: &str) -> AppResult<()> {
    let root_path = Path::new(root);
    let mut entries = read_entries(root_path);
    entries.retain(|(r, t, _)| !(r == remote && t == tag));
    entries.push((remote.to_string(), tag.to_string(), commit.to_string()));
    write_entries(root_path, entries)
}

/// Records that `tag` was deleted from `remote`.
pub fn forget_remote_tag(root: &str, remote: &str, tag: &str) -> AppResult<()> {
    let root_path = Path::new(root);
    let mut entries = read_entries(root_path);
    entries.retain(|(r, t, _)| !(r == remote && t == tag));
    write_entries(root_path, entries)
}

/// Tags that exist on at least one remote but not locally, sorted by name.
pub fn remote_only_tags(root: &str, local_tags: &[NamedRef]) -> Vec<RemoteTag> {
    let local: HashSet<&str> = local_tags.iter().map(|tag| tag.name.as_str()).collect();
    let mut by_name: BTreeMap<String, (String, BTreeSet<String>)> = BTreeMap::new();
    for (remote, tag, commit) in read_entries(Path::new(root)) {
        if local.contains(tag.as_str()) {
            continue;
        }
        let entry = by_name
            .entry(tag)
            .or_insert_with(|| (commit, BTreeSet::new()));
        entry.1.insert(remote);
    }
    by_name
        .into_iter()
        .map(|(name, (hash, remotes))| RemoteTag {
            name,
            hash,
            remotes: remotes.into_iter().collect(),
        })
        .collect()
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
