//! Git LFS: install, track, locks, prune, pull.

use super::*;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq, Default)]
pub struct LfsLock {
    pub id: String,
    pub path: String,
    pub owner: String,
    /// When the lock was taken, as the server says it (RFC 3339).
    #[serde(default)]
    pub locked_at: String,
    /// Whether the lock is the user's own: `None` when the server does not say (it does not
    /// answer `git lfs locks --verify`), and then only a forced unlock is sure to work.
    #[serde(default)]
    pub ours: Option<bool>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, PartialEq, Eq)]
pub struct LfsState {
    pub installed: bool,
    pub has_lfs_attributes: bool,
    /// Whether the Git directory has an LFS store (`.git/lfs/objects`): the repository uses LFS
    /// even when its `filter=lfs` patterns are in a `.gitattributes` of a folder, which
    /// [`get_lfs_local_state`] does not read.
    #[serde(default)]
    pub has_lfs_objects: bool,
    pub tracked_patterns: Vec<String>,
    pub locks: Vec<LfsLock>,
    /// Whether git runs the LFS filter (`filter.lfs.process` is set, by `git lfs install`):
    /// without it LFS files are committed whole and checked out as pointers. `None` until read.
    #[serde(default)]
    pub filters_configured: Option<bool>,
    /// The LFS files of the checked-out commit (`git lfs ls-files`), and how many of them are
    /// only pointers in the working tree because their content was never downloaded.
    #[serde(default)]
    pub files: usize,
    #[serde(default)]
    pub files_not_downloaded: usize,
}

static LFS_INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// What [`is_lfs_installed`] found, `None` while nobody has asked it: looks at nothing.
pub fn lfs_looked_for() -> Option<bool> {
    LFS_INSTALLED.get().copied()
}

/// Checks once per process whether `git-lfs` is available: on `PATH`, or next to the git
/// CtrlGit runs ([`lfs_next_to_git`]), where Git for Windows keeps it.
pub fn is_lfs_installed() -> bool {
    *LFS_INSTALLED.get_or_init(|| {
        crate::git::exec::disk_read("git-lfs looked up on PATH", || {
            which::which("git-lfs").is_ok()
                || crate::git::exec::find_git().is_ok_and(|git| lfs_next_to_git(&git).is_some())
        })
    })
}

/// `git-lfs` next to the executable `git`: in its folder or, for Git for Windows (`git.exe` in
/// `cmd`, `bin`, or the `bin` of its tools folder), in the installation's `ucrt64\bin` (from
/// Git for Windows 2.56), `mingw64\bin` (before) or `clangarm64\bin` (Arm). Those are not on `PATH`, and git finds `git lfs` there by itself, so a
/// look at `PATH` alone takes Git LFS for missing. Only looks at the disk.
pub fn lfs_next_to_git(git: &Path) -> Option<PathBuf> {
    let name = format!("git-lfs{}", std::env::consts::EXE_SUFFIX);
    let dir = git.parent()?;
    let installation_roots = [dir.parent(), dir.parent().and_then(Path::parent)];
    std::iter::once(dir.join(&name))
        .chain(installation_roots.into_iter().flatten().flat_map(|root| {
            ["ucrt64", "mingw64", "clangarm64"]
                .map(|tools| root.join(tools).join("bin").join(&name))
        }))
        .find(|candidate| candidate.is_file())
}

/// Reads LFS configuration from the top-level `.gitattributes` (the one `git lfs track` and
/// `untrack` write), and whether the Git directory has an LFS store, without spawning any
/// subprocess or network call. Safe to call from UI context menus (through a cache: it reads
/// the disk).
pub fn get_lfs_local_state(root: &str) -> LfsState {
    crate::git::exec::disk_read("the Git LFS patterns (.gitattributes)", || {
        read_lfs_local_state(root)
    })
}

/// [`get_lfs_local_state`], once counted.
fn read_lfs_local_state(root: &str) -> LfsState {
    let installed = is_lfs_installed();
    let root = std::path::Path::new(root);
    // The store is the repository's, shared by its linked worktrees: in the common Git
    // directory (the targeted review of 0.33, I4). One read of a `.git` file in a linked one.
    let store = match crate::git::gitdir::resolve_git_dirs(root) {
        Some(dirs) => dirs.common_dir.join("lfs").join("objects"),
        None => root.join(".git").join("lfs").join("objects"),
    };
    let mut has_lfs_attributes = false;
    let mut tracked_patterns = Vec::new();
    if let Ok(content) = std::fs::read_to_string(root.join(".gitattributes")) {
        for line in content.lines() {
            let trimmed = line.trim();
            // A macro (`[attr]lfs filter=lfs …`) defines a name, it tracks no file.
            if trimmed.starts_with('#') || trimmed.is_empty() || trimmed.starts_with("[attr]") {
                continue;
            }
            if trimmed.contains("filter=lfs") {
                has_lfs_attributes = true;
                if let Some(pat) = trimmed.split_whitespace().next()
                    && !tracked_patterns.iter().any(|p| p == pat)
                {
                    tracked_patterns.push(pat.to_string());
                }
            }
        }
    }

    LfsState {
        installed,
        has_lfs_attributes,
        has_lfs_objects: store.is_dir(),
        tracked_patterns,
        ..LfsState::default()
    }
}

