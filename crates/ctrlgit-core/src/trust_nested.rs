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
//! anything, and git is then left alone. With one that does, or a folder that cannot be listed
//! whole (not read is not safe: a submodule there is read when git may enter it), for as long as
//! the user has not trusted the repository:
//! - a command that may enter a submodule is refused, before it starts, when the index or any
//!   commit the references, their logs or the command itself lead to has a submodule there
//!   ([`before`]);
//! - a refresh reads nothing while the index has one there ([`commands_in_the_index`]).
//!
//! Both have *Trust This Repository?* asked. A fetch leaves such a submodule out
//! (`ops::submodule_fetch`). A repository that comes to the working tree while the other is
//! open (a clone, an archive unpacked there) is not looked for: the next opening does.

use crate::error::{AppError, AppResult};
use crate::git::gitdir::{FileStamp, list_folder, may_change_unseen};
use crate::trust::{CommandKind, Objects, RepoCommand};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, RwLock};

/// A repository that runs commands of its own, in the repository `inside` at `path`; or a folder
/// there that may have some in it (`path` empty: `inside` itself).
#[derive(Debug, Clone)]
struct Nested {
    inside: PathBuf,
    path: PathBuf,
    /// What it runs, each source from the top of the repository opened. Empty for a folder: what a
    /// submodule there runs is read once there is one ([`those_that_run`]).
    commands: Vec<RepoCommand>,
    /// The user staged it, or added it as a submodule, in CtrlGit, after `ops::NestedTrust` said
    /// that reading it runs nothing: no question about it, but no fetch in it either.
    staged: bool,
}

impl Nested {
    fn is_a_folder(&self) -> bool {
        self.commands.is_empty()
    }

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
    found: Arc<Vec<Nested>>,
    /// The repositories in it that run none: the submodules the check read, and those read since.
    run_none: HashSet<PathBuf>,
    /// The index the trust check read, before it read it.
    index: Option<FileStamp>,
    /// By repository, what was found without any of them.
    without: HashMap<PathBuf, Without>,
}

#[derive(Default)]
struct Without {
    index: Option<FileStamp>,
    history: Option<History>,
    /// What made the history of the commits looked at what it was then.
    cut: Option<Cut>,
    /// The commits whose history was looked at.
    tips: HashSet<String>,
    /// The submodules it has there: none of them ran anything then.
    gitlinks: HashSet<PathBuf>,
}

/// The references (`gitdir::history_fingerprint`) and the reflog of `HEAD`: a commit checked out
/// and left stays in the second alone.
type History = (u64, Option<FileStamp>);

/// What gives commits other parents than their own: where a shallow clone ends, and the grafts
/// (a hash of each file, which may be written again in the same instant with the same size).
#[derive(Clone, Copy, PartialEq, Eq)]
struct Cut {
    shallow: Option<u64>,
    grafts: Option<u64>,
}

