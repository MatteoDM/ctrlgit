//! What makes git fast on a very large repository, as Scalar sets it up: a commit-graph
//! (`git log` and the graph walk it instead of opening every commit), background maintenance
//! (`git maintenance`, which keeps it and the packs up to date) and the untracked cache
//! (`git status` remembers which folders hold untracked files). [`repo_health`] says what a
//! repository has, off the UI thread, and [`SpeedupAction`] turns each one on.
//!
//! The file system monitor (`core.fsmonitor`) is read and can be turned on or off by hand, but
//! is never proposed: CtrlGit's git never uses it (`git::exec::ignore_fsmonitor`), and a
//! change its daemon misses is invisible to the git run outside CtrlGit (review 2026-11-20,
//! section 6.1). [`config_origins`] says where it is set.
//!
//! The user's configuration wins: a key the user set, to any value, is never proposed again
//! (`core.untrackedCache=false` is a choice, not something missing), and CtrlGit never changes
//! a `core.fsmonitor` by itself.

use super::*;
use std::sync::atomic::AtomicU64;

/// What a repository has of the speed-ups for large repositories, and its shape (sparse,
/// shallow, partial), read once when it opens ([`repo_health`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepoHealth {
    /// The working tree this was read for.
    pub root: String,
    /// Entries of the index (its header): how many files the working tree tracks.
    pub index_entries: u64,
    /// Bytes of the repository's packs: how much history it holds.
    pub packed_bytes: u64,
    /// A commit-graph is written (`objects/info/commit-graph` or `commit-graphs/`).
    pub commit_graph: bool,
    /// `core.commitGraph`, as configured (`None`: not set, git's default is on).
    pub commit_graph_config: Option<String>,
    /// The repository is in `maintenance.repo`: `git maintenance` runs on it.
    pub maintenance: bool,
    /// `core.fsmonitor`, as configured.
    pub fsmonitor: Option<String>,
    /// `core.untrackedCache`, as configured.
    pub untracked_cache: Option<String>,
    /// `feature.manyFiles` is on: it turns on the untracked cache by itself.
    pub many_files: bool,
    /// `core.sparseCheckout`: only some folders are in the working tree.
    pub sparse: bool,
    /// A shallow clone: the history stops at some commits (`shallow` file).
    pub shallow: bool,
    /// A partial clone: a remote is a promisor (`remote.<name>.promisor`).
    pub partial: bool,
    /// The version of the git that runs (`git --version`), when known.
    pub git_version: Option<(u32, u32, u32)>,
}

/// A speed-up [`RepoHealth::suggestions`] proposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Speedup {
    CommitGraph,
    Maintenance,
    UntrackedCache,
}

impl Speedup {
    /// What it is, in a few words, with what git calls it.
    pub fn label(self) -> &'static str {
        match self {
            Speedup::CommitGraph => "a commit-graph",
            Speedup::Maintenance => "background maintenance (git maintenance)",
            Speedup::UntrackedCache => "the untracked cache (core.untrackedCache)",
        }
    }
}

/// The git that has `git maintenance start`: 2.30.
pub const MAINTENANCE_GIT: (u32, u32) = (2, 30);

/// From how many index entries a repository counts as large.
static LARGE_INDEX_ENTRIES: AtomicU64 = AtomicU64::new(10_000);
/// From how many bytes of packs a repository counts as large (100 MiB).
static LARGE_PACKED_BYTES: AtomicU64 = AtomicU64::new(100 * 1024 * 1024);

/// What [`builtin_fsmonitor`] answers in tests instead of asking git: 0 ask git, 1 it has the
/// daemon, 2 it doesn't.
static PRETEND_BUILTIN_FSMONITOR: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Pretends the git that runs has (or lacks) the builtin file system monitor: for tests, which
/// run with gits of both kinds.
#[doc(hidden)]
pub fn pretend_builtin_fsmonitor(has: bool) {
    PRETEND_BUILTIN_FSMONITOR.store(if has { 1 } else { 2 }, Ordering::Relaxed);
}

/// Why `core.fsmonitor=true` can't be turned on when [`builtin_fsmonitor`] says no.
pub const NO_BUILTIN_FSMONITOR: &str = "the Git CtrlGit runs has no builtin file system monitor (git version --build-options does not list fsmonitor--daemon)";

