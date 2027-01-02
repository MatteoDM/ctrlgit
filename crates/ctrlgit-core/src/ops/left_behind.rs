//! The commits an action leaves with no name: no branch, remote branch, tag or stash reaches them, and
//! once git forgets its reflogs it deletes them. git says so only when a `git checkout` typed by hand
//! leaves them; a bisect, a `git submodule update` and the removal of a worktree do it in silence.
//!
//! What counts is what was made here ([`Moves::has_made`]) or by the user: a commit somebody else's branch brought and a
//! fetch took the name of is not the user's to lose, and naming it each time would teach to read none.
//! The reflog of `HEAD` tells, read from its file: git runs only where there is something to name.

use super::head_moves::{Graph, Moves, user_of};
use super::*;
use std::collections::{HashMap, HashSet};

/// Commits nothing names any more, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitsLeft {
    pub count: usize,
    /// Each with its id (git's warning gives a short one) and `abc1234 subject`: all of them up to
    /// [`MOST`], or the first four of git's own warning.
    pub commits: Vec<(String, String)>,
    /// The ids of those no other of them comes after: a name at each keeps them all.
    pub tips: Vec<String>,
}

/// Commits are named, and counted, up to this many.
pub(super) const MOST: usize = 10_000;

/// A commit as a `git log` of [`Row::FORMAT`] lists it.
pub(super) struct Row<'a> {
    pub(super) id: &'a str,
    /// Separated by spaces.
    pub(super) parents: &'a str,
    /// Its committer's email.
    pub(super) by: &'a str,
    /// `abc1234 subject`.
    shown: &'a str,
}

impl<'a> Row<'a> {
    pub(super) const FORMAT: &'static str = "--format=%H%x00%P%x00%ce%x00%h %s";

    pub(super) fn read(line: &'a str) -> Option<Self> {
        let mut parts = line.splitn(4, '\0');
        Some(Self {
            id: parts.next()?,
            parents: parts.next()?,
            by: parts.next()?,
            shown: parts.next()?,
        })
    }
}

/// In what an action that left commits says, and only there ([`CommitsLeft::said`]).
pub const ON_NO_BRANCH: &str = " on no branch now, ";

/// In what a pull that took commits off the branch says, and only there ([`dropped_by_a_pull`]).
pub const NO_LONGER_IN_THE_BRANCH: &str = " no longer in the branch (";

/// The environment of a git that reads what a repository has here and downloads nothing.
pub(super) const OFFLINE: &[(&str, &str)] =
    &[("GIT_NO_LAZY_FETCH", "1"), ("GIT_ALLOW_PROTOCOL", "none")];

