//! Locates a repository's Git directories and fingerprints its history from the filesystem,
//! so the periodic refresh can tell whether refs moved without starting a `git` process.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

thread_local! {
    static PROBES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Runs one filesystem call, counted in [`probes_on_this_thread`].
pub(crate) fn probe<T>(call: impl FnOnce() -> T) -> T {
    PROBES.with(|probes| probes.set(probes.get() + 1));
    call()
}

/// How many filesystem calls this thread has made through [`probe`]: those of
/// [`resolve_git_dirs`] and of the configuration checks of the in-process reads.
pub(crate) fn probes_on_this_thread() -> u64 {
    PROBES.with(std::cell::Cell::get)
}

/// Gives `each` the entries of `folder`, with their kind. `true` when they are all git can find
/// there: a folder that is not there has none, nor has one git cannot go into either (another
/// user's). `false` when there may be more. One listing; one `lstat` more when it fails.
pub(crate) fn list_folder(
    folder: &Path,
    mut each: impl FnMut(&fs::DirEntry, fs::FileType),
) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound, PermissionDenied};
    let gone = |error: &std::io::Error| matches!(error.kind(), NotFound | NotADirectory);
    let mut whole = true;
    match probe(|| fs::read_dir(folder)) {
        Ok(entries) => {
            for entry in entries {
                let Ok(entry) = entry else {
                    // The next one may be the same error, for good.
                    whole = false;
                    break;
                };
                match entry.file_type() {
                    Ok(kind) => each(&entry, kind),
                    Err(error) => whole &= gone(&error),
                }
            }
        }
        Err(error) => whole = gone(&error),
    }
    // Windows lets a program through a folder it may not list.
    whole
        || (cfg!(unix)
            && probe(|| fs::symlink_metadata(folder.join(".git")))
                .is_err_and(|error| error.kind() == PermissionDenied))
}

/// The directories Git uses for one working tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitDirs {
    /// Per-worktree directory: `HEAD`, `index`, `MERGE_HEAD`, `rebase-merge/`, ...
    pub git_dir: PathBuf,
    /// Shared directory: `refs/`, `packed-refs`, `logs/refs/stash`, `config`.
    /// Equal to `git_dir` except in linked worktrees.
    pub common_dir: PathBuf,
}

/// The most a small file of a Git directory (a `.git` file, `commondir`, `HEAD`, a `config`) is
/// read for: git's own limit for a `.git` file (`read_gitfile_gently`), 1 MiB.
pub(crate) const SMALL_FILE_LIMIT: u64 = 1 << 20;

/// The text of a small file of a Git directory, when it is a regular file of at most
/// [`SMALL_FILE_LIMIT`] bytes in UTF-8 ([`crate::contained::read_small_file`]): a FIFO is never
/// waited on, a device never read.
pub(crate) fn read_small_text(path: &Path) -> Option<String> {
    crate::contained::read_small_file(path, SMALL_FILE_LIMIT)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
}

/// The most a file of a stopped operation is read for: the list of a rebase of some 150 000 commits.
pub(crate) const STATE_FILE_LIMIT: u64 = 16 << 20;

/// The most a file that grows with the repository is read for.
pub(crate) const LONG_FILE_LIMIT: u64 = 1 << 30;

/// The bytes of a file git, or CtrlGit, keeps in a Git directory (a list, a message, an id), when it is
/// a regular file of at most [`STATE_FILE_LIMIT`]: nothing else is waited on or read whole. As
/// [`std::fs::read`] otherwise.
pub(crate) fn state_bytes(path: &Path) -> std::io::Result<Vec<u8>> {
    bytes_within(path, STATE_FILE_LIMIT)
}

/// [`state_bytes`] of a file that may be large in an ordinary repository (`packed-refs`, `FETCH_HEAD`,
/// the index, a patch): at most [`LONG_FILE_LIMIT`].
pub(crate) fn regular_bytes(path: &Path) -> std::io::Result<Vec<u8>> {
    bytes_within(path, LONG_FILE_LIMIT)
}

fn bytes_within(path: &Path, limit: u64) -> std::io::Result<Vec<u8>> {
    use crate::contained::Refusal;
    crate::contained::read_small_file(path, limit).map_err(|refusal| match refusal {
        Refusal::Missing => std::io::ErrorKind::NotFound.into(),
        refusal => std::io::Error::other(refusal.why()),
    })
}

/// [`state_bytes`] as text, as [`std::fs::read_to_string`].
pub(crate) fn state_text(path: &Path) -> std::io::Result<String> {
    String::from_utf8(state_bytes(path)?)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
}

/// What stands in [`list_text`] for a byte that is not UTF-8: a character of a private range, this plus the
/// byte.
const NOT_UTF_8: u32 = 0xF700;

fn byte_not_utf_8(c: char) -> Option<u8> {
    let byte = u32::from(c).checked_sub(NOT_UTF_8)?;
    u8::try_from(byte).ok().filter(|byte| !byte.is_ascii())
}

/// The text of a list of steps (`done`, a todo list). A commit's subject may be in another encoding, which
/// git writes as it is: each byte of it that is not UTF-8 is a character of its own
/// ([`NOT_UTF_8`]), and [`list_bytes`] gives the bytes back.
pub(crate) fn list_text(path: &Path) -> std::io::Result<String> {
    Ok(text_of_a_list(state_bytes(path)?))
}

fn text_of_a_list(bytes: Vec<u8>) -> String {
    let mut text = String::with_capacity(bytes.len());
    let stands_for = |byte: &u8| char::from_u32(NOT_UTF_8 + u32::from(*byte)).unwrap_or_default();
    for part in bytes.utf8_chunks() {
        for c in part.valid().chars() {
            // One of that range already: its bytes, not to be taken for another.
            if byte_not_utf_8(c).is_some() {
                let mut utf_8 = [0; 4];
                text.extend(c.encode_utf8(&mut utf_8).as_bytes().iter().map(stands_for));
            } else {
                text.push(c);
            }
        }
        text.extend(part.invalid().iter().map(stands_for));
    }
    text
}

