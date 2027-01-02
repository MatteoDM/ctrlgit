//! What goes with a linked worktree: its files no commit holds, the commits only its `HEAD` names, the
//! operation stopped in it, and the clones of its submodules, which live in its own Git directory. Read
//! on a thread for the question of *Remove Worktree* and of *Prune Worktrees*, and again by the action,
//! which does what the question showed or nothing.
//!
//! A part that could not be read is an item of the inventory ([`WorktreeLoss::unread`]), never nothing.

use super::head_moves::{
    Graph, Moves, goes_to_a_commit, live_tips_of_a_clone, only_here, read_ids_in,
};
use super::left_behind::{CommitsLeft, OFFLINE, kept_as, read_in};
use super::*;
use std::collections::{HashMap, HashSet};

/// What a submodule's clone in a worktree's Git directory has that nothing else has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsentSubmodule {
    /// Its name, which is mostly its path.
    pub name: String,
    /// Where its work is sent from: its folder, or its clone once that is gone.
    pub folder: PathBuf,
    /// The commits on none of its remotes.
    pub commits: Vec<UnsentCommit>,
    /// The ids of its stashes.
    pub stashes: Vec<String>,
    /// The commits that hold the uncommitted changes set aside for the rebase or the merge stopped in it.
    pub set_aside: Vec<String>,
    /// The folders of the worktrees linked to its clone: they lose their repository with it.
    pub linked: Vec<PathBuf>,
    /// The commands that send them all to its remote, each as a branch, run in `folder`.
    pub to_keep: Vec<String>,
}

impl UnsentSubmodule {
    /// "2 commits on none of its remotes (1a2b3c4 the fix, …) and 1 stash".
    pub fn what(&self) -> String {
        let mut what = Vec::new();
        if !self.commits.is_empty() {
            let shown: Vec<&str> = (self.commits.iter().take(3))
                .map(|(_, shown)| shown.as_str())
                .collect();
            let more = match self.commits.len() - shown.len() {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            what.push(format!(
                "{} on none of its remotes ({}{more})",
                counted(self.commits.len(), "commit", "commits"),
                shown.join(", ")
            ));
        }
        if !self.stashes.is_empty() {
            what.push(counted(self.stashes.len(), "stash", "stashes"));
        }
        if !self.set_aside.is_empty() {
            what.push("uncommitted changes set aside for the operation stopped in it".to_string());
        }
        if let Some(linked) = self.linked.first() {
            let more = match self.linked.len() - 1 {
                0 => String::new(),
                more => format!(" and of {more} more"),
            };
            what.push(format!(
                "the repository of the worktree at {}{more}, which is none without it",
                linked.display()
            ));
        }
        what.join(" and ")
    }
}

/// Uncommitted changes git set aside (`--autostash`) for the rebase or the merge stopped in a worktree:
/// they are in no file, and in no list of stashes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAside {
    /// The commit that has them: `git stash store <id>` puts them in the list.
    pub id: String,
    pub files: Vec<String>,
}

/// What goes with a worktree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorktreeLoss {
    /// Its files no commit holds, as *Delete Submodule* reads those of a submodule: changed, untracked,
    /// ignored, marked. Of a worktree whose folder is gone, `named` are the files it had staged.
    pub files: SubmoduleWorkLost,
    /// The user's commits that nothing names but this worktree: its `HEAD` on no branch, those left in it on
    /// none, where a stopped rebase of none began, its `refs/worktree/`.
    pub commits: CommitsLeft,
    /// The other commits only its reflog has: earlier versions and what was thrown away, or somebody else's.
    /// Told, and no reason to stop.
    pub only_logged: CommitsLeft,
    /// The merge, rebase, bisect… stopped in it.
    pub operation: Option<String>,
    /// The uncommitted changes that operation set aside.
    pub set_aside: Vec<SetAside>,
    /// The commits made at the stops of that rebase (`abc1234 subject`): the branch does not have them.
    pub made_at_stops: Vec<String>,
    /// The commits and stashes of its submodules sent nowhere.
    pub submodules: Vec<UnsentSubmodule>,
    /// It takes `--force`: git asks for it with uncommitted or untracked files, or submodules; CtrlGit also
    /// where something could not be read.
    pub needs_force: bool,
    /// What could not be read, a sentence each: anything may be there.
    pub unread: Vec<String>,
}

