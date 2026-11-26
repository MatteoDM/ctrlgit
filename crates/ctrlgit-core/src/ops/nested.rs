//! Untracked folders that are Git repositories of their own but not submodules (`?? nested/`,
//! [`WorkingState::nested_repositories`]): what the panel of one says about it, and what
//! staging one needs. git never looks inside such a folder: `git status` lists it as one
//! untracked entry, `git add` records only its checked-out commit (an embedded repository,
//! with a warning) and refuses one with no commit, `git clean -fd` keeps it.

use super::*;
use crate::git::inproc_state;
use crate::repo::read_or_git;
use crate::trust::RepoCommand;

/// What is known of which repositories may run the commands of their own settings, for the
/// reads of nested repositories: a nested repository is a repository of its own, which the trust
/// check of the one opened never looked at (code review 2026-11-25, C1). Its status (`git
/// status`, or the same read in process) runs its filters, its `core.fsmonitor` and its
/// `post-index-change` hook, so it is read only once it is trusted or found to run none.
///
/// Only what a status read runs counts ([`runs_on_status`]): filters, `core.fsmonitor`, the
/// `post-index-change` hook; not the other hooks, which a read never runs.
///
/// The answers found are kept by its own Git directory ([`NestedTrust::check_key`]), not by the
/// repository's shared one: a folder whose `.git` names a linked worktree of another repository
/// (the one opened, say) has settings of its own there (`config.worktree`) that an answer about
/// that repository never looked at.
#[derive(Debug, Clone, Default)]
pub struct NestedTrust {
    /// The repositories the user trusted (by [`crate::trust::trust_key`],
    /// `ctrlgit.security.trustedRepositories`): a nested one that is their main working tree may
    /// run its commands, as when it is opened.
    pub trusted: Vec<String>,
    /// The nested repositories (by [`NestedTrust::check_key`]) found this session to run none.
    pub checked: std::collections::HashSet<String>,
    /// By [`NestedTrust::check_key`], the commands already found in nested repositories that
    /// run some: not looked for again.
    pub found: std::collections::HashMap<String, Vec<RepoCommand>>,
}

impl NestedTrust {
    /// The name the answer about the repository at `dir` is kept under: its own Git directory,
    /// canonical ([`crate::trust::check_key`]). `None` when `dir` is not a working tree.
    pub fn check_key(dir: &str) -> Option<String> {
        crate::trust::check_key(dir)
    }

    /// The commands the repository at `dir` would run that are not allowed, with the
    /// [`NestedTrust::check_key`] to keep the answer under (`None` when it is trusted, nothing to
    /// keep; or when it has none: then its commands are not read and it counts as running some). Empty when it may run them, or runs none. At most one `git
    /// config --list` (and one per submodule of it, as [`crate::trust::commands_run_by`]), none
    /// when known already.
    pub fn commands_of(&self, dir: &str) -> (Option<String>, Vec<RepoCommand>) {
        let not_read = || {
            vec![RepoCommand {
                source: "settings".to_string(),
                command: "(could not be read)".to_string(),
            }]
        };
        let Some(key) = Self::check_key(dir) else {
            return (None, not_read());
        };
        // Trusted by the user, as when it is opened: a linked worktree with settings of its own
        // has a key of its own ([`crate::trust::trust_key`]).
        let trusted = crate::trust::trust_key(dir)
            .is_some_and(|trust| crate::trust::is_trusted(&self.trusted, &trust));
        if trusted {
            // Nothing found to keep: a trust forgotten later asks again.
            return (None, Vec::new());
        }
        if self.checked.contains(&key) {
            return (Some(key), Vec::new());
        }
        let commands = match self.found.get(&key) {
            Some(found) => found.clone(),
            None => crate::trust::commands_run_by(dir)
                .into_iter()
                .filter(|command| runs_on_status(Path::new(dir), command))
                .collect(),
        };
        (Some(key), commands)
    }
}

