//! What a merge, a rebase, a cherry-pick, a revert, a stash or a bisect would delete: where the
//! index has a gitlink whose folder holds a repository (a submodule checked out, or one embedded
//! there) and a commit on the way has a file at that path, or at a folder above it, git deletes the
//! folder to write the file, with the repository's uncommitted work, and says nothing (tried with
//! Git 2.35.8, 2.39.5, 2.45.4 and 2.56). A checkout refuses it
//! (`ops::working_tree_guard::refuse_repositories_a_move_deletes`), and so do these: every git
//! CtrlGit starts comes through [`before`], which refuses it before git moves anything.
//!
//! What git would do is followed commit by commit for those folders alone ([`Followed`]): a merge
//! or a replayed commit takes the folder away only where it turns the gitlink the index has into a
//! file. Another gitlink there is a conflict, and git leaves the folder; so does a commit that
//! deletes the gitlink, or puts a folder there. The folder of a submodule that is not checked out and
//! holds files counts as one with a repository: no list shows them (CINQUEB-2 of the search for lost
//! work). A file that comes after such a commit counts: git
//! writes over the folder it left when it is ignored by then, and stops there when it is not.
//!
//! In a repository with nothing in the folder of a gitlink: the index, in process, before one of these
//! commands, and no git. With one, what the commits have at those paths, in process
//! (`inproc_state::at_paths`); git is asked only where the in-process reads give up, and, once one
//! of the commits has a file there, for which of them it takes and in which order.

use crate::error::{AppError, AppResult};
use crate::git::exec::{git_exec, git_exec_stdin};
use crate::git::gitdir::{read_small_text, resolve_git_dirs};
use crate::git::inproc_state::{self, AtPath};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

/// Refuses the git command `args` (its subcommand at `at`), given `stdin`, when it would delete a
/// repository in the working tree at `root`. `edited`: another program writes the list of commits
/// of an interactive rebase; whoever starts it has looked at them ([`before_picks`]).
pub(crate) fn before(
    root: &Path,
    args: &[&str],
    at: usize,
    stdin: Option<&[u8]>,
    edited: bool,
) -> AppResult<()> {
    let given = &args[at + 1..];
    if !is_followed(args, at) {
        return Ok(());
    }
    let Some(mut here) = Followed::new(root) else {
        return Ok(());
    };
    here.command(args[at], given, stdin, edited);
    here.refusal()
}

/// Whether the git command `args` (its subcommand at `at`) writes the files of commits over those there
/// in a way [`before`] follows.
pub(crate) fn is_followed(args: &[&str], at: usize) -> bool {
    match args[at] {
        "merge" | "rebase" | "cherry-pick" | "revert" | "bisect" | "am" => true,
        "stash" => matches!(args.get(at + 1), Some(&("apply" | "pop" | "branch"))),
        _ => false,
    }
}

/// A step git takes: how the files go from one commit to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Taken {
    /// `to` is checked out, over whatever `HEAD` is then.
    Move { to: String },
    /// The changes from `from` (nothing: the first commit) to `to` are merged into what is there.
    Apply { from: Option<String>, to: String },
    /// `to` is merged, from where the two parted.
    Merge { to: String },
    /// A patch that writes these paths (`true`: it makes the file), merged where it does not apply as it is.
    Patch { paths: Vec<(String, bool)> },
    /// What is there now has a name in a list of commits that makes merges again.
    Label { name: String },
    /// What had that name is checked out again.
    Back { name: String },
}

/// The steps the git command `args` (its subcommand at `at`) takes, as far as they are known: what [`before`] follows for the folders with a repository, for one who looks
/// at something else in them. A few git commands, those of a rebase or a bisect.
pub(crate) fn steps_of(
    root: &Path,
    args: &[&str],
    at: usize,
    stdin: Option<&[u8]>,
    edited: bool,
) -> Vec<Taken> {
    let mut here = Followed::of(root, Vec::new());
    here.taken = Some(Vec::new());
    here.command(args[at], &args[at + 1..], stdin, edited);
    here.taken.unwrap_or_default()
}

/// [`steps_of`] of the rebase [`before_picks`] looks at.
pub(crate) fn steps_of_picks(
    root: &Path,
    base: Option<&str>,
    commits: &[&str],
    as_they_are: usize,
) -> Vec<Taken> {
    let mut here = Followed::of(root, Vec::new());
    here.taken = Some(Vec::new());
    here.picks_onto(base, commits, as_they_are);
    here.taken.unwrap_or_default()
}

/// Refuses an interactive rebase of `root` onto `base` (none: from the first commit) that applies
/// `commits`, in that order, when it would delete a repository in the working tree. The first
/// `as_they_are` are picked with no change: those that follow `base` already are not applied again.
pub(crate) fn before_picks(
    root: &Path,
    base: Option<&str>,
    commits: &[&str],
    as_they_are: usize,
) -> AppResult<()> {
    let Some(mut here) = Followed::new(root) else {
        return Ok(());
    };
    here.picks_onto(base, commits, as_they_are);
    here.refusal()
}

/// Refuses what *Continue* (or *Skip*, `skip`) of the operation `kind` in progress in `root` would
/// delete, before CtrlGit does anything for it.
pub(crate) fn before_going_on(root: &str, kind: &str, skip: bool) -> AppResult<()> {
    let how = if skip { "--skip" } else { "--continue" };
    before(Path::new(root), &[kind, how], 0, None, false)
}

/// Refuses to merge the commits a fetch just brought, for a pull git ends by itself.
pub(crate) fn before_merging(root: &Path, commits: &[String]) -> AppResult<()> {
    let Some(mut here) = Followed::new(root) else {
        return Ok(());
    };
    let commits: Vec<&str> = commits.iter().map(String::as_str).collect();
    here.merge(&commits);
    here.refusal()
}

/// The files the patches of `patch` write, by the names they have after.
pub(crate) fn written_by_a_patch(patch: &[u8]) -> Vec<String> {
    let mut files: Vec<PatchedFile> = Vec::new();
    for line in String::from_utf8_lossy(patch).lines() {
        if let Some(names) = line.strip_prefix("diff --git ") {
            files.push(PatchedFile::named(names));
        } else if let Some(file) = files.last_mut() {
            file.read(line);
        }
    }
    files.retain(|file| file.file_after && !file.path.is_empty());
    files.into_iter().map(|file| file.path).collect()
}

/// Whether the working tree at `root` has a repository, or files, at a gitlink of its index.
pub(crate) fn has_some(root: &Path) -> bool {
    Followed::new(root).is_some()
}

/// The folders with a repository, and what they are at each step git takes.
struct Followed {
    root: String,
    paths: Vec<String>,
    /// The gitlink the index has at each path; `None` once git no longer has the folder for a
    /// submodule: it leaves it alone, and does not write over it.
    now: Vec<Option<String>>,
    /// What each commit looked at has there.
    read: HashMap<String, Rc<[AtPath]>>,
    /// By path, the commit whose file takes its place.
    deleted: Vec<Option<String>>,
    /// By path, whether git may stop there instead of deleting it: a file over a folder it left,
    /// ignored or not, or a patch it only merges when it does not apply.
    or_stops: Vec<bool>,
    /// Patches are applied with no merge to fall back on.
    only_applies: bool,
    /// A folder among those looked for has a name that is not UTF-8, which no read in process finds in
    /// a commit: the steps themselves are looked at ([`Followed::odd_names_refusal`]).
    odd: bool,
    /// The steps taken, when they are asked for ([`steps_of`]): every one is then followed, whatever
    /// the commits have at `paths`.
    taken: Option<Vec<Taken>>,
}