impl CommitsLeft {
    /// Of `rows`, with every one of their parents that is to be counted.
    pub(super) fn of<'a>(rows: impl Iterator<Item = &'a Row<'a>>) -> Self {
        let mut left = Self::default();
        let mut listed = Vec::new();
        for row in rows {
            listed.push((row.id, row.parents.split(' ')));
            left.commits
                .push((row.id.to_string(), row.shown.to_string()));
        }
        let ids: Vec<&str> = listed.iter().map(|(id, _)| *id).collect();
        left.count = ids.len();
        left.tips = Graph::of(listed.into_iter()).tips(&ids);
        left
    }

    /// The commands that keep them all, a branch each, to type in the repository.
    pub fn to_keep(&self) -> Vec<String> {
        (self.tips.iter())
            .map(|id| format!("git branch {} {}", kept_as(id), &id[..id.len().min(12)]))
            .collect()
    }

    /// "2 commits", or "10000 commits or more" where no more are looked for.
    pub fn how_many(&self) -> String {
        match self.count {
            1 => "1 commit".to_string(),
            n if n >= MOST => format!("{n} commits or more"),
            n => format!("{n} commits"),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// "2 commits are on no branch now, the last is 1a2b3c4 the fix: the Reflog has them, to create a
    /// branch there". Nothing when there is none. Without a reflog (`logged`) the command that brings them
    /// back.
    pub fn said(&self, logged: bool) -> Option<String> {
        let (id, last) = self.commits.first()?;
        let last = shortened(last);
        let (commits, them) = match self.count {
            0 => return None,
            1 => (format!("1 commit is{ON_NO_BRANCH}{last}"), "it"),
            n => (
                format!("{n} commits are{ON_NO_BRANCH}the last is {last}"),
                "them",
            ),
        };
        Some(match logged {
            true => format!("{commits}: the Reflog has {them}, to create a branch there"),
            false if self.tips.len() > 1 => {
                format!("{commits}: {} bring {them} back", self.to_keep().join(", "))
            }
            false => format!(
                "{commits}: git branch <new name> {} brings {them} back",
                &id[..id.len().min(12)]
            ),
        })
    }

    /// What `git checkout` warns of on its standard error when it leaves a detached `HEAD` whose commits
    /// nothing names ("Warning: you are leaving 2 commits behind, not connected to / any of your
    /// branches:"), and up to four of them. git is asked in English (`git::exec::english_messages`).
    pub(crate) fn warned_by_git(stderr: &str) -> Option<Self> {
        let mut lines = stderr
            .lines()
            .skip_while(|line| !line.starts_with("Warning: you are leaving "));
        let count = lines
            .next()?
            .strip_prefix("Warning: you are leaving ")?
            .split(' ')
            .next()?
            .parse()
            .ok()?;
        let commits = lines
            .skip_while(|line| !line.trim().is_empty())
            .skip(1)
            .take_while(|line| !line.trim().is_empty())
            .filter_map(|line| {
                let shown = line.trim();
                let id = shown.split(' ').next()?;
                let is_id = id.len() >= 4 && id.bytes().all(|b| b.is_ascii_hexdigit());
                is_id.then(|| (id.to_string(), shown.to_string()))
            })
            .collect();
        Some(Self {
            count,
            commits,
            tips: Vec::new(),
        })
    }
}

/// The name of a new branch at the commit `id`.
pub(super) fn kept_as(id: &str) -> String {
    format!("kept-{}", &id[..id.len().min(10)])
}

/// What the checkout of `root` that said `stderr` left of the user's ([`CommitsLeft::warned_by_git`]), to
/// say: nothing where the commits it was on were all made by somebody else ([`is_of_the_user`]). The
/// reflog's file, and two gits where it does not have the last of them, only when git warned.
pub(crate) fn by_a_checkout(root: &str, stderr: &str) -> Option<String> {
    let left = CommitsLeft::warned_by_git(stderr)?;
    let (at, _) = left.commits.first()?;
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    match Moves::read(&git_dir) {
        Ok(moves) if !is_of_the_user(&git_dir, &moves, at) => None,
        Ok(moves) => left.said(!moves.is_empty()),
        Err(_) => left.said(false),
    }
}

/// Whether the user made the commit `at`, or one before it that no reference has: here, which the reflog of
/// `HEAD` tells, or elsewhere (a worktree removed since) under an address they have or had here. Also when
/// git can't tell.
fn is_of_the_user(git_dir: &Path, moves: &Moves, at: &str) -> bool {
    if moves.has_made(at) {
        return true;
    }
    let most = format!("--max-count={MOST}");
    let args = [
        "log",
        "--no-show-signature",
        "--format=%ce",
        &most,
        at,
        "--not",
        "--glob=refs/*",
        "--",
    ];
    let Ok(by) = read_in(git_dir, &args) else {
        return true;
    };
    let by: HashSet<&str> = by.lines().map(str::trim).collect();
    by.iter().any(|by| moves.moved_by(by)) || by.contains(user_of(git_dir).as_str())
}

/// The commit checked out with no branch in the worktree of the Git directory `git_dir`; `None` on a
/// branch. Its `HEAD` file, and one git with a reftable, where that file names neither.
pub(crate) fn detached_at(git_dir: &Path) -> AppResult<Option<String>> {
    match crate::git::reftable::own_refs(git_dir) {
        None => Ok(crate::git::gitdir::id_in_file(&git_dir.join("HEAD"))),
        Some(Err(why)) => Err(AppError::General(why)),
        Some(Ok(refs)) if refs.branch.is_some() => Ok(None),
        Some(Ok(_)) => {
            let id = read_in(git_dir, &["rev-parse", "--verify", "HEAD"])?;
            Ok(Some(id.trim().to_string()))
        }
    }
}

/// A commit's line as a message has room for.
fn shortened(shown: &str) -> String {
    const LONGEST: usize = 72;
    if shown.chars().count() <= LONGEST {
        return shown.to_string();
    }
    let kept: String = shown.chars().take(LONGEST - 1).collect();
    format!("{}\u{2026}", kept.trim_end())
}

/// `message`, and after it what it left ([`CommitsLeft::said`]), when it left something.
pub fn and_left(message: &str, left: Option<&str>) -> String {
    match left {
        Some(left) => format!("{}. {left}.", message.trim_end_matches('.')),
        None => message.to_string(),
    }
}

/// Runs a git that only reads in the Git directory `git_dir`, also one whose working tree is gone.
pub(super) fn read_in(git_dir: &Path, args: &[&str]) -> AppResult<String> {
    let mut all = vec!["--git-dir=.", "--work-tree=."];
    all.extend(args);
    git_exec_env(git_dir, &all, OFFLINE)
}

/// Those of the history of `tips` that no reference of the repository of `git_dir` reaches, nor
/// `kept_by`. What a worktree alone has (`refs/bisect/`, `refs/worktree/`, `refs/rewritten/`) names
/// nothing: it goes with the bisect, the rebase or the worktree. Nothing is run without `tips`; one git
/// otherwise, which may walk the history: on a thread.
pub(super) fn named_by_nothing(
    git_dir: &Path,
    tips: &[String],
    kept_by: &[&str],
) -> AppResult<CommitsLeft> {
    if tips.is_empty() {
        return Ok(CommitsLeft::default());
    }
    log_of_those_left(git_dir, tips, &[], kept_by)
}

/// The commits of `of` (ids, or `--glob=…`) that no reference has but those `without` excludes
/// (`--exclude=…`), nor `kept_by`.
fn log_of_those_left(
    git_dir: &Path,
    of: &[String],
    without: &[&str],
    kept_by: &[&str],
) -> AppResult<CommitsLeft> {
    let most = format!("--max-count={MOST}");
    let mut args = vec![
        "log",
        "--no-show-signature",
        "--encoding=UTF-8",
        "--ignore-missing",
        Row::FORMAT,
        &most,
    ];
    args.extend(of.iter().map(String::as_str));
    args.push("--not");
    args.extend(without);
    args.extend([
        "--exclude=refs/bisect/*",
        "--exclude=refs/worktree/*",
        "--exclude=refs/rewritten/*",
        "--glob=refs/*",
    ]);
    args.extend(kept_by);
    args.push("--");
    let listed = read_in(git_dir, &args)?;
    let rows: Vec<Row> = listed.lines().filter_map(Row::read).collect();
    Ok(CommitsLeft::of(rows.iter()))
}

/// What the bisect in `root` left of the commits made during it, once it went on from `was_at` or
/// ended: git names the commits marked only while it lasts, and says nothing. `began`: when it did.
/// The reflog's file, and a git only when a commit was made.
pub(crate) fn by_the_bisect(root: &str, was_at: Option<&str>, began: u64) -> Option<String> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    let mut logged = true;
    Moves::read(&git_dir)
        .and_then(|moves| {
            logged = !moves.is_empty();
            // Its steps leave commits of the history too, which a branch has.
            let mut tips = moves.left(began, &|_, _| Some(true)).tips;
            let made = moves.made(began);
            tips.retain(|tip| made.contains(tip.as_str()));
            if let Some(was_at) = was_at {
                tips.retain(|tip| tip == was_at);
            }
            named_by_nothing(&git_dir, &tips, &["HEAD"])
        })
        .unwrap_or_else(|error| {
            log::warn!("could not look for the commits the bisect left: {error}");
            CommitsLeft::default()
        })
        .said(logged)
}

