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
            if let Ok(canonical) = canonical_path(&repo_root) {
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
                            if let Ok(canonical) = canonical_path(&child_path) {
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

/// Canonicalizes a path for display and for handing to other programs.
///
/// On Windows `Path::canonicalize` returns verbatim paths (`\\?\C:\repo`,
/// `\\?\UNC\server\share`). Editors, terminals, file managers and git remote URLs don't
/// understand that form, so the prefix is removed whenever the plain path means the same.
pub fn canonical_path(path: &Path) -> std::io::Result<PathBuf> {
    path.canonicalize().map(simplify_verbatim_path)
}

/// Removes the Windows verbatim prefix from a drive or UNC path when that is lossless; other
/// paths are returned unchanged.
pub fn simplify_verbatim_path(path: PathBuf) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path;
    };
    // Plain paths longer than MAX_PATH stop working in many Windows programs.
    const MAX_PLAIN_LEN: usize = 260;
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        if rest.len() + 2 < MAX_PLAIN_LEN {
            return PathBuf::from(format!(r"\\{rest}"));
        }
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        let is_drive_path = bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'\\';
        if is_drive_path && rest.len() < MAX_PLAIN_LEN {
            return PathBuf::from(rest);
        }
    }
    path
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

#[cfg(test)]
mod tests {
    use super::simplify_verbatim_path;
    use std::path::PathBuf;

    #[test]
    fn verbatim_windows_paths_become_plain_paths() {
        let cases = [
            (r"\\?\C:\Users\me\repo", r"C:\Users\me\repo"),
            (r"\\?\d:\work", r"d:\work"),
            (r"\\?\UNC\server\share\repo", r"\\server\share\repo"),
            (r"C:\already\plain", r"C:\already\plain"),
            ("/home/me/repo", "/home/me/repo"),
            // Not a drive path: the verbatim form is the only correct one.
            (r"\\?\Volume{1234}\repo", r"\\?\Volume{1234}\repo"),
        ];
        for (input, expected) in cases {
            assert_eq!(
                simplify_verbatim_path(PathBuf::from(input)),
                PathBuf::from(expected),
                "{input}"
            );
        }

        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        assert_eq!(simplify_verbatim_path(PathBuf::from(&long)), PathBuf::from(long));
    }
}
