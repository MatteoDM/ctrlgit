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
    /// Whether a pattern has `filter=lfs`: in the top-level `.gitattributes`, the Git directory's
    /// `info/attributes`, or a folder's `.gitattributes` as committed or staged.
    pub has_lfs_attributes: bool,
    /// Whether the Git directory has an LFS store (`.git/lfs/objects`): the repository uses LFS
    /// even when no pattern was found.
    #[serde(default)]
    pub has_lfs_objects: bool,
    /// The patterns of the top-level `.gitattributes`, which `git lfs track` and `untrack` write,
    /// without the quotes git allows around one.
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

/// The LFS patterns of the top-level `.gitattributes` (the one `git lfs track` and `untrack`
/// write), whether any other has one ([`a_folder_uses_lfs`]), and whether the Git directory has
/// an LFS store. No network; a git process only without in-process reads. Reads the disk: the
/// menus and the palette ask it on a thread, through a cache.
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
    let common_dir = crate::git::gitdir::resolve_git_dirs(root)
        .map_or_else(|| root.join(".git"), |dirs| dirs.common_dir);
    let store = common_dir.join("lfs").join("objects");
    let patterns_of = |file: PathBuf| {
        crate::git::gitdir::state_bytes(&file).map_or_else(|_| Vec::new(), |c| lfs_patterns(&c))
    };
    let top = root.join(".gitattributes");
    // git reads no `.gitattributes` of the working tree that is a link. Without one there, it reads
    // the index's.
    let top_on_disk = std::fs::symlink_metadata(&top).is_ok_and(|meta| meta.is_file());
    let tracked_patterns = if top_on_disk {
        patterns_of(top)
    } else {
        Vec::new()
    };
    let has_lfs_attributes = !tracked_patterns.is_empty()
        || !patterns_of(common_dir.join("info").join("attributes")).is_empty()
        || a_folder_uses_lfs(root, top_on_disk);

    LfsState {
        installed,
        has_lfs_attributes,
        has_lfs_objects: store.is_dir(),
        tracked_patterns,
        ..LfsState::default()
    }
}

/// The patterns of a `.gitattributes` with `filter=lfs`, read as git reads them: a pattern in
/// quotes without them, a macro (`[attr]lfs filter=lfs …`) left out, as it tracks no file.
fn lfs_patterns(content: &[u8]) -> Vec<String> {
    let mut patterns: Vec<String> = Vec::new();
    for (kind, attributes, _) in gix::attrs::parse(content).flatten() {
        let gix::attrs::parse::Kind::Pattern(pattern) = kind else {
            continue;
        };
        // The last of a line counts (`filter=lfs -filter`).
        let lfs = attributes
            .flatten()
            .filter(|attribute| attribute.name.as_str() == "filter")
            .last()
            .is_some_and(|attribute| {
                matches!(attribute.state, gix::attrs::StateRef::Value(value) if value.as_bstr() == "lfs")
            });
        let pattern = pattern.to_string();
        if lfs && !patterns.contains(&pattern) {
            patterns.push(pattern);
        }
    }
    patterns
}

/// Whether a `.gitattributes` of a folder, as the index has it, gives files to Git LFS: looked
/// for again only when the index changed, as the palette asks every few seconds while it is open
/// and a repository can have 100 000 files.
fn a_folder_uses_lfs(root: &Path, top_on_disk: bool) -> bool {
    /// What tells an index from the one before: when it was written, and its size; and whether the
    /// top-level file is read from it.
    type Stamp = Option<(std::time::SystemTime, u64, bool)>;
    /// The last answers, one per repository, the newest last.
    static ANSWERS: std::sync::Mutex<Vec<(PathBuf, Stamp, bool)>> =
        std::sync::Mutex::new(Vec::new());
    const KEPT: usize = 8;
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(root) else {
        return false;
    };
    let stamp: Stamp = std::fs::metadata(dirs.git_dir.join("index"))
        .ok()
        .and_then(|index| Some((index.modified().ok()?, index.len(), top_on_disk)));
    if stamp.is_none() {
        return false;
    }
    let answers = || ANSWERS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&(_, _, uses)) = answers()
        .iter()
        .find(|(of, at, _)| of == root && *at == stamp)
    {
        return uses;
    }
    let name = root.to_string_lossy();
    let uses = a_folder_uses_lfs_in_process(&name, top_on_disk)
        .unwrap_or_else(|| a_folder_uses_lfs_with_git(&name, top_on_disk));
    let mut answers = answers();
    answers.retain(|(of, _, _)| of != root);
    if answers.len() >= KEPT {
        answers.remove(0);
    }
    answers.push((root.to_path_buf(), stamp, uses));
    uses
}

