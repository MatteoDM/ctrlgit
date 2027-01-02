//! Submodules.

use super::working_tree_guard::{InPlace, SubmoduleUpdate, in_place};
use super::*;
use std::collections::HashMap;

/// After a checkout, moves the submodules the user initialised to the commits the new HEAD
/// records: `git submodule update` without `--init`, so a submodule left out on purpose (a large
/// optional one) is not cloned. Returns the commits it left on no branch in them, to say, as the two
/// below do.
pub fn update_submodules_after_checkout(root: &str, recursive: bool) -> AppResult<Option<String>> {
    super::working_tree_guard::update_submodules(
        root,
        super::working_tree_guard::SubmoduleUpdate {
            recursive,
            ..Default::default()
        },
    )
}

/// `git submodule update --init [--recursive] [-- <paths>]`, each path a `:(literal)` pathspec:
/// a submodule at `lib[1]` is not a pattern that also updates `lib1`.
pub fn update_submodules(
    root: &str,
    paths: Option<&[String]>,
    recursive: bool,
) -> AppResult<Option<String>> {
    super::working_tree_guard::update_submodules(
        root,
        super::working_tree_guard::SubmoduleUpdate {
            paths,
            init: true,
            recursive,
            ..Default::default()
        },
    )
}

/// Whether [`before_an_update`] saw all that the update does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    All,
    /// A submodule moves to a commit that is not here yet, and with `--recursive` the update goes
    /// on into what that commit has: to look at once it is checked out.
    NotInside,
}

/// Refuses, before git runs, a `git submodule update` as `how` says that would destroy something
/// of the user's; `to` is the commit it checks `how.paths` out at, when it is not the one the
/// index records, and `free` whether the user trusts the repository opened, which `root` is or is
/// in. Two things do:
///
/// - **A submodule checked out into a folder holding files of the user's.** One not checked out
///   (no `.git` in its folder) whose clone is still in the Git directory (deinitialized, or left
///   by a checkout that went without it) is checked out there with git's `checkout -f`: a file of
///   the user's with the name of one of the recorded commit's is written over, with no word and
///   nothing in the bin (code review 2026-12-01b, C2). Without a clone git refuses such a folder
///   itself, after the click. So any entry in the folder refuses the update, with or without a
///   clone (Matteo, 2026-12-01): the refusal names them, to move elsewhere first.
/// - **A submodule checked out that moves to a commit with a file where it has a repository**, a
///   submodule of its own or an embedded one: git's checkout in it deletes the folder, `.git` and
///   uncommitted work and all, and says only *checked out* (Git 2.35 to 2.56, with `--rebase`,
///   `--merge` and `--remote` too; review of the 0.34, I5). Refused in the words of a checkout
///   ([`super::working_tree_guard::refuse_repositories_a_move_deletes`]). With `submodule.recurse`
///   in the submodule's own settings, or the user's, git's checkout moves what is in it too: looked
///   at as well. The commit is fetched first when it is not here, or with `--remote`, as git does
///   it, only in a submodule that has such a repository; one that cannot be fetched refuses the
///   update too. What a command of the user's own (`submodule.<name>.update` `!…`) does is not
///   known; the submodules in it are looked at after it.
///
/// The submodules looked at are those git would update: with `init`, every gitlink (of `paths`,
/// when given): `git submodule init` sets `submodule.<name>.active=true` on each one it
/// initializes, an inactive one too (checked with git 2.56). Without `init`, only those git takes
/// for active as `is_submodule_active` does (`submodule.<name>.active`, else `submodule.active`,
/// else a `submodule.<name>.url`), as its update skips the others. With `recursive`, the same
/// inside each submodule checked out, at any depth up to
/// [`crate::git::parse::NESTED_SUBMODULE_DEPTH`], with the gitlinks of the commit git checks it
/// out at first. A read of the index (in process) per repository, of `.gitmodules` and the
/// configuration, a look at each submodule's folder and its `HEAD`; for one git moves to another
/// commit, its index and the trees of that commit. All in process: git runs in a submodule only to
/// fetch, for `rebase` and `merge`, or where the in-process reads give up, and never in one that
/// runs commands of its own the user does not trust.
pub(crate) fn before_an_update(
    root: &str,
    how: SubmoduleUpdate<'_>,
    to: Option<&str>,
    free: bool,
) -> AppResult<Seen> {
    // Before any git of this look runs in a submodule.
    crate::trust_nested::before_commits(Path::new(root), &[], "The submodules were not updated")?;
    let mut look = Look::new(root, Mover::Update(how), free);
    look.level(root, "", how.paths, to, None, 0)?;
    if !look.files.is_empty() {
        return Err(files_refused(&look.files));
    }
    if let Some(why) = look.stopped_message() {
        return Err(AppError::Refused(format!("Nothing was updated: {why}")));
    }
    if !look.deleted.is_empty() {
        let message = look.deleted_message();
        return Err(AppError::Refused(format!("Nothing was updated: {message}")));
    }
    if let Some(why) = look.changes_message() {
        return Err(AppError::Refused(format!("Nothing was updated: {why}")));
    }
    Ok(look.seen)
}

/// Refuses a checkout or `reset --keep` of `target` in `root` with `submodule.recurse` on, where
/// git moves the submodules checked out too and deletes the repositories in them as
/// [`before_an_update`] says. Nothing is fetched: git moves none to a commit that is not here, but in
/// a partial clone, and such a one is [`Seen::NotInside`]. One read of the setting, in process; with it on, of the index,
/// and with submodules in it of `target`'s gitlinks, then what an update reads of those that move.
pub(crate) fn refuse_what_a_recursive_move_deletes(root: &str, target: &str) -> AppResult<Seen> {
    if !git_moves_submodules(root) {
        return Ok(Seen::All);
    }
    crate::trust_nested::before_commits(Path::new(root), &[target], "Nothing was changed")?;
    let free = crate::trust_nested::is_free(Path::new(root));
    let mut look = Look::new(root, Mover::Checkout, free);
    look.level(root, "", None, None, Some(target), 0)?;
    if let Some(why) = look.stopped_message() {
        return Err(AppError::Refused(format!("Nothing was changed: {why}")));
    }
    if !look.deleted.is_empty() {
        return Err(AppError::Refused(look.deleted_message()));
    }
    if let Some(why) = look.changes_message() {
        return Err(AppError::Refused(format!("Nothing was changed: {why}")));
    }
    Ok(look.seen)
}

/// Whether git moves the submodules of `root` too, with a checkout, a reset or a pull
/// (`submodule.recurse`). With the in-process reads off no git runs to ask where there is none.
pub(super) fn git_moves_submodules(root: &str) -> bool {
    (crate::git::inproc::enabled() || shows_submodules(Path::new(root)))
        && super::submodule_fetch::updates_submodules(root)
}

/// Whether something at `root` shows that it has submodules, or a repository embedded in it: a
/// file, a folder, or the index, which is read here whatever the in-process reads are set to.
pub(crate) fn shows_submodules(root: &Path) -> bool {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(root) else {
        return false;
    };
    let objects = crate::trust::Objects {
        sha1: true,
        partial: true,
    };
    root.join(".gitmodules").is_file()
        || dirs.git_dir.join("modules").is_dir()
        || crate::trust::index_gitlinks(root, &dirs, objects)
            .is_none_or(|gitlinks| !gitlinks.is_empty())
}

/// Whether a gitlink of the index at `sub` has a repository in its folder.
pub(crate) fn has_repositories(sub: &str) -> bool {
    !repositories_at_gitlinks(sub).is_empty()
}

/// The gitlinks of the index at `sub` with a repository in their folder. The index, in process,
/// and a look in each such folder.
fn repositories_at_gitlinks(sub: &str) -> Vec<String> {
    index_gitlinks_with_ids(sub)
        .into_iter()
        .map(|(path, _)| path)
        .filter(|path| super::working_tree_guard::holds_a_repository_in(sub, path))
        .collect()
}

fn files_refused(found: &[(String, Vec<String>)]) -> AppError {
    let submodules: Vec<String> = found.iter().map(|(path, _)| path.clone()).collect();
    let files: Vec<&String> = found.iter().flat_map(|(_, files)| files).collect();
    let (which, holds) = match submodules.as_slice() {
        [one] => (
            format!("submodule '{one}' is not checked out, and its folder holds"),
            "it",
        ),
        _ => {
            let names: Vec<&String> = submodules.iter().collect();
            (
                format!(
                    "submodules {} are not checked out, and their folders hold",
                    super::working_tree_guard::quoted_names(&names)
                ),
                "them",
            )
        }
    };
    AppError::Refused(format!(
        "Nothing was updated: {which} files of yours ({}), which git would write over where \
         the submodule has a file of the same name. Move {holds} elsewhere first, then try again \
         (Delete This Submodule… names them too).",
        super::working_tree_guard::quoted_names(&files)
    ))
}

/// What moves the submodules a [`Look`] looks at.
#[derive(Clone, Copy)]
enum Mover<'a> {
    Update(SubmoduleUpdate<'a>),
    /// `git checkout` or `git reset --keep`, with `submodule.recurse`.
    Checkout,
}

/// A submodule that git would move to `commit`, and the repositories in it that go (paths from
/// the top).
struct Deleted {
    submodule: String,
    commit: String,
    repositories: Vec<String>,
}

/// What git would destroy, found before it runs.
struct Look<'a> {
    by: Mover<'a>,
    top: PathBuf,
    /// The user trusts the repository, and git to go anywhere in it.
    free: bool,
    /// Each submodule not checked out, with what its folder holds (paths from the top).
    files: Vec<(String, Vec<String>)>,
    deleted: Vec<Deleted>,
    /// Each submodule git would move with an operation stopped in it, and that operation.
    stopped: Vec<(String, String)>,
    /// The uncommitted changes git writes over in the submodules a checkout moves or takes away
    /// (paths from the top).
    changes: Vec<String>,
    seen: Seen,
}

impl<'a> Look<'a> {
    fn new(root: &str, by: Mover<'a>, free: bool) -> Self {
        Self {
            by,
            top: PathBuf::from(root),
            free,
            files: Vec::new(),
            deleted: Vec::new(),
            stopped: Vec::new(),
            changes: Vec::new(),
            seen: Seen::All,
        }
    }

    /// Why nothing moves while a merge, a rebase or another operation is stopped in a submodule git
    /// would move: a merge would be forgotten, and a rebase go on from another commit, losing those
    /// it had replayed.
    fn stopped_message(&self) -> Option<String> {
        let (path, kind) = self.stopped.first()?;
        let more = match self.stopped.len() - 1 {
            0 => String::new(),
            n => format!(" (and in {n} more)"),
        };
        let operation = an_operation(kind).replacen('A', "a", 1);
        Some(format!(
            "{operation} is in progress in submodule '{path}'{more}. Open it and Continue or Abort \
             it first, then update."
        ))
    }

    /// Why nothing moves over the uncommitted changes in a submodule that a checkout moves.
    fn changes_message(&self) -> Option<String> {
        if self.changes.is_empty() {
            return None;
        }
        let names: std::collections::BTreeSet<&String> = self.changes.iter().collect();
        let names: Vec<&String> = names.into_iter().collect();
        let (is, it) = match names.len() {
            1 => ("is", "it"),
            _ => ("are", "them"),
        };
        Some(format!(
            "{} {is} changed, or not tracked, in a submodule that git moves too (submodule.recurse is \
             on), and git would write over {it}. Commit, stash or discard {it} in the submodule first, then try \
             again.",
            super::working_tree_guard::quoted_names(&names)
        ))
    }

    /// Takes note of the changes to tracked files in the submodule checked out at `sub`, shown as
    /// `shown`, and in those inside it: staged or not, and in a file marked *Assume Unchanged*. git
    /// (2.39 to 2.56) writes over most of them without a word where it moves the submodule, or one
    /// inside a submodule it takes away; and, as silently, over an untracked file where `to`, the commit it
    /// moves the submodule to, has one. The others stay, and an ignored one is written over as in every
    /// checkout. One `git status`, one `git ls-files -v` and one `git diff-tree` in each.
    fn note_changes(
        &mut self,
        sub: &str,
        shown: &str,
        to: Option<&str>,
        depth: usize,
    ) -> AppResult<()> {
        self.may_run_git_in(shown)?;
        let listed = git_exec(
            sub,
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=no",
                "--no-renames",
                "--ignore-submodules=all",
            ],
        )?;
        let mut changed: Vec<String> = listed
            .split('\0')
            .filter(|entry| {
                // Deleted from the disk alone: there is nothing to write over, and git puts it back. A file
                // where its folder was is the user's, and nothing else here sees it.
                let path = entry.strip_prefix(" D ");
                !path.is_some_and(|path| in_place(Path::new(sub), path) == InPlace::Gone)
            })
            .filter_map(|entry| entry.get(3..))
            .map(str::to_string)
            .collect();
        changed.extend(super::working_tree_guard::marked_with_changes_on_disk(sub)?);
        if let Some(to) = to
            && self.is_here(sub, shown, to)?
        {
            changed.extend(super::sparse::untracked_where_another_commit_writes(
                sub, to,
            )?);
        }
        changed.sort();
        changed.dedup();
        self.changes
            .extend(changed.into_iter().map(|file| format!("{shown}/{file}")));
        if depth < crate::git::parse::NESTED_SUBMODULE_DEPTH {
            for (path, _) in index_gitlinks_with_ids(sub) {
                let folder = Path::new(sub).join(&path);
                if folder.join(".git").exists() {
                    self.note_changes(
                        &folder.to_string_lossy(),
                        &format!("{shown}/{path}"),
                        None,
                        depth + 1,
                    )?;
                }
            }
        }
        Ok(())
    }

    /// The submodules of the repository at `root`, whose paths start with `prefix` from the top
    /// one, of `paths` or all; `to`: the commit of those of `paths`. `moved_to`, for a repository
    /// that is first checked out at another commit than its `HEAD`: that commit, whose gitlinks
    /// git then goes through.
    ///
    /// The submodules are the gitlinks git goes through: those of the index (git's `module_list`,
    /// whatever `.gitmodules` on disk says: git reads it from the index or `HEAD` when the file is
    /// gone), and those of `moved_to`. `.gitmodules` on disk only gives the names an update
    /// without `--init` needs; a gitlink it does not name counts as taken (counter-review of code
    /// review 2026-12-01b, C2: a nested submodule declared only by the commit git checks out
    /// first, or a `.gitmodules` deleted from the disk, let git write over a file).
    fn level(
        &mut self,
        root: &str,
        prefix: &str,
        paths: Option<&[String]>,
        to: Option<&str>,
        moved_to: Option<&str>,
        depth: usize,
    ) -> AppResult<()> {
        let indexed = index_gitlinks_with_ids(root);
        // Those the commit adds whose folder has a repository, left there by a checkout, a reset or a
        // merge that moved no submodule: git takes it for the submodule's, and empties it first.
        let left_there = match moved_to {
            Some(commit) if matches!(self.by, Mover::Checkout) => {
                self.may_run_git_in(prefix)?;
                left_where_added(root, commit, &indexed)
            }
            _ => Vec::new(),
        };
        if indexed.is_empty() && left_there.is_empty() && matches!(self.by, Mover::Checkout) {
            return Ok(());
        }
        let seen = std::mem::replace(&mut self.seen, Seen::All);
        let tree = match moved_to {
            Some(commit) => self.gitlinks_of(root, prefix, commit)?,
            None => Vec::new(),
        };
        let read = moved_to.is_some() && self.seen == Seen::All;
        if seen == Seen::NotInside {
            self.seen = seen;
        }
        // A gitlink staged here that the commit has as `HEAD` does stays staged: git moves no submodule for
        // it.
        let mut indexed = indexed;
        if matches!(self.by, Mover::Checkout) && read && depth == 0 {
            let another = |(path, id): &(String, String)| {
                tree.iter()
                    .find(|(other, _)| other == path)
                    .map(|(_, id)| id)
                    != Some(id)
            };
            if indexed.iter().any(another) {
                let head = tree_gitlinks(root, "HEAD").unwrap_or_default();
                indexed.retain(|link| {
                    !another(link)
                        || !tree
                            .iter()
                            .any(|kept| kept.0 == link.0 && head.contains(kept))
                });
            }
        }
        if matches!(self.by, Mover::Checkout) && read {
            // Those whose gitlink changes or goes.
            let stays: std::collections::HashSet<(&str, &str)> = tree
                .iter()
                .map(|(path, id)| (path.as_str(), id.as_str()))
                .collect();
            let taken = taken_by_git(root, false);
            for (path, id) in &indexed {
                let folder = Path::new(root).join(path);
                if !stays.contains(&(path.as_str(), id.as_str()))
                    && crate::git::parse::is_path_inside(path)
                    && taken(path)
                    && folder.join(".git").exists()
                {
                    let to = tree.iter().find(|(other, _)| other == path);
                    self.note_changes(
                        &folder.to_string_lossy(),
                        &format!("{prefix}{path}"),
                        to.map(|(_, id)| id.as_str()),
                        depth,
                    )?;
                }
            }
            for (path, id) in tree.iter().filter(|(path, _)| left_there.contains(path)) {
                self.note_changes(
                    &Path::new(root).join(path).to_string_lossy(),
                    &format!("{prefix}{path}"),
                    Some(id),
                    depth,
                )?;
            }
        }
        let links: Vec<(String, Option<String>)> = match (self.by, paths) {
            // It moves those whose gitlink changes, or comes where a repository is.
            (Mover::Checkout, _) => tree
                .into_iter()
                .filter(|(path, id)| {
                    left_there.contains(path)
                        || indexed.iter().any(|(p, old)| p == path && old != id)
                })
                .map(|(path, id)| (path, Some(id)))
                .collect(),
            (Mover::Update(_), Some(paths)) => paths
                .iter()
                .map(|path| {
                    let recorded = || indexed.iter().find(|(p, _)| p == path);
                    let id = to
                        .map(str::to_string)
                        .or_else(|| recorded().map(|(_, id)| id.clone()));
                    (path.clone(), id)
                })
                .collect(),
            (Mover::Update(_), None) => {
                let mut links: std::collections::BTreeMap<String, Option<String>> =
                    indexed.into_iter().map(|(p, id)| (p, Some(id))).collect();
                links.extend(tree.into_iter().map(|(path, id)| (path, Some(id))));
                links.into_iter().collect()
            }
        };
        if links.is_empty() {
            return Ok(());
        }
        let (init, remote, recursive) = match self.by {
            Mover::Update(how) => (how.init, how.remote, how.recursive),
            Mover::Checkout => (false, false, true),
        };
        let taken = taken_by_git(root, init);
        let mut strategies: Option<Strategies> = None;
        for (path, id) in &links {
            let is_taken = left_there.contains(path) || taken(path);
            if !crate::git::parse::is_path_inside(path) || !is_taken {
                continue;
            }
            let folder = Path::new(root).join(path);
            if !folder.join(".git").exists() {
                if matches!(self.by, Mover::Update(_)) {
                    let held = not_checked_out_contents(root, path);
                    if !held.is_empty() {
                        let held = held.into_iter().map(|entry| format!("{prefix}{entry}"));
                        self.files.push((format!("{prefix}{path}"), held.collect()));
                    }
                }
                continue;
            }
            let sub = folder.to_string_lossy().into_owned();
            let shown = format!("{prefix}{path}");
            let inside = format!("{shown}/");
            let deeper = depth < crate::git::parse::NESTED_SUBMODULE_DEPTH;
            let strategy = match self.by {
                Mover::Update(how) => strategies
                    .get_or_insert_with(|| Strategies::read(root, how))
                    .of(path),
                Mover::Checkout => Strategy::Checkout,
            };
            if strategy == Strategy::None {
                continue;
            }
            if strategy == Strategy::Command {
                // The user's own, which may take it anywhere; git then goes on into it.
                if recursive {
                    self.seen = Seen::NotInside;
                }
                continue;
            }
            let head = head_of(&sub);
            let mut moved = id.clone().filter(|id| head.as_ref() != Some(id));
            if (moved.is_some() || remote)
                && let Some(kind) = stopped_operation(&sub)
            {
                self.stopped.push((shown, kind));
                continue;
            }
            let there = if moved.is_some() || remote {
                repositories_at_gitlinks(&sub)
            } else {
                Vec::new()
            };
            if !there.is_empty() {
                moved = self.moves(root, path, &shown, strategy, head.as_deref(), moved)?;
                if let Some(commit) = &moved {
                    self.repositories_deleted(&sub, &shown, head.as_deref(), commit, &there)?;
                    if matches!(strategy, Strategy::Rebase | Strategy::Merge)
                        && !self
                            .deleted
                            .iter()
                            .any(|deleted| deleted.submodule == shown)
                    {
                        refuse_what_its_own_commits_delete(&sub, &shown, strategy, commit)?;
                    }
                    // git's checkout in it goes on into its submodules when its settings say so.
                    // A merge or a rebase of its does not.
                    let checkout = matches!(self.by, Mover::Update(_))
                        && strategy == Strategy::Checkout
                        && deeper;
                    if checkout && git_moves_submodules(&sub) {
                        let by = std::mem::replace(&mut self.by, Mover::Checkout);
                        let looked = self.level(&sub, &inside, None, None, Some(commit), depth + 1);
                        self.by = by;
                        looked?;
                    }
                }
            } else if remote && recursive {
                // Where it goes is known once git has fetched in it.
                self.seen = Seen::NotInside;
                moved = None;
            }
            if recursive && deeper {
                self.level(&sub, &inside, None, None, moved.as_deref(), depth + 1)?;
            }
        }
        Ok(())
    }

    /// The gitlinks of `commit` in the repository at `root`, whose paths start with `prefix`; none,
    /// and said not seen, when it is not here.
    fn gitlinks_of(
        &mut self,
        root: &str,
        prefix: &str,
        commit: &str,
    ) -> AppResult<Vec<(String, String)>> {
        // A checkout names a branch.
        let named = (!super::working_tree_guard::is_full_id(commit)).then(|| {
            let commit = format!("{commit}^{{commit}}");
            git_exec(
                root,
                &["rev-parse", "--verify", "-q", "--end-of-options", &commit],
            )
            .map(|id| id.trim().to_string())
        });
        let id = match named {
            Some(Ok(id)) => id,
            Some(Err(_)) => String::new(),
            None => commit.to_string(),
        };
        let here = !id.is_empty() && self.is_here(root, prefix, &id)?;
        let tree = if !here {
            None
        } else if let Some(Ok(tree)) = crate::git::inproc::enabled()
            .then(|| crate::git::inproc_state::commit_gitlinks(root, &id))
        {
            Some(tree)
        } else {
            self.may_run_git_in(prefix)?;
            tree_gitlinks(root, &id)
        };
        if tree.is_none() {
            self.seen = Seen::NotInside;
        }
        Ok(tree.unwrap_or_default())
    }

    /// Whether the repository at `root`, shown as `shown`, has `commit`: in process, which
    /// downloads nothing in a partial clone, else one git.
    fn is_here(&self, root: &str, shown: &str, commit: &str) -> AppResult<bool> {
        if crate::git::inproc::enabled()
            && let Ok(here) = crate::git::inproc_state::has_commit(root, commit)
        {
            return Ok(here);
        }
        self.may_run_git_in(shown)?;
        let commit = format!("{commit}^{{commit}}");
        let quiet = [("GIT_NO_LAZY_FETCH", "1")];
        Ok(crate::git::exec::git_exec_env(root, &["cat-file", "-e", &commit], &quiet).is_ok())
    }

    /// The commit git moves the submodule at `path` of `root`, shown as `shown`, to from `head`,
    /// when it moves it and the commit is here, fetched if need be; `recorded` is the one recorded,
    /// when it is another than `head`.
    fn moves(
        &mut self,
        root: &str,
        path: &str,
        shown: &str,
        strategy: Strategy,
        head: Option<&str>,
        recorded: Option<String>,
    ) -> AppResult<Option<String>> {
        let sub = Path::new(root).join(path);
        let sub = sub.to_string_lossy();
        let sub = sub.as_ref();
        let Mover::Update(how) = self.by else {
            let Some(commit) = recorded else {
                return Ok(None);
            };
            if self.is_here(sub, shown, &commit)? {
                return Ok(Some(commit));
            }
            // A partial clone downloads it when git asks for it.
            if is_partial_clone(sub) {
                self.may_run_git_in(shown)?;
                let object = format!("{commit}^{{commit}}");
                if git_exec(sub, &["cat-file", "-e", &object]).is_ok() {
                    return Ok(Some(commit));
                }
            }
            self.seen = Seen::NotInside;
            return Ok(None);
        };
        let failed = |error: AppError| {
            AppError::Refused(format!(
                "Nothing was updated: submodule '{shown}' has Git repositories in it, which its new \
                 commit may delete, and that commit could not be fetched to look at first: {}",
                super::partial::git_message(&error).trim()
            ))
        };
        // In a repository the user trusts git's own fetch goes on into the submodules in it.
        let into = self
            .free
            .then(|| super::submodule_fetch::fetch_setting(sub));
        let fetch = |args: &[&str]| {
            let into = into.as_deref().map_or(vec![], |into| vec!["-c", into]);
            git_exec(sub, &[&into[..], &["fetch"], args].concat())
        };
        let commit = if how.remote {
            self.may_run_git_in(shown)?;
            fetch(&[]).map_err(failed)?;
            match remote_tip(root, sub, own_settings(root, "branch").remove(path)) {
                Some(tip) => tip,
                // git finds none either, and moves nothing.
                None => return Ok(None),
            }
        } else {
            let Some(commit) = recorded else {
                return Ok(None);
            };
            if !self.is_here(sub, shown, &commit)? {
                // As git: what the branches bring, whether that works or not, then the commit by
                // its id.
                self.may_run_git_in(shown)?;
                let _ = fetch(&[]);
                if !self.is_here(sub, shown, &commit)? {
                    fetch(&[&default_remote_of(sub), &commit]).map_err(failed)?;
                }
            }
            commit
        };
        if head == Some(commit.as_str()) {
            return Ok(None);
        }
        if matches!(strategy, Strategy::Rebase | Strategy::Merge)
            && let Some(head) = head
        {
            self.may_run_git_in(shown)?;
            if git_exec(sub, &["merge-base", "--is-ancestor", &commit, head]).is_ok() {
                return Ok(None);
            }
        }
        Ok(Some(commit))
    }

    /// Refuses to run git in the submodule at `shown`, a path from the top, when it runs commands
    /// of its own that the user does not trust, as [`super::submodule_fetch`] keeps out of one: a
    /// fetch, or a read that a partial clone downloads for.
    fn may_run_git_in(&self, shown: &str) -> AppResult<()> {
        let shown = shown.trim_end_matches('/');
        let runs = !shown.is_empty()
            && !self.free
            && !crate::trust_nested::is_free(&self.top.join(shown))
            && crate::trust_nested::commands_to_enter(&self.top, &[PathBuf::from(shown)])
                .iter()
                .any(|commands| !commands.is_empty());
        if !runs {
            return Ok(());
        }
        let nothing = match self.by {
            Mover::Update(_) => "The submodules were not updated",
            Mover::Checkout => "Nothing was changed",
        };
        Err(AppError::Refused(format!(
            "{nothing}: the {} (trust this repository first)",
            crate::trust_nested::said_of(&[shown])
        )))
    }

    /// Takes note of the repositories in the submodule checked out at `sub`, shown as `submodule`,
    /// that a move from `head` to `commit` deletes; `there`: those at its gitlinks.
    fn repositories_deleted(
        &mut self,
        sub: &str,
        submodule: &str,
        head: Option<&str>,
        commit: &str,
        there: &[String],
    ) -> AppResult<()> {
        let Some(head) = head else {
            return Ok(());
        };
        let found = match crate::git::inproc::enabled()
            .then(|| crate::git::inproc_state::gitlinks_replaced(sub, head, commit, there))
        {
            Some(Ok(found)) => found.into_iter().map(|path| format!("{path}/")).collect(),
            _ => {
                self.may_run_git_in(submodule)?;
                super::working_tree_guard::repositories_a_move_deletes(sub, head, commit)
                    .unwrap_or_default()
            }
        };
        let said = |deleted: &Deleted| deleted.submodule == submodule && deleted.commit == commit;
        if !found.is_empty() && !self.deleted.iter().any(said) {
            self.deleted.push(Deleted {
                submodule: submodule.to_string(),
                commit: commit.to_string(),
                repositories: found
                    .into_iter()
                    .map(|path: String| format!("{submodule}/{path}"))
                    .collect(),
            });
        }
        Ok(())
    }

    /// The refusal for what a move deletes, submodule by submodule.
    fn deleted_message(&self) -> String {
        let messages: Vec<String> = self
            .deleted
            .iter()
            .map(|deleted| {
                super::working_tree_guard::repositories_deleted(
                    &deleted.repositories,
                    &format!("'{}' at {}", deleted.submodule, short_hash(&deleted.commit)),
                    Some(&deleted.submodule),
                )
            })
            .collect();
        messages.join(" ")
    }
}