impl WorktreeLoss {
    /// Whether anything goes that nothing else has.
    pub fn any(&self) -> bool {
        self.files.any()
            || !self.commits.is_empty()
            || self.operation.is_some()
            || !self.set_aside.is_empty()
            || !self.submodules.is_empty()
            || !self.unread.is_empty()
    }

    /// What this one has that `shown`, the inventory a question named, had not, by name: the action
    /// then stops.
    pub fn beyond(&self, shown: &Self) -> Vec<String> {
        let mut beyond = Vec::new();
        let files = |loss: &Self| -> HashSet<String> {
            let of = &loss.files;
            [
                &of.named,
                &of.ignored,
                &of.ignored_repositories,
                &of.assumed,
                &of.not_checked_out,
                &of.nested_not_checked_out,
                &of.unread,
            ]
            .into_iter()
            .flatten()
            .cloned()
            .collect()
        };
        let named = files(shown);
        let mut now: Vec<String> = files(self)
            .into_iter()
            .filter(|file| !named.contains(file))
            .map(|file| format!("'{file}'"))
            .collect();
        now.sort();
        beyond.extend(now);
        if self.files.not_all_looked_at && !shown.files.not_all_looked_at {
            beyond.push("more in its ignored folders than could be looked at".to_string());
        }
        let ids = |commits: &[UnsentCommit]| -> HashSet<String> {
            commits.iter().map(|(id, _)| id.clone()).collect()
        };
        let known = ids(&shown.commits.commits);
        let new = |known: &HashSet<String>, commits: &[UnsentCommit]| -> Vec<String> {
            (commits.iter().filter(|(id, _)| !known.contains(id)))
                .map(|(_, commit)| format!("commit {commit}"))
                .collect()
        };
        beyond.extend(new(&known, &self.commits.commits));
        if self.operation.is_some() && self.operation != shown.operation {
            beyond.extend(self.operation.as_deref().map(an_operation));
        }
        beyond.extend(
            (self.set_aside.iter())
                .filter(|one| !shown.set_aside.contains(one))
                .map(|one| format!("uncommitted changes set aside ({})", one.files.join(", "))),
        );
        let stops = |commit: &&String| !shown.made_at_stops.contains(commit);
        let made = self.made_at_stops.iter().filter(stops);
        beyond.extend(made.map(|commit| format!("commit {commit}")));
        for submodule in &self.submodules {
            let before = shown.submodules.iter().find(|s| s.name == submodule.name);
            let known = before.map(|s| ids(&s.commits)).unwrap_or_default();
            let of = |what: String| format!("{what} of submodule '{}'", submodule.name);
            beyond.extend(new(&known, &submodule.commits).into_iter().map(of));
            let stashes = (submodule.stashes.iter())
                .filter(|stash| before.is_none_or(|s| !s.stashes.contains(stash)))
                .count();
            if stashes > 0 {
                beyond.push(of(counted(stashes, "stash", "stashes")));
            }
            let aside = (submodule.set_aside.iter())
                .any(|id| before.is_none_or(|s| !s.set_aside.contains(id)));
            if aside {
                beyond.push(of("uncommitted changes set aside".to_string()));
            }
            let linked = (submodule.linked.iter())
                .filter(|linked| before.is_none_or(|s| !s.linked.contains(linked)));
            beyond.extend(linked.map(|linked| of(format!("the worktree at {}", linked.display()))));
        }
        beyond.extend(
            (self.unread.iter())
                .filter(|unread| !shown.unread.contains(unread))
                .cloned(),
        );
        beyond
    }
}

/// What goes with the linked worktree at `path` of `root`'s repository, when it is removed. Nothing is
/// changed; a few git commands in it, one or two for each of its submodules checked out, and a look at
/// its ignored folders: on a thread.
pub fn worktree_loss(root: &str, path: &str) -> WorktreeLoss {
    let worktree = Path::new(root).join(path);
    let mut loss = WorktreeLoss::default();
    // Its changed, untracked, ignored and marked files, its submodules' included.
    match submodule_uncommitted(root, &worktree.to_string_lossy()) {
        Ok(files) => loss.files = files,
        Err(error) => (loss.unread).push(not_read("its files", "uncommitted work", &error)),
    }
    let Some(admin) = super::set_aside::linked_git_dir(root, &worktree) else {
        loss.unread.push(
            "its Git directory was not found, and commits on no branch may be there".to_string(),
        );
        return loss;
    };
    read_git_dir(&admin, Some(&worktree), &mut loss);
    loss.needs_force = !loss.unread.is_empty()
        || !loss.set_aside.is_empty()
        || loss.files.changed + loss.files.untracked > 0
        || !loss.files.nested_not_checked_out.is_empty()
        || !loss.files.unread.is_empty()
        || holds_something(&admin.join("modules"))
        || crate::ops::submodule::has_submodules_checked_out(&worktree.to_string_lossy());
    loss
}

