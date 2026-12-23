//! The repositories inside a working tree that run commands of their own and are not submodules
//! of it yet. The trust check ([`crate::trust`]) reads the submodules a repository has when it
//! opens; another repository in it, untracked or ignored, is none of git's business until some
//! commit has a submodule at its folder. Then git enters it, in more ways than can be told from a
//! command: a checkout ends listing what changed in the files, an autostash put back ends with a
//! status, a push looks into the submodules of the commits it sends.
//!
//! So they are looked for once, on a thread, when the repository opens without a question
//! ([`begin`]): every folder of the working tree is listed, the ignored ones too, and what each
//! repository found would run is read as the check reads a submodule. Almost always none runs
//! anything, and git is then left alone. With one that does, for as long as the user has not
//! trusted the repository:
//! - a command that may enter a submodule is refused, before it starts, when the index or any
//!   commit the references, their logs or the command itself lead to has a submodule there
//!   ([`before`]);
//! - a refresh reads nothing while the index has one there ([`commands_in_the_index`]).
//!
//! Both have *Trust This Repository?* asked. A fetch leaves such a submodule out
//! (`ops::submodule_fetch`). A repository that comes to the working tree while the other is
//! open (a clone, an archive unpacked there) is not looked for: the next opening does.

use crate::error::{AppError, AppResult};
use crate::git::gitdir::FileStamp;
use crate::trust::{Objects, RepoCommand};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, RwLock};

/// A repository that runs commands of its own, in the repository `inside` at `path`.
#[derive(Debug, Clone)]
struct Nested {
    inside: PathBuf,
    path: PathBuf,
    /// What it runs, each source from the top of the repository opened.
    commands: Vec<RepoCommand>,
    /// The user staged it, or added it as a submodule, in CtrlGit, after `ops::NestedTrust` said
    /// that reading it runs nothing: no question about it, but no fetch in it either.
    staged: bool,
}

impl Nested {
    fn folder(&self) -> PathBuf {
        self.inside.join(&self.path)
    }
}

/// The search in one repository opened.
#[derive(Default)]
struct Search {
    /// Tells a search from the one that replaced it (the repository opened again).
    id: u64,
    ended: bool,
    found: Vec<Nested>,
    /// The index the trust check read, before it read it.
    index: Option<FileStamp>,
    /// By repository, what was found without any of them.
    without: HashMap<PathBuf, Without>,
}

#[derive(Default)]
struct Without {
    index: Option<FileStamp>,
    history: Option<History>,
}

/// The references (`gitdir::history_fingerprint`) and the reflog of `HEAD`: a commit checked out
/// and left stays in the second alone.
type History = (u64, Option<FileStamp>);

fn history_of(root: &Path) -> Option<History> {
    let dirs = crate::git::gitdir::resolve_git_dirs(root)?;
    let log = std::fs::metadata(dirs.git_dir.join("logs").join("HEAD"))
        .ok()
        .map(|meta| crate::git::gitdir::stamp_of(&meta));
    Some((crate::git::gitdir::history_fingerprint(root)?, log))
}

static SEARCHES: Mutex<Option<HashMap<PathBuf, Search>>> = Mutex::new(None);
static ONE_ENDED: Condvar = Condvar::new();

/// What a command was refused for, by the repository it ran in: the next refresh asks about it.
static REFUSED: Mutex<Vec<(PathBuf, Vec<RepoCommand>)>> = Mutex::new(Vec::new());

/// The repositories the user trusts (by [`crate::trust::trust_key`]).
static TRUSTED: RwLock<Vec<String>> = RwLock::new(Vec::new());

fn searches() -> MutexGuard<'static, Option<HashMap<PathBuf, Search>>> {
    SEARCHES.lock().unwrap_or_else(|e| e.into_inner())
}

/// The repositories the user trusts, `ctrlgit.security.trustedRepositories`: git runs in them as
/// in a terminal.
pub fn set_trusted(repositories: &[String]) {
    // Asked every frame: written only when it changed.
    if *TRUSTED.read().unwrap_or_else(|e| e.into_inner()) != repositories {
        *TRUSTED.write().unwrap_or_else(|e| e.into_inner()) = repositories.to_vec();
    }
}