/// The bytes of `text`, made of parts of what [`list_text`] gave, of one list or more.
pub(crate) fn list_bytes(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    for c in text.chars() {
        match byte_not_utf_8(c) {
            Some(byte) => bytes.push(byte),
            None => bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    bytes
}

/// Whether a read of the file with this metadata may never end: a FIFO without a writer, a device but
/// the null one (which some have in the place of `info/exclude`). Windows has none among its files.
fn may_never_end(meta: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        let kind = meta.file_type();
        let is_null = || fs::metadata("/dev/null").is_ok_and(|null| null.rdev() == meta.rdev());
        kind.is_fifo() || kind.is_block_device() || (kind.is_char_device() && !is_null())
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

/// Refuses to read the repository at `root` while a file that git, and the in-process reads, open first
/// of all in its Git folder may never end ([`may_never_end`]). A few `stat`s and a read of `HEAD`; none
/// on Windows.
pub(crate) fn refuse_a_file_never_read(root: &Path) -> crate::AppResult<()> {
    if cfg!(not(unix)) {
        return Ok(());
    }
    let Some(dirs) = resolve_git_dirs(root) else {
        return Ok(());
    };
    first_never_read(&dirs).map_or(Ok(()), |file| Err(never_read(&file)))
}

fn never_ends(file: &Path) -> bool {
    fs::metadata(file).is_ok_and(|meta| may_never_end(&meta))
}

fn first_never_read(dirs: &GitDirs) -> Option<PathBuf> {
    let own = [
        "HEAD",
        "index",
        "config.worktree",
        "info/sparse-checkout",
        "logs/HEAD",
    ];
    // `HEAD` is the main working tree's there, which the list of worktrees shows.
    let shared = [
        "HEAD",
        "config",
        "packed-refs",
        "shallow",
        "commondir",
        "info/exclude",
        "info/attributes",
        "info/grafts",
        "objects/info/alternates",
        "logs/refs/stash",
    ];
    let own = own.iter().map(|name| dirs.git_dir.join(name));
    let shared = shared.iter().map(|name| dirs.common_dir.join(name));
    own.chain(shared)
        .find(|file| never_ends(file))
        .or_else(|| {
            let head = read_small_text(&dirs.git_dir.join("HEAD"))?;
            let branch = head.strip_prefix("ref:")?.trim();
            // Its log says what was rewritten here.
            let files = [branch.into(), Path::new("logs").join(branch)];
            let mut files = files
                .map(|file: PathBuf| dirs.common_dir.join(file))
                .into_iter();
            files.find(|file| never_ends(file))
        })
        .or_else(|| table_never_read(&dirs.git_dir))
        .or_else(|| {
            (dirs.common_dir != dirs.git_dir)
                .then(|| table_never_read(&dirs.common_dir))
                .flatten()
        })
}

/// Where Git directory `git_dir` keeps its references in a reftable, its list or a table the list names
/// that may never end.
fn table_never_read(git_dir: &Path) -> Option<PathBuf> {
    let list = super::reftable::list_of_tables(git_dir);
    if never_ends(&list) {
        return Some(list);
    }
    let mut tables = super::reftable::table_files(git_dir).into_iter();
    tables.find(|table| never_ends(table))
}

/// [`refuse_a_file_never_read`] for git started in the Git directory `git_dir` itself, for its references
/// in a reftable. None on Windows.
pub(crate) fn refuse_a_table_never_read(git_dir: &Path) -> crate::AppResult<()> {
    if cfg!(not(unix)) {
        return Ok(());
    }
    table_never_read(git_dir).map_or(Ok(()), |file| Err(never_read(&file)))
}

/// [`refuse_a_file_never_read`] for the files its settings name, the linked worktrees of the repository at `root`
/// and the Git folders of its submodules kept in its own (`modules/`), which git reads too: as the repository opens, not at each
/// refresh. None on Windows.
pub(crate) fn refuse_a_file_never_read_inside(root: &Path) -> crate::AppResult<()> {
    if cfg!(not(unix)) {
        return Ok(());
    }
    let Some(dirs) = resolve_git_dirs(root) else {
        return Ok(());
    };
    // Those the settings name, as git reads them: from the working tree.
    for key in ["core.excludesFile", "core.attributesFile"] {
        let at = root.to_string_lossy();
        let named = super::inproc::config_strings(&at, key).or_else(|_| {
            super::exec::git_exec(root, &["config", "--get-all", key])
                .map(|all| all.lines().map(str::to_string).collect::<Vec<_>>())
        });
        for file in named.unwrap_or_default() {
            let file = file.strip_prefix(":(optional)").unwrap_or(&file);
            let file = root.join(crate::ssh::expand_home(file));
            if never_ends(&file) {
                return Err(never_read(&file));
            }
        }
    }
    let common = &dirs.common_dir;
    let folders_in = |folder: &Path| {
        let mut found = Vec::new();
        list_folder(folder, |entry, kind| {
            if kind.is_dir() {
                found.push(entry.path());
            }
        });
        found
    };
    for worktree in folders_in(&common.join("worktrees")) {
        let files = ["HEAD", "gitdir", "commondir"].map(|name| worktree.join(name));
        if let Some(file) = files.iter().find(|file| never_ends(file)) {
            return Err(never_read(file));
        }
        refuse_a_table_never_read(&worktree)?;
    }
    let mut left = folders_in(&common.join("modules"));
    if dirs.git_dir != *common {
        left.extend(folders_in(&dirs.git_dir.join("modules")));
    }
    while let Some(folder) = left.pop() {
        // A folder of the submodule's name (`libs/a`), or its Git folder.
        if fs::symlink_metadata(folder.join("HEAD")).is_err() {
            left.extend(folders_in(&folder));
            continue;
        }
        left.extend(folders_in(&folder.join("modules")));
        let dirs = GitDirs {
            git_dir: folder.clone(),
            common_dir: folder,
        };
        if let Some(file) = first_never_read(&dirs) {
            return Err(never_read(&file));
        }
    }
    Ok(())
}

/// Why nothing is read in the repository `file` belongs to ([`refuse_a_file_never_read`]).
fn never_read(file: &Path) -> crate::AppError {
    crate::AppError::Refused(format!(
        "This repository can't be read: '{}' is not a regular file.",
        file.display()
    ))
}

/// `text`, a line of one of git's state files (`rebase-merge/onto`, `MERGE_AUTOSTASH`), as the full
/// object id git writes there; `None` for anything else. What these files hold goes on to git as a
/// revision: nothing but an id is taken from them.
pub(crate) fn object_id(text: &str) -> Option<String> {
    let id = text.trim();
    super::inproc_cache::is_object_id(id).then(|| id.to_string())
}

/// [`object_id`] of the file at `path`: one that holds something else is as one that is not there.
pub(crate) fn id_in_file(path: &Path) -> Option<String> {
    object_id(&read_small_text(path)?)
}

/// Writes `content` in the file `name` that CtrlGit keeps for itself in the Git directory `git_dir`
/// (`ctrlgit/remote-tags`). A link in its place, or in the place of a folder of `name`, is replaced,
/// never written through; `git_dir` itself may be one.
pub(crate) fn write_own_file(git_dir: &Path, name: &str, content: &str) -> std::io::Result<()> {
    let mut path = git_dir.to_path_buf();
    let mut parts = name.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_symlink()) {
            // On Windows a link to a folder goes as a folder does.
            std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir(&path))?;
        }
        if parts.peek().is_some() {
            std::fs::create_dir_all(&path)?;
        }
    }
    std::fs::write(path, content)
}

/// Whether `word` is an object id as a todo list has it, abbreviated or not (git abbreviates to no
/// fewer than 4 digits).
pub(crate) fn is_id_of_a_list(word: &str) -> bool {
    (4..=64).contains(&word.len()) && word.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// `text` without the line breaks at its end (`\n`, `\r`), as git drops them from a `.git` file
/// and from `commondir`: spaces stay, git keeps them in the path.
fn git_line(text: &str) -> &str {
    text.trim_end_matches(['\n', '\r'])
}

/// Resolves `<root>/.git`, following a `gitdir:` file (linked worktrees, submodules) and a
/// `commondir` file. Returns `None` when `root` is not the top of a working tree. A `.git` that is
/// neither a folder nor a regular file (a FIFO, a device) is no repository, as for git.
pub fn resolve_git_dirs(root: &Path) -> Option<GitDirs> {
    resolve_git_dirs_with(root, None)
}

/// [`resolve_git_dirs`], told already that `<root>/.git` is a folder (`Some(true)`, from an
/// `lstat` that found a folder and not a link to one) when the caller looked at it: one probe
/// less.
fn resolve_git_dirs_with(root: &Path, dot_git_is_dir: Option<bool>) -> Option<GitDirs> {
    let dot_git = root.join(".git");
    let git_dir = if dot_git_is_dir.unwrap_or_else(|| probe(|| dot_git.is_dir())) {
        dot_git
    } else {
        let content = probe(|| read_small_text(&dot_git))?;
        // As git reads it (`read_gitfile_gently`): `gitdir: ` then the path, only the line
        // breaks at its end dropped. A space git keeps is part of the path: trimmed, the path
        // named another (harmless) Git folder than git's (counter-review of phase 5b).
        let target = PathBuf::from(git_line(content.strip_prefix("gitdir: ")?));
        let target = if target.is_relative() {
            root.join(target)
        } else {
            target
        };
        probe(|| target.canonicalize()).ok()?
    };

    let common_dir = match probe(|| read_small_text(&git_dir.join("commondir"))) {
        Some(content) => {
            // As git reads it (`get_common_dir_noenv`): only the line breaks at its end dropped.
            let common = PathBuf::from(git_line(&content));
            let common = if common.is_relative() {
                git_dir.join(common)
            } else {
                common
            };
            probe(|| common.canonicalize()).unwrap_or(common)
        }
        None => git_dir.clone(),
    };

    Some(GitDirs {
        git_dir,
        common_dir,
    })
}

/// Whether the Git folder of the working tree at `root` is reached through `/proc`: its `.git`
/// (a link, or the folder a `.git` file names), its `commondir` (the folder it names, or the file
/// itself), or the `config`, `config.worktree`, `hooks`, `modules`, `branches` or `remotes` of
/// either folder. `/proc/self/cwd` is the folder each program started in, so what CtrlGit reads
/// there is not what the git it starts uses (the 0.34 plan, phase 8). A few `lstat` per folder on
/// the way, and none but on Linux, where `/proc` is.
pub(crate) fn goes_through_proc(root: &Path) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let dot_git = root.join(".git");
    if leads_through_proc(&dot_git) {
        return true;
    }
    let mut git_dir = dot_git;
    if let Some(content) = probe(|| read_small_text(&git_dir))
        && let Some(target) = content.strip_prefix("gitdir: ")
    {
        // `join` keeps an absolute target as it is.
        git_dir = root.join(git_line(target));
        if leads_through_proc(&git_dir) {
            return true;
        }
    }
    git_folder_goes_through_proc(&git_dir)
}

/// What [`git_folder_goes_through_proc`] looks at in a Git folder: where git reads what it runs
/// (`branches/` and `remotes/` hold remotes, as git kept them before its settings).
const THROUGH_PROC_LOOKED_AT: [&str; 7] = [
    "commondir",
    "config",
    "config.worktree",
    "hooks",
    "modules",
    "branches",
    "remotes",
];

/// [`goes_through_proc`] for the Git folder `git_dir` itself, the way to it apart.
pub(crate) fn git_folder_goes_through_proc(git_dir: &Path) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let common_dir = probe(|| read_small_text(&git_dir.join("commondir")))
        .map(|content| git_dir.join(git_line(&content)));
    std::iter::once(git_dir)
        .chain(common_dir.as_deref())
        .any(|folder| {
            // The way to the folder once, then only the names that are links: there may be
            // hundreds of submodules.
            leads_through_proc(folder)
                || THROUGH_PROC_LOOKED_AT
                    .iter()
                    .map(|name| folder.join(name))
                    .any(|path| {
                        probe(|| std::fs::read_link(&path)).is_ok() && leads_through_proc(&path)
                    })
        })
}

/// Whether the system goes through `/proc` to reach `path`: every link on the way followed one
/// step at a time, which `canonicalize` does not tell (it gives where they lead for this
/// program).
pub(crate) fn leads_through_proc(path: &Path) -> bool {
    cfg!(target_os = "linux") && goes_by(path, |at, _| at == Path::new("/proc"))
}