/// A commit git applies: what it changes from `from` (nothing: the first one) to `to`.
struct Step {
    from: Option<String>,
    to: String,
    /// The one named when it deletes a folder.
    commit: String,
}

/// What is left of a line of a list of commits to go through.
enum Todo {
    Apply(Step),
    /// Checks a commit out, or a point of the list.
    Reset(String),
    Label(String),
}

impl Followed {
    /// `None` without a repository at a gitlink.
    fn new(root: &Path) -> Option<Self> {
        let top = root.to_string_lossy().into_owned();
        // With the in-process reads off no git runs to ask where nothing shows a submodule.
        if !crate::git::inproc::enabled() && !crate::ops::shows_submodules(root) {
            return None;
        }
        let mut paths = Vec::new();
        let mut now = Vec::new();
        let mut odd = false;
        for (path, id) in crate::ops::index_gitlinks_in_conflict_too(&top) {
            if crate::ops::holds_something_in(&top, &path) {
                if path.contains('\u{FFFD}') {
                    odd = true;
                    continue;
                }
                paths.push(path);
                now.push(Some(id));
            }
        }
        if paths.is_empty() && !odd {
            return None;
        }
        let mut here = Self::of(root, paths);
        here.now = now;
        here.odd = odd;
        here.taken = odd.then(Vec::new);
        Some(here)
    }

    fn of(root: &Path, paths: Vec<String>) -> Self {
        Self {
            root: root.to_string_lossy().into_owned(),
            deleted: vec![None; paths.len()],
            or_stops: vec![false; paths.len()],
            only_applies: false,
            now: vec![None; paths.len()],
            paths,
            read: HashMap::new(),
            odd: false,
            taken: None,
        }
    }

    /// `None` when what git does is not known to its end.
    fn command(
        &mut self,
        command: &str,
        given: &[&str],
        stdin: Option<&[u8]>,
        edited: bool,
    ) -> Option<()> {
        match command {
            "merge" => self.merge(given),
            "rebase" => self.rebase(given, edited),
            "cherry-pick" | "revert" => self.picks_named(given, stdin, command == "revert"),
            "stash" => self.stash(given),
            "bisect" => self.bisect(given),
            "am" => self.am(given, stdin),
            _ => None,
        }
    }

    fn take(&mut self, step: impl FnOnce() -> Taken) {
        if let Some(taken) = &mut self.taken {
            taken.push(step());
        }
    }

    /// The refusal for a folder with a name that is not UTF-8: the steps one by one, as git lists
    /// what they change.
    fn odd_names_refusal(&self) -> AppResult<()> {
        for step in self.taken.iter().flatten().filter(|_| self.odd) {
            let merged_from;
            let (from, to) = match step {
                Taken::Move { to } => ("HEAD", to),
                Taken::Apply {
                    from: Some(from),
                    to,
                } => (from.as_str(), to),
                Taken::Apply { from: None, .. }
                | Taken::Patch { .. }
                | Taken::Label { .. }
                | Taken::Back { .. } => continue,
                Taken::Merge { to } => {
                    let base = git_exec(&self.root, &["merge-base", "HEAD", to]);
                    merged_from = base.unwrap_or_default().trim().to_string();
                    (merged_from.as_str(), to)
                }
            };
            let found = crate::ops::repositories_a_move_deletes(&self.root, from, to);
            let found: Vec<String> = found
                .unwrap_or_default()
                .into_iter()
                .filter(|folder| folder.contains('\u{FFFD}'))
                .collect();
            if !found.is_empty() {
                let whose = format!("'{}'", shown(to));
                let why = crate::ops::deleted_for_a_file(&self.root, &found, &whose);
                return Err(AppError::Refused(why));
            }
        }
        Ok(())
    }