/// [`a_folder_uses_lfs`] over the index in process; `None` when in-process reads are off or the
/// repository can't be read there.
fn a_folder_uses_lfs_in_process(root: &str, top_on_disk: bool) -> Option<bool> {
    let repo = crate::git::inproc::open(root).ok()?;
    let index = crate::git::inproc::index_of(&repo).ok()?;
    let backing = index.path_backing();
    for entry in index.entries() {
        if entry.mode.is_sparse() {
            // A folder folded into one entry: git opens it.
            return None;
        }
        let path = entry.path_in(backing);
        if !path.ends_with(b"/.gitattributes") && (top_on_disk || path != ".gitattributes") {
            continue;
        }
        // Not here, in a partial clone: unknown, and never downloaded for this.
        let Some(file) = repo.try_find_object(entry.id).ok()? else {
            continue;
        };
        if !lfs_patterns(&file.data).is_empty() {
            return Some(true);
        }
    }
    Some(false)
}

/// [`a_folder_uses_lfs`] with git, for *Git only*: one process, which lists the lines that may give
/// files to Git LFS, and downloads nothing in a partial clone (Git 2.44 and later). What they say
/// is read here, as in process.
fn a_folder_uses_lfs_with_git(root: &str, top_on_disk: bool) -> bool {
    let mut args = vec![
        "grep",
        "-h",
        "-a",
        "--no-color",
        "--no-line-number",
        "--no-column",
        "--cached",
        // Not into the submodules, whatever `submodule.recurse` says.
        "--no-recurse-submodules",
        "-F",
        "-e",
        "filter=lfs",
        "--",
        ":(top,glob)**/.gitattributes",
    ];
    if top_on_disk {
        args.push(":(top,exclude,literal).gitattributes");
    }
    crate::git::exec::git_exec_bytes_env(root, &args, &[("GIT_NO_LAZY_FETCH", "1")]).is_ok_and(
        |lines| {
            lines
                .split(|byte| *byte == b'\n')
                .any(|line| !lfs_patterns(line).is_empty())
        },
    )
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
    let index = crate::git::inproc::index_of(&repo).ok()?;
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

/// [`lfs_tracked_by_attributes`] by `git check-attr filter`, one process for all the paths: for
/// *Git only*, on a thread.
pub fn lfs_tracked_by_git(root: &str, paths: &[String]) -> AppResult<Vec<String>> {
    let asked: Vec<String> = paths
        .iter()
        .map(|path| path.replace('\\', "/").trim_end_matches('/').to_string())
        .collect();
    let mut input = String::new();
    for path in asked.iter().filter(|path| !path.is_empty()) {
        input.push_str(path);
        input.push('\0');
    }
    if input.is_empty() {
        return Ok(Vec::new());
    }
    // `<path> NUL filter NUL <value> NUL` for each.
    let said = git_exec_stdin(root, &["check-attr", "-z", "--stdin", "filter"], &input)?;
    let fields: Vec<&str> = said.split('\0').collect();
    let tracked: std::collections::HashSet<&str> = fields
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|answer| answer[2] == "lfs")
        .map(|answer| answer[0])
        .collect();
    Ok(paths
        .iter()
        .zip(&asked)
        .filter(|(_, asked)| tracked.contains(asked.as_str()))
        .map(|(path, _)| path.clone())
        .collect())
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

/// Tracks `pattern`: `git lfs track`, which writes the top-level `.gitattributes`. One the sparse checkout
/// left out is put on disk first: Git LFS makes a new one with this line alone.
pub fn lfs_track(root: &str, pattern: &str) -> AppResult<String> {
    // As *Add to .gitignore*: git reads none through a link, and Git LFS writes where it leads.
    let attributes = Path::new(root).join(".gitattributes");
    if std::fs::symlink_metadata(attributes).is_ok_and(|meta| meta.is_symlink()) {
        return Err(AppError::Refused(
            "Nothing was tracked: '.gitattributes' is a link here, and git does not follow it. Put a \
             file in its place first."
                .to_string(),
        ));
    }
    if let Some(bytes) = super::gitignore::left_out_by_the_sparse_checkout(root, ".gitattributes")?
    {
        crate::whole_files::write(root, &Path::new(root).join(".gitattributes"), &bytes)?;
    }
    git_exec(root, &["lfs", "track", pattern])
}

/// Stops tracking `pattern` (as [`LfsState::tracked_patterns`] has it): `git lfs untrack`. Git LFS
/// compares it with the first word of each line as written, so it leaves a pattern git reads in
/// another way (`"a b.psd"`, `\!a.psd`, the first line after a byte order mark), exits 0 and says
/// nothing (3.8): its lines are then taken out of the top-level `.gitattributes` here. One in
/// quotes is known before: Git LFS, which would write the file again with other line endings, is
/// not asked.
pub fn lfs_untrack(root: &str, pattern: &str) -> AppResult<String> {
    let file = Path::new(root).join(".gitattributes");
    // Never through a link, which may lead out of the repository, and which git does not read.
    let take_out = |only_quoted: bool| -> AppResult<bool> {
        if !std::fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_file()) {
            return Ok(false);
        }
        let content = std::fs::read(&file)?;
        let Some(kept) = without_lfs_pattern(&content, pattern, only_quoted) else {
            return Ok(false);
        };
        crate::whole_files::write(root, &file, &kept)?;
        Ok(true)
    };
    if !take_out(true)? {
        let said = git_exec(root, &["lfs", "untrack", pattern])?;
        if !take_out(false)? {
            return Ok(said);
        }
    }
    Ok(format!("Untracking \"{pattern}\"\n"))
}