/// Whether the user trusts the repository at `root`. A look at its `.git`, only with a
/// repository trusted.
pub fn is_free(root: &Path) -> bool {
    let trusted = TRUSTED.read().unwrap_or_else(|e| e.into_inner());
    !trusted.is_empty()
        && crate::trust::trust_key(&root.to_string_lossy())
            .is_some_and(|key| crate::trust::is_trusted(&trusted, &key))
}

/// The state of the index of the working tree at `root`, to give [`begin`].
pub(crate) fn index_stamp(root: &Path) -> Option<FileStamp> {
    let dirs = crate::git::gitdir::resolve_git_dirs(root)?;
    std::fs::metadata(dirs.git_dir.join("index"))
        .ok()
        .map(|meta| crate::git::gitdir::stamp_of(&meta))
}

/// Looks, on a thread, for the repositories in the working tree `top` that run commands of their
/// own. The check just found that `top` runs none, with its submodules, whose working trees it
/// read are `known`; `index` is the index before it read it.
pub(crate) fn begin(top: &Path, index: Option<FileStamp>, known: Vec<PathBuf>) {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    searches().get_or_insert_default().insert(
        top.to_path_buf(),
        Search {
            id,
            index,
            ..Default::default()
        },
    );
    let end = move |top: &Path, found: Vec<Nested>| {
        let mut searches = searches();
        if let Some(search) = searches.as_mut().and_then(|all| all.get_mut(top))
            && search.id == id
        {
            search.found = found;
            search.ended = true;
        }
        ONE_ENDED.notify_all();
    };
    let folder = top.to_path_buf();
    let looking = std::thread::Builder::new()
        .name("ctrlgit-trust-nested".into())
        .spawn(move || {
            let known: HashSet<PathBuf> = known.into_iter().collect();
            let found = std::panic::catch_unwind(|| look(&folder, &known)).unwrap_or_else(|_| {
                log::error!("the search for nested repositories stopped");
                Vec::new()
            });
            end(&folder, found);
        });
    if let Err(error) = looking {
        // As without the thread: here.
        log::warn!("the search for nested repositories runs on the caller's thread: {error}");
        end(top, look(top, &HashSet::new()));
    }
}

/// The repositories in `top` that run commands of their own, at any depth. One listing for each
/// folder but the Git folders, a few at a time; links to folders are not followed, as git does
/// not follow them to a submodule. Those of `known` run none. What runs in one that does is not
/// looked into.
fn look(top: &Path, known: &HashSet<PathBuf>) -> Vec<Nested> {
    let started = std::time::Instant::now();
    let mut found = Vec::new();
    let mut looked_at = 0;
    // A folder, and the repository it is in.
    let mut level: Vec<(PathBuf, PathBuf)> = vec![(top.to_path_buf(), top.to_path_buf())];
    while !level.is_empty() {
        looked_at += level.len();
        let listed = crate::worker_pool::map(&level, |(folder, _)| {
            let mut folders = Vec::new();
            let mut repository = false;
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                if entry.file_name().eq_ignore_ascii_case(".git") {
                    repository = true;
                } else if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    folders.push(entry.path());
                }
            }
            (repository, folders)
        });
        let nested: Vec<PathBuf> = level
            .iter()
            .zip(&listed)
            .filter(|((folder, _), (repository, _))| {
                *repository && folder != top && !known.contains(folder)
            })
            .filter_map(|((folder, _), _)| folder.strip_prefix(top).ok().map(Path::to_path_buf))
            .collect();
        let mut commands = if nested.is_empty() {
            Vec::new()
        } else {
            crate::trust::commands_of_submodules(top, &nested)
        }
        .into_iter();
        let mut next = Vec::new();
        for ((folder, inside), (repository, folders)) in level.into_iter().zip(listed) {
            let mut inside = inside;
            if repository && folder != top {
                if !known.contains(&folder) {
                    let commands = commands.next().unwrap_or_default();
                    if !commands.is_empty() {
                        if let Ok(path) = folder.strip_prefix(&inside) {
                            found.push(Nested {
                                path: path.to_path_buf(),
                                inside,
                                commands,
                                staged: false,
                            });
                        }
                        continue;
                    }
                }
                inside = folder;
            }
            next.extend(folders.into_iter().map(|folder| (folder, inside.clone())));
        }
        level = next;
    }
    log::info!(
        "{looked_at} folders looked at for nested repositories in {} ms: {} run commands of their own",
        started.elapsed().as_millis(),
        found.len()
    );
    found
}