    fn refusal(&self) -> AppResult<()> {
        type ByCommit<'a> = Vec<((&'a String, bool), Vec<String>)>;
        let mut by_commit: ByCommit<'_> = Vec::new();
        for (at, path) in self.paths.iter().enumerate() {
            let Some(commit) = &self.deleted[at] else {
                continue;
            };
            let key = (commit, self.or_stops[at]);
            let path = format!("{path}/");
            match by_commit.iter_mut().find(|(of, _)| *of == key) {
                Some((_, paths)) => paths.push(path),
                None => by_commit.push((key, vec![path])),
            }
        }
        if by_commit.is_empty() {
            return self.odd_names_refusal();
        }
        let messages: Vec<String> = by_commit
            .iter()
            .map(|((commit, or_stops), paths)| {
                let whose = format!("'{}'", shown(commit));
                let message = crate::ops::deleted_for_a_file(&self.root, paths, &whose);
                match or_stops {
                    true => {
                        message.replacen("git would delete", "git would stop there, or delete", 1)
                    }
                    false => message,
                }
            })
            .collect();
        Err(AppError::Refused(messages.join(" ")))
    }

    // What git does, step by step. `None` when it is not known, or git ends by itself: nothing
    // more is followed.

    fn merge(&mut self, given: &[&str]) -> Option<()> {
        if given.contains(&"--abort") {
            let head = self.id("HEAD")?;
            return self.move_to(&head, "HEAD");
        }
        if given.contains(&"--continue") || given.contains(&"--quit") {
            return None;
        }
        self.autostash(given, |this| {
            crate::ops::merge_autostash_on(&this.root, None)
        })?;
        let with_a_value = [
            "-m",
            "-F",
            "--file",
            "-s",
            "--strategy",
            "-X",
            "--strategy-option",
            "--into-name",
            "--cleanup",
        ];
        for name in names(given, &with_a_value) {
            let theirs = self.id(name)?;
            if !self.keeps_ours(given) {
                self.take(|| Taken::Merge { to: theirs.clone() });
            }
            let there = self.at(&theirs)?;
            let in_the_way: Vec<usize> = (0..self.paths.len())
                .filter(|at| there[*at] == AtPath::File && self.now[*at].is_some())
                .collect();
            if in_the_way.is_empty() {
                continue;
            }
            if self.keeps_ours(given) {
                return None;
            }
            // Theirs only when they turned it into a file since the two parted.
            let bases = git_exec(&self.root, &["merge-base", "--all", "HEAD", &theirs]).ok()?;
            let bases: Vec<&str> = bases.lines().collect();
            // Several, which git merges first: what it makes of the whole.
            if bases.len() > 1
                && let Ok((merged, _)) = crate::ops::merge_tree(&self.root, None, "HEAD", &theirs)
            {
                let merged = self.at(&merged)?;
                for at in in_the_way {
                    if merged[at] == AtPath::File {
                        self.deleted[at].get_or_insert(name.to_string());
                    }
                }
                continue;
            }
            for base in bases {
                let base = self.at(base)?;
                for at in &in_the_way {
                    if self.is_ours(*at, &base[*at]) {
                        self.deleted[*at].get_or_insert(name.to_string());
                    }
                }
            }
        }
        Some(())
    }

    /// Whether a merge takes nothing of the other side (`-s ours`, also from the settings).
    fn keeps_ours(&self, given: &[&str]) -> bool {
        let says = |given: &[&str]| {
            let apart = |pair: &[&str]| matches!(pair, ["-s" | "--strategy", "ours"]);
            given.contains(&"--strategy=ours")
                || given.contains(&"-sours")
                || given.windows(2).any(apart)
        };
        let named = given
            .iter()
            .any(|arg| arg.starts_with("-s") || arg.starts_with("--strategy"));
        let of_branch = || {
            let branch = crate::git::gitdir::read_head_branch(Path::new(&self.root))?;
            self.setting(&format!("branch.{branch}.mergeOptions"))
        };
        says(given)
            || !named
                && (self.setting("pull.twohead").as_deref() == Some("ours")
                    || of_branch().is_some_and(|options| {
                        says(&options.split_whitespace().collect::<Vec<_>>())
                    }))
    }

    /// The autostash of a merge or a rebase takes the index and the working tree back to `HEAD`
    /// first: a file there goes over a repository staged in its place, and a submodule whose new
    /// commit is staged is at `HEAD`'s again, for what comes after it. `on`: what the settings say.
    fn autostash(&mut self, given: &[&str], on: fn(&Self) -> bool) -> Option<()> {
        let Some(head) = self.id("HEAD") else {
            // No commit yet, and nothing to set aside.
            return Some(());
        };
        let there = self.at(&head)?;
        let differs = |at: usize| match &there[at] {
            AtPath::File => self.now[at].is_some(),
            AtPath::Gitlink(id) => self.now[at].as_ref() != Some(id),
            _ => false,
        };
        let differing: Vec<usize> = (0..self.paths.len()).filter(|at| differs(*at)).collect();
        if differing.is_empty()
            || given.contains(&"--no-autostash")
            || !(given.contains(&"--autostash") || on(self))
        {
            return Some(());
        }
        for at in differing {
            match &there[at] {
                AtPath::Gitlink(id) => self.now[at] = Some(id.clone()),
                _ => {
                    self.deleted[at].get_or_insert("HEAD".to_string());
                }
            }
        }
        Some(())
    }

    fn setting(&self, key: &str) -> Option<String> {
        if crate::git::inproc::enabled()
            && let Ok(value) = crate::git::inproc::config_string(&self.root, key)
        {
            return value;
        }
        let value = git_exec(&self.root, &["config", "--get", key]).ok()?;
        Some(value.trim_end_matches('\n').to_string())
    }

    fn is_on(&self, key: &str) -> bool {
        self.setting(key)
            .is_some_and(|value| crate::ops::is_true(&value))
    }

    fn rebase(&mut self, given: &[&str], edited: bool) -> Option<()> {
        let git_dir = resolve_git_dirs(Path::new(&self.root))?.git_dir;
        let merging = git_dir.join("rebase-merge");
        let applying = git_dir.join("rebase-apply");
        if given.contains(&"--abort") {
            let before = [&merging, &applying]
                .iter()
                .find_map(|dir| crate::git::gitdir::id_in_file(&dir.join("orig-head")))?;
            return self.move_to(&before, &before);
        }
        if given.contains(&"--continue") || given.contains(&"--skip") {
            if given.contains(&"--skip") {
                let head = self.id("HEAD")?;
                self.move_to(&head, "HEAD")?;
            }
            if applying.is_dir() {
                return self.patches_left(&applying);
            }
            let todo = crate::git::gitdir::list_text(&merging.join("git-rebase-todo")).ok()?;
            let todo = self.todo(&todo);
            return self.go_through(todo);
        }
        if given.contains(&"--quit") || given.contains(&"--edit-todo") {
            return None;
        }
        self.autostash(given, |this| this.is_on("rebase.autoStash"))?;
        if edited {
            // Looked at by who gives the list ([`before_picks`]).
            return Some(());
        }
        let with_a_value = [
            "--onto",
            "-s",
            "--strategy",
            "-X",
            "--strategy-option",
            "-x",
            "--exec",
            "-C",
        ];
        let from_the_start = given.contains(&"--root");
        let mut named = names(given, &with_a_value).into_iter();
        let upstream_named = match from_the_start {
            true => None,
            false => Some(named.next().unwrap_or("@{upstream}")),
        };
        let upstream = match upstream_named {
            Some(name) => Some(self.id(name)?),
            None => None,
        };
        let onto_named = given
            .windows(2)
            .find(|pair| pair[0] == "--onto")
            .map(|pair| pair[1])
            .or_else(|| given.iter().find_map(|arg| arg.strip_prefix("--onto=")))
            .or(upstream_named);
        let onto = match onto_named {
            Some(name) => Some(self.id(name)?),
            None => None,
        };
        let tip = match named.next() {
            // `git rebase <onto> <branch>` takes a branch before a tag.
            Some(tip) => self
                .id(&format!("refs/heads/{tip}"))
                .or_else(|| self.id(tip))?,
            None => self.id("HEAD")?,
        };
        let hidden: Vec<&str> = upstream.iter().chain(&onto).map(String::as_str).collect();
        let reached = self.commits_between(&tip, &hidden)?;
        // Those where a side parted too: git goes back there to make its merge again.
        let near: Vec<String> = reached
            .iter()
            .flat_map(|(id, parents)| std::iter::once(id).chain(parents))
            .chain(&onto)
            .cloned()
            .collect();
        if !self.any_has_a_file(&near)? {
            return Some(());
        }

        // The commits git replays, in its order: without those the upstream has under another id.
        let keeps_merges = self.keeps_merges(given);
        let range = match (&upstream, &onto) {
            (Some(upstream), _) => vec![format!("{upstream}...{tip}")],
            (None, Some(onto)) => vec![tip.clone(), format!("^{onto}")],
            (None, None) => vec![tip.clone()],
        };
        let mut args = vec!["rev-list", "--topo-order", "--reverse", "--parents"];
        if upstream.is_some() {
            args.extend(["--cherry-pick", "--right-only"]);
        }
        if !keeps_merges {
            args.push("--no-merges");
        }
        args.extend(range.iter().map(String::as_str));
        let listed = git_exec(&self.root, &args).ok()?;
        let mut commits: Vec<(String, Vec<String>)> = listed
            .lines()
            .filter_map(|line| {
                let mut ids = line.split_whitespace().map(str::to_string);
                Some((ids.next()?, ids.collect()))
            })
            .collect();
        if commits.iter().any(|(_, parents)| parents.len() > 1) {
            let cousins = self
                .merges_wanted(given)
                .is_some_and(|how| how.contains("cousins"));
            let parted = match (&upstream, cousins) {
                (Some(upstream), false) => {
                    let bases = git_exec(&self.root, &["merge-base", "--all", upstream, &tip]);
                    let bases = bases.unwrap_or_default();
                    Some(bases.lines().map(str::to_string).collect())
                }
                _ => None,
            };
            let onto = onto.map(|onto| (onto, onto_named.unwrap_or_default()));
            return self.with_merges(onto, parted, &reached, &commits);
        }
        // The first ones that are on the new base already stay as they are: git starts after them.
        let again = |arg: &&str| {
            let alone = [
                "-f",
                "-x",
                "--force-rebase",
                "--no-ff",
                "--signoff",
                "--root",
            ];
            let start = [
                "--exec",
                "--ignore-date",
                "--reset-author-date",
                "--committer-date",
            ];
            alone.contains(arg) || start.iter().any(|start| arg.starts_with(start))
        };
        let as_they_are = if given.iter().any(again) {
            0
        } else {
            commits.len()
        };
        match onto {
            Some(onto) => {
                let (mut base, mut named) = (onto, onto_named.unwrap_or_default().to_string());
                for _ in 0..as_they_are {
                    if commits.first()?.1.first() != Some(&base) {
                        break;
                    }
                    base = commits.remove(0).0;
                    named.clone_from(&base);
                }
                if self.id("HEAD").as_ref() == Some(&base) && commits.is_empty() {
                    return Some(());
                }
                self.move_to(&base, &named)?;
            }
            None => self.leave_all(),
        }
        let steps = commits
            .iter()
            .map(|(id, parents)| Todo::Apply(step(id, parents.first())))
            .collect();
        self.go_through(steps)
    }

    /// Whether a rebase makes the merges again.
    fn keeps_merges(&self, given: &[&str]) -> bool {
        self.merges_wanted(given).is_some_and(|how| {
            !["false", "no", "off", "0", ""].contains(&how.to_ascii_lowercase().as_str())
        })
    }

    /// What `--rebase-merges` or `rebase.rebaseMerges` says.
    fn merges_wanted(&self, given: &[&str]) -> Option<String> {
        let last = given.iter().rev().find(|arg| {
            **arg == "-r" || arg.starts_with("--rebase-merges") || **arg == "--no-rebase-merges"
        });
        match last {
            Some(&"--no-rebase-merges") => None,
            Some(arg) => Some(
                arg.split_once('=')
                    .map_or("true", |(_, how)| how)
                    .to_string(),
            ),
            None => self.setting("rebase.rebaseMerges"),
        }
    }

    /// A rebase that makes the merges again: `commits`, in git's order, of those `reached`. Each
    /// starts from what its first parent became: the new base where the branch left the upstream
    /// (`parted`, its merge bases; none when every side goes there), or, for a side that left it
    /// somewhere else, that very commit, which git checks out again.
    fn with_merges(
        &mut self,
        onto: Option<(String, &str)>,
        parted: Option<Vec<String>>,
        reached: &[(String, Vec<String>)],
        commits: &[(String, Vec<String>)],
    ) -> Option<()> {
        match &onto {
            Some((onto, named)) => self.move_to(onto, named)?,
            None => self.leave_all(),
        }
        let on_the_base = self.now.clone();
        let label = |name: &str| Taken::Label { name: name.into() };
        let back = |name: &str| Taken::Back { name: name.into() };
        self.take(|| label("onto"));
        let parents: HashMap<&String, &Vec<String>> =
            reached.iter().map(|(id, parents)| (id, parents)).collect();
        let made: HashSet<&String> = commits.iter().map(|(id, _)| id).collect();
        let mut after: HashMap<String, Vec<Option<String>>> = HashMap::new();
        for (id, its_parents) in commits {
            // Past those left out, which the upstream has.
            let mut from = its_parents.first();
            while let Some(parent) = from
                && !made.contains(parent)
                && let Some(above) = parents.get(parent)
            {
                from = above.first();
            }
            match from {
                Some(parent) if after.contains_key(parent) => {
                    self.take(|| back(parent));
                    self.now = after[parent].clone();
                }
                Some(parent)
                    if parted
                        .as_ref()
                        .is_some_and(|parted| !parted.contains(parent)) =>
                {
                    self.move_to(parent, parent)?;
                }
                _ => {
                    self.take(|| back("onto"));
                    self.now.clone_from(&on_the_base);
                }
            }
            self.go_through(vec![Todo::Apply(step(id, its_parents.first()))])?;
            self.take(|| label(id));
            after.insert(id.clone(), self.now.clone());
        }
        Some(())
    }

    /// git starts from nothing: it leaves the folders, no longer its own.
    fn leave_all(&mut self) {
        self.now.iter_mut().for_each(|now| *now = None);
    }

    fn picks_onto(
        &mut self,
        base: Option<&str>,
        mut commits: &[&str],
        as_they_are: usize,
    ) -> Option<()> {
        match base {
            Some(base) => {
                let mut id = self.id(base)?;
                let mut named = base;
                for _ in 0..as_they_are {
                    let Some((first, rest)) = commits.split_first() else {
                        break;
                    };
                    if self.parents(first)?.first() != Some(&id) {
                        break;
                    }
                    (id, named, commits) = (first.to_string(), first, rest);
                }
                self.move_to(&id, named)?;
            }
            None => self.leave_all(),
        }
        let steps = self.steps(commits, None, false)?;
        self.go_through(steps)
    }

    fn picks_named(&mut self, given: &[&str], stdin: Option<&[u8]>, revert: bool) -> Option<()> {
        let git_dir = resolve_git_dirs(Path::new(&self.root))?.git_dir;
        if given.contains(&"--abort") {
            let head = self.id("HEAD")?;
            // git goes back only when nothing moved `HEAD` since.
            let last = read_small_text(&git_dir.join("sequencer/abort-safety"));
            if last.is_some_and(|last| last.trim() != head) {
                return None;
            }
            let before = match read_small_text(&git_dir.join("sequencer/head")) {
                Some(before) => before.trim().to_string(),
                None => head,
            };
            return self.move_to(&before, &before);
        }
        if given.contains(&"--continue") || given.contains(&"--skip") {
            if given.contains(&"--skip") {
                let head = self.id("HEAD")?;
                self.move_to(&head, "HEAD")?;
            }
            // The one it stopped at is first in the list.
            let todo = crate::git::gitdir::list_text(&git_dir.join("sequencer/todo")).ok()?;
            let rest = todo.split_once('\n').map_or("", |(_, rest)| rest);
            let mainline = read_small_text(&git_dir.join("sequencer/opts")).and_then(|opts| {
                let line = opts
                    .lines()
                    .find(|line| line.trim().starts_with("mainline"))?;
                line.split('=').nth(1)?.trim().parse().ok()
            });
            let ids: Vec<&str> = rest
                .lines()
                .filter(|line| !line.starts_with('#'))
                .filter_map(|line| line.split_whitespace().nth(1))
                .collect();
            let steps = self.steps(&ids, mainline, revert)?;
            return self.go_through(steps);
        }
        if given.contains(&"--quit") {
            return None;
        }
        let with_a_value = [
            "-m",
            "--mainline",
            "-s",
            "--strategy",
            "-X",
            "--strategy-option",
            "--cleanup",
        ];
        let mainline = given
            .windows(2)
            .find(|pair| matches!(pair[0], "-m" | "--mainline"))
            .and_then(|pair| pair[1].parse().ok());
        let read = stdin.map(String::from_utf8_lossy);
        let mut named = names(given, &with_a_value);
        if given.contains(&"--stdin") {
            named.extend(read.iter().flat_map(|read| read.lines()));
        }
        let listed;
        if named
            .iter()
            .any(|name| name.contains("..") || name.starts_with('^'))
        {
            let mut args = vec!["rev-list"];
            if !revert {
                args.push("--reverse");
            }
            args.extend(named);
            listed = git_exec(&self.root, &args).ok()?;
            named = listed.lines().collect();
        }
        let steps = self.steps(&named, mainline, revert)?;
        self.go_through(steps)
    }

    fn stash(&mut self, given: &[&str]) -> Option<()> {
        let mut named = names(&given[1..], &[]).into_iter();
        let on_a_branch = given[0] == "branch";
        if on_a_branch {
            named.next()?;
        }
        let stash = self.id(named.next().unwrap_or("refs/stash"))?;
        let parents = self.parents(&stash)?;
        if on_a_branch {
            // Checked out where it was made, then put back with its index.
            let parent = parents.first()?;
            self.move_to(parent, parent)?;
        }
        let start = self.now.clone();
        let mut trees = vec![stash.clone()];
        if on_a_branch || given.contains(&"--index") {
            trees.extend(parents.get(1).cloned());
        }
        for tree in trees {
            self.now = start.clone();
            self.go_through(vec![Todo::Apply(Step {
                from: parents.first().cloned(),
                to: tree,
                commit: "the stash".to_string(),
            })])?;
        }
        Some(())
    }

    fn am(&mut self, given: &[&str], stdin: Option<&[u8]>) -> Option<()> {
        let applying = resolve_git_dirs(Path::new(&self.root))?
            .git_dir
            .join("rebase-apply");
        if given.contains(&"--abort") {
            let head = self.id("HEAD")?;
            // git goes back only when nothing moved `HEAD` since.
            let last = read_small_text(&applying.join("abort-safety"))?;
            if last.trim() != head {
                return None;
            }
            let before = self.id("ORIG_HEAD")?;
            return self.move_to(&before, &before);
        }
        if ["--continue", "--resolved", "-r"]
            .iter()
            .any(|how| given.contains(how))
        {
            return self.patches_left(&applying);
        }
        if given.contains(&"--skip") {
            let head = self.id("HEAD")?;
            self.move_to(&head, "HEAD")?;
            return self.patches_left(&applying);
        }
        if given.contains(&"--quit") {
            return None;
        }
        let merges = ["--3way", "-3"].iter().any(|how| given.contains(how));
        self.only_applies = !merges && !self.is_on("am.threeWay");
        let files = names(given, &[]);
        if files.is_empty() {
            self.patches(stdin?);
        }
        for file in files {
            self.patches(&std::fs::read(Path::new(&self.root).join(file)).ok()?);
        }
        Some(())
    }

    /// The patches after the one it stopped at, in the folder `applying` of `git am` or of a rebase
    /// that applies patches.
    fn patches_left(&mut self, applying: &Path) -> Option<()> {
        let number = |file: &str| read_small_text(&applying.join(file))?.trim().parse().ok();
        let (stopped, last): (usize, usize) = (number("next")?, number("last")?);
        for patch in stopped + 1..=last {
            self.patches(
                &crate::git::gitdir::regular_bytes(&applying.join(format!("{patch:04}"))).ok()?,
            );
        }
        Some(())
    }

    /// Applies the patches of a mailbox, one after the other. Where one does not apply as it is git
    /// merges it, and writes the file over the repository (`--3way`); without, it stops.
    fn patches(&mut self, mails: &[u8]) {
        let mails = String::from_utf8_lossy(mails);
        let mut files: Vec<PatchedFile> = Vec::new();
        let mut subject = String::from("the patch");
        for line in mails.lines() {
            if starts_a_mail(line) {
                self.patched(&std::mem::take(&mut files), &subject);
                subject = match line.split(' ').nth(1) {
                    Some(id) if crate::git::inproc_cache::is_object_id(id) => id.to_string(),
                    _ => "the patch".to_string(),
                };
            } else if let Some(names) = line.strip_prefix("diff --git ") {
                files.push(PatchedFile::named(names));
            } else if let Some(file) = files.last_mut() {
                file.read(line);
            }
        }
        self.patched(&files, &subject);
    }

    fn patched(&mut self, files: &[PatchedFile], commit: &str) {
        if !self.only_applies {
            self.take(|| Taken::Patch {
                paths: files
                    .iter()
                    .filter(|file| file.file_after && !file.path.is_empty())
                    .map(|file| {
                        // A renamed one may be renamed here too, a conflict.
                        let new = !file.file_before && file.renamed_from.is_none();
                        (file.path.clone(), new)
                    })
                    .collect(),
            });
        }
        // A submodule renamed, with no line that says it is one: not a file.
        let live = |path: &String| self.paths.contains(path);
        let renamed = |file: &PatchedFile| file.renamed_from.as_ref().is_some_and(live);
        let files: Vec<(&PatchedFile, bool)> = files.iter().map(|f| (f, renamed(f))).collect();
        let mut changes = Vec::new();
        for (at, path) in self.paths.iter().enumerate() {
            let here = || files.iter().filter(|(file, _)| file.path == *path);
            let gitlink = |id: Option<&String>| id.cloned().map(AtPath::Gitlink);
            let was = here().find_map(|(file, _)| gitlink(file.gitlink_before.as_ref()));
            let is = here().find_map(|(file, _)| gitlink(file.gitlink_after.as_ref()));
            let comes = files.iter().any(|(file, submodule)| {
                let rest = path.strip_prefix(&file.path);
                let there = rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
                there && file.file_after && !submodule
            });
            let had = here().any(|(file, _)| file.file_before);
            let goes = files
                .iter()
                .any(|(file, _)| file.renamed_from.as_ref() == Some(path));
            let file_or = |file: bool| if file { AtPath::File } else { AtPath::Other };
            let from = match (was, goes, &self.now[at]) {
                (Some(was), ..) => was,
                (None, true, Some(now)) => AtPath::Gitlink(now.clone()),
                _ => file_or(had),
            };
            changes.push((at, from, is.unwrap_or_else(|| file_or(comes))));
        }
        for (at, from, to) in changes {
            self.apply(at, &from, &to, commit);
        }
    }

    /// `git bisect` picks the commit itself. When none of those it may pick has a file there,
    /// nothing is refused, whichever it is; else the one it picks is found as it finds it (`git
    /// rev-list --bisect-vars`, or [`near_the_middle`] with some skipped), but in a bisect of some
    /// paths: any of them counts then.
    fn bisect(&mut self, given: &[&str]) -> Option<()> {
        let git_dir = resolve_git_dirs(Path::new(&self.root))?.git_dir;
        let (&command, given) = given.split_first()?;
        let terms = read_small_text(&git_dir.join("BISECT_TERMS")).unwrap_or_default();
        let mut terms = terms.lines();
        let term_bad = terms.next().unwrap_or("bad").to_string();
        let term_good = terms.next().unwrap_or("good").to_string();
        let mut bad: Option<String> = None;
        let mut good: Vec<String> = Vec::new();
        let mut skipped: Vec<String> = Vec::new();
        let mut bases_tested = false;
        let given_ids = |this: &Self| -> Option<Vec<String>> {
            let named: Vec<&str> = given
                .iter()
                .take_while(|arg| **arg != "--")
                .filter(|arg| !arg.starts_with('-'))
                .copied()
                .collect();
            named.into_iter().map(|name| this.id(name)).collect()
        };
        if command == "reset" {
            let start = match given.first() {
                Some(start) => start.to_string(),
                None => read_small_text(&git_dir.join("BISECT_START"))?
                    .trim()
                    .to_string(),
            };
            let id = self
                .id(&format!("refs/heads/{start}"))
                .or_else(|| self.id(&start))?;
            return self.move_to(&id, &start);
        }
        if command == "start" {
            // Over one in progress git goes back first.
            if let Some(start) = read_small_text(&git_dir.join("BISECT_START")) {
                let start = start.trim();
                let id = self
                    .id(&format!("refs/heads/{start}"))
                    .or_else(|| self.id(start))?;
                self.move_to(&id, start)?;
            }
            let mut ids = given_ids(self)?.into_iter();
            bad = ids.next();
            good.extend(ids);
        } else {
            let refs = git_exec(
                &self.root,
                &[
                    "for-each-ref",
                    "--format=%(objectname) %(refname)",
                    "refs/bisect",
                ],
            );
            for line in refs.ok()?.lines() {
                let (id, name) = line.split_once(' ')?;
                let name = name.strip_prefix("refs/bisect/")?;
                if name == term_bad {
                    bad = Some(id.to_string());
                } else if name.starts_with(&format!("{term_good}-")) {
                    good.push(id.to_string());
                } else if name.starts_with("skip-") {
                    skipped.push(id.to_string());
                }
            }
            let mut ids = given_ids(self)?;
            if ids.is_empty() {
                ids.push(self.id("HEAD")?);
            }
            // Tested before, and not again while the answers are about the commits git picked.
            let expected = read_small_text(&git_dir.join("BISECT_EXPECTED_REV"));
            bases_tested = git_dir.join("BISECT_ANCESTORS_OK").exists()
                && expected.is_some_and(|expected| ids.iter().all(|id| id == expected.trim()));
            if command == "bad" || command == "new" || command == term_bad {
                bad = ids.pop();
            } else if command == "good" || command == "old" || command == term_good {
                good.extend(ids);
            } else if command == "skip" {
                skipped.extend(ids);
            } else {
                return None;
            }
        }
        let (Some(bad), false) = (bad, good.is_empty()) else {
            return None;
        };
        let hidden: Vec<&str> = good.iter().map(String::as_str).collect();
        let mut may_pick: Vec<String> = self
            .commits_between(&bad, &hidden)?
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        // A good commit that is not before the bad one: git has their merge base tested first.
        let bases = |this: &Self| -> Option<Vec<String>> {
            let mut args = vec!["merge-base", "--all", &bad];
            args.extend(&hidden);
            let bases = git_exec(&this.root, &args).ok()?;
            Some(bases.lines().map(str::to_string).collect())
        };
        let mut not_before = Vec::new();
        if !bases_tested {
            for base in bases(self)? {
                if !good.contains(&base) && !skipped.contains(&base) {
                    not_before.push(base);
                }
            }
        }
        // The bad one is never tested: picked, the bisect is over.
        may_pick.retain(|commit| *commit != bad);
        may_pick.extend(not_before.iter().cloned());
        // Not in a partial clone without their trees, which would be downloaded one by one.
        let known = match crate::ops::is_partial_clone(&self.root) {
            true => {
                let ids: Vec<&str> = may_pick.iter().map(String::as_str).collect();
                self.read_in_process(&ids).is_some()
            }
            false => true,
        };
        if known && !self.any_has_a_file(&may_pick)? {
            return Some(());
        }
        let limited =
            crate::git::gitdir::state_text(&git_dir.join("BISECT_NAMES")).unwrap_or_default();
        let picked: Vec<String> = if !not_before.is_empty() {
            not_before
        } else if !limited.trim().is_empty() || given.contains(&"--") {
            may_pick
        } else {
            // Not `--bisect`, which adds the ends git recorded before this one.
            let how = match skipped.is_empty() {
                true => "--bisect-vars",
                false => "--bisect-all",
            };
            let mut args = vec!["rev-list", how, &bad, "--not"];
            args.extend(&hidden);
            let listed = git_exec(&self.root, &args).ok()?;
            let picked = if skipped.is_empty() {
                let variable = listed
                    .lines()
                    .find_map(|line| line.strip_prefix("bisect_rev="));
                variable.map(|id| id.trim_matches('\''))
            } else {
                near_the_middle(&listed, &skipped, &bad)
            };
            let picked = picked.filter(|id| !id.is_empty() && *id != bad);
            picked.map(str::to_string).into_iter().collect()
        };
        let start = self.now.clone();
        for commit in picked {
            self.now = start.clone();
            self.move_to(&commit, &commit)?;
        }
        Some(())
    }

    /// Whether one of `commits` has a file at one of the paths.
    fn any_has_a_file(&mut self, commits: &[String]) -> Option<bool> {
        let ids: Vec<&str> = commits.iter().map(String::as_str).collect();
        self.read(&ids)?;
        let file = |commit: &String| self.read[commit].contains(&AtPath::File);
        Some(self.taken.is_some() || commits.iter().any(file))
    }

    /// Checks `commit` out, as a checkout or a reset does: a file there takes the folder's place
    /// whatever the gitlink was.
    fn move_to(&mut self, commit: &str, named: &str) -> Option<()> {
        // Read in git's own files too (`sequencer/head`): nothing but a commit is gone back to.
        if !crate::git::inproc_cache::is_object_id(commit) {
            return None;
        }
        self.take(|| Taken::Move {
            to: commit.to_string(),
        });
        let there = self.at(commit)?;
        for (at, there) in there.iter().enumerate() {
            self.now[at] = match there {
                AtPath::File => {
                    self.deleted[at].get_or_insert(named.to_string());
                    None
                }
                AtPath::Gitlink(id) => Some(id.clone()),
                AtPath::Other => None,
            };
        }
        Some(())
    }

    fn go_through(&mut self, todo: Vec<Todo>) -> Option<()> {
        // All read together: see `at_paths`.
        let ids: Vec<&str> = todo
            .iter()
            .filter_map(|todo| match todo {
                Todo::Apply(step) => Some([step.from.as_deref(), Some(&step.to)]),
                _ => None,
            })
            .flatten()
            .flatten()
            .collect();
        self.read(&ids)?;
        let nothing: Rc<[AtPath]> = vec![AtPath::Other; self.paths.len()].into();
        let mut labels: HashMap<String, Vec<Option<String>>> = HashMap::new();
        for todo in &todo {
            match todo {
                Todo::Label(name) => {
                    self.take(|| Taken::Label { name: name.clone() });
                    labels.insert(name.clone(), self.now.clone());
                }
                Todo::Reset(name) => match labels.get(name) {
                    Some(then) => {
                        // Back to what the list had there, checked out before.
                        self.take(|| Taken::Back { name: name.clone() });
                        self.now = then.clone();
                    }
                    None => {
                        let id = self
                            .id(&format!("refs/rewritten/{name}"))
                            .or_else(|| self.id(name))?;
                        self.move_to(&id, &id)?;
                    }
                },
                Todo::Apply(step) => {
                    self.take(|| Taken::Apply {
                        from: step.from.clone(),
                        to: step.to.clone(),
                    });
                    let from = match &step.from {
                        Some(from) => self.read[from].clone(),
                        None => nothing.clone(),
                    };
                    let to = self.read[&step.to].clone();
                    if Rc::ptr_eq(&from, &to) {
                        continue;
                    }
                    for at in 0..self.paths.len() {
                        self.apply(at, &from[at], &to[at], &step.commit);
                    }
                }
            }
        }
        Some(())
    }

    /// Whether the gitlink there is the one at `was`.
    fn is_ours(&self, at: usize, was: &AtPath) -> bool {
        matches!((was, &self.now[at]), (AtPath::Gitlink(was), Some(now)) if was == now)
    }

    /// A commit that changes `from` to `to` at the path `at`, merged into what is there now.
    fn apply(&mut self, at: usize, from: &AtPath, to: &AtPath, commit: &str) {
        if from == to {
            return;
        }
        let ours = self.is_ours(at, from);
        let left = self.now[at].is_none();
        match (from, to) {
            (AtPath::Gitlink(_), AtPath::Gitlink(to)) if ours => self.now[at] = Some(to.clone()),
            (AtPath::Gitlink(_), AtPath::Gitlink(_)) => {}
            (AtPath::Gitlink(_), AtPath::File) if ours => {
                self.now[at] = None;
                self.or_stops[at] |= self.only_applies && self.deleted[at].is_none();
                self.deleted[at].get_or_insert(commit.to_string());
            }
            (AtPath::Other, AtPath::File) if left => {
                self.or_stops[at] |= self.deleted[at].is_none();
                self.deleted[at].get_or_insert(commit.to_string());
            }
            (AtPath::Gitlink(_), AtPath::Other) if ours => self.now[at] = None,
            (_, AtPath::Gitlink(to)) if left => self.now[at] = Some(to.clone()),
            _ => {}
        }
    }

    // What the commits have, and which they are.

    fn at(&mut self, commit: &str) -> Option<Rc<[AtPath]>> {
        self.read(&[commit])?;
        self.read.get(commit).cloned()
    }

    fn read(&mut self, commits: &[&str]) -> Option<()> {
        let mut missing: Vec<&str> = commits
            .iter()
            .filter(|commit| !self.read.contains_key(**commit))
            .copied()
            .collect();
        missing.sort_unstable();
        missing.dedup();
        if missing.is_empty() {
            return Some(());
        }
        if self.paths.is_empty() {
            let nothing: Rc<[AtPath]> = Vec::new().into();
            self.read.extend(
                missing
                    .into_iter()
                    .map(|id| (id.to_string(), nothing.clone())),
            );
            return Some(());
        }
        if self.read_in_process(&missing).is_some() {
            return Some(());
        }
        let read = self.read_with_git(&missing)?;
        self.read
            .extend(missing.into_iter().map(str::to_string).zip(read));
        Some(())
    }

    fn read_in_process(&mut self, commits: &[&str]) -> Option<()> {
        if !crate::git::inproc::enabled() {
            return None;
        }
        let read = inproc_state::at_paths(&self.root, commits, &self.paths).ok()?;
        self.read
            .extend(commits.iter().map(|id| id.to_string()).zip(read));
        Some(())
    }

    /// The same from one `git diff-tree`, each commit against nothing.
    fn read_with_git(&self, commits: &[&str]) -> Option<Vec<Rc<[AtPath]>>> {
        // The files at the folders above too.
        let mut places: Vec<&str> = Vec::new();
        for path in &self.paths {
            places.extend(path.match_indices('/').map(|(at, _)| &path[..at]));
            places.push(path);
        }
        places.sort_unstable();
        places.dedup();
        let empty = git_exec_stdin(&self.root, &["hash-object", "-t", "tree", "--stdin"], "");
        let empty = empty.ok()?;
        let mut trees = String::new();
        for commit in commits {
            trees += &format!("{commit}^{{tree}}\n");
        }
        let check = ["cat-file", "--batch-check=%(objectname)"];
        let trees = git_exec_stdin(&self.root, &check, &trees).ok()?;
        let trees: Vec<&str> = trees.lines().collect();
        if trees.len() != commits.len() {
            return None;
        }
        let pairs: String = trees
            .iter()
            .map(|tree| format!("{} {tree}\n", empty.trim()))
            .collect();
        let args = ["--literal-pathspecs", "diff-tree", "--stdin", "-r", "-z"];
        let args = [
            &args[..],
            &["--no-abbrev", "--no-renames", "--raw", "--"],
            &places,
        ]
        .concat();
        let listed = git_exec_stdin(&self.root, &args, &pairs).ok()?;
        let mut of_tree: HashMap<&str, HashMap<&str, AtPath>> = HashMap::new();
        let mut tree = "";
        let mut fields = listed.split('\0');
        while let Some(field) = fields.next() {
            // `<empty> <tree>`, and a line break, before the entries of each.
            let entry = match field.rsplit_once('\n') {
                Some((pair, entry)) => {
                    tree = pair.trim().rsplit(' ').next()?;
                    entry
                }
                None => field,
            };
            let Some(entry) = entry.strip_prefix(':') else {
                if !entry.trim().is_empty() {
                    tree = entry.trim().rsplit(' ').next()?;
                }
                continue;
            };
            let path = fields.next()?;
            let mut parts = entry.split(' ').skip(1);
            let (mode, id) = (parts.next()?, parts.nth(1)?);
            let there = match mode {
                "160000" => AtPath::Gitlink(id.to_string()),
                _ => AtPath::File,
            };
            of_tree.entry(tree).or_default().insert(path, there);
        }
        let nothing = HashMap::new();
        let of_commit = trees.iter().map(|tree| {
            let entries = of_tree.get(tree).unwrap_or(&nothing);
            let at = |path: &String| {
                let above = path.match_indices('/').map(|(at, _)| &path[..at]);
                let file_above = |above: &str| entries.get(above) == Some(&AtPath::File);
                if above.into_iter().any(file_above) {
                    return AtPath::File;
                }
                entries.get(path.as_str()).cloned().unwrap_or(AtPath::Other)
            };
            self.paths.iter().map(at).collect::<Vec<_>>().into()
        });
        Some(of_commit.collect())
    }

    /// The commit `name` is, in full.
    fn id(&self, name: &str) -> Option<String> {
        if crate::git::inproc_cache::is_object_id(name) {
            return Some(name.to_string());
        }
        if name.is_empty() || name.starts_with('-') {
            return None;
        }
        crate::ops::resolve_commit(&self.root, name).ok()
    }

    fn parents(&self, commit: &str) -> Option<Vec<String>> {
        if crate::git::inproc::enabled()
            && let Ok(parents) = inproc_state::parents_of(&self.root, commit)
        {
            return Some(parents);
        }
        let parents = git_exec(&self.root, &["rev-list", "--parents", "-n", "1", commit]).ok()?;
        Some(
            parents
                .split_whitespace()
                .skip(1)
                .map(str::to_string)
                .collect(),
        )
    }

    /// The commits git replays of those `tip` has and `hidden` do not, oldest first, with their
    /// parents.
    fn commits_between(&self, tip: &str, hidden: &[&str]) -> Option<Vec<(String, Vec<String>)>> {
        if crate::git::inproc::enabled()
            && let Ok(commits) = inproc_state::commits_between(&self.root, tip, hidden)
        {
            return Some(commits);
        }
        let mut args = vec!["rev-list", "--reverse", "--parents", tip];
        if !hidden.is_empty() {
            args.push("--not");
            args.extend(hidden);
        }
        let listed = git_exec(&self.root, &args).ok()?;
        let commit = |line: &str| {
            let mut ids = line.split_whitespace().map(str::to_string);
            Some((ids.next()?, ids.collect()))
        };
        listed.lines().map(commit).collect()
    }

    /// `names`, picked or, with `revert`, undone in that order; `mainline`: the parent of a merge
    /// it is compared with.
    fn steps(&self, names: &[&str], mainline: Option<usize>, revert: bool) -> Option<Vec<Todo>> {
        let mut steps = Vec::with_capacity(names.len());
        for name in names {
            let id = self.id(name)?;
            let parents = self.parents(&id)?;
            let parent = match (parents.len(), mainline) {
                (0 | 1, _) => parents.first(),
                (_, Some(mainline)) => Some(parents.get(mainline.checked_sub(1)?)?),
                // git stops at it, those before applied.
                (_, None) => break,
            };
            let mut step = step(&id, parent);
            if revert {
                // Undoing the first commit leaves nothing: no file comes.
                let Some(parent) = step.from.replace(step.to) else {
                    continue;
                };
                step.to = parent;
            }
            steps.push(Todo::Apply(step));
        }
        Some(steps)
    }

    /// The lines of a rebase's list. One that cannot be read is passed over.
    fn todo(&self, list: &str) -> Vec<Todo> {
        let mut todo = Vec::new();
        for line in list.lines().filter(|line| !line.starts_with('#')) {
            let mut words = line.split_whitespace();
            let (Some(command), Some(first)) = (words.next(), words.next()) else {
                continue;
            };
            let after_option = || words.clone().next().unwrap_or_default();
            let commit = match command {
                "pick" | "p" | "reword" | "r" | "edit" | "e" | "squash" | "s" => first,
                "fixup" | "f" if first.starts_with('-') => after_option(),
                "fixup" | "f" => first,
                "merge" | "m" if first.eq_ignore_ascii_case("-c") => after_option(),
                "reset" | "t" => {
                    todo.push(Todo::Reset(first.to_string()));
                    continue;
                }
                "label" | "l" => {
                    todo.push(Todo::Label(first.to_string()));
                    continue;
                }
                _ => continue,
            };
            let mainline = command.starts_with('m').then_some(1);
            todo.extend(self.steps(&[commit], mainline, false).unwrap_or_default());
        }
        todo
    }
}