/// The [`Cut`] of the repository at `root`; `None` with replaced objects (`git replace`), or
/// where they cannot be told: nothing is then remembered of its history.
fn cut_of(root: &Path) -> Option<Cut> {
    let dirs = crate::git::gitdir::resolve_git_dirs(root)?;
    let common = &dirs.common_dir;
    let mut replaced = common.join("reftable").exists();
    let whole = list_folder(&common.join("refs").join("replace"), |_, _| replaced = true);
    if !whole || replaced {
        return None;
    }
    match std::fs::read(common.join("packed-refs")) {
        Ok(packed) => {
            let name = b" refs/replace/";
            if packed.windows(name.len()).any(|at| at == name) {
                return None;
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    let content = |file: &str| {
        use std::hash::{Hash, Hasher};
        match std::fs::read(common.join(file)) {
            Ok(content) => {
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                content.hash(&mut hasher);
                Some(Some(hasher.finish()))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(None),
            Err(_) => None,
        }
    };
    Some(Cut {
        shallow: content("shallow")?,
        grafts: content("info/grafts")?,
    })
}

/// `None` while a reference or the reflog was just written too: one moved again in the same
/// instant would look the same, so nothing is remembered for it yet.
fn history_of(root: &Path) -> Option<History> {
    let now = std::time::SystemTime::now();
    let dirs = crate::git::gitdir::resolve_git_dirs(root)?;
    let log = std::fs::metadata(dirs.git_dir.join("logs").join("HEAD"))
        .ok()
        .map(|meta| crate::git::gitdir::stamp_of(&meta));
    if log.is_some_and(|log| may_change_unseen(&log, now)) {
        return None;
    }
    Some((crate::git::gitdir::settled_history_fingerprint(root)?, log))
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
        // A submodule trusted by itself counts again when it no longer is.
        for search in searches().iter_mut().flat_map(HashMap::values_mut) {
            search.without.clear();
        }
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
    let known: HashSet<PathBuf> = known.into_iter().collect();
    searches().get_or_insert_default().insert(
        top.to_path_buf(),
        Search {
            id,
            index,
            run_none: known.clone(),
            ..Default::default()
        },
    );
    let end = move |top: &Path, found: Vec<Nested>| {
        let mut searches = searches();
        if let Some(search) = searches.as_mut().and_then(|all| all.get_mut(top))
            && search.id == id
        {
            search.found = Arc::new(found);
            search.ended = true;
        }
        ONE_ENDED.notify_all();
    };
    let folder = top.to_path_buf();
    let there = known.clone();
    let looking = std::thread::Builder::new()
        .name("ctrlgit-trust-nested".into())
        .spawn(move || end(&folder, found_by(&folder, &there, look)));
    if let Err(error) = looking {
        // As without the thread: here.
        log::warn!("the search for nested repositories runs on the caller's thread: {error}");
        end(top, found_by(top, &known, look));
    }
}

/// What `look` finds in `top`; when it stops midway, `top` and the submodules `known` are not
/// known: what a submodule of theirs runs is read before git enters it.
fn found_by(
    top: &Path,
    known: &HashSet<PathBuf>,
    look: impl FnOnce(&Path, &HashSet<PathBuf>) -> Vec<Nested>,
) -> Vec<Nested> {
    let found = std::panic::AssertUnwindSafe(|| look(top, known));
    std::panic::catch_unwind(found).unwrap_or_else(|_| {
        log::error!("the search for nested repositories stopped");
        std::iter::once(top)
            .chain(known.iter().map(PathBuf::as_path))
            .flat_map(|repository| in_each(repository, &[repository.to_path_buf()], &[]))
            .collect()
    })
}

/// The repository at `folder`, which runs `commands`, or the folder (none), as each of the
/// repositories `inside` it is in may have it for a submodule: one between them that runs nothing
/// does not keep git from it.
fn in_each(folder: &Path, inside: &[PathBuf], commands: &[RepoCommand]) -> Vec<Nested> {
    let nested = |inside: &PathBuf| {
        Some(Nested {
            path: folder.strip_prefix(inside).ok()?.to_path_buf(),
            inside: inside.clone(),
            commands: commands.to_vec(),
            staged: false,
        })
    };
    inside.iter().filter_map(nested).collect()
}

/// A folder to look at.
struct Folder {
    path: PathBuf,
    /// The repositories it is in, from the one opened.
    inside: Arc<Vec<PathBuf>>,
}

/// What a folder has in it, for the search.
#[derive(Default)]
struct Listed {
    repository: bool,
    folders: Vec<PathBuf>,
    /// The links to folders git goes through ([`git_goes_through`]).
    links: Vec<PathBuf>,
    /// All of it is known.
    whole: bool,
}

fn listed(folder: &Path) -> Listed {
    let mut listed = Listed::default();
    listed.whole = list_folder(folder, |entry, kind| {
        if entry.file_name().eq_ignore_ascii_case(".git") {
            listed.repository = true;
        } else if kind.is_dir() {
            listed.folders.push(entry.path());
        } else if git_goes_through(kind) {
            listed.links.push(entry.path());
        }
    });
    listed.repository |= !listed.whole && may_be_a_repository(folder);
    listed
}

/// Whether git goes through a link of this kind to a submodule as through a folder: a junction,
/// on Windows (a link to a folder counts there too, which is not told from it). Git says no to a
/// symbolic link itself.
#[cfg(windows)]
fn git_goes_through(kind: std::fs::FileType) -> bool {
    std::os::windows::fs::FileTypeExt::is_symlink_dir(&kind)
}

#[cfg(not(windows))]
fn git_goes_through(_kind: std::fs::FileType) -> bool {
    false
}

/// Whether git may find a `.git` in `folder`. One `lstat`.
fn may_be_a_repository(folder: &Path) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound, PermissionDenied};
    match std::fs::symlink_metadata(folder.join(".git")) {
        Ok(_) => true,
        // git cannot go into the folder either.
        Err(error) if cfg!(unix) && error.kind() == PermissionDenied => false,
        Err(error) => !matches!(error.kind(), NotFound | NotADirectory),
    }
}

/// The repositories in `top` that run commands of their own, at any depth, and the folders that
/// may have some. One listing for each folder but the Git folders, a few at a time; links are
/// followed only where git does ([`behind_links`]). Those of `known` run none. What is in one that
/// runs commands is not looked into.
fn look(top: &Path, known: &HashSet<PathBuf>) -> Vec<Nested> {
    let started = std::time::Instant::now();
    let mut found = Vec::new();
    let mut looked_at = 0;
    let mut links: Vec<Folder> = Vec::new();
    let mut known_seen: HashSet<PathBuf> = HashSet::new();
    let mut level = vec![Folder {
        path: top.to_path_buf(),
        inside: Arc::new(vec![top.to_path_buf()]),
    }];
    while !level.is_empty() {
        looked_at += level.len();
        let listings = crate::worker_pool::map(&level, |folder| listed(&folder.path));
        let nested: Vec<PathBuf> = level
            .iter()
            .zip(&listings)
            .filter(|(folder, listed)| {
                listed.repository && folder.path != top && !known.contains(&folder.path)
            })
            .filter_map(|(folder, _)| folder.path.strip_prefix(top).ok().map(Path::to_path_buf))
            .collect();
        let mut commands = if nested.is_empty() {
            Vec::new()
        } else {
            crate::trust::commands_of_submodules(top, &nested)
        }
        .into_iter();
        let mut next = Vec::new();
        for (Folder { path, mut inside }, listed) in level.into_iter().zip(listings) {
            let is_known = listed.repository && known.contains(&path);
            if is_known && !known_seen.insert(path.clone()) {
                continue;
            }
            if listed.repository && path != top {
                if !is_known {
                    let commands = commands.next().unwrap_or_default();
                    if !commands.is_empty() {
                        found.extend(in_each(&path, &inside, &commands));
                        continue;
                    }
                }
                let mut and_this = inside.to_vec();
                and_this.push(path.clone());
                inside = Arc::new(and_this);
            }
            if !listed.whole {
                log::warn!("not listed whole: {}", path.display());
                found.extend(in_each(&path, &inside, &[]));
            }
            let within = |path: PathBuf| Folder {
                path,
                inside: inside.clone(),
            };
            if !listed.whole {
                // Those the check read are there all the same.
                next.extend(first_below(&path, known).cloned().map(within));
            }
            next.extend(listed.folders.into_iter().map(within));
            links.extend(listed.links.into_iter().map(within));
        }
        level = next;
    }
    found.extend(behind_links(top, links, &found, known));
    let found = in_few_folders(found);
    log::info!(
        "{looked_at} folders looked at for nested repositories in {} ms: {} run commands of their own or are not known",
        started.elapsed().as_millis(),
        found.len()
    );
    found
}

/// Those of `known` below `folder`, without those that are in another of them.
fn first_below<'a>(
    folder: &'a Path,
    known: &'a HashSet<PathBuf>,
) -> impl Iterator<Item = &'a PathBuf> {
    known.iter().filter(move |repository| {
        repository.ancestors().skip(1).find_map(|above| {
            (above == folder)
                .then_some(true)
                .or(known.contains(above).then_some(false))
        }) == Some(true)
    })
}