/// Whether the way to `path` passes a place `stop` says yes to, every link followed one step at a
/// time: `stop` is also told whether a link leads there, or is there. Yes also past as many links
/// as the system follows (`ELOOP` past them): the answer that asks, as git, started inside the
/// repository, has fewer of them to follow.
fn goes_by(path: &Path, stop: impl Fn(&Path, bool) -> bool) -> bool {
    use std::path::Component;
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    let parts = |path: &Path| -> Vec<std::ffi::OsString> {
        path.components()
            .rev()
            .map(|part| part.as_os_str().to_os_string())
            .collect()
    };
    let mut at = PathBuf::new();
    let mut left = parts(&path);
    const MOST_LINKS: usize = 40;
    let mut links = MOST_LINKS;
    while let Some(part) = left.pop() {
        match Path::new(&part).components().next() {
            Some(Component::ParentDir) => {
                at.pop();
            }
            // A link written `./x`: from the folder it is in.
            Some(Component::CurDir) => {}
            Some(Component::Normal(name)) => {
                at.push(name);
                let target = probe(|| std::fs::read_link(&at)).ok();
                if stop(&at, target.is_some() || links < MOST_LINKS) {
                    return true;
                }
                if let Some(target) = target {
                    if links == 0 {
                        return true;
                    }
                    links -= 1;
                    at.pop();
                    left.extend(parts(&target));
                }
            }
            // The root (and a drive, on Windows): an absolute link starts again from it.
            Some(root) => at.push(root.as_os_str()),
            None => {}
        }
    }
    false
}

/// The working trees a checkout writes in, canonical: what git reads there in a repository's name
/// can change after CtrlGit looked at it.
pub(crate) struct CheckedOut {
    /// Those of the repositories read.
    own: Vec<PathBuf>,
    /// The repository's Git folders, canonical.
    git_folders: Vec<PathBuf>,
    /// The linked worktrees, read when there is a link to look at; `None` when there may be more
    /// than the ones listed.
    linked: std::cell::OnceCell<Option<Vec<PathBuf>>>,
}

impl CheckedOut {
    /// The trees `trees`, and those that share the Git folder of `dirs`: the main working tree (the
    /// folder its common `.git` is in) and the linked worktrees.
    pub(crate) fn new<'a>(dirs: &GitDirs, trees: impl IntoIterator<Item = &'a Path>) -> Self {
        let common = canonical(&dirs.common_dir);
        let main = common
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(".git"))
            .then(|| common.parent())
            .flatten();
        Self {
            own: trees
                .into_iter()
                .map(canonical)
                .chain(main.map(Path::to_path_buf))
                .collect(),
            git_folders: if dirs.git_dir == dirs.common_dir {
                vec![common]
            } else {
                vec![common, canonical(&dirs.git_dir)]
            },
            linked: std::cell::OnceCell::new(),
        }
    }

    /// The linked worktrees of the repository: the folders the `gitdir` files of `worktrees/` name;
    /// `None` when `worktrees/` cannot be listed.
    fn linked(&self) -> Option<&[PathBuf]> {
        self.linked
            .get_or_init(|| {
                let mut linked = Vec::new();
                let common = self.git_folders.first()?;
                let whole = list_folder(&common.join("worktrees"), |entry, _| {
                    let gitdir = probe(|| read_small_text(&entry.path().join("gitdir")));
                    // Relative with `worktree.useRelativePaths`: to the folder of that file.
                    let dot_git = gitdir.map(|dot_git| entry.path().join(git_line(&dot_git)));
                    linked.extend(dot_git.and_then(|dot_git| dot_git.parent().map(canonical)));
                });
                whole.then_some(linked)
            })
            .as_deref()
    }

    /// Whether `path` is in a linked worktree, as [`Self::in_a_tree`] tells it; every path may be
    /// when they are not all known.
    fn in_a_linked_tree(&self, path: &Path) -> bool {
        self.linked()
            .is_none_or(|linked| Self::in_a_tree(linked.iter(), path))
    }

    /// Whether a checkout can write at `path`: in one of `trees`, but in no `.git`, a name git
    /// never writes.
    fn in_a_tree<'a>(mut trees: impl Iterator<Item = &'a PathBuf>, path: &Path) -> bool {
        let path = plain(path);
        trees.any(|tree| {
            path.strip_prefix(plain(tree)).is_ok_and(|inside| {
                inside.components().next().is_some()
                    && !inside
                        .components()
                        .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"))
            })
        })
    }

    /// Whether a checkout can write at `path`, in any of the trees.
    fn holds(&self, path: &Path) -> bool {
        Self::in_a_tree(self.own.iter(), path) || self.in_a_linked_tree(path)
    }

    /// Whether a checkout can write in the Git folder itself: one kept in a working tree under
    /// another name than `.git`. The linked worktrees are read only for a folder with another
    /// name, which few repositories have.
    pub(crate) fn writes_in_the_git_folder(&self) -> bool {
        self.git_folders.iter().any(|folder| {
            Self::in_a_tree(self.own.iter(), folder)
                || (!folder
                    .components()
                    .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"))
                    && self.in_a_linked_tree(folder))
        })
    }

    /// Whether a checkout can change what the link at `path` leads to: its way goes by one of the
    /// trees, or there is nothing at its end now.
    pub(crate) fn changes(&self, path: &Path) -> bool {
        match probe(|| path.canonicalize()) {
            Err(_) => true,
            Ok(end) => {
                self.holds(&end)
                    || path
                        .parent()
                        .zip(path.file_name())
                        .is_some_and(|(folder, name)| {
                            self.changes_the_way(&canonical(folder).join(name))
                        })
            }
        }
    }

    /// Whether a link on the way to `path` is in one of the trees, or leads by one.
    fn changes_the_way(&self, path: &Path) -> bool {
        goes_by(path, |at, linked| linked && self.holds(at))
    }

    /// Whether a checkout can change which Git folder the working tree at `root` has: its `.git`
    /// is a link to one of the trees or goes by one, or a link in them is on the way its `.git`
    /// file or the `commondir` of its Git folder names.
    pub(crate) fn changes_the_way_to_git(&self, root: &Path, dirs: &GitDirs) -> bool {
        let dot_git = root.join(".git");
        let is_link = probe(|| std::fs::read_link(&dot_git)).is_ok();
        if is_link && self.changes(&dot_git) {
            return true;
        }
        let named = probe(|| read_small_text(&dot_git)).and_then(|content| {
            let target = content.strip_prefix("gitdir: ")?;
            Some(from_folder(canonical(root), git_line(target)))
        });
        let common = (dirs.git_dir != dirs.common_dir)
            .then(|| probe(|| read_small_text(&dirs.git_dir.join("commondir"))))
            .flatten()
            .map(|content| from_folder(canonical(&dirs.git_dir), git_line(&content)));
        named
            .into_iter()
            .chain(common)
            .any(|path| !has_no_link(&path) && self.changes_the_way(&path))
    }

    /// The entries of the Git folders of `dirs` git reads what it runs from
    /// ([`THROUGH_PROC_LOOKED_AT`]) that are links a checkout can change, or a link to another
    /// entry of a Git folder of the repository, where git writes files of its own (`MERGE_MSG`: a
    /// commit's message). One listing per folder.
    pub(crate) fn links_in(&self, dirs: &GitDirs) -> Vec<String> {
        let shared = (dirs.common_dir != dirs.git_dir).then_some(&dirs.common_dir);
        let in_the_git_folder = |path: &Path| {
            probe(|| path.canonicalize()).is_ok_and(|end| {
                self.git_folders
                    .iter()
                    .any(|folder| plain(&end).starts_with(plain(folder)))
            })
        };
        let mut found = Vec::new();
        for folder in std::iter::once(&dirs.git_dir).chain(shared) {
            let mut look_at = |name: String| {
                let path = folder.join(&name);
                if self.changes(&path) || in_the_git_folder(&path) {
                    found.push(name);
                }
            };
            let whole = list_folder(folder, |entry, kind| {
                if kind.is_symlink()
                    && let Ok(name) = entry.file_name().into_string()
                    && THROUGH_PROC_LOOKED_AT
                        .iter()
                        .any(|looked_at| name.eq_ignore_ascii_case(looked_at))
                {
                    look_at(name);
                }
            });
            if !whole {
                // By name, then.
                THROUGH_PROC_LOOKED_AT
                    .iter()
                    .filter(|name| probe(|| std::fs::read_link(folder.join(name))).is_ok())
                    .for_each(|name| look_at((*name).to_string()));
            }
        }
        found
    }
}

/// The path `target` names from `folder`, a canonical one: each `..` it starts with is a folder
/// above, which no link changes.
fn from_folder(mut folder: PathBuf, target: &str) -> PathBuf {
    use std::path::Component;
    let mut parts = Path::new(target).components();
    let mut rest = parts.as_path();
    while let Some(part @ (Component::CurDir | Component::ParentDir)) = parts.next() {
        if part == Component::ParentDir {
            folder.pop();
        }
        rest = parts.as_path();
    }
    folder.join(rest)
}