/// The commit `git bisect` tests of those `git rev-list --bisect-all` listed, with some `skipped`:
/// the nearest to the middle, but with that one among them, one some way down the others, at a
/// place that depends on how many they are (`bisect.c`, `managed_skipped` and `skip_away`).
fn near_the_middle<'a>(listed: &'a str, skipped: &[String], bad: &str) -> Option<&'a str> {
    let mut commits: Vec<(u32, &str)> = listed
        .lines()
        .filter_map(|line| {
            let (id, rest) = line.split_once(' ')?;
            let distance = rest.split_once("dist=")?.1;
            let digits = distance.find(|c: char| !c.is_ascii_digit())?;
            Some((distance[..digits].parse().ok()?, id))
        })
        .collect();
    commits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    let is_skipped = |commit: &str| skipped.iter().any(|skipped| skipped == commit);
    let first = commits.first()?.1;
    if !is_skipped(first) {
        return Some(first);
    }
    let left: Vec<&str> = commits
        .iter()
        .map(|(_, id)| *id)
        .filter(|commit| !is_skipped(commit))
        .collect();
    const MODULO: u32 = 32_768;
    let count = u32::try_from(left.len()).ok()?;
    let number = count.wrapping_mul(1_103_515_245).wrapping_add(12_345) / 65_536 % MODULO;
    // Its own square root, by halves.
    let root = |value: u32| {
        let mut x = value as f32;
        if value == 0 {
            return 0;
        }
        loop {
            let y = (x + value as f32 / x) / 2.0;
            let apart = (y - x).abs();
            x = y;
            if apart < 0.5 {
                break;
            }
        }
        x as u32
    };
    let at = (count.wrapping_mul(number) / MODULO) * root(number) / root(MODULO);
    let at = at as usize;
    match left.get(at) {
        Some(commit) if *commit != bad => Some(*commit),
        Some(_) if at > 0 => Some(left[at - 1]),
        _ => left.first().copied(),
    }
}