/// Refuses to rebase the submodule at `sub`, shown as `shown`, onto `commit` (or to merge it there) when
/// its own commits, made again, have a file where a repository is, though neither end does (CINQUEB-7
/// of the search for lost work).
fn refuse_what_its_own_commits_delete(
    sub: &str,
    shown: &str,
    strategy: Strategy,
    commit: &str,
) -> AppResult<()> {
    let how = match strategy {
        Strategy::Rebase => "rebase",
        _ => "merge",
    };
    crate::over_repositories::before(Path::new(sub), &[how, commit], 0, None, false).map_err(
        |refusal| {
            AppError::Refused(format!(
                "Nothing was updated: in submodule '{shown}', {refusal}"
            ))
        },
    )
}

/// Which submodules of the repository at `root` git takes without `--init`:
/// `submodule.<name>.active`, else `submodule.active`, else whether it is initialized; with `init`,
/// every one. A name, configuration or pathspec CtrlGit can't read or match counts as taken: a
/// refusal too many, never a file written over.
pub(super) fn taken_by_git(root: &str, init: bool) -> impl Fn(&str) -> bool {
    let declared = if init {
        Vec::new()
    } else {
        crate::git::parse::declared_names_and_paths(root)
    };
    taken_of(root, init, declared)
}

/// The submodules `commit` has and `indexed`, the gitlinks of the index at `root`, does not, whose folder
/// has a repository and which git takes ([`taken_by_git`], by the names of that commit's `.gitmodules`: one
/// it does not name is none to git). One read of that file, and a look in each such folder.
fn left_where_added(root: &str, commit: &str, indexed: &[(String, String)]) -> Vec<String> {
    let mut declared = crate::git::parse::declared_names_and_paths_at(root, commit);
    declared.retain(|(_, path)| {
        crate::git::parse::is_path_inside(path)
            && !indexed.iter().any(|(here, _)| here == path)
            && Path::new(root).join(path).join(".git").exists()
    });
    if declared.is_empty() {
        return Vec::new();
    }
    let paths: Vec<String> = declared.iter().map(|(_, path)| path.clone()).collect();
    let taken = taken_of(root, false, declared);
    paths.into_iter().filter(|path| taken(path)).collect()
}

/// [`taken_by_git`] for the submodules `declared`, `(name, path)`.
fn taken_of(
    root: &str,
    init: bool,
    declared: Vec<(String, String)>,
) -> impl Fn(&str) -> bool + use<> {
    let config = (!init && !declared.is_empty())
        .then(|| {
            let names: Vec<&str> = declared.iter().map(|(name, _)| name.as_str()).collect();
            crate::git::parse::submodule_config(root, &names, false, true)
        })
        .flatten();
    move |path: &str| -> bool {
        if init {
            return true;
        }
        let (Some(config), Some((name, _))) = (
            &config,
            declared.iter().find(|(_, declared)| declared == path),
        ) else {
            return true;
        };
        let own = config.active.get(name).map(String::as_str);
        if own.is_none() && config.active_specs.is_empty() {
            return config.urls.contains_key(name);
        }
        crate::git::submodule_url::is_active(own, &config.active_specs, path) != Some(false)
    }
}

/// How `git submodule update` updates a submodule.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Strategy {
    Checkout,
    Rebase,
    Merge,
    /// It is left where it is, and git does not go into it.
    None,
    /// `!…`: a command of the user's own; git then goes on into it.
    Command,
}

/// The [`Strategy`] of each submodule of a repository: `submodule.<name>.update`, unless an option
/// says it.
pub(super) struct Strategies {
    of_all: Option<Strategy>,
    set: HashMap<String, String>,
}

impl Strategies {
    pub(super) fn read(root: &str, how: SubmoduleUpdate<'_>) -> Self {
        let of_all = match how {
            SubmoduleUpdate { rebase: true, .. } => Some(Strategy::Rebase),
            SubmoduleUpdate { checkout: true, .. } => Some(Strategy::Checkout),
            _ => None,
        };
        let set = match of_all {
            Some(_) => HashMap::new(),
            None => own_settings(root, "update"),
        };
        Self { of_all, set }
    }

    pub(super) fn of(&self, path: &str) -> Strategy {
        self.of_all
            .unwrap_or_else(|| match self.set.get(path).map(String::as_str) {
                Some("none") => Strategy::None,
                Some("rebase") => Strategy::Rebase,
                Some("merge") => Strategy::Merge,
                Some(command) if command.starts_with('!') => Strategy::Command,
                _ => Strategy::Checkout,
            })
    }
}

/// `submodule.<name>.<what>` of the submodules `.gitmodules` declares in the repository at `root`,
/// by path: its configuration's, else that of its `.gitmodules`, as git's update reads it.
fn own_settings(root: &str, what: &str) -> HashMap<String, String> {
    let Some(listing) = crate::git::parse::gitmodules_listing(root, false) else {
        return HashMap::new();
    };
    let declared = crate::git::parse::names_and_paths(&listing);
    if declared.is_empty() {
        return HashMap::new();
    }
    let keys: Vec<String> = declared
        .iter()
        .map(|(name, _)| format!("submodule.{name}.{what}"))
        .collect();
    let mut values: HashMap<&str, String> = crate::git::parse::config_z_entries(&listing)
        .map(|(key, value)| (key, value.to_string()))
        .collect();
    let own = crate::git::inproc::enabled()
        .then(|| crate::git::inproc::config_strings_of(root, &keys).ok())
        .flatten();
    let listed;
    match own {
        Some(own) => {
            for (key, value) in keys.iter().zip(own) {
                if let Some(value) = value {
                    values.insert(key, value);
                }
            }
        }
        None => {
            let pattern = format!(r"^submodule\..*\.{what}$");
            listed =
                git_exec(root, &["config", "-z", "--get-regexp", &pattern]).unwrap_or_default();
            for (key, value) in crate::git::parse::config_z_entries(&listed) {
                values.insert(key, value.to_string());
            }
        }
    }
    declared
        .iter()
        .zip(&keys)
        .filter_map(|((_, path), key)| Some((path.clone(), values.get(key.as_str())?.clone())))
        .collect()
}

/// The commit `git submodule update --remote` takes the submodule at `sub` to, once fetched: the
/// tip of `branch` on its default remote, the branch checked out in `root` for `.`, the remote's
/// `HEAD` without one.
fn remote_tip(root: &str, sub: &str, branch: Option<String>) -> Option<String> {
    let branch = match branch.as_deref() {
        Some(".") => crate::git::gitdir::read_head_branch(Path::new(root))?,
        Some(branch) => branch.to_string(),
        None => "HEAD".to_string(),
    };
    let tip = format!(
        "refs/remotes/{}/{branch}^{{commit}}",
        default_remote_of(sub)
    );
    git_exec(sub, &["rev-parse", "--verify", "-q", &tip])
        .ok()
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
}

/// The remote git fetches the submodule at `sub` from.
fn default_remote_of(sub: &str) -> String {
    crate::git::parse::submodule_config(sub, &[], false, true).map_or_else(
        || "origin".to_string(),
        |config| config.remotes.default_remote().0,
    )
}

/// Every gitlink of the index at `root` at stage 0, `(path, commit)`: in process, else one `git
/// ls-files -s`; empty when neither can read it.
pub(super) fn index_gitlinks_with_ids(root: &str) -> Vec<(String, String)> {
    if crate::git::inproc::enabled()
        && let Ok(links) = crate::git::inproc_state::index_gitlinks_with_ids(root)
    {
        return links;
    }
    git_exec(root, &["ls-files", "-s", "-z"])
        .map(|out| gitlinks_listed(&out, "0"))
        .unwrap_or_default()
}

/// Every gitlink of the index at `root`, those in conflict too, `(path, commit)`, once each: at our
/// side's commit when it has one.
pub(crate) fn index_gitlinks_in_conflict_too(root: &str) -> Vec<(String, String)> {
    let in_process = crate::git::inproc::enabled()
        .then(|| crate::git::inproc_state::index_gitlinks_at_every_stage(root).ok())
        .flatten();
    let links = in_process.unwrap_or_else(|| {
        let listed = git_exec(root, &["ls-files", "-s", "-z"]).unwrap_or_default();
        (0..=3)
            .flat_map(|stage: u32| {
                let of_stage = gitlinks_listed(&listed, &stage.to_string());
                of_stage
                    .into_iter()
                    .map(move |(path, id)| (path, id, stage))
            })
            .collect()
    });
    let mut by_path: std::collections::BTreeMap<String, (u32, String)> = Default::default();
    for (path, id, stage) in links {
        let ours_first = |stage: u32| if stage == 2 { 0 } else { stage + 1 };
        let kept = by_path.entry(path).or_insert_with(|| (stage, id.clone()));
        if ours_first(stage) < ours_first(kept.0) {
            *kept = (stage, id);
        }
    }
    by_path
        .into_iter()
        .map(|(path, (_, id))| (path, id))
        .collect()
}

/// The gitlinks of `commit`'s tree in the repository at `root`, `(path, commit)`: one `git
/// ls-tree -r`; `None` when the commit is not there yet (the update fetches it).
fn tree_gitlinks(root: &str, commit: &str) -> Option<Vec<(String, String)>> {
    git_exec(root, &["ls-tree", "-r", "-z", commit])
        .map(|out| gitlinks_listed(&out, "commit"))
        .ok()
}

/// The `160000` entries of `git ls-files -s -z` (`<mode> <id> <stage>\t<path>`, `second` the
/// stage wanted) or `git ls-tree -z` (`<mode> commit <id>\t<path>`, `second` = `commit`).
fn gitlinks_listed(out: &str, second: &str) -> Vec<(String, String)> {
    out.split('\0')
        .filter_map(|entry| {
            let (meta, path) = entry.split_once('\t')?;
            let mut fields = meta.split(' ');
            if fields.next()? != "160000" {
                return None;
            }
            let (a, b) = (fields.next()?, fields.next()?);
            let id = if second == "commit" {
                (a == "commit").then_some(b)?
            } else {
                (b == second).then_some(a)?
            };
            Some((path.to_string(), id.to_string()))
        })
        .collect()
}

/// The commit `HEAD` names in the repository at `root`, detached, as git leaves a submodule, or on
/// a branch with a file of its own: two or three small files, with no repository to open.
fn head_in_files(root: &str) -> Option<String> {
    let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root))?;
    let id = |path: &Path| -> Option<String> {
        crate::git::gitdir::read_small_text(path).map(|text| text.trim().to_string())
    };
    let head = id(&dirs.git_dir.join("HEAD"))?;
    let named = match head.strip_prefix("ref: ") {
        Some(branch) if branch.starts_with("refs/heads/") && !branch.contains("..") => {
            id(&dirs.common_dir.join(branch))?
        }
        _ => head,
    };
    super::working_tree_guard::is_full_id(&named).then_some(named)
}

/// The commit checked out in the repository at `root`, `None` on an unborn branch or when it
/// can't be read.
pub(crate) fn head_of(root: &str) -> Option<String> {
    if let Some(id) = head_in_files(root) {
        return Some(id);
    }
    if crate::git::inproc::enabled()
        && let Ok(head) = crate::git::inproc_state::head_commit(root)
    {
        return head;
    }
    git_exec(root, &["rev-parse", "--verify", "-q", "HEAD"])
        .ok()
        .map(|out| out.trim().to_string())
        .filter(|out| !out.is_empty())
}

/// `path` as a pathspec that names that one path: `lib[1]` or `*` match nothing else (code
/// review 2026-11-25, A2).
fn literal(path: &str) -> String {
    format!(":(literal){path}")
}