/// Runs `run`, which takes `HEAD` elsewhere without a `git checkout` that warns (`git rebase <onto>
/// <branch>`), and says with its result the commits made on no branch that it left
/// ([`CommitsLeft::said`]). Two files read, and a git only when `HEAD` was on a commit made here.
pub fn with_what_head_leaves<T>(root: &str, run: impl FnOnce() -> T) -> (T, Option<String>) {
    let at = crate::git::gitdir::resolve_git_dirs(Path::new(root)).and_then(|dirs| {
        let head = detached_at(&dirs.git_dir).ok().flatten()?;
        Some((String::new(), dirs.git_dir, head))
    });
    let at = HeadsAt(at.into_iter().collect());
    let done = run();
    let left = at.what_each_left(true).into_iter().next();
    let left = left.map(|(_, left)| left);
    (done, left)
}

/// Runs `run`, which may move the submodules `paths` of `root`, and says with its result the commits it
/// left in them on no branch ([`CommitsLeft::said`]), whatever it did.
pub fn with_what_submodules_leave<T>(
    root: &str,
    paths: &[String],
    run: impl FnOnce() -> T,
) -> (T, Option<String>) {
    let before = HeadsAt::read(root, Some(paths), false);
    let done = run();
    (done, before.left())
}

/// `done`, an update of the submodules that were at `before`, with what it left: also when it was done
/// only in part.
pub(super) fn updated(done: AppResult<String>, before: &HeadsAt) -> AppResult<Option<String>> {
    let left = before.left();
    match (done, left) {
        (Ok(_), left) => Ok(left),
        (Err(AppError::PartlyDone(message)), Some(left)) => {
            Err(AppError::PartlyDone(and_left(&message, Some(&left))))
        }
        (Err(error), _) => Err(error),
    }
}

