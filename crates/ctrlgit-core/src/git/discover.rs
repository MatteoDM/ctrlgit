use crate::git::exec::git_exec;
use crate::types::RepoInfo;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Discovers git repositories within the provided paths:
/// Checks each directory itself and its immediate child directories (one level deep).
pub fn discover_repos(paths: Vec<String>) -> Vec<RepoInfo> {
    let mut discovered = Vec::new();
    let mut seen_canonical: HashSet<PathBuf> = HashSet::new();

    for path_str in paths {
        let path = PathBuf::from(&path_str);
        if !path.exists() {
            continue;
        }

        // Check if path itself is a git repository
        if let Some(repo_root) = find_repo_root(&path) {
            if let Ok(canonical) = repo_root.canonicalize() {
                if seen_canonical.insert(canonical.clone()) {
                    let name = get_repo_name(&canonical);
                    discovered.push(RepoInfo {
                        root: canonical.to_string_lossy().to_string(),
                        name,
                    });
                }
            }
        }

        // Check one level deep inside directory
        if path.is_dir() {
            if let Ok(entries) = fs::read_dir(&path) {
                for entry in entries.flatten() {
                    let child_path = entry.path();
                    if child_path.is_dir() {
                        if is_git_repo(&child_path) {
                            if let Ok(canonical) = child_path.canonicalize() {
                                if seen_canonical.insert(canonical.clone()) {
                                    let name = get_repo_name(&canonical);
                                    discovered.push(RepoInfo {
                                        root: canonical.to_string_lossy().to_string(),
                                        name,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    discovered
}

/// Checks whether a directory is a git repository (contains .git folder or file).
pub fn is_git_repo(path: &Path) -> bool {
    let git_dir = path.join(".git");
    git_dir.exists()
}

/// Attempts to find the git repository top-level for a given path.
pub fn find_repo_root(path: &Path) -> Option<PathBuf> {
    if is_git_repo(path) {
        return Some(path.to_path_buf());
    }
    // Alternatively run git rev-parse --show-toplevel
    if let Ok(output) = git_exec(path, &["rev-parse", "--show-toplevel"]) {
        let trimmed = output.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    None
}

/// Derives a display name for the repository from its folder name.
fn get_repo_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo")
        .to_string()
}