/// `content` (a `.gitattributes`) without the lines that give `pattern` to Git LFS; `None` when it
/// has none, or, with `only_quoted`, none with the pattern in quotes.
pub(super) fn without_lfs_pattern(
    content: &[u8],
    pattern: &str,
    only_quoted: bool,
) -> Option<Vec<u8>> {
    let gives = |line: &&[u8]| lfs_patterns(line).iter().any(|own| own == pattern);
    let lines = || content.split_inclusive(|byte| *byte == b'\n');
    let quoted = |line: &[u8]| {
        let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
        line.trim_ascii_start().starts_with(b"\"")
    };
    lines()
        .filter(gives)
        .any(|line| !only_quoted || quoted(line))
        .then(|| {
            lines()
                .filter(|line| !gives(line))
                .flatten()
                .copied()
                .collect()
        })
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
///
/// Refused while a merge, a pull or a rebase has uncommitted changes set aside: git-lfs keeps the
/// objects of the stashes in the list, not of git's own autostash, and those of files changed and
/// not committed are nowhere else (LFS-1 of the search for lost work).
///
/// The server is asked for each object first, and what it does not have stays, as does everything when
/// it does not answer: git-lfs alone deletes the objects of the commits only the reflog has, which *Undo*
/// brings back, and of a detached worktree (BIGREPO-4 and LFS-4 of the search for lost work). Refused
/// where nobody would answer: [`why_no_server_answers`]. One `git lfs env` more, and the requests.
///
/// `unasked` is the prune after a fetch: it may ask for no password.
pub fn lfs_prune(root: &str, keep_days: u32, unasked: bool) -> AppResult<String> {
    if super::hidden_autostash::changes_set_aside_anywhere(root) {
        let end_it = if crate::git::gitdir::detect_operation(Path::new(root)).is_some() {
            " Continue or Abort it first."
        } else {
            ""
        };
        return Err(AppError::Refused(format!(
            "Nothing was pruned: a merge, a pull or a rebase that stopped has uncommitted changes \
             set aside, and their Git LFS files may be only here.{end_it}"
        )));
    }
    let env = git_exec(root, &["lfs", "env"])?;
    let setting = |args: &[&str]| {
        git_exec(root, &[&["config"], args].concat())
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    let remote = setting(&["--get", "lfs.pruneremotetocheck"]).unwrap_or_else(|| "origin".into());
    let agents = r"^lfs\.(.*\.)?standalonetransferagent$";
    let agents = git_exec(root, &["config", "-z", "--get-regexp", agents]).unwrap_or_default();
    let agent = lfs_address(&env, &remote).and_then(|url| agent_for(&agents, url));
    if let Some(why) = why_no_server_answers(&env, &remote, agent.as_deref()) {
        return Err(AppError::Refused(format!("Nothing was pruned: {why}")));
    }
    let refs_days = format!("lfs.fetchrecentrefsdays={keep_days}");
    let commits_days = format!("lfs.fetchrecentcommitsdays={keep_days}");
    let args = [
        "-c",
        &refs_days,
        "-c",
        &commits_days,
        "-c",
        "lfs.pruneoffsetdays=0",
        "lfs",
        "prune",
        "--verify-remote",
        "--verify-unreachable",
        "--when-unverified=continue",
    ];
    if unasked {
        crate::git::exec::git_exec_without_prompts(root, &args)
    } else {
        git_exec(root, &args)
    }
}

/// Where the files of `remote` are kept, as `git lfs env` prints it.
fn lfs_address<'a>(env: &'a str, remote: &str) -> Option<&'a str> {
    let endpoint = |name: &str| {
        env.lines()
            .find_map(|line| line.trim().strip_prefix(name)?.strip_prefix('='))
            .map(|address| address.split(" (auth=").next().unwrap_or(address).trim())
    };
    endpoint(&format!("Endpoint ({remote})"))
        .or_else(|| endpoint("Endpoint"))
        .filter(|address| !address.is_empty())
}