/// Whether no part of `path` is a link, asked of the system at once: one file opened, where
/// looking at every folder on the way opens them all (600 submodules, an antivirus). Not for a
/// path with a `..` in it, which a canonical one never has.
fn has_no_link(path: &Path) -> bool {
    probe(|| path.canonicalize()).is_ok_and(|end| plain(&end) == plain(path))
}

/// `path` without Windows' `\\?\` prefix: a canonical path has it, a link's target has not.
fn plain(path: &Path) -> PathBuf {
    if !cfg!(windows) {
        return path.to_path_buf();
    }
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => PathBuf::from(format!(r"\\{share}")),
        None => PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text)),
    }
}

/// `path` canonical, or as it is when it leads nowhere.
fn canonical(path: &Path) -> PathBuf {
    probe(|| path.canonicalize()).unwrap_or_else(|_| path.to_path_buf())
}

/// Whether `<git_dir>/commondir` is there but [`resolve_git_dirs`] did not read it (larger than
/// [`SMALL_FILE_LIMIT`], not UTF-8, not a regular file), and so took `git_dir` for the common
/// directory, which git does not: git reads `commondir` whole whatever its size
/// (`get_common_dir_noenv`, `strbuf_read_file`) and uses the folder it names, its hooks and its
/// settings included. A reader that decides from the common directory what git runs (the trust
/// check) counts this as not read, so not safe (code review 2026-11-26, merge of wave 1, U1). One
/// `stat` (git's `file_exists`, links followed), and a FIFO is never opened; a second look only
/// when the file is there.
pub fn common_dir_unread(git_dir: &Path) -> bool {
    let commondir = git_dir.join("commondir");
    probe(|| commondir.exists()) && probe(|| read_small_text(&commondir)).is_none()
}

/// The sizes and times of the files that change the parents git sees: where a shallow clone ends,
/// and the old `info/grafts`.
pub(crate) fn cuts_stamp(root: &Path) -> Option<[Option<(u64, Option<SystemTime>)>; 2]> {
    let common = resolve_git_dirs(root)?.common_dir;
    Some(["shallow", "info/grafts"].map(|file| {
        let meta = std::fs::metadata(common.join(file)).ok()?;
        Some((meta.len(), meta.modified().ok()))
    }))
}

/// [`cuts_stamp`] and the objects replaced, in a number: another one, and git gives another history
/// for the same references.
pub(crate) fn cuts_of(root: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut stamp = DefaultHasher::new();
    cuts_stamp(Path::new(root)).hash(&mut stamp);
    match crate::git::inproc_state::replaced(root) {
        Ok(replaced) => replaced.hash(&mut stamp),
        // Where only git reads the references, those kept in files.
        Err(_) => {
            let common = resolve_git_dirs(Path::new(root)).map(|dirs| dirs.common_dir);
            let files = common.and_then(|dir| std::fs::read_dir(dir.join("refs/replace")).ok());
            let mut names: Vec<_> = (files.into_iter().flatten().flatten())
                .map(|file| file.file_name())
                .collect();
            names.sort();
            names.hash(&mut stamp);
        }
    }
    stamp.finish()
}

/// Hashes everything that changes when history or refs change: `HEAD`, every loose ref,
/// `packed-refs`, the stash reflog, the repository config, where a shallow clone stops and the cached remote tag list. Loose refs and the other
/// files contribute their size and modification time, so no file is read except `HEAD`.
pub fn history_fingerprint(root: &Path) -> Option<u64> {
    history_fingerprint_in(&resolve_git_dirs(root)?)
}

/// [`history_fingerprint`] and [`detect_operation`], the Git folder found once: what the refresh
/// reads of each submodule every few seconds.
pub(crate) fn history_and_operation(root: &Path) -> (Option<u64>, Option<String>) {
    match resolve_git_dirs(root) {
        Some(dirs) => {
            let stamps = history_stamps(&dirs, SystemTime::now());
            let in_tables = stamps.as_ref().map(|stamps| stamps.in_tables);
            let operation = known_or_none(&dirs.git_dir, operation_read(&dirs.git_dir, in_tables));
            (stamps.map(|stamps| stamps.hasher.finish()), operation)
        }
        None => (None, None),
    }
}

/// [`history_fingerprint`] for the refresh, which reads the references next: refused when one of them
/// may never end ([`may_never_end`]), as the listing tells.
pub(crate) fn history_to_read(root: &Path) -> crate::AppResult<Option<u64>> {
    let stamps = resolve_git_dirs(root).and_then(|dirs| history_stamps(&dirs, SystemTime::now()));
    match stamps {
        Some(Stamps {
            never_ends: Some(file),
            ..
        }) => Err(never_read(&file)),
        stamps => Ok(stamps.map(|stamps| stamps.hasher.finish())),
    }
}

fn history_fingerprint_in(dirs: &GitDirs) -> Option<u64> {
    history_stamps(dirs, SystemTime::now()).map(|stamps| stamps.hasher.finish())
}

/// [`history_fingerprint`], `None` too while one of its files is so recent that it may change and
/// leave the fingerprint the same ([`may_change_unseen`]): for what must not miss a change.
pub(crate) fn settled_history_fingerprint(root: &Path) -> Option<u64> {
    // Before any file is looked at: what is written from here on is not older.
    let now = SystemTime::now();
    let stamps = history_stamps(&resolve_git_dirs(root)?, now)?;
    (!stamps.recent).then(|| stamps.hasher.finish())
}

fn history_stamps(dirs: &GitDirs, now: SystemTime) -> Option<Stamps> {
    let mut stamps = Stamps {
        hasher: DefaultHasher::new(),
        now,
        recent: false,
        in_tables: false,
        never_ends: None,
    };
    let head =
        crate::contained::read_small_file(&dirs.git_dir.join("HEAD"), SMALL_FILE_LIMIT).ok()?;
    head.hash(&mut stamps.hasher);
    // Gone to a commit and back while it was read, it holds what it held, and its time tells. Not taken for
    // too recent to be trusted, as what it holds is looked at too.
    let stamp = fs::metadata(dirs.git_dir.join("HEAD")).map(|meta| stamp_of(&meta));
    stamp.ok().hash(&mut stamps.hasher);
    // No other file changes with the references there.
    if names_no_branch(&head) {
        super::reftable::tables(&dirs.git_dir).hash(&mut stamps.hasher);
        if dirs.common_dir != dirs.git_dir {
            super::reftable::tables(&dirs.common_dir).hash(&mut stamps.hasher);
        }
        stamps.in_tables = true;
    }
    for file in [
        "packed-refs",
        "logs/refs/stash",
        "config",
        "ctrlgit/remote-tags",
        // Where a shallow clone stops: completed, no reference moves.
        "shallow",
    ] {
        file.hash(&mut stamps.hasher);
        stamps.add_file(&dirs.common_dir.join(file));
    }
    stamps.add_tree(&dirs.common_dir.join("refs"));
    Some(stamps)
}

/// What the list of worktrees shows of one besides where it is: a lock, an operation in progress.
/// git moves `HEAD` first and takes these away after (the lock of a worktree being made, a rebase
/// whose hook still runs): `HEAD` alone would leave them shown.
const SHOWN_OF_A_WORKTREE: [&str; 9] = [
    "locked",
    "rebase-merge",
    "rebase-apply",
    "MERGE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "sequencer",
    "BISECT_START",
    "BISECT_LOG",
];

/// Of those, the files that change with no name coming or going: why it is locked, and the branches a
/// rebase holds. Looked at only when the first part is there.
const CHANGES_IN_A_WORKTREE: [(&str, &str); 6] = [
    ("locked", ""),
    ("rebase-merge", "head-name"),
    ("rebase-merge", "update-refs"),
    ("rebase-apply", "head-name"),
    ("rebase-apply", "rebasing"),
    ("rebase-apply", "applying"),
];

/// What changes when another worktree of the repository at `root` goes to another commit with no
/// branch moving, moves to another folder, is locked, begins or ends an operation, or when one comes
/// or goes: for each, the size and time of `HEAD` and `gitdir` and the names in its Git directory,
/// listed once. The one at `root` is in [`history_fingerprint`].
pub(crate) fn other_worktrees_stamp(root: &Path) -> Option<u64> {
    let dirs = resolve_git_dirs(root)?;
    let mut stamps = Stamps {
        hasher: DefaultHasher::new(),
        now: SystemTime::now(),
        recent: false,
        in_tables: false,
        never_ends: None,
    };
    let entries = fs::read_dir(dirs.common_dir.join("worktrees"));
    let entries = entries.into_iter().flatten().flatten();
    let mut others: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    others.sort();
    others.push(dirs.common_dir);
    for other in others.iter().filter(|other| **other != dirs.git_dir) {
        other.file_name().hash(&mut stamps.hasher);
        let entries = probe(|| fs::read_dir(other))
            .into_iter()
            .flatten()
            .flatten();
        let entries: Vec<_> = entries.map(|entry| (entry.file_name(), entry)).collect();
        // On Windows the listing has their size and time: asking for each opened it, three opens a
        // worktree every few seconds.
        for file in ["HEAD", "gitdir"] {
            let listed = entries.iter().find(|(name, _)| name == file);
            let meta = listed.and_then(|(_, entry)| entry.metadata().ok());
            match meta.filter(|meta| !meta.is_symlink()) {
                Some(meta) => stamps.add(Some(stamp_of(&meta))),
                None if listed.is_some() => stamps.add_file(&other.join(file)),
                None => stamps.add(None),
            }
        }
        let there = |shown: &str| entries.iter().any(|(name, _)| name == shown);
        SHOWN_OF_A_WORKTREE.map(there).hash(&mut stamps.hasher);
        for (name, file) in CHANGES_IN_A_WORKTREE {
            if there(name) {
                let path = other.join(name);
                stamps.add_file(&if file.is_empty() {
                    path
                } else {
                    path.join(file)
                });
            }
        }
        // There `HEAD` is a file that never changes.
        if there("reftable") {
            super::reftable::tables(other).hash(&mut stamps.hasher);
        }
    }
    Some(stamps.hasher.finish())
}