/// Whether `path` (relative to the repository root) matches one of the patterns LFS tracks in
/// `state` (the top-level `.gitattributes`, as [`get_lfs_local_state`] reads it), the way git
/// matches attributes. Case is folded where the file system usually folds it (Windows, macOS).
/// Reads nothing: safe in a menu.
pub fn lfs_tracks(state: &LfsState, path: &str) -> bool {
    !lfs_tracked(state, std::iter::once(path)).is_empty()
}

/// The paths of `paths` that a pattern of `state` tracks ([`lfs_tracks`]), the patterns parsed
/// once for all of them: a selection of thousands of files costs one parse per pattern.
pub fn lfs_tracked<'a>(state: &LfsState, paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let patterns: Vec<_> = state
        .tracked_patterns
        .iter()
        .filter_map(|pattern| gix::glob::parse(pattern.as_bytes()))
        .collect();
    if patterns.is_empty() {
        return Vec::new();
    }
    let case = if cfg!(any(windows, target_os = "macos")) {
        gix::glob::pattern::Case::Fold
    } else {
        gix::glob::pattern::Case::Sensitive
    };
    paths
        .into_iter()
        .filter(|path| {
            let path = path.replace('\\', "/");
            let basename_start = path.rfind('/').map(|slash| slash + 1);
            patterns.iter().any(|pattern| {
                pattern.matches_repo_relative_path(
                    path.as_str().into(),
                    basename_start,
                    Some(false),
                    case,
                    gix::glob::wildmatch::Mode::NO_MATCH_SLASH_LITERAL,
                )
            })
        })
        .map(str::to_string)
        .collect()
}

/// The paths of `paths` (from the top of the working tree) that Git LFS tracks, as git applies
/// attributes to them (`git check-attr filter`): `filter=lfs` from the `.gitattributes` of every
/// folder from the top down to the file's (a deeper one wins, a missing one read from the index
/// as git does), the Git directory's `info/attributes` and `core.attributesFile`, with macros
/// (`[attr]`), quoted patterns and `-filter` as git reads them (the targeted review of 0.33,
/// I4: a pattern in `game/.gitattributes` was not seen). In process, gix's attribute stack:
/// the `.gitattributes` of the folders on the way read once for all the paths, no git process.
/// `None` when in-process reads are off or the repository can't be opened there: the top-level
/// patterns then answer ([`lfs_tracked`]). Reads the disk: never per frame (the menus cache it
/// for the paths they were opened on).
pub fn lfs_tracked_by_attributes(root: &str, paths: &[String]) -> Option<Vec<String>> {
    let repo = crate::git::inproc::open(root).ok()?;
    let index = repo.index_or_empty().ok()?;
    let mut stack = repo
        .attributes_only(
            &index,
            gix::worktree::stack::state::attributes::Source::WorktreeThenIdMapping,
        )
        .ok()?;
    let mut outcome = stack.selected_attribute_matches(["filter"]);
    let mut tracked = Vec::new();
    for path in paths {
        let relative = path.replace('\\', "/");
        let relative = relative.trim_end_matches('/');
        if relative.is_empty() {
            continue;
        }
        let Ok(entry) = stack.at_entry(relative, Some(gix::index::entry::Mode::FILE)) else {
            continue;
        };
        if entry.matching_attributes(&mut outcome)
            && outcome.iter_selected().any(|m| {
                matches!(m.assignment.state, gix::attrs::StateRef::Value(value) if value.as_bstr() == "lfs")
            })
        {
            tracked.push(path.clone());
        }
    }
    Some(tracked)
}