/// Adds a new submodule to the repository: `git submodule add [-b <branch>] -- <url> <path>`.
/// git refuses the `file` transport for submodules by default since 2.38.1 (CVE-2022-39253);
/// it is allowed here only when the URL the user typed is itself a local repository, never
/// for a remote one whose own content could point there.
///
/// A folder at `path` that is already a repository is added as it is (no clone), and from then
/// on every status of this repository looks inside it, running what its own settings run: one
/// that runs commands `trust` does not allow is refused before git runs, however its path was
/// given (typed by hand in *Add Submodule…* too, code review 2026-11-25, phase 1 and 8). At most
/// one `git config --list` there ([`NestedTrust::commands_of`]), none when known already.
pub fn add_submodule(
    root: &str,
    url: &str,
    path: &str,
    branch: Option<&str>,
    trust: &NestedTrust,
) -> AppResult<()> {
    if let Some(value) = branch {
        not_an_option(value, "branch")?;
    }
    // As git reads the path: `nosuch/../nested` is `nested`, which the file system would not
    // find through a folder that does not exist.
    let existing = if Path::new(path.trim()).is_absolute() {
        Path::new(path.trim()).to_path_buf()
    } else {
        Path::new(root).join(lexically_normal(path.trim()))
    };
    if std::fs::symlink_metadata(existing.join(".git")).is_ok() {
        let (_, commands) = trust.commands_of(&existing.to_string_lossy());
        if !commands.is_empty() {
            let sources: Vec<&str> = commands
                .iter()
                .map(|command| command.source.as_str())
                .take(3)
                .collect();
            let more = commands.len() - sources.len();
            let listed = if more > 0 {
                format!("{} and {more} more", sources.join(", "))
            } else {
                sources.join(", ")
            };
            return Err(AppError::Refused(format!(
                "Not added as a submodule: '{}' has settings of its own that run commands when \
                 git reads it ({listed}), and it is not trusted (open it and trust it first)",
                path.trim()
            )));
        }
    }
    let url = url.trim();
    let is_local = url.starts_with("file://")
        || url.starts_with('/')
        || url.starts_with("./")
        || url.starts_with("../")
        || url.starts_with('~')
        || (url.len() > 2
            && url.as_bytes()[1] == b':'
            && matches!(url.as_bytes()[2], b'\\' | b'/'));
    let mut args = if is_local {
        vec!["-c", "protocol.file.allow=always", "submodule", "add"]
    } else {
        vec!["submodule", "add"]
    };
    let b_str;
    if let Some(b) = branch.filter(|b| !b.trim().is_empty()) {
        args.push("-b");
        b_str = b.trim();
        args.push(b_str);
    }
    args.push("--");
    args.push(url);
    args.push(path);
    crate::trust_nested::staged_by_the_user(Path::new(root), &lexically_normal(path.trim()));
    git_exec(root, &args)?;
    Ok(())
}

/// `path` with its `.` and `..` resolved as text, as git normalizes a path it is given (a `..`
/// past the start is kept: git refuses such a path).
fn lexically_normal(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// Deinitializes a submodule: `git submodule deinit [-f] -- :(literal)<path>`.
/// git deletes the submodule's files, the ignored ones and those marked *Assume Unchanged* even
/// without `force` ([`super::working_tree_guard::deinit_submodule`]). With the bin on, what it
/// deletes that neither a commit nor its clone holds goes there first ([`bin_work_deinit_deletes`]:
/// code review 2026-12-01b, M2); without `force`, a submodule with uncommitted changes or
/// untracked files is refused before anything is moved, as git would refuse it. One not checked
/// out whose folder holds files: `force` deletes them, after they went to the bin when discards
/// go there (code review 2026-12-01, C4).
pub fn deinit_submodule(root: &str, path: &str, force: bool) -> AppResult<()> {
    let nothing_done = "The submodule was not deinitialized";
    let binned = if !Path::new(root).join(path).join(".git").exists() {
        if force {
            bin_not_checked_out(root, path, nothing_done)?
        } else {
            Vec::new()
        }
    } else {
        super::working_tree_guard::absorb_git_dirs(root, path)?;
        bin_work_deinit_deletes(root, path, force, nothing_done)?
    };
    super::working_tree_guard::deinit_submodule(root, path, force)
        .map_err(|error| after_binning(&binned, error))
}

/// Whether `git submodule deinit` without `--force` refuses the submodule at `path`, as git
/// decides it: for one checked out, git's own `git rm -qn` (its uncommitted work, but also a HEAD
/// other than the commit the index records, or a commit staged for it: counter-review of code
/// review 2026-12-01b, M2); for one not checked out, files in its folder. One git command. Not
/// asked of a submodule holding a `.git` folder, which `git rm -n` moves to the Git directory
/// even as a dry run: `false` then (the action moves it first, then asks).
pub fn deinit_needs_force(root: &str, path: &str) -> bool {
    let sub = Path::new(root).join(path);
    if !sub.join(".git").exists() {
        return !not_checked_out_contents(root, path).is_empty();
    }
    if sub.join(".git").is_dir() {
        return false;
    }
    git_exec(root, &["rm", "-q", "-n", "--", &literal(path)]).is_err()
}

/// Synchronizes submodules' remote URL configuration: `git submodule sync [--recursive] [-- <paths>]`.
pub fn sync_submodules(root: &str, paths: Option<&[String]>, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule".to_string(), "sync".to_string()];
    if recursive {
        args.push("--recursive".to_string());
    }
    if let Some(p) = paths {
        args.push("--".to_string());
        // Literal: a submodule at `lib[1]` is not a pattern that also syncs `lib1`.
        args.extend(p.iter().map(|path| format!(":(literal){path}")));
    }
    git_exec(root, &args)?;
    Ok(())
}

/// Checks the submodule at `path` out at the tip of the branch it tracks on its remote:
/// `git submodule update --init --remote [--recursive] -- :(literal)<path>`. The parent then
/// shows the submodule as changed, to commit when wanted.
pub fn update_submodule_from_remote(
    root: &str,
    path: &str,
    recursive: bool,
) -> AppResult<Option<String>> {
    not_an_option(path, "submodule path")?;
    super::working_tree_guard::update_submodules(
        root,
        super::working_tree_guard::SubmoduleUpdate {
            paths: Some(&[path.to_string()]),
            init: true,
            remote: true,
            recursive,
            ..Default::default()
        },
    )
}

/// Points the submodule `name` at `path` to another URL: `git config --file .gitmodules
/// submodule.<name>.url <url>`, then `git submodule sync -- <path>`, which writes it into the
/// parent's configuration and the submodule's own remote when it is checked out (what `git
/// submodule set-url` does). Not `set-url` itself: git before 2.43 takes the path for the name
/// there, and wrote a new section without a path for a submodule moved with `git mv` or added
/// with `--name` (review of 0.32, I8). The `.gitmodules` change is left to commit.
pub fn set_submodule_url(root: &str, path: &str, name: &str, url: &str) -> AppResult<()> {
    let url = url.trim();
    if url.is_empty() {
        return Err(AppError::General("The submodule URL can't be empty".into()));
    }
    git_exec(
        root,
        &[
            "config",
            "--file",
            ".gitmodules",
            &format!("submodule.{name}.url"),
            url,
        ],
    )?;
    sync_submodules(root, Some(&[path.to_string()]), false)
}

/// The branch `git submodule update --remote` follows for the submodule `name`: `git config
/// --file .gitmodules submodule.<name>.branch <branch>`, or with none `--unset` it (the remote's
/// HEAD; nothing to unset, exit 5, is no error), as `git submodule set-branch` does, which git
/// before 2.43 gives the path for the name ([`set_submodule_url`]).
pub fn set_submodule_branch(root: &str, name: &str, branch: Option<&str>) -> AppResult<()> {
    let key = format!("submodule.{name}.branch");
    match branch.map(str::trim).filter(|b| !b.is_empty()) {
        Some(branch) => {
            not_an_option(branch, "branch")?;
            git_exec(root, &["config", "--file", ".gitmodules", &key, branch])?;
        }
        None => {
            if let Err(e) = git_exec(root, &["config", "--file", ".gitmodules", "--unset", &key])
                && !e.to_string().ends_with("git config exited with status 5")
            {
                return Err(e);
            }
        }
    }
    Ok(())
}

/// Moves the submodule at `from` to `to`: `git mv -- <from> <to>`, which moves its folder,
/// updates `.gitmodules` and the submodule's link to its repository, and stages both. The
/// folders above `to` are made first, as git does not; when git refuses the move, the ones made
/// here go again, each only while empty (code review 2026-11-21, point 8).
pub fn move_submodule(root: &str, from: &str, to: &str) -> AppResult<()> {
    let to = to.trim().trim_end_matches(['/', '\\']);
    if to.is_empty() {
        return Err(AppError::Refused(
            "The submodule path can't be empty".into(),
        ));
    }
    if Path::new(to).is_absolute() || to.split(['/', '\\']).any(|part| part == "..") {
        return Err(AppError::Refused(
            "The submodule path must be inside the repository".into(),
        ));
    }
    if Path::new(root).join(to).exists() {
        // Said as it is, not as git's error ("Error: Error: …", code review 2026-11-26, B21).
        return Err(AppError::Refused(format!("'{to}' already exists")));
    }
    // The folders missing above `to`, the deepest first: those are the ones made here.
    let mut made: Vec<PathBuf> = Vec::new();
    let mut folder = Path::new(to).parent();
    while let Some(dir) = folder.filter(|dir| !dir.as_os_str().is_empty()) {
        let full = Path::new(root).join(dir);
        if std::fs::symlink_metadata(&full).is_ok() {
            break;
        }
        made.push(full);
        folder = dir.parent();
    }
    if let Some(deepest) = made.first()
        && let Err(error) = std::fs::create_dir_all(deepest)
    {
        remove_empty_folders(&made);
        return Err(error.into());
    }
    if let Err(error) = git_exec(root, &["mv", "--", from, to]) {
        remove_empty_folders(&made);
        return Err(error);
    }
    Ok(())
}

/// Removes each of `folders` (the deepest first) that is empty: one that holds anything stays,
/// and so do the ones above it.
fn remove_empty_folders(folders: &[PathBuf]) {
    for dir in folders {
        let _ = std::fs::remove_dir(dir);
    }
}

/// What discarding a submodule's changes ([`discard_submodule_changes`]) would throw away,
/// read before asking.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubmoduleDiscardPreview {
    /// Tracked files with uncommitted changes, staged or not.
    pub changed: Vec<String>,
    /// Untracked files, each one, whatever `status.showUntrackedFiles` hides (`git clean` and
    /// `git submodule deinit -f` delete them all the same): the discard deletes these and no
    /// other.
    pub untracked: Vec<String>,
    /// The submodule's HEAD now.
    pub head: Option<String>,
    /// The commit it goes back to: the one the parent's index records.
    pub target: Option<String>,
    /// The branch checked out in the submodule, which is left (HEAD is detached at the target).
    pub branch: Option<String>,
    /// Commits of HEAD that no branch, tag or remote branch has: after the discard only the
    /// reflog reaches them.
    pub unreachable_commits: usize,
    /// Why the discard can't run now, said before asking.
    pub refusal: Option<String>,
    /// The submodules nested in it (paths from its root, the deepest first) with uncommitted
    /// work of their own, which `changed` and `untracked` list under their paths: the discard
    /// throws it away too, as `git status` counts it as the submodule's ("modified content").
    pub nested: Vec<String>,
    /// The submodules nested in it that are at another commit than the one it records (paths
    /// from its root): the discard leaves them, as a discard of files leaves a submodule with
    /// work inside; opening the submodule and discarding there puts them back.
    pub nested_moved: Vec<String>,
    /// Repositories of their own inside it that are no submodule it records (paths from its
    /// root, without a trailing `/`), which the discard leaves where they are: an untracked one
    /// (`git clean -fd` keeps it: it is not among `untracked`), and one its index adds (among
    /// `changed`: the discard takes it out of the index, and its folder stays as an untracked
    /// repository). Code review 2026-11-25, phase 3.
    pub kept_repositories: Vec<String>,
    /// The untracked files (among `untracked`, the submodule's own) where the commit it goes
    /// back to has files: git's checkout refuses to overwrite them, so the HEAD goes back only
    /// with them deleted (code review 2026-11-26, M9). Read only when the HEAD moves.
    pub in_the_way: Vec<String>,
    /// Folders among its untracked files whose `.git` git does not open (a broken or half-copied
    /// clone), which `git clean` would delete with their history: the discard keeps them, and
    /// their files are not in `untracked` (paths from its root, ending in `/`; the restructuring's
    /// phase 2). Read with every untracked file only.
    pub broken: Vec<String>,
    /// Bare repositories among its untracked files, kept the same way.
    pub bare: Vec<String>,
    /// The user's ignored files (paths from its root, sorted) that going back to the recorded
    /// commit writes over or deletes, as git's checkout takes an ignored file for expendable: one
    /// where that commit has a file, or inside a folder where it has a file. No commit holds them:
    /// with the bin on they go there first, with it off they are lost; the confirmation names them
    /// either way (code review 2026-12-01, C3). Read only when the HEAD moves.
    pub ignored_written_over: Vec<String>,
    /// Folders (paths from its root, ending in `/`) holding a Git repository that going back to
    /// the recorded commit would delete or write into: a folder where that commit has a file,
    /// with a repository at any depth (git deletes it with its history when it is ignored, and
    /// refuses otherwise), or a repository of its own holding a file where that commit has one
    /// (written over when ignored). Read only when the HEAD moves; with any, the discard is
    /// refused before it touches anything ([`Self::going_back_refusal`]).
    pub repositories_in_the_way: Vec<String>,
    /// Whether the recorded commit (`target`) is not in the submodule's clone yet (a pull
    /// recorded a commit not fetched there): `git submodule update` would fetch it and write its
    /// files over what could not be read before, so the discard waits for a fetch (Matteo,
    /// 2026-12-02). Read only when the HEAD moves.
    pub target_missing: bool,
}

impl SubmoduleDiscardPreview {
    /// Whether the submodule's HEAD moves.
    pub fn moves_head(&self) -> bool {
        self.target.is_some() && self.head != self.target
    }

    /// Whether there is anything to discard.
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.untracked.is_empty() && !self.moves_head()
    }

    /// Why a discard that keeps the untracked files (`remove_untracked` off) can't run: the
    /// checkout of the recorded commit would overwrite some of them ([`Self::in_the_way`]).
    /// `None` when it can, or when they are deleted.
    pub fn untracked_in_the_way(&self, path: &str, remove_untracked: bool) -> Option<String> {
        if remove_untracked || !self.moves_head() || self.in_the_way.is_empty() {
            return None;
        }
        let to = self.target.as_deref().map(short_hash).unwrap_or("?");
        let names: Vec<String> = self
            .in_the_way
            .iter()
            .take(3)
            .map(|file| format!("'{file}'"))
            .collect();
        let more = self.in_the_way.len().saturating_sub(names.len());
        let listed = if more > 0 {
            format!("{} and {more} more", names.join(", "))
        } else {
            and_list(&names)
        };
        let (file, is, them) = if self.in_the_way.len() == 1 {
            ("file", "is", "it")
        } else {
            ("files", "are", "them")
        };
        Some(format!(
            "Untracked {file} {listed} of submodule '{path}' {is} where commit {to} has files, and \
             git's checkout does not overwrite untracked files: delete {them} with the discard, or \
             move {them} away first."
        ))
    }

    /// Why going back to the recorded commit can't be done without losing what no commit holds
    /// and the confirmation can't name or bin: the commit not fetched yet, or a repository in
    /// the way ([`Self::repositories_in_the_way`]). `None` when the HEAD stays, or when it can.
    /// Every discard that puts a submodule back follows it: *Discard Submodule Changes* refuses,
    /// a discard of files leaves the submodule where it is ([`why_a_submodule_stays`]).
    pub fn going_back_refusal(&self, path: &str) -> Option<String> {
        if !self.moves_head() {
            return None;
        }
        let to = self.target.as_deref().map(short_hash).unwrap_or("?");
        if self.target_missing {
            return Some(format!(
                "Commit {to}, the one this repository records for submodule '{path}', is not in \
                 it yet: going back to it would fetch it and write its files over what CtrlGit \
                 cannot read before. Open This Submodule and Fetch there, then discard again."
            ));
        }
        if self.repositories_in_the_way.is_empty() {
            return None;
        }
        let names: Vec<String> = self
            .repositories_in_the_way
            .iter()
            .map(|folder| format!("'{path}/{folder}'"))
            .collect();
        let (hold, it) = if names.len() == 1 {
            ("holds a Git repository", "it")
        } else {
            ("hold Git repositories", "them")
        };
        Some(format!(
            "{} {hold} where commit {to}, the one this repository records, has files: going \
             back to it would delete or write over {it} (git does so with an ignored folder), \
             and CtrlGit does not delete repositories. Move {it} out of the way, then discard \
             again.",
            and_list(&names)
        ))
    }

    /// Whether a discard by this preview, read when it runs, does what `shown` (the one its
    /// confirmation showed) said: the same HEAD going back to the same commit, the same branch
    /// left and commits left behind, the same changed files, the same nested submodules left at
    /// another commit, the same ignored files written over, and, when they are deleted, the same
    /// untracked files.
    fn discards_as(&self, shown: &Self, remove_untracked: bool) -> bool {
        let sorted = |files: &[String]| {
            let mut files = files.to_vec();
            files.sort_unstable();
            files
        };
        self.head == shown.head
            && self.target == shown.target
            && self.branch == shown.branch
            && self.unreachable_commits == shown.unreachable_commits
            && sorted(&self.changed) == sorted(&shown.changed)
            && sorted(&self.nested_moved) == sorted(&shown.nested_moved)
            && sorted(&self.ignored_written_over) == sorted(&shown.ignored_written_over)
            && (!remove_untracked || sorted(&self.untracked) == sorted(&shown.untracked))
    }
}

/// The commit the parent's index records for the submodule at `path` (`git ls-files -s`),
/// `None` when it is not a gitlink at stage 0 (missing or in conflict).
fn index_gitlink(root: &str, path: &str) -> AppResult<Option<String>> {
    let out = git_exec(
        root,
        &["ls-files", "-s", "-z", "--", &format!(":(literal){path}")],
    )?;
    Ok(out.split('\0').find_map(|entry| {
        let (meta, _) = entry.split_once('\t')?;
        let mut fields = meta.split_whitespace();
        (fields.next()? == "160000").then_some(())?;
        let hash = fields.next()?.to_string();
        (fields.next()? == "0").then_some(hash)
    }))
}

/// Reads what [`discard_submodule_changes`] would discard in the submodule at `path`.
pub fn submodule_discard_preview(root: &str, path: &str) -> AppResult<SubmoduleDiscardPreview> {
    discard_preview(root, path, true)
}

/// [`submodule_discard_preview`]; with `every_untracked` false the untracked files a
/// `status.showUntrackedFiles=no` hides are not looked for (a `git ls-files --others` of the whole
/// tree), for a reader that uses only the changed files and the commits.
fn discard_preview(
    root: &str,
    path: &str,
    every_untracked: bool,
) -> AppResult<SubmoduleDiscardPreview> {
    // A submodule's folder may hold a repository git cannot use (a broken `.git`), with a bare
    // repository's files in it or above it: git refuses those there.
    crate::git::exec::refusing_bare_repositories(|| {
        read_discard_preview(root, path, every_untracked)
    })
}

/// [`discard_preview`], read.
fn read_discard_preview(
    root: &str,
    path: &str,
    every_untracked: bool,
) -> AppResult<SubmoduleDiscardPreview> {
    let sub = Path::new(root).join(path);
    if !sub.join(".git").exists() {
        return Err(AppError::General(format!(
            "Submodule '{path}' is not checked out: there is nothing to discard"
        )));
    }
    let sub_root = sub.to_string_lossy().to_string();
    let mut preview = SubmoduleDiscardPreview {
        target: index_gitlink(root, path)?,
        ..Default::default()
    };
    if preview.target.is_none() {
        preview.refusal = Some(format!(
            "Submodule '{path}' is in conflict in this repository: resolve it here first"
        ));
    }
    if let Some(operation) = crate::git::gitdir::detect_operation(&sub) {
        preview.refusal = Some(format!(
            "A {operation} is in progress in submodule '{path}': open it to continue or abort it first"
        ));
    }
    match commit_checked_out(&sub_root, "Nothing was discarded") {
        Ok(head) => preview.head = head,
        // Taken for a submodule with no commit yet, every file of it went.
        Err(AppError::Refused(why)) => preview.refusal = Some(why),
        Err(error) => return Err(error),
    }
    preview.branch = crate::git::gitdir::read_head_branch(&sub);
    // Read as the list of changes is, from the files (in process when it can): what the
    // confirmation lists is what the discard throws away, whatever git's caches hold (review
    // 2026-11-20, section 4).
    collect_uncommitted(
        &sub,
        "",
        &mut preview,
        &mut Default::default(),
        0,
        every_untracked,
    )?;
    if preview.moves_head()
        && preview.branch.is_none()
        && let Some(head) = &preview.head
    {
        {
            let count = git_exec(
                &sub_root,
                &[
                    "rev-list",
                    "--count",
                    head,
                    "--not",
                    "--branches",
                    "--tags",
                    "--remotes",
                ],
            )
            .ok()
            .and_then(|out| out.trim().parse().ok())
            .unwrap_or(0);
            preview.unreachable_commits = count;
        }
    }
    if every_untracked {
        keep_repositories_git_would_delete(&sub, &mut preview)?;
    }
    if preview.moves_head() {
        read_going_back(&sub, &mut preview, every_untracked)?;
        if preview.refusal.is_none() {
            preview.refusal = preview.going_back_refusal(path);
        }
    }
    Ok(preview)
}