/// Whether `head`, what a `HEAD` file holds, is that of a repository with its references in a reftable.
fn names_no_branch(head: &[u8]) -> bool {
    head.trim_ascii()
        .strip_prefix(b"ref:")
        .is_some_and(|name| name.trim_ascii() == super::reftable::NO_BRANCH.as_bytes())
}

/// The stamps of files, hashed together.
struct Stamps {
    hasher: DefaultHasher,
    /// Before the first was looked at.
    now: SystemTime,
    /// One of them may change and keep its stamp ([`may_change_unseen`]).
    recent: bool,
    /// The references are in a reftable, not in files.
    in_tables: bool,
    /// A reference whose read may never end ([`may_never_end`]).
    never_ends: Option<PathBuf>,
}

impl Stamps {
    fn add_file(&mut self, path: &Path) {
        self.add(fs::metadata(path).ok().map(|meta| stamp_of(&meta)));
    }

    fn add(&mut self, stamp: Option<FileStamp>) {
        let Some(stamp) = stamp else {
            0u8.hash(&mut self.hasher);
            return;
        };
        let (len, modified) = stamp;
        len.hash(&mut self.hasher);
        modified
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|age| age.as_nanos())
            .hash(&mut self.hasher);
        self.recent |= may_change_unseen(&stamp, self.now);
    }

    fn add_tree(&mut self, dir: &Path) {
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
            name.hash(&mut self.hasher);
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                self.add_tree(&path);
            } else {
                // The listing already holds each ref's size and time on Windows; asking for them
                // again opens every loose ref, once per refresh tick.
                match entry.metadata() {
                    Ok(meta) => {
                        let odd = !meta.is_file()
                            && fs::metadata(&path).is_ok_and(|meta| may_never_end(&meta));
                        self.add(Some(stamp_of(&meta)));
                        if odd {
                            self.never_ends = Some(path);
                        }
                    }
                    Err(_) => self.add_file(&path),
                }
            }
        }
    }
}

/// A file's size and modification time.
pub type FileStamp = (u64, Option<SystemTime>);

pub(crate) fn stamp_of(meta: &fs::Metadata) -> FileStamp {
    (meta.len(), meta.modified().ok())
}

/// How far from a file's modification time another write may still leave it the same: the clock
/// files are dated with moves in steps (4 ms on Linux, 16 ms on Windows, 2 s on FAT).
const SAME_TIME: std::time::Duration = std::time::Duration::from_secs(3);

/// Whether a file with this stamp, looked at after `now`, may be written again and keep it: its
/// time is too close to `now` for the next write to have another one. Same size and same time
/// then do not say same content, as for git's "racily clean" index entries. A time further ahead
/// than that is no doubt: the next write takes it back to the clock's.
pub(crate) fn may_change_unseen(stamp: &FileStamp, now: SystemTime) -> bool {
    let Some(modified) = stamp.1 else {
        return true;
    };
    let apart = match now.duration_since(modified) {
        Ok(ago) => ago,
        Err(ahead) => ahead.duration(),
    };
    apart <= SAME_TIME
}

/// The size and modification time of each of `paths` under `root`, in order (`None` for one
/// that can't be read). On Windows each lookup of a single file opens it, and an antivirus
/// inspects every open: thousands of changed files cost a fifth of a second per refresh. A
/// directory listing carries the same data for all its files at once, so files sharing a
/// directory are read from one listing, which stops once it has found them all, and falls
/// back to single lookups when the directory is much larger than what is wanted from it.
pub fn file_stamps<'a>(
    root: &Path,
    paths: impl IntoIterator<Item = &'a str>,
) -> Vec<Option<FileStamp>> {
    file_metadata(root, paths)
        .iter()
        .map(|meta| meta.as_ref().map(stamp_of))
        .collect()
}

/// The metadata [`file_stamps`] reads, read the same way: whether each is a folder comes with
/// it, at no cost.
pub fn file_metadata<'a>(
    root: &Path,
    paths: impl IntoIterator<Item = &'a str>,
) -> Vec<Option<fs::Metadata>> {
    let paths: Vec<&str> = paths.into_iter().collect();
    // A symbolic link's own stamp, as git's `lstat` and the listing below on Windows: never the
    // file it leads to (a link to `\\host\share\x` reached that host at every refresh).
    let single = |path: &str| fs::symlink_metadata(root.join(path)).ok();
    if !cfg!(windows) {
        return paths.iter().map(|path| single(path)).collect();
    }

    let mut stamps: Vec<Option<fs::Metadata>> = vec![None; paths.len()];
    let mut by_dir: std::collections::HashMap<&str, Vec<usize>> = Default::default();
    for (idx, path) in paths.iter().enumerate() {
        let dir = path.rfind('/').map_or("", |slash| &path[..slash]);
        by_dir.entry(dir).or_default().push(idx);
    }
    for (dir, wanted) in by_dir {
        let mut missing: std::collections::HashMap<&str, usize> = wanted
            .iter()
            .map(|&idx| (paths[idx].rsplit('/').next().unwrap_or(paths[idx]), idx))
            .collect();
        // Listing an entry costs a few percent of looking up one file.
        let budget = wanted.len().saturating_mul(16);
        if wanted.len() > 1
            && let Ok(entries) = fs::read_dir(root.join(dir))
        {
            for (seen, entry) in entries.flatten().enumerate() {
                if missing.is_empty() || seen >= budget {
                    break;
                }
                let name = entry.file_name();
                let Some(idx) = name.to_str().and_then(|name| missing.remove(name)) else {
                    continue;
                };
                stamps[idx] = entry.metadata().ok();
            }
        }
        for (_, idx) in missing {
            stamps[idx] = single(paths[idx]);
        }
    }
    stamps
}

/// Reads the branch a working tree has checked out from its `HEAD` file, without running git; with
/// its references in a reftable, git says it ([`super::reftable::own_refs`]).
pub fn read_head_branch(root: &Path) -> Option<String> {
    let dirs = resolve_git_dirs(root)?;
    let head = read_small_text(&dirs.git_dir.join("HEAD"))?;
    if names_no_branch(head.as_bytes())
        && let Some(refs) = super::reftable::own_refs(&dirs.git_dir)
    {
        let branch = refs.ok()?.branch?;
        return branch.strip_prefix("refs/heads/").map(str::to_string);
    }
    head.trim()
        .strip_prefix("ref: refs/heads/")
        .map(str::to_string)
}

/// Whether the working tree at `root` is certainly before its first commit: its `HEAD` names a
/// branch (`ref: refs/heads/…`) that neither a loose ref nor `packed-refs` has. Read from the
/// files, no git started: a few probes, and `packed-refs` read up to that branch when there is
/// one. `false` whenever it can't be told (a reftable repository, a file that can't be read).
pub fn has_no_commit_yet(root: &Path) -> bool {
    has_no_commit_yet_with(root, None)
}

/// [`has_no_commit_yet`], told already whether `<root>/.git` is a folder (`Some(true)`, from an
/// `lstat`: not a link to one), as the listing of nested repositories knows. A repository with a
/// commit on its branch, kept as a loose ref (as git writes it), costs three probes, its `.git`
/// told: `commondir`, `HEAD` and the ref (five before review 2026-11-26, B11, and one more for
/// the `.git`); the reftable check and `packed-refs` come only when the ref is not a file.
pub(crate) fn has_no_commit_yet_with(root: &Path, dot_git_is_dir: Option<bool>) -> bool {
    let Some(dirs) = resolve_git_dirs_with(root, dot_git_is_dir) else {
        return false;
    };
    let Some(head) = probe(|| read_small_text(&dirs.git_dir.join("HEAD"))) else {
        return false;
    };
    // Detached, it names a commit.
    let Some(reference) = head
        .trim()
        .strip_prefix("ref:")
        .map(str::trim)
        .filter(|reference| reference.starts_with("refs/heads/"))
    else {
        return false;
    };
    matches!(
        branch_in_files(&dirs, reference.into()),
        BranchInFiles::Missing
    )
}

/// Where the files of a repository keep a branch ([`branch_in_files`]).
pub(crate) enum BranchInFiles {
    /// Nowhere: it has no commit yet.
    Missing,
    /// In a file of its own, whatever it holds.
    Loose(PathBuf),
    /// In `packed-refs`, with what its line gives as the id.
    Packed(String),
    /// `packed-refs` is there and holds nothing: git always writes a first line in it.
    PackedEmpty,
    /// In a table only git reads.
    Reftable,
    /// This file, which may have it, can't be read, and why: never taken for a missing one.
    Unread(PathBuf, String),
}