/// Whether a mailbox starts a mail at `line`: `From <who> <date>`, as `git mailsplit` tells one
/// (a time, and a year after it).
fn starts_a_mail(line: &str) -> bool {
    let Some((before, seconds)) = line
        .strip_prefix("From ")
        .and_then(|rest| rest.rsplit_once(':'))
    else {
        return false;
    };
    let minutes: Vec<char> = before.chars().rev().take(2).collect();
    let mut rest = seconds.split_whitespace();
    let is_two = |digits: &str| digits.len() == 2 && digits.bytes().all(|b| b.is_ascii_digit());
    minutes.len() == 2
        && minutes.iter().all(char::is_ascii_digit)
        && rest.next().is_some_and(is_two)
        && rest
            .next()
            .and_then(|year| year.parse::<u32>().ok())
            .is_some_and(|year| year > 90)
}

/// A file a patch changes, and what it was and is: `diff --git` and the lines after it.
#[derive(Default)]
struct PatchedFile {
    path: String,
    renamed_from: Option<String>,
    gitlink_before: Option<String>,
    gitlink_after: Option<String>,
    file_before: bool,
    file_after: bool,
    /// Of `index <a>..<b> 160000`, or the modes: its lines name commits.
    is_gitlink: bool,
}

impl PatchedFile {
    /// `names`: `a/<path> b/<path>`, each quoted when it has other characters. git takes the first
    /// folder off, whatever it is called. The two are the same but for a rename, which other lines
    /// name.
    fn named(names: &str) -> Self {
        let names = names.trim_end();
        let inside = |name: &str| {
            let name = crate::ops::c_unquoted(name);
            match name.split_once('/') {
                Some((_, path)) => path.to_string(),
                None => name,
            }
        };
        let halves = names
            .match_indices(' ')
            .map(|(at, _)| (inside(&names[..at]), inside(&names[at + 1..])));
        let path = halves.into_iter().find(|(old, new)| old == new);
        Self {
            path: path.map_or_else(String::new, |(path, _)| path),
            file_before: true,
            file_after: true,
            ..Self::default()
        }
    }