/// The commits of the references `going` (full names, or a pattern such as `refs/remotes/origin/*`) that
/// no other reference has: what deleting them leaves to *Find Lost Commits*. One git, which may walk the
/// history: on a thread.
pub fn commits_only_in(root: &str, going: &[String]) -> AppResult<CommitsLeft> {
    // On one command line, twice each.
    const MOST_REFERENCES: usize = 200;
    if going.len() > MOST_REFERENCES {
        return Err(AppError::General(format!(
            "more than {MOST_REFERENCES} of them"
        )));
    }
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .ok_or_else(|| AppError::General("the repository can't be read".to_string()))?
        .git_dir;
    // A pattern with no `*` is taken for a folder of references.
    let named: Vec<String> = going
        .iter()
        .map(|name| match name.contains('*') {
            true => format!("--glob={name}"),
            false => name.clone(),
        })
        .collect();
    let without: Vec<String> = going
        .iter()
        .map(|name| format!("--exclude={name}"))
        .collect();
    let without: Vec<&str> = without.iter().map(String::as_str).collect();
    log_of_those_left(&git_dir, &named, &without, &[])
}

/// The commits only the branches of remote `name` have ([`commits_only_in`]): those `git remote remove` deletes,
/// which are where its `remote.<name>.fetch` puts them under `refs/remotes/`, not always in its own folder.
pub fn commits_only_a_remote_has(root: &str, name: &str) -> AppResult<CommitsLeft> {
    const REMOTES: &str = "refs/remotes/";
    let config = super::AutostashConfig::read(root, None);
    let mut going: Vec<String> = (config.texts(&format!("remote.{name}.fetch")).iter())
        .filter_map(|spec| {
            let (_, kept) = spec.split_once(':')?;
            // A mirror's `refs/*`: of all it covers git deletes those alone.
            let all = (kept.split_once('*')).is_some_and(|(before, _)| REMOTES.starts_with(before));
            match all {
                true => Some(format!("{REMOTES}*")),
                false => kept.starts_with(REMOTES).then(|| kept.to_string()),
            }
        })
        .collect();
    if going.is_empty() {
        return Ok(CommitsLeft::default());
    }
    // A fetch writes it, and it points to one of those: with a refspec of one branch git leaves it, to nothing.
    going.push(format!("refs/remotes/{name}/HEAD"));
    commits_only_in(root, &going)
}

