//! Locates a repository's Git directories and fingerprints its history from the filesystem,
//! so the periodic refresh can tell whether refs moved without starting a `git` process.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

thread_local! {
    static PROBES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Runs one filesystem call, counted in [`probes_on_this_thread`].
pub(crate) fn probe<T>(call: impl FnOnce() -> T) -> T {
    PROBES.with(|probes| probes.set(probes.get() + 1));
    call()
}

/// How many filesystem calls this thread has made through [`probe`]: those of
/// [`resolve_git_dirs`] and of the configuration checks of the in-process reads.
pub(crate) fn probes_on_this_thread() -> u64 {
    PROBES.with(std::cell::Cell::get)
}

/// The directories Git uses for one working tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitDirs {
    /// Per-worktree directory: `HEAD`, `index`, `MERGE_HEAD`, `rebase-merge/`, ...
    pub git_dir: PathBuf,
    /// Shared directory: `refs/`, `packed-refs`, `logs/refs/stash`, `config`.
    /// Equal to `git_dir` except in linked worktrees.
    pub common_dir: PathBuf,
}

/// Resolves `<root>/.git`, following a `gitdir:` file (linked worktrees, submodules) and a
/// `commondir` file. Returns `None` when `root` is not the top of a working tree.
pub fn resolve_git_dirs(root: &Path) -> Option<GitDirs> {
    let dot_git = root.join(".git");
    let git_dir = if probe(|| dot_git.is_dir()) {
        dot_git
    } else {
        let content = probe(|| fs::read_to_string(&dot_git)).ok()?;
        let target = PathBuf::from(content.trim().strip_prefix("gitdir:")?.trim());
        let target = if target.is_relative() {
            root.join(target)
        } else {
            target
        };
        probe(|| target.canonicalize()).ok()?
    };

    let common_dir = match probe(|| fs::read_to_string(git_dir.join("commondir"))) {
        Ok(content) => {
            let common = PathBuf::from(content.trim());
            let common = if common.is_relative() {
                git_dir.join(common)
            } else {
                common
            };
            probe(|| common.canonicalize()).unwrap_or(common)
        }
        Err(_) => git_dir.clone(),
    };

    Some(GitDirs {
        git_dir,
        common_dir,
    })
}

/// Hashes everything that changes when history or refs change: `HEAD`, every loose ref,
/// `packed-refs`, the stash reflog, the repository config and the cached remote tag list. Loose refs and the other
/// files contribute their size and modification time, so no file is read except `HEAD`.
pub fn history_fingerprint(root: &Path) -> Option<u64> {
    let dirs = resolve_git_dirs(root)?;
    let mut hasher = DefaultHasher::new();

    fs::read(dirs.git_dir.join("HEAD")).ok()?.hash(&mut hasher);
    for file in [
        "packed-refs",
        "logs/refs/stash",
        "config",
        "ctrlgit/remote-tags",
    ] {
        file.hash(&mut hasher);
        hash_metadata(&dirs.common_dir.join(file), &mut hasher);
    }
    hash_tree(&dirs.common_dir.join("refs"), &mut hasher);

    Some(hasher.finish())
}

fn hash_metadata(path: &Path, hasher: &mut DefaultHasher) {
    hash_stamp(fs::metadata(path).ok().map(|meta| stamp_of(&meta)), hasher);
}

fn hash_stamp(stamp: Option<FileStamp>, hasher: &mut DefaultHasher) {
    match stamp {
        Some((len, modified)) => {
            len.hash(hasher);
            modified
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|age| age.as_nanos())
                .hash(hasher);
        }
        None => 0u8.hash(hasher),
    }
}

/// A file's size and modification time.
pub type FileStamp = (u64, Option<SystemTime>);

pub(crate) fn stamp_of(meta: &fs::Metadata) -> FileStamp {
    (meta.len(), meta.modified().ok())
}

