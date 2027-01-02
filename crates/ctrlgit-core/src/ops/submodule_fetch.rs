//! What *Fetch* and *Pull* bring of the submodules. In a repository the user trusts git fetches
//! inside them itself. In any other one git fetches the repository alone (`git::exec` keeps
//! every git of CtrlGit out of the submodules), and CtrlGit then fetches in the submodules git
//! would have: those whose commits the new commits change (`fetch.recurseSubmodules=on-demand`,
//! git's default), or every one with `true`. It looks first at what each one runs, which a git
//! that goes from one to the others by itself leaves no moment for: a submodule not looked at
//! that runs commands of its own is left out, and said ([`NotEntered`]).
//!
//! What git does is kept (`submodule.c`, `fetch_submodules`): the submodules' names from the
//! `.gitmodules` of the commits, `submodule.<name>.fetchRecurseSubmodules`, `submodule.recurse`,
//! `submodule.<name>.active`, a submodule not checked out fetched in its clone under `modules/`,
//! `submodule.fetchJobs`, a commit no branch has asked for by its id, and the same inside each
//! one. Costs, only in a repository with submodules: the references read before and after, in
//! process; with something new, the new commits' trees, in process when it can.

use super::submodule_push::{declared_here, fetched_gitlinks, may_have_submodules};
use super::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The submodules a fetch did not go into, because they run commands of their own and nobody
/// trusted them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct NotEntered {
    /// Their paths, from the top.
    pub submodules: Vec<String>,
    /// What the pull with that fetch left on no branch, to say ([`super::CommitsLeft::said`]).
    pub left: Option<String>,
}

impl NotEntered {
    /// What the status bar adds to the fetch's own words; `None` when every one was fetched.
    pub fn said(&self) -> Option<String> {
        if self.submodules.is_empty() {
            return None;
        }
        let names: Vec<&str> = self.submodules.iter().map(String::as_str).collect();
        let (it, open) = match names.len() {
            1 => ("it was", "open it and trust it first"),
            _ => ("they were", "open them and trust them first"),
        };
        Some(format!(
            "The {}: {it} not fetched ({open})",
            crate::trust_nested::said_of(&names)
        ))
    }

    /// `message` and what was left out.
    pub fn after(&self, message: String) -> String {
        match self.said() {
            Some(said) => format!("{message}. {said}"),
            None => message,
        }
    }

    /// What was left out, then what was left behind: what the status bar adds to a pull's own words.
    pub fn all_said(&self) -> Option<String> {
        match (self.said(), &self.left) {
            (Some(out), Some(left)) => Some(super::and_left(&out, Some(left))),
            (out, left) => out.or_else(|| left.clone()),
        }
    }
}

/// How a fetch goes into the submodules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recursion {
    Never,
    /// Those whose commits changed.
    OnDemand,
    Always,
}

impl Recursion {
    /// The value of `fetch.recurseSubmodules` (or a submodule's `fetchRecurseSubmodules`).
    fn read(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" => Recursion::Always,
            "false" | "no" | "off" | "" => Recursion::Never,
            number => match number.parse::<i64>() {
                Ok(0) => Recursion::Never,
                Ok(_) => Recursion::Always,
                Err(_) => Recursion::OnDemand,
            },
        }
    }

    /// Set for the repository at `root`: the last of `fetch.recurseSubmodules` and
    /// `submodule.recurse` git reads. In process when it can, else one `git config`.
    fn set_for(root: &str) -> Option<Self> {
        let (key, value) = last_recursion(root)?;
        Some(match Self::read(&value) {
            Recursion::OnDemand if key == "submodule.recurse" => Recursion::Never,
            recursion => recursion,
        })
    }
}

/// The setting that makes a git of the repository at `root` fetch in its submodules as its own
/// settings say, over `NOT_IN_THE_SUBMODULES`.
pub(super) fn fetch_setting(root: &str) -> String {
    let set = last_recursion(root).map(|(_, value)| value);
    let set = set.unwrap_or_else(|| "on-demand".to_string());
    format!("fetch.recurseSubmodules={set}")
}