/// What going back from the submodule's HEAD to the recorded commit costs that no commit holds,
/// into `preview` (whose HEAD moves): whether that commit is there at all
/// ([`SubmoduleDiscardPreview::target_missing`]), the ignored files it writes over and the
/// repositories in its way, read for every discard that puts a submodule back (the roadmap's
/// four losses with no warning, 02/12/2026: one rule for *Discard Submodule Changes* and the
/// discards of files); with `every_untracked`, the untracked files in its way too. Read here, on
/// the confirmation's thread, whether the bin is on or off: the question names them either way.
/// One `git cat-file`, one `git diff` and, with files going back, one `git config` and one `git
/// ls-files` per command line; a `stat` per file the commit has there.
fn read_going_back(
    sub: &Path,
    preview: &mut SubmoduleDiscardPreview,
    every_untracked: bool,
) -> AppResult<()> {
    let Some(target) = preview.target.clone() else {
        return Ok(());
    };
    let sub_root = sub.to_string_lossy().to_string();
    preview.target_missing = git_exec(
        &sub_root,
        &["cat-file", "-e", &format!("{target}^{{commit}}")],
    )
    .is_err();
    if preview.target_missing {
        return Ok(());
    }
    if every_untracked {
        preview.in_the_way = untracked_in_the_way(&sub_root, preview);
    }
    if let Some(going_back) = written_by_going_back(sub, preview) {
        preview.ignored_written_over = ignored_written_over(sub, &going_back.written)?;
        preview.repositories_in_the_way = repositories_in_the_way(sub, &going_back.in_target);
    }
    Ok(())
}

/// The folders holding a Git repository that writing `files` (paths from the top of the
/// submodule at `sub`, files of the recorded commit) would delete or write into
/// ([`SubmoduleDiscardPreview::repositories_in_the_way`]), sorted: a folder at such a path with
/// a repository at any depth, the rule of the restore (`working_tree_guard::in_the_way` with
/// `holds_a_repository`); and a repository of the user's above what is on disk at such a path
/// or at a folder of it (a file or a link git writes over or deletes for its folder). A path
/// with nothing on disk costs nothing to write. One `lstat` per file and per folder above it
/// (each folder once), and a walk of a folder at a file's path.
fn repositories_in_the_way(sub: &Path, files: &[String]) -> Vec<String> {
    /// What is on disk at a path: nothing, a folder (and whether it is a repository), or
    /// anything else.
    #[derive(Clone, Copy)]
    enum OnDisk {
        Nothing,
        Folder { repository: bool },
        Other,
    }
    let look = |path: &str| match std::fs::symlink_metadata(sub.join(path)) {
        Err(_) => OnDisk::Nothing,
        Ok(meta) if meta.is_dir() => OnDisk::Folder {
            repository: super::working_tree_guard::is_a_repository(&sub.join(path)),
        },
        Ok(_) => OnDisk::Other,
    };
    let mut found = std::collections::BTreeSet::new();
    let mut seen: std::collections::HashMap<&str, OnDisk> = Default::default();
    'files: for file in files {
        // The outermost repository above the file, among the folders on disk.
        let mut repository: Option<&str> = None;
        for (at, _) in file.match_indices('/') {
            let folder = &file[..at];
            match *seen.entry(folder).or_insert_with(|| look(folder)) {
                // Nothing there: git makes the folders and writes a new file.
                OnDisk::Nothing => continue 'files,
                OnDisk::Folder { repository: true } if repository.is_none() => {
                    repository = Some(folder);
                }
                OnDisk::Folder { .. } => {}
                // A file or a link where git makes a folder: deleted for it.
                OnDisk::Other => {
                    if let Some(repository) = repository {
                        found.insert(format!("{repository}/"));
                    }
                    continue 'files;
                }
            }
        }
        match look(file) {
            OnDisk::Nothing => {}
            OnDisk::Folder { .. } => {
                if super::working_tree_guard::holds_a_repository_at(&sub.join(file)) {
                    found.insert(format!("{file}/"));
                } else if let Some(repository) = repository {
                    found.insert(format!("{repository}/"));
                }
            }
            OnDisk::Other => {
                if let Some(repository) = repository {
                    found.insert(format!("{repository}/"));
                }
            }
        }
    }
    found.into_iter().collect()
}

/// Takes out of `preview.untracked` the files of a broken or bare repository among them, which
/// the discard keeps out of its clean and of the bin as every discard does
/// ([`super::working_tree_guard::repositories_holding`]), and names those repositories in
/// `preview.broken` and `preview.bare`: the confirmation no longer lists files the discard keeps
/// (roadmap, restructuring step 1, *Resta*). A few looks at the disk per folder above the
/// untracked files, in the submodule and in each nested one.
fn keep_repositories_git_would_delete(
    sub: &Path,
    preview: &mut SubmoduleDiscardPreview,
) -> AppResult<()> {
    let mut found: Vec<(String, bool)> = Vec::new();
    for repo in preview.nested.iter().map(String::as_str).chain([""]) {
        let prefix = if repo.is_empty() {
            String::new()
        } else {
            format!("{repo}/")
        };
        let files: Vec<String> = preview
            .untracked
            .iter()
            .filter(|file| owner(&preview.nested, file) == repo)
            .map(|file| file.strip_prefix(&prefix).unwrap_or(file).to_string())
            .collect();
        if files.is_empty() {
            continue;
        }
        let repo_root = if repo.is_empty() {
            sub.to_path_buf()
        } else {
            sub.join(repo)
        };
        for kept in
            super::working_tree_guard::repositories_holding(&repo_root.to_string_lossy(), &files)?
        {
            found.push((format!("{prefix}{}", kept.path), kept.bare));
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    preview.untracked.retain(|file| {
        !found
            .iter()
            .any(|(kept, _)| file.starts_with(kept.as_str()))
    });
    for (path, bare) in found {
        if bare {
            preview.bare.push(path);
        } else {
            preview.broken.push(path);
        }
    }
    Ok(())
}

/// The repositories the discard of `preview` keeps that `git clean` would delete
/// ([`SubmoduleDiscardPreview::broken`], [`SubmoduleDiscardPreview::bare`]), with paths from the
/// top of the repository that holds the submodule at `path`.
fn kept_git_would_delete(
    path: &str,
    preview: &SubmoduleDiscardPreview,
) -> Vec<super::working_tree_guard::KeptRepository> {
    preview
        .broken
        .iter()
        .map(|kept| (kept, false))
        .chain(preview.bare.iter().map(|kept| (kept, true)))
        .map(|(kept, bare)| super::working_tree_guard::KeptRepository {
            path: format!("{path}/{kept}"),
            bare,
        })
        .collect()
}

/// What the confirmation of *Discard Submodule Changes* says of the repositories it keeps that
/// `git clean` would delete (a broken or bare one among its untracked files), `None` without any.
pub fn kept_git_would_delete_note(path: &str, preview: &SubmoduleDiscardPreview) -> Option<String> {
    let kept = kept_git_would_delete(path, preview);
    if kept.is_empty() {
        return None;
    }
    let names: Vec<String> = kept.iter().map(|kept| format!("'{}'", kept.path)).collect();
    let (is, it, its) = if kept.len() == 1 {
        ("is a broken or bare Git repository", "it", "its")
    } else {
        ("are broken or bare Git repositories", "them", "their")
    };
    Some(format!(
        "{} {is} among its untracked files, which git clean would delete with {its} history: \
         the discard keeps {it}, and lists none of {its} files.",
        and_list(&names),
    ))
}

/// The submodule's own untracked files (paths from its root, among `preview.untracked`) that
/// the checkout of `preview.target` from its HEAD would have to overwrite: a file the target adds
/// at that path, inside that folder, or above it (a file where the untracked one is in a
/// folder), compared without case where the submodule's `core.ignorecase` says the file system
/// ignores it, as git's checkout compares them there. Only the files the target adds count (one
/// `git diff --raw` between the two commits): a file HEAD has is tracked, never untracked, once
/// the changed files are discarded; a submodule the target adds is checked out by its own update,
/// which git lets an untracked folder be. Every file of the target when the submodule has no
/// commit yet. None when the target is not in the submodule yet (a pull recorded a commit not
/// fetched there: the discard waits for a fetch, [`SubmoduleDiscardPreview::target_missing`]),
/// nor when git can't tell: a discard is never refused for a read that failed (code review
/// 2026-11-26, M9 and its counter-review).
fn untracked_in_the_way(sub: &str, preview: &SubmoduleDiscardPreview) -> Vec<String> {
    let own: Vec<&String> = preview
        .untracked
        .iter()
        .filter(|file| owner(&preview.nested, file).is_empty())
        .collect();
    let Some(target) = preview.target.as_deref().filter(|_| !own.is_empty()) else {
        return Vec::new();
    };
    let commit = format!("{target}^{{commit}}");
    if git_exec(sub, &["cat-file", "-e", &commit]).is_err() {
        return Vec::new();
    }
    let listing = match preview.head.as_deref() {
        Some(head) => git_exec(
            sub,
            &[
                "diff",
                "--raw",
                "-z",
                "--no-renames",
                "--no-abbrev",
                "--diff-filter=A",
                "--ignore-submodules=none",
                head,
                target,
                "--",
            ],
        ),
        None => git_exec(sub, &["ls-tree", "-r", "-z", target]),
    };
    let listing = match listing {
        Ok(listing) => listing,
        Err(error) => {
            log::warn!("the files commit {target} adds in '{sub}' could not be read: {error}");
            return Vec::new();
        }
    };
    let ignore_case = git_exec(sub, &["config", "--type=bool", "--get", "core.ignorecase"])
        .is_ok_and(|value| value.trim() == "true");
    let key = |path: &str| {
        if ignore_case {
            path.to_lowercase()
        } else {
            path.to_string()
        }
    };
    // `:<mode> <mode> <hash> <hash> A\0<path>\0` from the diff, `<mode> <type> <hash>\t<path>\0`
    // from ls-tree: the paths of what is not a gitlink.
    let mut added: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut fields = listing.split('\0');
    while let Some(field) = fields.next() {
        if field.is_empty() {
            continue;
        }
        let (meta, path) = if field.starts_with(':') {
            (field, fields.next().unwrap_or_default())
        } else {
            match field.split_once('\t') {
                Some((meta, path)) => (meta, path),
                None => continue,
            }
        };
        let gitlink = if field.starts_with(':') {
            meta.split(' ').nth(1) == Some("160000")
        } else {
            meta.starts_with("160000")
        };
        if !gitlink && !path.is_empty() {
            added.insert(key(path));
        }
    }
    if added.is_empty() {
        return Vec::new();
    }
    // Each folder above an added file, to find an untracked file that is where a folder goes.
    let mut folders: std::collections::HashSet<String> = std::collections::HashSet::new();
    for path in &added {
        let mut rest = path.as_str();
        while let Some((folder, _)) = rest.rsplit_once('/') {
            if !folders.insert(folder.to_string()) {
                break;
            }
            rest = folder;
        }
    }
    own.into_iter()
        .filter(|file| {
            let file = key(file.trim_end_matches('/'));
            if added.contains(&file) || folders.contains(&file) {
                return true;
            }
            // Inside a folder where the target has a file.
            let mut rest = file.as_str();
            while let Some((folder, _)) = rest.rsplit_once('/') {
                if added.contains(folder) {
                    return true;
                }
                rest = folder;
            }
            false
        })
        .cloned()
        .collect()
}

fn short_hash(hash: &str) -> &str {
    &hash[..hash.len().min(7)]
}

/// Adds the uncommitted work of the repository at `repo` (a submodule, or one nested in it at
/// `prefix`, `depth` levels down) to `preview`: its changed and untracked files, read from the
/// files, then those of each checked-out submodule nested in it, whatever
/// `submodule.<name>.ignore` says (what the discard throws away is all of it). A nested one with
/// work is added to `preview.nested`, one at another commit to `preview.nested_moved`, and one
/// with an operation in progress refuses the discard. `seen` keeps each path once. With
/// `every_untracked` the untracked files a `status.showUntrackedFiles=no` hides are listed too.
fn collect_uncommitted(
    repo: &Path,
    prefix: &str,
    preview: &mut SubmoduleDiscardPreview,
    seen: &mut std::collections::HashSet<String>,
    depth: usize,
    every_untracked: bool,
) -> AppResult<()> {
    let repo_str = repo.to_string_lossy();
    // Only gitlinks of its index, inside it: a `.gitmodules` of a third party naming `../..`
    // never leads the discard into another repository.
    let nested =
        if depth < crate::git::parse::NESTED_SUBMODULE_DEPTH && repo.join(".gitmodules").exists() {
            crate::git::parse::declared_submodules(&repo_str, false).unwrap_or_default()
        } else {
            Vec::new()
        };
    let working = parse_status(&crate::repo::working_status(&repo_str)?);
    for file in working
        .staged
        .iter()
        .chain(&working.unstaged)
        .chain(&working.conflicts)
    {
        let path = format!("{prefix}{}", file.path);
        if !seen.insert(path.clone()) {
            continue;
        }
        // A repository of its own: git lists an untracked one as its folder (`vendor/`), and
        // one the index adds (`git add`, a gitlink) as a file; a discard leaves both folders.
        let own_repository = (file.status == "A" || file.path.ends_with('/'))
            && is_repository(&repo.join(file.path.trim_end_matches('/')));
        if own_repository {
            preview
                .kept_repositories
                .push(path.trim_end_matches('/').to_string());
            if file.status == "?" {
                continue;
            }
        }
        if file.status == "?" {
            preview.untracked.push(path);
        } else if file.status == "M" && nested.iter().any(|(nested, _)| *nested == file.path) {
            // Only `M` is at another commit: a nested submodule whose folder was deleted (`D`)
            // is put back by the discard's checkout, as any deleted file (code review
            // 2026-11-25, B16).
            preview.nested_moved.push(path);
        } else {
            preview.changed.push(path);
        }
    }
    // `status.showUntrackedFiles=no` hides them from the status, not from `git clean` nor from
    // `git submodule deinit -f`, which deletes the folder: listed all the same, one `git
    // ls-files` read only in that case (code review 2026-11-25, A3).
    if every_untracked && crate::repo::untracked_files_hidden(&repo_str) {
        let listed = git_exec(
            &*repo_str,
            &["ls-files", "-z", "--others", "--exclude-standard"],
        )?;
        for file in listed.split('\0').filter(|file| !file.is_empty()) {
            let path = format!("{prefix}{file}");
            if !seen.insert(path.clone()) {
                continue;
            }
            if file.ends_with('/') && is_repository(&repo.join(file.trim_end_matches('/'))) {
                preview
                    .kept_repositories
                    .push(path.trim_end_matches('/').to_string());
            } else {
                preview.untracked.push(path);
            }
        }
    }
    for (path, _) in nested {
        let nested_repo = repo.join(&path);
        if !nested_repo.join(".git").exists() {
            continue;
        }
        let nested_prefix = format!("{prefix}{path}/");
        let before = preview.changed.len() + preview.untracked.len();
        collect_uncommitted(
            &nested_repo,
            &nested_prefix,
            preview,
            seen,
            depth + 1,
            every_untracked,
        )?;
        if preview.changed.len() + preview.untracked.len() == before {
            continue;
        }
        let nested_path = format!("{prefix}{path}");
        if preview.refusal.is_none()
            && let Some(operation) = crate::git::gitdir::detect_operation(&nested_repo)
        {
            preview.refusal = Some(format!(
                "A {operation} is in progress in nested submodule '{nested_path}': open it to continue or abort it first"
            ));
        }
        preview.nested.push(nested_path);
    }
    Ok(())
}

/// What deleting a submodule loses with its folder ([`submodule_uncommitted`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubmoduleWorkLost {
    /// Its changed tracked files.
    pub changed: usize,
    /// Its untracked files, and the repositories of their own in it.
    pub untracked: usize,
    /// The changed and untracked ones by name, paths from the submodule's top, sorted: the
    /// dialogs name them, as *Discard Submodule Changes…* does (Windows verification of
    /// 2026-12-02: they only counted them).
    pub named: Vec<String>,
    /// Its ignored files and folders (a folder named once, ending in `/`), which no list shows: the files
    /// first, as a `.env` is the user's and a build's folder is not.
    pub ignored: Vec<String>,
    /// The repositories of their own in those folders, ending in `/`: with their history and what was
    /// sent nowhere (SUBMODULE-9 of the search for lost work).
    pub ignored_repositories: Vec<String>,
    /// Not all of those folders was looked at for repositories: they hold too much ([`MOST_LOOKED_AT`]), or
    /// one can't be listed.
    pub not_all_looked_at: bool,
    /// Its files marked *Assume Unchanged* or *Skip Worktree* with local changes, which no list
    /// shows either.
    pub assumed: Vec<String>,
    /// What the folders of the submodules nested in it that are not checked out hold (each
    /// entry, paths from its top), which `deinit` deletes with its folder (code review 2026-12-01b,
    /// M2): also of a gitlink `.gitmodules` does not declare.
    pub nested_not_checked_out: Vec<String>,
    /// Its untracked folders that can't be looked into: anything may be there.
    pub unread: Vec<String>,
    /// When it is not checked out: what its folder holds all the same (files the user put
    /// there, a build's output), which no list shows and the deletion takes with the folder
    /// ([`not_checked_out_contents`]; code review 2026-12-01, C4).
    pub not_checked_out: Vec<String>,
}

impl SubmoduleWorkLost {
    /// Whether anything at all is lost.
    pub fn any(&self) -> bool {
        self.changed + self.untracked > 0
            || !self.nested_not_checked_out.is_empty()
            || !self.unread.is_empty()
            || !self.ignored.is_empty()
            || !self.assumed.is_empty()
            || !self.not_checked_out.is_empty()
    }
}

/// Whether the repository at `root` has a submodule checked out: git then removes its worktree only with
/// `--force`.
pub(super) fn has_submodules_checked_out(root: &str) -> bool {
    (index_gitlinks_with_ids(root).iter())
        .any(|(path, _)| Path::new(root).join(path).join(".git").exists())
}

/// How many files and folders are looked at for the repositories in the ignored folders of a working
/// tree: a `node_modules` has 50 000, and a look costs a second or two on a slow disk.
const MOST_LOOKED_AT: usize = 100_000;

/// The repositories at or under `folders` (paths from `top`), each ending in `/`, and whether all was
/// looked at: what a `looked` of [`MOST_LOOKED_AT`] allows. No link is followed, nor a repository gone
/// into.
fn repositories_under(top: &Path, folders: &[String], looked: &mut usize) -> (Vec<String>, bool) {
    let mut found = Vec::new();
    let mut all = true;
    let mut pending: Vec<String> = folders
        .iter()
        .filter(|folder| folder.ends_with('/'))
        .cloned()
        .collect();
    while let Some(folder) = pending.pop() {
        if *looked >= MOST_LOOKED_AT || crate::git::exec::cancel_asked() {
            return (found, false);
        }
        let here = top.join(&folder);
        let Ok(entries) = std::fs::read_dir(&here) else {
            all = false;
            continue;
        };
        let mut inside = Vec::new();
        let mut repository = false;
        for entry in entries.flatten() {
            *looked += 1;
            let name = entry.file_name();
            repository |= name == ".git";
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                inside.push(format!("{folder}{}/", name.to_string_lossy()));
            }
        }
        if repository || is_git_directory(&here) {
            found.push(folder);
        } else {
            pending.extend(inside);
        }
    }
    found.sort();
    (found, all)
}

/// What the folder of the submodule at `path` holds when it is not checked out (no `.git` in
/// it), which git deletes with `git rm -f` and `git submodule deinit -f` though no list shows it
/// (`git status` does not look in the folder of a gitlink): each entry, paths from the top of
/// `root`, sorted, a folder ending in `/` (a link is not followed). The path itself when a file or
/// a link stands there. Empty when it is checked out, or when the folder is empty or missing. One
/// look at the folder; its folders are not walked (each goes whole).
fn not_checked_out_contents(root: &str, path: &str) -> Vec<String> {
    let sub = Path::new(root).join(path);
    if sub.join(".git").exists() {
        return Vec::new();
    }
    let Ok(meta) = std::fs::symlink_metadata(&sub) else {
        return Vec::new();
    };
    if !meta.is_dir() {
        return vec![path.to_string()];
    }
    let Ok(entries) = std::fs::read_dir(&sub) else {
        return vec![format!("{path}/")];
    };
    let mut found: Vec<String> = entries
        .flatten()
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            format!("{path}/{name}{}", if folder { "/" } else { "" })
        })
        .collect();
    found.sort();
    found
}