/// The repositories that run commands of their own in the repository at `root` or in those inside
/// it, without the trusted ones. `None` when no search covers it: it was not opened, and its
/// opening will look. A search still running is waited for with `wait`, else also `None`.
fn nested_in(root: &Path, wait: bool) -> Option<(PathBuf, Vec<Nested>)> {
    let mut all = searches();
    let covers = |all: &Option<HashMap<PathBuf, Search>>, path: &Path| {
        let all = all.as_ref()?;
        path.ancestors()
            .find(|top| all.contains_key(*top))
            .map(Path::to_path_buf)
    };
    let (top, root) = match covers(&all, root) {
        Some(top) => (top, root.to_path_buf()),
        None => {
            all.as_ref().filter(|all| !all.is_empty())?;
            let root = crate::git::discover::canonical_path(root).ok()?;
            (covers(&all, &root)?, root)
        }
    };
    let nested = loop {
        let search = all.as_ref()?.get(&top)?;
        if search.ended {
            break search
                .found
                .iter()
                .filter(|nested| nested.inside.starts_with(&root))
                .cloned()
                .collect::<Vec<_>>();
        }
        if !wait {
            return None;
        }
        all = ONE_ENDED.wait(all).unwrap_or_else(|e| e.into_inner());
    };
    drop(all);
    let nested = nested
        .into_iter()
        .filter(|nested| !is_free(&nested.folder()))
        .collect();
    Some((top, nested))
}

/// Whether the repository at `root`, not trusted, has a repository in it that runs commands of
/// its own: git is then kept out of the submodules wherever a setting would send it.
pub(crate) fn has_nested(root: &Path) -> bool {
    !is_free(root) && nested_in(root, true).is_some_and(|(_, nested)| !nested.is_empty())
}

/// The repository that runs commands of its own, inside another one opened, that `root` is in;
/// none for one opened by itself.
fn run_in(root: &Path) -> Option<(PathBuf, Nested)> {
    let (top, _) = nested_in(root, true)?;
    let all = searches();
    let search = all.as_ref()?.get(&top)?;
    let one = search
        .found
        .iter()
        .find(|nested| root.starts_with(nested.folder()))?
        .clone();
    drop(all);
    (!is_free(&one.folder())).then_some((top, one))
}

/// The settings a git started in `root` gets to stay out of the submodules, when there may be a
/// repository [`has_nested`] speaks of; without waiting for the search.
pub(crate) fn settings_to_stay_out(root: &Path) -> &'static [&'static str] {
    // A diff that would run one inside a submodule, whatever shows it.
    const WHILE_LOOKING: &[&str] = &["diff.submodule=short"];
    const WITH_ONE: &[&str] = &[
        "diff.submodule=short",
        "submodule.recurse=false",
        // A folder renamed on one side takes the submodules the other adds in it elsewhere.
        "merge.directoryRenames=false",
    ];
    if searches().as_ref().is_none_or(HashMap::is_empty) || is_free(root) {
        return &[];
    }
    match nested_in(root, false) {
        Some((_, nested)) if nested.is_empty() => &[],
        Some(_) => WITH_ONE,
        None => WHILE_LOOKING,
    }
}

/// What a git command may do to a submodule.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Enters {
    /// Nothing: it reads objects, references or settings, or it is a fetch, kept out of them.
    No,
    /// It reads those of the index.
    Index,
    /// Those of a commit it brings or sends too.
    History,
}

fn enters(command: &str) -> Enters {
    match command {
        "config" | "rev-parse" | "rev-list" | "log" | "show" | "for-each-ref" | "cat-file"
        | "show-ref" | "symbolic-ref" | "merge-base" | "ls-files" | "ls-tree" | "ls-remote"
        | "remote" | "fetch" | "hash-object" | "mktree" | "commit-tree" | "write-tree"
        | "branch" | "tag" | "update-ref" | "reflog" | "name-rev" | "check-ref-format"
        | "check-attr" | "check-ignore" | "diff-tree" | "range-diff" | "version" | "init"
        | "clone" | "gc" | "maintenance" | "count-objects" | "var" | "blame" | "shortlog"
        | "archive" | "commit-graph" | "pack-refs" | "prune" | "repack" | "verify-commit"
        | "verify-tag" | "patch-id" | "cherry" | "stripspace" | "interpret-trailers" => Enters::No,
        "status" | "diff" | "diff-index" | "diff-files" | "add" | "describe" | "grep"
        | "update-index" => Enters::Index,
        _ => Enters::History,
    }
}