/// Whether `command`, found by [`crate::trust::commands_run_by`] in the repository at `dir`,
/// runs when that repository's status is read: by its panel, or by a `git status` of the
/// repository holding it once it is staged or a submodule. A filter (`git status` cleans a file
/// whose stat changed to compare it), `core.fsmonitor`, the `post-index-change` hook (`git
/// status` refreshes the index), an LFS extension's `clean` and `smudge` (Git LFS runs them in
/// its filter), and settings that could not be read count; the other hooks
/// and settings, which only an action of the user's runs there (a commit, a push), do not, so a
/// repository with hooks of its own (`core.hooksPath`, as husky sets) is read as before. A
/// hooks folder of its own counts only when it has a `post-index-change`.
fn runs_on_status(dir: &Path, command: &RepoCommand) -> bool {
    // A submodule of it: `submodule <path>: <source>`. The path may hold `: ` too: each place
    // it could end is tried, and any reading that runs counts.
    let mut readings = vec![(dir.to_path_buf(), command.source.as_str())];
    if let Some(rest) = command.source.strip_prefix("submodule ") {
        readings.extend(
            rest.match_indices(": ")
                .map(|(at, _)| (dir.join(&rest[..at]), &rest[at + 2..])),
        );
    }
    readings
        .into_iter()
        .any(|(base, source)| source_runs_on_status(&base, source, &command.command))
}