/// What the folders of the gitlinks of the index at `root` that are not checked out hold
/// ([`not_checked_out_contents`]), declared in `.gitmodules` or not: no list shows either.
fn in_gitlinks_not_checked_out(root: &str) -> impl Iterator<Item = String> {
    index_gitlinks_in_conflict_too(root)
        .into_iter()
        .filter(|(path, _)| crate::git::parse::is_path_inside(path))
        .flat_map(move |(path, _)| not_checked_out_contents(root, &path))
}

/// The submodules checked out in the repository at `repo`, which is `depth` levels down.
fn submodules_checked_out(repo: &Path, depth: usize) -> Vec<String> {
    if depth >= crate::git::parse::NESTED_SUBMODULE_DEPTH || !repo.join(".gitmodules").exists() {
        return Vec::new();
    }
    let declared = crate::git::parse::declared_submodules(&repo.to_string_lossy(), false);
    (declared.unwrap_or_default().into_iter())
        .map(|(path, _)| path)
        .filter(|path| repo.join(path).join(".git").exists())
        .collect()
}

/// Refuses, before anything is done, to hand the bin a name read with `\u{FFFD}` for bytes that
/// are not UTF-8: it names nothing on disk, so the bin would skip it and git delete it without a
/// copy. `files` are paths from `root`.
fn refuse_bin_names_not_utf8(root: &str, files: &[String], nothing_done: &str) -> AppResult<()> {
    let names = files.iter().map(|file| file.trim_end_matches('/'));
    let Some(file) = super::index::first_not_utf8(root, names)? else {
        return Ok(());
    };
    let bin = crate::trash::bin_name();
    Err(AppError::Refused(format!(
        "{nothing_done}: '{file}' has a name that is not valid UTF-8, which CtrlGit can't hand to \
         the {bin} before git deletes it. Rename it, or turn off Move discarded files to the \
         {bin} in Settings, then try again."
    )))
}

/// With the bin on, moves what the folder of the submodule at `path`, not checked out, holds
/// ([`not_checked_out_contents`]) to the bin, before `git rm -f` or `git submodule deinit -f`
/// deletes it (code review 2026-12-01, C4); with the bin off nothing is moved, and the
/// confirmation said it is lost. A refusal of the bin starts with `nothing_done`. What went to
/// the bin, as it was handed there (paths from `root`).
fn bin_not_checked_out(root: &str, path: &str, nothing_done: &str) -> AppResult<Vec<String>> {
    if !crate::trash::discards_go_to_trash() {
        return Ok(Vec::new());
    }
    let contents = not_checked_out_contents(root, path);
    refuse_bin_names_not_utf8(root, &contents, nothing_done)?;
    let handed: Vec<String> = contents
        .iter()
        .map(|entry| entry.trim_end_matches('/').to_string())
        .collect();
    let moved = super::working_tree_guard::move_to_bin(root, &handed, nothing_done)?;
    Ok(if moved { handed } else { Vec::new() })
}

/// What `git submodule deinit` of the submodule checked out at `path` deletes with its folder that
/// neither a commit nor its clone in the Git directory holds, paths from the top of `root`, sorted,
/// each as the bin is handed it (a folder whole, without its `/`, and nothing under it): its changed
/// tracked files and its untracked files (also those `status.showUntrackedFiles=no` hides, and a
/// repository of its own inside it, whole), its ignored files and folders, its files marked
/// *Assume Unchanged* or *Skip Worktree* with changes, in it and in the submodules nested in it
/// checked out, the repositories no status lists (a broken or bare one among its untracked files
/// whole, an embedded one whole, the `.git` of one in a folder it tracks: the 0.34 plan, phase
/// 1b), and what the folder of a nested one not checked out holds. Without `force`, `None` when git
/// refuses it then ([`deinit_needs_force`]: uncommitted changes, untracked files, another commit
/// checked out or staged). A few git commands
/// per repository checked out in it; read on a thread (the confirmation's, the action's).
pub(super) fn work_deinit_deletes(
    root: &str,
    path: &str,
    force: bool,
) -> AppResult<Option<Vec<String>>> {
    crate::git::exec::refusing_bare_repositories(|| {
        let sub = Path::new(root).join(path);
        let mut found = SubmoduleDiscardPreview::default();
        collect_uncommitted(&sub, "", &mut found, &mut Default::default(), 0, true)?;
        let mut work: Vec<String> = found
            .changed
            .into_iter()
            .chain(found.untracked)
            .chain(found.kept_repositories)
            .collect();
        if !force && (!work.is_empty() || deinit_needs_force(root, path)) {
            return Ok(None);
        }
        // Every repository checked out in it, for what no list shows.
        let mut pending = vec![(sub.clone(), String::new(), 0)];
        while let Some((repo, prefix, depth)) = pending.pop() {
            let repo_root = repo.to_string_lossy().into_owned();
            let ignored = git_exec(
                &repo_root,
                &[
                    "ls-files",
                    "-z",
                    "--others",
                    "--ignored",
                    "--exclude-standard",
                    "--directory",
                ],
            )?;
            work.extend(
                ignored
                    .split('\0')
                    .filter(|file| !file.is_empty())
                    .map(|file| format!("{prefix}{file}")),
            );
            work.extend(
                super::working_tree_guard::marked_with_changes_on_disk(&repo_root)?
                    .into_iter()
                    .map(|file| format!("{prefix}{file}")),
            );
            // A repository in a tracked folder goes as its `.git`: the tracked files are in the
            // clone's commits, and binning them would make `deinit` refuse a change.
            work.extend(
                super::working_tree_guard::kept_repositories(&repo_root, &[".".to_string()])?
                    .into_iter()
                    .map(|kept| format!("{prefix}{}", kept.path)),
            );
            work.extend(
                super::working_tree_guard::repositories_in_tracked_folders(&repo_root)?
                    .into_iter()
                    .map(|repository| format!("{prefix}{}", repository.to_bin())),
            );
            work.extend(
                in_gitlinks_not_checked_out(&repo_root).map(|entry| format!("{prefix}{entry}")),
            );
            for nested in submodules_checked_out(&repo, depth) {
                let prefix = format!("{prefix}{nested}/");
                pending.push((repo.join(nested), prefix, depth + 1));
            }
        }
        let mut work: Vec<String> = work
            .into_iter()
            .map(|file| format!("{path}/{}", file.trim_end_matches('/')))
            .collect();
        work.sort();
        work.dedup();
        // A folder going whole takes what is under it: named once.
        let all: std::collections::HashSet<String> = work.iter().cloned().collect();
        work.retain(|file| {
            !file
                .match_indices('/')
                .any(|(at, _)| all.contains(&file[..at]))
        });
        Ok(Some(work))
    })
}

/// With the bin on, moves what `git submodule deinit` of the submodule checked out at `path`
/// would delete for good ([`work_deinit_deletes`]) to the bin, before it runs (code review
/// 2026-12-01b, M2): what went, as handed. Without `force`, a submodule with uncommitted changes
/// or untracked files is refused first, as git would refuse it, with nothing moved. A refusal of
/// the bin starts with `nothing_done`.
fn bin_work_deinit_deletes(
    root: &str,
    path: &str,
    force: bool,
    nothing_done: &str,
) -> AppResult<Vec<String>> {
    if !crate::trash::discards_go_to_trash() {
        return Ok(Vec::new());
    }
    let Some(work) = work_deinit_deletes(root, path, force)? else {
        return Err(uncommitted_refusal(path));
    };
    refuse_bin_names_not_utf8(root, &work, nothing_done)?;
    let moved = super::working_tree_guard::move_to_bin(root, &work, nothing_done)?;
    Ok(if moved { work } else { Vec::new() })
}

/// Why `git submodule deinit` without `--force` refuses the submodule at `path`.
fn uncommitted_refusal(path: &str) -> AppError {
    AppError::Refused(format!(
        "Submodule '{path}' has uncommitted changes, untracked files or another commit than the \
         one recorded here, which git submodule deinit refuses to delete without --force."
    ))
}

/// An error of git after [`bin_not_checked_out`] moved `binned` to the bin: said with them, so
/// the user knows where the files went (the counter-review of code review 2026-12-01, phase 2).
fn after_binning(binned: &[String], error: AppError) -> AppError {
    if binned.is_empty() {
        return error;
    }
    let names: Vec<&String> = binned.iter().collect();
    AppError::PartlyDone(format!(
        "Moved {} to the {}, but then: {}",
        super::working_tree_guard::quoted_names(&names),
        crate::trash::bin_name(),
        git_message(&error).trim()
    ))
}

/// What deleting the submodule at `path` ([`delete_submodule`], `git submodule deinit -f`)
/// loses with its folder: its changed tracked files and its untracked files, counted from the
/// files as the list of changes reads them, whatever `submodule.<name>.ignore` says (the refresh
/// does not look inside a submodule set to `dirty` or `all`, and the deletion still deletes what
/// is there); and what no list shows, which `deinit -f` deletes too: its ignored files and its
/// files marked *Assume Unchanged* or *Skip Worktree* with changes (code review 2026-11-26, merge
/// of wave 1, U5),
/// in the submodule and in the submodules nested in it. For a submodule that is not checked out,
/// what its folder holds ([`SubmoduleWorkLost::not_checked_out`]). Read when the confirmation
/// opens, on a thread.
pub fn submodule_uncommitted(root: &str, path: &str) -> AppResult<SubmoduleWorkLost> {
    // Read in folders that may hold a repository git cannot use ([`discard_preview`]).
    crate::git::exec::refusing_bare_repositories(|| read_submodule_uncommitted(root, path))
}

/// [`submodule_uncommitted`], read.
fn read_submodule_uncommitted(root: &str, path: &str) -> AppResult<SubmoduleWorkLost> {
    let sub = Path::new(root).join(path);
    if !sub.join(".git").exists() {
        return Ok(SubmoduleWorkLost {
            not_checked_out: not_checked_out_contents(root, path),
            ..SubmoduleWorkLost::default()
        });
    }
    // The files of the submodules nested in it too: the deletion takes their folders with it.
    let mut found = SubmoduleDiscardPreview::default();
    collect_uncommitted(&sub, "", &mut found, &mut Default::default(), 0, true)?;
    // The deletion takes the repositories of their own inside it too, which a discard leaves:
    // an untracked one counts as untracked (one its index adds is among the changed already).
    let untracked_repositories = found
        .kept_repositories
        .iter()
        .filter(|repository| !found.changed.contains(repository))
        .count();
    // A repository of its own named as the folder it is, with its `/`.
    let mut named: Vec<String> = found
        .changed
        .iter()
        .chain(&found.untracked)
        .cloned()
        .chain(found.kept_repositories.iter().map(|repository| {
            if repository.ends_with('/') {
                repository.clone()
            } else {
                format!("{repository}/")
            }
        }))
        .collect();
    named.sort_unstable();
    named.dedup();
    let mut lost = SubmoduleWorkLost {
        changed: found.changed.len(),
        untracked: found.untracked.len() + untracked_repositories,
        named,
        ..Default::default()
    };
    // Every repository checked out in it, its nested submodules with nothing listed too: what
    // no list shows is in any of them.
    let mut pending = vec![(sub, String::new(), 0)];
    let mut unlisted_repositories = Vec::new();
    let mut looked = 0;
    while let Some((repo, prefix, depth)) = pending.pop() {
        let repo_root = repo.to_string_lossy().into_owned();
        let (ignored, assumed, unread) = super::working_tree_guard::deleted_unlisted(&repo_root)?;
        let (repositories, all) = repositories_under(&repo, &ignored, &mut looked);
        lost.not_all_looked_at |= !all;
        let here = |name: String| format!("{prefix}{name}");
        lost.ignored.extend(ignored.into_iter().map(here));
        lost.ignored_repositories
            .extend(repositories.into_iter().map(here));
        lost.assumed.extend(assumed.into_iter().map(here));
        lost.unread.extend(unread.into_iter().map(here));
        unlisted_repositories.extend(
            repositories_no_list_shows(&repo_root)?
                .into_iter()
                .map(|folder| format!("{prefix}{folder}")),
        );
        lost.nested_not_checked_out
            .extend(in_gitlinks_not_checked_out(&repo_root).map(here));
        for nested in submodules_checked_out(&repo, depth) {
            let prefix = format!("{prefix}{nested}/");
            pending.push((repo.join(nested), prefix, depth + 1));
        }
    }
    lost.ignored
        .sort_by(|a, b| (a.ends_with('/'), a).cmp(&(b.ends_with('/'), b)));
    // A repository git does not open goes whole, named as its folder: its files git lists (those
    // of a bare one) are named and counted with it, not one by one.
    if !unlisted_repositories.is_empty() {
        let inside = |file: &String| {
            unlisted_repositories
                .iter()
                .any(|folder| file.starts_with(folder.as_str()) && file != folder)
        };
        let files_inside = found.untracked.iter().filter(|file| inside(file)).count();
        lost.untracked = lost.untracked - files_inside + unlisted_repositories.len();
        // Only the untracked ones go into the folder's name: a changed tracked file in a
        // repository in a tracked folder is still counted and named as changed.
        let untracked: std::collections::HashSet<&String> = found.untracked.iter().collect();
        lost.named
            .retain(|file| !(inside(file) && untracked.contains(file)));
        lost.named.extend(unlisted_repositories);
        lost.named.sort_unstable();
        lost.named.dedup();
    }
    Ok(lost)
}

/// The folders of the repository at `repo_root` (a submodule, or one nested in it, checked out)
/// that `git submodule deinit` deletes with the submodule's folder although they are
/// repositories no status lists as one: a folder whose `.git` git does not open (a half-copied
/// clone: git skips the `.git` and lists nothing else of it) and a bare repository (listed file
/// by file), in its untracked folders, as the other discards find them to keep them
/// ([`super::working_tree_guard::kept_repositories`]); and any repository in a folder of its
/// tracked files or at a gitlink it does not declare, sound or broken, which no status lists
/// either ([`super::working_tree_guard::repositories_in_tracked_folders`]: the 0.34 plan, phase
/// 1b). Paths from `repo_root`, ending in `/`. Two `git ls-files`, a walk of the untracked folders
/// and a `stat` or two per tracked folder.
fn repositories_no_list_shows(repo_root: &str) -> AppResult<Vec<String>> {
    let mut found: Vec<String> =
        super::working_tree_guard::kept_repositories(repo_root, &[".".to_string()])?
            .into_iter()
            .map(|kept| kept.path)
            .collect();
    found.extend(
        super::working_tree_guard::repositories_in_tracked_folders(repo_root)?
            .into_iter()
            .map(|repository| repository.folder),
    );
    found.sort();
    found.dedup();
    Ok(found)
}

/// Puts the submodule at `path` back as the parent records it, doing what `shown`, the preview
/// its confirmation showed ([`submodule_discard_preview`]), said and nothing else: its
/// uncommitted changes discarded (to the bin when discards go there), the untracked files
/// `shown` lists deleted too when `remove_untracked` (those alone, never a `git clean` of the
/// whole tree: code review 2026-11-25, A4), and its HEAD checked out at the commit of the
/// parent's index (`git submodule update --checkout`, which detaches it). What the parent has
/// staged stays staged.
///
/// It reads the submodule again first, and when anything the confirmation said is no longer so
/// (a commit made in it meanwhile, a file changed since) nothing is done: the refusal says to
/// look again (code review 2026-11-25, M23). Refused too while the submodule is in conflict in
/// the parent or has an operation in progress, as the preview says.
pub fn discard_submodule_changes(
    root: &str,
    path: &str,
    shown: &SubmoduleDiscardPreview,
    remove_untracked: bool,
) -> AppResult<Discarded> {
    let preview = submodule_discard_preview(root, path)?;
    if let Some(refusal) = preview.refusal {
        return Err(AppError::Refused(refusal));
    }
    if !preview.discards_as(shown, remove_untracked) {
        return Err(AppError::Refused(format!(
            "Nothing was discarded: submodule '{path}' has changed since its confirmation was \
             read. Open Discard Submodule Changes again to see what it would discard now."
        )));
    }
    // Checked before a file is touched: the checkout at the end refuses to overwrite them, and
    // the discard would stop halfway (code review 2026-11-26, M9).
    if let Some(why) = preview.untracked_in_the_way(path, remove_untracked) {
        return Err(AppError::Refused(format!("Nothing was discarded. {why}")));
    }
    let sub = Path::new(root).join(path);
    let work = submodule_work(&sub, &preview, remove_untracked);
    // A name git can't be handed back stops the discard before anything is done, not halfway.
    for (repo_root, _, untracked) in &work {
        super::index::refuse_names_not_utf8(&repo_root.to_string_lossy(), untracked)?;
    }
    // The ignored files going back writes over, handed to the bin by name: one the bin can't be
    // handed would be written over without a copy.
    let bin_ignored = preview.moves_head() && crate::trash::discards_go_to_trash();
    if bin_ignored {
        refuse_bin_names_not_utf8(
            &sub.to_string_lossy(),
            &preview.ignored_written_over,
            "Nothing was discarded",
        )?;
    }
    // What is done is said when a step after it fails: the files are gone by then.
    let mut discarded_in: Vec<String> = Vec::new();
    // The bin's files of the repositories done are said to be there (code review 2026-11-26,
    // section 13, R3).
    let stopped = |discarded_in: &[String], binned: bool, error: AppError| match error {
        AppError::PartlyDone(message) if discarded_in.is_empty() => AppError::PartlyDone(message),
        error if discarded_in.is_empty() => error,
        error => AppError::PartlyDone(format!(
            "Discarded the changes of {}{}, but then: {}",
            and_list(discarded_in),
            super::working_tree_guard::in_the_bin(binned),
            git_message(&error).trim()
        )),
    };
    // What the guard kept out of each clean (a broken or bare repository among the untracked
    // files, paths from the parent's root), and whether the bin took anything (code review
    // 2026-11-26, merge of wave 1, U3). Only when the untracked files are deleted: otherwise the
    // discard never reaches them, and keeping them is no news (code review 2026-12-01, A2).
    let mut kept_out: Vec<super::working_tree_guard::KeptRepository> = if remove_untracked {
        kept_git_would_delete(path, &preview)
    } else {
        Vec::new()
    };
    // What stood in the way of a file and stayed, said; and what went to the bin first, named
    // (section 13, R1 and R2): paths from the parent's root.
    let mut in_the_way_notes: Vec<String> = Vec::new();
    let mut aside: Vec<String> = Vec::new();
    let mut binned = false;
    for (repo_root, restore, untracked) in work {
        let inside_parent = repo_root
            .strip_prefix(root)
            .map(|inside| inside.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| path.to_string());
        let shown = match repo_root.strip_prefix(&sub) {
            Ok(inside) if !inside.as_os_str().is_empty() => format!(
                "nested submodule '{path}/{}'",
                inside.to_string_lossy().replace('\\', "/")
            ),
            _ => format!("submodule '{path}'"),
        };
        let repo_root = repo_root.to_string_lossy();
        let pathspecs = super::index::untracked_pathspecs(&repo_root, &untracked)
            .map_err(|error| stopped(&discarded_in, binned, error))?;
        let discarded = super::index::discard_changes_in(&repo_root, restore, &pathspecs)
            .map_err(|error| stopped(&discarded_in, binned, error))?;
        binned |= discarded.binned();
        in_the_way_notes.extend(super::working_tree_guard::in_the_way_sentence(
            &discarded.outcome.blocked,
            &format!("{inside_parent}/"),
        ));
        aside.extend(
            discarded
                .outcome
                .aside
                .iter()
                .map(|path| format!("{inside_parent}/{path}")),
        );
        kept_out.extend(discarded.outcome.kept.into_iter().map(|kept| {
            super::working_tree_guard::KeptRepository {
                path: format!("{inside_parent}/{}", kept.path),
                ..kept
            }
        }));
        discarded_in.push(shown);
    }
    if bin_ignored {
        // Its checkout writes over the ignored files where the recorded commit has a file: in
        // the bin first, as the confirmation said (the invariant generator's class 2; code review
        // 2026-12-01, C3). The same files as it named: the read above compared them.
        let ignored = &preview.ignored_written_over;
        // Said true after the changes are discarded: those are, the HEAD is not.
        let nothing_done = if discarded_in.is_empty() {
            "Nothing was discarded".to_string()
        } else {
            format!(
                "the ignored files going back to {} writes over could not go to the {}, so its \
                 HEAD stayed where it is",
                preview.target.as_deref().map(short_hash).unwrap_or("?"),
                crate::trash::bin_name()
            )
        };
        if super::working_tree_guard::move_to_bin(&sub.to_string_lossy(), ignored, &nothing_done)
            .map_err(|error| stopped(&discarded_in, binned, error))?
        {
            binned = true;
            aside.extend(ignored.iter().map(|file| format!("{path}/{file}")));
        }
    }
    if preview.moves_head() {
        let target = preview.target.as_deref().map(short_hash).unwrap_or("?");
        super::working_tree_guard::put_submodules_back(root, &[literal(path)]).map_err(
            |error| match error {
                // git checked it out but left files: its message says what.
                AppError::PartlyDone(message) => AppError::PartlyDone(message),
                error if discarded_in.is_empty() && aside.is_empty() => error,
                // Only the ignored files it writes over went, to the bin: git then refused (a
                // repository of its own where the commit has a file, say).
                error if discarded_in.is_empty() => {
                    let names: Vec<&String> = aside.iter().collect();
                    AppError::PartlyDone(format!(
                        "Moved {}, which going back to {target} writes over, to the {}, but \
                         its HEAD could not go back to {target}, the commit recorded here: {}",
                        super::working_tree_guard::quoted_names(&names),
                        crate::trash::bin_name(),
                        git_message(&error).trim()
                    ))
                }
                error => AppError::PartlyDone(format!(
                    "Discarded the changes of {}{}, but its HEAD could not go back to {target}, \
                     the commit recorded here: {}",
                    and_list(&discarded_in),
                    super::working_tree_guard::in_the_bin_with(binned, &aside),
                    git_message(&error).trim()
                )),
            },
        )?;
    }
    // What it leaves, said: the nested submodules at another commit, and the repositories of
    // their own the discard was to touch (one its index added; an untracked one when untracked
    // files were deleted), still there.
    let left: Vec<String> = preview
        .kept_repositories
        .iter()
        .filter(|repository| remove_untracked || preview.changed.contains(repository))
        .filter(|repository| is_repository(&sub.join(repository)))
        .cloned()
        .collect();
    let mut notes = Vec::new();
    if !preview.nested_moved.is_empty() {
        notes.push(nested_moved_note(path, &preview.nested_moved));
    }
    if !left.is_empty() {
        notes.push(kept_repositories_note(path, &left));
    }
    notes.extend(super::working_tree_guard::kept_repositories_sentence(
        &kept_out,
    ));
    notes.extend(in_the_way_notes);
    if !notes.is_empty() {
        // What was done, said before what stayed: the HEAD gone back and what is in the bin too,
        // not only the repositories whose changes were discarded (code review 2026-12-01, A2).
        let mut done: Vec<String> = Vec::new();
        if !discarded_in.is_empty() {
            done.push(format!(
                "discarded the changes of {}",
                and_list(&discarded_in)
            ));
        }
        if preview.moves_head() {
            let target = preview.target.as_deref().map(short_hash).unwrap_or("?");
            done.push(format!(
                "put submodule '{path}' back at {target}, the commit recorded here"
            ));
        }
        let done = if done.is_empty() {
            String::new()
        } else {
            format!(
                "{}.{} ",
                capitalized(&done.join(", and ")),
                in_the_bin_sentence(binned, !discarded_in.is_empty(), &aside)
            )
        };
        return Err(AppError::PartlyDone(format!("{done}{}", notes.join(" "))));
    }
    Ok(Discarded { binned, aside })
}