/// Whether `git version --build-options` says git was built with its file system monitor
/// daemon (`feature: fsmonitor--daemon`, since Git 2.36 where git has a backend for the system):
/// then `core.fsmonitor=true` starts it. A git without it reads `true` as nothing to run (2.36
/// and later) or as the name of a hook (older).
pub fn lists_builtin_fsmonitor(build_options: &str) -> bool {
    build_options
        .lines()
        .any(|line| line.trim() == "feature: fsmonitor--daemon")
}

/// Whether the git CtrlGit runs (the one chosen in Settings too) has the builtin file system
/// monitor daemon: one `git version --build-options`. Asked on a thread when a page that offers
/// to turn it on opens, never per frame nor when a repository opens; the git, not the platform,
/// decides (git 2.56 has it on Linux too).
pub fn builtin_fsmonitor(root: &str) -> AppResult<bool> {
    match PRETEND_BUILTIN_FSMONITOR.load(Ordering::Relaxed) {
        1 => return Ok(true),
        2 => return Ok(false),
        _ => {}
    }
    let output = git_exec(root, &["version", "--build-options"])?;
    Ok(lists_builtin_fsmonitor(&output))
}

/// Changes what counts as a large repository: for tests, which can't build one.
#[doc(hidden)]
pub fn set_large_repository_thresholds(index_entries: u64, packed_bytes: u64) {
    LARGE_INDEX_ENTRIES.store(index_entries, Ordering::Relaxed);
    LARGE_PACKED_BYTES.store(packed_bytes, Ordering::Relaxed);
}

impl RepoHealth {
    /// Many files or a long history: where the speed-ups are worth proposing.
    pub fn is_large(&self) -> bool {
        self.index_entries >= LARGE_INDEX_ENTRIES.load(Ordering::Relaxed)
            || self.packed_bytes >= LARGE_PACKED_BYTES.load(Ordering::Relaxed)
    }

    fn git_at_least(&self, version: (u32, u32)) -> bool {
        self.git_version
            .is_some_and(|(major, minor, _)| (major, minor) >= version)
    }

    /// Why `git maintenance start` can't run here, or `None` when it can.
    pub fn maintenance_unavailable(&self) -> Option<&'static str> {
        (!self.git_at_least(MAINTENANCE_GIT))
            .then_some("Background maintenance needs Git 2.30 or later")
    }

    /// `core.fsmonitor` is on (any value but false: a hook such as Watchman counts too).
    pub fn fsmonitor_on(&self) -> bool {
        self.fsmonitor
            .as_deref()
            .is_some_and(|value| !is_false(value))
    }

    /// The untracked cache is on, by `core.untrackedCache` or `feature.manyFiles`.
    pub fn untracked_cache_on(&self) -> bool {
        match self.untracked_cache.as_deref() {
            Some(value) => !is_false(value) && !value.eq_ignore_ascii_case("keep"),
            None => self.many_files,
        }
    }

    /// What is worth turning on, for a large repository only: what it lacks and the user did
    /// not set otherwise, and git here can do. Never the file system monitor (module docs).
    pub fn suggestions(&self) -> Vec<Speedup> {
        if !self.is_large() {
            return Vec::new();
        }
        let mut found = Vec::new();
        // git writes no commit-graph in a shallow clone (it exits 0 and writes nothing).
        if !self.commit_graph && self.commit_graph_config.is_none() && !self.shallow {
            found.push(Speedup::CommitGraph);
        }
        if !self.maintenance && self.maintenance_unavailable().is_none() {
            found.push(Speedup::Maintenance);
        }
        if self.untracked_cache.is_none() && !self.many_files {
            found.push(Speedup::UntrackedCache);
        }
        found
    }
}

/// A boolean git reads as false.
fn is_false(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "false" | "no" | "off" | "0" | ""
    )
}

/// A path as git writes it in `maintenance.repo`, to compare: `/` for `\`, no trailing `/`,
/// without Windows' `\\?\`, and in lowercase where file names don't tell case apart.
fn comparable_path(path: &str) -> String {
    let path = path.trim().replace('\\', "/");
    let path = path.strip_prefix("//?/").unwrap_or(&path);
    let path = path.trim_end_matches('/');
    if cfg!(any(windows, target_os = "macos")) {
        path.to_lowercase()
    } else {
        path.to_string()
    }
}