fn holds_something(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some())
}

fn not_read(what: &str, may: &str, error: &AppError) -> String {
    let why = super::git_message(error);
    let why = why.trim().lines().next().unwrap_or_default();
    format!(
        "{what} could not be read, and {may} may be there: {}",
        why.trim_end_matches('.')
    )
}

/// What the Git directory `admin` of a linked worktree has alone, into `loss`; `worktree`: its folder, when
/// it is there.
fn read_git_dir(admin: &Path, worktree: Option<&Path>, loss: &mut WorktreeLoss) {
    loss.operation = crate::git::gitdir::worktree_operation_in(admin).0;
    if loss.operation.is_none() && admin.join("BISECT_START").exists() {
        loss.operation = Some("bisect".to_string());
    }
    for id in autostashes(admin) {
        let args = ["diff", "--name-only", "--no-renames", "--no-ext-diff", "-z"];
        let from = format!("{id}^1");
        let files = read_in(admin, &[&args[..], &[&from, &id]].concat());
        match files {
            Ok(files) => loss.set_aside.push(SetAside {
                files: names_in(&files),
                id,
            }),
            Err(error) => (loss.unread).push(not_read(
                "the changes set aside in it",
                "uncommitted work",
                &error,
            )),
        }
    }
    let moves = Moves::read(admin).unwrap_or_else(|error| {
        (loss.unread).push(not_read("its reflog", "commits on no branch", &error));
        Moves::default()
    });
    // One another worktree is on too, on no branch, is named all the same: it may go next.
    match only_here(admin, &moves) {
        Ok(only) => (loss.commits, loss.only_logged) = (only.work, only.others),
        Err(error) => (loss.unread).push(not_read("its commits", "some on no branch", &error)),
    }
    if loss.operation.as_deref() == Some("rebase") {
        // `HEAD` is on git's copies of the commits it began from: of them only those made at its stops are work.
        match super::leaving::commits_made_at_the_stops_of(admin, &|args| read_in(admin, args)) {
            Ok(made) => loss.made_at_stops = made,
            Err(error) => {
                (loss.unread).push(not_read("the rebase stopped in it", "commits", &error));
            }
        }
    }
    let (submodules, unread) = unsent_submodules(admin, worktree);
    loss.submodules = submodules;
    loss.unread.extend(unread);
}

fn names_in(listed: &str) -> Vec<String> {
    let names = listed.split('\0').filter(|name| !name.is_empty());
    names.map(str::to_string).collect()
}

/// The commits that hold the changes a rebase, a merge or a pull set aside in the Git directory `git_dir`
/// (`--autostash`). Three files, and one git with a reftable, where `MERGE_AUTOSTASH` is none.
fn autostashes(git_dir: &Path) -> Vec<String> {
    let files = [
        "rebase-merge/autostash",
        "rebase-apply/autostash",
        "MERGE_AUTOSTASH",
    ];
    let mut ids: Vec<String> = files
        .iter()
        .filter_map(|file| crate::git::gitdir::id_in_file(&git_dir.join(file)))
        .collect();
    if crate::git::reftable::tables(git_dir).is_some()
        && let Ok(id) = read_in(git_dir, &["rev-parse", "--verify", "-q", "MERGE_AUTOSTASH"])
    {
        ids.push(id.trim().to_string());
    }
    ids.retain(|id| !id.is_empty());
    ids.dedup();
    ids
}

/// A worktree *Prune Worktrees* makes git forget: its folder is gone from where git knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgottenWorktree {
    /// Its Git directory, which tells it from another git knows at the same folder.
    pub admin: PathBuf,
    /// Its folder, as git knows it; its Git directory when nothing names one.
    pub folder: PathBuf,
    /// The branch it had checked out, which stays.
    pub branch: Option<String>,
    pub loss: WorktreeLoss,
}