/// What a submodule discard says is in the bin, after what it did: its changes (`changes`, when
/// files of it were discarded), and `aside` (paths from the top), what stood where git put back
/// a file or an ignored file going back wrote over; nothing when the bin took nothing.
fn in_the_bin_sentence(binned: bool, changes: bool, aside: &[String]) -> String {
    if !binned {
        return String::new();
    }
    let bin = crate::trash::bin_name();
    let names: Vec<&String> = aside.iter().collect();
    let names = super::working_tree_guard::quoted_names(&names);
    match (changes, aside.len()) {
        (_, 0) => format!(" Its changes are in the {bin}."),
        (true, _) => format!(" Its changes are in the {bin}, with {names}."),
        (false, 1) => format!(" {names} is in the {bin}."),
        (false, _) => format!(" {names} are in the {bin}."),
    }
}

/// What going back from a submodule's HEAD to the commit the parent records writes
/// ([`written_by_going_back`]), paths from the submodule's top.
struct GoingBack {
    /// Every path the two commits differ in (a file, a link, a nested submodule), every path of
    /// the recorded commit when there is no HEAD: what it rewrites or deletes.
    written: Vec<String>,
    /// Of `written`, the files and links the recorded commit has (not its gitlinks): where the
    /// checkout writes one.
    in_target: Vec<String>,
}

/// What going back from the submodule's HEAD to the commit the parent records rewrites: the
/// paths the two commits differ in, every one of the recorded commit when it has no HEAD.
/// `None` when they can't be compared (a commit not fetched yet). One `git diff --raw` or `git
/// ls-tree` in the submodule.
fn written_by_going_back(sub: &Path, preview: &SubmoduleDiscardPreview) -> Option<GoingBack> {
    let target = preview.target.as_deref()?;
    let compared = match preview.head.as_deref() {
        Some(head) => git_exec(
            sub,
            &[
                "diff",
                "--raw",
                "-z",
                "--no-renames",
                "--no-abbrev",
                "--ignore-submodules=none",
                head,
                target,
                "--",
            ],
        ),
        None => git_exec(sub, &["ls-tree", "-r", "-z", target]),
    }
    .ok()?;
    let mut going_back = GoingBack {
        written: Vec::new(),
        in_target: Vec::new(),
    };
    // `:<mode> <mode> <hash> <hash> <status>\0<path>\0` from the diff, `<mode> <type>
    // <hash>\t<path>\0` from ls-tree.
    let mut fields = compared.split('\0');
    while let Some(field) = fields.next() {
        if field.is_empty() {
            continue;
        }
        let (new_mode, status, path) = match field.strip_prefix(':') {
            Some(meta) => {
                let mut meta = meta.split(' ');
                let new_mode = meta.nth(1).unwrap_or_default();
                let status = meta.nth(2).unwrap_or_default();
                (new_mode, status, fields.next().unwrap_or_default())
            }
            None => match field.split_once('\t') {
                Some((meta, path)) => (meta.split(' ').next().unwrap_or_default(), "A", path),
                None => continue,
            },
        };
        if path.is_empty() {
            continue;
        }
        if !status.starts_with('D') && new_mode != "160000" {
            going_back.in_target.push(path.to_string());
        }
        going_back.written.push(path.to_string());
    }
    Some(going_back)
}

/// Of the files the submodule at `sub` gets back from its recorded commit (`written`, paths
/// from its top), the ignored files of the user's its checkout writes over or deletes (git takes
/// an ignored file for expendable): one at such a path, at a folder above it, or inside a folder
/// that stands at such a path (git deletes the folder for the file), a file or a link, not in its
/// index. Sorted. No commit holds them, so with the bin on they go there first. A `stat` of each
/// folder above the paths, each once (a folder above is never handed to git, which would list
/// every ignored file in it); one `git ls-files` per command line, which looks at the files.
/// Compared without case where the submodule's `core.ignorecase` says the file system ignores it
/// (Windows, macOS: the checkout of `Config.json` writes over an ignored `config.json`), as
/// [`untracked_in_the_way`] does: one `git config` more.
fn ignored_written_over(sub: &Path, written: &[String]) -> AppResult<Vec<String>> {
    if written.is_empty() {
        return Ok(Vec::new());
    }
    let ignore_case = git_exec(sub, &["config", "--type=bool", "--get", "core.ignorecase"])
        .is_ok_and(|value| value.trim() == "true");
    let key = |path: &str| {
        if ignore_case {
            path.to_lowercase()
        } else {
            path.to_string()
        }
    };
    let mut asked: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<&str> = Default::default();
    for file in written {
        for (at, _) in file.match_indices('/') {
            let folder = &file[..at];
            if seen.insert(folder)
                && std::fs::symlink_metadata(sub.join(folder)).is_ok_and(|meta| !meta.is_dir())
            {
                asked.push(folder.to_string());
            }
        }
    }
    asked.extend(written.iter().cloned());
    let wanted: std::collections::HashSet<String> = asked.iter().map(|path| key(path)).collect();
    let written_set: std::collections::HashSet<String> =
        written.iter().map(|path| key(path)).collect();
    // A file listed under a path the commit has a file at: that path is a folder on disk.
    let in_a_folder_written_over = |file: &str| {
        file.match_indices('/')
            .any(|(at, _)| written_set.contains(&file[..at]))
    };
    let magic = if ignore_case {
        ":(literal,icase)"
    } else {
        ":(literal)"
    };
    let pathspecs: Vec<String> = asked.iter().map(|path| format!("{magic}{path}")).collect();
    let mut ignored = Vec::new();
    for batch in command_line_batches(&pathspecs) {
        let mut args = vec![
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--",
        ];
        args.extend(batch.iter().map(String::as_str));
        let listed = git_exec(sub, &args)?;
        ignored.extend(
            listed
                .split('\0')
                .filter(|file| !file.is_empty() && !file.ends_with('/'))
                .filter(|file| {
                    let file = key(file);
                    wanted.contains(&file) || in_a_folder_written_over(&file)
                })
                .map(str::to_string),
        );
    }
    ignored.sort();
    ignored.dedup();
    Ok(ignored)
}

/// What a discard of the submodule at `path` would do, changing nothing: in it and in each
/// nested submodule with work, what its discard of every change reads
/// ([`super::working_tree_guard::plan_changes_in`]), paths from the top of `root`; what stays:
/// the repositories of their own inside it, the nested submodules at another commit, and the
/// broken or bare repositories among its untracked files. Refused as the discard would be: the
/// preview's refusal, or untracked files in the way of the commit it goes back to.
pub(crate) fn discard_submodule_preview(
    root: &str,
    path: &str,
    remove_untracked: bool,
) -> AppResult<super::working_tree_preview::WorkingTreePreview> {
    // Read in folders that may hold a repository git cannot use ([`discard_preview`]).
    crate::git::exec::refusing_bare_repositories(|| {
        read_discard_submodule_preview(root, path, remove_untracked)
    })
}

/// What the system's bin would make of what *Discard Submodule Changes* gives it, with or without
/// its untracked files, from `preview`, the dialog's own read ([`submodule_discard_preview`]),
/// without reading it again ([`super::bin_read`]; counter-review of the 0.33 plan, phase 8).
pub fn submodule_discard_bin(
    root: &str,
    path: &str,
    preview: &SubmoduleDiscardPreview,
    remove_untracked: bool,
) -> super::working_tree_preview::BinRead {
    use super::working_tree_preview::{
        BinRead, as_preview, bin_read_of, refused_by_the_bin, the_bin_is_read,
    };
    if !the_bin_is_read() {
        return BinRead::default();
    }
    let read = crate::git::exec::refusing_bare_repositories(|| {
        discard_submodule_preview_of(root, path, preview.clone(), remove_untracked)
    });
    match as_preview(read) {
        Ok(read) => bin_read_of(root, refused_by_the_bin(root, read)),
        Err(error) => BinRead::not_checked(&error.to_string()),
    }
}

/// [`discard_submodule_preview`], read.
fn read_discard_submodule_preview(
    root: &str,
    path: &str,
    remove_untracked: bool,
) -> AppResult<super::working_tree_preview::WorkingTreePreview> {
    let preview = submodule_discard_preview(root, path)?;
    discard_submodule_preview_of(root, path, preview, remove_untracked)
}

/// [`discard_submodule_preview`] of `preview`, the submodule's own read.
fn discard_submodule_preview_of(
    root: &str,
    path: &str,
    preview: SubmoduleDiscardPreview,
    remove_untracked: bool,
) -> AppResult<super::working_tree_preview::WorkingTreePreview> {
    use super::working_tree_preview::{KeptPath, KeptWhy, WorkingTreePreview};
    if let Some(refusal) = preview.refusal.clone() {
        return Ok(WorkingTreePreview::refused(refusal));
    }
    if let Some(why) = preview.untracked_in_the_way(path, remove_untracked) {
        return Ok(WorkingTreePreview::refused(format!(
            "Nothing was discarded. {why}"
        )));
    }
    let sub = Path::new(root).join(path);
    let mut all = WorkingTreePreview::default();
    for (repo_root, restore, untracked) in submodule_work(&sub, &preview, remove_untracked) {
        let inside = repo_root
            .strip_prefix(root)
            .map(|inside| inside.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| path.to_string());
        let prefix = format!("{}/", inside.trim_start_matches('/'));
        let repo_root = repo_root.to_string_lossy();
        let pathspecs = super::index::untracked_pathspecs(&repo_root, &untracked)?;
        let read =
            super::working_tree_guard::plan_changes_in(&repo_root, restore, &pathspecs)?.preview();
        let prefixed = |paths: Vec<String>| -> Vec<String> {
            paths.into_iter().map(|p| format!("{prefix}{p}")).collect()
        };
        all.lost.extend(prefixed(read.lost));
        all.to_trash.extend(prefixed(read.to_trash));
        all.aside.extend(prefixed(read.aside));
        all.kept.extend(read.kept.into_iter().map(|kept| KeptPath {
            path: format!("{prefix}{}", kept.path),
            ..kept
        }));
    }
    // Its HEAD going back to the recorded commit rewrites the files the two commits differ in,
    // and git's checkout writes over an ignored file where the recorded commit has one (the
    // counter-review of phase 2): named as lost. A commit not fetched yet refused the discard
    // above (`going_back_refusal`); one git could not compare names the submodule's folder whole.
    if preview.moves_head() {
        match written_by_going_back(&sub, &preview) {
            Some(going_back) => {
                all.lost.extend(
                    going_back
                        .written
                        .iter()
                        .map(|file| format!("{path}/{file}")),
                );
                // The ignored files it writes over or deletes, which the confirmation names:
                // lost with the bin off (one inside a folder where the recorded commit has a file
                // too, which `path/a` alone does not name), in the bin first with it on (code
                // review 2026-12-01, C3).
                let ignored: Vec<String> = preview
                    .ignored_written_over
                    .iter()
                    .map(|file| format!("{path}/{file}"))
                    .collect();
                all.lost.extend(ignored.iter().cloned());
                if crate::trash::discards_go_to_trash() {
                    all.to_trash.extend(ignored.iter().cloned());
                    all.aside.extend(ignored);
                }
            }
            None => all.lost.push(format!("{path}/")),
        }
    }
    let kept_paths = |paths: &[String], why: KeptWhy| -> Vec<KeptPath> {
        paths
            .iter()
            .map(|kept| KeptPath {
                path: format!("{path}/{}/", kept.trim_end_matches('/')),
                why,
            })
            .collect()
    };
    all.kept
        .extend(kept_paths(&preview.kept_repositories, KeptWhy::Repository));
    all.kept
        .extend(kept_paths(&preview.nested_moved, KeptWhy::Submodule));
    all.kept
        .extend(kept_paths(&preview.broken, KeptWhy::BrokenRepository));
    all.kept
        .extend(kept_paths(&preview.bare, KeptWhy::BareRepository));
    for list in [&mut all.lost, &mut all.to_trash, &mut all.aside] {
        list.sort();
        list.dedup();
    }
    all.kept.sort();
    all.kept.dedup();
    Ok(all)
}

/// What `git submodule deinit` of the submodule at `path` would do, changing nothing: its folder
/// goes whole (`path/`, with its ignored files, those marked *Assume Unchanged*, and a repository
/// of its own inside it with its history; its own history stays in the parent's Git directory).
/// Without `force` git refuses a submodule with changed or untracked files, said as the refusal.
/// With the bin on, what of it neither a commit nor its clone holds goes there first, in
/// `to_trash` ([`work_deinit_deletes`]). For a submodule that is not checked out, what its folder holds all the same
/// ([`not_checked_out_contents`]): `deinit -f` deletes it (with the bin on it goes there first),
/// and git refuses without `force` (code review 2026-12-01, C4); nothing for an empty folder.
pub(crate) fn deinit_preview(
    root: &str,
    path: &str,
    force: bool,
) -> AppResult<super::working_tree_preview::WorkingTreePreview> {
    use super::working_tree_preview::WorkingTreePreview;
    let sub = Path::new(root).join(path);
    if !sub.join(".git").exists() {
        let contents = not_checked_out_contents(root, path);
        if contents.is_empty() {
            return Ok(WorkingTreePreview::default());
        }
        if !force {
            return Ok(WorkingTreePreview::refused(format!(
                "Submodule '{path}' is not checked out, but its folder holds files, which git \
                 submodule deinit refuses to delete without --force."
            )));
        }
        let to_trash = if crate::trash::discards_go_to_trash() {
            contents
                .iter()
                .map(|entry| entry.trim_end_matches('/').to_string())
                .collect()
        } else {
            Vec::new()
        };
        return Ok(WorkingTreePreview {
            lost: contents,
            to_trash,
            ..WorkingTreePreview::default()
        });
    }
    // What it deletes for good, which goes to the bin first when discards go there (code review
    // 2026-12-01b, M2).
    let Some(work) = work_deinit_deletes(root, path, force)? else {
        return Ok(WorkingTreePreview::refused(
            match uncommitted_refusal(path) {
                AppError::Refused(why) => why,
                other => other.to_string(),
            },
        ));
    };
    Ok(WorkingTreePreview {
        lost: vec![format!("{}/", path.trim_end_matches('/'))],
        to_trash: if crate::trash::discards_go_to_trash() {
            work
        } else {
            Vec::new()
        },
        ..WorkingTreePreview::default()
    })
}

/// The repositories a discard of the submodule at `sub` (as `preview` read it) discards in, the
/// deepest first and the submodule last: each one's path, whether its tracked files go back, and
/// its own untracked files deleted (paths from its root; with `remove_untracked` only).
fn submodule_work(
    sub: &Path,
    preview: &SubmoduleDiscardPreview,
    remove_untracked: bool,
) -> Vec<(PathBuf, bool, Vec<String>)> {
    // `git checkout -- .` and `git clean` leave what is inside a nested submodule: each
    // repository's own files are discarded in it, the deepest first and the submodule last.
    // Each puts its files in the bin before its git runs, so the bin refusing one's files stops
    // the discard there: the ones before it are already discarded (and in the bin), the rest
    // untouched.
    let mut work: Vec<(PathBuf, bool, Vec<String>)> = Vec::new();
    for repo in preview.nested.iter().map(String::as_str).chain([""]) {
        let owned = |file: &&String| owner(&preview.nested, file) == repo;
        let restore = preview.changed.iter().any(|file| owned(&file));
        let untracked: Vec<String> = if remove_untracked {
            preview
                .untracked
                .iter()
                .filter(owned)
                .map(|file| {
                    file.strip_prefix(&format!("{repo}/"))
                        .unwrap_or(file)
                        .to_string()
                })
                .collect()
        } else {
            Vec::new()
        };
        if !restore && untracked.is_empty() {
            continue;
        }
        let repo_root = if repo.is_empty() {
            sub.to_path_buf()
        } else {
            sub.join(repo)
        };
        work.push((repo_root, restore, untracked));
    }
    work
}

/// Whether the folder `dir` is a repository of its own: it holds a `.git` (a folder, or the
/// file of a worktree or of a submodule taken out of the index), as the list finds one.
fn is_repository(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(".git")).is_ok()
}

/// What a discard of the submodule at `path` leaves of the repositories of their own inside it
/// (`kept`, paths from its root): their folders, which only deleting them removes.
pub fn kept_repositories_note(path: &str, kept: &[String]) -> String {
    let names: Vec<String> = kept.iter().map(|k| format!("'{k}'")).collect();
    if kept.len() == 1 {
        format!(
            "{} in '{path}' is a repository of its own, which a discard leaves (as git clean \
             does): its folder stays until you delete it.",
            names[0]
        )
    } else {
        format!(
            "{} in '{path}' are repositories of their own, which a discard leaves (as git clean \
             does): their folders stay until you delete them.",
            and_list(&names)
        )
    }
}