/// The size and modification time of each of `paths` under `root`, in order (`None` for one
/// that can't be read). On Windows each lookup of a single file opens it, and an antivirus
/// inspects every open: thousands of changed files cost a fifth of a second per refresh. A
/// directory listing carries the same data for all its files at once, so files sharing a
/// directory are read from one listing, which stops once it has found them all, and falls
/// back to single lookups when the directory is much larger than what is wanted from it.
pub fn file_stamps<'a>(
    root: &Path,
    paths: impl IntoIterator<Item = &'a str>,
) -> Vec<Option<FileStamp>> {
    file_metadata(root, paths)
        .iter()
        .map(|meta| meta.as_ref().map(stamp_of))
        .collect()
}

/// The metadata [`file_stamps`] reads, read the same way: whether each is a folder comes with
/// it, at no cost.
pub fn file_metadata<'a>(
    root: &Path,
    paths: impl IntoIterator<Item = &'a str>,
) -> Vec<Option<fs::Metadata>> {
    let paths: Vec<&str> = paths.into_iter().collect();
    // A symbolic link's own stamp, as git's `lstat` and the listing below on Windows: never the
    // file it leads to (a link to `\\host\share\x` reached that host at every refresh).
    let single = |path: &str| fs::symlink_metadata(root.join(path)).ok();
    if !cfg!(windows) {
        return paths.iter().map(|path| single(path)).collect();
    }

    let mut stamps: Vec<Option<fs::Metadata>> = vec![None; paths.len()];
    let mut by_dir: std::collections::HashMap<&str, Vec<usize>> = Default::default();
    for (idx, path) in paths.iter().enumerate() {
        let dir = path.rfind('/').map_or("", |slash| &path[..slash]);
        by_dir.entry(dir).or_default().push(idx);
    }
    for (dir, wanted) in by_dir {
        let mut missing: std::collections::HashMap<&str, usize> = wanted
            .iter()
            .map(|&idx| (paths[idx].rsplit('/').next().unwrap_or(paths[idx]), idx))
            .collect();
        // Listing an entry costs a few percent of looking up one file.
        let budget = wanted.len().saturating_mul(16);
        if wanted.len() > 1
            && let Ok(entries) = fs::read_dir(root.join(dir))
        {
            for (seen, entry) in entries.flatten().enumerate() {
                if missing.is_empty() || seen >= budget {
                    break;
                }
                let name = entry.file_name();
                let Some(idx) = name.to_str().and_then(|name| missing.remove(name)) else {
                    continue;
                };
                stamps[idx] = entry.metadata().ok();
            }
        }
        for (_, idx) in missing {
            stamps[idx] = single(paths[idx]);
        }
    }
    stamps
}

fn hash_tree(dir: &Path, hasher: &mut DefaultHasher) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        if name.to_string_lossy().ends_with(".lock") {
            continue;
        }
        name.hash(hasher);
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            hash_tree(&path, hasher);
        } else {
            // The listing already holds each ref's size and time on Windows; asking for them
            // again opens every loose ref, once per refresh tick.
            match entry.metadata() {
                Ok(meta) => hash_stamp(Some(stamp_of(&meta)), hasher),
                Err(_) => hash_metadata(&path, hasher),
            }
        }
    }
}

/// Reads the branch a working tree has checked out from its `HEAD` file, without running git.
pub fn read_head_branch(root: &Path) -> Option<String> {
    let dirs = resolve_git_dirs(root)?;
    let head = fs::read_to_string(dirs.git_dir.join("HEAD")).ok()?;
    head.trim()
        .strip_prefix("ref: refs/heads/")
        .map(str::to_string)
}