/// Looks for `reference` (`refs/heads/main`) in the shared folder of `dirs`, as git does: a file,
/// then `packed-refs`. A folder in the place of the file is none, as for git (`refs/heads/a/`, left
/// empty when `a/b` was deleted). One probe when it has a file of its own.
pub(crate) fn branch_in_files(dirs: &GitDirs, reference: &gix::bstr::BStr) -> BranchInFiles {
    use gix::bstr::ByteSlice;
    use std::io::{BufRead, ErrorKind};
    // The loose ref first: a reftable repository has none (its `HEAD` names `refs/heads/.invalid`,
    // under a `refs/heads` that is a file), so asking it before the reftable folder loses nothing.
    let Ok(name) = gix::path::from_bstr(reference) else {
        let why = "this system can't have a file of the branch's name".to_string();
        return BranchInFiles::Unread(dirs.common_dir.join("refs"), why);
    };
    let loose = dirs.common_dir.join(name);
    match probe(|| fs::symlink_metadata(&loose)) {
        Ok(meta) if !meta.is_dir() => return BranchInFiles::Loose(loose),
        Ok(_) => {}
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
        Err(error) => return BranchInFiles::Unread(loose, error.to_string()),
    }
    if probe(|| dirs.common_dir.join("reftable").exists()) {
        return BranchInFiles::Reftable;
    }
    let packed = dirs.common_dir.join("packed-refs");
    let file = match probe(|| crate::contained::open_regular(&packed, true)) {
        Ok((_, meta)) if meta.len() == 0 => return BranchInFiles::PackedEmpty,
        Ok((file, _)) => file,
        Err(crate::contained::Refusal::Missing) => return BranchInFiles::Missing,
        Err(refusal) => return BranchInFiles::Unread(packed, refusal.why()),
    };
    // Bytes: another branch's name may not be UTF-8.
    for line in std::io::BufReader::new(file).split(b'\n') {
        let line = match line {
            Ok(line) => line,
            Err(error) => return BranchInFiles::Unread(packed, error.to_string()),
        };
        let line = line.trim_ascii_end();
        if let Some(id) = line
            .strip_suffix(reference.as_bytes())
            .and_then(|before| before.strip_suffix(b" "))
        {
            return BranchInFiles::Packed(String::from_utf8_lossy(id).into_owned());
        }
    }
    BranchInFiles::Missing
}

/// Detects an operation in progress (rebase, merge, cherry-pick, revert) from the marker
/// files Git leaves in the worktree's Git directory.
pub fn detect_operation(root: &Path) -> Option<String> {
    operation_in(&resolve_git_dirs(root)?.git_dir)
}

/// [`detect_operation`], with *it can't be read* told apart from *none*: for what would ruin an
/// operation it does not see. Read twice before it says so: on Windows a file being deleted is
/// refused for an instant. None where there is no Git folder: git refuses there by itself.
pub fn operation_or_unread(root: &Path) -> Result<Option<String>, String> {
    let read = || match resolve_git_dirs(root) {
        Some(dirs) => operation_read(&dirs.git_dir, None),
        None => Ok(None),
    };
    read().or_else(|_| {
        std::thread::sleep(std::time::Duration::from_millis(50));
        read()
    })
}

/// [`detect_operation`] of the worktree at `root`, and the local branches a rebase or a bisect in
/// progress there holds ([`held_branches_in`]): the Git directory is found once. What the
/// refresh reads for each worktree but the current one.
pub fn detect_worktree_operation(root: &Path) -> (Option<String>, Vec<crate::types::HeldBranch>) {
    let Some(git_dir) = resolve_git_dirs(root).map(|dirs| dirs.git_dir) else {
        return (None, Vec::new());
    };
    worktree_operation_in(&git_dir)
}

/// [`detect_worktree_operation`] of the worktree whose Git directory is `git_dir`: also for a
/// worktree whose folder is gone (`prunable`), which git still counts until it is pruned.
pub fn worktree_operation_in(git_dir: &Path) -> (Option<String>, Vec<crate::types::HeldBranch>) {
    let operation = operation_in(git_dir);
    let held = held_branches_in(git_dir, operation.as_deref());
    (operation, held)
}

/// The local branches a rebase or a bisect in progress in the worktree whose Git directory is
/// `git_dir` holds, read as git reads them (`prepare_checked_out_branches`,
/// `wt_status_check_rebase`, `wt_status_check_bisect`, `sequencer_get_update_refs_state`):
/// `head-name` of `rebase-merge/` or `rebase-apply/` while `operation` ([`operation_in`]) is a
/// rebase (`git am` holds nothing), the branches of that rebase's `rebase-merge/update-refs`
/// (`--update-refs`: git moves them at its end, and refuses to move or delete them meanwhile, not
/// to check them out), and `BISECT_START` while `BISECT_LOG` is there; all of them, as git
/// counts them (a rebase of `a` started during a bisect started on `b` holds both). A rebase or
/// a bisect started on a detached HEAD holds no branch of its own. One probe more than
/// [`operation_in`] when nothing is in progress, two more during a rebase, never a git process.
pub fn held_branches_in(git_dir: &Path, operation: Option<&str>) -> Vec<crate::types::HeldBranch> {
    use crate::types::{HeldBranch, HeldBy};
    let text_of = |path: PathBuf| probe(|| read_small_text(&path));
    let first_line = |path: PathBuf| {
        let text = text_of(path)?;
        Some(text.lines().next().unwrap_or("").trim().to_string())
    };
    let mut held: Vec<HeldBranch> = Vec::new();
    let mut hold = |name: &str, by: HeldBy| {
        if !name.is_empty() && !held.iter().any(|h| h.name == name) {
            held.push(HeldBranch {
                name: name.to_string(),
                by,
            });
        }
    };
    // Also while a patch begun at one of its stops is the operation shown.
    let rebase = match operation {
        Some("rebase") => true,
        Some("am") => probe(|| git_dir.join("rebase-merge").exists()),
        _ => false,
    };
    if rebase {
        let name = ["rebase-merge/head-name", "rebase-apply/head-name"]
            .into_iter()
            .find_map(|file| first_line(git_dir.join(file)));
        // "detached HEAD" for a rebase of a detached HEAD, which a bisect may have detached: its
        // branch is then still held (git refuses to check it out elsewhere).
        if let Some(name) = name
            .as_deref()
            .and_then(|name| name.strip_prefix("refs/heads/"))
        {
            hold(name, HeldBy::Rebase);
        }
    }
    let bisect = probe(|| git_dir.join("BISECT_LOG").is_file())
        .then(|| first_line(git_dir.join("BISECT_START")))
        .flatten();
    if let Some(start) = bisect {
        let name = start.strip_prefix("refs/heads/").unwrap_or(&start);
        // A bisect started on a detached HEAD wrote its commit.
        let commit = matches!(name.len(), 40 | 64) && name.bytes().all(|b| b.is_ascii_hexdigit());
        if !commit {
            hold(name, HeldBy::Bisect);
        }
    }
    if rebase && let Some(text) = text_of(git_dir.join("rebase-merge/update-refs")) {
        // Three lines a branch: its full name, where it was, where it goes (zeros until then).
        for reference in text.lines().step_by(3) {
            if let Some(name) = reference.trim().strip_prefix("refs/heads/") {
                hold(name, HeldBy::UpdateRefs);
            }
        }
    }
    held
}

/// The local branches a rebase or a bisect in progress holds in the worktrees of the repository
/// whose worktree is at `root` ([`held_branches_in`] of the main Git directory and of each one in
/// its `worktrees/`), with that worktree's folder and whether it is the one at `root`. Read from
/// the Git directories, never from `git worktree list`, which dies on a `locked` file it can't
/// read: a few probes per worktree, never per branch.
pub fn held_branches(root: &Path) -> Vec<(crate::types::HeldBranch, PathBuf, bool)> {
    let Some(dirs) = resolve_git_dirs(root) else {
        return Vec::new();
    };
    let main_folder = if dirs.git_dir == dirs.common_dir {
        root.to_path_buf()
    } else if dirs
        .common_dir
        .file_name()
        .is_some_and(|name| name == ".git")
    {
        dirs.common_dir
            .parent()
            .map_or_else(|| dirs.common_dir.clone(), Path::to_path_buf)
    } else {
        dirs.common_dir.clone()
    };
    // Named as git names it: `common_dir` read from a linked worktree is canonical, `\\?\C:\…`
    // on Windows.
    let main_folder = crate::git::discover::simplify_verbatim_path(main_folder);
    // The folder is read only for a worktree that holds a branch.
    let mut git_dirs = vec![(dirs.common_dir.clone(), Some(main_folder))];
    if let Ok(entries) = probe(|| fs::read_dir(dirs.common_dir.join("worktrees"))) {
        git_dirs.extend(entries.flatten().map(|entry| (entry.path(), None)));
    }
    let here = probe(|| dirs.git_dir.canonicalize()).unwrap_or_else(|_| dirs.git_dir.clone());
    git_dirs
        .into_iter()
        .filter_map(|(git_dir, folder)| {
            let held = held_branches_in(&git_dir, operation_in(&git_dir).as_deref());
            if held.is_empty() {
                return None;
            }
            // `gitdir` names the worktree's `.git` file, relative to `git_dir` with
            // `worktree.useRelativePaths`.
            let folder = folder.or_else(|| {
                let dot_git = PathBuf::from(git_line(&probe(|| {
                    read_small_text(&git_dir.join("gitdir"))
                })?));
                // A relative one is resolved from `git_dir` made real, which is still there:
                // `git worktree list` prints the real path, so a temporary folder behind a link
                // (`/var` on macOS) or a short name (`RUNNER~1` on Windows) must not stay in it.
                let dot_git = if dot_git.is_relative() {
                    probe(|| git_dir.canonicalize())
                        .unwrap_or_else(|_| git_dir.clone())
                        .join(dot_git)
                } else {
                    dot_git
                };
                // A folder gone can't be made canonical: its `..` taken away by hand, as the
                // absolute path `git worktree list` prints.
                let dot_git =
                    probe(|| dot_git.canonicalize()).unwrap_or_else(|_| without_dot_dot(&dot_git));
                crate::git::discover::simplify_verbatim_path(dot_git)
                    .parent()
                    .map(Path::to_path_buf)
            });
            // Still held where its `gitdir` can't be read: named by its Git directory.
            let folder = folder.unwrap_or_else(|| git_dir.clone());
            let this = probe(|| git_dir.canonicalize()).is_ok_and(|dir| dir == here);
            Some(
                held.into_iter()
                    .map(move |held| (held, folder.clone(), this)),
            )
        })
        .flatten()
        .collect()
}