/// The nested submodule (one of `nested`, paths from the submodule's root) whose repository
/// holds `file`, the deepest that does; `""` for the submodule's own.
fn owner<'a>(nested: &'a [String], file: &str) -> &'a str {
    nested
        .iter()
        .filter(|repo| {
            file.strip_prefix(repo.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|repo| repo.len())
        .map_or("", String::as_str)
}

/// What a discard of the submodule at `path` leaves: its nested submodules at another commit
/// (`moved`, paths from its root), which only a discard inside it puts back.
pub fn nested_moved_note(path: &str, moved: &[String]) -> String {
    let names: Vec<String> = moved.iter().map(|m| format!("'{m}'")).collect();
    let (them, is, commit) = if moved.len() == 1 {
        ("it", "is", "commit")
    } else {
        ("them", "are", "commits")
    };
    format!(
        "Nested submodule {} {is} at another {commit} than '{path}' records, which a discard here \
         leaves: open '{path}' and use Discard Submodule Changes on {them} there to put {them} \
         back.",
        and_list(&names)
    )
}

/// After a discard of `under` (paths as the list shows them, `.` for the whole tree): puts each
/// checked-out submodule there whose HEAD is not at the commit the index records back at that
/// commit, `git submodule update --checkout -- <paths>` in one command, as established git
/// clients do (docs/reviews/GIT_SEMANTICS_AUDIT.md, 42): `git restore` and
/// `git checkout -- <path>` leave a submodule's HEAD where it is and exit 0. A submodule whose
/// work the checkout could cost stays where it is and is named with why: uncommitted changes
/// (git would carry them onto the other commit or refuse), commits that no branch, tag or
/// remote branch has (only its reflog would keep them), an operation in progress in it. Its
/// untracked files are git's to guard: `checkout` refuses to overwrite one. `discarded_else`
/// says whether the discard changed anything besides the gitlinks it was given (a submodule
/// changed inside only, or kept, is nothing discarded): with the submodules put back, it decides
/// the message, and is returned with them counted (the second value), for what is said next.
///
/// Costs nothing without a `.gitmodules`; otherwise its paths are read in process and one `git
/// diff` looks at the submodules under `under` only (following `submodule.<name>.ignore`, so one
/// the list does not show is left alone), and only the changed ones are read further.
///
/// Its message says "(in the Trash)" only when `binned`: the bin took some of the other changes
/// (code review 2026-11-26, B3: a deleted file restored or a repository kept puts nothing there).
pub(crate) fn put_back_discarded_submodules_in(
    root: &str,
    under: &[String],
    discarded_else: bool,
    binned: bool,
) -> (AppResult<()>, bool) {
    let changed = match changed_submodules(root, under) {
        Ok(changed) => changed,
        Err(error) => return (Err(error), discarded_else),
    };
    if changed.is_empty() {
        return (Ok(()), discarded_else);
    }
    // Each submodule left, why, and whether Discard Submodule Changes would put it back (it
    // refuses too while the commit is not fetched or a repository is in the way, which the why
    // says what to do about).
    let mut kept: Vec<(String, String, bool)> = Vec::new();
    let mut to_update: Vec<String> = Vec::new();
    for path in changed {
        // Its changed files and commits decide; its untracked files are git's to guard.
        let preview = match discard_preview(root, &path, false) {
            Ok(preview) => preview,
            Err(error) => {
                kept.push((
                    path,
                    format!("could not be read: {}", git_message(&error)),
                    true,
                ));
                continue;
            }
        };
        // Changed inside only: Discard leaves a submodule's files to Discard Submodule Changes.
        if preview.target.is_some() && !preview.moves_head() {
            continue;
        }
        match why_a_submodule_stays(root, &path, &preview) {
            Some(why) => {
                let put_back_there = preview.going_back_refusal(&path).is_none();
                kept.push((path, why, put_back_there));
            }
            None => to_update.push(path),
        }
    }
    // In as few commands as fit on a command line (code review 2026-11-25, M25), each path
    // literal (A2): `lib[1]` as a pattern would also check out `lib1`, which was never checked.
    let mut update_errors: Vec<(Vec<String>, AppError)> = Vec::new();
    for batch in command_line_batches(&to_update) {
        let pathspecs = literal_pathspecs(batch);
        if let Err(error) = super::working_tree_guard::put_submodules_back(root, &pathspecs) {
            update_errors.push((batch.to_vec(), error));
        }
    }
    let not_updated: usize = update_errors
        .iter()
        .filter(|(_, error)| !matches!(error, AppError::PartlyDone(_)))
        .map(|(paths, _)| paths.len())
        .sum();
    // A submodule checked out at the recorded commit is something discarded.
    let anything_else = discarded_else || to_update.len() > not_updated;
    if kept.is_empty() && update_errors.is_empty() {
        return (Ok(()), anything_else);
    }

    let mut sentences: Vec<String> = Vec::new();
    if !kept.is_empty() {
        let one = kept.len() == 1;
        let names: Vec<String> = kept.iter().map(|(path, ..)| format!("'{path}'")).collect();
        let reasons = if one {
            format!("it {}", kept[0].1)
        } else {
            kept.iter()
                .map(|(path, why, _)| format!("'{path}' {why}"))
                .collect::<Vec<_>>()
                .join("; ")
        };
        let (submodule, commit, its, holds, it) = if one {
            ("submodule", "commit", "its sidebar menu", "it holds", "it")
        } else {
            (
                "submodules",
                "commits",
                "their sidebar menus",
                "they hold",
                "them",
            )
        };
        // Discard Submodule Changes is named only where it would put one back.
        let then = if kept.iter().any(|(.., put_back_there)| *put_back_there) {
            format!(" Discard Submodule Changes in {its} shows what {holds} and puts {it} back.")
        } else {
            String::new()
        };
        sentences.push(format!(
            "could not put {submodule} {} back at the {commit} this repository records: \
             {reasons}.{then}",
            and_list(&names)
        ));
    }
    for (paths, error) in update_errors {
        match error {
            // git checked it out but could not replace a file in it: its message says all.
            AppError::PartlyDone(message) => sentences.push(message),
            error => {
                let names: Vec<String> = paths.iter().map(|path| format!("'{path}'")).collect();
                let (submodule, commit) = if paths.len() == 1 {
                    ("submodule", "commit")
                } else {
                    ("submodules", "commits")
                };
                sentences.push(format!(
                    "could not put {submodule} {} back at the {commit} this repository records: {}",
                    and_list(&names),
                    git_message(&error).trim()
                ));
            }
        }
    }
    let text = sentences
        .iter()
        .map(|sentence| capitalized(sentence))
        .collect::<Vec<_>>()
        .join(" ");
    if !anything_else {
        return (Err(AppError::Refused(text)), false);
    }
    let bin = if binned {
        format!(" (in the {})", crate::trash::bin_name())
    } else {
        String::new()
    };
    let first = &sentences[0];
    let rest: Vec<String> = sentences[1..].iter().map(|s| capitalized(s)).collect();
    let mut message = if first.starts_with("could not ") {
        format!("Discarded the other changes{bin}, but {first}")
    } else {
        format!("Discarded the other changes{bin}. {}", capitalized(first))
    };
    for sentence in rest {
        message.push(' ');
        message.push_str(&sentence);
    }
    (Err(AppError::PartlyDone(message)), true)
}

/// Why a discard of files would leave the submodule at `path` where it is
/// ([`put_back_discarded_submodules_in`]): uncommitted changes inside it (read whatever
/// `submodule.<name>.ignore` hides from the list), commits on no branch, an operation in
/// progress, a conflict. `None` when it would put it back, or when it is not at another commit.
/// Read before a discard of its row asks, when the list can't tell (code review 2026-11-25,
/// B20): a few git processes, on a thread.
pub fn why_a_discard_keeps_submodule(root: &str, path: &str) -> AppResult<Option<String>> {
    let preview = discard_preview(root, path, false)?;
    if preview.target.is_some() && !preview.moves_head() {
        return Ok(None);
    }
    Ok(why_a_submodule_stays(root, path, &preview))
}

/// Why the submodule at `path`, at another commit, stays there after a discard; `None` when
/// nothing of its own would be lost by checking out the commit recorded.
fn why_a_submodule_stays(
    root: &str,
    path: &str,
    preview: &SubmoduleDiscardPreview,
) -> Option<String> {
    if preview.target.is_none() {
        return Some("is in conflict in this repository (resolve it first)".to_string());
    }
    if let Some(operation) = crate::git::gitdir::detect_operation(&Path::new(root).join(path)) {
        return Some(format!(
            "has a {operation} in progress (open it to continue or abort it first)"
        ));
    }
    let changes = preview.changed.len();
    let commits = preview.unreachable_commits;
    let changes_text = match changes {
        1 => "uncommitted changes in 1 file".to_string(),
        n => format!("uncommitted changes in {n} files"),
    };
    let commits_text = match commits {
        1 => "1 commit on no branch, which only its reflog would keep".to_string(),
        n => format!("{n} commits on no branch, which only its reflog would keep"),
    };
    let work = match (changes > 0, commits > 0) {
        (false, false) => None,
        (true, false) => Some(format!("has {changes_text}")),
        (false, true) => Some(format!("has {commits_text}")),
        (true, true) => Some(format!("has {changes_text} and {commits_text}")),
    };
    if work.is_some() {
        return work;
    }
    // What going back would write over that no commit holds, and that a discard of files names
    // nowhere (the invariant generator's class 1, the roadmap's losses of 02/12/2026): it stays,
    // and Discard Submodule Changes names it (and bins the ignored files) or says what to do.
    let to = preview.target.as_deref().map(short_hash).unwrap_or("?");
    if preview.target_missing {
        return Some(format!(
            "is to go back to commit {to}, which is not in it yet (open it and Fetch there first)"
        ));
    }
    if !preview.repositories_in_the_way.is_empty() {
        let names: Vec<String> = preview
            .repositories_in_the_way
            .iter()
            .map(|folder| format!("'{folder}'"))
            .collect();
        let holds = if names.len() == 1 {
            "holds a Git repository"
        } else {
            "hold Git repositories"
        };
        return Some(format!(
            "has {} that {holds} where commit {to} has files, which going back would delete or \
             write over",
            and_list(&names)
        ));
    }
    if !preview.ignored_written_over.is_empty() {
        let names: Vec<String> = preview
            .ignored_written_over
            .iter()
            .take(3)
            .map(|file| format!("'{file}'"))
            .collect();
        let more = preview.ignored_written_over.len() - names.len();
        let listed = if more > 0 {
            format!("{} and {more} more", names.join(", "))
        } else {
            and_list(&names)
        };
        let (file, it) = if preview.ignored_written_over.len() == 1 {
            ("an ignored file", "it")
        } else {
            ("ignored files", "them")
        };
        return Some(format!(
            "has {file} {listed}, which going back to commit {to} would write over with no \
             commit holding {it}"
        ));
    }
    None
}

/// The checked-out submodules under `under` that `git diff` (working tree against the index)
/// lists as changed: at another commit, or changed inside.
fn changed_submodules(root: &str, under: &[String]) -> AppResult<Vec<String>> {
    if under.is_empty() || !Path::new(root).join(".gitmodules").is_file() {
        return Ok(Vec::new());
    }
    // No allocation: *Discard all* of a list of 100 000 files compares each with each submodule.
    let covers = |given: &str, path: &str| {
        let given = given.trim_end_matches('/');
        given == "."
            || given.is_empty()
            || path
                .strip_prefix(given)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let candidates: Vec<String> = declared_submodule_paths(root)
        .into_iter()
        .filter(|path| under.iter().any(|given| covers(given, path)))
        .filter(|path| Path::new(root).join(path).join(".git").exists())
        .collect();
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    // Only the submodules at another commit are acted on: `dirty` as the default spares git a
    // status inside each one changed inside only, and a submodule's own `ignore` (`all`) still
    // wins, which `--ignore-submodules` would override. The user's default `all` stays theirs:
    // any other gives the same answer for a submodule at another commit.
    let mut command = Vec::new();
    if crate::git::parse::default_submodule_ignore(root).as_deref() != Some("all") {
        command.extend(["-c", "diff.ignoreSubmodules=dirty"]);
    }
    command.extend(["diff", "--name-only", "-z"]);
    let wanted: std::collections::HashSet<&str> = candidates.iter().map(String::as_str).collect();
    let mut changed = Vec::new();
    // A pathspec per submodule: in as few commands as fit on a command line (code review
    // 2026-11-25, M25).
    for batch in command_line_batches(&candidates) {
        let pathspecs = literal_pathspecs(batch);
        let mut args = command.clone();
        args.push("--");
        args.extend(pathspecs.iter().map(String::as_str));
        let output = git_exec(root, &args)?;
        changed.extend(
            output
                .split('\0')
                .filter(|path| !path.is_empty() && wanted.contains(path))
                .map(str::to_string),
        );
    }
    Ok(changed)
}

/// The `path` of every submodule `.gitmodules` declares, read in process when it can: only
/// named ones (`[submodule "x"]`) inside the repository, as git takes them.
fn declared_submodule_paths(root: &str) -> Vec<String> {
    let output = crate::git::parse::gitmodules_listing(root, false).unwrap_or_default();
    crate::git::parse::config_z_entries(&output)
        .filter(|(key, _)| {
            key.strip_prefix("submodule.")
                .and_then(|rest| rest.rsplit_once('.'))
                .is_some_and(|(_, prop)| prop == "path")
        })
        .map(|(_, path)| path.to_string())
        .filter(|path| !path.is_empty() && crate::git::parse::is_path_inside(path))
        .collect()
}

/// `'a'`, `'a' and 'b'`, `'a', 'b' and 'c'`.
fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn capitalized(sentence: &str) -> String {
    let mut chars = sentence.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The folder of the clone of the submodule named `name` (its name in `.gitmodules`) in the
/// working tree at `root`: `modules/<name>` of that working tree's own Git directory, where git
/// puts it (`git rev-parse --git-path modules/<name>`: in a linked worktree
/// `.git/worktrees/<wt>/modules/<name>`, never the main checkout's), or where
/// `extensions.submodulePathConfig` has it ([`clone_location`]). Resolved in process, and one
/// `git config` started. `Ok(None)` when there is no such folder, or when the folder there is no
/// Git directory of its own (`HEAD`, `objects/`, `refs/`): `.git/modules/a` that only holds the
/// clone of a submodule named `a/b` is not the clone of `a` (code review 2026-11-26, A1).
///
/// The name is the repository's to choose, and the Git directory can hold links (an archive
/// carries them): refused, so that nothing outside that folder is ever deleted, when the name
/// is not a plain relative path (a root, a drive, `:`, `\`, `.` or `..`, an empty part), when
/// the folder or one on its way is a link, or when it is not a folder (code review 2026-11-25,
/// C3 and A1). Refused too, so that no other submodule's clone goes with it, as git's
/// `validate_submodule_git_dir` refuses such names: when a folder above it, inside `modules`, is
/// a Git directory (the clone is inside another one), and when it holds the clone of another name
/// the repository knows or a Git directory of its own beside its own folders (code review
/// 2026-11-26, A1).
pub fn submodule_clone_dir(root: &str, name: &str) -> AppResult<Option<PathBuf>> {
    let settings = CloneSettings::read(root);
    let Some(location) = clone_location(root, name, &settings)? else {
        return Ok(None);
    };
    existing_clone(name, &settings, &location)
}

/// What [`delete_submodule`] with its clone would delete: the folder of the submodule's clone
/// ([`submodule_clone_dir`]), or, for a submodule whose `.git` is a folder inside it (one added
/// from a repository that was already there), the folder `git submodule deinit -f` moves that
/// `.git` to first, with the whole history (absorbgitdirs), which git then keeps as any clone
/// (code review 2026-11-26, B6). Read when its dialog opens: no git started but one `git
/// config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmoduleClone {
    /// The folder.
    pub dir: PathBuf,
    /// Whether the submodule's history is still in its own `.git` folder, which the deletion
    /// moves to `dir` (it is not there yet).
    pub moved_there: bool,
}

/// [`SubmoduleClone`] of the submodule at `path` named `name`: `Ok(None)` when it has none.
/// Refused as [`submodule_clone_dir`] refuses, and, for a `.git` folder to move, when the folder
/// it goes to is there already (`deinit` then refuses: nothing is deleted) or would be inside
/// another clone.
pub fn submodule_clone_to_delete(
    root: &str,
    path: &str,
    name: &str,
) -> AppResult<Option<SubmoduleClone>> {
    let settings = CloneSettings::read(root);
    let Some(location) = clone_location(root, name, &settings)? else {
        return Ok(None);
    };
    let refused = |why: String| {
        Err(AppError::Refused(format!(
            "the history of submodule '{name}' is not deleted: {why}"
        )))
    };
    let sub = Path::new(root).join(path);
    if !git_folder_inside(&sub) {
        let Some(dir) = existing_clone(name, &settings, &location)? else {
            return Ok(None);
        };
        // Found by its name: a section of `.gitmodules` renamed since finds the clone another
        // submodule left (SUBMODULE-10 of the search for lost work).
        let its_own = crate::git::gitdir::resolve_git_dirs(&sub).map(|dirs| dirs.git_dir);
        let real = |dir: &Path| dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        if let Some(its_own) = its_own.filter(|its_own| real(its_own) != real(&dir)) {
            return refused(format!(
                "the clone of that name, '{}', is another submodule's; its own is '{}'",
                dir.display(),
                its_own.display()
            ));
        }
        return Ok(Some(SubmoduleClone {
            dir,
            moved_there: false,
        }));
    }
    // git 2.56's `deinit` dies then ("the 'submodule.<name>.gitdir' config does not exist"),
    // before anything is done: nothing moves anywhere.
    if settings.paths_configured && !settings.gitdirs.contains_key(name) {
        return refused(format!(
            "extensions.submodulePathConfig is on and submodule.{name}.gitdir is not set, so git \
             submodule deinit refuses to move its .git folder"
        ));
    }
    let inside_modules = location.dir.starts_with(&location.modules)
        && location.dir != location.modules
        && !location
            .dir
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir));
    if !inside_modules {
        return refused(format!(
            "'{}' is not inside the modules folder of this repository's Git directory",
            location.dir.display()
        ));
    }
    if std::fs::symlink_metadata(&location.dir).is_ok() {
        return refused(format!(
            "git submodule deinit moves its .git folder to '{}', which is there already, so git \
             refuses the deletion",
            location.dir.display()
        ));
    }
    // Where it goes, through the folders there already: none a link, none a Git directory.
    let mut above = location.dir.parent();
    while let Some(dir) = above.filter(|dir| dir.starts_with(&location.modules)) {
        if let Ok(meta) = std::fs::symlink_metadata(dir) {
            if !meta.is_dir() {
                return refused(not_a_folder(dir, &meta));
            }
            if dir != location.modules && is_git_directory(dir) {
                return refused(format!(
                    "'{}' would be inside '{}', the clone of another submodule",
                    location.dir.display(),
                    dir.display()
                ));
            }
        }
        above = dir.parent();
    }
    Ok(Some(SubmoduleClone {
        dir: location.dir,
        moved_there: true,
    }))
}

/// Whether the submodule's `.git` at `sub` is a folder (not a link, not the file of a clone in
/// the Git directory): its history is inside it.
fn git_folder_inside(sub: &Path) -> bool {
    std::fs::symlink_metadata(sub.join(".git")).is_ok_and(|meta| meta.is_dir())
}

/// Whether `dir` is a Git directory, as git's `is_git_directory` decides it: a `HEAD` file, an
/// `objects` and a `refs` folder.
pub(super) fn is_git_directory(dir: &Path) -> bool {
    dir.join("HEAD").is_file() && dir.join("objects").is_dir() && dir.join("refs").is_dir()
}

/// What the repository's own configuration says about where its submodules' clones are, read
/// with one `git config --local --list` (a repository whose configuration can't be read has
/// none of it).
#[derive(Debug, Default)]
struct CloneSettings {
    /// `extensions.submodulePathConfig` (git 2.52 and later), read as git reads an extension:
    /// from the repository's own configuration only.
    paths_configured: bool,
    /// `submodule.<name>.gitdir` of each name that has one.
    gitdirs: std::collections::HashMap<String, String>,
    /// Every submodule name the configuration or `.gitmodules` knows.
    names: std::collections::BTreeSet<String>,
}

impl CloneSettings {
    fn read(root: &str) -> Self {
        let mut settings = Self::default();
        let listing = git_exec(root, &["config", "--local", "-z", "--list"]).unwrap_or_default();
        for entry in listing.split('\0').filter(|entry| !entry.is_empty()) {
            let (key, value) = match entry.split_once('\n') {
                Some((key, value)) => (key, Some(value)),
                None => (entry, None),
            };
            if key == "extensions.submodulepathconfig" {
                settings.paths_configured = config_bool(value);
            } else if let Some((name, variable)) = submodule_key(key) {
                if variable == "gitdir" {
                    match value.filter(|value| !value.is_empty()) {
                        Some(value) => settings.gitdirs.insert(name.to_string(), value.to_string()),
                        None => settings.gitdirs.remove(name),
                    };
                }
                settings.names.insert(name.to_string());
            }
        }
        let declared = crate::git::parse::gitmodules_listing(root, false).unwrap_or_default();
        for (key, _) in crate::git::parse::config_z_entries(&declared) {
            if let Some((name, _)) = submodule_key(key) {
                settings.names.insert(name.to_string());
            }
        }
        settings
    }
}