/// Whether the working tree at `root` is certainly before its first commit: its `HEAD` names a
/// branch (`ref: refs/heads/…`) that neither a loose ref nor `packed-refs` has. Read from the
/// files, no git started: a few probes, and `packed-refs` read up to that branch when there is
/// one. `false` whenever it can't be told (a reftable repository, a file that can't be read).
pub fn has_no_commit_yet(root: &Path) -> bool {
    use std::io::BufRead;
    let Some(dirs) = resolve_git_dirs(root) else {
        return false;
    };
    let Ok(head) = probe(|| fs::read_to_string(dirs.git_dir.join("HEAD"))) else {
        return false;
    };
    // Detached, it names a commit.
    let Some(reference) = head
        .trim()
        .strip_prefix("ref:")
        .map(str::trim)
        .filter(|reference| reference.starts_with("refs/heads/"))
    else {
        return false;
    };
    if probe(|| dirs.common_dir.join("reftable").exists())
        || probe(|| fs::symlink_metadata(dirs.common_dir.join(reference))).is_ok()
    {
        return false;
    }
    match probe(|| fs::File::open(dirs.common_dir.join("packed-refs"))) {
        Ok(file) => !std::io::BufReader::new(file).lines().any(|line| {
            line.is_err()
                || line.is_ok_and(|line| {
                    line.split_once(' ')
                        .is_some_and(|(_, name)| name.trim_end() == reference)
                })
        }),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Detects an operation in progress (rebase, merge, cherry-pick, revert) from the marker
/// files Git leaves in the worktree's Git directory.
pub fn detect_operation(root: &Path) -> Option<String> {
    let git_dir = resolve_git_dirs(root)?.git_dir;
    if git_dir.join("rebase-merge").exists() {
        return Some("rebase".to_string());
    }
    if git_dir.join("rebase-apply").exists() {
        if git_dir.join("rebase-apply/rebasing").exists()
            || git_dir.join("rebase-apply/onto").exists()
        {
            return Some("rebase".to_string());
        }
        return Some("am".to_string());
    }
    if git_dir.join("MERGE_HEAD").exists() {
        return Some("merge".to_string());
    }
    if git_dir.join("CHERRY_PICK_HEAD").exists() {
        return Some("cherry-pick".to_string());
    }
    if git_dir.join("REVERT_HEAD").exists() {
        return Some("revert".to_string());
    }
    if let Ok(todo) = fs::read_to_string(git_dir.join("sequencer/todo")) {
        if todo.starts_with("revert") {
            return Some("revert".to_string());
        }
        return Some("cherry-pick".to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_worktree_points_to_its_own_head_and_the_shared_refs() {
        let base = std::env::temp_dir().join(format!(
            "ctrlgit_gitdir_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let common = base.join("main/.git");
        let linked_git_dir = common.join("worktrees/feature");
        let linked_root = base.join("feature");
        fs::create_dir_all(common.join("refs/heads")).expect("create refs");
        fs::create_dir_all(&linked_git_dir).expect("create linked git dir");
        fs::create_dir_all(&linked_root).expect("create linked root");
        fs::write(common.join("HEAD"), "ref: refs/heads/main\n").expect("main HEAD");
        fs::write(linked_git_dir.join("HEAD"), "ref: refs/heads/feature\n").expect("linked HEAD");
        fs::write(linked_git_dir.join("commondir"), "../..\n").expect("commondir");
        fs::write(
            linked_root.join(".git"),
            format!("gitdir: {}\n", linked_git_dir.display()),
        )
        .expect("gitdir file");

        let dirs = resolve_git_dirs(&linked_root).expect("resolve linked worktree");
        assert_eq!(
            dirs.common_dir,
            common.canonicalize().expect("canonical common")
        );
        assert_eq!(read_head_branch(&linked_root).as_deref(), Some("feature"));

        let before = history_fingerprint(&linked_root).expect("fingerprint");
        assert_eq!(history_fingerprint(&linked_root), Some(before));
        fs::write(common.join("refs/heads/feature"), "0123\n").expect("write ref");
        assert_ne!(history_fingerprint(&linked_root), Some(before));

        fs::remove_dir_all(&base).expect("remove temp dirs");
    }
}