/// `found`, with the folders of a repository that has many (links by the thousands) told by the
/// first folder of their paths: each is gone through at every git command, and named to git.
fn in_few_folders(found: Vec<Nested>) -> Vec<Nested> {
    const FEW: usize = 16;
    let mut folders: HashMap<PathBuf, usize> = HashMap::new();
    for folder in found.iter().filter(|nested| nested.is_a_folder()) {
        *folders.entry(folder.inside.clone()).or_default() += 1;
    }
    let mut seen = HashSet::new();
    found
        .into_iter()
        .map(|mut nested| {
            if nested.is_a_folder()
                && folders.get(&nested.inside).is_some_and(|many| *many > FEW)
                && let Some(first) = nested.path.components().next()
            {
                nested.path = PathBuf::from(first.as_os_str());
            }
            nested
        })
        .filter(|nested| {
            !nested.is_a_folder() || seen.insert((nested.inside.clone(), nested.path.clone()))
        })
        .collect()
}

/// The most folders looked at outside the working tree, for the links that lead there: a link can
/// lead to a whole disk.
const MAX_FOLDERS_OUTSIDE: usize = 20_000;

/// Where a link of the working tree leads.
enum LeadsTo {
    Nothing,
    /// To a folder of the working tree, looked at by itself.
    Inside(PathBuf),
    Outside(PathBuf),
    Unknown,
}