/// The locks of `git lfs locks --json`, or of `--verify --json` (`{"ours": [..], "theirs": [..]}`),
/// which also says whose they are.
pub fn parse_lfs_locks_json(json: &str) -> Option<Vec<LfsLock>> {
    #[derive(serde::Deserialize)]
    struct Owner {
        #[serde(default)]
        name: String,
    }
    #[derive(serde::Deserialize)]
    struct Lock {
        id: String,
        path: String,
        #[serde(default)]
        owner: Option<Owner>,
        #[serde(default)]
        locked_at: String,
    }
    #[derive(serde::Deserialize)]
    struct Verified {
        #[serde(default)]
        ours: Vec<Lock>,
        #[serde(default)]
        theirs: Vec<Lock>,
    }
    let lock = |l: Lock, ours: Option<bool>| LfsLock {
        id: l.id,
        path: l.path,
        owner: l.owner.map(|o| o.name).unwrap_or_default(),
        locked_at: l.locked_at,
        ours,
    };
    let json = json.trim();
    let mut locks: Vec<LfsLock> = if json.starts_with('{') {
        let verified: Verified = serde_json::from_str(json).ok()?;
        let ours = verified.ours.into_iter().map(|l| lock(l, Some(true)));
        ours.chain(verified.theirs.into_iter().map(|l| lock(l, Some(false))))
            .collect()
    } else {
        let list: Vec<Lock> = serde_json::from_str(json).ok()?;
        list.into_iter().map(|l| lock(l, None)).collect()
    };
    locks.sort_by(|a, b| crate::types::natural_path_cmp(&a.path, &b.path));
    Some(locks)
}

/// The files locked on the LFS server, with whose they are when the server says it (`git lfs
/// locks --verify`; otherwise the plain list). A network request, never for the UI thread.
pub fn lfs_locks(root: &str) -> AppResult<Vec<LfsLock>> {
    let unreadable = |out: &str| {
        AppError::GitError(format!(
            "unexpected answer from git lfs locks: {}",
            out.trim()
        ))
    };
    match git_exec(root, &["lfs", "locks", "--verify", "--json"]) {
        Ok(out) => parse_lfs_locks_json(&out).ok_or_else(|| unreadable(&out)),
        Err(_) => {
            let out = git_exec(root, &["lfs", "locks", "--json"])?;
            parse_lfs_locks_json(&out).ok_or_else(|| unreadable(&out))
        }
    }
}

/// How many files `git lfs ls-files` lists, and how many of them are only pointers in the
/// working tree (`-` instead of `*`).
pub fn parse_lfs_ls_files(out: &str) -> (usize, usize) {
    let mut files = 0;
    let mut missing = 0;
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(_oid), Some(marker)) = (parts.next(), parts.next()) {
            files += 1;
            if marker == "-" {
                missing += 1;
            }
        }
    }
    (files, missing)
}

/// [`get_lfs_local_state`] with whether git runs the LFS filter, the files of the checked-out
/// commit and the server's locks, when the repository uses LFS.
pub fn get_lfs_state(root: &str) -> LfsState {
    let mut state = get_lfs_local_state(root);
    if !state.installed {
        return state;
    }
    state.filters_configured = Some(
        git_exec(root, &["config", "--get", "filter.lfs.process"])
            .is_ok_and(|out| !out.trim().is_empty()),
    );
    if state.has_lfs_attributes {
        if let Ok(out) = git_exec(root, &["lfs", "ls-files"]) {
            (state.files, state.files_not_downloaded) = parse_lfs_ls_files(&out);
        }
        if let Ok(locks) = lfs_locks(root) {
            state.locks = locks;
        }
    }
    state
}

pub fn lfs_track(root: &str, pattern: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "track", pattern])
}

pub fn lfs_untrack(root: &str, pattern: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "untrack", pattern])
}

pub fn lfs_lock(root: &str, path: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "lock", path])
}

/// Unlocks a file on the LFS server; `force` takes away someone else's lock.
pub fn lfs_unlock(root: &str, path: &str, force: bool) -> AppResult<String> {
    let mut args = vec!["lfs", "unlock"];
    if force {
        args.push("--force");
    }
    args.push(path);
    git_exec(root, &args)
}

pub fn lfs_install(root: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "install", "--local"])
}

/// Deletes the local LFS objects nothing needs any more, keeping those of the checked-out
/// commit, of unpushed commits, and of the commits of the last `keep_days` days on every branch
/// (`lfs.fetchrecentrefsdays` and `lfs.fetchrecentcommitsdays`, which the prune also reads).
pub fn lfs_prune(root: &str, keep_days: u32) -> AppResult<String> {
    let days = keep_days.to_string();
    git_exec(
        root,
        &[
            "-c",
            &format!("lfs.fetchrecentrefsdays={days}"),
            "-c",
            &format!("lfs.fetchrecentcommitsdays={days}"),
            "-c",
            "lfs.pruneoffsetdays=0",
            "lfs",
            "prune",
        ],
    )
}

pub fn lfs_pull(root: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "pull"])
}

pub fn lfs_fetch_all(root: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "fetch", "--all"])
}