/// The standalone transfer agent git-lfs may use for `address`, of those `git config -z` lists: one for every
/// address, or one for an address of the same host, whatever its path (git-lfs has rules of its own for
/// which it takes).
fn agent_for(listed: &str, address: &str) -> Option<String> {
    let host = |url: &str| {
        let after = url.split_once("://").map_or(url, |(_, after)| after);
        let host = after.split(['/', '?', '#']).next().unwrap_or(after);
        let host = host.rsplit('@').next().unwrap_or(host);
        host.split(':').next().unwrap_or(host).to_ascii_lowercase()
    };
    listed
        .split('\0')
        .filter_map(|entry| entry.split_once('\n'))
        .find(|(key, value)| {
            let of = key
                .strip_prefix("lfs.")
                .and_then(|key| key.strip_suffix("standalonetransferagent"));
            // `lfs.standalonetransferagent` has no address.
            !value.is_empty()
                && of.is_some_and(|url| {
                    url.is_empty() || host(url.trim_end_matches('.')) == host(address)
                })
        })
        .map(|(_, agent)| agent.to_string())
}

/// Why a prune can't ask a server for each object before it deletes it, from what `git lfs env` prints,
/// the remote the prune asks and the standalone transfer agent set, if any: git-lfs before 3.5 can't ask
/// for those no branch reaches; for a remote on disk, or with an agent of its own, it takes every one for
/// there, and deletes it.
fn why_no_server_answers(env: &str, remote: &str, agent: Option<&str>) -> Option<String> {
    let version = env
        .split_whitespace()
        .find_map(|word| word.strip_prefix("git-lfs/"))
        .unwrap_or_default();
    let mut numbers = version
        .split(|c: char| !c.is_ascii_digit())
        .map(|number| number.parse::<u32>().unwrap_or(0));
    let version_read = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
    if version_read < (3, 5) {
        let this = if version.is_empty() {
            String::new()
        } else {
            format!("; this is {version}")
        };
        return Some(format!(
            "Git LFS 3.5 or newer is needed, which asks the server for each file before deleting the copy \
             here{this}."
        ));
    }
    let address = lfs_address(env, remote);
    let on_disk = address.is_some_and(|address| {
        !["http://", "https://", "ssh://"]
            .iter()
            .any(|scheme| address.starts_with(scheme))
    });
    if on_disk {
        return Some(format!(
            "'{remote}' is a folder, not a server, and Git LFS deletes files without checking that a \
             folder has them."
        ));
    }
    if let Some(agent) = agent {
        return Some(format!(
            "the files go through '{agent}' (lfs.standalonetransferagent), and Git LFS deletes them without \
             checking that it has them."
        ));
    }
    if address.is_none() {
        return Some(format!(
            "no Git LFS server is known for '{remote}', so nothing can say which files it has."
        ));
    }
    None
}

pub fn lfs_pull(root: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "pull"])
}

pub fn lfs_fetch_all(root: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "fetch", "--all"])
}