fn last_recursion(root: &str) -> Option<(String, String)> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_push::fetch_recursion(root) {
            Ok(last) => return last,
            Err(e) => log::debug!("in-process fetch.recurseSubmodules fell back to git: {e}"),
        }
    }
    let listing = git_exec(
        root,
        &[
            "config",
            "-z",
            "--get-regexp",
            r"^(fetch\.recursesubmodules|submodule\.recurse)$",
        ],
    )
    .ok()?;
    let last = listing.split('\0').rfind(|entry| !entry.is_empty())?;
    let (key, value) = last.split_once('\n').unwrap_or((last, "true"));
    Some((key.to_string(), value.to_string()))
}

/// Runs `fetch`, which fetches the repository at `root` (a fetch, a pull, or another program that
/// runs one), then fetches in its submodules as the module says; `prune`: the Auto-Prune setting, read
/// again in each of them ([`super::prune`]). In a repository the user trusts, `fetch` alone.
///
/// A submodule that could not be fetched is an error, as it is git's, after what `fetch` did.
pub(crate) fn with_submodules<T>(
    root: &str,
    prune: bool,
    fetch: impl FnOnce() -> AppResult<T>,
) -> (AppResult<T>, NotEntered) {
    let mut left = NotEntered::default();
    let fetched = fetch_level(root, "", prune, 0, fetch, &mut left);
    (fetched, left)
}

/// [`with_submodules`] of the repository at `root`, whose submodules are said with `prefix`.
fn fetch_level<T>(
    root: &str,
    prefix: &str,
    prune: bool,
    depth: usize,
    fetch: impl FnOnce() -> AppResult<T>,
    left: &mut NotEntered,
) -> AppResult<T> {
    if depth > crate::git::parse::NESTED_SUBMODULE_DEPTH
        || crate::trust_nested::is_free(Path::new(root))
    {
        return fetch();
    }
    let set = Recursion::set_for(root);
    let recursion = set.unwrap_or(Recursion::OnDemand);
    if recursion == Recursion::Never
        || (recursion == Recursion::OnDemand && !may_have_submodules(root, "HEAD"))
    {
        return fetch();
    }
    let before = reference_ids(root);
    let fetched = fetch();
    if fetched
        .as_ref()
        .err()
        .is_some_and(|error| crate::git::exec::is_cancelled(&error.to_string()))
    {
        return fetched;
    }
    let entered = before.and_then(|before| enter(root, prefix, prune, depth, set, &before, left));
    let fetched = fetched?;
    entered.map(|()| fetched)
}

/// The ids of every reference, in process when it can, else one `git for-each-ref`.
fn reference_ids(root: &str) -> AppResult<Vec<String>> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_push::reference_ids(root) {
            Ok(ids) => return Ok(ids),
            Err(e) => log::debug!("in-process references fell back to git: {e}"),
        }
    }
    let ids: BTreeSet<String> = git_exec(root, &["for-each-ref", "--format=%(objectname)"])?
        .lines()
        .map(str::to_string)
        .collect();
    Ok(ids.into_iter().collect())
}

/// A submodule to fetch in.
struct Task {
    /// As the user reads it.
    shown: String,
    place: Place,
    /// The commits the repository records for it now, when they changed.
    commits: Vec<String>,
    always: bool,
}

enum Place {
    /// Its folder, checked out.
    Folder(PathBuf),
    /// Its clone, not checked out.
    GitFolder(PathBuf),
}