/// Whether `link` leads to another computer, which would be waited for: a junction never does.
fn on_another_computer(link: &Path) -> bool {
    std::fs::read_link(link).is_ok_and(|to| {
        let to = to.to_string_lossy();
        to.starts_with(r"\\?\UNC\") || (to.starts_with(r"\\") && !to.starts_with(r"\\?\"))
    })
}

/// Those of `links` that may lead to a repository that runs commands of its own, as folders: one
/// of `found`, or one outside the working tree `top`, where at most [`MAX_FOLDERS_OUTSIDE`]
/// folders are looked at for all of them. One resolution for each link. The submodules `known`
/// behind such a link are not known either.
fn behind_links(
    top: &Path,
    links: Vec<Folder>,
    found: &[Nested],
    known: &HashSet<PathBuf>,
) -> Vec<Nested> {
    if links.is_empty() {
        return Vec::new();
    }
    let canonical = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
    let top_itself = canonical(top);
    // The places of `found`, then those of the links that lead to one.
    let mut places: BTreeSet<PathBuf> = found.iter().map(|n| canonical(&n.folder())).collect();
    let leads_to = |link: &PathBuf| {
        if on_another_computer(link) {
            return LeadsTo::Nothing;
        }
        match std::fs::canonicalize(link) {
            Ok(to) => match to.strip_prefix(&top_itself) {
                Ok(inside)
                    if !inside
                        .components()
                        .any(|part| part.as_os_str().eq_ignore_ascii_case(".git")) =>
                {
                    LeadsTo::Inside(to)
                }
                _ => LeadsTo::Outside(to),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => LeadsTo::Nothing,
            Err(_) => LeadsTo::Unknown,
        }
    };
    let paths: Vec<PathBuf> = links.iter().map(|link| link.path.clone()).collect();
    let ends = crate::worker_pool::map(&paths, leads_to);
    let mut seen = HashSet::new();
    let mut repositories = Vec::new();
    let mut level: Vec<PathBuf> = ends
        .iter()
        .filter_map(|end| match end {
            LeadsTo::Outside(to) => Some(to.clone()),
            _ => None,
        })
        .filter(|to| seen.insert(to.clone()))
        .collect();
    // Whether all that is outside is known, and runs nothing; and where it leads back.
    let mut runs_none = true;
    let mut back: Vec<PathBuf> = Vec::new();
    while !level.is_empty() && runs_none {
        if seen.len() > MAX_FOLDERS_OUTSIDE {
            runs_none = false;
            break;
        }
        let listings = crate::worker_pool::map(&level, |folder| {
            let listed = listed(folder);
            let ends: Vec<LeadsTo> = listed.links.iter().map(leads_to).collect();
            (listed, ends)
        });
        let mut next = Vec::new();
        for (folder, (listed, ends)) in level.into_iter().zip(listings) {
            runs_none &= listed.whole;
            if listed.repository {
                repositories.push(folder);
            }
            next.extend(listed.folders);
            for end in ends {
                match end {
                    LeadsTo::Nothing => {}
                    LeadsTo::Inside(to) => back.push(to),
                    LeadsTo::Outside(to) => next.push(to),
                    LeadsTo::Unknown => runs_none = false,
                }
            }
        }
        next.retain(|folder| seen.insert(folder.clone()));
        level = next;
    }
    runs_none = runs_none
        && crate::trust::commands_of_submodules(top, &repositories)
            .iter()
            .all(Vec::is_empty);
    // One link may lead to another: until none is added.
    let mut may_lead = vec![false; links.len()];
    loop {
        // In one, or above it: those below a path follow it.
        let to_a_place = |to: &PathBuf| {
            to.ancestors().any(|above| places.contains(above))
                || (places.range(to.clone()..).next()).is_some_and(|place| place.starts_with(to))
        };
        runs_none = runs_none && !back.iter().any(to_a_place);
        let more: Vec<usize> = (0..links.len())
            .filter(|at| !may_lead[*at])
            .filter(|at| match &ends[*at] {
                LeadsTo::Nothing => false,
                LeadsTo::Inside(to) => to_a_place(to),
                LeadsTo::Outside(_) => !runs_none,
                LeadsTo::Unknown => true,
            })
            .collect();
        if more.is_empty() {
            break;
        }
        for at in more {
            may_lead[at] = true;
            let link = &links[at].path;
            if let (Some(folder), Some(name)) = (link.parent(), link.file_name()) {
                places.insert(canonical(folder).join(name));
            }
        }
    }
    links
        .iter()
        .zip(may_lead)
        .filter(|(_, may_lead)| *may_lead)
        .flat_map(|(link, _)| {
            let behind = first_below(&link.path, known)
                .flat_map(|repository| in_each(repository, std::slice::from_ref(repository), &[]));
            in_each(&link.path, &link.inside, &[])
                .into_iter()
                .chain(behind)
        })
        .collect()
}

/// What the search over a repository found, for the repository at `root`: it or one inside it.
struct Covered {
    top: PathBuf,
    /// The search's.
    id: u64,
    root: PathBuf,
    /// In the whole of `top`.
    found: Arc<Vec<Nested>>,
}

impl Covered {
    /// The repositories that run commands of their own in the one at `root` or in those inside
    /// it, without the trusted ones, and the folders that may have some.
    fn nested(&self) -> impl Iterator<Item = &Nested> {
        self.found
            .iter()
            .filter(|nested| nested.inside.starts_with(&self.root))
            .filter(|nested| nested.is_a_folder() || !is_free(&nested.folder()))
    }

    /// Reads or changes the search, unless another one replaced it.
    fn search<R>(&self, with: impl FnOnce(&mut Search) -> R) -> Option<R> {
        searches()
            .as_mut()
            .and_then(|all| all.get_mut(&self.top))
            .filter(|search| search.id == self.id)
            .map(with)
    }
}

/// The search that covers the repository at `root`. `None` when there is none: it was not opened,
/// and its opening will look. One still running is waited for with `wait`, else also `None`.
fn covered(root: &Path, wait: bool) -> Option<Covered> {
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
    loop {
        let search = all.as_ref()?.get(&top)?;
        if search.ended {
            return Some(Covered {
                id: search.id,
                found: search.found.clone(),
                top,
                root,
            });
        }
        if !wait {
            return None;
        }
        all = ONE_ENDED.wait(all).unwrap_or_else(|e| e.into_inner());
    }
}

/// Whether the repository at `root`, not trusted, has a repository in it that runs commands of
/// its own, or a folder that may have one: git is then kept out of the submodules wherever it
/// would go by itself.
pub(crate) fn has_nested(root: &Path) -> bool {
    !is_free(root) && covered(root, true).is_some_and(|covered| covered.nested().next().is_some())
}

/// The repository that runs commands of its own, inside another one opened, that `root` is in;
/// none for one opened by itself.
fn run_in(root: &Path) -> Option<(PathBuf, Nested)> {
    let covered = covered(root, true)?;
    let mut there = (covered.found.iter())
        .filter(|nested| nested.inside == covered.top && root.starts_with(nested.folder()))
        .peekable();
    // In a folder that is not known: the repository `root` is in, read now.
    let folder = there.peek()?.folder();
    let one = match there.find(|nested| !nested.is_a_folder()) {
        Some(one) => one.clone(),
        None => {
            let repository = root
                .ancestors()
                .take_while(|above| above.starts_with(&folder) && *above != covered.top)
                .find(|above| may_be_a_repository(above))?;
            let commands = commands_now(&covered, &[repository.to_path_buf()]).pop()?;
            if commands.is_empty() {
                return None;
            }
            in_each(repository, std::slice::from_ref(&covered.top), &commands).pop()?
        }
    };
    (!is_free(&one.folder())).then_some((covered.top, one))
}

/// Those of `gitlinks`, in the repository `inside`, that no one read and found to run nothing,
/// with their folder.
fn not_known_to_run_none<'a>(
    covered: &Covered,
    inside: &Path,
    gitlinks: impl IntoIterator<Item = &'a PathBuf>,
) -> Vec<(&'a PathBuf, PathBuf)> {
    let mut all: Vec<(&PathBuf, PathBuf)> = gitlinks
        .into_iter()
        .map(|path| (path, inside.join(path)))
        .collect();
    covered.search(|search| all.retain(|(_, folder)| !search.run_none.contains(folder)));
    all
}

/// What the repositories `folders`, which the search did not find, run: nothing for one read
/// before that ran none, else read now. What one in a folder that is not known has in it is not
/// known either, when it runs nothing.
fn commands_now(covered: &Covered, folders: &[PathBuf]) -> Vec<Vec<RepoCommand>> {
    let mut to_read: Vec<PathBuf> = folders.to_vec();
    covered.search(|search| to_read.retain(|folder| !search.run_none.contains(folder)));
    if to_read.is_empty() {
        return vec![Vec::new(); folders.len()];
    }
    let read = crate::trust::commands_of_submodules(&covered.top, &to_read);
    let commands: HashMap<PathBuf, Vec<RepoCommand>> = to_read.into_iter().zip(read).collect();
    let canonical = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
    let not_known: Vec<PathBuf> = (covered.found.iter())
        .filter(|nested| nested.is_a_folder())
        .flat_map(|nested| [nested.folder(), canonical(&nested.folder())])
        .collect();
    let run_none: Vec<(&PathBuf, bool)> = commands
        .iter()
        .filter(|(_, commands)| commands.is_empty())
        .map(|(folder, _)| {
            let is_in = |path: &Path| not_known.iter().any(|place| path.starts_with(place));
            (folder, is_in(folder) || is_in(&canonical(folder)))
        })
        .collect();
    covered.search(|search| {
        for (folder, in_a_folder) in run_none {
            if search.run_none.insert(folder.clone()) && in_a_folder {
                let itself = in_each(folder, std::slice::from_ref(folder), &[]);
                Arc::make_mut(&mut search.found).extend(itself);
            }
        }
    });
    folders
        .iter()
        .map(|folder| commands.get(folder).cloned().unwrap_or_default())
        .collect()
}

/// The settings the git command `args` started in `root` gets to stay out of the submodules, when
/// there may be a repository [`has_nested`] speaks of; without waiting for the search.
pub(crate) fn settings_to_stay_out(root: &Path, args: &[&str]) -> &'static [&'static str] {
    // A diff that would run one inside a submodule, whatever shows it.
    const WHILE_LOOKING: &[&str] = &["diff.submodule=short"];
    // A folder renamed on one side takes the submodules the other adds in it elsewhere.
    const MERGING: &[&str] = &["diff.submodule=short", "merge.directoryRenames=false"];
    const WITH_ONE: &[&str] = &[
        "diff.submodule=short",
        "merge.directoryRenames=false",
        "submodule.recurse=false",
    ];
    if searches().as_ref().is_none_or(HashMap::is_empty) || is_free(root) {
        return &[];
    }
    let Some(covered) = covered(root, false) else {
        return WHILE_LOOKING;
    };
    let mut folders = false;
    for nested in covered.nested() {
        // One in a submodule: a checkout that goes into it may take it to a commit no reference
        // leads to, which nobody looked at.
        if !nested.is_a_folder() || nested.inside != covered.root {
            return WITH_ONE;
        }
        folders = true;
    }
    // With folders of its own alone git does as anywhere: `before` looked for a submodule there.
    match folders {
        false => &[],
        true if a_submodule_may_move(root, args) => MERGING,
        true => WHILE_LOOKING,
    }
}