/// What a pull that rebased took off the branch without a word, to say: commits the branch pulled had once
/// and was rewritten without (a force push), which `git rebase` takes for its own to drop
/// (`--fork-point`). `was_at`: where the branch checked out stood; `from`: the remote and its branch in
/// full, when it is not the upstream that was pulled.
///
/// The reflog of the branch pulled, as it is kept here, says where it ever stood: what the user had of those
/// was published, the rest is their own, made again on top. git runs only where some of the first went.
pub(super) fn dropped_by_a_pull(
    root: &str,
    was_at: &str,
    from: Option<(&str, &str)>,
) -> Option<String> {
    let config = super::AutostashConfig::read(root, None);
    let (remote, theirs) = match from {
        Some((remote, branch)) => (remote.to_string(), branch.to_string()),
        None => {
            let branch = super::current_branch_name(root)?;
            let of = |key: &str| config.text(&format!("branch.{branch}.{key}"));
            (of("remote")?, of("merge")?)
        }
    };
    let pulled = match remote.as_str() {
        "." => theirs,
        _ => tracked_as(&config.texts(&format!("remote.{remote}.fetch")), &theirs)?,
    };
    let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root))?;

    // What went from the branch or was made again.
    let moved: Vec<(String, Vec<String>)> =
        match crate::git::inproc_push::no_longer_reached(root, was_at, "HEAD") {
            Ok(moved) => moved,
            Err(_) => {
                let not_now = ["rev-list", "--parents", was_at, "--not", "HEAD", "--"];
                let listed = read_in(&dirs.git_dir, &not_now).ok()?;
                let ids = |line: &str| {
                    let mut ids = line.split(' ').map(str::to_string);
                    Some((ids.next()?, ids.collect()))
                };
                listed.lines().filter_map(ids).collect()
            }
        };
    if moved.is_empty() {
        return None;
    }
    let stood = Moves::of(&dirs.common_dir, &pulled).ok()?;
    let graph = Graph::of(
        (moved.iter()).map(|(id, parents)| (id.as_str(), parents.iter().map(String::as_str))),
    );
    let published = graph.before(stood.all().into_iter());
    if published.is_empty() {
        return None;
    }

    let list = |args: &[&str]| -> Option<String> {
        let mut all = vec![
            "log",
            "--no-show-signature",
            "--encoding=UTF-8",
            "--no-merges",
        ];
        all.extend(args);
        all.push("--");
        read_in(&dirs.git_dir, &all).ok()
    };
    // A rebase keeps a commit's author's date and its subject, also where its lines change: as many as the
    // branch has now of a kind, but for those made again of the user's own, did not go.
    let now = list(&["--format=%at %s", "HEAD", "--not", was_at])?;
    let mut there: HashMap<&str, usize> = HashMap::new();
    for made in now.lines() {
        *there.entry(made).or_default() += 1;
    }
    let both = format!("HEAD...{was_at}");
    let format = "--format=%m%x00%H%x00%at %s%x00%h %s";
    let was = list(&["--right-only", "--cherry-mark", format, &both])?;
    let was: Vec<Vec<&str>> = (was.lines())
        .map(|line| line.splitn(4, '\0').collect())
        .filter(|parts: &Vec<&str>| parts.len() == 4)
        .collect();
    let same = |one: &[&str]| one[0] == "=";
    for one in &was {
        if !published.contains(one[1]) || same(one) {
            let left = there.entry(one[2]).or_default();
            *left = left.saturating_sub(1);
        }
    }
    let mut gone = Vec::new();
    for one in was
        .iter()
        .filter(|one| published.contains(one[1]) && !same(one))
    {
        match there.get_mut(one[2]) {
            Some(left) if *left > 0 => *left -= 1,
            _ => gone.push(one[3]),
        }
    }
    let last = shortened(gone.first()?);
    let (commits, them) = match gone.len() {
        1 => ("1 commit".to_string(), "it"),
        n => (format!("{n} commits"), "them"),
    };
    let pulled = pulled
        .strip_prefix("refs/remotes/")
        .or(pulled.strip_prefix("refs/heads/"))
        .unwrap_or(&pulled);
    Some(format!(
        "{commits}{NO_LONGER_IN_THE_BRANCH}{last}): '{pulled}' was rewritten without {them}, and the \
         Reflog still has {them}"
    ))
}

/// The reference that keeps here the branch `theirs` (in full) of a remote with these `remote.<name>.fetch`.
fn tracked_as(fetched: &[String], theirs: &str) -> Option<String> {
    fetched.iter().find_map(|spec| {
        let (from, to) = spec.trim_start_matches('+').split_once(':')?;
        if from == theirs {
            return Some(to.to_string());
        }
        let (start, end) = from.split_once('*')?;
        let name = theirs.strip_prefix(start)?.strip_suffix(end)?;
        Some(to.replacen('*', name, 1))
    })
}

/// Where the repositories checked out with no branch (the submodules of one, each with its path and its
/// Git directory) stood before a command that may move them.
pub(super) struct HeadsAt(Vec<(String, PathBuf, String)>);

impl HeadsAt {
    /// Of `paths` in `root`, or of every submodule; with `inside`, of those inside them too. Two files
    /// read for each, and no git.
    pub(super) fn read(root: &str, paths: Option<&[String]>, inside: bool) -> Self {
        let mut found = Vec::new();
        Self::level(Path::new(root), "", paths, inside, 0, &mut found);
        Self(found)
    }