/// `submodule.<name>.<variable>` taken apart; `None` for another key (`submodule.recurse`).
fn submodule_key(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix("submodule.")?.rsplit_once('.')
}

/// A boolean of git's configuration: a key with no value is true, as are `true`, `yes`, `on` and
/// a number other than 0.
fn config_bool(value: Option<&str>) -> bool {
    match value.map(|value| value.trim().to_ascii_lowercase()) {
        None => true,
        Some(value) => {
            matches!(value.as_str(), "true" | "yes" | "on")
                || value.parse::<i64>().is_ok_and(|number| number != 0)
        }
    }
}

/// Where git has the clone of the submodule `name`, whether it is there or not.
#[derive(Debug, Clone)]
struct CloneLocation {
    /// The `modules` folder of the working tree's own Git directory.
    modules: PathBuf,
    /// The clone's folder.
    dir: PathBuf,
    /// Whether `submodule.<name>.gitdir` gave it.
    configured: bool,
    /// The top of the working tree, which a configured folder is relative to.
    top: PathBuf,
}

/// [`CloneLocation`] of the submodule `name` in the working tree at `root`: with
/// `extensions.submodulePathConfig` on, the folder `submodule.<name>.gitdir` gives (relative to
/// the working tree's top, as git reads it), or, without that setting (never initialized, or
/// after `git submodule deinit`, which takes it out and keeps the clone), the folder git takes
/// again on the next `update --init` (code review 2026-11-26, B9): `modules/<name>` for a name
/// without `/`, else the name encoded as a single folder, each byte but a letter, a digit, `-`,
/// `.`, `_` and `~` as `%xx` (`lib/a` is `modules/lib%2fa`, as git 2.52 to 2.56 write it). Without
/// the extension, `modules/<name>`. `Ok(None)` when `root` is not the top of a working tree.
/// Refused for a name that is not a plain relative path where it is used as one.
fn clone_location(
    root: &str,
    name: &str,
    settings: &CloneSettings,
) -> AppResult<Option<CloneLocation>> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return Ok(None);
    };
    location_in(root, &dirs.git_dir.join("modules"), name, settings).map(Some)
}

/// [`clone_location`] in `modules`, for the working tree at `root`.
fn location_in(
    root: &str,
    modules: &Path,
    name: &str,
    settings: &CloneSettings,
) -> AppResult<CloneLocation> {
    if settings.paths_configured
        && let Some(gitdir) = settings.gitdirs.get(name)
    {
        return Ok(CloneLocation {
            modules: modules.to_path_buf(),
            dir: Path::new(root).join(gitdir),
            configured: true,
            top: PathBuf::from(root),
        });
    }
    let parts: Vec<String> = if settings.paths_configured && encodes(name) {
        vec![encoded_name(name)]
    } else {
        name.split('/').map(str::to_string).collect()
    };
    let plain = |part: &String| {
        !part.is_empty()
            && !part.contains(['\\', ':'])
            && matches!(
                Path::new(part).components().collect::<Vec<_>>().as_slice(),
                [std::path::Component::Normal(normal)] if *normal == std::ffi::OsStr::new(part)
            )
    };
    if !parts.iter().all(plain) {
        return Err(AppError::Refused(format!(
            "the clone of submodule '{name}' is not deleted: its name in .gitmodules is not a \
             folder name inside the Git directory"
        )));
    }
    Ok(CloneLocation {
        modules: modules.to_path_buf(),
        dir: parts
            .iter()
            .fold(modules.to_path_buf(), |dir, part| dir.join(part)),
        configured: false,
        top: PathBuf::from(root),
    })
}

/// Whether git (2.52 to 2.56, `extensions.submodulePathConfig`) gives the clone of `name` a
/// folder of its encoded name: when what follows its last `modules/` (all of it, without one)
/// still has a `/`. `lib/a` and `modules/m/n` are encoded; `x`, `modules/y` and `a/modules/b`
/// keep `modules/<name>`, as git keeps them. A clone git numbered to keep apart from another
/// whose name differs only in case (`q0`, with `core.ignorecase`) is not looked for: it is said
/// to have none, and is never deleted.
fn encodes(name: &str) -> bool {
    let rest = name.rsplit_once("modules/").map_or(name, |(_, rest)| rest);
    rest.contains('/')
}

/// `name` as git encodes it for one folder under `modules` (`lib/a` → `lib%2fa`).
fn encoded_name(name: &str) -> String {
    let mut encoded = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02x}"));
        }
    }
    encoded
}

/// The clone of `name` at `location`, when there is one to delete: `Ok(None)` when there is
/// nothing there or no Git directory; refused when it, or a folder on its way, is a link or no
/// folder, when it is not inside the `modules` folder of this working tree's Git directory (in a
/// linked worktree, never the main checkout's), and when another submodule's clone is above it
/// or inside it ([`submodule_clone_dir`]).
fn existing_clone(
    name: &str,
    settings: &CloneSettings,
    location: &CloneLocation,
) -> AppResult<Option<PathBuf>> {
    let refused = |why: String| {
        Err(AppError::Refused(format!(
            "the clone of submodule '{name}' is not deleted: {why}"
        )))
    };
    let (modules, clone) = (&location.modules, &location.dir);
    if !location.configured {
        match std::fs::symlink_metadata(modules) {
            Err(_) => return Ok(None),
            Ok(meta) if !meta.is_dir() => return refused(not_a_folder(modules, &meta)),
            Ok(_) => {}
        }
    }
    match std::fs::symlink_metadata(clone) {
        Err(_) => return Ok(None),
        Ok(meta) if !meta.is_dir() => return refused(not_a_folder(clone, &meta)),
        Ok(_) => {}
    }
    let real_clone = std::fs::canonicalize(clone)?;
    let real_modules = if location.configured {
        // Through links or not, it ends inside the `modules` folder of this working tree's Git
        // directory, where git puts its clones: never the Git directory itself nor its other
        // folders, nor the main checkout's clones from a linked worktree.
        match std::fs::canonicalize(modules) {
            Ok(real) if real_clone.starts_with(&real) && real_clone != real => real,
            _ => {
                return refused(format!(
                    "'{}' is not inside the modules folder of this repository's Git directory",
                    clone.display()
                ));
            }
        }
    } else {
        // No link on the way: the folder git names is the one reached.
        let real_modules = std::fs::canonicalize(modules)?;
        let inside = clone.strip_prefix(modules).unwrap_or(clone);
        if real_clone != real_modules.join(inside) || !real_clone.starts_with(&real_modules) {
            return refused(format!(
                "'{}' leads outside '{}' through a link",
                clone.display(),
                modules.display()
            ));
        }
        real_modules
    };
    if !is_git_directory(&real_clone) {
        return Ok(None);
    }
    // Inside another clone (`a/modules/b` is in the clone of `a`): that one's, not this one's.
    let mut above = real_clone.parent();
    while let Some(dir) = above.filter(|dir| dir.starts_with(&real_modules) && *dir != real_modules)
    {
        if is_git_directory(dir) {
            return refused(format!(
                "'{}' is inside '{}', the clone of another submodule",
                clone.display(),
                dir.display()
            ));
        }
        above = dir.parent();
    }
    // Holding another known name's clone (`a/b/modules/c`, or `a/b` by an older git that put it
    // under the folder of `a`), or a Git directory beside its own folders.
    for other in settings.names.iter().filter(|other| other.as_str() != name) {
        let Ok(other_location) = location_in_same(location, other, settings) else {
            continue;
        };
        let Ok(real_other) = std::fs::canonicalize(&other_location) else {
            continue;
        };
        if real_other.starts_with(&real_clone) && is_git_directory(&real_other) {
            return refused(format!(
                "'{}' holds '{}', the clone of submodule '{other}'",
                clone.display(),
                other_location.display()
            ));
        }
    }
    const OWN_FOLDERS: [&str; 12] = [
        "objects",
        "refs",
        "logs",
        "hooks",
        "info",
        "modules",
        "worktrees",
        "lfs",
        "rr-cache",
        "branches",
        "remotes",
        "reftable",
    ];
    if let Ok(entries) = std::fs::read_dir(&real_clone) {
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            if OWN_FOLDERS
                .iter()
                .any(|own| file_name == std::ffi::OsStr::new(own))
                || !entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                continue;
            }
            match git_directory_below(&entry.path()) {
                Ok(None) => {}
                Ok(Some(found)) => {
                    return refused(format!(
                        "'{}' holds '{}', the clone of another submodule",
                        clone.display(),
                        found.display()
                    ));
                }
                Err(()) => {
                    return refused(format!(
                        "'{}' holds a folder too large to check for another submodule's clone \
                         ('{}')",
                        clone.display(),
                        entry.path().display()
                    ));
                }
            }
        }
    }
    Ok(Some(clone.clone()))
}

/// A Git directory at `dir` or below it, not through links, a few levels down: a folder of a
/// clone that is none of git's own can only hold another one (a clone whose name nobody knows any
/// more, under the folder of a name above it). `Err` past the folders looked at, for a folder
/// too large to tell: the clone is then not deleted.
fn git_directory_below(dir: &Path) -> Result<Option<PathBuf>, ()> {
    const DEEPEST: usize = 8;
    const MOST_FOLDERS: usize = 2_000;
    let mut todo = vec![(dir.to_path_buf(), 0)];
    let mut looked = 0;
    while let Some((folder, depth)) = todo.pop() {
        if is_git_directory(&folder) {
            return Ok(Some(folder));
        }
        looked += 1;
        if looked > MOST_FOLDERS {
            return Err(());
        }
        if depth >= DEEPEST {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                todo.push((entry.path(), depth + 1));
            }
        }
    }
    Ok(None)
}

/// Where the clone of `other` is, beside the one at `location`: in the same `modules` folder.
fn location_in_same(
    location: &CloneLocation,
    other: &str,
    settings: &CloneSettings,
) -> AppResult<PathBuf> {
    location_in(
        &location.top.to_string_lossy(),
        &location.modules,
        other,
        settings,
    )
    .map(|location| location.dir)
}

/// Why `path` (with its `meta`, not following a link) is not a folder to delete.
fn not_a_folder(path: &Path, meta: &std::fs::Metadata) -> String {
    if meta.file_type().is_symlink() {
        format!("'{}' is a link, not a folder", path.display())
    } else {
        format!("'{}' is not a folder", path.display())
    }
}
/// Removes the submodule at `path` from the repository: `git submodule deinit -f`, then
/// `git rm -f`, which deletes its folder, takes it out of `.gitmodules` and stages both, to
/// commit; its settings in `.gitmodules` and `.git/config` go too, whatever its name and
/// whether it was ever checked out ([`remove_submodule_settings`]), unless another worktree has
/// a submodule of that name checked out. Its clone in the Git directory
/// ([`submodule_clone_to_delete`], `.git/modules/<name>`, where `deinit` also moves a `.git`
/// folder the submodule holds) is kept, as git keeps it, so checking out an older commit brings it
/// back; `remove_clone` deletes it too (to the bin when discards go there), with any commit only
/// it had. A clone that cannot be deleted safely, or `.gitmodules` with changes not staged,
/// refuses the whole deletion, before anything is done.
pub fn delete_submodule(root: &str, path: &str, name: &str, remove_clone: bool) -> AppResult<()> {
    not_an_option(path, "submodule path")?;
    // Found before `deinit`, which leaves a clone where it is and moves a `.git` folder there.
    let clone = if remove_clone {
        submodule_clone_to_delete(root, path, name)?
    } else {
        None
    };
    // They would lose their repository: their index, their commits and their branches.
    if let Some(clone) = &clone {
        let its_own = Path::new(root).join(path).join(".git");
        let dir = if clone.moved_there {
            &its_own
        } else {
            &clone.dir
        };
        if let Some(worktree) = super::worktree_loss::linked_worktrees_of(dir).first() {
            return Err(AppError::Refused(format!(
                "Submodule '{path}' was not deleted: the worktree at {} is linked to its clone, and \
                 would lose its repository. Remove that worktree first, or keep the clone.",
                worktree.display()
            )));
        }
    }
    let sub = Path::new(root).join(path);
    let initialized = sub.join(".git").exists();
    // `git rm` refuses a submodule while `.gitmodules` has changes not staged, after `deinit -f`
    // has emptied its folder: refused before anything is done.
    if Path::new(root).join(".gitmodules").is_file()
        && !git_exec(root, &["diff", "--name-only", "--", ".gitmodules"])?
            .trim()
            .is_empty()
    {
        return Err(AppError::Refused(format!(
            "Submodule '{path}' was not deleted: .gitmodules has changes that are not staged, \
             which git rm would refuse after its folder is emptied. Stage or discard them first."
        )));
    }
    // Literal (`deinit_submodule`, `remove_submodule_entry`): `deinit -f` and `rm -f` of `lib[1]`
    // as a pattern also took `lib1` and its work.
    // Not checked out, what its folder holds is deleted by `git rm -f`: in the bin first when
    // discards go there, as its confirmation said (code review 2026-12-01, C4).
    // Checked out, what `deinit -f` deletes for good goes there first too (code review
    // 2026-12-01b, M2; Matteo, 2026-12-01).
    let nothing_done = format!("Submodule '{path}' was not deleted");
    // `deinit` empties the folder with no look at the index's lock, which stops the `rm` after it.
    super::working_tree_guard::refuse_over_a_lock(root, &nothing_done, "its folder is emptied")?;
    let binned = if initialized {
        super::working_tree_guard::absorb_git_dirs(root, path)?;
        bin_work_deinit_deletes(root, path, true, &nothing_done)?
    } else {
        bin_not_checked_out(root, path, &nothing_done)?
    };
    if initialized {
        super::working_tree_guard::deinit_submodule(root, path, true)
            .map_err(|error| after_binning(&binned, error))?;
    }
    super::working_tree_guard::remove_submodule_entry(root, path).map_err(|error| {
        if !initialized || !binned.is_empty() {
            return after_binning(&binned, error);
        }
        AppError::PartlyDone(format!(
            "The folder of submodule '{path}' was emptied, but then: {}. Delete it again to finish.",
            git_message(&error).trim().trim_end_matches('.')
        ))
    })?;
    // What git leaves of it: `git rm` keeps the section of `.gitmodules` of a name with `]`
    // (`lib[1]`), and `deinit` its settings in `.git/config`; a submodule never checked out had
    // no `deinit`, and may have them from `git submodule init`. Taken out, `.gitmodules` staged
    // as `git rm` stages it. `.git/config` is shared by the worktrees: the settings of one never
    // checked out here stay while another worktree has it checked out, which needs them.
    let settings_left = |error: AppError| {
        AppError::General(format!(
            "Removed the submodule, but its settings could not be taken out: {}",
            git_message(&error).trim()
        ))
    };
    if remove_submodule_settings(root, Some(".gitmodules"), name).map_err(settings_left)? {
        git_exec(root, &["add", "--", ".gitmodules"]).map_err(settings_left)?;
    }
    if initialized || !checked_out_in_another_worktree(root, name) {
        remove_submodule_settings(root, None, name).map_err(settings_left)?;
    }
    if let Some(SubmoduleClone { dir, moved_there }) = clone {
        // The history `deinit` moved there: deleted only when it is a clone of its own there now,
        // with the same checks as one that was there before.
        let clone = if moved_there {
            let settings = CloneSettings::read(root);
            let location = clone_location(root, name, &settings)?.map(|location| CloneLocation {
                dir: dir.clone(),
                ..location
            });
            let found = match location {
                Some(location) => existing_clone(name, &settings, &location),
                None => Ok(None),
            };
            match found {
                Ok(Some(found)) => found,
                Ok(None) => {
                    return Err(AppError::General(format!(
                        "Removed the submodule, but its history was not found in '{}' to delete \
                         (git did not move it there)",
                        dir.display()
                    )));
                }
                Err(error) => {
                    return Err(AppError::General(format!(
                        "Removed the submodule, but its history in '{}' was kept: {}",
                        dir.display(),
                        git_message(&error).trim()
                    )));
                }
            }
        } else {
            dir
        };
        if crate::trash::discards_go_to_trash() {
            super::working_tree_guard::bin_submodule_clone(&clone).map_err(|e| {
                AppError::General(format!(
                    "Removed the submodule, but its clone could not be moved to the {}: {e}",
                    crate::trash::bin_name()
                ))
            })?;
        } else {
            remove_git_dir(&clone)?;
        }
    }
    Ok(())
}

/// Whether another working tree of the repository at `root` has the submodule named `name`
/// checked out, at the path its own `.gitmodules` gives that name (a branch that moved it keeps
/// its name: the settings in the shared `.git/config` are the name's, code review 2026-11-26,
/// B10). Without linked worktrees no git is started; otherwise one `git worktree list`, and each
/// other worktree's `.gitmodules` read in process when it can. One that can't be listed counts as
/// checked out there: its settings stay.
fn checked_out_in_another_worktree(root: &str, name: &str) -> bool {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return true;
    };
    let linked = std::fs::read_dir(dirs.common_dir.join("worktrees"))
        .is_ok_and(|mut entries| entries.next().is_some());
    if dirs.git_dir == dirs.common_dir && !linked {
        return false;
    }
    let Ok(listing) = crate::repo::worktree_listing(|| crate::repo::worktree_list_with_git(root))
    else {
        return true;
    };
    let here = std::fs::canonicalize(root).ok();
    crate::git::parse::parse_worktrees(&listing, root)
        .into_iter()
        .map(|worktree| PathBuf::from(worktree.path))
        .filter(|worktree| std::fs::canonicalize(worktree).ok() != here)
        .any(|worktree| {
            // One whose `.gitmodules` can't be read (in conflict there) counts as checked out.
            let Some(declared) =
                crate::git::parse::gitmodules_listing(&worktree.to_string_lossy(), false)
            else {
                return worktree.join(".gitmodules").exists();
            };
            crate::git::parse::config_z_entries(&declared)
                .filter(|(key, _)| submodule_key(key) == Some((name, "path")))
                .any(|(_, path)| {
                    crate::git::parse::is_path_inside(path)
                        && worktree.join(path).join(".git").exists()
                })
        })
}

/// Takes every setting of the submodule named `name` out of a configuration file of the
/// repository at `root`: `file` (`.gitmodules`), or its own `.git/config` with `None`. One
/// variable at a time (`git config --unset-all`): `git config --remove-section`, which `git rm`
/// and `git submodule deinit` use, finds no section for a name with `]` and leaves it whole
/// (code review 2026-11-25, phase 3). git drops the section's header with its last variable.
/// Whether any was taken out. One `git config --list`, and one `--unset-all` per variable left
/// (none once git took the section out).
fn remove_submodule_settings(root: &str, file: Option<&str>, name: &str) -> AppResult<bool> {
    let mut source = vec!["config"];
    match file {
        // Not through a link: `git config --file` would write where it leads.
        Some(file)
            if !std::fs::symlink_metadata(Path::new(root).join(file))
                .is_ok_and(|meta| meta.is_file()) =>
        {
            return Ok(false);
        }
        Some(file) => source.extend(["--file", file]),
        None => source.push("--local"),
    }
    let mut list = source.clone();
    list.extend(["-z", "--name-only", "--list"]);
    // As git prints them: the section and the variable in lowercase, the name as written.
    let mut keys: Vec<String> = git_exec(root, &list)?
        .split('\0')
        .filter(|key| {
            key.strip_prefix("submodule.")
                .and_then(|rest| rest.rsplit_once('.'))
                .is_some_and(|(of, _)| of == name)
        })
        .map(str::to_string)
        .collect();
    keys.sort_unstable();
    keys.dedup();
    for key in &keys {
        let mut unset = source.clone();
        unset.extend(["--unset-all", key.as_str()]);
        git_exec(root, &unset)?;
    }
    Ok(!keys.is_empty())
}

/// Deletes a Git directory. Git writes its objects read-only, which Windows refuses to delete:
/// they are made writable first there.
fn remove_git_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        fn writable(dir: &Path) -> std::io::Result<()> {
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    writable(&entry.path())?;
                } else if kind.is_file() {
                    let mut permissions = entry.metadata()?.permissions();
                    if permissions.readonly() {
                        #[allow(clippy::permissions_set_readonly_false)]
                        permissions.set_readonly(false);
                        std::fs::set_permissions(entry.path(), permissions)?;
                    }
                }
            }
            Ok(())
        }
        writable(dir)?;
    }
    std::fs::remove_dir_all(dir)
}