/// The worktrees *Prune Worktrees* makes git forget and what goes with each: what its Git directory alone
/// has. The files of a folder that was only moved, or is on a disk not connected, stay where they are, but
/// it is no repository any more; before, `git worktree repair <its new folder>` puts it back.
pub fn forgotten_worktrees(root: &str) -> Vec<ForgottenWorktree> {
    (super::set_aside::pruned_worktrees(root).iter())
        .map(|admin| forgotten(admin))
        .collect()
}

fn forgotten(admin: &Path) -> ForgottenWorktree {
    let mut loss = WorktreeLoss::default();
    if let Some(files) = super::set_aside::files_set_aside_in(admin) {
        loss.unread.push(format!(
            "untracked files set aside for a rebase are still in {}, and stop it until they are moved out",
            files.display()
        ));
    }
    read_git_dir(admin, None, &mut loss);
    // The versions staged: its index goes, and its files may be elsewhere.
    let staged = [
        "diff",
        "--cached",
        "--name-only",
        "--no-renames",
        "--no-ext-diff",
        "-z",
    ];
    match admin
        .join("index")
        .exists()
        .then(|| read_in(admin, &staged))
    {
        Some(Ok(staged)) => {
            loss.files.named = names_in(&staged);
            loss.files.changed = loss.files.named.len();
        }
        Some(Err(error)) => (loss.unread).push(not_read("its index", "staged changes", &error)),
        None => {}
    }
    ForgottenWorktree {
        admin: admin.to_path_buf(),
        folder: super::set_aside::worktree_named_by(admin)
            .and_then(|dot_git| dot_git.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| admin.to_path_buf()),
        branch: branch_of(admin),
        loss,
    }
}

/// The branch checked out in the worktree of the Git directory `admin`, without `refs/heads/`.
pub(super) fn branch_of(admin: &Path) -> Option<String> {
    let full = match crate::git::reftable::own_refs(admin) {
        Some(refs) => refs.ok()?.branch?,
        None => {
            let head = crate::git::gitdir::state_text(&admin.join("HEAD")).ok()?;
            head.trim().strip_prefix("ref: ")?.to_string()
        }
    };
    full.strip_prefix("refs/heads/").map(str::to_string)
}

/// The Git directories of the submodules of the repository at `repo` that are a folder in theirs, at any
/// depth, each with its path from the top: one added from a repository that was already there, which goes
/// with the worktree's folder.
fn git_folders_inside(repo: &Path, prefix: &str, depth: usize, found: &mut Vec<(String, PathBuf)>) {
    let mut paths: Vec<String> =
        super::submodule::index_gitlinks_in_conflict_too(&repo.to_string_lossy())
            .into_iter()
            .map(|(path, _)| path)
            .collect();
    paths.sort();
    paths.dedup();
    for path in paths {
        let folder = repo.join(&path);
        // A link goes alone, never what it leads to.
        if std::fs::symlink_metadata(&folder).is_ok_and(|meta| meta.is_symlink()) {
            continue;
        }
        let dot_git = folder.join(".git");
        let Ok(meta) = std::fs::symlink_metadata(&dot_git) else {
            continue;
        };
        let shown = format!("{prefix}{path}");
        if meta.is_dir() {
            found.push((shown.clone(), dot_git.clone()));
        }
        if depth < crate::git::parse::NESTED_SUBMODULE_DEPTH {
            git_folders_inside(&folder, &format!("{shown}/"), depth + 1, found);
        }
    }
}

/// How many levels of `modules/` below one another, and of folders in a submodule's name, are
/// looked at: far beyond any real tree of submodules.
const DEEPEST_MODULES: usize = 32;