/// Entries in the index, from its header (`DIRC`, version, count), without reading the rest.
fn index_entries(git_dir: &Path) -> u64 {
    use std::io::Read;
    let mut header = [0u8; 12];
    let read = std::fs::File::open(git_dir.join("index"))
        .and_then(|mut file| file.read_exact(&mut header));
    if read.is_err() || &header[..4] != b"DIRC" {
        return 0;
    }
    u64::from(u32::from_be_bytes([
        header[8], header[9], header[10], header[11],
    ]))
}

/// Bytes of the packs in `objects/pack`, from one listing of the folder.
fn packed_bytes(common_dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(common_dir.join("objects").join("pack")) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".pack"))
        .filter_map(|entry| entry.metadata().ok())
        .map(|metadata| metadata.len())
        .sum()
}

/// Reads what the repository at `root` has of the speed-ups and its shape: one `git config`
/// and a few looks in its git directory (the index's header, one listing of the packs, the
/// commit-graph, the `shallow` file). `git_version` is the git that runs, which the app knows
/// already. It runs on a thread: never on the UI thread. The configuration is read in process
/// when the in-process reads are on (no `git` process when a repository opens), else by git.
pub fn repo_health(root: &str, git_version: Option<(u32, u32, u32)>) -> AppResult<RepoHealth> {
    let in_process = crate::git::inproc::enabled();
    repo_health_from(root, git_version, in_process)
}

/// [`repo_health`] with its configuration read by `git config`, whatever the setting: what the
/// in-process read is compared with.
#[doc(hidden)]
pub fn repo_health_with_git(
    root: &str,
    git_version: Option<(u32, u32, u32)>,
) -> AppResult<RepoHealth> {
    repo_health_from(root, git_version, false)
}

/// The keys [`repo_health`] reads, by `git config --get-regexp`.
const HEALTH_KEYS: &str = r"core\.commitgraph|core\.fsmonitor|core\.untrackedcache|core\.sparsecheckout|feature\.manyfiles|maintenance\.repo|remote\..*\.promisor";

fn repo_health_from(
    root: &str,
    git_version: Option<(u32, u32, u32)>,
    in_process: bool,
) -> AppResult<RepoHealth> {
    let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .ok_or_else(|| AppError::General(format!("'{root}' is not a working tree")))?;
    let info = dirs.common_dir.join("objects").join("info");
    let mut health = RepoHealth {
        root: root.to_string(),
        index_entries: index_entries(&dirs.git_dir),
        packed_bytes: packed_bytes(&dirs.common_dir),
        commit_graph: info.join("commit-graph").is_file() || info.join("commit-graphs").is_dir(),
        shallow: dirs.common_dir.join("shallow").is_file(),
        git_version,
        ..RepoHealth::default()
    };
    let here = comparable_path(root);
    // git writes `maintenance.repo` with the repository's real path: one opened through a
    // symlink is the same repository.
    let real = std::fs::canonicalize(root)
        .ok()
        .map(|path| comparable_path(&path.to_string_lossy()));
    let read_in_process = || {
        crate::git::inproc::speedup_config(root)
            .map_err(|e| log::debug!("in-process health configuration fell back to git: {e}"))
            .ok()
    };
    let config = match in_process.then(read_in_process).flatten() {
        Some(config) => config,
        None => super::sparse::config_entries(root, HEALTH_KEYS)?,
    };
    for (key, value) in config {
        match key.as_str() {
            "core.commitgraph" => health.commit_graph_config = Some(value),
            "core.fsmonitor" => health.fsmonitor = Some(value),
            "core.untrackedcache" => health.untracked_cache = Some(value),
            "core.sparsecheckout" => health.sparse = super::sparse::is_true(&value),
            "feature.manyfiles" => health.many_files = super::sparse::is_true(&value),
            "maintenance.repo" => {
                let value = comparable_path(&value);
                health.maintenance |= value == here || real.as_ref() == Some(&value);
            }
            key if key.starts_with("remote.") && key.ends_with(".promisor") => {
                health.partial |= super::sparse::is_true(&value)
            }
            _ => {}
        }
    }
    Ok(health)
}