/// Whether the git command `args` in `root` merges commits that add a submodule or take one away:
/// a folder renamed on the other side could take it to a path no commit has. Only for a merge, in
/// a repository with a folder that is not known: the commits only one side has are listed.
fn a_submodule_may_move(root: &Path, args: &[&str]) -> bool {
    const AT_MOST: usize = 5_000;
    let Some(at) = crate::git::exec::subcommand_at(args) else {
        return false;
    };
    let named = &args[at + 1..];
    let has = |options: &[&str]| named.iter().any(|arg| options.contains(arg));
    let merges = match args[at] {
        "merge" | "rebase" | "cherry-pick" | "revert" | "pull" | "am" | "stash" => true,
        "checkout" | "switch" => has(&["-m", "--merge"]),
        // The one that ends a merge puts its autostash back.
        "commit" => crate::git::gitdir::resolve_git_dirs(root)
            .is_some_and(|dirs| dirs.git_dir.join("MERGE_AUTOSTASH").exists()),
        _ => false,
    };
    if !merges {
        return false;
    }
    let mut commits = commits_named(root, ["HEAD"].iter().chain(named).copied());
    if args[at] == "stash" {
        commits.extend(commits_named(root, ["refs/stash"].into_iter()));
    }
    // Commits no argument names, or that git would download one by one: not read is not safe.
    if ["am", "commit"].contains(&args[at]) || has(&["--stdin"]) || may_lack_trees(root) {
        return true;
    }
    if has(&["--continue", "--skip"]) {
        match commits_to_go_on_with(root) {
            Some(more) => commits.extend(more),
            None => return true,
        }
    }
    let moves = |args: &[&str], stdin: &str| {
        let listing = crate::git::exec::git_exec_stdin_bytes(root, args, stdin);
        listing.map_or(true, |listing| {
            let listed = Listing::read(&listing);
            listed.moves || listed.commits > AT_MOST
        })
    };
    let bases: Vec<&str> = (["merge-base", "--octopus"].into_iter())
        .chain(commits.iter().map(String::as_str))
        .collect();
    let base = crate::git::exec::git_exec(root, &bases).unwrap_or_default();
    let at_most = format!("--max-count={}", AT_MOST + 1);
    let staged = ["diff-index", "--cached", "--raw", "-z", "--no-abbrev"];
    let staged = [&staged[..], &["--ignore-submodules=none", "HEAD", "--"]].concat();
    moves(&staged, "")
        || moves(
            &log_of_gitlinks("--format=%H", &at_most),
            &lines(&commits, base.lines()),
        )
}

/// The commits left to an operation stopped midway: those its list and its state name. `None`
/// when there is no list to read.
fn commits_to_go_on_with(root: &Path) -> Option<Vec<String>> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(root)?.git_dir;
    let read = |file: &str| crate::git::gitdir::read_small_text(&git_dir.join(file));
    let state = [
        "ORIG_HEAD",
        "MERGE_HEAD",
        "REBASE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
    ];
    let mut commits = commits_named(root, state.into_iter());
    let mut listed = git_dir.join("MERGE_HEAD").exists();
    // One commit alone has no list.
    listed |= ["CHERRY_PICK_HEAD", "REVERT_HEAD"]
        .iter()
        .any(|head| git_dir.join(head).exists() && !git_dir.join("sequencer").exists());
    for file in ["sequencer/todo", "rebase-merge/git-rebase-todo"] {
        let Some(todo) = read(file) else { continue };
        listed = true;
        let ids: Vec<&str> = (todo.lines())
            .filter(|line| !line.starts_with('#'))
            .flat_map(|line| line.split_whitespace().skip(1).take(2))
            .filter(|word| word.len() >= 4 && word.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .collect();
        commits.extend(commits_named(root, ids.into_iter()));
    }
    listed.then_some(commits)
}

/// The commits `names` lead to: those git finds, with one git for all.
fn commits_named<'a>(root: &Path, names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut asked = String::new();
    for name in names.take_while(|name| *name != "--") {
        let name = match name {
            "-" => "@{-1}",
            option if option.starts_with('-') => match option.split_once('=') {
                Some((_, value)) if !value.is_empty() => value,
                _ => continue,
            },
            name => name,
        };
        // Both ends of a range. No name has a line break in it.
        for name in name.split("..").map(|end| end.trim_matches('.')) {
            if !name.is_empty() && !name.contains('\n') {
                asked += &format!("{name}^{{commit}}\n");
            }
        }
    }
    if asked.is_empty() {
        return Vec::new();
    }
    let check = ["cat-file", "--batch-check=%(objecttype) %(objectname)"];
    let answers = crate::git::exec::git_exec_stdin(root, &check, &asked).unwrap_or_default();
    let mut commits: Vec<String> = Vec::new();
    for id in answers
        .lines()
        .filter_map(|line| line.strip_prefix("commit "))
    {
        // Not "<name> missing", of a name that starts so.
        if id.bytes().all(|byte| byte.is_ascii_hexdigit()) && !commits.iter().any(|c| c == id) {
            commits.push(id.to_string());
        }
    }
    commits
}

/// The commits `with` and those they lead to, without `without` and theirs, for `--stdin`.
fn lines<'a>(with: &[String], without: impl Iterator<Item = &'a str>) -> String {
    let with = with.iter().map(|id| format!("{id}\n"));
    with.chain(without.map(|id| format!("^{id}\n"))).collect()
}