/// The clones of submodules under `modules` (the folder of that name in a Git directory), each with
/// the name git keeps it under (`deps/lib`; one nested in it `deps/lib/inner`): a submodule's name
/// may have folders, and its own submodules are in its own `modules`. No link is followed, as the
/// deletion follows none. A folder that can't be listed is an error: what it holds is not known.
fn submodule_clones(
    modules: &Path,
    name: &str,
    depth: usize,
    found: &mut Vec<(String, PathBuf)>,
) -> std::io::Result<()> {
    if depth > DEEPEST_MODULES || !std::fs::symlink_metadata(modules).is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    for entry in std::fs::read_dir(modules)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let here = entry.path();
        let part = entry.file_name().to_string_lossy().into_owned();
        let name = if name.is_empty() {
            part
        } else {
            format!("{name}/{part}")
        };
        let has = |what: &str| std::fs::symlink_metadata(here.join(what)).is_ok();
        if has("HEAD") || (has("objects") && has("config")) {
            submodule_clones(&here.join("modules"), &name, depth + 1, found)?;
            found.push((name, here));
        } else {
            submodule_clones(&here, &name, depth + 1, found)?;
        }
    }
    Ok(())
}

/// What a submodule's clone has that no remote of it has.
#[derive(Default)]
struct Unsent {
    commits: Vec<UnsentCommit>,
    /// The ids of its stashes.
    stashes: Vec<String>,
    /// Of every commit its references have and no remote has.
    parents: HashMap<String, Vec<String>>,
}

impl Unsent {
    /// The ids that, each sent as a branch, take along all of `commits`, `stashes` and `set_aside`.
    fn to_send(&self, commits: &[UnsentCommit], set_aside: &[String]) -> Vec<String> {
        let graph = Graph::of(
            (self.parents.iter()).map(|(id, of)| (id.as_str(), of.iter().map(String::as_str))),
        );
        let commits: Vec<&str> = commits.iter().map(|(id, _)| id.as_str()).collect();
        let mut ids = graph.tips(&commits);
        ids.extend(self.stashes.iter().chain(set_aside).cloned());
        ids
    }
}