/// Where a configuration key is written: this repository or every repository of the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConfigScope {
    Repository,
    Global,
}

impl ConfigScope {
    fn flag(self) -> &'static str {
        match self {
            ConfigScope::Repository => "--local",
            ConfigScope::Global => "--global",
        }
    }
}

/// A speed-up turned on or off, from the note above the graph, Settings or the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeedupAction {
    /// `git commit-graph write --reachable --changed-paths`.
    WriteCommitGraph,
    /// `git maintenance start`: registered and scheduled.
    StartMaintenance,
    /// `git maintenance unregister`.
    StopMaintenance,
    /// `core.fsmonitor` written as `true` or `false`.
    FsMonitor { scope: ConfigScope, on: bool },
    /// `core.untrackedCache` written as `true` or `false`.
    UntrackedCache { scope: ConfigScope, on: bool },
    /// What the note proposes, all at once, for this repository.
    All(Vec<Speedup>),
}

impl SpeedupAction {
    /// What the status bar says while it runs.
    pub fn label(&self) -> String {
        let scope = |scope: &ConfigScope| match scope {
            ConfigScope::Repository => "for this repository",
            ConfigScope::Global => "for every repository",
        };
        let on = |on: &bool| if *on { "on" } else { "off" };
        match self {
            SpeedupAction::WriteCommitGraph => "Writing the commit-graph".to_string(),
            SpeedupAction::StartMaintenance => "Starting background maintenance".to_string(),
            SpeedupAction::StopMaintenance => "Stopping background maintenance".to_string(),
            SpeedupAction::FsMonitor { scope: s, on: o } => {
                format!("Turning the file system monitor {} {}", on(o), scope(s))
            }
            SpeedupAction::UntrackedCache { scope: s, on: o } => {
                format!("Turning the untracked cache {} {}", on(o), scope(s))
            }
            SpeedupAction::All(_) => "Speeding up the repository".to_string(),
        }
    }

    /// Runs it in `root` (on a worker thread) and says what was done.
    pub fn run(&self, root: &str) -> AppResult<String> {
        match self {
            SpeedupAction::WriteCommitGraph => {
                // git exits 0 and writes nothing in a shallow clone: said, not "Wrote".
                let shallow = crate::git::gitdir::resolve_git_dirs(Path::new(root))
                    .is_some_and(|dirs| dirs.common_dir.join("shallow").is_file());
                if shallow {
                    return Err(AppError::General(
                        "A shallow clone has no commit-graph: git writes one once the whole history is here (Fetch Full History)".to_string(),
                    ));
                }
                write_commit_graph(root)?;
                Ok("Wrote the commit-graph".to_string())
            }
            SpeedupAction::StartMaintenance => {
                git_exec(root, &["maintenance", "start"])?;
                Ok("Background maintenance runs on this repository (git maintenance)".to_string())
            }
            SpeedupAction::StopMaintenance => {
                git_exec(root, &["maintenance", "unregister"])?;
                // `maintenance start` also turned off `gc --auto` and chose the incremental
                // strategy, in this repository's config: put back as they were, or the
                // repository would be left with no maintenance at all.
                let local = |key: &str| {
                    git_exec(root, &["config", "--local", "--get", key])
                        .ok()
                        .map(|value| value.trim().to_string())
                };
                if local("maintenance.auto").is_some_and(|value| is_false(&value)) {
                    git_exec(root, &["config", "--local", "--unset", "maintenance.auto"])?;
                }
                if local("maintenance.strategy").as_deref() == Some("incremental") {
                    git_exec(
                        root,
                        &["config", "--local", "--unset", "maintenance.strategy"],
                    )?;
                }
                Ok("Background maintenance stopped for this repository; git's automatic gc is back".to_string())
            }
            SpeedupAction::FsMonitor { scope, on } => write_fsmonitor(root, *scope, *on),
            SpeedupAction::UntrackedCache { scope, on } => {
                write_setting(root, "core.untrackedCache", *scope, *on)
            }
            SpeedupAction::All(speedups) => {
                // Each one, the others even when one fails: said together at the end.
                let mut done = Vec::new();
                let mut failed = Vec::new();
                for speedup in speedups {
                    let action = match speedup {
                        Speedup::CommitGraph => SpeedupAction::WriteCommitGraph,
                        Speedup::Maintenance => SpeedupAction::StartMaintenance,
                        Speedup::UntrackedCache => SpeedupAction::UntrackedCache {
                            scope: ConfigScope::Repository,
                            on: true,
                        },
                    };
                    match action.run(root) {
                        Ok(_) => done.push(speedup.label()),
                        Err(error) => failed.push(format!("{}: {error}", speedup.label())),
                    }
                }
                if failed.is_empty() {
                    Ok(format!("Turned on {}", done.join(", ")))
                } else {
                    Err(AppError::GitError(format!(
                        "Could not turn on {}{}",
                        failed.join("; "),
                        if done.is_empty() {
                            String::new()
                        } else {
                            format!(" (turned on {})", done.join(", "))
                        }
                    )))
                }
            }
        }
    }
}

