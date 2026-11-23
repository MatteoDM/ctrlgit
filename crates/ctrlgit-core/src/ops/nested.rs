//! Untracked folders that are Git repositories of their own but not submodules (`?? nested/`,
//! [`WorkingState::nested_repositories`]): what the panel of one says about it, and what
//! staging one needs. git never looks inside such a folder: `git status` lists it as one
//! untracked entry, `git add` records only its checked-out commit (an embedded repository,
//! with a warning) and refuses one with no commit, `git clean -fd` keeps it.

use super::*;
use crate::git::inproc_state;
use crate::repo::read_or_git;

/// What the panel of a nested repository says about it, read when its row is selected.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NestedRepository {
    /// The path as listed (`nested/`).
    pub path: String,
    /// The branch it has checked out; `None` when its `HEAD` is detached.
    pub branch: Option<String>,
    /// The commit it has checked out; `None` before its first commit (then `git add` and
    /// `git submodule add` refuse it).
    pub head: Option<String>,
    /// The remote a submodule would record: `origin`, else the first one.
    pub remote: Option<RemoteDetail>,
    /// Its uncommitted changes (files listed by `git status` there, untracked ones included);
    /// `None` when they could not be read.
    pub changes: Option<usize>,
}

impl NestedRepository {
    /// Its remote's URL, as its configuration has it: the fetch URL.
    pub fn remote_url(&self) -> Option<&str> {
        self.remote
            .as_ref()
            .and_then(|remote| remote.fetch_url.as_deref().or(remote.push_url.as_deref()))
    }

    /// The URL a submodule of it would record in `.gitmodules` of the repository at `root`:
    /// its remote's, with a relative path (`../up.git`, relative to the nested repository)
    /// made absolute, since `.gitmodules` reads one relative to this repository's own remote.
    pub fn submodule_url(&self, root: &str) -> Option<String> {
        let url = self.remote_url()?;
        let relative = ["./", "../", ".\\", "..\\"]
            .iter()
            .any(|start| url.starts_with(start));
        if !relative {
            return Some(url.to_string());
        }
        let joined = Path::new(root)
            .join(self.path.trim_end_matches('/'))
            .join(url);
        let absolute = crate::git::discover::canonical_path(&joined).unwrap_or(joined);
        Some(absolute.to_string_lossy().replace('\\', "/"))
    }
}

/// The folder of the nested repository listed as `path`, or why it is not one any more.
fn nested_dir(root: &str, path: &str) -> AppResult<String> {
    let dir = Path::new(root).join(path.trim_end_matches('/'));
    if std::fs::symlink_metadata(dir.join(".git")).is_err() {
        return Err(AppError::Refused(format!(
            "'{path}' is no longer a Git repository"
        )));
    }
    Ok(dir.to_string_lossy().to_string())
}

/// The checked-out commit of the repository at `dir`; `None` before its first commit. In
/// process, else `git rev-parse` there.
fn head_of(dir: &str) -> Option<String> {
    read_or_git(
        dir,
        inproc_state::head_commit,
        &["rev-parse", "--verify", "--quiet", "HEAD"],
    )
    .ok()
    .map(|head| head.trim().to_string())
    .filter(|head| !head.is_empty())
}

/// Reads what the panel of the nested repository listed as `path` says: its branch, commit,
/// remote and how many uncommitted changes it has. In process (git where gix can't), on the
/// caller's thread: run it off the UI thread, once per selection, never per refresh.
pub fn read_nested_repository(root: &str, path: &str) -> AppResult<NestedRepository> {
    let dir = nested_dir(root, path)?;
    let head = head_of(&dir);
    let branch = read_or_git(
        &dir,
        inproc_state::head_branch,
        &["symbolic-ref", "--quiet", "HEAD"],
    )
    .ok()
    .map(|branch| branch.trim().trim_start_matches("refs/heads/").to_string())
    .filter(|branch| !branch.is_empty());
    let remotes = parse_remotes_v(
        &read_or_git(&dir, inproc_state::remote_v_output, &["remote", "-v"]).unwrap_or_default(),
    );
    let remote = remotes
        .iter()
        .find(|remote| remote.name == "origin")
        .or_else(|| remotes.first())
        .cloned();
    let changes = crate::repo::working_status(&dir).ok().map(|status| {
        let working = parse_status(&status);
        let paths: std::collections::HashSet<&str> = working
            .staged
            .iter()
            .chain(&working.unstaged)
            .chain(&working.conflicts)
            .map(|file| file.path.as_str())
            .collect();
        paths.len()
    });
    Ok(NestedRepository {
        path: path.to_string(),
        branch,
        head,
        remote,
        changes,
    })
}