/// What the clone of a submodule at `clone` has that no remote of it has: the commits made here,
/// each with its id and `abc1234 subject`, newest first, and how many stashes.
///
/// `git rev-list --all --not --remotes` is what no remote-tracking branch has: it also gives what
/// was fetched and is on no branch there (a tag of a release off the main line, a commit a
/// submodule records by its id), which is not this clone's to lose. The commits made here are
/// those a reflog has as new by something else than going to a commit that was there
/// ([`goes_to_a_commit`]). With no reflog at all nothing tells them apart, and all count.
/// Two git commands, the second only when the first finds something, and two more when a commit is
/// in no reflog; the working tree is not
/// read, which may be gone (`--work-tree`: the clone's `core.worktree` names it, and git would
/// stop there).
///
/// A commit left on no branch, as *Update Submodule* leaves it, is only in the reflog of its `HEAD`: asked
/// about too ([`live_tips_of_a_clone`], V5C-2; one rewritten by an amend is not).
fn unsent_work(clone: &Path) -> AppResult<Unsent> {
    let read = |args: &[&str]| {
        let mut all = vec!["--git-dir=.", "--work-tree=."];
        all.extend(args);
        // Reads only what is here, with every git supported.
        git_exec_env(clone, &all, OFFLINE)
    };
    let left = live_tips_of_a_clone(clone, &Moves::read(clone)?)?;
    // On its standard input: a submodule updated for years left many.
    let left: Vec<&str> = left.iter().map(String::as_str).collect();
    let args = [
        "rev-list",
        "--parents",
        "--ignore-missing",
        "--all",
        "--stdin",
        "--not",
        "--remotes",
    ];
    let listed = read_ids_in(clone, &args, &left)?;
    let stashes = unsent_stashes(clone, &read)?;
    let parents: HashMap<String, Vec<String>> = (listed.lines())
        .filter_map(|line| {
            let mut ids = line.split(' ').map(str::to_string);
            Some((ids.next()?, ids.collect()))
        })
        .collect();
    if parents.is_empty() {
        return Ok(Unsent {
            stashes,
            ..Default::default()
        });
    }
    let unsent: Vec<&str> = (listed.lines())
        .filter_map(|line| line.split(' ').next())
        .collect();
    let log = read(&[
        "log",
        "--walk-reflogs",
        "--all",
        "--format=%H%x00%gD%x00%gs%x00%h %s",
    ])?;
    let mut logged = std::collections::HashSet::new();
    let mut stashed = std::collections::HashSet::new();
    let mut made = std::collections::HashMap::new();
    for line in log.lines() {
        let mut parts = line.splitn(4, '\0');
        let (Some(commit), Some(of), Some(how), Some(shown)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        logged.insert(commit);
        if of.starts_with("refs/stash@") {
            stashed.insert(commit);
        } else if !of.starts_with("refs/remotes/") && !goes_to_a_commit(how) {
            made.entry(commit).or_insert(shown);
        }
    }
    let commits = if log.trim().is_empty() {
        let args = [
            "log",
            "--ignore-missing",
            "--format=%H%x00%h %s",
            "--all",
            "--stdin",
            "--not",
            "--remotes",
        ];
        (read_ids_in(clone, &args, &left)?.lines())
            .filter_map(|line| line.split_once('\0'))
            .map(|(id, shown)| (id.to_string(), shown.to_string()))
            .collect()
    } else {
        let mut commits: Vec<UnsentCommit> = (unsent.iter())
            .filter(|commit| !stashed.contains(*commit))
            .filter_map(|commit| Some((commit.to_string(), made.get(*commit)?.to_string())))
            .collect();
        if unsent.iter().any(|commit| !logged.contains(commit)) {
            commits.extend(made_before_the_reflog(clone, &left, &logged)?);
        }
        commits
    };
    Ok(Unsent {
        commits,
        stashes,
        parents,
    })
}

/// The ids of the stashes of `clone` no remote has, newest first. `--all` reaches only the newest: the
/// older ones are in its reflog alone, so each is asked about. Nothing is run without a stash.
fn unsent_stashes(
    clone: &Path,
    read: &dyn Fn(&[&str]) -> AppResult<String>,
) -> AppResult<Vec<String>> {
    if !clone.join("logs/refs/stash").exists() && !clone.join("reftable").exists() {
        return Ok(Vec::new());
    }
    let list = read(&["stash", "list", "--format=%H"])?;
    let list: Vec<&str> = list.lines().collect();
    let mut args = vec!["rev-list"];
    args.extend(&list);
    if list.is_empty() {
        return Ok(Vec::new());
    }
    args.extend(["--not", "--remotes"]);
    let missing = read(&args)?;
    let missing: std::collections::HashSet<&str> = missing.lines().collect();
    let stashes = list.into_iter().filter(|id| missing.contains(id));
    Ok(stashes.map(str::to_string).collect())
}

/// The commits of the local branches of `clone`, and of `left`, no remote has that no entry of the reflog has
/// (`logged`) and the user of the clone made: git forgets an entry after 90 days, not the commit. One of
/// somebody else's came with what was fetched.
fn made_before_the_reflog(
    clone: &Path,
    left: &[&str],
    logged: &std::collections::HashSet<&str>,
) -> AppResult<Vec<UnsentCommit>> {
    let user = super::head_moves::user_of(clone);
    if user.is_empty() {
        return Ok(Vec::new());
    }
    let args = [
        "log",
        "--ignore-missing",
        "--format=%H%x00%ce%x00%h %s",
        "--branches",
        "--stdin",
        "--not",
        "--remotes",
        "--tags",
    ];
    Ok(read_ids_in(clone, &args, left)?
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\0');
            let (id, by, shown) = (parts.next()?, parts.next()?, parts.next()?);
            (!logged.contains(id) && by == user).then(|| (id.to_string(), shown.to_string()))
        })
        .collect())
}

/// A commit's id, and `abc1234 subject`.
pub type UnsentCommit = (String, String);

/// Those of `commits` that the main worktree's clone of the same submodule, at `clone`, does not
/// have on any of its branches, remotes or stashes: the others are there when this clone goes.
fn not_in_the_main_clone(clone: &Path, commits: Vec<UnsentCommit>) -> AppResult<Vec<UnsentCommit>> {
    if commits.is_empty() || !clone.join("objects").is_dir() {
        return Ok(commits);
    }
    let ask = |args: &[&str], ids: &[&str]| {
        let mut all = vec!["--git-dir=.", "--work-tree=."];
        all.extend(args);
        crate::git::exec::git_exec_stdin_env(clone, &all, &(ids.join("\n") + "\n"), OFFLINE)
    };
    let ids: Vec<&str> = commits.iter().map(|(id, _)| id.as_str()).collect();
    let known = ask(&["cat-file", "--batch-check"], &ids)?;
    let known: Vec<&str> = known
        .lines()
        .filter_map(|line| line.split_once(" commit "))
        .map(|(id, _)| id)
        .collect();
    if known.is_empty() {
        return Ok(commits);
    }
    // Not `--all`, which has its `HEAD` too: on no branch there, the next checkout leaves it.
    let on_none = ask(&["rev-list", "--stdin", "--not", "--glob=refs/*"], &known)?;
    let on_none: std::collections::HashSet<&str> = on_none.lines().collect();
    let there: std::collections::HashSet<&str> = known
        .into_iter()
        .filter(|id| !on_none.contains(id))
        .collect();
    let missing = commits
        .iter()
        .filter(|(id, _)| !there.contains(id.as_str()));
    Ok(missing.cloned().collect())
}