/// Refuses the git command `args` (its subcommand at `at`) in `root` when it may enter a
/// repository that runs commands of its own and is a submodule there now, or in a commit it may
/// reach. Nothing is read in a repository without such a one, or that the user trusts; the
/// search is waited for by what may enter one. With one: the index, and the history of its folder
/// when a reference moved ([`has_a_submodule_there`]).
pub(crate) fn before(root: &Path, args: &[&str], at: usize) -> AppResult<()> {
    let enters = enters(args[at]);
    if enters == Enters::No || is_free(root) {
        return Ok(());
    }
    if enters == Enters::History
        && let Some((top, one)) = run_in(root)
    {
        // Started inside the repository itself (the push of a submodule first).
        return refused(&top, vec![one], "Nothing was changed");
    }
    if !has_nested(root) {
        return Ok(());
    }
    let named = if enters == Enters::History {
        &args[at + 1..]
    } else {
        &[]
    };
    refuse(root, enters, named, "Nothing was changed")
}

/// [`before`], for the commits or names `named` that no command line shows; starts the refusal
/// with `nothing_done`.
pub(crate) fn before_commits(root: &Path, named: &[&str], nothing_done: &str) -> AppResult<()> {
    if !has_nested(root) {
        return Ok(());
    }
    refuse(root, Enters::History, named, nothing_done)
}

fn refuse(root: &Path, enters: Enters, named: &[&str], nothing_done: &str) -> AppResult<()> {
    let Some((top, nested)) = nested_in(root, true) else {
        return Ok(());
    };
    let mut reached: Vec<Nested> = Vec::new();
    for (inside, there) in by_repository(nested) {
        let in_index = in_the_index(&top, &inside, &there)?;
        let in_history = if enters == Enters::History && in_index.len() < there.len() {
            has_a_submodule_there(&top, &inside, &there, named)?
        } else {
            Vec::new()
        };
        for nested in in_index.into_iter().chain(in_history) {
            if !reached.iter().any(|r| r.folder() == nested.folder()) {
                reached.push(nested);
            }
        }
    }
    if reached.is_empty() {
        return Ok(());
    }
    refused(&top, reached, nothing_done)
}

/// The refusal for `reached`, which the next refresh asks about.
fn refused(top: &Path, reached: Vec<Nested>, nothing_done: &str) -> AppResult<()> {
    let names: Vec<String> = reached.iter().map(|nested| shown(top, nested)).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let commands = reached.into_iter().flat_map(|n| n.commands).collect();
    let mut refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    refused.retain(|(at, _)| at != top);
    refused.push((top.to_path_buf(), commands));
    Err(AppError::Refused(format!(
        "{nothing_done}: the {} (trust this repository first)",
        said_of(&names)
    )))
}

/// `nested` by the repository each is in; without those the user staged.
fn by_repository(nested: Vec<Nested>) -> Vec<(PathBuf, Vec<Nested>)> {
    let mut by: Vec<(PathBuf, Vec<Nested>)> = Vec::new();
    for nested in nested.into_iter().filter(|nested| !nested.staged) {
        match by.iter_mut().find(|(inside, _)| *inside == nested.inside) {
            Some((_, there)) => there.push(nested),
            None => by.push((nested.inside.clone(), vec![nested])),
        }
    }
    by
}