fn scope_name(scope: ConfigScope) -> &'static str {
    match scope {
        ConfigScope::Repository => "this repository",
        ConfigScope::Global => "every repository",
    }
}

/// Writes the commit-graph of every commit reachable from a ref, with the changed-path Bloom
/// filters that make a path's history (`git log -- <path>`) fast too.
pub fn write_commit_graph(root: &str) -> AppResult<()> {
    git_exec(
        root,
        &["commit-graph", "write", "--reachable", "--changed-paths"],
    )?;
    Ok(())
}

/// Writes `key` as `on` in `scope`, and says so. Written for every repository, it changes
/// nothing in one whose own configuration sets it otherwise (the repository's value wins):
/// the message says that too, or the setting would seem not to take.
fn write_setting(root: &str, key: &str, scope: ConfigScope, on: bool) -> AppResult<String> {
    let value = if on { "true" } else { "false" };
    git_exec(root, &["config", scope.flag(), key, value])?;
    let mut said = format!("{key} = {value} ({})", scope_name(scope));
    if scope == ConfigScope::Global
        && let Ok(own) = git_exec(root, &["config", "--local", "--get", key])
        && is_false(own.trim()) == on
    {
        said.push_str(&format!(
            "; this repository sets it to {} itself, which wins here: use the buttons for this repository",
            own.trim()
        ));
    }
    Ok(said)
}

/// A configuration file git reads, as `git config --show-scope` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConfigLevel {
    /// The git installation's own file (`<Git>/etc/gitconfig`, `/etc/gitconfig`), not the
    /// user's: Git for Windows' installer writes `core.fsmonitor=true` there when its *Enable
    /// experimental built-in file system monitor* box is ticked.
    System,
    /// The user's file for every repository (`~/.gitconfig`, `$XDG_CONFIG_HOME/git/config`).
    Global,
    /// This repository's `config`.
    Local,
    /// This worktree's `config.worktree` (`extensions.worktreeConfig`).
    Worktree,
    /// `-c` or `GIT_CONFIG_PARAMETERS`, given to git by whoever started CtrlGit.
    Command,
    /// A scope git names otherwise.
    Other,
}

impl ConfigLevel {
    fn from_scope(scope: &str) -> Self {
        match scope {
            "system" => ConfigLevel::System,
            "global" => ConfigLevel::Global,
            "local" => ConfigLevel::Local,
            "worktree" => ConfigLevel::Worktree,
            "command" => ConfigLevel::Command,
            _ => ConfigLevel::Other,
        }
    }

    /// Where it is, in a few words: "the global configuration".
    pub fn label(self) -> &'static str {
        match self {
            ConfigLevel::System => "the system configuration",
            ConfigLevel::Global => "your global configuration",
            ConfigLevel::Local => "this repository's configuration",
            ConfigLevel::Worktree => "this worktree's configuration",
            ConfigLevel::Command => "git's command line",
            ConfigLevel::Other => "another configuration",
        }
    }
}

/// One value of a configuration key and the file it was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigOrigin {
    pub level: ConfigLevel,
    /// The file as git names it (`.git/config`, `/home/me/.gitconfig`), or what else it was
    /// (`command line:`).
    pub file: String,
    pub value: String,
}