/// [`runs_on_status`] for one reading of a source: `source` set in the repository at `base`,
/// running `command`.
fn source_runs_on_status(base: &Path, source: &str, command: &str) -> bool {
    let source = source.to_ascii_lowercase();
    // Git for Windows runs `<hook>.exe` too.
    let hook = source
        .strip_prefix("hook ")
        .map(|name| name.strip_suffix(".exe").unwrap_or(name));
    if hook == Some("post-index-change") {
        return true;
    }
    // A hook set in the settings (`hook.<name>.command`, or a command of the user's that its
    // `hook.<name>.event` sets off): its event is not looked at, any counts (one for
    // `post-index-change` runs on `git status`).
    if source.starts_with("hook.") && (source.ends_with(".command") || source.ends_with(".event")) {
        return true;
    }
    match source.as_str() {
        // Not read: not safe.
        "settings" | "submodule" => true,
        "core.fsmonitor" => true,
        "core.hookspath" => {
            let hooks = crate::ssh::expand_home(command.trim());
            let hooks = if hooks.is_relative() {
                base.join(hooks)
            } else {
                hooks
            };
            ["post-index-change", "post-index-change.exe"]
                .iter()
                .any(|name| hooks.join(name).exists())
        }
        _ => {
            let ends = |names: &[&str]| names.iter().any(|name| source.ends_with(name));
            // A filter cleans a file whose stat changed; Git LFS runs an extension's
            // `clean` inside its own.
            (source.starts_with("filter.") && ends(&[".clean", ".smudge", ".process"]))
                || (source.starts_with("lfs.extension.") && ends(&[".clean", ".smudge"]))
        }
    }
}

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
    /// `None` when they could not be read, or were not read because of `commands`.
    pub changes: Option<usize>,
    /// The name the answer about its commands is kept under ([`NestedTrust::check_key`]);
    /// `None` when there is none to keep (it is trusted, or its Git directory was not found).
    pub check_key: Option<String>,
    /// The commands its own settings would have git run while it is read
    /// ([`crate::trust::commands_run_by`]), when it is not trusted: then its status, which would
    /// run them, is not read (`changes` is `None`). Empty when it is trusted or runs none.
    pub commands: Vec<RepoCommand>,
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
///
/// Its changes are read only when `trust` lets its commands run, or it has none
/// ([`NestedTrust::commands_of`]): otherwise [`NestedRepository::commands`] names them, and only
/// what runs nothing is read (its `HEAD`, branch and remotes).
pub fn read_nested_repository(
    root: &str,
    path: &str,
    trust: &NestedTrust,
) -> AppResult<NestedRepository> {
    let dir = nested_dir(root, path)?;
    let (check_key, commands) = trust.commands_of(&dir);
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
    let status = if commands.is_empty() {
        crate::repo::working_status(&dir).ok()
    } else {
        None
    };
    let changes = status.map(|status| {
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
        check_key,
        commands,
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
    /// Of those left out, the ones whose own settings run commands and that are not trusted:
    /// once staged, the status of this repository looks inside them and runs those commands.
    pub untrusted: Vec<String>,
}

/// Stages `paths` (`None`: everything, `git add -A`) covering the nested `repositories` as
/// `how` says, leaving `kept` out too (the submodules `ignore = all` hides). The repositories
/// left out go as `:(exclude,literal)` pathspecs, so `git add` neither records nor refuses
/// them: a single nested repository with no commit makes `git add -A` fail for every file.
///
/// One whose own settings run commands that `trust` does not allow is never embedded: once it
/// is in the index, every status of this repository looks inside it (`git status` runs one
/// there), running them (code review 2026-11-25, C1). It is left out and named in
/// [`NestedStaged::untrusted`].
pub fn stage_with_nested_repositories(
    root: &str,
    paths: Option<&[String]>,
    repositories: &[String],
    how: NestedStaging,
    kept: &[String],
    trust: &NestedTrust,
) -> AppResult<NestedStaged> {
    let without_commit = repositories_without_commit(root, repositories);
    let untrusted: Vec<String> = match how {
        NestedStaging::LeaveOut => Vec::new(),
        NestedStaging::Embed => repositories
            .iter()
            .filter(|path| !without_commit.contains(path))
            .filter(|path| {
                nested_dir(root, path)
                    .ok()
                    .is_some_and(|dir| !trust.commands_of(&dir).1.is_empty())
            })
            .cloned()
            .collect(),
    };
    let left_out: Vec<String> = match how {
        NestedStaging::LeaveOut => repositories.to_vec(),
        NestedStaging::Embed => without_commit.iter().chain(&untrusted).cloned().collect(),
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
        untrusted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(source: &str, command: &str) -> RepoCommand {
        RepoCommand {
            source: source.to_string(),
            command: command.to_string(),
        }
    }

    /// What a status read runs counts, in the repository and in its submodules (code review
    /// 2026-11-25, C1, as Matteo chose); hooks that only an action runs do not.
    #[test]
    fn only_what_a_status_read_runs_counts() {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_runs_on_status_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("husky")).unwrap();
        std::fs::create_dir_all(dir.join("lib/hooks")).unwrap();
        std::fs::write(dir.join("husky/pre-commit"), "").unwrap();
        std::fs::write(dir.join("lib/hooks/post-index-change.exe"), "").unwrap();
        for (source, run, runs) in [
            ("filter.evil.clean", "x", true),
            ("filter.Evil.Process", "x", true),
            ("filter.evil.smudge", "x", true),
            ("core.fsmonitor", "x", true),
            ("hook post-index-change", "x", true),
            ("hook post-index-change.exe", "x", true),
            ("lfs.extension.evil.clean", "x", true),
            ("lfs.extension.evil.smudge", "x", true),
            ("hook.evil.command", "x", true),
            ("submodule lib: hook.evil.command", "x", true),
            ("hook.Lint.event", "the user's command", true),
            ("submodule lib: hook.lint.event", "x", true),
            ("settings", "(could not be read)", true),
            ("submodule", "lib (its settings could not be read)", true),
            ("submodule lib: filter.evil.clean", "x", true),
            ("submodule s: x: filter.evil.clean", "x", true),
            ("submodule lib: core.hookspath", "hooks", true),
            ("hook pre-commit", "x", false),
            ("hook pre-push.exe", "x", false),
            ("core.hookspath", "husky", false),
            ("core.sshcommand", "x", false),
            ("diff.evil.textconv", "x", false),
            ("lfs.customtransfer.evil.path", "x", false),
            ("submodule lib: hook pre-commit", "x", false),
        ] {
            assert_eq!(
                runs_on_status(&dir, &command(source, run)),
                runs,
                "{source} = {run}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