/// The `git log` that lists what the commits given on standard input change, a merge only what it
/// has from none of its parents; its pathspecs follow.
fn log_of_gitlinks<'a>(format: &'a str, more: &'a str) -> Vec<&'a str> {
    vec![
        // An older git stops at it with a pathspec that has no single file.
        "-c",
        "log.follow=false",
        "log",
        "-c",
        "-z",
        format,
        "--raw",
        "--root",
        "--full-history",
        "--no-abbrev",
        "--no-renames",
        "--no-show-signature",
        "--ignore-submodules=none",
        more,
        "--stdin",
        "--",
    ]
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
    let mut reached: Vec<Nested> = Vec::new();
    let mut looked_at = 0;
    let top = loop {
        let Some(covered) = covered(root, true) else {
            return Ok(());
        };
        if !reached.is_empty() || covered.found.len() == looked_at {
            break covered.top;
        }
        // Again when it reads a repository whose own submodules are not known.
        looked_at = covered.found.len();
        for (inside, there) in by_repository(&covered) {
            let in_index = in_the_index(&covered, &inside, &there)?;
            let in_history = if enters == Enters::History && in_index.len() < there.len() {
                // The names are the repository's the command runs in.
                let named = if inside == covered.root { named } else { &[] };
                has_a_submodule_there(&covered, &inside, &there, named)?
            } else {
                Vec::new()
            };
            for nested in in_index.into_iter().chain(in_history) {
                if !reached.iter().any(|r| r.folder() == nested.folder()) {
                    reached.push(nested);
                }
            }
        }
    };
    if reached.is_empty() {
        return Ok(());
    }
    refused(&top, reached, nothing_done)
}

/// The refusal for `reached`, which the next refresh asks about.
fn refused(top: &Path, reached: Vec<Nested>, nothing_done: &str) -> AppResult<()> {
    let not_all_here = |n: &Nested| n.commands.iter().all(|c| c.command == NOT_ALL_HERE);
    let why = match reached.iter().all(not_all_here) {
        true => Some(format!(
            "'{}' cannot be looked into, and this partial clone does not have what tells whether a submodule is in it",
            shown(top, &reached[0])
        )),
        false => None,
    };
    let names: Vec<String> = reached.iter().map(|nested| shown(top, nested)).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let commands = reached.into_iter().flat_map(|n| n.commands).collect();
    let mut refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    refused.retain(|(at, _)| at != top);
    refused.push((top.to_path_buf(), commands));
    Err(AppError::Refused(format!(
        "{nothing_done}: {} (trust this repository first)",
        why.unwrap_or_else(|| format!("the {}", said_of(&names)))
    )))
}

/// What is covered, by the repository each is in.
fn by_repository(covered: &Covered) -> Vec<(PathBuf, Vec<Nested>)> {
    let mut by: Vec<(PathBuf, Vec<Nested>)> = Vec::new();
    for nested in covered.nested() {
        match by.iter_mut().find(|(inside, _)| *inside == nested.inside) {
            Some((_, there)) => there.push(nested.clone()),
            None => by.push((nested.inside.clone(), vec![nested.clone()])),
        }
    }
    by
}

fn shown(top: &Path, nested: &Nested) -> String {
    let folder = nested.folder();
    as_git_writes(folder.strip_prefix(top).unwrap_or(&folder))
}

/// `path` with `/` between its folders; elsewhere than on Windows a `\\` is a letter of a name.
fn as_git_writes(path: &Path) -> String {
    let path = path.to_string_lossy();
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.into_owned()
    }
}

/// Whether `path` is `folder` or in it, as a system that ignores case has them.
fn is_in_any_case(path: &Path, folder: &Path) -> bool {
    let mut parts = path.components();
    folder.components().all(|part| {
        parts.next().is_some_and(|other| {
            part == other
                || part.as_os_str().to_string_lossy().to_lowercase()
                    == other.as_os_str().to_string_lossy().to_lowercase()
        })
    })
}

/// The submodules at `gitlinks` of the repository `inside` that run commands of their own: those
/// of `there`, and those in a folder of `there`, which are read now. A path is compared as the
/// system finds it, in another case or through a link too. Not one the user staged or trusts.
fn those_that_run<'a>(
    covered: &Covered,
    inside: &Path,
    there: &[Nested],
    gitlinks: impl IntoIterator<Item = &'a PathBuf>,
) -> Vec<Nested> {
    let canonical = |path: &Path| std::fs::canonicalize(path).ok();
    // The places of `there`, when a path is not one of them as it is written.
    let mut places: Option<Vec<Option<PathBuf>>> = None;
    let mut reached: Vec<Nested> = Vec::new();
    let mut to_read: Vec<PathBuf> = Vec::new();
    for (path, folder) in not_known_to_run_none(covered, inside, gitlinks) {
        if !may_be_a_repository(&folder) {
            continue;
        }
        let runs = |nested: &&Nested| !nested.is_a_folder();
        let mut one = there.iter().find(|n| n.path == *path && runs(n));
        let mut in_a_folder = there.iter().any(|n| is_in_any_case(path, &n.path));
        if one.is_none()
            && let Some(real) = canonical(&folder)
        {
            let places = places
                .get_or_insert_with(|| there.iter().map(|n| canonical(&n.folder())).collect());
            let at = |place: &Option<PathBuf>| place.as_ref().is_some_and(|place| *place == real);
            one = (there.iter().zip(&*places))
                .find(|(nested, place)| at(place) && runs(nested))
                .map(|(nested, _)| nested);
            in_a_folder |= (places.iter().flatten()).any(|place| real.starts_with(place));
        }
        match one {
            Some(nested) if nested.staged => {}
            Some(nested) => reached.push(nested.clone()),
            None if in_a_folder => to_read.push(folder),
            None => {}
        }
    }
    let commands = commands_now(covered, &to_read);
    for (folder, commands) in to_read.iter().zip(commands) {
        if !commands.is_empty() && !is_free(folder) {
            reached.extend(in_each(folder, &[inside.to_path_buf()], &commands));
        }
    }
    reached
}