/// Every value of `key` git reads in `root`, in the order it reads them: the last one is the
/// one that counts. One `git config --show-origin --show-scope`, by the git CtrlGit runs (whose
/// system configuration is its installation's): run it on a thread, when a page that shows it
/// opens, never per frame.
pub fn config_origins(root: &str, key: &str) -> AppResult<Vec<ConfigOrigin>> {
    // `core.repositoryformatversion` is in every repository's configuration: git always finds
    // a key and exits 0, where exit 1 ("nothing found") would be an error.
    let pattern = format!(
        r"^(core\.repositoryformatversion|{})$",
        key.replace('.', r"\.")
    );
    let output = git_exec(
        root,
        &[
            "config",
            "--show-origin",
            "--show-scope",
            "-z",
            "--get-regexp",
            &pattern,
        ],
    )?;
    let mut fields = output.split('\0');
    let mut found = Vec::new();
    while let (Some(scope), Some(origin), Some(entry)) =
        (fields.next(), fields.next(), fields.next())
    {
        let (name, value) = entry.split_once('\n').unwrap_or((entry, "true"));
        if !name.eq_ignore_ascii_case(key) {
            continue;
        }
        found.push(ConfigOrigin {
            level: ConfigLevel::from_scope(scope),
            file: origin.strip_prefix("file:").unwrap_or(origin).to_string(),
            value: value.to_string(),
        });
    }
    Ok(found)
}

/// A value of `core.fsmonitor` that turns the monitor on: anything but false (a hook such as
/// Watchman too).
pub fn fsmonitor_value_on(value: &str) -> bool {
    !is_false(value)
}

/// Writes `core.fsmonitor` as `on` in `scope`, and says so, and says too when another file
/// still decides (a repository's own value over the global one, a worktree's over the
/// repository's) or when the git installation's system configuration turns it on: CtrlGit
/// never writes that file (it is not the user's), and the value written wins over it.
fn write_fsmonitor(root: &str, scope: ConfigScope, on: bool) -> AppResult<String> {
    let value = if on { "true" } else { "false" };
    git_exec(root, &["config", scope.flag(), "core.fsmonitor", value])?;
    let mut said = format!("core.fsmonitor = {value} ({})", scope_name(scope));
    let origins = config_origins(root, "core.fsmonitor").unwrap_or_default();
    if let Some(last) = origins.last()
        && fsmonitor_value_on(&last.value) != on
    {
        said.push_str(&format!(
            "; {} ({}) sets it to {}, which wins here",
            last.level.label(),
            last.file,
            last.value
        ));
    } else if !on
        && let Some(system) = origins
            .iter()
            .find(|origin| origin.level == ConfigLevel::System && fsmonitor_value_on(&origin.value))
    {
        said.push_str(&format!(
            "; the system configuration ({}) turns it on: it belongs to the git installation, \
             not to you, so CtrlGit leaves it as it is, and this value wins over it",
            system.file
        ));
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `git version --build-options` of Git 2.56 on Linux, which has the daemon.
    const WITH_DAEMON: &str = "git version 2.56.0
cpu: x86_64
built from commit: a018953688f1b10bddf91bff8747068f5f4746a4
sizeof-long: 8
sizeof-size_t: 8
shell-path: /bin/sh
rust: enabled
feature: fsmonitor--daemon
gettext: enabled
libcurl: 8.22.0
zlib-ng: 2.3.3
SHA-1: SHA1_DC
default-ref-format: files
default-hash: sha1
";

    /// The same of a git built without it, with Windows line endings.
    const WITHOUT_DAEMON: &str = "git version 2.39.5\r\ncpu: x86_64\r\nno commit associated with this build\r\nsizeof-long: 8\r\nsizeof-size_t: 8\r\nshell-path: /bin/sh\r\n";

    #[test]
    fn the_builtin_fsmonitor_is_read_from_the_build_options() {
        assert!(lists_builtin_fsmonitor(WITH_DAEMON));
        assert!(lists_builtin_fsmonitor(&WITH_DAEMON.replace('\n', "\r\n")));
        assert!(!lists_builtin_fsmonitor(WITHOUT_DAEMON));
        assert!(!lists_builtin_fsmonitor(""));
        // A feature named alike is not it.
        assert!(!lists_builtin_fsmonitor(
            "git version 2.60.0\nfeature: fsmonitor--daemon-ipc\n"
        ));
    }
}