/// Whether the rebase in Git directory `git_dir` lacks one of the files git reads first to continue,
/// skip or abort (all three then fail): git was stopped before it had written them (its autostash
/// comes earlier, and so does a `pre-rebase` hook) or while it deleted the folder, the rebase over.
/// In either no commit is left to apply. With `rebase.backend = apply` it is told from a `git am` by
/// the autostash, which only a rebase makes and `git am --abort` would delete, or by `rebasing`: git
/// writes the three files only once its `git am` has stopped, so `HEAD` may be anywhere on the way.
pub(crate) fn rebase_half_made(git_dir: &Path) -> bool {
    let merge = git_dir.join("rebase-merge");
    (merge.is_dir() && lacks_a_file_to_go_on(&merge))
        || rebase_half_made_in_apply(&git_dir.join("rebase-apply"))
}

fn rebase_half_made_in_apply(apply: &Path) -> bool {
    (apply.join("autostash").is_file() || apply.join("rebasing").is_file())
        && lacks_a_file_to_go_on(apply)
}

fn lacks_a_file_to_go_on(folder: &Path) -> bool {
    ["head-name", "onto", "orig-head"]
        .iter()
        .any(|name| fs::metadata(folder.join(name)).map_or(true, |file| file.len() == 0))
}

/// Which of the two is in progress in Git directory `git_dir`: `git am`, and a rebase, at one of
/// whose stops the `git am` may have begun. `rebase-apply` is the folder of both: a rebase with
/// `rebase.backend = apply` marks it. Two looks when neither is.
fn am_and_rebase(git_dir: &Path) -> (bool, bool) {
    let apply = git_dir.join("rebase-apply");
    let (merging, applying) = (git_dir.join("rebase-merge").exists(), apply.exists());
    let am = applying
        && !apply.join("rebasing").exists()
        && !apply.join("onto").exists()
        && !rebase_half_made_in_apply(&apply);
    (am, merging || (applying && !am))
}

/// Whether a rebase is in progress in Git directory `git_dir`, a `git am` begun at one of its stops
/// or not: what belongs to the rebase (the branch it holds, the files set aside for it) waits for
/// its end, not for the patch's.
pub(crate) fn rebase_in(git_dir: &Path) -> bool {
    am_and_rebase(git_dir).1
}

/// [`rebase_in`] of the worktree at `root`.
pub(crate) fn rebase_in_progress(root: &Path) -> bool {
    resolve_git_dirs(root).is_some_and(|dirs| rebase_in(&dirs.git_dir))
}

/// [`detect_operation`] in Git directory `git_dir`.
///
/// A `git am` begun at a stop of a rebase comes first, as git tells it (`wt_status_check_rebase`):
/// it is what *Continue*, *Skip* and *Abort* act on, and the rebase is there again once it ends.
fn operation_in(git_dir: &Path) -> Option<String> {
    known_or_none(git_dir, operation_read(git_dir, None))
}

fn known_or_none(git_dir: &Path, read: Result<Option<String>, String>) -> Option<String> {
    read.unwrap_or_else(|why| {
        log::warn!("the operation in progress in {}: {why}", git_dir.display());
        None
    })
}

/// [`operation_in`], or why it can't be read: what stops one of its files from being looked at (a
/// folder not ours, a drive gone) stops them all, so one of them tells. `in_tables`: whether the
/// references are in a reftable, when the caller knows (one look less).
fn operation_read(git_dir: &Path, in_tables: Option<bool>) -> Result<Option<String>, String> {
    let named = |kind: &str| Ok(Some(kind.to_string()));
    match am_and_rebase(git_dir) {
        (true, _) => return named("am"),
        (_, true) => return named("rebase"),
        _ => {}
    }
    let merge = git_dir.join("MERGE_HEAD");
    match fs::metadata(&merge) {
        Ok(_) => return named("merge"),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) => {}
        Err(error) => return Err(format!("'{}': {error}", merge.display())),
    }
    if git_dir.join("CHERRY_PICK_HEAD").exists() {
        return named("cherry-pick");
    }
    if git_dir.join("REVERT_HEAD").exists() {
        return named("revert");
    }
    if in_tables != Some(false)
        && let Some(refs) = super::reftable::own_refs(git_dir)
    {
        let refs = refs?;
        if refs.cherry_pick {
            return named("cherry-pick");
        }
        if refs.revert {
            return named("revert");
        }
    }
    // Its first word only, from a regular file: a FIFO there is never waited on, a link to a
    // device never read, a long todo never read whole (review 2026-11-26, M5).
    if let Ok((file, _)) = crate::contained::open_regular(&git_dir.join("sequencer/todo"), true) {
        use std::io::Read;
        let mut todo = Vec::with_capacity(6);
        let _ = file.take(6).read_to_end(&mut todo);
        if todo.starts_with(b"revert") {
            return named("revert");
        }
        return named("cherry-pick");
    }
    Ok(None)
}