/// The submodules in the index of the repository `inside` that [`those_that_run`] tells. A
/// `stat` while the index stays the one that had none; one just written is read again the next
/// time, as it may change in the same instant and keep its size.
fn in_the_index(covered: &Covered, inside: &Path, there: &[Nested]) -> AppResult<Vec<Nested>> {
    let now = std::time::SystemTime::now();
    let stamp = index_stamp(inside).filter(|stamp| !may_change_unseen(stamp, now));
    let same = covered.search(|search| {
        let known = search.without.get(inside).and_then(|known| known.index);
        stamp.is_some() && known == stamp
    });
    if same == Some(true) {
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
    let found = those_that_run(covered, inside, there, &gitlinks);
    if found.is_empty() {
        covered.search(|search| {
            let known = search.without.entry(inside.to_path_buf()).or_default();
            known.index = stamp;
        });
    }
    Ok(found)
}

/// The submodules of the repository `inside` that [`those_that_run`] tells, in a commit that
/// `HEAD`, a reference, their logs or one of `named` leads to. Nothing is read while no reference
/// moved; then one `git log` of those folders, for the commits not looked at before, those of
/// `named` too: all of them again when their history is cut elsewhere ([`Cut`]). In a partial
/// clone without the trees of its history, which git would download commit by commit, all of
/// them: not read is not safe.
fn has_a_submodule_there(
    covered: &Covered,
    inside: &Path,
    there: &[Nested],
    named: &[&str],
) -> AppResult<Vec<Nested>> {
    if may_lack_trees(inside) {
        let not_read = |nested: &Nested| Nested {
            commands: vec![RepoCommand {
                source: format!("submodules in {}/", shown(&covered.top, nested)),
                command: NOT_ALL_HERE.to_string(),
                kind: CommandKind::Runs,
            }],
            ..nested.clone()
        };
        return Ok(there
            .iter()
            .filter(|nested| !nested.staged)
            .map(|nested| match nested.is_a_folder() {
                true => not_read(nested),
                false => nested.clone(),
            })
            .collect());
    }
    let (history, cut) = (history_of(inside), cut_of(inside));
    let (same, mut tips, mut gitlinks) = covered
        .search(|search| {
            let known = search.without.entry(inside.to_path_buf()).or_default();
            if cut.is_none() || known.cut != cut {
                (known.history, known.cut) = (None, cut);
                known.tips.clear();
            }
            let same = history.is_some() && known.history == history;
            (same, known.tips.clone(), known.gitlinks.clone())
        })
        .unwrap_or_default();
    let mut to_look: Vec<String> = Vec::new();
    if !same {
        let tips_now = |head: &[&str]| {
            let args = ["rev-list", "--no-walk=unsorted", "--all", "--reflog"];
            crate::git::exec::git_exec(inside, &[&args[..], head].concat())
        };
        // Before the first commit there is no `HEAD`.
        let now = tips_now(&["HEAD"]).or_else(|_| tips_now(&[]))?;
        let now: HashSet<String> = now.lines().map(str::to_string).collect();
        // One no reference leads to any more may be gone.
        tips.retain(|tip| now.contains(tip));
        to_look.extend(now.into_iter().filter(|tip| !tips.contains(tip)));
    }
    let others = commits_named(inside, named.iter().copied());
    to_look.extend(others.into_iter().filter(|id| !tips.contains(id)));
    if !to_look.is_empty() {
        let pathspecs = pathspecs(there);
        let mut args = log_of_gitlinks("--format=", "--raw");
        if !pathspecs.iter().any(String::is_empty) {
            args.extend(pathspecs.iter().map(String::as_str));
        }
        let stdin = lines(&to_look, tips.iter().map(String::as_str));
        let listing = crate::git::exec::git_exec_stdin_bytes(inside, &args, &stdin)?;
        gitlinks.extend(Listing::read(&listing).paths);
    }
    let found = those_that_run(covered, inside, there, &gitlinks);
    if found.is_empty() {
        tips.extend(to_look);
        covered.search(|search| {
            let known = search.without.entry(inside.to_path_buf()).or_default();
            known.gitlinks.extend(gitlinks);
            // Not when another command saw the history cut elsewhere meanwhile.
            if known.cut == cut {
                (known.history, known.tips) = (history, tips);
            }
        });
    }
    Ok(found)
}

const NOT_ALL_HERE: &str = "(could not be read: a folder CtrlGit cannot look into, and a partial clone without the trees of its history)";

/// Whether the repository at `root` is a partial clone that left out more than files.
fn may_lack_trees(root: &Path) -> bool {
    if !crate::ops::is_partial_clone(&root.to_string_lossy()) {
        return false;
    }
    let filters = r"^remote\..*\.partialclonefilter$";
    let filters = crate::git::exec::git_exec(root, &["config", "-z", "--get-regexp", filters]);
    let filters = filters.unwrap_or_default();
    let mut filters = filters.split_terminator('\0').peekable();
    filters.peek().is_none()
        || !filters.all(|entry| {
            (entry.split_once('\n')).is_some_and(|(_, filter)| filter.starts_with("blob:"))
        })
}

/// [`pathspec`] of each of `there`; of the first folder of their paths when they are many, which a
/// command line does not hold.
fn pathspecs(there: &[Nested]) -> Vec<String> {
    const MANY: usize = 100;
    let mut all: Vec<String> = there.iter().map(|n| pathspec(&n.path)).collect();
    if all.len() > MANY {
        let first = |path: &Path| {
            path.components()
                .next()
                .map(|c| PathBuf::from(c.as_os_str()))
        };
        all = (there.iter())
            .map(|n| pathspec(&first(&n.path).unwrap_or_default()))
            .collect();
    }
    all.sort();
    all.dedup();
    if all.len() > MANY {
        // The whole history.
        all = vec![String::new()];
    }
    all
}

/// The folder `path` for git, in any case; its folders above in ASCII when it has other
/// letters, which a system may keep in another form than the commits (empty when there is none).
fn pathspec(path: &Path) -> String {
    let path = as_git_writes(path);
    // Linux keeps a name byte for byte.
    let as_it_is = path.is_ascii() || (cfg!(target_os = "linux") && !path.contains('\u{fffd}'));
    let plain: Vec<&str> = if as_it_is {
        vec![path.as_str()]
    } else {
        path.split('/').take_while(|part| part.is_ascii()).collect()
    };
    match plain.join("/") {
        plain if plain.is_empty() => plain,
        plain => format!(":(top,literal,icase){plain}"),
    }
}

/// What a `--raw -z` listing, of a log (`-c` for its merges) or of a diff, says of gitlinks.
#[derive(Default)]
struct Listing {
    /// Their paths, before or after a change.
    paths: HashSet<PathBuf>,
    /// One comes where there was none, or goes.
    moves: bool,
    /// The commits listed, with their id as format.
    commits: usize,
}

impl Listing {
    fn read(listing: &[u8]) -> Self {
        let mut read = Self::default();
        let mut fields = listing.split(|byte| *byte == 0);
        while let Some(field) = fields.next() {
            let field = field.trim_ascii_start();
            // `:<mode> <mode> <id> <id> <status>`, then the path; a `:` and a mode more for each
            // other parent of a merge.
            let parents = field.iter().take_while(|byte| **byte == b':').count();
            if parents == 0 {
                read.commits += usize::from(!field.is_empty());
                continue;
            }
            let Some(path) = fields.next() else { break };
            let meta = String::from_utf8_lossy(&field[parents..]);
            let modes: Vec<&str> = meta.split(' ').take(parents + 1).collect();
            let [before @ .., after] = &modes[..] else {
                continue;
            };
            let was = before.contains(&"160000");
            let always_was = before.iter().all(|mode| *mode == "160000");
            let is = *after == "160000";
            if (was || is)
                && let Ok(path) = gix::path::from_byte_slice(path)
            {
                read.moves |= !(is && always_was);
                read.paths.insert(path.to_path_buf());
            }
        }
        read
    }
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
    let Some(covered) = covered(root, wait) else {
        return Ok(commands);
    };
    for (inside, there) in by_repository(&covered) {
        for nested in in_the_index(&covered, &inside, &there)? {
            for command in nested.commands {
                if !commands.contains(&command) {
                    commands.push(command);
                }
            }
        }
    }
    Ok(commands)
}

/// The commands that keep a fetch out of the submodules of `root` at `paths`, for each. One that
/// neither the check nor the search read (it came since, or is behind a link) is read now.
pub(crate) fn commands_to_enter(root: &Path, paths: &[PathBuf]) -> Vec<Vec<RepoCommand>> {
    if paths.is_empty() {
        return Vec::new();
    }
    let Some(covered) = covered(root, true) else {
        return crate::trust::commands_of_submodules(root, paths);
    };
    let folders: Vec<PathBuf> = paths.iter().map(|path| root.join(path)).collect();
    let found = |folder: &PathBuf| {
        (covered.found.iter())
            .find(|nested| !nested.is_a_folder() && nested.folder() == *folder)
            .map(|nested| nested.commands.clone())
    };
    let others: Vec<PathBuf> = (folders.iter())
        .filter(|folder| found(folder).is_none())
        .cloned()
        .collect();
    let mut now = commands_now(&covered, &others).into_iter();
    folders
        .iter()
        .map(|folder| found(folder).unwrap_or_else(|| now.next().unwrap_or_default()))
        .collect()
}

/// The user staged the nested repository at `path` of `root`, or adds it as a submodule, after
/// `ops::NestedTrust` said that reading it runs nothing.
pub(crate) fn staged_by_the_user(root: &Path, path: &str) {
    let folder = root.join(path.trim_end_matches('/'));
    let Some(covered) = covered(root, true) else {
        return;
    };
    let is_it = |nested: &Nested| !nested.is_a_folder() && nested.folder() == folder;
    let mut more = Vec::new();
    if !covered.found.iter().any(is_it) && covered.nested().next().is_some() {
        // In a folder that is not known: what a fetch in it would run.
        let commands = commands_now(&covered, std::slice::from_ref(&folder)).pop();
        if let Some(commands) = commands.filter(|commands| !commands.is_empty()) {
            more = in_each(&folder, std::slice::from_ref(&covered.root), &commands);
        }
    }
    covered.search(|search| {
        let found = Arc::make_mut(&mut search.found);
        found.extend(more);
        for nested in found.iter_mut().filter(|nested| is_it(nested)) {
            nested.staged = true;
        }
    });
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

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    #[test]
    fn repo_trust__a_search_that_stops_leaves_every_submodule_to_be_read() {
        let top = std::env::temp_dir();
        let known = HashSet::from([top.join("lib")]);
        let mut found = found_by(&top, &known, |_, _| {
            panic!("a test of the search that stops")
        });
        found.sort_by(|a, b| a.inside.cmp(&b.inside));
        let inside: Vec<&Path> = found.iter().map(|n| n.inside.as_path()).collect();
        assert_eq!(inside, [&*top, &*top.join("lib")]);
        for nested in &found {
            assert!(nested.is_a_folder() && nested.path.as_os_str().is_empty());
        }
        assert_eq!(pathspecs(&found[..1]), [""], "the whole history");
    }

    #[test]
    fn repo_trust__many_folders_fit_a_command_line() {
        let top = Path::new("/top");
        let in_top = |count: usize, name: &dyn Fn(usize) -> String| -> Vec<Nested> {
            (0..count)
                .flat_map(|i| in_each(&top.join(name(i)), &[top.to_path_buf()], &[]))
                .collect()
        };
        assert_eq!(pathspecs(&in_top(100, &|i| format!("a/{i}"))).len(), 100);
        assert_eq!(
            pathspecs(&in_top(101, &|i| format!("a/{i}"))),
            [":(top,literal,icase)a"]
        );
        assert_eq!(pathspecs(&in_top(101, &|i| format!("{i}/a"))), [""]);
    }
}