fn shown(top: &Path, nested: &Nested) -> String {
    let folder = nested.folder();
    folder
        .strip_prefix(top)
        .unwrap_or(&folder)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Whether the gitlink at `path` of `inside` is the folder of `nested`: as the system finds it,
/// in another case or through a link too.
fn is_at(inside: &Path, path: &Path, nested: &Nested) -> bool {
    if path == nested.path {
        return true;
    }
    let canonical = |path: &Path| std::fs::canonicalize(path).ok();
    canonical(&inside.join(path)).is_some_and(|at| canonical(&nested.folder()) == Some(at))
}

/// Those of `there`, in the repository `inside`, that its index has as submodules. A `stat` while
/// the index stays the one that had none.
fn in_the_index(top: &Path, inside: &Path, there: &[Nested]) -> AppResult<Vec<Nested>> {
    let stamp = index_stamp(inside);
    let without = |f: &mut dyn FnMut(&mut Without)| {
        if let Some(search) = searches().as_mut().and_then(|all| all.get_mut(top)) {
            f(search.without.entry(inside.to_path_buf()).or_default());
        }
    };
    let mut same = false;
    without(&mut |known| same = stamp.is_some() && known.index == stamp);
    if same {
        return Ok(Vec::new());
    }
    let objects = Objects {
        sha1: true,
        partial: true,
    };
    let gitlinks = match crate::git::gitdir::resolve_git_dirs(inside) {
        Some(dirs) => crate::trust::index_gitlinks(inside, &dirs, objects).ok_or_else(|| {
            AppError::General(
                "The index could not be read: its gitlinks are submodules Git goes into"
                    .to_string(),
            )
        })?,
        None => Vec::new(),
    };
    let found: Vec<Nested> = there
        .iter()
        .filter(|nested| gitlinks.iter().any(|path| is_at(inside, path, nested)))
        .cloned()
        .collect();
    if found.is_empty() {
        without(&mut |known| known.index = stamp);
    }
    Ok(found)
}

/// Those of `there`, in the repository `inside`, whose folder is a submodule in a commit that
/// `HEAD`, a reference, their logs or one of `named` leads to. One `git log` of those folders
/// when a reference moved since the last, and one more for a commit of `named` that none of them
/// leads to. In a partial clone, whose history git may lack and would download commit by commit,
/// all of them: not read is not safe.
fn has_a_submodule_there(
    top: &Path,
    inside: &Path,
    there: &[Nested],
    named: &[&str],
) -> AppResult<Vec<Nested>> {
    let root = inside.to_string_lossy();
    if crate::ops::is_partial_clone(&root) {
        return Ok(there.to_vec());
    }
    let pathspecs: Vec<String> = there.iter().map(pathspec).collect();
    let submodules_in = |commits: &[&str]| -> AppResult<Vec<Nested>> {
        let mut args = vec![
            "log",
            "-m",
            "-z",
            "--format=",
            "--raw",
            "--root",
            "--full-history",
            "--no-abbrev",
            "--no-renames",
            "--no-show-signature",
            "--ignore-submodules=none",
        ];
        args.extend(commits);
        args.push("--");
        if !pathspecs.iter().any(String::is_empty) {
            args.extend(pathspecs.iter().map(String::as_str));
        }
        let listing = crate::git::exec::git_exec_bytes(inside, &args)?;
        let paths = gitlinks_listed(&listing);
        Ok(there
            .iter()
            .filter(|nested| paths.iter().any(|path| is_at(inside, path, nested)))
            .cloned()
            .collect())
    };
    let history = history_of(inside);
    let known = |f: &mut dyn FnMut(&mut Option<History>)| {
        if let Some(search) = searches().as_mut().and_then(|all| all.get_mut(top)) {
            f(&mut search
                .without
                .entry(inside.to_path_buf())
                .or_default()
                .history);
        }
    };
    let mut same = false;
    known(&mut |known| same = history.is_some() && *known == history);
    if !same {
        let found = submodules_in(&["--all", "--reflog", "HEAD"])
            // Before the first commit there is no `HEAD`.
            .or_else(|_| submodules_in(&["--all", "--reflog"]))?;
        if !found.is_empty() {
            return Ok(found);
        }
        known(&mut |known| *known = history);
    }
    let mut others: Vec<String> = Vec::new();
    for name in named.iter().take_while(|name| **name != "--") {
        let name = match *name {
            "-" => "@{-1}",
            option if option.starts_with('-') => match option.split_once('=') {
                Some((_, value)) if !value.is_empty() => value,
                _ => continue,
            },
            name => name,
        };
        let commit = format!("{name}^{{commit}}");
        let verify = ["rev-parse", "--verify", "--quiet", "--end-of-options"];
        if let Ok(id) = crate::git::exec::git_exec(inside, &[&verify[..], &[&commit]].concat()) {
            others.push(id.trim().to_string());
        }
    }
    if others.is_empty() {
        return Ok(Vec::new());
    }
    let mut commits: Vec<&str> = others.iter().map(String::as_str).collect();
    commits.extend(["--not", "--all", "--reflog"]);
    submodules_in(&commits)
}

/// The folder of `nested` for git, in any case; its folders above in ASCII when it has other
/// letters, which a system may keep in another form than the commits (empty when there is none).
fn pathspec(nested: &Nested) -> String {
    let path = nested.path.to_string_lossy().replace('\\', "/");
    let plain: Vec<&str> = if path.is_ascii() {
        vec![path.as_str()]
    } else {
        path.split('/').take_while(|part| part.is_ascii()).collect()
    };
    match plain.join("/") {
        plain if plain.is_empty() => plain,
        plain => format!(":(top,literal,icase){plain}"),
    }
}

/// The paths of the gitlinks, before or after, of a `--raw -z` listing.
fn gitlinks_listed(listing: &[u8]) -> HashSet<PathBuf> {
    let mut paths = HashSet::new();
    let mut fields = listing.split(|byte| *byte == 0);
    while let Some(field) = fields.next() {
        // `:<mode> <mode> <id> <id> <status>`, then the path.
        let meta = String::from_utf8_lossy(field);
        let Some(meta) = meta.trim_start_matches('\n').strip_prefix(':') else {
            continue;
        };
        let Some(path) = fields.next() else { break };
        if meta.split(' ').take(2).any(|mode| mode == "160000")
            && let Ok(path) = gix::path::from_byte_slice(path)
        {
            paths.insert(path.to_path_buf());
        }
    }
    paths
}

/// The commands of the repositories that are submodules now of the one at `root`, or of one in
/// it, and were none when it was looked at; those a command was refused for since the last time
/// are added. Empty for a repository the user trusts. A `stat` while nothing changes, and only
/// with a repository that runs commands of its own; the search is waited for only when the
/// index is not the one the check read. An error when an index cannot be read now.
pub fn commands_in_the_index(root: &str) -> AppResult<Vec<RepoCommand>> {
    let root = Path::new(root);
    let mut commands: Vec<RepoCommand> = Vec::new();
    {
        let mut refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = refused.iter().position(|(at, _)| at == root) {
            commands = refused.remove(at).1;
        }
    }
    let read_by_the_check = searches()
        .as_ref()
        .and_then(|all| all.get(root))
        .map(|search| (search.ended, search.index));
    let wait = match read_by_the_check {
        None => return Ok(Vec::new()),
        Some((true, _)) => true,
        Some((false, index)) => index != index_stamp(root),
    };
    if is_free(root) {
        return Ok(Vec::new());
    }
    let Some((top, nested)) = nested_in(root, wait) else {
        return Ok(commands);
    };
    for (inside, there) in by_repository(nested) {
        for nested in in_the_index(&top, &inside, &there)? {
            for command in nested.commands {
                if !commands.contains(&command) {
                    commands.push(command);
                }
            }
        }
    }
    Ok(commands)
}

/// The commands that keep a fetch out of the submodules of `root` at `paths`, for each. A
/// repository no search covers has them read now.
pub(crate) fn commands_to_enter(root: &Path, paths: &[PathBuf]) -> Vec<Vec<RepoCommand>> {
    if paths.is_empty() {
        return Vec::new();
    }
    match nested_in(root, true) {
        Some((_, nested)) => paths
            .iter()
            .map(|path| {
                nested
                    .iter()
                    .filter(|nested| nested.inside == root && is_at(root, path, nested))
                    .flat_map(|nested| nested.commands.clone())
                    .collect()
            })
            .collect(),
        None => crate::trust::commands_of_submodules(root, paths),
    }
}

/// The user staged the nested repository at `path` of `root`, or adds it as a submodule, after
/// `ops::NestedTrust` said that reading it runs nothing.
pub(crate) fn staged_by_the_user(root: &Path, path: &str) {
    let folder = root.join(path.trim_end_matches('/'));
    let Some((top, _)) = nested_in(root, true) else {
        return;
    };
    if let Some(search) = searches().as_mut().and_then(|all| all.get_mut(&top)) {
        for nested in search.found.iter_mut().filter(|n| n.folder() == folder) {
            nested.staged = true;
        }
    }
}

/// "submodule 'lib' has settings or hooks of its own that run commands", for one or more.
pub(crate) fn said_of(names: &[&str]) -> String {
    match names {
        [] => "submodule has settings or hooks of its own that run commands".to_string(),
        [one] => format!("submodule '{one}' has settings or hooks of its own that run commands"),
        [first, rest @ ..] => format!(
            "submodule '{first}' and {} more have settings or hooks of their own that run commands",
            rest.len()
        ),
    }
}