/// Fetches in the submodules of `root` after its fetch, which found the references `before`.
fn enter(
    root: &str,
    prefix: &str,
    prune: bool,
    depth: usize,
    set: Option<Recursion>,
    before: &[String],
    left: &mut NotEntered,
) -> AppResult<()> {
    let known: HashSet<&String> = before.iter().collect();
    let new: Vec<String> = reference_ids(root)?
        .into_iter()
        .filter(|id| !known.contains(id))
        .collect();
    let changed = if new.is_empty() {
        Default::default()
    } else {
        fetched_gitlinks(root, &new, before)?.changed
    };
    let here = declared_here(root);
    // Set for the repository, it wins over what is set for each submodule, as git reads them.
    let own = if set.is_some() {
        HashMap::new()
    } else {
        let names: BTreeSet<&str> = here
            .keys()
            .map(String::as_str)
            .chain(
                changed
                    .keys()
                    .map(|gitlink| gitlink.name.as_deref().unwrap_or(gitlink.path.as_str())),
            )
            .collect();
        own_recursion(root, &names.into_iter().collect::<Vec<_>>())
    };
    if changed.is_empty()
        && set != Some(Recursion::Always)
        && !own.values().any(|own| *own == Recursion::Always)
    {
        return Ok(());
    }
    let tasks = tasks(root, prefix, set, changed, &here, &own, left);
    let jobs = jobs(root);
    let cancel = crate::git::exec::current_cancel();
    let done = crate::worker_pool::map_on(jobs, &tasks, |task| {
        let run = || {
            let mut left = NotEntered::default();
            let fetched = fetch_in(task, prune, depth, &mut left);
            (fetched, left)
        };
        match &cancel {
            Some(cancel) => crate::git::exec::cancellable(cancel.clone(), run),
            None => run(),
        }
    });
    let mut failed = Vec::new();
    for (task, (fetched, not_entered)) in tasks.iter().zip(done) {
        left.submodules.extend(not_entered.submodules);
        if let Err(error) = fetched {
            let error = git_message(&error).trim().to_string();
            if crate::git::exec::is_cancelled(&error) {
                return Err(AppError::GitError(error));
            }
            failed.push(format!("{}: {error}", task.shown));
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        // git's own words for it.
        Err(AppError::GitError(format!(
            "Errors during submodule fetch:\n{}",
            failed.join("\n")
        )))
    }
}

/// How many submodules are fetched at once: `submodule.fetchJobs`, else `fetch.parallel`, else
/// one, as git; `0` is as many as git thinks fit.
fn jobs(root: &str) -> usize {
    ["submodule.fetchJobs", "fetch.parallel"]
        .iter()
        .find_map(|key| config_value(root, key)?.trim().parse::<usize>().ok())
        .map_or(1, |jobs| if jobs == 0 { 8 } else { jobs.min(32) })
}

fn config_value(root: &str, key: &str) -> Option<String> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::config_string(root, key) {
            Ok(value) => return value,
            Err(e) => log::debug!("in-process {key} fell back to git: {e}"),
        }
    }
    git_exec(root, &["config", "--get", key]).ok()
}