/// `path` with its `.` and `..` parts taken away by its text alone (the folder may be gone).
fn without_dot_dot(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !out.pop() {
                    out.push(part);
                }
            }
            _ => out.push(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_tells_the_content_only_once_its_time_is_past() {
        let now = SystemTime::now();
        let second = std::time::Duration::from_secs(1);
        let recent = |modified: Option<SystemTime>| may_change_unseen(&(5, modified), now);
        assert!(recent(Some(now)));
        assert!(recent(Some(now - second)));
        assert!(!recent(Some(now - 4 * second)));
        // Rounded up to the next step of the clock, and dated by another one.
        assert!(recent(Some(now + second)));
        assert!(!recent(Some(now + 3600 * second)));
        assert!(recent(None));
    }

    /// A reference moved twice in the same instant leaves the fingerprint as it was: what must
    /// see it gets none until the time of the first move is past.
    #[test]
    fn a_fingerprint_that_may_miss_a_change_is_not_given_to_what_must_see_it() {
        let base = std::env::temp_dir().join(format!(
            "ctrlgit_settled_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let heads = base.join(".git").join("refs").join("heads");
        fs::create_dir_all(&heads).expect("create refs");
        fs::write(base.join(".git/HEAD"), "ref: refs/heads/main\n").expect("HEAD");
        let main = heads.join("main");
        let moved = |to: &str, at: SystemTime| {
            fs::write(&main, to.repeat(40)).expect("write the reference");
            let file = fs::File::options().write(true).open(&main).expect("open");
            file.set_modified(at).expect("set the time");
        };
        let now = SystemTime::now();
        moved("a", now);
        let first = history_fingerprint(&base).expect("fingerprint");
        assert_eq!(settled_history_fingerprint(&base), None);
        moved("b", now);
        assert_eq!(history_fingerprint(&base), Some(first), "not seen");
        assert_eq!(settled_history_fingerprint(&base), None);
        moved("b", now - std::time::Duration::from_secs(60));
        let settled = settled_history_fingerprint(&base);
        assert!(settled.is_some());
        assert_eq!(settled, history_fingerprint(&base));
        let _ = fs::remove_dir_all(&base);
    }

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
        assert_eq!(
            dirs.common_dir,
            common.canonicalize().expect("canonical common")
        );
        assert_eq!(read_head_branch(&linked_root).as_deref(), Some("feature"));

        let before = history_fingerprint(&linked_root).expect("fingerprint");
        assert_eq!(history_fingerprint(&linked_root), Some(before));
        fs::write(common.join("refs/heads/feature"), "0123\n").expect("write ref");
        assert_ne!(history_fingerprint(&linked_root), Some(before));

        fs::remove_dir_all(&base).expect("remove temp dirs");
    }

    fn area(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_gitdir_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A `.git` folder with `HEAD` on `main`, kept as a loose ref when `commit` is given.
    fn git_dir(root: &Path, commit: Option<&str>) {
        fs::create_dir_all(root.join(".git/refs/heads")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        if let Some(commit) = commit {
            fs::write(root.join(".git/refs/heads/main"), format!("{commit}\n")).unwrap();
        }
    }

    #[cfg(unix)]
    fn mkfifo(path: &Path) {
        let c = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0, "{path:?}");
    }

    /// Runs `f` on a thread: its answer, or `None` when it has not answered within 20 seconds
    /// (a read that waits on a FIFO fails the test instead of hanging the suite).
    #[cfg(unix)]
    fn answers<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        rx.recv_timeout(std::time::Duration::from_secs(20)).ok()
    }

    /// Lets a read left waiting on the FIFO `path` go (a writer opens it and closes), whatever
    /// the test found.
    #[cfg(unix)]
    fn free(path: &Path) {
        use std::os::unix::fs::OpenOptionsExt;
        let _ = fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path);
    }

    /// The text of a list gives its bytes back, whatever they are, also joined with another's.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn operation_continue_operation__a_list_gives_back_its_bytes() {
        let latin = b"pick 1234567 caf\xe9 \x85\xa0\n".to_vec();
        let utf_8 = "exec 'Jos\u{e9}/\u{65e5}\u{672c}'\n".as_bytes().to_vec();
        let odd = "pick 1234567 \u{f7e9}\u{f700}\u{feff}\r\n"
            .as_bytes()
            .to_vec();
        let all = [&latin[..], &utf_8, &odd].concat();
        for bytes in [&latin, &utf_8, &odd, &all] {
            assert_eq!(list_bytes(&text_of_a_list(bytes.clone())), *bytes);
        }
        let joined = [&latin, &utf_8, &odd].map(|part| text_of_a_list(part.clone()));
        assert_eq!(list_bytes(&joined.concat()), all);
        assert_eq!(text_of_a_list(utf_8.clone()).as_bytes(), utf_8, "as it is");
        assert_eq!(text_of_a_list(latin).split_whitespace().count(), 4);
    }

    /// A `.git`, `commondir`, `HEAD` or `packed-refs` that is a FIFO is never waited on (review
    /// 2026-11-26, M5): a `.git` FIFO is no repository, as for git (`read_gitfile_gently` reads a
    /// regular file only); a `HEAD` one leaves the history unknown. The refresh reads these of
    /// every submodule and nested repository at each tick: one FIFO held its thread forever.
    #[cfg(unix)]
    #[test]
    fn a_fifo_among_the_files_of_a_git_directory_is_never_waited_on() {
        let dir = area("fifos");
        let fifo_git = dir.join("fifo_git");
        fs::create_dir_all(&fifo_git).unwrap();
        mkfifo(&fifo_git.join(".git"));
        let fifo_head = dir.join("fifo_head");
        fs::create_dir_all(fifo_head.join(".git/refs/heads")).unwrap();
        mkfifo(&fifo_head.join(".git/HEAD"));
        let fifo_common = dir.join("fifo_commondir");
        git_dir(&fifo_common, None);
        mkfifo(&fifo_common.join(".git/commondir"));
        let fifo_packed = dir.join("fifo_packed");
        git_dir(&fifo_packed, None);
        mkfifo(&fifo_packed.join(".git/packed-refs"));
        // A cherry-pick's todo, read at each tick for the operation in progress.
        let fifo_todo = dir.join("fifo_todo");
        git_dir(&fifo_todo, Some("0123456789012345678901234567890123456789"));
        fs::create_dir_all(fifo_todo.join(".git/sequencer")).unwrap();
        mkfifo(&fifo_todo.join(".git/sequencer/todo"));
        // A link to a device is no `.git` file either, and never read.
        let zero = dir.join("zero");
        fs::create_dir_all(&zero).unwrap();
        std::os::unix::fs::symlink("/dev/zero", zero.join(".git")).unwrap();

        let roots = [
            fifo_git.clone(),
            fifo_head.clone(),
            fifo_common.clone(),
            fifo_packed.clone(),
            zero.clone(),
            fifo_todo.clone(),
        ];
        let found = answers(move || {
            roots
                .iter()
                .map(|root| {
                    (
                        resolve_git_dirs(root).is_some(),
                        history_fingerprint(root).is_some(),
                        read_head_branch(root),
                        has_no_commit_yet(root),
                        detect_operation(root),
                    )
                })
                .collect::<Vec<_>>()
        });
        for fifo in [
            fifo_git.join(".git"),
            fifo_head.join(".git/HEAD"),
            fifo_common.join(".git/commondir"),
            fifo_packed.join(".git/packed-refs"),
            fifo_todo.join(".git/sequencer/todo"),
        ] {
            free(&fifo);
        }
        let found = found.expect("a read waited on a FIFO");
        let main = Some("main".to_string());
        assert_eq!(
            found,
            vec![
                (false, false, None, false, None),
                (true, false, None, false, None),
                // An unreadable `commondir` leaves the Git directory as the shared one.
                (true, true, main.clone(), true, None),
                // `packed-refs` unreadable: whether the branch has a commit is not known.
                (true, true, main.clone(), false, None),
                (false, false, None, false, None),
                // A todo that is not a regular file is no operation, as one that is not there.
                (true, true, main, false, None),
            ]
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// Asking a nested repository whether it has a commit, for the list of nested repositories at
    /// each refresh that changed something: three probes when its branch is a loose ref and its
    /// `.git` folder is told, four when it is not (five before review 2026-11-26, B11: the
    /// reftable folder was asked first). What is answered stays the same.
    #[test]
    fn a_branch_kept_as_a_loose_ref_is_told_in_three_probes() {
        let dir = area("probes");
        let with_commit = dir.join("with_commit");
        git_dir(
            &with_commit,
            Some("0123456789012345678901234567890123456789"),
        );
        let probes = |f: &dyn Fn() -> bool| {
            let before = probes_on_this_thread();
            let answer = f();
            (answer, probes_on_this_thread() - before)
        };
        assert_eq!(probes(&|| has_no_commit_yet(&with_commit)), (false, 4));
        assert_eq!(
            probes(&|| has_no_commit_yet_with(&with_commit, Some(true))),
            (false, 3)
        );

        // Before the first commit: no loose ref, no `packed-refs`.
        let unborn = dir.join("unborn");
        git_dir(&unborn, None);
        assert!(has_no_commit_yet_with(&unborn, Some(true)));
        // The branch only in `packed-refs`, as after `git gc`.
        let packed = dir.join("packed");
        git_dir(&packed, None);
        fs::write(
            packed.join(".git/packed-refs"),
            "# pack-refs with: peeled fully-peeled sorted\n\
             0123456789012345678901234567890123456789 refs/heads/main\n",
        )
        .unwrap();
        assert!(!has_no_commit_yet_with(&packed, Some(true)));
        // Reftable: `HEAD` names `refs/heads/.invalid`, `refs/heads` is a file.
        let reftable = dir.join("reftable");
        fs::create_dir_all(reftable.join(".git/refs")).unwrap();
        fs::create_dir_all(reftable.join(".git/reftable")).unwrap();
        fs::write(reftable.join(".git/HEAD"), "ref: refs/heads/.invalid\n").unwrap();
        fs::write(
            reftable.join(".git/refs/heads"),
            "this repository uses the reftable format\n",
        )
        .unwrap();
        assert!(!has_no_commit_yet_with(&reftable, Some(true)));
        // A linked worktree: its `.git` a file, the branch in the shared folder.
        let main = dir.join("main");
        git_dir(&main, Some("0123456789012345678901234567890123456789"));
        let linked_git_dir = main.join(".git/worktrees/wt");
        fs::create_dir_all(&linked_git_dir).unwrap();
        fs::write(linked_git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(linked_git_dir.join("commondir"), "../..\n").unwrap();
        let wt = dir.join("wt");
        fs::create_dir_all(&wt).unwrap();
        fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", linked_git_dir.display()),
        )
        .unwrap();
        assert!(!has_no_commit_yet_with(&wt, Some(false)));
        fs::write(linked_git_dir.join("HEAD"), "ref: refs/heads/other\n").unwrap();
        assert!(has_no_commit_yet_with(&wt, None));
        let _ = fs::remove_dir_all(dir);
    }

    /// `HEAD` goes to a commit and back while it is read: what it holds is the same, and it was read as
    /// detached for good.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn repo_refresh__a_head_that_went_and_came_back_is_another() {
        let base = std::env::temp_dir().join(format!("ctrlgit_head_back_{}", std::process::id()));
        let git_dir = base.join(".git");
        std::fs::create_dir_all(git_dir.join("refs/heads")).expect("create it");
        let head = git_dir.join("HEAD");
        let write = |text: &str| std::fs::write(&head, text).expect("write HEAD");
        let id = format!("{}\n", "1".repeat(40));
        std::fs::write(git_dir.join("refs/heads/main"), &id).expect("write a branch");
        write("ref: refs/heads/main\n");
        let before = history_fingerprint(&base).expect("fingerprint");
        assert_eq!(history_fingerprint(&base), Some(before));
        // Past the steps of the clock files are dated with.
        std::thread::sleep(std::time::Duration::from_millis(50));
        write(&id);
        write("ref: refs/heads/main\n");
        assert_ne!(history_fingerprint(&base), Some(before));
        std::fs::remove_dir_all(&base).expect("remove it");
    }
}