/// The submodule's folder in the worktree (`core.worktree` of its clone), where what the clone has
/// is sent from; `None` once it is gone.
fn folder_of_the_clone(clone: &Path) -> Option<PathBuf> {
    let args = ["--git-dir=.", "--work-tree=.", "config", "core.worktree"];
    git_exec(clone, &args)
        .ok()
        .and_then(|to| crate::git::discover::canonical_path(&clone.join(to.trim())).ok())
        .filter(|folder| folder.is_dir())
}

/// The commands that send the commits `ids`, each as a new branch, to the remote of the clone at `clone`:
/// run in the submodule's folder, or in the clone itself (`from_the_clone`) where that is not there, which
/// `core.worktree` names and every other git stops at. None without `ids`.
fn send_all(clone: &Path, ids: &[String], from_the_clone: bool) -> Vec<String> {
    // On one line, which Windows cuts past 8 191 characters in its oldest terminal.
    const AT_ONCE: usize = 50;
    if ids.is_empty() {
        return Vec::new();
    }
    let here = ["--git-dir=.", "--work-tree=."];
    let remotes = git_exec(clone, &[here[0], here[1], "remote"]).unwrap_or_default();
    // A plain word for any shell, whatever the clone's settings name.
    let plain = |name: &&str| {
        let word = |c: char| c.is_ascii_alphanumeric() || "-_./".contains(c);
        !name.starts_with('-') && name.chars().all(word)
    };
    let mut names = remotes.lines().filter(|name| !name.is_empty());
    let remote = match names.clone().find(|name| *name == "origin") {
        Some(origin) => origin,
        None => names.next().filter(plain).unwrap_or("<remote>"),
    };
    let git = match from_the_clone {
        true => format!("git {}", here.join(" ")),
        false => "git".to_string(),
    };
    ids.chunks(AT_ONCE)
        .map(|ids| {
            let each = |id: &String| {
                let short = &id[..id.len().min(12)];
                format!(" {short}:refs/heads/{}", kept_as(id))
            };
            let refs: String = ids.iter().map(each).collect();
            format!("{git} push {remote}{refs}")
        })
        .collect()
}

/// The submodules whose clones in `admin`, the Git directory of a linked worktree, have commits or
/// stashes nothing else has, which go with it and no list, bin or undo has; and a sentence for each
/// clone that can't be read. A commit that the main worktree's clone of the submodule has too is not
/// lost. Nothing is read for a worktree with no submodule checked out.
///
/// `worktree`, when its folder is there: also those whose Git directory is in it
/// ([`git_folders_inside`]).
fn unsent_submodules(admin: &Path, worktree: Option<&Path>) -> (Vec<UnsentSubmodule>, Vec<String>) {
    let modules = admin.join("modules");
    let (mut unsent, mut unread) = (Vec::new(), Vec::new());
    let mut clones = Vec::new();
    if let Err(error) = submodule_clones(&modules, "", 0, &mut clones) {
        unread.push(format!(
            "the submodules in {} could not be read, and commits never sent may be there: {error}",
            modules.display()
        ));
    }
    if let Some(worktree) = worktree {
        let mut inside = Vec::new();
        git_folders_inside(worktree, "", 0, &mut inside);
        for (name, dot_git) in inside {
            if let Err(error) = submodule_clones(&dot_git.join("modules"), &name, 0, &mut clones) {
                unread.push(format!(
                    "the submodules in {} could not be read, and commits never sent may be there: {error}",
                    dot_git.display()
                ));
            }
            clones.push((name, dot_git));
        }
    }
    clones.sort();
    for (name, clone) in clones {
        match unsent_of(admin, &modules, &name, &clone) {
            Ok(None) => {}
            Ok(Some(submodule)) => unsent.push(submodule),
            Err(error) => unread.push(format!(
                "the repository of submodule '{name}' in {} could not be read, and commits never sent \
                 may be there: {}",
                clone.display(),
                super::git_message(&error).trim().trim_end_matches('.')
            )),
        }
    }
    (unsent, unread)
}

