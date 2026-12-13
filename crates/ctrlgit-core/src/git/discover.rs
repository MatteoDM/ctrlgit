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
        if let Some(repo_root) = find_repo_root(&path)
            && let Ok(canonical) = canonical_path(&repo_root)
            && seen_canonical.insert(canonical.clone())
        {
            let name = get_repo_name(&canonical);
            discovered.push(RepoInfo {
                root: canonical.to_string_lossy().to_string(),
                name,
            });
        }

        // Check one level deep inside directory
        if path.is_dir()
            && let Ok(entries) = fs::read_dir(&path)
        {
            for entry in entries.flatten() {
                let child_path = entry.path();
                if child_path.is_dir()
                    && is_git_repo(&child_path)
                    && let Ok(canonical) = canonical_path(&child_path)
                    && seen_canonical.insert(canonical.clone())
                {
                    let name = get_repo_name(&canonical);
                    discovered.push(RepoInfo {
                        root: canonical.to_string_lossy().to_string(),
                        name,
                    });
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

/// Whether `path` is itself a bare repository git would take there: no `.git` of its own, and a
/// Git folder's `HEAD`, `objects` and `refs` (git's `is_git_directory`), outside any `.git` (the
/// Git folder of a working tree, of a linked worktree or of a submodule, which git does not call
/// bare). The git CtrlGit starts there refuses it (`safe.bareRepository=explicit`) and CtrlGit
/// shows a working tree, which it has not: such a folder is said, never opened half-read (screen
/// tests of 2026-12-01, defect 2). A few probes and a read of `HEAD`, no process.
pub fn is_bare_repository(path: &Path) -> bool {
    dot_git_component(path).is_none()
        && crate::git::exec::dot_git_of(path) == crate::git::exec::DotGit::Absent
        && crate::git::exec::git_directory(path) == Some(true)
}

/// The folder holding the first `.git` of `path` (`/repo` for `/repo/.git/refs`), if any. The
/// name is compared as the file system does: in any case on Windows and macOS.
fn dot_git_component(path: &Path) -> Option<PathBuf> {
    let mut above = PathBuf::new();
    for part in path.components() {
        let name = part.as_os_str();
        let is_dot_git = if cfg!(any(windows, target_os = "macos")) {
            name.eq_ignore_ascii_case(".git")
        } else {
            name == ".git"
        };
        if is_dot_git {
            return Some(above);
        }
        above.push(part);
    }
    None
}

/// How long the one git [`find_repo_root`] may start (for a folder in a submodule's Git folder)
/// waits before it is stopped: it runs on the UI thread, in a repository not trusted yet, whose
/// settings may include a FIFO git waits on for good (review 2026-12-01b, A1).
const ROOT_QUERY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// The working tree whose Git folder holds `path`, `top` being the folder of the first `.git` in
/// it (`/repo` for `/repo/.git` or a folder in it): git runs nothing there as in a working tree
/// ("must be run in a work tree"), and a folder in `.git` given at startup opened as a repository
/// of its own, without the trust question its working tree asks (counter-review of the screen
/// tests of 2026-12-01). A folder in a Git folder below that `.git` (a submodule's
/// `.git/modules/<name>`, a linked worktree's `.git/worktrees/<id>`) gives the working tree git
/// finds for it (the submodule's, through its `core.worktree`), asked of git within
/// [`ROOT_QUERY_TIMEOUT`]; else, and when that working tree has no `.git` of its own (which
/// would open with no trust question, review 2026-12-01b, C1), `top`. No process for `.git`
/// itself or a folder of the working tree's own Git folder (review 2026-12-01b, B4).
fn working_tree_of_git_folder(path: &Path, top: &Path) -> Option<PathBuf> {
    if !has_dot_git(top) {
        return None;
    }
    let dot_git = top.join(".git");
    let inner = path
        .ancestors()
        .take_while(|folder| *folder != dot_git)
        .find(|folder| crate::git::exec::git_directory(folder) == Some(true));
    let Some(inner) = inner else {
        return Some(top.to_path_buf());
    };
    // Git 2.45 takes by itself, under `safe.bareRepository=explicit` (set for a folder with no
    // `.git`), the Git folders below `.git/modules/` and `.git/worktrees/`, and refuses any other
    // (`is_implicit_bare_repo`); 2.38–2.44 refuse them all. `--git-dir=.` names those two kinds as
    // the Git folder, which every git takes: what 2.45 does, with any git. With no
    // `core.worktree` git gives the folder itself, which has no `.git` and falls back to `top`,
    // as git's refusal.
    let git_owns = inner
        .strip_prefix(&dot_git)
        .is_ok_and(|below| below.starts_with("modules") || below.starts_with("worktrees"));
    let mut args = vec!["rev-parse", "--show-toplevel"];
    if git_owns {
        args.insert(0, "--git-dir=.");
    }
    let found = crate::git::exec::git_exec_bytes_within(inner, &args, ROOT_QUERY_TIMEOUT)
        .ok()
        .map(|out| PathBuf::from(String::from_utf8_lossy(&out).trim()))
        .filter(|root| !root.as_os_str().is_empty() && has_dot_git(root));
    Some(found.unwrap_or_else(|| top.to_path_buf()))
}

/// The working tree `path` is in: the nearest folder, `path` itself or one above it, that has a
/// `.git` of its own (of any kind: one git skips or that leads nowhere opens with the trust
/// question, never "not a repository"); a folder in a working tree's `.git` gives that working
/// tree ([`working_tree_of_git_folder`]). `None` in no repository.
///
/// Found on disk, one `lstat` per folder up to the root, with no git: `git rev-parse
/// --show-toplevel` ran on the UI thread with no time limit (a FIFO the settings include made it
/// wait for good, review 2026-12-01b, A1), and answered with a folder git takes for the working
/// tree but that has no `.git` of its own (`core.worktree` of the repository above, or a
/// subfolder of one set `core.bare`), which had no trust key and opened with no question (C1).
/// The answer always has a `.git` of its own, so the trust question is asked of the repository
/// whose settings git would read. Unlike git, a `GIT_CEILING_DIRECTORIES` or a file system
/// boundary between `path` and the working tree does not stop the walk: the repository opened is
/// the one above, as asked.
pub fn find_repo_root(path: &Path) -> Option<PathBuf> {
    if let Some(top) = dot_git_component(path) {
        return working_tree_of_git_folder(path, &top);
    }
    // The folders above as git walks them: those of the real path, not of the path as written
    // (`link/sub`, `link` leading into another repository, is in that one). A path that is not
    // there is walked as written.
    let real = canonical_path(path).ok();
    let path = real.as_deref().unwrap_or(path);
    if let Some(top) = dot_git_component(path) {
        return working_tree_of_git_folder(path, &top);
    }
    // A relative path ends with "", whose `.git` is the current folder's.
    path.ancestors()
        .filter(|folder| !folder.as_os_str().is_empty())
        .find(|folder| has_dot_git(folder))
        .map(Path::to_path_buf)
}

/// Whether `path` may be in a repository: it is in a `.git`, or it or a folder above it has a
/// `.git` (of any kind). When not, git there could only answer "not a git repository", and is
/// not asked. One `lstat` per folder up to the root, no process.
pub fn may_be_in_a_repository(path: &Path) -> bool {
    dot_git_component(path).is_some() || path.ancestors().any(has_dot_git)
}

fn has_dot_git(folder: &Path) -> bool {
    fs::symlink_metadata(folder.join(".git")).is_ok()
}

/// The working tree to open for `path`, given at startup or the folder CtrlGit started in: the
/// folder itself when it has a `.git` of its own, whatever it leads to (one that leads nowhere
/// asks the trust question, not "not a repository"); else the repository [`find_repo_root`] finds
/// above it. Always a folder with a `.git` of its own, whose trust key the app looks up: never a
/// folder git takes for a working tree through another repository's settings (review
/// 2026-12-01b, C1). A folder in no repository (the home folder, the `/` a launcher starts in, a
/// folder given to open) gives `None`. No git, but for a folder in a submodule's Git folder.
pub fn repository_to_open(path: &Path) -> Option<PathBuf> {
    // A file given (`ctrlgit repo/README.md`): the folder it is in, where git can start.
    let path = match path.parent() {
        Some(folder) if path.is_file() => folder,
        _ => path,
    };
    find_repo_root(path)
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
    use super::{may_be_in_a_repository, repository_to_open, simplify_verbatim_path};
    use std::path::{Path, PathBuf};

    /// A folder of its own under the temporary directory, removed at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "ctrlgit_discover_{name}_{}_{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create a folder");
            Self(super::canonical_path(&path).expect("canonical"))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn git_commands_in(folder: &Path) -> usize {
        crate::git::exec::get_git_command_log()
            .iter()
            .filter(|entry| Path::new(&entry.repo_path).starts_with(folder))
            .count()
    }

    /// A folder in no repository (the home folder, the `/` a launcher starts in) is not one, and
    /// git is not asked there: it could only fail (first start, 2026-12-01).
    #[test]
    fn a_folder_in_no_repository_is_none_and_runs_no_git() {
        let plain = Folder::new("plain");
        let inner = plain.0.join("a/b");
        std::fs::create_dir_all(&inner).unwrap();
        for folder in [&plain.0, &inner] {
            assert!(!may_be_in_a_repository(folder), "{}", folder.display());
            assert_eq!(repository_to_open(folder), None, "{}", folder.display());
        }
        assert_eq!(
            git_commands_in(&plain.0),
            0,
            "git ran in a folder in no repository"
        );
    }

    /// A folder's own `.git`, whatever it leads to, opens the folder (a `.git` that names nothing
    /// asks the trust question); a subfolder opens the working tree above it.
    #[test]
    fn a_dot_git_opens_its_folder_and_a_subfolder_its_working_tree() {
        let area = Folder::new("dot_git");
        let named_nothing = area.0.join("odd");
        std::fs::create_dir_all(&named_nothing).unwrap();
        std::fs::write(named_nothing.join(".git"), "gitdir: nowhere\n").unwrap();
        assert_eq!(
            repository_to_open(&named_nothing),
            Some(named_nothing.clone())
        );

        let repo = area.0.join("repo");
        std::fs::create_dir_all(repo.join("src/deep")).unwrap();
        let init = std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(&repo)
            .output()
            .expect("git init");
        assert!(
            init.status.success(),
            "{}",
            String::from_utf8_lossy(&init.stderr)
        );
        let found = repository_to_open(&repo.join("src/deep")).expect("the working tree");
        assert_eq!(super::canonical_path(&found).unwrap(), repo);
        // A file of it opens it too, not the file as a repository.
        std::fs::write(repo.join("src/deep/a.txt"), "a\n").unwrap();
        let found = repository_to_open(&repo.join("src/deep/a.txt")).expect("the working tree");
        assert_eq!(super::canonical_path(&found).unwrap(), repo);
        assert!(may_be_in_a_repository(&repo.join(".git/refs")));
    }

    /// The folders above are those of the real path, as git walks them: a link to a folder of a
    /// repository is in that repository, not in the folder the link sits in.
    #[cfg(unix)]
    #[test]
    fn a_link_into_a_repository_is_walked_from_where_it_leads() {
        let area = Folder::new("link");
        let repo = area.0.join("repo");
        std::fs::create_dir_all(repo.join("src/deep")).unwrap();
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        let elsewhere = area.0.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::os::unix::fs::symlink(repo.join("src"), elsewhere.join("link")).unwrap();
        assert_eq!(
            super::find_repo_root(&elsewhere.join("link/deep")),
            Some(repo.clone())
        );
        assert_eq!(super::find_repo_root(&elsewhere), None);
        assert_eq!(git_commands_in(&area.0), 0);
    }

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
        assert_eq!(
            simplify_verbatim_path(PathBuf::from(&long)),
            PathBuf::from(long)
        );
    }
}