    fn level(
        root: &Path,
        prefix: &str,
        paths: Option<&[String]>,
        inside: bool,
        depth: usize,
        found: &mut Vec<(String, PathBuf, String)>,
    ) {
        let paths: Vec<String> = match paths {
            Some(paths) => paths.to_vec(),
            None => super::submodule::index_gitlinks_with_ids(&root.to_string_lossy())
                .into_iter()
                .map(|(path, _)| path)
                .collect(),
        };
        for path in paths {
            if !crate::git::parse::is_path_inside(&path) {
                continue;
            }
            let folder = root.join(&path);
            let Some(dirs) = crate::git::gitdir::resolve_git_dirs(&folder) else {
                continue;
            };
            let shown = format!("{prefix}{path}");
            if let Ok(Some(head)) = detached_at(&dirs.git_dir) {
                found.push((shown.clone(), dirs.git_dir, head));
            }
            if inside
                && depth < crate::git::parse::NESTED_SUBMODULE_DEPTH
                && folder.join(".gitmodules").is_file()
            {
                Self::level(&folder, &format!("{shown}/"), None, true, depth + 1, found);
            }
        }
    }

    /// What each that moved since left of the commits made in it. A file read for each, the reflog of those
    /// that moved, and then only where the commit left was made here whether, read in process, something has
    /// it, which walks the history, and a git where nothing has. `also`: those of the user made elsewhere
    /// count too ([`is_of_the_user`]).
    fn what_each_left(&self, also: bool) -> Vec<(&str, String)> {
        let mut said = Vec::new();
        for (path, git_dir, was_at) in &self.0 {
            let now = detached_at(git_dir).ok().flatten();
            if now.as_ref() == Some(was_at) {
                continue;
            }
            let tip = std::slice::from_ref(was_at);
            let named = || {
                crate::git::inproc::enabled()
                    && crate::git::inproc_push::references_reach(&git_dir.to_string_lossy(), tip)
                        .unwrap_or(false)
            };
            let moves = Moves::read(git_dir);
            let logged = moves.as_ref().is_ok_and(|moves| !moves.is_empty());
            let left = match moves {
                Ok(moves) if !also && !moves.has_made(was_at) => continue,
                Ok(_) if named() => continue,
                Ok(moves) if also && !is_of_the_user(git_dir, &moves, was_at) => continue,
                Ok(_) => named_by_nothing(git_dir, tip, &["HEAD"]),
                Err(error) => Err(error),
            };
            match left {
                Ok(left) => said.extend(left.said(logged).map(|left| (path.as_str(), left))),
                Err(error) => log::warn!("could not look for the commits left in {path}: {error}"),
            }
        }
        said
    }

    /// What the submodules that moved since left: "In submodule 'lib', 1 commit is on no branch now, …".
    pub(super) fn left(&self) -> Option<String> {
        let said = self.what_each_left(false);
        let (path, first) = said.first()?;
        let more = match said.len() - 1 {
            0 => String::new(),
            1 => " (and another submodule)".to_string(),
            n => format!(" (and {n} more submodules)"),
        };
        let first = first.replacen("the Reflog has", "open it, and its Reflog has", 1);
        Some(format!("In submodule '{path}'{more}, {first}"))
    }
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    #[test]
    fn branch_checkout__gits_warning_of_commits_left_is_read() {
        let stderr = "Warning: you are leaving 6 commits behind, not connected to\n\
                      any of your branches:\n\n  111e612 sixth: a fix\n  222e612 fifth\n  333e612 fourth\n  \
                      444e612 third\n ... and 2 more.\n\nIf you want to keep them by creating a new \
                      branch, this may be a good time\nto do so with:\n\n git branch <new-branch-name> \
                      111e612\n\nSwitched to branch 'main'\n";
        let left = CommitsLeft::warned_by_git(stderr).expect("read");
        assert_eq!(left.count, 6);
        assert_eq!(left.commits.len(), 4);
        assert_eq!(left.commits[0].0, "111e612");
        let said = left.said(true).expect("said");
        assert!(
            said.starts_with("6 commits are on no branch now, the last is 111e612 sixth: a fix: "),
            "{said}"
        );
        assert_eq!(
            CommitsLeft::warned_by_git("Switched to branch 'main'\n"),
            None
        );
    }
}
