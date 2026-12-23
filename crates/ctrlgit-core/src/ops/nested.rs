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
    /// keep; or when it has none: then its commands are not read and it counts as running some).
    /// Empty when it may run them, or runs none. At most one `git config --list` (and one per
    /// submodule of it, as [`crate::trust::commands_run_by`]), none when known already.
    pub fn commands_of(&self, dir: &str) -> (Option<String>, Vec<RepoCommand>) {
        let not_read = || {
            vec![RepoCommand {
                source: "settings".to_string(),
                command: "(could not be read)".to_string(),
                kind: crate::trust::CommandKind::Runs,
            }]
        };
        // Trusted by the user, as when it is opened: a linked worktree with settings of its own
        // has a key of its own ([`crate::trust::trust_key`]).
        let trusted = crate::trust::trust_key(dir)
            .is_some_and(|trust| crate::trust::is_trusted(&self.trusted, &trust));
        if trusted {
            // Nothing found to keep: a trust forgotten later asks again.
            return (None, Vec::new());
        }
        let Some(key) = Self::check_key(dir) else {
            return (None, not_read());
        };
        if self.checked.contains(&key) {
            return (Some(key), Vec::new());
        }
        let commands = match self.found.get(&key) {
            Some(found) => found.clone(),
            None => crate::trust::commands_run_in(dir)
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
    // `hook.<name>.event` sets off, or that `hook.<name>.enabled` / `hook.<event>.enabled` turns
    // on again): its event is not looked at, any counts (one for `post-index-change` runs on
    // `git status`).
    if source.starts_with("hook.")
        && [".command", ".event", ".enabled"]
            .iter()
            .any(|field| source.ends_with(field))
    {
        return true;
    }
    match source.as_str() {
        // Not read: not safe (`hooks`: a `commondir` not read, so the hooks folder unknown).
        "settings" | "submodule" | "hooks" => true,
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
    // A nested repository's folder may hold a repository git cannot use (a broken `.git`), with
    // a bare repository's files in it or above it: git refuses those there.
    crate::git::exec::refusing_bare_repositories(|| {
        read_or_git(
            dir,
            inproc_state::head_commit,
            &["rev-parse", "--verify", "--quiet", "HEAD"],
        )
    })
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
    // Its folder may hold a repository git cannot use ([`head_of`]): every read there refuses a
    // bare repository git would find by looking.
    crate::git::exec::refusing_bare_repositories(|| read_nested_in(&dir, path, trust))
}

/// [`read_nested_repository`] of the repository in the folder `dir`, listed as `path`.
fn read_nested_in(dir: &str, path: &str, trust: &NestedTrust) -> AppResult<NestedRepository> {
    let (check_key, commands) = trust.commands_of(dir);
    let head = head_of(dir);
    let branch = read_or_git(
        dir,
        inproc_state::head_branch,
        &["symbolic-ref", "--quiet", "HEAD"],
    )
    .ok()
    .map(|branch| branch.trim().trim_start_matches("refs/heads/").to_string())
    .filter(|branch| !branch.is_empty());
    let remotes = parse_remotes_v(
        &read_or_git(dir, inproc_state::remote_v_output, &["remote", "-v"]).unwrap_or_default(),
    );
    let remote = remotes
        .iter()
        .find(|remote| remote.name == "origin")
        .or_else(|| remotes.first())
        .cloned();
    let status = if commands.is_empty() {
        crate::repo::working_status(dir).ok()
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
    for path in &embedded {
        crate::trust_nested::staged_by_the_user(Path::new(root), path);
    }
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

/// The embedded repositories a discard of `under` (the paths given, or `.`) left, read once the
/// discard's git commands ran: gitlinks no `.gitmodules` declares (`git add <folder>`, *Stage as
/// Embedded Repository*) still at another commit than the one the index records. git manages
/// no such repository: `git restore` and `git checkout --` leave it and exit 0, and `git
/// submodule update` refuses it. Nothing moves inside them, as in git and the other GUIs.
///
/// With in-process reads, one pass over the index finds the gitlinks under `under`, and without
/// one no git starts; otherwise, or with one, a single `git diff --raw` (of `.` when the paths
/// would take more than one command line), then `.gitmodules` only when it lists a gitlink. A
/// read that fails is logged and names nothing: the discard itself went.
pub(crate) fn embedded_left(root: &str, under: &[String]) -> EmbeddedLeft {
    let left = embedded_left_by_diff(root, under).unwrap_or_else(|e| {
        log::warn!("could not read the embedded repositories a discard left: {e}");
        Vec::new()
    });
    EmbeddedLeft { left }
}

/// What [`embedded_left`] found.
pub(crate) struct EmbeddedLeft {
    /// Path and recorded commit of each.
    left: Vec<(String, String)>,
}

impl EmbeddedLeft {
    /// Whether `path` (as the list writes it) is one of them.
    pub(crate) fn contains(&self, path: &str) -> bool {
        let path = path.trim_end_matches('/');
        self.left.iter().any(|(left, _)| left == path)
    }
}

/// Adds what [`embedded_left`] found to the discard's result: `previous` is the discard's
/// outcome so far, from `put_back_discarded_submodules_in` given the count of the other paths, so
/// its `Refused` means nothing else was discarded; `anything_else` says whether the discard
/// changed anything besides them (an embedded repository given counts as nothing). `Refused`
/// ("Nothing was discarded") when it did not, else `PartlyDone`, "(in the Trash)" only when the
/// bin took something (`binned`).
pub(crate) fn say_embedded_left(
    found: EmbeddedLeft,
    anything_else: bool,
    previous: AppResult<()>,
    binned: bool,
) -> AppResult<()> {
    let EmbeddedLeft { left, .. } = found;
    if left.is_empty() {
        return previous;
    }
    let short = |id: &str| id.chars().take(7).collect::<String>();
    let sentence = match left.as_slice() {
        [(path, recorded)] => format!(
            "'{path}' is an embedded repository (a folder recorded at a commit, with no \
             .gitmodules entry) at another commit than the {} this repository records, which a \
             discard does not move (git leaves it as it is): to put it back, check out {} in it",
            short(recorded),
            short(recorded)
        ),
        _ => format!(
            "{} are embedded repositories (folders recorded at a commit, with no .gitmodules \
             entry) at other commits than the ones this repository records, which a discard \
             does not move (git leaves them as they are): to put them back, check out in each \
             the commit recorded ({})",
            join_names(
                &left
                    .iter()
                    .map(|(path, _)| format!("'{path}'"))
                    .collect::<Vec<_>>()
            ),
            left.iter()
                .map(|(path, recorded)| format!("'{path}' {}", short(recorded)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    Err(match previous {
        Err(AppError::Refused(text)) => AppError::Refused(format!("{text} {sentence}.")),
        Err(AppError::PartlyDone(text)) => AppError::PartlyDone(format!("{text} {sentence}.")),
        Err(other) => other,
        Ok(()) if anything_else => AppError::PartlyDone(format!(
            "Discarded the other changes{}, but {sentence}.",
            super::working_tree_guard::in_the_bin(binned)
        )),
        Ok(()) => AppError::Refused(format!("Nothing was discarded: {sentence}.")),
    })
}

/// `'a'`, `'a' and 'b'`, `'a', 'b' and 'c'`.
fn join_names(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn embedded_left_by_diff(root: &str, under: &[String]) -> AppResult<Vec<(String, String)>> {
    if under.is_empty() {
        return Ok(Vec::new());
    }
    let covers = |given: &str, path: &str| {
        let given = given.trim_end_matches('/');
        given == "."
            || given.is_empty()
            || path
                .strip_prefix(given)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    // The paths `git diff` is asked about: the gitlinks under them read in process, else the
    // paths given (`.` when they would take more than one command).
    let asked: Vec<String> =
        match crate::git::inproc::enabled().then(|| inproc_state::index_gitlinks_with_ids(root)) {
            Some(Ok(all)) => all
                .into_iter()
                .map(|(path, _)| path)
                .filter(|path| under.iter().any(|given| covers(given, path)))
                .collect(),
            _ if command_line_batches(under).len() > 1 => vec![".".to_string()],
            _ => under.to_vec(),
        };
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    let mut moved: Vec<(String, String)> = Vec::new();
    for batch in command_line_batches(&asked) {
        let mut args = vec![
            "diff",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-renames",
            "--ignore-submodules=dirty",
            "--",
        ];
        let pathspecs = literal_pathspecs(batch);
        args.extend(pathspecs.iter().map(String::as_str));
        let output = git_exec(root, &args)?;
        // `:<old mode> <new mode> <old id> <new id> <status>\0<path>\0`
        let mut fields = output.split('\0');
        while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
            let mut parts = meta.trim_start_matches(':').split(' ');
            let (Some(old_mode), Some(new_mode), Some(recorded)) =
                (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if old_mode == "160000"
                && new_mode == "160000"
                && under.iter().any(|given| covers(given, path))
            {
                moved.push((path.to_string(), recorded.to_string()));
            }
        }
    }
    if moved.is_empty() {
        return Ok(moved);
    }
    // The submodules `.gitmodules` declares are the discard's to put back
    // (`put_back_discarded_submodules_in`, which reads them the same way); a `.gitmodules` that
    // cannot be read names no gitlink, rather than a submodule as an embedded repository.
    let declared: std::collections::HashSet<String> =
        match crate::git::parse::gitmodules_listing(root, false) {
            Some(listing) => crate::git::parse::config_z_entries(&listing)
                .filter(|(key, _)| {
                    key.strip_prefix("submodule.")
                        .and_then(|rest| rest.rsplit_once('.'))
                        .is_some_and(|(_, property)| property == "path")
                })
                .map(|(_, path)| path.to_string())
                .collect(),
            None if Path::new(root).join(".gitmodules").exists() => return Ok(Vec::new()),
            None => Default::default(),
        };
    moved.retain(|(path, _)| !declared.contains(path));
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(source: &str, command: &str) -> RepoCommand {
        RepoCommand {
            source: source.to_string(),
            command: command.to_string(),
            kind: crate::trust::CommandKind::Runs,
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
            ("hook.lint.enabled", "the user's command", true),
            ("hook.post-index-change.enabled", "the user's command", true),
            ("submodule lib: hook.Lint.enabled", "x", true),
            ("hooks", "(could not be read)", true),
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