/// The submodules git would fetch in, those not to go into said in `left`.
fn tasks(
    root: &str,
    prefix: &str,
    set: Option<Recursion>,
    changed: BTreeMap<crate::git::inproc_push::Gitlink, BTreeSet<String>>,
    here: &HashMap<String, String>,
    own: &HashMap<String, Recursion>,
    left: &mut NotEntered,
) -> Vec<Task> {
    let top = Path::new(root);
    let modules =
        crate::git::gitdir::resolve_git_dirs(top).map(|dirs| dirs.git_dir.join("modules"));
    let name_at: HashMap<&str, &str> = here
        .iter()
        .map(|(name, path)| (path.as_str(), name.as_str()))
        .collect();
    // By name: where the new commits have it, and the commits they record. git names one without
    // an entry in `.gitmodules` after its path.
    let mut of_name: BTreeMap<String, (Vec<String>, BTreeSet<String>, bool)> = BTreeMap::new();
    for (gitlink, commits) in changed {
        let declared = gitlink.name.is_some();
        let name = gitlink.name.unwrap_or_else(|| gitlink.path.clone());
        let entry = of_name.entry(name).or_default();
        entry.0.push(gitlink.path);
        entry.1.extend(commits);
        entry.2 |= declared;
    }
    // Those of the index first, then those only the new commits have.
    let mut asked: Vec<(String, String, bool)> = super::submodule::index_gitlinks_with_ids(root)
        .into_iter()
        .map(|(path, _)| {
            let name = name_at
                .get(path.as_str())
                .map_or_else(|| path.clone(), |name| name.to_string());
            (name, path, true)
        })
        .collect();
    for (name, (paths, _, declared)) in &of_name {
        if *declared {
            asked.extend(paths.iter().map(|path| (name.clone(), path.clone(), false)));
        }
    }
    let names: BTreeSet<&str> = asked.iter().map(|(name, ..)| name.as_str()).collect();
    let names: Vec<&str> = names.into_iter().collect();
    let config = crate::git::parse::submodule_config(root, &names, false, true);
    let mut seen = HashSet::new();
    let mut found: Vec<(PathBuf, Task)> = Vec::new();
    let mut clones = Vec::new();
    for (name, path, in_index) in &asked {
        if seen.contains(name) || !crate::git::parse::is_path_inside(path) {
            continue;
        }
        let commits: Vec<String> = of_name
            .get(name)
            .map(|(_, commits, _)| commits.iter().cloned().collect())
            .unwrap_or_default();
        // A repository embedded with `git add`, which no `.gitmodules` declares, git fetches only
        // when told to for the whole repository.
        let declared =
            here.contains_key(name) || of_name.get(name).is_some_and(|(_, _, declared)| *declared);
        let recursion = match (set, own.get(name.as_str())) {
            (Some(set), _) => set,
            (None, Some(own)) => *own,
            (None, None) if declared => Recursion::OnDemand,
            (None, None) => Recursion::Never,
        };
        let wanted = match recursion {
            Recursion::Never => false,
            Recursion::OnDemand => !commits.is_empty(),
            Recursion::Always => true,
        };
        if !wanted || (!in_index && !is_active(config.as_ref(), name, path)) {
            continue;
        }
        let task = |place| Task {
            shown: format!("{prefix}{path}"),
            place,
            commits: commits.clone(),
            always: recursion == Recursion::Always,
        };
        let folder = top.join(path);
        if crate::trust::is_a_repository(&folder) {
            seen.insert(name.clone());
            found.push((PathBuf::from(path), task(Place::Folder(folder))));
        } else if let Some(clone) = modules
            .as_ref()
            .filter(|_| crate::git::parse::is_path_inside(name))
            .map(|modules| modules.join(name))
            .filter(|clone| crate::git::exec::git_directory(clone) == Some(true))
        {
            seen.insert(name.clone());
            clones.push(task(Place::GitFolder(clone)));
        }
    }
    let paths: Vec<PathBuf> = found.iter().map(|(path, _)| path.clone()).collect();
    let commands = crate::trust_nested::commands_to_enter(top, &paths);
    let mut tasks = Vec::new();
    for ((_, task), commands) in found.into_iter().zip(commands) {
        let trusted = match &task.place {
            Place::Folder(folder) => !commands.is_empty() && crate::trust_nested::is_free(folder),
            Place::GitFolder(_) => false,
        };
        if commands.is_empty() || trusted {
            tasks.push(task);
        } else {
            left.submodules.push(task.shown);
        }
    }
    // The check read the clones git makes under `modules/`; the name of a submodule may lead to
    // another folder there, which git takes all the same.
    for task in clones {
        let runs_none = match &task.place {
            Place::GitFolder(clone) => crate::trust::commands_of_clone(top, clone).is_empty(),
            Place::Folder(_) => true,
        };
        if runs_none {
            tasks.push(task);
        } else {
            left.submodules.push(task.shown);
        }
    }
    tasks
}

/// Whether git takes the submodule `name` at `path` for active (`is_submodule_active`); one it
/// cannot tell of counts.
fn is_active(config: Option<&crate::git::parse::SubmoduleConfig>, name: &str, path: &str) -> bool {
    let Some(config) = config else { return true };
    let own = config.active.get(name).map(String::as_str);
    if own.is_none() && config.active_specs.is_empty() {
        return config.urls.contains_key(name);
    }
    crate::git::submodule_url::is_active(own, &config.active_specs, path) != Some(false)
}

