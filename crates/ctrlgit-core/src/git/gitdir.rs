//! Locates a repository's Git directories and fingerprints its history from the filesystem,
//! so the periodic refresh can tell whether refs moved without starting a `git` process.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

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
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else {
        let content = fs::read_to_string(&dot_git).ok()?;
        let target = PathBuf::from(content.trim().strip_prefix("gitdir:")?.trim());
        let target = if target.is_relative() {
            root.join(target)
        } else {
            target
        };
        target.canonicalize().ok()?
    };

    let common_dir = match fs::read_to_string(git_dir.join("commondir")) {
        Ok(content) => {
            let common = PathBuf::from(content.trim());
            let common = if common.is_relative() {
                git_dir.join(common)
            } else {
                common
            };
            common.canonicalize().unwrap_or(common)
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
    for file in ["packed-refs", "logs/refs/stash", "config", "ctrlgit/remote-tags"] {
        file.hash(&mut hasher);
        hash_metadata(&dirs.common_dir.join(file), &mut hasher);
    }
    hash_tree(&dirs.common_dir.join("refs"), &mut hasher);

    Some(hasher.finish())
}

fn hash_metadata(path: &Path, hasher: &mut DefaultHasher) {
    match fs::metadata(path) {
        Ok(meta) => {
            meta.len().hash(hasher);
            meta.modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|age| age.as_nanos())
                .hash(hasher);
        }
        Err(_) => 0u8.hash(hasher),
    }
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
            hash_metadata(&path, hasher);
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

/// Detects an operation in progress (rebase, merge, cherry-pick, revert) from the marker
/// files Git leaves in the worktree's Git directory.
pub fn detect_operation(root: &Path) -> Option<String> {
    let git_dir = resolve_git_dirs(root)?.git_dir;
    if git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists() {
        return Some("rebase".to_string());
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
        assert_eq!(dirs.common_dir, common.canonicalize().expect("canonical common"));
        assert_eq!(read_head_branch(&linked_root).as_deref(), Some("feature"));

        let before = history_fingerprint(&linked_root).expect("fingerprint");
        assert_eq!(history_fingerprint(&linked_root), Some(before));
        fs::write(common.join("refs/heads/feature"), "0123\n").expect("write ref");
        assert_ne!(history_fingerprint(&linked_root), Some(before));

        fs::remove_dir_all(&base).expect("remove temp dirs");
    }
}