fn unsent_of(
    admin: &Path,
    modules: &Path,
    name: &str,
    clone: &Path,
) -> AppResult<Option<UnsentSubmodule>> {
    let unsent = unsent_work(clone)?;
    let commits = unsent.commits.clone();
    let commits = match (admin.ancestors().nth(2), clone.strip_prefix(modules)) {
        (Some(common), Ok(name)) => {
            not_in_the_main_clone(&common.join("modules").join(name), commits)?
        }
        _ => commits,
    };
    let linked = linked_worktrees_of(clone);
    let set_aside = autostashes(clone);
    let ids = unsent.to_send(&commits, &set_aside);
    if ids.is_empty() && linked.is_empty() {
        return Ok(None);
    }
    let folder = match clone.file_name().is_some_and(|name| name == ".git") {
        true => clone.parent().map(Path::to_path_buf),
        false => folder_of_the_clone(clone),
    };
    Ok(Some(UnsentSubmodule {
        name: name.to_string(),
        to_keep: send_all(clone, &ids, folder.is_none()),
        folder: folder.unwrap_or_else(|| clone.to_path_buf()),
        commits,
        stashes: unsent.stashes,
        set_aside,
        linked,
    }))
}

/// The commits and stashes of the clone at `clone` of a submodule that no remote of it has, for the
/// question of a deletion that takes the clone too; and the folders of its linked worktrees still there,
/// which would lose their repository.
pub fn submodule_clone_loss(
    clone: &Path,
    name: &str,
) -> AppResult<(UnsentSubmodule, Vec<PathBuf>)> {
    let unsent = unsent_work(clone)?;
    let set_aside = autostashes(clone);
    let ids = unsent.to_send(&unsent.commits, &set_aside);
    let loss = UnsentSubmodule {
        name: name.to_string(),
        // From the clone, checked out or not.
        folder: clone.to_path_buf(),
        to_keep: send_all(clone, &ids, true),
        commits: unsent.commits,
        stashes: unsent.stashes,
        set_aside,
        linked: Vec::new(),
    };
    Ok((loss, linked_worktrees_of(clone)))
}

/// The folders of the worktrees linked to the repository whose Git directory is `git_dir`: those still
/// there, and the locked ones, whose disk may not be connected.
pub(super) fn linked_worktrees_of(git_dir: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(git_dir.join("worktrees"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let dot_git = super::set_aside::worktree_named_by(&entry.path())?;
            let there = std::fs::symlink_metadata(&dot_git).is_ok();
            (there || entry.path().join("locked").exists()).then_some(dot_git)
        })
        .filter_map(|dot_git| dot_git.parent().map(Path::to_path_buf))
        .collect();
    folders.sort();
    folders
}

/// Why the worktree with the Git directory `admin` can't go with no question: its submodules' work sent
/// nowhere, in whole sentences, with how to send it.
pub(super) fn unsent_submodule_work(admin: &Path, worktree: Option<&Path>) -> Result<(), String> {
    let (unsent, unread) = unsent_submodules(admin, worktree);
    if let Some(unread) = unread.first() {
        return Err(format!("{unread}."));
    }
    if unsent.is_empty() {
        return Ok(());
    }
    let lost: Vec<String> = unsent
        .iter()
        .map(|one| {
            format!(
                "submodule '{}' has {}, in {}",
                one.name,
                one.what(),
                one.folder.display()
            )
        })
        .collect();
    let sent = unsent.iter().find(|one| !one.to_keep.is_empty());
    let how = sent.map_or(String::new(), |one| {
        let commands: Vec<String> = (one.to_keep.iter())
            .map(|command| format!("\"{command}\""))
            .collect();
        format!(
            " Send them with a terminal opened there, for '{}': {}. If you don't need them, \"git worktree \
             remove --force <the worktree>\" in a terminal of this repository deletes them.",
            one.name,
            commands.join(", then ")
        )
    });
    Err(format!(
        "{}. The worktree's clones of its submodules would be deleted with it, and those with them.{how}",
        lost.join("; ")
    ))
}

pub(super) fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}