/// `submodule.<name>.fetchRecurseSubmodules` of each of `names` that has one, in the settings
/// of the repository, else in `.gitmodules`.
fn own_recursion(root: &str, names: &[&str]) -> HashMap<String, Recursion> {
    let mut own = HashMap::new();
    if names.is_empty() {
        return own;
    }
    let mut add = |key: &str, value: &str| {
        let Some((name, field)) = key
            .strip_prefix("submodule.")
            .and_then(|rest| rest.rsplit_once('.'))
        else {
            return;
        };
        if field.eq_ignore_ascii_case("fetchrecursesubmodules") {
            own.insert(name.to_string(), Recursion::read(value));
        }
    };
    let listing = crate::git::parse::gitmodules_listing(root, false).unwrap_or_default();
    for (key, value) in crate::git::parse::config_z_entries(&listing) {
        add(key, value);
    }
    let keys: Vec<String> = names
        .iter()
        .map(|name| format!("submodule.{name}.fetchRecurseSubmodules"))
        .collect();
    let in_process = crate::git::inproc::enabled()
        .then(|| crate::git::inproc::config_strings_of(root, &keys).ok())
        .flatten();
    match in_process {
        Some(values) => {
            for (key, value) in keys.iter().zip(values) {
                if let Some(value) = value {
                    add(key, &value);
                }
            }
        }
        None => {
            let listing = git_exec(
                root,
                &[
                    "config",
                    "-z",
                    "--get-regexp",
                    r"^submodule\..*\.fetchrecursesubmodules$",
                ],
            )
            .unwrap_or_default();
            for (key, value) in crate::git::parse::config_z_entries(&listing) {
                add(key, value);
            }
        }
    }
    own
}

/// Fetches in one submodule, and in those inside it: nothing when its references reach the
/// commits recorded already.
fn fetch_in(task: &Task, prune: bool, depth: usize, left: &mut NotEntered) -> AppResult<()> {
    let (at, before): (&Path, &[&str]) = match &task.place {
        Place::Folder(folder) => (folder, &[]),
        Place::GitFolder(clone) => (clone, &["--git-dir=.", "--work-tree=."]),
    };
    let sub = at.to_string_lossy().into_owned();
    if !task.always && has_commits(&sub, before, &task.commits) {
        return Ok(());
    }
    let pruning = super::prune::Pruning::in_submodule(&sub, before, prune)
        // `git fetch` alone: of one remote.
        .of_remote(|| super::remote::pull_remote(&sub));
    let fetch = pruning.given_to(&["fetch"]);
    pruning.before_the_fetch(&sub, before, false)?;
    let run = |more: &[&str]| git_exec(&sub, &[before, &fetch, more].concat()).map(drop);
    match &task.place {
        Place::Folder(_) => {
            let inside = format!("{}/", task.shown);
            fetch_level(&sub, &inside, prune, depth + 1, || run(&[]), left)?;
        }
        Place::GitFolder(_) => run(&[])?,
    }
    // On none of the branches fetched: asked for by their ids, from the remote git asks.
    if !task.commits.is_empty() && !has_commits(&sub, before, &task.commits) {
        let mut more = vec!["origin"];
        more.extend(task.commits.iter().map(String::as_str));
        run(&more)?;
    }
    Ok(())
}

/// Whether the references of the submodule reach every one of `commits`.
fn has_commits(sub: &str, before: &[&str], commits: &[String]) -> bool {
    if commits.is_empty() {
        return true;
    }
    if before.is_empty() && crate::git::inproc::enabled() {
        match crate::git::inproc_push::references_reach(sub, commits) {
            Ok(has) => return has,
            Err(e) => log::debug!("in-process reachable commits fell back to git: {e}"),
        }
    }
    let mut args = before.to_vec();
    args.extend(["rev-list", "-n", "1"]);
    args.extend(commits.iter().map(String::as_str));
    args.extend(["--not", "--all"]);
    git_exec(sub, &args).is_ok_and(|only_here| only_here.trim().is_empty())
}

/// Whether `submodule.recurse` is on for the repository at `root`: git then updates the submodules
/// with a checkout, a reset or a pull. In process when it can, else one `git config`.
pub(crate) fn updates_submodules(root: &str) -> bool {
    config_value(root, "submodule.recurse")
        .is_some_and(|value| Recursion::read(&value) == Recursion::Always)
}