    fn read(&mut self, line: &str) {
        let gitlink = |mode: &str| mode.trim_end() == "160000";
        let name = |name: &str| crate::ops::c_unquoted(name.trim_end_matches('\r'));
        if let Some(mode) = line.strip_prefix("new file mode ") {
            (self.file_before, self.file_after) = (false, !gitlink(mode));
            self.is_gitlink = gitlink(mode);
        } else if let Some(mode) = line.strip_prefix("deleted file mode ") {
            (self.file_before, self.file_after) = (!gitlink(mode), false);
            self.is_gitlink = gitlink(mode);
        } else if let Some(from) = line.strip_prefix("rename from ") {
            self.renamed_from = Some(name(from));
            self.file_before = false;
        } else if let Some(to) = line
            .strip_prefix("rename to ")
            .or_else(|| line.strip_prefix("copy to "))
        {
            self.path = name(to);
            self.file_before = false;
        } else if line.starts_with("index ") && gitlink(line.rsplit(' ').next().unwrap_or("")) {
            (self.file_before, self.file_after) = (false, false);
            self.is_gitlink = true;
        } else if self.is_gitlink {
            let id = |line: &str| line.trim_end().trim_end_matches("-dirty").to_string();
            if let Some(commit) = line.strip_prefix("-Subproject commit ") {
                self.gitlink_before = Some(id(commit));
            } else if let Some(commit) = line.strip_prefix("+Subproject commit ") {
                self.gitlink_after = Some(id(commit));
            }
        }
    }
}

fn step(id: &str, parent: Option<&String>) -> Step {
    Step {
        from: parent.cloned(),
        to: id.to_string(),
        commit: id.to_string(),
    }
}

/// The arguments that are names, `with_a_value` being the options whose next one is not.
fn names<'a>(given: &[&'a str], with_a_value: &[&str]) -> Vec<&'a str> {
    let mut names = Vec::new();
    let mut given = given.iter();
    while let Some(&arg) = given.next() {
        if arg == "--" {
            break;
        }
        if with_a_value.contains(&arg) {
            given.next();
        } else if !arg.starts_with('-') || arg == "-" {
            names.push(arg);
        }
    }
    names
}

/// A commit as a message names it.
fn shown(name: &str) -> &str {
    if crate::git::inproc_cache::is_object_id(name) {
        return &name[..7];
    }
    ["refs/heads/", "refs/remotes/", "refs/tags/"]
        .iter()
        .find_map(|start| name.strip_prefix(start))
        .unwrap_or(name)
}