/// The nested repositories (as listed, `nested/`) that `paths` cover: the folder itself, or a
/// folder holding it (`.` for everything). In memory.
pub fn nested_repositories_covered(paths: &[String], repositories: &[String]) -> Vec<String> {
    let covers = |given: &str, repository: &str| {
        let given = given.trim_end_matches('/');
        let repository = repository.trim_end_matches('/');
        given == "."
            || repository
                .strip_prefix(given)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    repositories
        .iter()
        .filter(|repository| paths.iter().any(|given| covers(given, repository)))
        .cloned()
        .collect()
}

/// Of `repositories` (nested ones, as listed), those with no commit checked out, which `git
/// add` refuses ("does not have a commit checked out"), failing the whole command with them.
/// One read of each repository's `HEAD`, in process.
pub fn repositories_without_commit(root: &str, repositories: &[String]) -> Vec<String> {
    repositories
        .iter()
        .filter(|path| {
            nested_dir(root, path)
                .ok()
                .is_some_and(|dir| head_of(&dir).is_none())
        })
        .cloned()
        .collect()
}

/// How staging handles the nested repositories it covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NestedStaging {
    /// Leave them out: the rest is staged, they stay untracked.
    LeaveOut,
    /// Stage each as git does, an embedded repository (its commit only); one with no commit
    /// yet, which git refuses, is left out and named.
    Embed,
}

/// What a Stage covering nested repositories did with them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NestedStaged {
    /// Staged as embedded repositories.
    pub embedded: Vec<String>,
    /// Left out: asked to, or with no commit yet.
    pub left_out: Vec<String>,
    /// Of those left out, the ones with no commit yet.
    pub without_commit: Vec<String>,
}

/// Stages `paths` (`None`: everything, `git add -A`) covering the nested `repositories` as
/// `how` says, leaving `kept` out too (the submodules `ignore = all` hides). The repositories
/// left out go as `:(exclude,literal)` pathspecs, so `git add` neither records nor refuses
/// them: a single nested repository with no commit makes `git add -A` fail for every file.
pub fn stage_with_nested_repositories(
    root: &str,
    paths: Option<&[String]>,
    repositories: &[String],
    how: NestedStaging,
    kept: &[String],
) -> AppResult<NestedStaged> {
    let without_commit = repositories_without_commit(root, repositories);
    let left_out: Vec<String> = match how {
        NestedStaging::LeaveOut => repositories.to_vec(),
        NestedStaging::Embed => without_commit.clone(),
    };
    let embedded: Vec<String> = repositories
        .iter()
        .filter(|path| !left_out.contains(path))
        .cloned()
        .collect();
    let mut kept = kept.to_vec();
    kept.extend(
        left_out
            .iter()
            .map(|path| path.trim_end_matches('/').to_string()),
    );
    let refused = match paths {
        None => stage_all_keeping(root, &kept)?,
        Some(paths) => {
            // A repository given itself is not passed at all: an exclusion of the only path
            // given would match nothing, which git refuses.
            let given: Vec<String> = paths
                .iter()
                .filter(|path| {
                    !left_out
                        .iter()
                        .any(|left| left.trim_end_matches('/') == path.trim_end_matches('/'))
                })
                .cloned()
                .collect();
            if given.is_empty() {
                Vec::new()
            } else {
                stage_files_keeping(root, &given, &kept)?
            }
        }
    };
    // One git refused that the list did not name (a repository with no commit it hides).
    let mut left_out = left_out;
    let mut without_commit = without_commit;
    for path in refused {
        if !left_out.contains(&path) {
            left_out.push(path.clone());
        }
        if !without_commit.contains(&path) {
            without_commit.push(path);
        }
    }
    let embedded: Vec<String> = embedded
        .into_iter()
        .filter(|path| !left_out.contains(path))
        .collect();
    Ok(NestedStaged {
        embedded,
        left_out,
        without_commit,
    })
}
