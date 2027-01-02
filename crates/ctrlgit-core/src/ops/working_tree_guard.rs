//! The one place that throws away or rewrites files of the working tree: every `git clean`,
//! every `git restore` and `git checkout -- <paths>` of a discard or a restore, the stash that
//! cleans the untracked files (the checkout's autostash) and the moves to the bin go through here
//! (code review 2026-11-26, section 12, step 1 of the restructuring; decided by Matteo on
//! 2026-11-27). Each protection used to live in the action that needed it, and every review found
//! the action that skipped one; here a [`Guard`] reads once what the action must keep and every
//! command it runs gets the arguments that keep it:
//!
//! - the repositories `git clean -fd` deletes although CtrlGit never deletes a repository
//!   (decided by Matteo on 2026-11-26 and 2026-11-27): a folder whose `.git` git does not open
//!   (a broken or half-copied clone, a worktree whose record was pruned) and a bare repository
//!   (a local remote): kept out of the clean (`-e`, [`clean_batches`]) and of the bin, and named
//!   ([`KeptRepository`]); the valid ones `clean` keeps by itself are named too, as read before
//!   it runs ([`Guard::nested_repositories`]);
//! - the files marked *Assume Unchanged*: `git diff` and `git status` never list them, but
//!   `restore` and `checkout` of a folder or of `.` overwrite them (code review 2026-11-26, C4):
//!   left out of those commands (`:(exclude,literal)`, [`Guard::restore`]);
//! - the ignored files, which `git clean` keeps: never in the bin, and the walk for repositories
//!   does not go into an ignored folder (B2);
//! - the submodules, never recursed into (`--no-recurse-submodules`);
//! - what stands where a restore writes a tracked file, which git deletes with no word and `git
//!   status` does not show: a folder where a file goes (with a repository in it, its history), a
//!   file or a link where a folder goes (code review 2026-11-26, section 13, R1 and R2): with a
//!   repository inside it stays and is named; otherwise it goes to the bin first and is named,
//!   and with the bin off it stays and is named ([`in_the_way`], [`Guard::plan_discarding`]);
//! - a name that is not UTF-8, which CtrlGit can't hand to git nor to the bin: refused before
//!   anything is touched (R6, R7);
//! - another git at work (its `index.lock`): refused before the bin takes anything, and an error
//!   of git once the bin took files says they are there (R3, [`Guard::finish`]).
//!
//! Every guarded action reads first and acts after (the restructuring's phase 2,
//! `docs/reviews/PIANO_RISTRUTTURAZIONE_PASSI_2_4.md`): [`Guard::plan_discarding`] and
//! [`Guard::plan_a_restore`] read all of the above, and what goes, before the first command that
//! changes anything, and change nothing; [`Guard::preview`] is that read
//! ([`super::working_tree_preview`], which a confirmation shows); the action checks it against
//! what its confirmation showed ([`Guard::check_asked`]), then the bin takes what it read
//! ([`Guard::bin_planned`]) and git runs; the final message comes from the same read.
//!
//! A test (`tests/working_tree_rewrites.rs`) reads the sources of the crate and fails when one of
//! these commands is written anywhere else, but in the exceptions it lists with their reasons.

use super::index::{
    DiskReadAs, ReadAs, command_line_batches, command_line_budget, first_not_utf8,
    git_exec_named_paths, git_exec_paths, git_exec_pathspecs, literal_pathspecs, nul_separated,
    refuse_names_not_utf8,
};
use super::working_tree_preview::{KeptPath, KeptWhy, WorkingTreePreview};
// Git's `is_git_directory`, the rule git checks before it takes a `.git` for a repository: one
// rule for the trust check, the folder git runs in and the guard, so that what the guard keeps is
// what git keeps (counter-review of the merge of review 2026-12-01, F1: the guard's own copy did
// not ask for the search permission on `objects` and `refs`, so a repository git deletes went
// unnamed).
use super::*;
use crate::git::exec::git_directory;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Given to every `restore` and `checkout` that discards or restores: with `submodule.recurse=true`
/// git would force each submodule back to the commit recorded (`read-tree --reset` inside it),
/// throwing away the uncommitted work there with nothing in the bin. A submodule at another
/// commit is moved back by `put_back_discarded_submodules_in`, only when that costs none of its work.
pub(crate) const NO_RECURSE_SUBMODULES: &str = "--no-recurse-submodules";

/// A folder holding a repository that `git clean -fd` would delete with all its history, kept
/// out of the clean and of the bin, and named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeptRepository {
    /// From the top of the working tree, ending in `/`.
    pub path: String,
    /// A bare repository (no `.git`: the folder is the Git directory), not a broken one.
    pub bare: bool,
}

/// How a [`Guard`] rewrites tracked files.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Restore<'a> {
    /// `git restore --worktree`: back to the index, which stays as it is.
    Worktree,
    /// [`Restore::Worktree`] with `--ignore-unmerged`: a file in conflict stays as it is.
    WorktreeKeepingConflicts,
    /// `git restore --source=<rev> --staged --worktree`: back to a revision, in the index too.
    From(&'a str),
    /// `git checkout -- <paths>`: the working tree as the index has it (after a `reset`).
    CheckoutIndex,
}

impl Restore<'_> {
    fn command(self) -> Vec<String> {
        let mut command = match self {
            Restore::Worktree => vec!["restore", NO_RECURSE_SUBMODULES, "--worktree"],
            Restore::WorktreeKeepingConflicts => vec![
                "restore",
                NO_RECURSE_SUBMODULES,
                "--worktree",
                "--ignore-unmerged",
            ],
            Restore::From(_) => vec!["restore", NO_RECURSE_SUBMODULES],
            Restore::CheckoutIndex => vec!["checkout", NO_RECURSE_SUBMODULES],
        }
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
        if let Restore::From(rev) = self {
            command.extend([
                format!("--source={rev}"),
                "--staged".into(),
                "--worktree".into(),
            ]);
        }
        command
    }
}

/// How a [`Guard`] deletes untracked files.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Clean {
    /// `git clean -fd`: files and folders, the ignored ones and the repositories kept.
    Untracked,
    /// `git clean -f`: the files named, no folder.
    Files,
    /// `git clean -f -x`: the files named, an ignored one too (one added with `git add -f`).
    FilesEvenIgnored,
}

impl Clean {
    fn command(self) -> &'static [&'static str] {
        match self {
            Clean::Untracked => &["clean", "-fd"],
            Clean::Files => &["clean", "-f"],
            Clean::FilesEvenIgnored => &["clean", "-f", "-x"],
        }
    }
}

/// What a discard restores, for [`Guard::plan_discarding`].
pub(crate) struct Tracked<'a> {
    /// The pathspecs restored (`:(literal)` ones, or `.`).
    pub pathspecs: &'a [String],
    /// What they go back to: `Some("HEAD")`, or the index (`None`).
    pub base: Option<&'a str>,
    /// Files of the index (and of `HEAD`) under them, sorted, when the caller read them: a pathspec
    /// that is one of them is looked at on disk, with no git process.
    pub files: &'a [String],
    /// Of `files`, those only `HEAD` has (a deletion staged), sorted: one given exactly that is
    /// still a file on disk is written over by the restore to `HEAD`
    /// ([`WorkingTreePreview::written_over`]), which the bin off does not diff.
    pub only_in_head: &'a [String],
    /// The gitlinks among `files`: their folder is no file in the way.
    pub gitlinks: &'a BTreeSet<String>,
    /// What the restore does with a file in conflict.
    pub conflicts: Conflicts,
    /// Whether git writes over a file marked *Skip Worktree* under the pathspecs whose index
    /// version is not `base`'s: `git restore --source=HEAD --staged --worktree` does (a discard
    /// of files), `git reset` then `git checkout -- .` does not (*Discard all changes*), and a
    /// restore from the index has nothing to write there.
    pub writes_skip_worktree: bool,
}

/// What a restore does with a file in conflict, for [`Tracked::conflicts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Conflicts {
    /// Restored from a commit (`--source=HEAD`): to the bin first, as any changed file.
    Restored,
    /// `git restore --worktree` refuses one: the discard is refused before anything is touched
    /// (code review 2026-11-26, section 13, R8).
    Refused,
    /// Left as it is (`--ignore-unmerged`): never to the bin.
    Kept,
}

/// What stood in the way of a file the restore writes and stays, named at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Blocked {
    pub(crate) way: InTheWay,
    /// A folder holding a repository (any: CtrlGit never deletes one), not only the bin off.
    pub(crate) repository: bool,
}

/// What one discard, restore or put back keeps, read once, and the commands that keep it. Made
/// for one action and dropped with it.
pub(crate) struct Guard<'r> {
    root: &'r str,
    /// Whether what goes is moved to the bin first, read once as the action begins: the setting may
    /// change while it runs, and a plan made with the bin off is no answer to a question asked with it
    /// on (a conflict's file never compared with the side chosen passed for it, and the other side was
    /// staged).
    bin: bool,
    /// The files of [`Guard::plan_conflict_files`] were compared with their versions: those it does not
    /// send to the bin hold one.
    compared: bool,
    /// Names git gave as they are ([`Guard::names_from_git`]).
    names_from_git: HashSet<String>,
    /// The repositories `git clean` would delete ([`Guard::keep_repositories_under`]).
    kept: Vec<KeptRepository>,
    /// The files marked *Assume Unchanged*, read the first time a folder or `.` is rewritten.
    assumed: Option<BTreeSet<String>>,
    /// Whether the bin took anything ([`Guard::bin_planned`]).
    binned: bool,
    /// What stood in the way of a file the restore writes and stays ([`in_the_way`]).
    blocked: Vec<Blocked>,
    /// What stood in the way of a file the restore writes and went to the bin first, as named
    /// (a folder ending in `/`).
    aside: Vec<String>,
    /// Whether what stands in the way was looked at for every path of the restore
    /// ([`Guard::plan_discarding`], [`Guard::plan_a_restore`]); a restore not told so looks
    /// at the paths it is given exactly itself, and keeps out what it finds.
    looked: bool,
    /// Whether a restore changed anything: it ran a command on a path that reaches what it
    /// changes ([`Guard::reaching`]).
    restored: bool,
    /// Of the paths of the restore [`Guard::plan_discarding`] read (as `plain` gives them, without
    /// a `/` at the end, `.` for the whole tree), those under which it changes something: a file
    /// the diff lists, one it writes back, a file given exactly, one marked *Assume Unchanged*
    /// whose staged change goes, none of them kept or in the way. `None` without a plan: a
    /// restore that runs then counts as one that changed something. A folder holding only what
    /// stays, or a submodule, changes nothing (class 8 of the generator: "Discarded the other
    /// changes" when nothing was).
    reaching: Option<HashSet<String>>,
    /// Of `aside`, the files the repository's ignore rules ignore, where git puts back a folder:
    /// no list of changes ever shows them ([`WorkingTreePreview::aside_ignored`]).
    aside_ignored: Vec<String>,
    /// Whether a folder with a `.git` is a gitlink of the index, asked once each (R9).
    gitlinks: HashMap<String, bool>,
    /// The files marked *Skip Worktree* (not by a sparse checkout), read with `assumed`.
    skipped: Option<BTreeSet<String>>,
    /// What the action throws away or writes over, as read before its first command
    /// ([`Guard::plan_discarding`], [`Guard::plan_a_restore`]): a folder ends in `/`.
    lost: BTreeSet<String>,
    /// What the bin takes before git runs ([`Guard::bin_planned`]), as it is handed it.
    to_bin: Vec<String>,
    /// Of `lost`, the files whose deletion is staged but that are still in the folder, which a
    /// restore to `HEAD` writes over ([`WorkingTreePreview::written_over`]).
    written_over: Vec<String>,
    /// The staged versions the action throws away that no commit and no file on disk holds
    /// ([`WorkingTreePreview::lost_staged`]); a Hard Reset's only.
    lost_staged: Vec<String>,
    /// The files marked *Assume Unchanged* with a staged change under a folder restored to
    /// `HEAD`: a `git reset` rewrites their index entries and drops the mark, which
    /// [`Guard::mark_assumed_again`] puts back.
    assumed_staged: Vec<String>,
    /// Of `assumed_staged`, the files the index adds (`HEAD` has none): the reset takes them out
    /// of the index, where no mark can go back on.
    assumed_added: HashSet<String>,
    /// What else the action reaches and leaves, said by its preview: nested repositories the
    /// clean keeps, files marked *Assume Unchanged* or *Skip Worktree*, ignored files,
    /// conflicts, submodules.
    also_kept: Vec<KeptPath>,
    /// Folders given to a restore whose every file of the index is marked *Skip Worktree* and
    /// left as it is: `git restore` leaves such files out and refuses a pathspec that then
    /// matches nothing ("did not match any file(s) known to git"), after writing the rest (the
    /// invariant generator's class 4). Kept out of the restore, as the question said
    /// ([`Guard::restore`]).
    left_out_folders: HashSet<String>,
    /// What a Hard Reset's git writes or deletes on disk (the paths where the index or the disk
    /// differs from the commit, and what stands in the way), read on Windows only: a file another
    /// program holds open among them refuses the reset before anything ([`refuse_held_open`]).
    written_by_git: Vec<String>,
    /// The untracked files and folders of the whole tree, read once for the action
    /// ([`untracked_of_the_whole_tree`]).
    whole_listing: Option<Vec<String>>,
    /// The files of each untracked folder the clean takes whole, as the walk of the plan read
    /// them ([`UntrackedListing::inside`]): [`Guard::preview`] names them.
    folder_files: HashMap<String, Vec<String>>,
    /// The last words of a `post-checkout` hook that failed after git had put the files back: git
    /// runs it for a restore too, and exits with its code (FORGEHOOKS-4).
    hook_said: Option<Vec<String>>,
    /// Whether the bin takes every file the discard deletes, as [`Guard::plan_discarding`] read
    /// them: git then cleans nothing after it ([`Guard::clean_last`]).
    bin_cleans: bool,
    /// The files and folders the discard deletes, as [`Guard::plan_discarding`] read them, for the
    /// folders they leave empty.
    deleted: Vec<String>,
    /// The folders the discard cleans whole (`""` for the whole tree, else ending in `/`): one
    /// left empty in them goes too, as `git clean -fd` takes it; not the folder of a file given
    /// by itself.
    cleaned_folders: Vec<String>,
    /// Whether a clean before the restore deleted anything ([`Guard::clean_first`]), which an
    /// error after it says.
    cleaned: bool,
    /// The clean [`Guard::clean_first`] left for the end ([`Guard::clean_last`]).
    clean_after: Option<(Clean, Vec<String>)>,
    /// The files saved after the plan read them, while the bin took the others, that the discard
    /// leaves as they are ([`Guard::look_for_saves`]).
    saved: Vec<String>,
    /// Every path the plan of a discard found differing: what it left there on purpose is no save.
    known: HashSet<String>,
    /// The tracked files the plan of a discard read as deleted, which git puts back, and the submodules
    /// whose folder was missing (`true`), which it makes again.
    deleted_when_read: Vec<(String, bool)>,
    /// What stands where a Hard Reset might write, and stays: git writes nothing there, or leaves it.
    stays_in_the_way: HashSet<String>,
    /// What was at each path given exactly before the plan read anything: of those the bin does not take, a
    /// file there was as committed, one missing deleted.
    before: HashMap<String, Option<FileStamp>>,
    /// The files with work no commit holds a restore replaces, as [`Guard::plan_a_restore`] read them.
    replaced: Vec<String>,
    /// What a Hard Reset writes over and `git diff` does not list, or lists and knows: each path with
    /// what the plan read there and leaves on purpose, `None` for anything else, once the bin took its files ([`Guard::saved_since_the_plan`]).
    watched: HashMap<String, Option<FileStamp>>,
    /// The paths a Hard Reset writes, and whether each is a gitlink: what stands in their way.
    written_to: Vec<(String, bool)>,
}

/// The size, the time and the kind of what is at a path.
type FileStamp = (crate::git::gitdir::FileStamp, bool);

fn stamp_at(root: &str, path: &str) -> Option<FileStamp> {
    let meta = std::fs::symlink_metadata(Path::new(root).join(path)).ok()?;
    Some((crate::git::gitdir::stamp_of(&meta), meta.is_dir()))
}

impl<'r> Guard<'r> {
    pub(crate) fn new(root: &'r str) -> Self {
        Self {
            root,
            bin: crate::trash::discards_go_to_trash(),
            compared: false,
            names_from_git: HashSet::new(),
            kept: Vec::new(),
            assumed: None,
            binned: false,
            blocked: Vec::new(),
            aside: Vec::new(),
            looked: false,
            restored: false,
            reaching: None,
            aside_ignored: Vec::new(),
            gitlinks: HashMap::new(),
            skipped: None,
            lost: BTreeSet::new(),
            to_bin: Vec::new(),
            written_over: Vec::new(),
            lost_staged: Vec::new(),
            assumed_staged: Vec::new(),
            assumed_added: HashSet::new(),
            also_kept: Vec::new(),
            left_out_folders: HashSet::new(),
            written_by_git: Vec::new(),
            whole_listing: None,
            folder_files: HashMap::new(),
            hook_said: None,
            bin_cleans: false,
            deleted: Vec::new(),
            cleaned_folders: Vec::new(),
            cleaned: false,
            clean_after: None,
            saved: Vec::new(),
            known: HashSet::new(),
            replaced: Vec::new(),
            watched: HashMap::new(),
            before: HashMap::new(),
            deleted_when_read: Vec::new(),
            stays_in_the_way: HashSet::new(),
            written_to: Vec::new(),
        }
    }

    /// Finds the repositories in the untracked folders under `pathspecs` (`:(literal)` ones, `.`
    /// for the whole tree) that `git clean -fd` would delete ([`kept_repositories`]); every
    /// clean and move to the bin after this keeps them out. Read when the folders are untracked:
    /// after a `reset` for those whose files it took out of the index.
    pub(crate) fn keep_repositories_under(&mut self, pathspecs: &[String]) -> AppResult<()> {
        for found in kept_repositories_with(self.root, pathspecs, &mut self.whole_listing)? {
            if !self.kept.contains(&found) {
                self.kept.push(found);
            }
        }
        self.kept.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(())
    }

    /// Finds the repositories `git clean` would delete that hold one of `files` (paths from the
    /// top, files of the index): a file of a broken repository's folder staged with `git add -A`
    /// (which takes its files, not its `.git`) is in no untracked folder before the `reset` that
    /// unstages it, and a discard must not put it in the bin nor delete it. A bare repository
    /// committed as files (a test fixture, `testrepo.git/`: its `HEAD` is a file of `HEAD`) is
    /// files of this repository, not one to keep (code review 2026-11-26, section 13, R5). Three
    /// looks at the disk at most per folder above those files, each folder once; one `git
    /// cat-file` only when a bare repository is found. Nothing without files.
    pub(crate) fn keep_repositories_holding(&mut self, files: &[String]) -> AppResult<()> {
        for kept in repositories_holding(self.root, files)? {
            if !self.kept.contains(&kept) {
                self.kept.push(kept);
            }
        }
        self.kept.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(())
    }

    /// Keeps the folders of `gitlinks` (paths from the top: gitlinks of the index at a path
    /// where `HEAD` has none, a submodule added or moved with `git mv`) whose `.git` git does not
    /// open. A discard back to `HEAD` takes such a gitlink out of the index, and its folder,
    /// untracked from then on, holds what `git clean -fd` deletes (git takes it for no
    /// repository): its files were in no row nor in the bin (the invariant generator's class 12).
    /// Kept and named as every broken repository among the untracked files. A `stat` and a read
    /// of a small file per gitlink.
    pub(crate) fn keep_gitlinks_git_would_delete(&mut self, gitlinks: &[String]) {
        for gitlink in gitlinks {
            let dir = Path::new(self.root).join(gitlink);
            if std::fs::symlink_metadata(dir.join(".git")).is_err()
                || git_keeps_as_a_repository(&dir)
            {
                continue;
            }
            let kept = KeptRepository {
                path: format!("{gitlink}/"),
                bare: false,
            };
            if !self.kept.contains(&kept) {
                self.kept.push(kept);
            }
        }
        self.kept.sort_by(|a, b| a.path.cmp(&b.path));
    }

    /// Whether `path` (from the top) is in a kept repository.
    fn in_kept(&self, path: &str) -> bool {
        self.kept
            .iter()
            .any(|kept| path.starts_with(kept.path.as_str()) || kept.path == format!("{path}/"))
    }

    /// Whether `path` (from the top) is what stood in the way of a file the restore writes and
    /// stays, or under it: never rewritten, cleaned nor put in the bin.
    fn in_blocked(&self, path: &str) -> bool {
        let path = path.trim_end_matches('/');
        self.blocked.iter().any(|blocked| {
            let way = blocked.way.path();
            path == way
                || path
                    .strip_prefix(way)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    }

    /// Whether the discard leaves `path` (a row of the list, from the top) as it is: in a kept
    /// repository, or what stood in the way of a file the restore writes, or that file.
    pub(crate) fn leaves(&self, path: &str) -> bool {
        self.in_kept(path.trim_end_matches('/')) || self.in_blocked(path)
    }

    /// The repositories of their own in the untracked folders the clean reaches, which it keeps
    /// ([`untracked_listing`]), as read before it ran: paths ending in `/`.
    pub(crate) fn nested_repositories(&self) -> Vec<String> {
        self.also_kept
            .iter()
            .filter(|kept| matches!(kept.why, KeptWhy::Repository | KeptWhy::Worktree))
            .map(|kept| kept.path.clone())
            .collect()
    }

    /// The kept repositories ([`Guard::keep_repositories_under`]), as paths ending in `/`.
    pub(crate) fn kept_paths(&self) -> Vec<String> {
        self.kept.iter().map(|kept| kept.path.clone()).collect()
    }

    /// What every clean leaves out: [`Guard::kept_out_folders`], and the files that stood where
    /// git has a folder and stay (one staged as new is untracked once a `reset` took it out of
    /// the index, and a clean of `.` would delete it). A file has no `/` at its end.
    fn kept_out_of_clean(&self) -> Vec<String> {
        let mut kept = self.kept_out_folders();
        kept.extend(
            self.blocked
                .iter()
                .filter_map(|blocked| match &blocked.way {
                    InTheWay::File { at, .. } => Some(at.clone()),
                    InTheWay::Folder { .. } => None,
                }),
        );
        kept
    }

    /// The folders every clean and the bin leave out, ending in `/`: the kept repositories, and
    /// the folders that stood where a file goes and stay (once a `reset` took an added file out
    /// of the index, a clean of `.` would delete its folder).
    fn kept_out_folders(&self) -> Vec<String> {
        let mut folders = self.kept_paths();
        folders.extend(
            self.blocked
                .iter()
                .filter_map(|blocked| match &blocked.way {
                    InTheWay::Folder { file } => Some(format!("{file}/")),
                    InTheWay::File { .. } => None,
                }),
        );
        folders
    }

    /// The sentence that names the kept repositories and says why they stayed, `None` without
    /// any ([`kept_repositories_sentence`]).
    pub(crate) fn kept_note(&self) -> Option<String> {
        kept_repositories_sentence(&self.kept)
    }

    /// Whether the bin took anything in this action.
    pub(crate) fn binned(&self) -> bool {
        self.binned
    }

    /// What stood in the way of a file the discard wrote and went to the bin first.
    pub(crate) fn aside(&self) -> &[String] {
        &self.aside
    }

    /// Whether a restore changed anything: a restore of paths all kept out runs nothing, and one
    /// of paths that hold only what stays (a folder where git has a file, a submodule) changes
    /// nothing ([`Guard::reaching`]).
    pub(crate) fn restored(&self) -> bool {
        self.restored
    }

    /// What a discard checks and reads before git or the bin touch anything (code review
    /// 2026-11-26, section 13; the restructuring's phase 2), for the `tracked` files it restores,
    /// the files of the index it takes out and deletes (`added`: before the first commit, all of
    /// them) and the untracked files under `untracked` that it cleans. Nothing changes here: the
    /// action asks [`Guard::preview`] for what it read, then [`Guard::bin_planned`] and git act.
    ///
    /// - a name git listed that is not UTF-8 (in the paths given, or among the files marked
    ///   *Assume Unchanged* a folder or `.` restores) is refused: CtrlGit can't hand it to git, to
    ///   leave it out or to name it (R6, R7);
    /// - with [`Conflicts::Refused`], a file in conflict refuses the discard (R8, read with the
    ///   bin on, where the bin would take it before git refused);
    /// - what stands where the restore writes a file ([`in_the_way`]: a folder where a file goes,
    ///   a file or a link where a folder goes) and the folders where an added file was (the clean
    ///   would take them): with a repository inside it stays, else it goes to the bin first, and
    ///   with the bin off it stays (R1, R2); what stays is kept out of every command and named
    ///   ([`Guard::say`]);
    /// - a clean whose exclusions do not fit on one command line is refused (R10);
    /// - what goes ([`Guard::preview`]): the files the restore replaces (one `git diff` of the
    ///   folders given; a file given exactly is named as it is), the files added, what stands in
    ///   the way and goes, and the untracked files and folders the clean deletes
    ///   ([`untracked_listing`]: not an ignored one, nothing of a repository); with the bin on all
    ///   of it is what the bin takes first, in one call ([`Guard::bin_planned`]).
    pub(crate) fn plan_discarding(
        &mut self,
        tracked: Option<Tracked<'_>>,
        added: Vec<String>,
        untracked: &[String],
        nothing_done: &str,
    ) -> AppResult<()> {
        let refused = |error: AppError| match error {
            AppError::GitError(message) => AppError::Refused(format!("{nothing_done}: {message}")),
            error => error,
        };
        refuse_names_not_utf8(self.root, untracked).map_err(refused)?;
        refuse_names_not_utf8(self.root, &added).map_err(refused)?;
        // Looked at once, before the bin: a name that holds `�` is on disk now, and not after it.
        self.names_from_git(untracked.iter().chain(&added));
        let bin = self.bin;
        // What the restore replaces: changed, added or of another type.
        let mut changed = Vec::new();
        let mut written: Vec<(String, bool)> = Vec::new();
        // The files given exactly: named as lost whatever they hold.
        let mut exact_files: Vec<String> = Vec::new();
        // The same, to look up (a selection of 20 000 files was looked through for each path).
        let mut exact_set: HashSet<String> = HashSet::new();
        let mut assumed_given = Vec::new();
        let mut written_over: Vec<String> = Vec::new();
        // Gitlinks at another commit (staged, for one marked Assume Unchanged).
        let mut gitlinks_moved: Vec<String> = Vec::new();
        // Of `changed`, the files `base` lacks (the index adds them).
        let mut added_by_index: HashSet<String> = HashSet::new();
        // The paths given that git has as folders.
        let mut folders_given: Vec<String> = Vec::new();
        if let Some(tracked) = &tracked {
            refuse_names_not_utf8(self.root, tracked.pathspecs).map_err(refused)?;
            self.names_from_git(tracked.pathspecs);
            // The gitlinks among the paths given are known: a folder with a `.git` among them
            // is not asked about again ([`Guard::covers_others`]).
            if bin {
                let given = tracked.pathspecs.iter();
                self.remember(
                    given
                        .map(|pathspec| plain(pathspec).trim_end_matches('/'))
                        .filter(|path| {
                            tracked
                                .files
                                .binary_search_by(|file| file.as_str().cmp(path))
                                .is_ok()
                        }),
                );
            }
            if !tracked.files.is_empty() {
                for pathspec in tracked.pathspecs {
                    let path = plain(pathspec).trim_end_matches('/');
                    self.gitlinks
                        .insert(path.to_string(), tracked.gitlinks.contains(path));
                }
            }
            let known = |path: &str| {
                tracked
                    .files
                    .binary_search_by(|file| file.as_str().cmp(path))
                    .is_ok()
            };
            let (exact, folders): (Vec<String>, Vec<String>) = tracked
                .pathspecs
                .iter()
                .cloned()
                .partition(|pathspec| known(plain(pathspec).trim_end_matches('/')));
            folders_given.extend(
                folders
                    .iter()
                    .map(|pathspec| plain(pathspec).trim_end_matches('/').to_string()),
            );
            for pathspec in tracked.pathspecs {
                let path = plain(pathspec).trim_end_matches('/');
                if tracked.gitlinks.contains(path) {
                    self.also_kept.push(KeptPath {
                        path: format!("{path}/"),
                        why: KeptWhy::Submodule,
                    });
                } else if known(path) {
                    exact_files.push(path.to_string());
                }
            }
            // With the bin on every path is diffed (the bin takes what changed); with it off
            // only the folders: a path given exactly is looked at on disk. But a gitlink of the
            // index given exactly is diffed against `base` too: a repository staged where `base`
            // has a file (`git add` of a clone made at a committed file's path) is a folder git
            // deletes to write the file back, which the index alone does not say (the
            // counter-review of phase 6 of the restructuring's residues).
            let gitlinks_given: Vec<String> = if bin || tracked.base.is_none() {
                Vec::new()
            } else {
                exact
                    .iter()
                    .filter(|pathspec| {
                        tracked
                            .gitlinks
                            .contains(plain(pathspec).trim_end_matches('/'))
                    })
                    .cloned()
                    .collect()
            };
            let folders_and_gitlinks: Vec<String>;
            let diffed: &[String] = if bin {
                tracked.pathspecs
            } else if gitlinks_given.is_empty() {
                &folders
            } else {
                folders_and_gitlinks = folders.iter().chain(&gitlinks_given).cloned().collect();
                &folders_and_gitlinks
            };
            if !bin {
                written.extend(exact.iter().map(|pathspec| {
                    let path = plain(pathspec).trim_end_matches('/').to_string();
                    let gitlink = tracked.gitlinks.contains(&path);
                    (path, gitlink)
                }));
                // A deletion staged given exactly, still a file on disk: written over (a `stat`
                // each, only for such a path).
                let root = self.root;
                written_over.extend(
                    exact
                        .iter()
                        .map(|pathspec| plain(pathspec).trim_end_matches('/'))
                        .filter(|path| {
                            tracked
                                .only_in_head
                                .binary_search_by(|f| f.as_str().cmp(path))
                                .is_ok()
                        })
                        .filter(|path| {
                            std::fs::symlink_metadata(Path::new(root).join(path))
                                .is_ok_and(|meta| !meta.is_dir())
                        })
                        .map(str::to_string),
                );
            }
            if !diffed.is_empty() {
                let diff = worktree_diff(self.root, tracked.base, diffed, false)?;
                if bin && tracked.conflicts == Conflicts::Refused && !diff.unmerged.is_empty() {
                    let names: Vec<&String> = diff.unmerged.iter().collect();
                    let (is, it) = if names.len() == 1 {
                        ("is", "it")
                    } else {
                        ("are", "them")
                    };
                    return Err(AppError::Refused(format!(
                        "{nothing_done}: {} {is} in conflict, and git does not restore a file in \
                         conflict from the index. Resolve the conflict, or discard {it} with the \
                         staged changes (back to the last commit).",
                        quoted_names(&names)
                    )));
                }
                written.extend(written_by(&diff, tracked.conflicts));
                // A gitlink of the index that `base` has as a file is no submodule kept, but a
                // repository where git writes a file: named once, as that ([`in_the_way`]).
                self.also_kept.retain(|kept| {
                    kept.why != KeptWhy::Submodule
                        || diff
                            .deleted
                            .binary_search_by(|file| {
                                file.as_str().cmp(kept.path.trim_end_matches('/'))
                            })
                            .is_err()
                });
                if bin {
                    // One deleted that is a file again is a save, whenever it came; a folder may stand there.
                    let root = self.root;
                    let a_folder = |path: &&String| Path::new(root).join(path).is_dir();
                    let gitlinks = diff.gitlinks_in_the_way.iter();
                    self.deleted_when_read =
                        (diff.deleted.iter().map(|path| (path.clone(), false)))
                            .chain(gitlinks.map(|path| (path.clone(), true)))
                            .collect();
                    self.known = [&diff.changed, &diff.unmerged]
                        .into_iter()
                        .flatten()
                        .chain(diff.deleted.iter().filter(a_folder))
                        .cloned()
                        .collect();
                }
                changed = diff.changed;
                added_by_index = diff.added.into_iter().collect();
                gitlinks_moved = diff.gitlinks_moved;
                // Deleted from the index but still a file or a link on disk (a deletion staged
                // with `git rm --cached`, an ignored `.env` say): the restore to `HEAD` writes
                // the committed version over it (the counter-review of the restructuring's
                // phase 2). A folder there is in the way instead.
                let root = self.root;
                let deleted_on_disk: Vec<String> = diff
                    .deleted
                    .iter()
                    .filter(|file| {
                        std::fs::symlink_metadata(Path::new(root).join(file))
                            .is_ok_and(|meta| !meta.is_dir())
                    })
                    .cloned()
                    .collect();
                changed.extend(deleted_on_disk.iter().cloned());
                written_over.extend(deleted_on_disk);
                match tracked.conflicts {
                    Conflicts::Restored => changed.extend(diff.unmerged.iter().cloned()),
                    Conflicts::Refused => changed.retain(|file| !diff.unmerged.contains(file)),
                    Conflicts::Kept => {
                        changed.retain(|file| !diff.unmerged.contains(file));
                        self.also_kept
                            .extend(diff.unmerged.iter().map(|file| KeptPath {
                                path: file.clone(),
                                why: KeptWhy::Conflict,
                            }));
                    }
                }
            }
            self.refuse_assumed_not_utf8(&folders, nothing_done)?;
            // A file git lists by a name that is not UTF-8 (read with `�`) can't be looked at
            // for what stands in its way, nor kept out of the restore.
            let names = written.iter().map(|(file, _)| file.as_str());
            if let Some(file) = first_not_utf8(self.root, names)? {
                return Err(AppError::Refused(format!(
                    "{nothing_done}: '{file}' has a name that is not valid UTF-8, which CtrlGit \
                     can't hand to git, and putting it back could delete what stands there now. \
                     Rename it, then try again."
                )));
            }
            // A file marked Assume Unchanged or Skip Worktree under a folder restored is left
            // out of the restore (C4), git's skips the second: never lost nor to the bin, though
            // a staged change of it lists it in the diff (counter-review of phase 2: the bin took
            // it and nothing put it back).
            let marked = self.keep_marked_under(&folders)?;
            exact_set = exact_files.iter().cloned().collect();
            // Of those, the ones marked Assume Unchanged the diff lists have a staged change (git
            // takes their working tree for the index's): a `git reset` drops their mark (the
            // screen tests of 2026-12-01), which goes back on after it. No read of its own.
            // A file the index adds is no longer in it after the reset (it goes, as added). A
            // gitlink marked so with a staged commit too (code review 2026-12-01b, B1): the diff
            // lists it at the index's commit, which the reset takes back.
            if tracked.base.is_some()
                && let Some(assumed) = &self.assumed
            {
                let added_set: HashSet<&str> = added.iter().map(String::as_str).collect();
                self.assumed_staged = changed
                    .iter()
                    .chain(&gitlinks_moved)
                    .filter(|file| {
                        marked.contains(*file)
                            && assumed.contains(*file)
                            && !exact_set.contains(*file)
                            && !added_set.contains(file.as_str())
                    })
                    .cloned()
                    .collect();
                self.assumed_added = self
                    .assumed_staged
                    .iter()
                    .filter(|file| added_by_index.contains(*file))
                    .cloned()
                    .collect();
            }
            // Of those, the ones marked Skip Worktree alone the diff lists with a staged change:
            // `git restore --source=HEAD` leaves such a file out only while `HEAD`'s version is
            // the index's, and writes over it otherwise (the counter-review of 02/12/2026: named
            // as kept, it was written over and not binned). They go as any changed file, when
            // they are on disk. One marked Assume Unchanged too is kept out of the restore by
            // name; one the index adds, which `HEAD` lacks, git keeps in the index and on disk.
            let written_skipped: HashSet<String> =
                match (tracked.writes_skip_worktree, &self.skipped) {
                    (true, Some(skipped)) => {
                        let assumed = self.assumed.as_ref();
                        changed
                            .iter()
                            .filter(|file| {
                                marked.contains(*file)
                                    && skipped.contains(*file)
                                    && !assumed.is_some_and(|assumed| assumed.contains(*file))
                                    && !added_by_index.contains(*file)
                                    && std::fs::symlink_metadata(Path::new(self.root).join(file))
                                        .is_ok_and(|meta| !meta.is_dir())
                            })
                            .cloned()
                            .collect()
                    }
                    _ => HashSet::new(),
                };
            self.also_kept.retain(|kept| {
                kept.why != KeptWhy::SkipWorktree || !written_skipped.contains(&kept.path)
            });
            // A folder whose files of the index are all marked Skip Worktree, and where git
            // writes nothing (no file of it in the diff, a staged change of a marked file
            // included but a marked file the index adds, no file only `base` has): git's pathspec would match nothing and refuse
            // the command after writing the rest. It goes out of the restore; its files are named
            // kept already. Anything git would write there keeps it in, as before.
            // So with a file that stands where such a folder was, those a sparse checkout leaves out
            // among them, which the read of the marks passes over: git is asked, only then.
            // No `/` at the end (a folder's row): with one, a file is found nowhere.
            let replaced: Vec<String> = folders
                .iter()
                .map(|folder| plain(folder).trim_end_matches('/').to_string())
                .filter(|folder| {
                    std::fs::symlink_metadata(Path::new(self.root).join(folder))
                        .is_ok_and(|meta| !meta.is_dir())
                })
                .collect();
            let skipped_there = skip_worktree_under(self.root, &literal_pathspecs(&replaced))?;
            let is_skipped = |file: &String| {
                skipped_there.contains(file)
                    || (self.skipped.as_ref()).is_some_and(|skipped| skipped.contains(file))
            };
            if self.skipped.is_some() || !skipped_there.is_empty() {
                for folder in &folders {
                    let path = plain(folder).trim_end_matches('/');
                    if path == "." || path.is_empty() {
                        continue;
                    }
                    let prefix = format!("{path}/");
                    let under = |file: &String| file.starts_with(&prefix);
                    let mut index_files =
                        tracked.files.iter().filter(|file| under(file)).peekable();
                    let all_marked = index_files.peek().is_some() && index_files.all(is_skipped);
                    // A marked file the index adds, which `base` lacks, git keeps as it is.
                    let left_by_git =
                        |file: &String| is_skipped(file) && added_by_index.contains(file);
                    let git_writes_there =
                        changed.iter().any(|file| under(file) && !left_by_git(file))
                            || written
                                .iter()
                                .any(|(file, _)| under(file) && !left_by_git(file))
                            || written_over.iter().any(under)
                            || (tracked.base.is_some() && tracked.only_in_head.iter().any(under));
                    if all_marked && !git_writes_there {
                        self.left_out_folders.insert(path.to_string());
                    }
                }
            }
            changed.retain(|file| {
                !marked.contains(file) || exact_set.contains(file) || written_skipped.contains(file)
            });
            // A file given exactly is named as lost whatever its mark; the bin takes one marked
            // Assume Unchanged, which no diff lists.
            if bin {
                assumed_given = self.assumed_given(tracked.pathspecs)?;
            }
            if tracked.base.is_some() {
                let reached: Vec<String> = changed
                    .iter()
                    .chain(written.iter().map(|(file, _)| file))
                    .chain(&exact_files)
                    .cloned()
                    .collect();
                refuse_repositories_written_from_head(self.root, &reached, nothing_done)?;
            }
        }
        let written: Vec<(&str, bool)> = written
            .iter()
            .map(|(file, gitlink)| (file.as_str(), *gitlink))
            .collect();
        let mut ways = in_the_way(self.root, &written);
        // A file given that stands where git has a folder, which the restore writes over: one whose files
        // are all marked Assume Unchanged is in no diff. A `stat` of each folder given.
        let root = self.root;
        let named: HashSet<String> = ways.iter().map(|way| way.path().to_string()).collect();
        ways.extend(
            folders_given
                .into_iter()
                .filter(|path| !path.is_empty() && path != "." && !named.contains(path))
                .filter(|path| {
                    std::fs::symlink_metadata(Path::new(root).join(path))
                        .is_ok_and(|meta| !meta.is_dir())
                })
                .map(|path| InTheWay::File {
                    at: path.clone(),
                    file: path,
                }),
        );
        // A file the index adds that is a folder now: the clean takes the folder once the file
        // is out of the index.
        let is_dir = |file: &str| {
            std::fs::symlink_metadata(Path::new(root).join(file)).is_ok_and(|meta| meta.is_dir())
        };
        ways.extend(
            added
                .iter()
                .filter(|file| is_dir(file))
                .map(|file| InTheWay::Folder { file: file.clone() }),
        );
        self.sort_in_the_way(ways, untracked)?;
        self.looked = true;
        refuse_a_clean_too_long(untracked, &self.kept_out_of_clean(), nothing_done)?;
        // With the bin off a file given exactly (not a folder) is what the clean of it deletes:
        // no git process for it (the list never shows an ignored file, which it would keep).
        let (given_files, listed): (Vec<String>, Vec<String>) = if bin {
            (Vec::new(), untracked.to_vec())
        } else {
            untracked.iter().cloned().partition(|pathspec| {
                std::fs::symlink_metadata(Path::new(root).join(plain(pathspec)))
                    .is_ok_and(|meta| !meta.is_dir())
            })
        };
        let mut cleaned = if listed.is_empty() {
            UntrackedListing::default()
        } else {
            let kept = self.kept_out_folders();
            untracked_listing(self.root, &listed, &kept, &mut self.whole_listing)?
        };
        cleaned.files.extend(
            given_files
                .iter()
                .map(|pathspec| plain(pathspec).to_string()),
        );
        if !bin {
            refuse_cleaned_names_not_utf8(self.root, &cleaned, nothing_done)?;
        }
        self.folder_files
            .extend(std::mem::take(&mut cleaned.inside));
        self.also_kept
            .extend(cleaned.repositories.iter().map(|path| KeptPath {
                path: path.clone(),
                why: if is_a_linked_worktree(&Path::new(root).join(path)) {
                    KeptWhy::Worktree
                } else {
                    KeptWhy::Repository
                },
            }));
        self.also_kept
            .extend(cleaned.ignored.iter().map(|path| KeptPath {
                path: path.clone(),
                why: KeptWhy::Ignored,
            }));
        // A folder where an added file was went in the way or stays: never through here. One that
        // holds only folders goes with what the discard leaves empty.
        let (added_folders, added): (Vec<String>, Vec<String>) =
            added.into_iter().partition(|file| is_dir(file));
        self.bin_cleans = bin;
        self.cleaned_folders = untracked
            .iter()
            .map(|pathspec| plain(pathspec).trim_end_matches('/'))
            .filter(|path| *path == "." || is_dir(path))
            .map(|path| match path {
                "." => String::new(),
                folder => format!("{folder}/"),
            })
            .collect();
        self.deleted = added_folders
            .iter()
            .map(|folder| format!("{folder}/"))
            .chain(added.iter().cloned())
            .chain(cleaned.files.iter().cloned())
            .filter(|path| !self.in_kept(path.trim_end_matches('/')) && !self.in_blocked(path))
            .collect();
        let mut lost: Vec<String> = changed
            .iter()
            .chain(&exact_files)
            .chain(&assumed_given)
            .chain(&added)
            .chain(&self.aside)
            .chain(&cleaned.files)
            .filter(|path| {
                // A file given exactly that is no longer there loses nothing.
                !exact_set.contains(*path)
                    || std::fs::symlink_metadata(Path::new(root).join(path)).is_ok()
            })
            .cloned()
            .collect();
        lost.retain(|path| !self.in_kept(path) && !self.in_blocked(path));
        refuse_read_as_another(&lost, nothing_done)?;
        self.lost.extend(lost);
        written_over.retain(|path| !self.in_kept(path) && !self.in_blocked(path));
        written_over.sort_unstable();
        // A row given with its folder is found twice: by its path and by the folder's diff.
        written_over.dedup();
        self.written_over = written_over;
        // Which paths of the restore reach something it changes, for its end to say whether it
        // discarded anything (class 8 of the generator): no git process, a few lookups per file.
        // A gitlink counts only when its folder is gone, which the restore puts back (one
        // `lstat` per gitlink written); one whose folder is there it leaves as it is.
        if let Some(tracked) = &tracked {
            let root = self.root;
            let changes = changed
                .iter()
                .map(String::as_str)
                .chain(
                    written
                        .iter()
                        .filter(|(file, gitlink)| {
                            !gitlink
                                || !std::fs::symlink_metadata(Path::new(root).join(file))
                                    .is_ok_and(|meta| meta.is_dir())
                        })
                        .map(|(file, _)| *file),
                )
                .chain(exact_files.iter().map(String::as_str))
                .chain(self.assumed_staged.iter().map(String::as_str))
                .filter(|path| !self.leaves(path));
            let reaching = reaching_pathspecs(tracked.pathspecs, changes);
            self.reaching = Some(reaching);
        }
        if bin {
            let mut files = changed;
            files.extend(added);
            files.extend(
                self.aside
                    .iter()
                    .map(|aside| aside.trim_end_matches('/').to_string()),
            );
            files.extend(assumed_given);
            files.extend(
                cleaned
                    .files
                    .iter()
                    .map(|file| file.trim_end_matches('/').to_string()),
            );
            files.retain(|file| !self.in_kept(file) && !self.in_blocked(file));
            files.sort_unstable();
            files.dedup();
            let cleaned_names: HashSet<&str> = cleaned
                .files
                .iter()
                .map(|file| file.trim_end_matches('/'))
                .collect();
            refuse_binned_names_not_utf8(self.root, &files, &cleaned_names, nothing_done)?;
            // A file of a folder that goes whole goes with it (a row of the list under a folder
            // in the way): handed to the bin again, it would be missing.
            drop_nested(&mut files);
            self.to_bin = files;
        }
        Ok(())
    }

    /// Takes note of what is at `paths` before the plan reads anything ([`Guard::look_for_saves`]): a save
    /// that comes while it reads is one too. A `stat` each.
    fn remember<'p>(&mut self, paths: impl IntoIterator<Item = &'p str>) {
        self.before = paths
            .into_iter()
            .map(|path| (path.to_string(), stamp_at(self.root, path)))
            .collect();
    }

    /// Moves to the bin, in one call, what [`Guard::plan_discarding`] or
    /// [`Guard::plan_a_restore`] found the action throws away: only with *Move discarded files to
    /// the bin* on, as it was when they read. When the bin refuses them git does not run; the
    /// error names what it took before it refused ([`bin_refused`]).
    pub(crate) fn bin_planned(&mut self, nothing_done: &str) -> AppResult<()> {
        if self.to_bin.is_empty() {
            return Ok(());
        }
        let root = self.root;
        self.binned |= move_to_bin_then(root, &self.to_bin, nothing_done, |files| {
            unmark_what_git_takes_for_any_file(root, files, nothing_done)
        })?;
        Ok(())
    }

    /// Looks once more, just before git puts the files under `pathspecs` back (to `HEAD`, or to the
    /// index), for those saved since the plan read them: the bin takes a while (2 000 files, 0.5 s on
    /// Linux; 1 000, 21 s on the Windows node), git then rewrites every file that differs, and such a save
    /// was gone with no copy (DISCARD-4 of the search for lost work). They stay as they are and are
    /// named at the end ([`Outcome::say`]). A `stat` of each file the bin took or was deleted; one `git diff`
    /// when a folder or the whole tree is put back. Also when there was nothing for the bin: only files
    /// deleted, say. Nothing with the bin off, where git follows the read at once.
    pub(crate) fn look_for_saves(
        &mut self,
        from_head: bool,
        pathspecs: &[String],
    ) -> AppResult<()> {
        if !self.bin {
            return Ok(());
        }
        let root = self.root;
        let there = |path: &str| std::fs::symlink_metadata(Path::new(root).join(path)).is_ok();
        let mut saved: Vec<String> = Vec::new();
        let folders: Vec<String> = pathspecs
            .iter()
            .filter(|pathspec| self.covers_others(pathspec))
            .cloned()
            .collect();
        let taken: HashSet<&String> = self.to_bin.iter().collect();
        for batch in command_line_batches(&folders) {
            let mut args = vec![
                "-c",
                "diff.autoRefreshIndex=true",
                "diff",
                "--name-status",
                "-z",
                "--no-renames",
                "--no-ext-diff",
                "--ignore-submodules=all",
            ];
            args.extend(from_head.then_some("HEAD"));
            args.push("--");
            args.extend(batch.iter().map(String::as_str));
            let listed = git_exec(root, &args)?;
            let mut fields = listed.split('\0');
            while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
                // What the bin took is gone from the disk, and what the plan left there is known.
                let known = |path: &String| self.known.contains(path) && !taken.contains(path);
                if !status.is_empty() && !known(&path.to_string()) && there(path) {
                    saved.push(path.to_string());
                }
            }
        }
        let deleted: HashSet<&str> = self.deleted.iter().map(String::as_str).collect();
        // Taken by the bin, and there again. One the discard deletes stays anyway: git cleans nothing
        // after the bin.
        // After git's own look, which takes the longest.
        saved.extend(
            self.to_bin
                .iter()
                .filter(|path| !deleted.contains(path.as_str()) && there(path))
                .cloned(),
        );
        let taken: HashSet<&String> = self.to_bin.iter().collect();
        saved.extend(
            self.before
                .iter()
                .filter(|(path, _)| !taken.contains(path))
                .filter(|(path, before)| {
                    // A folder the bin took files of is no save.
                    let now = stamp_at(root, path);
                    let folder = |at: &Option<FileStamp>| at.is_some_and(|(_, folder)| folder);
                    now.is_some() && now != **before && !(folder(&now) && folder(before))
                })
                .map(|(path, _)| path.clone()),
        );
        // Where a file read as deleted goes: a folder that holds something now, or a file in place of its
        // folder.
        let deleted_when_read: Vec<(&str, bool)> = self
            .deleted_when_read
            .iter()
            .map(|(path, gitlink)| (path.as_str(), *gitlink))
            .collect();
        for way in in_the_way(root, &deleted_when_read) {
            match way {
                InTheWay::Folder { file } => {
                    if holds_anything_but_folders(&Path::new(root).join(&file)) {
                        saved.push(file);
                    }
                }
                InTheWay::File { at, .. } => saved.push(at),
            }
        }
        saved.retain(|path| !self.leaves(path));
        saved.sort_unstable();
        saved.dedup();
        self.saved = saved;
        Ok(())
    }

    /// Whether `path`, or a folder above it, was saved meanwhile.
    fn is_saved(&self, path: &str) -> bool {
        let path = path.trim_end_matches('/');
        let found = |path: &str| {
            self.saved
                .binary_search_by(|saved| saved.as_str().cmp(path))
        };
        !self.saved.is_empty()
            && (found(path).is_ok()
                || path
                    .match_indices('/')
                    .any(|(at, _)| found(&path[..at]).is_ok()))
    }

    /// Whether the bin was to take `path` itself.
    pub(crate) fn bins(&self, path: &String) -> bool {
        self.to_bin.contains(path)
    }

    /// The files saved meanwhile, as [`Guard::look_for_saves`] found them.
    pub(crate) fn saved_meanwhile(&self) -> &[String] {
        &self.saved
    }

    /// Refuses a restore over work no commit holds that the question, or the read before a restore that
    /// asked nothing, did not know of (`known`): a file saved while the restore waited behind another
    /// action (RESTOREFILE-6 of the search for lost work). No read of its own.
    pub(crate) fn check_known(
        &self,
        known: Option<&[String]>,
        nothing_done: &str,
    ) -> AppResult<()> {
        let Some(known) = known else {
            return Ok(());
        };
        let new: Vec<&String> = self
            .replaced
            .iter()
            .filter(|path| !known.contains(path))
            .collect();
        if new.is_empty() {
            return Ok(());
        }
        let (has, it) = match new.len() {
            1 => ("has", "it"),
            _ => ("have", "them"),
        };
        Err(AppError::Refused(format!(
            "{nothing_done}: {} {has} uncommitted changes now, made since you asked. Look at {it}, \
             then restore again.",
            quoted_names(&new)
        )))
    }

    /// The files a Hard Reset would write over that were saved since its plan read them, once the bin
    /// took the others: one `git diff` of the files against the index, and a `stat` of what that does
    /// not list ([`Guard::watched`]). An error for a folder, or for a file where a folder goes, that
    /// came meanwhile.
    fn saved_since_the_plan(&mut self) -> AppResult<Vec<String>> {
        let root = self.root;
        let listed = git_exec(
            root,
            &[
                "-c",
                "diff.autoRefreshIndex=true",
                "diff",
                "--name-only",
                "-z",
                "--no-renames",
                "--no-ext-diff",
                "--ignore-submodules=all",
            ],
        )?;
        let listed: Vec<String> = nul_separated(&listed);
        let holds = |path: &str| holds_anything_but_folders(&Path::new(root).join(path));
        let mut saved: Vec<String> = listed
            .iter()
            .chain(self.watched.keys())
            .filter(|path| {
                // A folder is one that came only if it holds something.
                stamp_at(root, path).is_some_and(|(now, folder)| match folder {
                    true => !self.stays_in_the_way.contains(*path) && holds(path),
                    false => self.watched.get(*path).copied().flatten() != Some((now, folder)),
                })
            })
            .cloned()
            .collect();
        saved.sort_unstable();
        saved.dedup();
        let written: Vec<(&str, bool)> = self
            .written_to
            .iter()
            .map(|(path, gitlink)| (path.as_str(), *gitlink))
            .collect();
        let in_the_way = in_the_way(root, &written)
            .into_iter()
            .find_map(|way| match way {
                InTheWay::Folder { file } => (!self.stays_in_the_way.contains(&file)
                    && holds(&file))
                .then(|| format!("{file}/")),
                InTheWay::File { at, .. } => (!self.stays_in_the_way.contains(&at)).then_some(at),
            });
        let folder = saved
            .iter()
            .find(|path| Path::new(root).join(path).is_dir())
            .map(|path| format!("{path}/"));
        if let Some(path) = in_the_way.or(folder) {
            let why = format!(
                "{NOTHING_RESET}: '{path}' came where the commit writes while the reset was being \
                 prepared. Move it away, or reset again to see what would go."
            );
            return Err(if self.binned {
                AppError::PartlyDone(format!(
                    "{why} The files the reset was to throw away are in the {} already.",
                    crate::trash::bin_name()
                ))
            } else {
                AppError::Refused(why)
            });
        }
        Ok(saved)
    }

    /// What this guard read the action will do, before it does anything: what goes, what the
    /// bin takes, and what stays and why ([`WorkingTreePreview`]).
    pub(crate) fn preview(&self) -> WorkingTreePreview {
        let mut kept: Vec<KeptPath> = self
            .kept
            .iter()
            .map(|kept| KeptPath {
                path: kept.path.clone(),
                why: if kept.bare {
                    KeptWhy::BareRepository
                } else {
                    KeptWhy::BrokenRepository
                },
            })
            .collect();
        kept.extend(self.blocked.iter().map(|blocked| KeptPath {
            path: match &blocked.way {
                InTheWay::Folder { file } => format!("{file}/"),
                InTheWay::File { at, .. } => at.clone(),
            },
            why: if blocked.repository {
                KeptWhy::InTheWayRepository
            } else {
                KeptWhy::InTheWay
            },
        }));
        kept.extend(self.also_kept.iter().cloned());
        kept.sort();
        kept.dedup();
        // A folder that goes whole (an untracked one git lists as `dir/`, what stands in git's
        // way) is named by its files as they are now, read from the disk: the list of changes
        // shows each untracked file (`--untracked-files=all`), and the check after the question
        // must see a file saved in such a folder since (counter-review of `37e1156`). A folder
        // that can't be read stays named whole.
        let mut lost: Vec<String> = Vec::with_capacity(self.lost.len());
        for path in &self.lost {
            if let Some(files) = self.folder_files.get(path) {
                lost.extend(files.iter().cloned());
            } else if path.ends_with('/') {
                lost.extend(files_in_folder(self.root, path));
            } else {
                lost.push(path.clone());
            }
        }
        lost.sort_unstable();
        lost.dedup();
        let mut to_trash = self.to_bin.clone();
        super::letter_case::one_name_per_file(self.root, &mut lost);
        super::letter_case::one_name_per_file(self.root, &mut to_trash);
        WorkingTreePreview {
            lost,
            to_trash,
            aside: self.aside.clone(),
            aside_ignored: self.aside_ignored.clone(),
            written_over: self.written_over.clone(),
            lost_staged: self.lost_staged.clone(),
            assumed_staged: {
                let mut staged = self.assumed_staged.clone();
                staged.sort();
                staged
            },
            assumed_added: {
                let mut added: Vec<String> = self.assumed_added.iter().cloned().collect();
                added.sort();
                added
            },
            kept,
            refusal: None,
            refused_by_the_bin: false,
            // Filled by the question's read (`with_unknown_extensions`).
            unknown_extensions: Vec::new(),
            // Filled by the question of *Abort* (`leaving::leaving_preview`).
            half_made_rebase: false,
            commits_made: Vec::new(),
            // Filled by the question's read, with the bin off.
            no_longer_ignored: Vec::new(),
        }
        .without_assumed_that_go()
    }

    /// The action read again ([`Guard::preview`]) against what its confirmation showed
    /// (`shown`): refused, starting with `nothing_done`, when it would lose what the question did
    /// not name ([`WorkingTreePreview::check_still`]). Nothing to check without a question.
    pub(crate) fn check_asked(
        &self,
        shown: Option<&WorkingTreePreview>,
        nothing_done: &str,
    ) -> AppResult<()> {
        match shown {
            Some(shown) => shown.check_still(&self.preview(), nothing_done),
            None => Ok(()),
        }
    }

    /// Refuses, before anything runs, a discard of `rows` (paths from the top, as the list shows
    /// them) that loses nothing and leaves every row as it is: each one in a repository the guard
    /// keeps (a bare or broken one, whose files the list shows), or what stands where git writes
    /// a file and stays. The question then says why with its button off, as for a nested
    /// repository, instead of a discard that ends in "Nothing was discarded" (code review
    /// 2026-12-01, M4); the refusal is the sentence that end would say ([`Outcome::say`]).
    /// Nothing to look at when the read loses anything.
    pub(crate) fn refuse_when_every_row_stays(&self, rows: &[String]) -> AppResult<()> {
        if !self.lost.is_empty()
            || (self.kept.is_empty() && self.blocked.is_empty())
            || rows.is_empty()
            || !rows.iter().all(|row| self.leaves(plain(row)))
        {
            return Ok(());
        }
        self.outcome().say(self.root, Ok(()), &[], false)
    }

    /// Adds `paths` (from the top) to what the action throws away, as the action knows it: the
    /// files *Discard All Unstaged* takes out of the index (`git add -N`) and deletes.
    pub(crate) fn also_lost(&mut self, paths: &[String]) {
        let root = self.root;
        let lost: Vec<String> = paths
            .iter()
            .filter(|path| !self.in_kept(path) && !self.in_blocked(path))
            .filter(|path| std::fs::symlink_metadata(Path::new(root).join(path)).is_ok())
            .cloned()
            .collect();
        self.lost.extend(lost);
    }

    /// Names the files marked *Assume Unchanged* that a folder of `pathspecs` (or `.`) covers,
    /// which every restore leaves out (C4), and those marked *Skip Worktree* there, which git
    /// leaves out: what a list of changes never shows, said as kept. Only those on disk; the
    /// files marked *Skip Worktree* only up to a thousand of them (more is the mark of a sparse
    /// checkout the read did not recognize, and git leaves them all the same). Nothing to read
    /// without such a pathspec. Returns every file marked either way that the folders cover: no
    /// restore of a folder touches them.
    fn keep_marked_under(&mut self, pathspecs: &[String]) -> AppResult<BTreeSet<String>> {
        let folders: Vec<String> = pathspecs
            .iter()
            .filter(|pathspec| self.covers_others(pathspec))
            .cloned()
            .collect();
        if folders.is_empty() {
            return Ok(BTreeSet::new());
        }
        let assumed = self.assumed()?.clone();
        let skipped = self.skipped.clone().unwrap_or_default();
        let root = self.root;
        let on_disk = |file: &String| {
            std::fs::symlink_metadata(Path::new(root).join(file)).is_ok_and(|meta| !meta.is_dir())
        };
        let under = |set: &BTreeSet<String>| -> Vec<String> {
            excluded_under(&folders, set)
                .into_iter()
                .map(|pathspec| {
                    pathspec
                        .trim_start_matches(":(exclude,literal)")
                        .to_string()
                })
                .collect()
        };
        for file in under(&assumed).iter().filter(|file| on_disk(file)) {
            self.also_kept.push(KeptPath {
                path: file.clone(),
                why: KeptWhy::AssumeUnchanged,
            });
        }
        let skipped_under = under(&skipped);
        if skipped.len() <= 1000 {
            for file in skipped_under.iter().filter(|file| on_disk(file)) {
                self.also_kept.push(KeptPath {
                    path: file.clone(),
                    why: KeptWhy::SkipWorktree,
                });
            }
        }
        Ok(under(&assumed).into_iter().chain(skipped_under).collect())
    }

    /// What stands in the way of a file the restore writes (`ways`), sorted: a file the clean of
    /// `untracked` deletes anyway (as git lists it: not an ignored one) goes as listed, and so
    /// does an empty folder; a folder holding a repository stays (CtrlGit never deletes one); the
    /// rest goes to the bin first, or stays with the bin off. A walk of each folder in the way, one `git ls-files` only for
    /// files in the way that a clean reaches.
    fn sort_in_the_way(&mut self, ways: Vec<InTheWay>, untracked: &[String]) -> AppResult<()> {
        let reached: Vec<String> = ways
            .iter()
            .filter_map(|way| match way {
                InTheWay::File { at, .. }
                    if untracked
                        .iter()
                        .any(|pathspec| pathspec_reaches(pathspec, at)) =>
                {
                    Some(at.clone())
                }
                _ => None,
            })
            .collect();
        let cleaned: HashSet<String> = if reached.is_empty() {
            HashSet::new()
        } else {
            let mut cleaned = HashSet::new();
            for batch in command_line_batches(&literal_pathspecs(&reached)) {
                let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard", "--"];
                args.extend(batch.iter().map(String::as_str));
                cleaned.extend(nul_separated(&git_exec(self.root, &args)?));
            }
            cleaned
        };
        let bin = self.bin;
        // The files where git puts back a folder that go to the bin, to ask which are ignored.
        let mut files_aside: Vec<String> = Vec::new();
        for way in ways {
            if cleaned.contains(way.path()) || self.in_kept(way.path()) {
                continue;
            }
            // A folder of nothing but empty folders holds nothing to lose: git takes it away as
            // it writes the file.
            if matches!(way, InTheWay::Folder { .. })
                && !holds_anything_but_folders(&Path::new(self.root).join(way.path()))
            {
                continue;
            }
            let repository = matches!(way, InTheWay::Folder { .. })
                && holds_a_repository_at(&Path::new(self.root).join(way.path()));
            if repository || !bin {
                if !self.blocked.iter().any(|blocked| blocked.way == way) {
                    self.blocked.push(Blocked { way, repository });
                }
            } else {
                // Named as it is: a folder ends in `/`.
                let named = match &way {
                    InTheWay::Folder { file } => format!("{file}/"),
                    InTheWay::File { at, .. } => at.clone(),
                };
                if !self.aside.contains(&named) {
                    if matches!(way, InTheWay::File { .. }) {
                        files_aside.push(named.clone());
                    }
                    self.aside.push(named);
                }
            }
        }
        // An ignored file there is in no list of changes: the confirmation says it is one
        // (class 9 of the generator, Matteo's answer of 05/12/2026). One `git ls-files` per
        // command line, only when such a file goes to the bin.
        for batch in command_line_batches(&literal_pathspecs(&files_aside)) {
            let mut args = vec![
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--",
            ];
            args.extend(batch.iter().map(String::as_str));
            // The pathspecs are files: git lists each, or nothing.
            self.aside_ignored
                .extend(nul_separated(&git_exec(self.root, &args)?));
        }
        self.aside_ignored.sort_unstable();
        self.aside_ignored.dedup();
        Ok(())
    }

    /// Refuses a restore of the folders `pathspecs` (or `.`) that covers a file marked *Assume
    /// Unchanged* whose name is not UTF-8: CtrlGit can't hand that name to git to leave the file
    /// out, and git would overwrite it (code review 2026-11-26, section 13, R6). Nothing to read
    /// without such a pathspec; a `stat` per file marked with a name holding `�`.
    fn refuse_assumed_not_utf8(
        &mut self,
        pathspecs: &[String],
        nothing_done: &str,
    ) -> AppResult<()> {
        let folders: Vec<String> = pathspecs
            .iter()
            .filter(|pathspec| self.covers_others(pathspec))
            .cloned()
            .collect();
        if folders.is_empty() {
            return Ok(());
        }
        let root = self.root;
        let odd: BTreeSet<String> = self
            .assumed()?
            .iter()
            .filter(|file| file.contains('\u{FFFD}'))
            .cloned()
            .collect();
        let covered = excluded_under(&folders, &odd);
        let names = covered
            .iter()
            .map(|file| file.trim_start_matches(":(exclude,literal)"));
        let Some(file) = first_not_utf8(root, names)? else {
            return Ok(());
        };
        Err(AppError::Refused(format!(
            "{nothing_done}: '{file}' is marked Assume Unchanged and its name is not valid UTF-8, \
             which CtrlGit can't hand to git to leave the file out, and git would overwrite it. \
             Rename it, or turn Assume Unchanged off for it (Locally Ignored Files), then try \
             again."
        )))
    }

    /// `paths` (from the top, or `:(literal)` pathspecs) are names looked at, or that git gave whole
    /// as a commit has them: one that holds `�` and is on disk no more is not taken for one that is
    /// not UTF-8.
    pub(crate) fn names_from_git<'p>(&mut self, paths: impl IntoIterator<Item = &'p String>) {
        let odd = paths.into_iter().filter(|path| path.contains('\u{FFFD}'));
        self.names_from_git
            .extend(odd.map(|path| plain(path).to_string()));
    }

    /// What a restore from the revision `rev` checks and reads before git touches anything (code
    /// review 2026-11-26, section 13, R1 and R2), for the files `paths` (from the top): a folder
    /// where one of them goes as a file of `rev` (not a gitlink: a submodule's folder) that holds
    /// a repository refuses it ("Nothing was restored"). What goes ([`Guard::preview`]): the
    /// `paths`, the files of a folder where one of them goes and a file where a folder of theirs
    /// goes ([`super::restore::uncommitted_paths`], which names them, and those marked *Assume
    /// Unchanged*, which no status lists); with the bin on, those with work no commit holds are
    /// what it takes first ([`Guard::bin_planned`]), and a name there that is not UTF-8 is refused
    /// (`nothing_done`, "Nothing was restored", "Nothing was undone"). One `git status` of the
    /// paths; one `git ls-tree` only when a folder stands where a file goes.
    pub(crate) fn plan_a_restore(
        &mut self,
        rev: &str,
        paths: &[String],
        nothing_done: &str,
    ) -> AppResult<()> {
        let files: Vec<(&str, bool)> = paths.iter().map(|path| (path.as_str(), false)).collect();
        let ways = in_the_way(self.root, &files);
        // A file that stands where a folder goes is known by its stamp: the same one is no save.
        let above: HashSet<&str> = ways
            .iter()
            .filter_map(|way| match way {
                InTheWay::File { at, .. } => Some(at.as_str()),
                InTheWay::Folder { .. } => None,
            })
            .collect();
        if self.bin {
            self.remember(
                paths
                    .iter()
                    .map(String::as_str)
                    .chain(above.iter().copied()),
            );
        }
        // Those that are not there, or where an empty folder is: what comes there is a save.
        self.deleted_when_read = paths
            .iter()
            .filter(|path| {
                !path
                    .match_indices('/')
                    .any(|(at, _)| above.contains(&path[..at]))
            })
            .filter(|path| match stamp_at(self.root, path) {
                None => true,
                Some((_, folder)) => {
                    folder && !holds_anything_but_folders(&Path::new(self.root).join(path))
                }
            })
            .map(|path| (path.clone(), false))
            .collect();
        let folders: Vec<String> = ways
            .iter()
            .filter_map(|way| match way {
                InTheWay::Folder { file } => Some(file.clone()),
                InTheWay::File { .. } => None,
            })
            .collect();
        let gitlinks = gitlinks_of(self.root, rev, &folders)?;
        for folder in folders.iter().filter(|folder| !gitlinks.contains(*folder)) {
            if holds_a_repository_at(&Path::new(self.root).join(folder)) {
                return Err(AppError::Refused(format!(
                    "{nothing_done}: '{folder}/' is a folder now, where the file '{folder}' goes, \
                     and it holds a Git repository, which writing the file would delete with \
                     its history; CtrlGit does not delete repositories. Move the folder out of \
                     the way, then try again."
                )));
            }
        }
        self.looked = true;
        if paths.is_empty() {
            return Ok(());
        }
        self.refuse_skip_worktree_git_keeps(rev, paths, nothing_done)?;
        // The names the same files have in another case, where the disk ignores it.
        let mut paths = paths.to_vec();
        paths.extend(super::letter_case::other_names(self.root, &paths)?);
        let paths = &paths[..];
        let mut listed = super::restore::uncommitted_paths(self.root, paths)?;
        listed.extend(self.assumed_given(&literal_pathspecs(paths))?);
        // `git restore --staged --worktree` writes over a file marked Skip Worktree too, and
        // takes the mark off; `git status` never lists it (the invariant generator's class 7).
        listed.extend(self.skip_worktree_given(paths)?);
        listed.sort_unstable();
        listed.dedup();
        self.replaced = listed.clone();
        let root = self.root;
        let on_disk = |path: &String| Path::new(root).join(path).symlink_metadata().is_ok();
        // What git writes over or deletes: the paths, what the status lists of them, and what
        // stands in their way whole (an ignored file of a folder there goes with it).
        let mut lost: Vec<String> = paths
            .iter()
            .chain(&listed)
            .filter(|p| on_disk(p))
            .cloned()
            .collect();
        lost.extend(ways.iter().filter_map(|way| match way {
            InTheWay::Folder { file } if !gitlinks.contains(file) => Some(format!("{file}/")),
            InTheWay::File { at, .. } => Some(at.clone()),
            InTheWay::Folder { .. } => None,
        }));
        self.lost.extend(lost);
        if !self.bin {
            return Ok(());
        }
        // Before the look at the disk, where such a name is found nowhere and would pass.
        refuse_binned_names_not_utf8(self.root, &listed, &HashSet::new(), nothing_done)?;
        let mut files: Vec<String> = listed
            .into_iter()
            .filter(|path| {
                Path::new(root)
                    .join(path)
                    .symlink_metadata()
                    .is_ok_and(|meta| !meta.is_dir())
            })
            .collect();
        files.sort();
        files.dedup();
        drop_nested(&mut files);
        self.to_bin = files;
        Ok(())
    }

    /// Refuses a restore from `rev` of a file of `paths` (given exactly) that is marked *Skip
    /// Worktree* when `rev` has no other version of it than the index's (the same blob and mode,
    /// or none): git then keeps the index entry with its mark, leaves the file out of the restore
    /// and refuses the whole command ("did not match any file(s) known to git") with nothing
    /// changed; read here, before the bin takes the file (code review 2026-12-01, M1: the class 7
    /// fix put it in the bin, then git refused). git writes over such a file, and takes the mark
    /// off, only when `rev` has another version of it, which goes on. This is git's own answer,
    /// said before anything is touched: `--ignore-skip-worktree-bits` would write over what the
    /// user marked to keep (with the bin off, with no question). The files marked are read with
    /// those marked *Assume Unchanged* ([`Guard::assumed`]); one `git diff-index` only when one is
    /// given.
    fn refuse_skip_worktree_git_keeps(
        &mut self,
        rev: &str,
        paths: &[String],
        nothing_done: &str,
    ) -> AppResult<()> {
        self.assumed()?;
        let skipped = self.skipped.as_ref().expect("read with the assumed files");
        let marked: Vec<String> = paths
            .iter()
            .filter(|path| skipped.contains(path.as_str()))
            .cloned()
            .collect();
        if marked.is_empty() {
            return Ok(());
        }
        // The files whose version in `rev` differs from the index's (`M`, `T`): git writes them.
        // One that `rev` lacks is `A`, as is one the index adds.
        let mut written = HashSet::new();
        for batch in command_line_batches(&literal_pathspecs(&marked)) {
            let mut args = vec![
                "diff-index",
                "--cached",
                "-z",
                "--name-status",
                "--no-renames",
                rev,
                "--",
            ];
            args.extend(batch.iter().map(String::as_str));
            let output = git_exec(self.root, &args)?;
            let mut fields = output.split('\0');
            while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
                if matches!(status, "M" | "T") {
                    written.insert(path.to_string());
                }
            }
        }
        let kept: Vec<&String> = marked
            .iter()
            .filter(|path| !written.contains(*path))
            .collect();
        if kept.is_empty() {
            return Ok(());
        }
        let (is, it, them) = if kept.len() == 1 {
            ("is", "it", "it")
        } else {
            ("are", "them", "them")
        };
        Err(AppError::Refused(format!(
            "{nothing_done}: {} {is} marked Skip Worktree, and '{rev}' has no other version of \
             {it} than the index's, so git leaves {them} as {} and refuses the restore. Turn \
             Skip Worktree off for {them} (Locally Ignored Files), then try again.",
            quoted_names(&kept),
            if kept.len() == 1 { "it is" } else { "they are" },
        )))
    }

    /// For a restore of `pathspecs` that no plan looked at ([`Guard::plan_discarding`],
    /// [`Guard::plan_a_restore`]): a file or a link where a folder of a path given goes is kept
    /// out of it ([`in_the_way`]), and named. A `stat` per folder above the paths, each once.
    pub(crate) fn look_in_the_way(&mut self, pathspecs: &[String]) {
        if self.looked {
            return;
        }
        let files: Vec<(&str, bool)> = pathspecs
            .iter()
            .map(|pathspec| (plain(pathspec), false))
            .filter(|(path, _)| *path != "." && !path.is_empty())
            .collect();
        for way in in_the_way(self.root, &files) {
            if matches!(way, InTheWay::File { .. }) {
                self.blocked.push(Blocked {
                    way,
                    repository: false,
                });
            }
        }
        self.looked = true;
    }

    /// Rewrites the tracked files under `pathspecs` as `how` says, in as few commands as fit
    /// (one at a time for the paths of a command that failed), each with the files marked
    /// *Assume Unchanged* that a folder or `.` of it covers left out (`:(exclude,literal)`): git
    /// would overwrite them, and their changes are listed nowhere (C4). A file given exactly is
    /// rewritten: the user chose it. Nothing of a kept repository, and nothing that stood in the
    /// way of a file and stays ([`Guard::plan_discarding`]); a restore not looked at before
    /// keeps out a file or a link where a folder of a path given goes ([`in_the_way`]).
    pub(crate) fn restore(&mut self, how: Restore<'_>, pathspecs: &[String]) -> AppResult<()> {
        if pathspecs.is_empty() {
            return Ok(());
        }
        self.look_in_the_way(pathspecs);
        let command = how.command();
        let command: Vec<&str> = command.iter().map(String::as_str).collect();
        // Nothing of a kept repository is rewritten (a file of a broken one staged with `git
        // add -A`, which a restore to `HEAD` deletes).
        let pathspecs: Vec<String> = pathspecs
            .iter()
            .filter(|pathspec| {
                !self.in_kept(plain(pathspec))
                    && !self.in_blocked(plain(pathspec))
                    && !self.is_saved(plain(pathspec))
                    && !self
                        .left_out_folders
                        .contains(plain(pathspec).trim_end_matches('/'))
            })
            .cloned()
            .collect();
        let pathspecs = &pathspecs[..];
        if pathspecs.is_empty() {
            return Ok(());
        }
        self.restored |= self.changes_anything(how, pathspecs);
        let folders: Vec<String> = pathspecs
            .iter()
            .filter(|pathspec| self.covers_others(pathspec))
            .cloned()
            .collect();
        if folders.is_empty()
            || (self.assumed()?.is_empty()
                && self.kept.is_empty()
                && self.blocked.is_empty()
                && self.saved.is_empty())
        {
            let root = self.root;
            let names_from_git = &self.names_from_git.clone();
            self.put_files_back(how, pathspecs, &|batch| {
                refuse_names_not_from_git(root, batch, names_from_git)?;
                git_exec_named_paths(root, &command, batch)
            })?;
            return put_back_a_twin_deleted(root, pathspecs);
        }
        self.refuse_assumed_not_utf8(&folders, "Nothing was restored")?;
        let mut assumed = self.assumed.clone().unwrap_or_default();
        // A file marked Assume Unchanged given by itself as well as under a folder goes as given
        // (the plan names it lost): git's exclusion would win over its own pathspec, and the
        // restore would leave it as it is (the long run of phase 5).
        for pathspec in pathspecs {
            assumed.remove(plain(pathspec));
        }
        // The kept repositories and what stood in the way go out as the files marked Assume
        // Unchanged do: a folder's exclusion leaves out everything under it, a file's the file.
        assumed.extend(
            self.kept
                .iter()
                .map(|kept| kept.path.trim_end_matches('/').to_string()),
        );
        assumed.extend(
            self.blocked
                .iter()
                .map(|blocked| blocked.way.path().to_string()),
        );
        assumed.extend(self.saved.iter().cloned());
        let root = self.root;
        let names_from_git = &self.names_from_git.clone();
        let run = |batch: &[String]| -> AppResult<()> {
            let excluded = excluded_under(batch, &assumed);
            refuse_names_not_from_git(root, batch, names_from_git)?;
            if excluded.is_empty() {
                return git_exec_named_paths(root, &command, batch);
            }
            let mut all = batch.to_vec();
            all.extend(excluded);
            git_exec_pathspecs(root, &command, &all)
        };
        self.put_files_back(how, pathspecs, &run)?;
        put_back_a_twin_deleted(root, pathspecs)
    }

    /// Runs `run`, the restore `how`, on `pathspecs` in as few commands as fit, and one path at a time
    /// for those of a command that failed. A failure of the `post-checkout` hook alone, the files
    /// being as asked, is told at the end ([`Guard::finish`]) and stops nothing; any other says which
    /// files were already put back, and which were not. One `git diff`, only after a failure.
    fn put_files_back(
        &mut self,
        how: Restore<'_>,
        pathspecs: &[String],
        run: &dyn Fn(&[String]) -> AppResult<()>,
    ) -> AppResult<()> {
        for batch in command_line_batches(pathspecs) {
            let Err(error) = run(batch) else {
                continue;
            };
            if self.only_the_hook_failed(how, batch, &error) {
                continue;
            }
            if batch.len() == 1 {
                return Err(self.with_what_was_put_back(how, pathspecs, error));
            }
            for path in batch {
                let path = std::slice::from_ref(path);
                let Err(error) = run(path) else {
                    continue;
                };
                if !self.only_the_hook_failed(how, path, &error) {
                    return Err(self.with_what_was_put_back(how, pathspecs, error));
                }
            }
        }
        Ok(())
    }

    /// Whether `error` of a restore is its `post-checkout` hook's: the files are all as asked.
    fn only_the_hook_failed(
        &mut self,
        how: Restore<'_>,
        batch: &[String],
        error: &AppError,
    ) -> bool {
        if crate::git::exec::is_cancelled(&error.to_string())
            || !crate::hooks::may_run(self.root, Some("post-checkout"))
            || self
                .not_put_back(how, batch)
                .is_none_or(|left| !left.is_empty())
        {
            return false;
        }
        self.hook_said = Some(crate::hooks::output_tail(&git_message(error), 2));
        true
    }

    /// The files under `pathspecs` that are not as the restore `how` makes them, in the index too when it
    /// writes it; `None` when git cannot say. Not a submodule, which a restore leaves, nor a file in
    /// conflict one leaves.
    fn not_put_back(&self, how: Restore<'_>, pathspecs: &[String]) -> Option<Vec<String>> {
        let args = [
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--no-relative",
            "--ignore-submodules=all",
        ];
        let looks: Vec<Vec<&str>> = match how {
            Restore::From(rev) => vec![
                [&args[..], &[rev]].concat(),
                [&args[..], &["--cached", rev]].concat(),
            ],
            Restore::WorktreeKeepingConflicts => {
                vec![[&args[..], &["--diff-filter=u"]].concat()]
            }
            Restore::Worktree | Restore::CheckoutIndex => vec![args.to_vec()],
        };
        let mut left = BTreeSet::new();
        let mut marked = Vec::new();
        for batch in command_line_batches(pathspecs) {
            let of_these = |look: &[&str]| {
                let mut args = look.to_vec();
                args.push("--");
                args.extend(batch.iter().map(String::as_str));
                git_exec(self.root, &args)
                    .map(|out| nul_separated(&out))
                    .ok()
            };
            for look in &looks {
                left.extend(of_these(look)?);
            }
            marked.extend(of_these(&["ls-files", "-v", "-z"])?);
        }
        left.retain(|path| {
            !self.in_kept(path)
                && !self.in_blocked(path)
                && !self
                    .assumed
                    .as_ref()
                    .is_some_and(|assumed| assumed.contains(path))
        });
        // No `git diff` shows a file marked *Assume Unchanged*: one named, which the restore writes, is
        // compared by its content.
        let named: BTreeSet<&str> = pathspecs.iter().map(|pathspec| plain(pathspec)).collect();
        let marked: Vec<String> = marked
            .iter()
            .filter_map(|line| line.split_once(' '))
            .filter(|(tag, path)| {
                tag.starts_with(|tag: char| tag.is_ascii_lowercase()) && named.contains(path)
            })
            .map(|(_, path)| path.to_string())
            .collect();
        let (there, gone): (Vec<String>, Vec<String>) = marked.into_iter().partition(|path| {
            std::fs::symlink_metadata(Path::new(self.root).join(path)).is_ok_and(|m| m.is_file())
        });
        let rev = match how {
            Restore::From(rev) => rev,
            _ => "",
        };
        let same = super::index::same_as_in_commit(self.root, rev, &there).ok()?;
        left.extend(there.into_iter().filter(|path| !same.contains(path)));
        left.extend(gone);
        // A file the revision has not, which git takes off the index and may fail to delete: no diff shows
        // it any more.
        if let Restore::From(rev) = how {
            let there: Vec<String> = named
                .iter()
                .filter(|path| {
                    std::fs::symlink_metadata(Path::new(self.root).join(path))
                        .is_ok_and(|meta| !meta.is_dir())
                })
                .map(|path| path.to_string())
                .collect();
            for batch in command_line_batches(&there) {
                let mut args = vec!["ls-tree", "-z", "--name-only", rev, "--"];
                args.extend(batch.iter().map(String::as_str));
                let has: BTreeSet<String> = nul_separated(&git_exec(self.root, &args).ok()?)
                    .into_iter()
                    .collect();
                left.extend(batch.iter().filter(|path| !has.contains(*path)).cloned());
            }
        }
        Some(left.into_iter().collect())
    }

    /// `error` with the files a restore stopped part way had already written, and those it had not:
    /// the changes of the first are gone.
    fn with_what_was_put_back(
        &self,
        how: Restore<'_>,
        pathspecs: &[String],
        error: AppError,
    ) -> AppError {
        let Some(left) = self.not_put_back(how, pathspecs) else {
            return error;
        };
        let left: BTreeSet<&str> = left.iter().map(String::as_str).collect();
        let done: Vec<String> = pathspecs
            .iter()
            .map(|pathspec| plain(pathspec))
            .filter(|path| {
                !left.contains(path)
                    && !left.iter().any(|left| {
                        left.strip_prefix(path.trim_end_matches('/'))
                            .is_some_and(|rest| rest.starts_with('/'))
                    })
                    && *path != "."
            })
            .map(str::to_string)
            .collect();
        if done.is_empty() || left.is_empty() {
            return error;
        }
        let left: Vec<String> = left.into_iter().map(str::to_string).collect();
        AppError::GitError(format!(
            "{} was already put back, not {}: {}",
            super::partial::named(&done),
            super::partial::named(&left),
            git_message(&error).trim()
        ))
    }

    /// Whether the restore of `pathspecs` (what is kept out of it already taken out) changes
    /// anything, asked before it runs: without a plan, yes; else when one of them reaches what
    /// the plan read it changes ([`Guard::reaching`]). A restore from a revision writes the index
    /// too, and a staged change whose file holds the revision's version again is in no diff of
    /// the working tree: for paths that reach nothing else, one `git diff --cached` (a folder
    /// given through the API, or a gitlink staged at another commit, which the restore takes
    /// back). A read that fails counts as a change, as before.
    fn changes_anything(&self, how: Restore<'_>, pathspecs: &[String]) -> bool {
        let Some(reaching) = &self.reaching else {
            return true;
        };
        if pathspecs
            .iter()
            .any(|pathspec| reaching.contains(path_of(pathspec)))
        {
            return true;
        }
        let Restore::From(rev) = how else {
            return false;
        };
        for batch in command_line_batches(pathspecs) {
            let mut args = vec![
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--no-renames",
                // A gitlink staged at another commit is taken back too.
                "--ignore-submodules=dirty",
                rev,
                "--",
            ];
            args.extend(batch.iter().map(String::as_str));
            match git_exec(self.root, &args) {
                Ok(out) => {
                    if nul_separated(&out).iter().any(|path| !self.leaves(path)) {
                        return true;
                    }
                }
                Err(error) => {
                    log::warn!("could not read the staged changes a restore takes back: {error}");
                    return true;
                }
            }
        }
        false
    }

    /// `git clean` of `pathspecs` as `how` says, the kept repositories and what stood in the way
    /// of a file left out ([`clean_batches`]); whether it removed anything. A clean of no paths
    /// runs nothing.
    pub(crate) fn clean(&self, how: Clean, pathspecs: &[String]) -> AppResult<bool> {
        // A path in a kept repository (a file of a bare one, listed file by file) is never
        // handed to `clean`; nor, to a clean of files, a path that is a folder now: with a
        // pathspec `git clean -f` deletes every file of a folder, ignored ones under `-x`.
        let files_only = !matches!(how, Clean::Untracked);
        let pathspecs: Vec<String> = pathspecs
            .iter()
            .filter(|pathspec| {
                let path = plain(pathspec);
                !self.in_kept(path)
                    && !self.in_blocked(path)
                    && !(files_only
                        && std::fs::symlink_metadata(Path::new(self.root).join(path))
                            .is_ok_and(|meta| meta.is_dir()))
            })
            .cloned()
            .collect();
        clean_reporting(
            self.root,
            how.command(),
            &pathspecs,
            &self.kept_out_of_clean(),
        )
    }

    /// With the bin off, the clean of a discard ([`Guard::clean`]). Run before anything is
    /// restored where an ignore file goes with the discard ([`Guard::ignore_rules_go`]): the rules
    /// on disk are still those the question read. Taken back first, a `.gitignore` changed and not
    /// committed leaves its files to the clean: named by nobody, in no bin (DISCARD-1 of the
    /// search for lost work of 24/12/2026). With more to do after it (`then`, what a refusal
    /// starts with), refused while another git is at work, which would stop the discard there.
    ///
    /// With no such file it is left to [`Guard::clean_last`]: what git deletes is gone for good,
    /// and a restore that fails (a file another program holds) must not have cost it.
    ///
    /// Whether it deleted anything; nothing with the bin on, which took those files.
    pub(crate) fn clean_first(
        &mut self,
        how: Clean,
        pathspecs: &[String],
        then: Option<&str>,
    ) -> AppResult<bool> {
        if self.bin_cleans || pathspecs.is_empty() {
            return Ok(false);
        }
        if then.is_some() && !self.ignore_rules_go() {
            self.clean_after = Some((how, pathspecs.to_vec()));
            return Ok(false);
        }
        if let Some(nothing_done) = then {
            refuse_while_git_is_at_work(self.root, nothing_done)?;
        }
        let removed = self.clean(how, pathspecs)?;
        self.cleaned |= removed;
        Ok(removed)
    }

    /// Whether an ignore file is among what the discard throws away: a `.gitignore`, or the file
    /// `core.excludesFile` names when it is in the working tree.
    fn ignore_rules_go(&self) -> bool {
        let own = || {
            // In process: a discard starts no git more for it.
            let file = crate::git::inproc::config_string(self.root, "core.excludesFile").ok()??;
            let file = Path::new(file.trim()).strip_prefix(self.root).ok()?;
            Some(file.to_string_lossy().replace('\\', "/"))
        };
        let lost = || self.lost.iter().chain(self.folder_files.values().flatten());
        lost().any(|path| {
            path.rsplit('/')
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case(".gitignore"))
        }) || own().is_some_and(|own| lost().any(|path| *path == own))
    }

    /// The end of a discard's clean, once the rest is done: the one [`Guard::clean_first`] left for
    /// here, whether it deleted anything. With the bin on no `git clean` runs:
    /// the bin took every file the question named, and whatever git would delete now is something
    /// else (an ignored file whose rule went with the discard, one saved meanwhile). The folders
    /// left with nothing in them go, as git takes them.
    pub(crate) fn clean_last(&mut self) -> AppResult<bool> {
        let removed = match self.clean_after.take() {
            Some((how, pathspecs)) => self.clean(how, &pathspecs)?,
            None => false,
        };
        for folder in self.deleted.iter().filter(|path| path.ends_with('/')) {
            remove_folders_of_nothing(&Path::new(self.root).join(folder.trim_end_matches('/')));
        }
        let mut empty: BTreeSet<&str> = BTreeSet::new();
        for path in &self.deleted {
            let path = path.trim_end_matches('/');
            for (at, _) in path.match_indices('/') {
                let folder = &path[..=at];
                if self
                    .cleaned_folders
                    .iter()
                    .any(|cleaned| folder.starts_with(cleaned.as_str()))
                {
                    empty.insert(folder);
                }
            }
        }
        // The deepest first; one that still holds something stays (`remove_dir` refuses it).
        for folder in empty.into_iter().rev() {
            let _ = std::fs::remove_dir(Path::new(self.root).join(folder));
        }
        Ok(removed)
    }

    /// What this guard kept and moved aside, for the end of a discard ([`Outcome::say`]).
    pub(crate) fn outcome(&self) -> Outcome {
        Outcome {
            kept: self.kept.clone(),
            blocked: self.blocked.clone(),
            aside: self.aside.clone(),
            binned: self.binned,
            saved: self.saved.clone(),
            unstaged_in: Vec::new(),
        }
    }

    /// The end of a discard: `done`, what the rest of it said, with the repositories that
    /// stayed and why: those `git clean` kept (`left`, [`Guard::nested_repositories`]) and those this
    /// guard kept out, and what stood in the way of a file and stayed. An
    /// [`AppError::PartlyDone`] when `anything_else` was discarded, else a refusal; "(in the
    /// Trash)" only when the bin took something (B3).
    pub(crate) fn say(
        &self,
        done: AppResult<()>,
        left: &[String],
        anything_else: bool,
    ) -> AppResult<()> {
        self.outcome().say(self.root, done, left, anything_else)
    }

    /// `result`, the end of what this guard took part in: once the bin took files, an error
    /// after it says they are there, as an [`AppError::PartlyDone`] (code review 2026-11-26,
    /// section 13, R3): git failing then (another git took `index.lock` meanwhile, a hook) leaves
    /// them out of the working tree.
    pub(crate) fn finish<T>(&self, result: AppResult<T>) -> AppResult<T> {
        let result = match (&self.hook_said, result) {
            (Some(said), Ok(_)) => Err(AppError::PartlyDone(
                super::partial::post_checkout_failed_message("The files were put back", None, said),
            )),
            (_, result) => result,
        };
        if !self.binned {
            return match result {
                // The clean came first ([`Guard::clean_first`]): not an error alone.
                Err(error) if self.cleaned && !matches!(error, AppError::PartlyDone(_)) => {
                    Err(AppError::PartlyDone(format!(
                        "The untracked files to discard were deleted, then git failed: {}.",
                        git_message(&error).trim().trim_end_matches('.')
                    )))
                }
                result => result,
            };
        }
        let bin = crate::trash::bin_name();
        result.map_err(|error| match error {
            AppError::PartlyDone(message) if message.contains(&format!("in the {bin}")) => {
                AppError::PartlyDone(message)
            }
            AppError::PartlyDone(message) => {
                let stop = if message.trim_end().ends_with('.') {
                    ""
                } else {
                    "."
                };
                AppError::PartlyDone(format!(
                    "{}{stop} What was discarded is in the {bin}.",
                    message.trim_end()
                ))
            }
            error => AppError::PartlyDone(format!(
                "The {bin} took the files to discard, then git failed: {}. The files are in \
                 the {bin}: put them back from there to have them where they were.",
                git_message(&error).trim().trim_end_matches('.')
            )),
        })
    }

    /// Marks again *Assume Unchanged* the files that had the mark and a staged change, after the
    /// `git reset` of a discard to `HEAD` rewrote their index entries without it
    /// ([`Guard::plan_discarding`]): their row would come back changed, as git then sees it. One
    /// `git update-index` per command line, only when there is such a file.
    /// A file the index added is out of it after the reset, an untracked file, and keeps no mark
    /// (`update-index` refused it, *Unable to mark file*, after the discard had run: the
    /// counter-review of 2026-12-06).
    pub(crate) fn mark_assumed_again(&self) -> AppResult<()> {
        let again: Vec<String> = self
            .assumed_staged
            .iter()
            .filter(|file| !self.assumed_added.contains(*file))
            .cloned()
            .collect();
        if again.is_empty() {
            return Ok(());
        }
        run_or_one_by_one(self.root, &["update-index", "--assume-unchanged"], &again)
    }

    /// Takes back the staged change of the files marked *Assume Unchanged* under a folder
    /// restored to `HEAD` by `git restore --source=HEAD --staged --worktree`, which leaves them
    /// out by name ([`Guard::restore`]): what *Discard all changes* does with its `git reset`
    /// (577b0d76). `git reset HEAD -- <files>` puts their index entries back at `HEAD`'s and
    /// leaves their working tree; it drops their mark, which [`Guard::mark_assumed_again`] puts
    /// back. Nothing runs when there is no such file.
    pub(crate) fn unstage_assumed(&self) -> AppResult<()> {
        if self.assumed_staged.is_empty() {
            return Ok(());
        }
        run_or_one_by_one(
            self.root,
            &["reset", "-q", "HEAD"],
            &literal_pathspecs(&self.assumed_staged),
        )?;
        self.mark_assumed_again()
    }

    /// Reads the files marked *Assume Unchanged* now, before a `git reset` that rewrites their
    /// index entries and drops the mark (a file with a staged change, code review 2026-11-26,
    /// counter-review of phase 2). In process, or one `git ls-files -v`.
    pub(crate) fn read_assumed(&mut self) -> AppResult<()> {
        self.assumed().map(|_| ())
    }

    /// The files marked *Assume Unchanged*: in process, or one `git ls-files -v`.
    fn assumed(&mut self) -> AppResult<&BTreeSet<String>> {
        if self.assumed.is_none() {
            let (assumed, skipped) = locally_marked_files(self.root)?;
            self.assumed = Some(assumed);
            self.skipped = Some(skipped);
        }
        Ok(self.assumed.as_ref().expect("just read"))
    }

    /// The files of `pathspecs` given exactly (not through a folder) that are marked *Assume
    /// Unchanged* and are files or links on disk: a link too is written over (the roadmap's
    /// *Trovati dalla fase 4*, as [`Guard::skip_worktree_given`]). Read only when there is a
    /// pathspec.
    fn assumed_given(&mut self, pathspecs: &[String]) -> AppResult<Vec<String>> {
        if pathspecs.is_empty() {
            return Ok(Vec::new());
        }
        let root = self.root;
        let assumed = self.assumed()?;
        Ok(pathspecs
            .iter()
            .map(|pathspec| plain(pathspec))
            .filter(|path| assumed.contains(*path))
            .filter(|path| {
                std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|m| !m.is_dir())
            })
            .map(str::to_string)
            .collect())
    }

    /// The files of `paths` (given exactly) that are marked *Skip Worktree* and are files or
    /// links on disk: what a restore writes over that no status lists. Read only when there is a path,
    /// with the files marked *Assume Unchanged* ([`Guard::assumed`]).
    fn skip_worktree_given(&mut self, paths: &[String]) -> AppResult<Vec<String>> {
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        self.assumed()?;
        let root = self.root;
        let skipped = self.skipped.as_ref().expect("read with the assumed files");
        Ok(paths
            .iter()
            .filter(|path| skipped.contains(path.as_str()))
            .filter(|path| {
                std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|m| !m.is_dir())
            })
            .cloned()
            .collect())
    }

    /// Whether `pathspec` may cover files other than one named exactly: `.`, or a folder on disk
    /// that is not a gitlink of the index (a submodule or an embedded repository, with no file
    /// under it). A folder with a `.git` is a gitlink only when the index says so: a tracked
    /// folder someone ran `git init` in holds its files still (code review 2026-11-26, section
    /// 13, R9). One or two `stat`s; one `git ls-files` for a folder with a `.git`, once.
    fn covers_others(&mut self, pathspec: &str) -> bool {
        let path = plain(pathspec).trim_end_matches('/');
        if path == "." || path.is_empty() {
            return true;
        }
        let dir = Path::new(self.root).join(path);
        if !std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir()) {
            return false;
        }
        if !is_a_repository(&dir) {
            return true;
        }
        let root = self.root;
        let gitlink = *self.gitlinks.entry(path.to_string()).or_insert_with(|| {
            git_exec(
                root,
                &[
                    "ls-files",
                    "-z",
                    "--stage",
                    "--",
                    &format!(":(literal){path}"),
                ],
            )
            .is_ok_and(|out| {
                out.split('\0').any(|entry| {
                    entry
                        .split_once('\t')
                        .is_some_and(|(meta, name)| meta.starts_with("160000 ") && name == path)
                })
            })
        });
        !gitlink
    }
}

/// `pathspec` without its `:(literal)` prefix.
fn plain(pathspec: &str) -> &str {
    pathspec.strip_prefix(":(literal)").unwrap_or(pathspec)
}

/// The path of a pathspec as [`Guard::reaching`] holds it: without `:(literal)` and a `/` at the
/// end, `.` for the whole tree.
fn path_of(pathspec: &str) -> &str {
    let path = plain(pathspec).trim_end_matches('/');
    if path.is_empty() { "." } else { path }
}

/// Of `pathspecs`, the paths (as [`Guard::reaching`] holds them) that are one of `changes` or a
/// folder above one: a lookup per folder above each change, stopping once every path is found.
fn reaching_pathspecs<'a>(
    pathspecs: &[String],
    changes: impl Iterator<Item = &'a str>,
) -> HashSet<String> {
    let given: HashSet<&str> = pathspecs.iter().map(|pathspec| path_of(pathspec)).collect();
    let mut reaching = HashSet::new();
    for change in changes {
        if given.contains(".") {
            reaching.insert(".".to_string());
        }
        let change = change.trim_end_matches('/');
        let folders = change.match_indices('/').map(|(at, _)| &change[..at]);
        for path in std::iter::once(change).chain(folders) {
            if given.contains(path) {
                reaching.insert(path.to_string());
            }
        }
        if reaching.len() == given.len() {
            break;
        }
    }
    reaching
}

/// The `paths` (from the top) that are gitlinks of the revision `rev`: one `git ls-tree`, its
/// names matched exactly; nothing without a path.
fn gitlinks_of(root: &str, rev: &str, paths: &[String]) -> AppResult<HashSet<String>> {
    Ok(modes_in(root, rev, paths)?
        .into_iter()
        .filter(|(_, mode)| mode == "160000")
        .map(|(path, _)| path)
        .collect())
}

/// The mode of each of `paths` (from the top) that the revision `rev` has (`100644`, `120000`,
/// `160000`, `040000`…): one `git ls-tree` per command line, its names matched exactly and read
/// literally (`--literal-pathspecs`: a name at the top starting with `:` is pathspec magic to git
/// otherwise, and was found nowhere; counter-review of phase 2a); nothing without a path.
fn modes_in(root: &str, rev: &str, paths: &[String]) -> AppResult<HashMap<String, String>> {
    let mut modes = HashMap::new();
    for batch in command_line_batches(paths) {
        let mut args = vec!["--literal-pathspecs", "ls-tree", "-z", rev, "--"];
        args.extend(batch.iter().map(String::as_str));
        for entry in git_exec(root, &args)?.split('\0') {
            if let Some((meta, name)) = entry.split_once('\t')
                && let Some(mode) = meta.split(' ').next()
                && batch.iter().any(|path| path == name)
            {
                modes.insert(name.to_string(), mode.to_string());
            }
        }
    }
    Ok(modes)
}

/// The files a restore writes that may find something in their way, from `diff` (`true` with a
/// gitlink): the deleted ones, those in conflict but when the restore leaves them
/// ([`Conflicts::Kept`]: git writes nothing there), and the gitlinks whose folder is a file now.
fn written_by(diff: &WorktreeDiff, conflicts: Conflicts) -> Vec<(String, bool)> {
    let kept = |file: &String| conflicts == Conflicts::Kept && diff.unmerged.contains(file);
    let mut written: Vec<(String, bool)> = diff
        .deleted
        .iter()
        .filter(|file| !kept(file))
        .map(|file| (file.clone(), false))
        .collect();
    if conflicts != Conflicts::Kept {
        written.extend(diff.unmerged.iter().map(|file| (file.clone(), false)));
    }
    written.extend(
        diff.gitlinks_in_the_way
            .iter()
            .filter(|file| !kept(file))
            .map(|file| (file.clone(), true)),
    );
    written
}

/// What a `git diff` of the working tree lists ([`worktree_diff`]).
struct WorktreeDiff {
    /// Changed, added or of another type: what the restore replaces.
    changed: Vec<String>,
    /// Of `changed`, those `base` lacks (old mode `000000`): added by the index.
    added: Vec<String>,
    /// Deleted: missing, or something else in the way of the file ([`in_the_way`]), a
    /// repository at its very path included (`:100644 160000 … T`).
    deleted: Vec<String>,
    /// In conflict.
    unmerged: Vec<String>,
    /// Gitlinks (a submodule, an embedded repository) whose folder is a file or a link now, or is gone with
    /// one above it ([`in_the_way`] tells): git deletes it to make the folder (code review 2026-11-26, section 13, counter-review of 9a).
    gitlinks_in_the_way: Vec<String>,
    /// Gitlinks at another commit than `base` (of the index's, for one marked *Assume
    /// Unchanged*): never a change to restore (a checkout does not move a submodule), but a
    /// `git reset` rewrites the entry of one whose staged commit differs, and drops its mark.
    gitlinks_moved: Vec<String>,
}

/// The files under `pathspecs` whose working tree differs from `base` (`HEAD`), or from the
/// index without one, sorted by what a restore does to them ([`WorktreeDiff`]); with
/// `only_deleted` only the deleted ones, those in conflict and those of another type. A
/// submodule's folder is never a change (it is never moved; the work inside is not looked at,
/// `--ignore-submodules=dirty`), but a gitlink whose folder is a file or a link now is said, and
/// a file or a link that a repository replaced at its very path is deleted. One `git diff --raw`
/// per command line; nothing without a pathspec.
fn worktree_diff(
    root: &str,
    base: Option<&str>,
    pathspecs: &[String],
    only_deleted: bool,
) -> AppResult<WorktreeDiff> {
    let mut diff = WorktreeDiff {
        changed: Vec::new(),
        added: Vec::new(),
        deleted: Vec::new(),
        unmerged: Vec::new(),
        gitlinks_in_the_way: Vec::new(),
        gitlinks_moved: Vec::new(),
    };
    for batch in command_line_batches(pathspecs) {
        let mut args = vec![
            "diff",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-renames",
            "--ignore-submodules=dirty",
        ];
        if only_deleted {
            args.push("--diff-filter=DTU");
        }
        args.extend(base);
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        let out = git_exec(root, &args)?;
        // `:<old mode> <new mode> <old id> <new id> <status>\0<path>\0` (`--no-renames`: one
        // path).
        let mut fields = out.split('\0');
        while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
            let mut parts = meta.trim_start_matches(':').split(' ');
            let (Some(old), Some(new), Some(status)) = (parts.next(), parts.next(), parts.nth(2))
            else {
                continue;
            };
            let list = match status.chars().next() {
                Some('U') => &mut diff.unmerged,
                // A gitlink replaced by a file or a link, or whose folder is gone: a file may stand where a
                // folder above it goes.
                _ if old == "160000" && new != "160000" => &mut diff.gitlinks_in_the_way,
                _ if old == "160000" && new == "160000" && !only_deleted => {
                    &mut diff.gitlinks_moved
                }
                // A file or a link replaced by a repository at its very path (` T`, `rm f;
                // git clone … f`): git deletes the repository, history and all, to write the
                // file, as it does a folder where a file goes; listed as deleted, the folder is
                // then in the way ([`in_the_way`]) and kept, being a repository (found by phase
                // 5 of the restructuring's leftovers).
                _ if new == "160000" && matches!(old, "100644" | "100755" | "120000") => {
                    &mut diff.deleted
                }
                _ if old == "160000" || new == "160000" => continue,
                Some('D') => &mut diff.deleted,
                Some(_) if only_deleted => continue,
                Some(_) => {
                    if old == "000000" {
                        diff.added.push(path.to_string());
                    }
                    &mut diff.changed
                }
                None => continue,
            };
            list.push(path.to_string());
        }
    }
    for list in [
        &mut diff.changed,
        &mut diff.added,
        &mut diff.deleted,
        &mut diff.unmerged,
        &mut diff.gitlinks_in_the_way,
        &mut diff.gitlinks_moved,
    ] {
        list.sort_unstable();
        list.dedup();
    }
    Ok(diff)
}

// ---------------------------------------------------------------------------------------------
// What stands where git writes a file.
// ---------------------------------------------------------------------------------------------

/// Something of the user's where a restore writes a tracked file, which git deletes to write the
/// file with no word (`checkout_entry` removes a folder with all it holds, `remove_subtree`, and
/// unlinks a file where a folder goes), though `git status` lists only the file as deleted (code
/// review 2026-11-26, section 13, R1 and R2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InTheWay {
    /// The file `file` is a folder on disk now (R1).
    Folder { file: String },
    /// `at`, a file or a link on disk, stands where a folder of `file`'s path goes (R2).
    File { at: String, file: String },
}

impl InTheWay {
    /// What is in the way, from the top: the folder, or the file or the link.
    pub(crate) fn path(&self) -> &str {
        match self {
            Self::Folder { file } => file,
            Self::File { at, .. } => at,
        }
    }
}

/// What stands in the way of the `files` a restore writes (paths from the top, `true` with a
/// gitlink, whose folder is in no one's way): a folder where one goes ([`InTheWay::Folder`]),
/// a file or a link where a folder of its path goes ([`InTheWay::File`], each once). One `lstat`
/// per file and per folder above it, each folder once. The rule *Undo Stash Apply* had alone
/// (code review 2026-11-26, section 13, R1), used by every restore of the module.
pub(crate) fn in_the_way(root: &str, files: &[(&str, bool)]) -> Vec<InTheWay> {
    let mut found = Vec::new();
    // Whether each folder looked at is a folder (or is not there: git makes it).
    let mut folders: HashMap<String, bool> = HashMap::new();
    let mut files_at = HashSet::new();
    'files: for (file, gitlink) in files {
        let file = file.trim_end_matches('/');
        for (at, _) in file.match_indices('/') {
            let folder = &file[..at];
            let real = *folders.entry(folder.to_string()).or_insert_with(|| {
                std::fs::symlink_metadata(Path::new(root).join(folder))
                    .map_or(true, |meta| meta.is_dir())
            });
            if !real {
                if files_at.insert(folder.to_string()) {
                    found.push(InTheWay::File {
                        at: folder.to_string(),
                        file: file.to_string(),
                    });
                }
                continue 'files;
            }
        }
        let meta = std::fs::symlink_metadata(Path::new(root).join(file));
        if !gitlink && meta.as_ref().is_ok_and(|meta| meta.is_dir()) {
            found.push(InTheWay::Folder {
                file: file.to_string(),
            });
        } else if *gitlink
            && meta.is_ok_and(|meta| !meta.is_dir())
            && files_at.insert(file.to_string())
        {
            // A gitlink's folder is a file or a link now: git deletes it to make the folder.
            found.push(InTheWay::File {
                at: file.to_string(),
                file: file.to_string(),
            });
        }
    }
    found
}

/// The sentences that say why what stood in the way of a file stayed ([`Blocked`]), `None`
/// without any; paths from the top of the repository, each after `prefix` (a submodule's path
/// and `/`, or nothing).
pub(crate) fn in_the_way_sentence(blocked: &[Blocked], prefix: &str) -> Option<String> {
    let bin = crate::trash::bin_name();
    let named = |filter: &dyn Fn(&Blocked) -> bool| -> Vec<String> {
        blocked
            .iter()
            .filter(|blocked| filter(blocked))
            .map(|blocked| match &blocked.way {
                InTheWay::Folder { file } => format!("{prefix}{file}/"),
                InTheWay::File { at, .. } => format!("{prefix}{at}"),
            })
            .collect()
    };
    let mut sentences = Vec::new();
    let repositories = named(&|blocked| blocked.repository);
    if !repositories.is_empty() {
        let list: Vec<&String> = repositories.iter().collect();
        let (is, it) = if list.len() == 1 {
            ("it is a folder where git has a file, and it holds", "it")
        } else {
            (
                "they are folders where git has files, and they hold",
                "them",
            )
        };
        sentences.push(format!(
            "{} stayed: {is} a Git repository, which putting the file back would delete with its \
             history, and CtrlGit does not delete repositories. Move {it} out of the way, then \
             discard again.",
            quoted_names(&list)
        ));
    }
    let folders =
        named(&|blocked| !blocked.repository && matches!(blocked.way, InTheWay::Folder { .. }));
    let files = named(&|blocked| matches!(blocked.way, InTheWay::File { .. }));
    // What the list may miss: the files in a folder, or an ignored file itself.
    for (paths, is, shows) in [
        (
            folders,
            (
                "a folder where git has a file",
                "folders where git has files",
            ),
            ("all it holds", "all they hold"),
        ),
        (
            files,
            (
                "a file where git has a folder",
                "files where git has folders",
            ),
            ("it", "them"),
        ),
    ] {
        if paths.is_empty() {
            continue;
        }
        let list: Vec<&String> = paths.iter().collect();
        let (is, it, shows) = if list.len() == 1 {
            (format!("it is {}", is.0), "it", shows.0)
        } else {
            (format!("they are {}", is.1), "them", shows.1)
        };
        sentences.push(format!(
            "{} stayed: {is}, which putting back what git has would delete, and the list of \
             changes may not show {shows}. Move {it} out of the way, or turn on Move \
             discarded files to the {bin} in Settings, then discard again.",
            quoted_names(&list)
        ));
    }
    (!sentences.is_empty()).then(|| sentences.join(" "))
}

/// [`refuse_names_not_utf8`], but for the names git gave whole ([`Guard::names_from_git`]).
fn refuse_names_not_from_git(
    root: &str,
    batch: &[String],
    names_from_git: &HashSet<String>,
) -> AppResult<()> {
    if names_from_git.is_empty() {
        return refuse_names_not_utf8(root, batch);
    }
    let others: Vec<String> = batch
        .iter()
        .filter(|pathspec| !names_from_git.contains(plain(pathspec)))
        .cloned()
        .collect();
    refuse_names_not_utf8(root, &others)
}

/// Writes again the files of `pathspecs` that git wrote, then deleted under the other name it was
/// given: of `Readme.txt` and `readme.txt` on a disk that ignores case, it writes the one the version
/// has, then removes the one it lacks, which is the same file. Nothing without two such names; then
/// one `git ls-files`, and one `git checkout-index` when a file is missing.
fn put_back_a_twin_deleted(root: &str, pathspecs: &[String]) -> AppResult<()> {
    let twins: Vec<String> =
        super::letter_case::with_a_twin(pathspecs.iter().map(|pathspec| plain(pathspec)))
            .into_iter()
            .map(str::to_string)
            .collect();
    if twins.is_empty() {
        return Ok(());
    }
    for batch in command_line_batches(&literal_pathspecs(&twins)) {
        let mut args = vec!["ls-files", "-z", "--deleted", "--"];
        args.extend(batch.iter().map(String::as_str));
        let missing = git_exec(root, &args)?;
        if !missing.is_empty() {
            git_exec_stdin(
                root,
                &["checkout-index", "-q", "-u", "-z", "--stdin"],
                &missing,
            )?;
        }
    }
    Ok(())
}

/// Drops from `files` (paths from the top) each one under a folder that is in `files` too.
fn drop_nested(files: &mut Vec<String>) {
    let all: HashSet<String> = files
        .iter()
        .map(|file| file.trim_end_matches('/').to_string())
        .collect();
    files.retain(|file| {
        let file = file.trim_end_matches('/');
        !file
            .match_indices('/')
            .any(|(at, _)| all.contains(&file[..at]))
    });
}

/// Refuses, on Windows, an action that would delete one of `files` whose name Windows reads as another
/// file's: `odd.`, made by WSL or by an archive, is `odd` to git, which deleted that one (WINDOWS-4 of
/// the search for lost work).
fn refuse_read_as_another(files: &[String], nothing_done: &str) -> AppResult<()> {
    if !cfg!(windows) {
        return Ok(());
    }
    let odd: Vec<&String> = files
        .iter()
        .filter(|file| super::letter_case::windows_reads_as_another(file.trim_end_matches('/')))
        .collect();
    let Some(first) = odd.first() else {
        return Ok(());
    };
    let (ends, it) = if odd.len() == 1 {
        ("ends", "it")
    } else {
        ("end", "them")
    };
    Err(AppError::Refused(format!(
        "{nothing_done}: {} {ends} with a dot or a space, which Windows drops: git would delete '{}' \
         instead. Rename or delete {it} with the program that made {it} (WSL, for one), then try again.",
        quoted_names(&odd),
        first
            .trim_end_matches('/')
            .split('/')
            .map(|part| part.trim_end_matches(['.', ' ']))
            .collect::<Vec<_>>()
            .join("/")
    )))
}

/// Refuses names that are not UTF-8 among the `files` a discard is about to hand to the bin:
/// the bin can't be handed them, and git would then delete them with no copy (code review
/// 2026-11-26, section 13, R7). Turning the bin off is said as a way only for a file the discard
/// rewrites: one the clean deletes (`cleaned`, as handed to the bin) is refused with the bin off
/// too ([`refuse_cleaned_names_not_utf8`], B1; the screen tests of 2026-12-01). A `stat` per
/// name holding `�`.
fn refuse_binned_names_not_utf8(
    root: &str,
    files: &[String],
    cleaned: &HashSet<&str>,
    nothing_done: &str,
) -> AppResult<()> {
    let Some(file) = first_not_utf8(root, files.iter().map(String::as_str))? else {
        return Ok(());
    };
    let bin = crate::trash::bin_name();
    let (does, way) = if cleaned.contains(file) {
        ("deletes", String::new())
    } else {
        (
            "writes over",
            format!(", or turn off Move discarded files to the {bin} in Settings"),
        )
    };
    Err(AppError::Refused(format!(
        "{nothing_done}: '{file}' has a name that is not valid UTF-8, which CtrlGit can't hand to \
         the {bin} before git {does} it. Rename it{way}, then try again."
    )))
}

/// Refuses, with the bin off, a clean that would delete a file or folder whose name is not UTF-8
/// (in `cleaned`, or in a folder of it that goes whole): such names are read with `�`, two of them
/// read the same, and the check after the question could not tell one saved since from the one it
/// named (code review 2026-12-01, B1). With the bin on [`refuse_binned_names_not_utf8`] refuses
/// them. A `stat` per name holding `�`.
fn refuse_cleaned_names_not_utf8(
    root: &str,
    cleaned: &UntrackedListing,
    nothing_done: &str,
) -> AppResult<()> {
    let names = cleaned
        .files
        .iter()
        .chain(cleaned.inside.values().flatten());
    let Some(name) = first_not_utf8(root, names.map(|name| name.trim_end_matches('/')))? else {
        return Ok(());
    };
    Err(AppError::Refused(format!(
        "{nothing_done}: '{name}' has a name that is not valid UTF-8, which CtrlGit can't name \
         exactly: the question could not tell it from another file saved since with a name that \
         reads the same. Rename it, then try again."
    )))
}

/// `:(exclude,literal)` pathspecs for the files of `assumed` that a folder of `pathspecs` (or
/// `.`) covers; not one given exactly.
fn excluded_under(pathspecs: &[String], assumed: &BTreeSet<String>) -> Vec<String> {
    let mut excluded = BTreeSet::new();
    for pathspec in pathspecs {
        let path = plain(pathspec).trim_end_matches('/');
        if path == "." || path.is_empty() {
            excluded.extend(assumed.iter().cloned());
            continue;
        }
        let folder = format!("{path}/");
        excluded.extend(
            assumed
                .range(folder.clone()..)
                .take_while(|file| file.starts_with(&folder))
                .cloned(),
        );
    }
    excluded
        .into_iter()
        .map(|file| format!(":(exclude,literal){file}"))
        .collect()
}

/// The files of the index marked *Assume Unchanged* (`git update-index --assume-unchanged`,
/// CtrlGit's *Assume Unchanged*): in process, or with one `git ls-files -v` (lowercase tags).
fn assume_unchanged_files(root: &str) -> AppResult<BTreeSet<String>> {
    Ok(locally_marked_files(root)?.0)
}

/// The files of the index marked *Assume Unchanged*, and those marked *Skip Worktree*, as `git
/// ls-files -v` tags them: in process ([`crate::git::inproc::locally_marked_files`], which in a
/// sparse checkout whose git clears the bit of a file on disk leaves out every Skip Worktree
/// file, those not on disk too, since nothing writes over them), or with one `git ls-files -v`
/// (lowercase tags; `S`).
pub(super) fn locally_marked_files(root: &str) -> AppResult<(BTreeSet<String>, BTreeSet<String>)> {
    if crate::git::inproc::enabled()
        && let Ok(marked) = crate::git::inproc::locally_marked_files(root)
    {
        return Ok(marked);
    }
    let out = git_exec_bytes(root, &["ls-files", "-v", "-z"])?;
    let (mut assumed, mut skipped) = (BTreeSet::new(), BTreeSet::new());
    for entry in out
        .split(|&b| b == 0)
        .filter(|entry| entry.len() >= 3 && entry[1] == b' ')
    {
        let path = String::from_utf8_lossy(&entry[2..]).into_owned();
        // `s` is both marks, as the in-process read gives it (counter-review of the review of
        // 2026-12-01: read as Assume Unchanged only, a restore git refuses binned the file).
        if entry[0].eq_ignore_ascii_case(&b's') {
            skipped.insert(path.clone());
        }
        if entry[0].is_ascii_lowercase() {
            assumed.insert(path);
        }
    }
    Ok((assumed, skipped))
}

/// Makes the index file say what git said of `files`, the files on disk the bin is about to take
/// (code review 2026-12-01b, A2). In a sparse checkout git clears the Skip Worktree bit of a file
/// it finds on disk as it reads the index, and lists and discards that file as any other;
/// CtrlGit's reads leave the index file as it is (`GIT_OPTIONAL_LOCKS=0`), so the bit is still
/// there, and once the bin took the file it counts again: `git checkout -- .` left the file out
/// and a checkout of its path failed. `git update-index --no-skip-worktree` of those files first,
/// what git's own discard writes with the bin off. Only files on disk: one that is not keeps its
/// bit, as git keeps it (a staged change of a file the patterns leave out stays out). Outside a
/// sparse checkout no process: one read of the configuration and of the index in process (with
/// in-process reads off, one `git config`); in one, one `git update-index` when such a file is
/// among them.
fn unmark_what_git_takes_for_any_file(
    root: &str,
    files: &[String],
    nothing_done: &str,
) -> AppResult<()> {
    let marked = skip_worktree_git_clears(root, files)?;
    if marked.is_empty() {
        return Ok(());
    }
    run_or_one_by_one(root, &["update-index", "--no-skip-worktree"], &marked).map_err(|error| {
        AppError::GitError(format!(
            "{nothing_done}: {}",
            super::partial::git_message(&error).trim()
        ))
    })
}

/// The files among `paths` (from the top, what the bin takes) whose entry in the index file has
/// the Skip Worktree bit, in a sparse checkout whose git clears it from a file it finds on disk
/// ([`crate::git::inproc_state::skip_worktree_in_index_file`]); none elsewhere. In process; else
/// one `git config` and, in such a sparse checkout, one `git ls-files -v` per command line with
/// git told to keep the bits as the file has them.
fn skip_worktree_git_clears(root: &str, paths: &[String]) -> AppResult<Vec<String>> {
    if crate::git::inproc::enabled()
        && let Ok(read) = crate::git::inproc_state::skip_worktree_in_index_file(root, paths)
    {
        return Ok(read.unwrap_or_default());
    }
    let on = |key: &str| {
        git_exec(root, &["config", "--type=bool", "--get", key])
            .is_ok_and(|value| value.trim() == "true")
    };
    if !on("core.sparseCheckout") || on("sparse.expectFilesOutsideOfPatterns") {
        return Ok(Vec::new());
    }
    let wanted: HashSet<&str> = paths.iter().map(String::as_str).collect();
    let mut marked = Vec::new();
    for batch in command_line_batches(&literal_pathspecs(paths)) {
        let mut args = vec![
            "-c",
            "sparse.expectFilesOutsideOfPatterns=true",
            "ls-files",
            "-v",
            "-z",
            "--",
        ];
        args.extend(batch.iter().map(String::as_str));
        let out = git_exec_bytes(root, &args)?;
        for entry in out
            .split(|&b| b == 0)
            .filter(|entry| entry.len() >= 3 && entry[1] == b' ')
        {
            let path = String::from_utf8_lossy(&entry[2..]);
            if entry[0].eq_ignore_ascii_case(&b's') && wanted.contains(path.as_ref()) {
                marked.push(path.into_owned());
            }
        }
    }
    marked.sort_unstable();
    marked.dedup();
    Ok(marked)
}

/// Runs `git <command> -- <paths>` in as few commands as fit; when one fails (a path vanished
/// meanwhile, say) its paths are tried one at a time, so the others are still handled and
/// the error is the failing path's.
fn run_or_one_by_one(root: &str, command: &[&str], paths: &[String]) -> AppResult<()> {
    for batch in command_line_batches(paths) {
        if git_exec_paths(root, command, batch).is_err() {
            for path in batch {
                git_exec_paths(root, command, std::slice::from_ref(path))?;
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The repositories a clean would delete.
// ---------------------------------------------------------------------------------------------

/// The folders in the untracked folders under `pathspecs` (`:(literal)` ones, `.` for the whole
/// tree) that `git clean -fd` would delete although they are repositories: one holding a `.git`
/// git does not take for a repository ([`git_keeps_as_a_repository`]: no `HEAD`, a half-copied
/// clone, a worktree whose record was pruned), and a bare repository ([`is_git_directory`], the
/// folder itself the Git directory: a local remote). CtrlGit keeps both, as it keeps every
/// repository (decided by Matteo on 2026-11-26 and 2026-11-27, M1). A walk of the untracked
/// folders that stops at every `.git` and every bare repository and never goes into an ignored
/// folder, which `clean` does not touch (B2): checked in process, or with one `git ls-files
/// --ignored --directory` when in-process reads are off. For `.` one `git ls-files --others
/// --directory` lists the untracked folders first.
pub(crate) fn kept_repositories(
    root: &str,
    pathspecs: &[String],
) -> AppResult<Vec<KeptRepository>> {
    kept_repositories_with(root, pathspecs, &mut None)
}

/// The untracked files and folders of the whole tree as `git ls-files --others
/// --exclude-standard --directory` lists them, read once for all the reads of one action
/// (`listed`, `None` until then).
fn untracked_of_the_whole_tree<'a>(
    root: &str,
    listed: &'a mut Option<Vec<String>>,
) -> AppResult<&'a [String]> {
    if listed.is_none() {
        *listed = Some(nul_separated(&git_exec(
            root,
            &[
                "ls-files",
                "-z",
                "--others",
                "--exclude-standard",
                "--directory",
            ],
        )?));
    }
    Ok(listed.as_deref().unwrap_or_default())
}

/// [`kept_repositories`], with the listing of the whole tree an action read already (`listed`).
fn kept_repositories_with(
    root: &str,
    pathspecs: &[String],
    listed: &mut Option<Vec<String>>,
) -> AppResult<Vec<KeptRepository>> {
    kept_and_refused_names(root, pathspecs, listed).map(|(kept, _)| kept)
}

/// [`kept_repositories_with`], and the untracked files the same walk met whose name git takes in no
/// index ([`git_refuses_the_name`]), ignored ones among them.
fn kept_and_refused_names(
    root: &str,
    pathspecs: &[String],
    listed: &mut Option<Vec<String>>,
) -> AppResult<(Vec<KeptRepository>, Vec<String>)> {
    let mut refused_names: Vec<String> = Vec::new();
    let mut pending: Vec<String> = Vec::new();
    for pathspec in pathspecs {
        let path = plain(pathspec);
        if path == "." {
            for path in untracked_of_the_whole_tree(root, listed)? {
                if path.ends_with('/') {
                    pending.push(path.clone());
                } else if git_refuses_the_name(path) {
                    refused_names.push(path.clone());
                }
            }
        } else if std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|m| m.is_dir()) {
            pending.push(format!("{}/", path.trim_end_matches('/')));
        }
    }
    // A folder git listed whose name is not UTF-8 reads with `�` and names nothing on disk:
    // the folder that holds it is looked at for it.
    let mut parents_of_odd_names = BTreeSet::new();
    pending.retain(|folder| {
        let odd = folder.contains('\u{FFFD}')
            && std::fs::symlink_metadata(Path::new(root).join(folder)).is_err();
        if odd {
            let parent = folder.trim_end_matches('/');
            let parent = parent.rfind('/').map_or("", |at| &parent[..=at]);
            parents_of_odd_names.insert(parent.to_string());
        }
        !odd
    });
    for parent in parents_of_odd_names {
        for entry in std::fs::read_dir(Path::new(root).join(&parent))
            .into_iter()
            .flatten()
            .flatten()
        {
            if entry.file_name().to_str().is_none()
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                refuse_a_repository_not_utf8(&entry.path())?;
            }
        }
    }
    pending.sort_unstable();
    pending.dedup();
    if pending.is_empty() {
        return Ok((Vec::new(), refused_names));
    }
    let repo = crate::git::inproc::enabled()
        .then(|| crate::git::inproc::open(root).ok())
        .flatten();
    let mut ignored = IgnoredFolders::new(root, repo.as_ref(), &pending)?;
    let mut kept = Vec::new();
    while let Some(folder) = pending.pop() {
        if ignored.ignores(&folder) {
            continue;
        }
        let dir = Path::new(root).join(&folder);
        if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
            if let Some(file) = git_would_wait_on(&dir) {
                return Err(AppError::Refused(format!(
                    "CtrlGit stopped before git ran: '{}' is not a file but a FIFO or a device, \
                     which git would wait on for good as it looks at '{folder}' (git status does \
                     too). Remove it, then try again.",
                    file.display()
                )));
            }
            if !git_keeps_as_a_repository(&dir) {
                kept.push(KeptRepository {
                    path: folder,
                    bare: false,
                });
            }
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut subfolders = Vec::new();
        let mut names = HashSet::new();
        for entry in entries.flatten() {
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            // A link is never followed (`git clean` deletes the link alone); a name that is not
            // UTF-8 can't be handed to git.
            if let Some(name) = entry.file_name().to_str() {
                if matches!(name, "HEAD" | "objects" | "refs" | "packed-refs") {
                    names.insert(name.to_string());
                }
                if is_dir {
                    subfolders.push(format!("{folder}{name}/"));
                } else if git_refuses_the_name(name) || git_refuses_the_name(&folder) {
                    refused_names.push(format!("{folder}{name}"));
                }
            } else if is_dir {
                refuse_a_repository_not_utf8(&entry.path())?;
            }
        }
        // A bare repository, damaged too: what a Git directory holds, with no `.git` (a few
        // stats more, only for a folder that has `objects` and one of the others).
        if may_be_bare(&names) && is_bare_to_keep(&dir) {
            kept.push(KeptRepository {
                path: folder,
                bare: true,
            });
            continue;
        }
        pending.extend(subfolders);
    }
    // Folders given one inside another reach the same repositories twice.
    kept.sort_by(|a, b| a.path.cmp(&b.path));
    kept.dedup();
    Ok((kept, refused_names))
}

/// The ignored folders, as `git clean` without `-x` sees them: in process (gix's exclude stack,
/// the same `.gitignore` files, `info/exclude` and `core.excludesFile`), or the folders one `git
/// ls-files --others --ignored --directory` lists under the folders walked.
enum IgnoredFolders<'r> {
    InProcess(Box<gix::AttributeStack<'r>>),
    Listed(HashSet<String>),
}

impl<'r> IgnoredFolders<'r> {
    /// For the walk of `folders`, with `repo` opened in process (`None` when in-process reads are
    /// off or failed: one `git ls-files` then).
    fn new(
        root: &str,
        repo: Option<&'r crate::git::inproc::Repo>,
        folders: &[String],
    ) -> AppResult<Self> {
        if let Some(stack) = repo.and_then(|repo| {
            let index = crate::git::inproc::index_of(repo).ok()?;
            repo.excludes(
                &index,
                None,
                gix::worktree::stack::state::ignore::Source::WorktreeThenIdMappingIfNotSkipped,
            )
            .ok()
        }) {
            return Ok(Self::InProcess(Box::new(stack)));
        }
        let pathspecs = literal_pathspecs(folders);
        let mut listed = HashSet::new();
        for batch in command_line_batches(&pathspecs) {
            let mut args = vec![
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
                "--",
            ];
            args.extend(batch.iter().map(String::as_str));
            listed.extend(
                nul_separated(&git_exec(root, &args)?)
                    .into_iter()
                    .filter(|path| path.ends_with('/')),
            );
        }
        Ok(Self::Listed(listed))
    }

    /// Whether the folder (from the top, ending in `/`) is ignored, or under one that is.
    fn ignores(&mut self, folder: &str) -> bool {
        match self {
            Self::InProcess(stack) => stack
                .at_entry(folder, Some(gix::index::entry::Mode::DIR))
                .is_ok_and(|platform| platform.is_excluded()),
            Self::Listed(listed) => folder
                .match_indices('/')
                .any(|(at, _)| listed.contains(&folder[..=at])),
        }
    }
}

/// Of `lost`, the files a discard throws away, what the `.gitignore` files of the last commit ignore:
/// a folder they ignore named whole. Read only when a `.gitignore` is in `lost`, so in a discard
/// that takes one back; in process, and nothing named when that can't be read.
pub(super) fn no_longer_ignored(root: &str, lost: &[String]) -> Vec<String> {
    let is_rules = |path: &String| {
        let name = path.rsplit('/').next();
        name.is_some_and(|name| name.eq_ignore_ascii_case(".gitignore"))
    };
    if !lost.iter().any(is_rules) {
        return Vec::new();
    }
    let ignored = |repo: &crate::git::inproc::Repo| -> Option<Vec<String>> {
        let committed = repo
            .index_from_tree(&repo.head_tree_id_or_empty().ok()?)
            .ok()?;
        let source = gix::worktree::stack::state::ignore::Source::IdMapping;
        let mut rules = repo.excludes(&committed, None, source).ok()?;
        let mut ignores = |path: &str, mode| {
            let there = rules.at_entry(path, Some(mode));
            there.is_ok_and(|there| there.is_excluded())
        };
        let mut found = BTreeSet::new();
        let mut looked_at: HashMap<&str, bool> = HashMap::new();
        for path in lost {
            let folder = path
                .match_indices('/')
                .map(|(at, _)| &path[..=at])
                .find(|folder| {
                    *looked_at
                        .entry(folder)
                        .or_insert_with(|| ignores(folder, gix::index::entry::Mode::DIR))
                });
            let is_there = || committed.entry_by_path(path.as_str().into()).is_some();
            if let Some(folder) = folder {
                if !is_there() {
                    found.insert(folder.to_string());
                }
            } else if !path.ends_with('/')
                && ignores(path, gix::index::entry::Mode::FILE)
                && !is_there()
            {
                found.insert(path.clone());
            }
        }
        Some(found.into_iter().collect())
    };
    crate::git::inproc::open(root)
        .ok()
        .and_then(|repo| ignored(&repo))
        .unwrap_or_else(|| {
            log::debug!("the last commit's ignore rules could not be read in {root}");
            Vec::new()
        })
}

/// Whether `git clean -fd` keeps the folder `dir` that holds a `.git` as a repository: git's
/// `is_nonbare_repository_dir` (Git 2.55, `setup.c`), with `read_gitfile_gently` as git reads a
/// `.git` file: its links followed; a folder (or a link to one) that is a Git directory
/// ([`git_directory`]); a regular file of at most 1 MiB that starts with `gitdir: ` and names a
/// Git directory (relative to `dir`, the newlines at its end dropped); and a file git can't open
/// or read, which it keeps to be safe. Anything else git deletes with the folder: a `.git`
/// larger than 1 MiB (git does not read it, code review 2026-11-26, merge of wave 1, U2), a FIFO
/// or a device (never opened to wait on, M5), a link that leads nowhere, a file in another
/// format. Where git's answer can't be known (the `commondir` of the Git directory named is not
/// read), not kept: CtrlGit keeps the folder itself, which costs nothing but a note.
fn git_keeps_as_a_repository(dir: &Path) -> bool {
    match read_dot_git(dir) {
        DotGit::Folder(gitdir) | DotGit::Names(gitdir) => git_directory(&gitdir) == Some(true),
        DotGit::Kept => true,
        DotGit::NoRepository => false,
    }
}

/// What git makes of `<dir>/.git` ([`read_dot_git`]).
enum DotGit {
    /// A folder (or a link to one): it is the Git directory, if any.
    Folder(PathBuf),
    /// A `.git` file naming this Git directory.
    Names(PathBuf),
    /// A file git can't open or read: kept to be safe.
    Kept,
    /// Nothing git takes for a repository.
    NoRepository,
}

/// `<dir>/.git` as git's `read_gitfile_gently` reads it: `stat` first (links followed; failing,
/// no repository), a folder is looked at as a Git directory, anything but a regular file (a
/// FIFO, a device) or a file larger than 1 MiB is no repository, and only a regular file is
/// opened, never waited on. A folder is never opened: on Windows opening one fails, and a
/// `.git` folder made unreadable would have been taken for a file git keeps (counter-review of
/// phase 5b).
fn read_dot_git(dir: &Path) -> DotGit {
    use crate::contained::Refusal;
    let dot_git = dir.join(".git");
    let Ok(meta) = std::fs::metadata(&dot_git) else {
        return DotGit::NoRepository;
    };
    if meta.is_dir() {
        return DotGit::Folder(dot_git);
    }
    if !meta.is_file() || meta.len() > crate::git::gitdir::SMALL_FILE_LIMIT {
        return DotGit::NoRepository;
    }
    let text =
        match crate::contained::read_small_file(&dot_git, crate::git::gitdir::SMALL_FILE_LIMIT) {
            Ok(text) => text,
            // Open or read failed (git's `READ_GITFILE_ERR_OPEN_FAILED`, `_READ_FAILED`).
            Err(Refusal::Unreadable(_)) => return DotGit::Kept,
            // A folder now, swapped in since the `stat`.
            Err(Refusal::Folder) => return DotGit::Folder(dot_git),
            Err(_) => return DotGit::NoRepository,
        };
    let Some(path) = text.strip_prefix(b"gitdir: ") else {
        return DotGit::NoRepository;
    };
    let mut end = path.len();
    while end > 0 && matches!(path[end - 1], b'\n' | b'\r') {
        end -= 1;
    }
    if end == 0 {
        return DotGit::NoRepository;
    }
    #[cfg(unix)]
    let named = {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(&path[..end]))
    };
    #[cfg(not(unix))]
    let named = match std::str::from_utf8(&path[..end]) {
        Ok(path) => PathBuf::from(path),
        Err(_) => return DotGit::NoRepository,
    };
    DotGit::Names(dir.join(named))
}

/// A file of the Git directory of `<dir>/.git` that git opens to tell whether it is one and
/// would wait on for good: a `HEAD` that is a FIFO or a device (git's `validate_headref` opens
/// what is not a link), a `commondir` that is (git reads it whole, `get_common_dir_noenv`).
/// `git clean` asks that of every untracked folder with a `.git`, even one kept out of it with
/// `-e`, and `git status` too: a discard is refused rather than left waiting (counter-review of
/// phase 5b). Two `lstat`s at most per folder with a `.git`, nothing opened.
fn git_would_wait_on(dir: &Path) -> Option<PathBuf> {
    let gitdir = match read_dot_git(dir) {
        DotGit::Folder(gitdir) | DotGit::Names(gitdir) => gitdir,
        DotGit::Kept | DotGit::NoRepository => return None,
    };
    let special = |meta: std::fs::Metadata| {
        let kind = meta.file_type();
        !kind.is_file() && !kind.is_dir() && !kind.is_symlink()
    };
    let head = gitdir.join("HEAD");
    if std::fs::symlink_metadata(&head).is_ok_and(special) {
        return Some(head);
    }
    let commondir = gitdir.join("commondir");
    std::fs::metadata(&commondir)
        .is_ok_and(special)
        .then_some(commondir)
}

/// The repositories `git clean` would delete that hold one of `files` (paths from the top of
/// `root`), as [`Guard::keep_repositories_holding`] keeps them: a folder above a file with a
/// `.git` git does not open, or a bare repository (not one committed as files).
pub(crate) fn repositories_holding(root: &str, files: &[String]) -> AppResult<Vec<KeptRepository>> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for file in files {
        for (at, _) in file.match_indices('/') {
            let folder = &file[..=at];
            if !seen.insert(folder.to_string()) {
                continue;
            }
            let dir = Path::new(root).join(folder);
            let bare = if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
                (!git_keeps_as_a_repository(&dir)).then_some(false)
            } else if std::fs::symlink_metadata(dir.join("HEAD")).is_ok()
                || std::fs::symlink_metadata(dir.join("objects")).is_ok()
            {
                is_bare_to_keep(&dir).then_some(true)
            } else {
                None
            };
            if let Some(bare) = bare {
                found.push(KeptRepository {
                    path: folder.to_string(),
                    bare,
                });
                break;
            }
        }
    }
    let bare: Vec<&str> = found
        .iter()
        .filter(|kept| kept.bare)
        .map(|kept| kept.path.as_str())
        .collect();
    let committed = committed_bare_repositories(root, &bare)?;
    found.retain(|kept| !committed.contains(&kept.path));
    Ok(found)
}

/// Whether `gitdir` is a bare repository (or a Git directory) CtrlGit keeps out of a clean: the
/// shape of a Git directory ([`crate::git::exec::git_directory_shape`]), or one that may be (its
/// `commondir` not read): kept when in doubt.
fn is_git_directory(gitdir: &Path) -> bool {
    // Its shape, not git's search permission: a bare repository git may not enter is no
    // repository to git, and `git clean -fd` would delete its `HEAD` and refs (counter-review of
    // the merge of review 2026-12-01).
    crate::git::exec::git_directory_shape(gitdir) != Some(false)
}

/// Whether a folder whose entries named `HEAD`, `objects`, `refs` or `packed-refs` are `names`
/// may be a bare repository ([`is_bare_to_keep`]): it has `objects` and one of the others.
pub(super) fn may_be_bare(names: &HashSet<String>) -> bool {
    names.contains("objects") && names.len() >= 2
}

/// Whether the folder `dir` (with no `.git`) is a bare repository CtrlGit keeps out of a clean
/// and of the bin: a Git directory ([`is_git_directory`]), or one damaged the way a copy or a
/// crash leaves one (no `HEAD`, `refs/` dropped by a copy that skips empty folders once `git gc`
/// packed every ref): an `objects/` folder holding `pack/` or a folder of loose objects, and a
/// `HEAD`, a `refs/` folder or a `packed-refs` file. A non-bare repository in the same state (its
/// `.git` git does not open) is kept as well (code review 2026-11-26, section 13, R4). A few
/// `stat`s, and a look at the names in `objects/` only without `objects/pack/`.
pub(super) fn is_bare_to_keep(dir: &Path) -> bool {
    if std::fs::symlink_metadata(dir.join("HEAD")).is_ok() && is_git_directory(dir) {
        return true;
    }
    let objects = dir.join("objects");
    if !std::fs::symlink_metadata(&objects).is_ok_and(|meta| meta.is_dir()) {
        return false;
    }
    let holds_objects = std::fs::symlink_metadata(objects.join("pack"))
        .is_ok_and(|meta| meta.is_dir())
        || std::fs::read_dir(&objects)
            .into_iter()
            .flatten()
            .flatten()
            .any(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                name.len() == 2
                    && name.chars().all(|c| c.is_ascii_hexdigit())
                    && entry.file_type().is_ok_and(|kind| kind.is_dir())
            });
    holds_objects
        && (std::fs::symlink_metadata(dir.join("HEAD")).is_ok()
            || std::fs::symlink_metadata(dir.join("refs")).is_ok_and(|meta| meta.is_dir())
            || std::fs::symlink_metadata(dir.join("packed-refs")).is_ok_and(|meta| meta.is_file()))
}

/// The `folders` (from the top, ending in `/`) whose `HEAD` is a file of the commit `HEAD`: a
/// bare repository committed as files (libgit2's `tests/resources/testrepo.git/`), which a
/// discard of one of its files restores as any file (code review 2026-11-26, section 13, R5).
/// One `git cat-file --batch-check` for them all, nothing without any; before the first commit,
/// none.
fn committed_bare_repositories(root: &str, folders: &[&str]) -> AppResult<HashSet<String>> {
    if folders.is_empty() {
        return Ok(HashSet::new());
    }
    // `--batch-check` reads lines: a name with a line break is never one of them.
    let asked: Vec<&str> = folders
        .iter()
        .copied()
        .filter(|folder| !folder.contains(['\n', '\r']))
        .collect();
    let input: String = asked
        .iter()
        .map(|folder| format!("HEAD:{folder}HEAD\n"))
        .collect();
    let Ok(out) = git_exec_stdin(root, &["cat-file", "--batch-check=%(objecttype)"], &input) else {
        return Ok(HashSet::new());
    };
    Ok(asked
        .iter()
        .zip(out.lines())
        .filter(|(_, kind)| kind.trim() == "blob")
        .map(|(folder, _)| folder.to_string())
        .collect())
}

/// Whether `dir` is a repository's working tree: it has a `.git` folder or file (a worktree, a
/// submodule's).
pub(crate) fn is_a_repository(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(".git")).is_ok()
}

/// Whether the folder `folder` (from `root`) or a folder under it is a repository: one `git clean
/// -fd` keeps (it has a `.git`), or one it would delete that CtrlGit keeps (a `.git` git does not
/// open, a bare repository: [`kept_repositories`]). One walk, which stops at the first one found;
/// it goes into ignored folders too, where a repository only makes the bin take the folder's files
/// one by one.
fn holds_a_repository(root: &str, folder: &str) -> AppResult<bool> {
    Ok(holds_a_repository_at(&Path::new(root).join(folder)))
}

/// Whether the folder `dir`, at any depth, holds anything but folders: a file, a link, a FIFO.
/// A walk that stops at the first one; a folder it can't read counts as holding something.
pub(crate) fn holds_anything_but_folders(dir: &Path) -> bool {
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return true;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                return true;
            };
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            } else {
                return true;
            }
        }
    }
    false
}

/// The files and links under the folder `folder` (from the top of `root`, ending in `/`), at any
/// depth, as paths from the top; a folder that can't be read as itself (ending in `/`). One
/// `read_dir` per folder; a link is never followed.
fn files_in_folder(root: &str, folder: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_string()];
    while let Some(folder) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(Path::new(root).join(&folder)) else {
            // Named whole, as in `files_unless_a_repository`: one that can't be read, or whose
            // name is not UTF-8.
            if std::fs::symlink_metadata(Path::new(root).join(&folder)).is_ok()
                || folder.contains('\u{FFFD}')
            {
                found.push(folder);
            }
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                found.push(folder.clone());
                continue;
            };
            let name = name_as_git_lists_it(&entry.file_name());
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(format!("{folder}{name}/"));
            } else {
                found.push(format!("{folder}{name}"));
            }
        }
    }
    found
}

/// A name read from the disk as git lists it: on macOS composed (NFC), as git does with
/// `core.precomposeUnicode` (on there by default), where the file system gives it decomposed.
/// A name that is not UTF-8 is read with `�`: two such names in one folder read the same, and
/// are named once (CtrlGit can't hand either to git; a discard refuses them before it runs).
fn name_as_git_lists_it(name: &std::ffi::OsStr) -> String {
    let name = name.to_string_lossy();
    #[cfg(target_os = "macos")]
    let name = gix::utils::str::precompose(name);
    name.into_owned()
}

/// The files and links under the untracked folder `folder` (from the top of `root`, ending in
/// `/`), as [`files_in_folder`] names them, or `None` when a repository is in it
/// ([`holds_a_repository`]): one walk for both, which stops at the first repository found
/// (the counter-review of `4a39cc0`: the preview walked again what this walk had read).
fn files_unless_a_repository(root: &str, folder: &str) -> Option<Vec<String>> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_string()];
    while let Some(folder) = pending.pop() {
        let dir = Path::new(root).join(&folder);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            // A folder that can't be read is named whole, and so is one whose name is not
            // UTF-8 (read with `�`, it is found nowhere): a discard refuses it before it runs.
            if std::fs::symlink_metadata(&dir).is_ok() || folder.contains('\u{FFFD}') {
                found.push(folder);
            }
            continue;
        };
        let mut names = HashSet::new();
        for entry in entries {
            let Ok(entry) = entry else {
                found.push(folder.clone());
                continue;
            };
            let raw = entry.file_name();
            if raw == ".git" {
                return None;
            }
            let name = name_as_git_lists_it(&raw);
            if matches!(name.as_str(), "HEAD" | "objects" | "refs" | "packed-refs") {
                names.insert(name.clone());
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(format!("{folder}{name}/"));
            } else {
                found.push(format!("{folder}{name}"));
            }
        }
        if may_be_bare(&names) && is_bare_to_keep(&dir) {
            return None;
        }
    }
    Some(found)
}

/// [`holds_a_repository`] of the folder `dir`.
pub(crate) fn holds_a_repository_at(dir: &Path) -> bool {
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut names = HashSet::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name == ".git" {
                return true;
            }
            if let Some(name) = name
                .to_str()
                .filter(|name| matches!(*name, "HEAD" | "objects" | "refs" | "packed-refs"))
            {
                names.insert(name.to_string());
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
        if may_be_bare(&names) && is_bare_to_keep(&dir) {
            return true;
        }
    }
    false
}

/// Refuses an untracked folder whose name is not UTF-8 that holds a repository `git clean`
/// would delete (a broken one, a bare one): CtrlGit can't hand its name to git to keep it out of
/// the clean (code review 2026-11-26, counter-review of phase 2). A valid repository there is
/// kept by git itself. One walk of that folder, stopping at every repository.
fn refuse_a_repository_not_utf8(dir: &Path) -> AppResult<()> {
    let mut pending = vec![dir.to_path_buf()];
    let mut found = false;
    while let Some(folder) = pending.pop() {
        if std::fs::symlink_metadata(folder.join(".git")).is_ok() {
            if !git_keeps_as_a_repository(&folder) {
                found = true;
                break;
            }
            continue;
        }
        if is_bare_to_keep(&folder) {
            found = true;
            break;
        }
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    if !found {
        return Ok(());
    }
    Err(AppError::Refused(format!(
        "CtrlGit stopped before deleting untracked files: '{}' holds a Git repository that git \
         clean would delete, and its name is not valid UTF-8, which CtrlGit can't hand to git to \
         keep the repository out. Rename the folder, then try again.",
        dir.display()
    )))
}

/// `git clean` arguments that keep the `folders` out: an exclude pattern each, anchored at the
/// top (`/tools/broken/`) with git's wildcards escaped. `clean` keeps what is excluded, `-x` or
/// not.
fn keep_out<S: AsRef<str>>(folders: &[S]) -> Vec<String> {
    folders
        .iter()
        .flat_map(|folder| {
            let mut pattern = String::from("/");
            for c in folder.as_ref().trim_end_matches('/').chars() {
                if matches!(c, '\\' | '*' | '?' | '[' | ' ') {
                    pattern.push('\\');
                }
                pattern.push(c);
            }
            // A path without `/` at its end is a file kept (one that stood where git has a
            // folder): its pattern matches it, a file or not.
            if folder.as_ref().ends_with('/') {
                pattern.push('/');
            }
            ["-e".to_string(), pattern]
        })
        .collect()
}

/// Whether `git clean` of `pathspec` reaches the `folder` (a kept repository, found under the
/// pathspecs it is given): the whole tree, the folder itself, or one above it.
fn pathspec_reaches(pathspec: &str, folder: &str) -> bool {
    let path = plain(pathspec).trim_end_matches('/');
    let folder = folder.trim_end_matches('/');
    path == "."
        || path.is_empty()
        || folder == path
        || folder
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `paths` in runs for `git clean`, each with the excludes ([`keep_out`]) of the `kept` folders
/// its paths reach and no other: excludes and paths both count toward the command line
/// ([`command_line_batches`]), so hundreds of kept repositories never push a run past what
/// Windows takes. One path whose own excludes are over the budget still goes alone: a clean
/// refuses it before it runs ([`refuse_a_clean_too_long`]).
pub(crate) fn clean_batches<'a>(
    paths: &'a [String],
    kept: &[String],
) -> Vec<(&'a [String], Vec<String>)> {
    let budget = command_line_budget();
    let exclude_cost = |folder: &str| exclude_length(folder);
    let mut batches = Vec::new();
    let (mut start, mut length) = (0, 0);
    let mut reached: Vec<&str> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for (idx, path) in paths.iter().enumerate() {
        let its: Vec<&str> = kept
            .iter()
            .map(String::as_str)
            .filter(|folder| pathspec_reaches(path, folder))
            .collect();
        let new_cost: usize = its
            .iter()
            .filter(|folder| !seen.contains(*folder))
            .map(|folder| exclude_cost(folder))
            .sum();
        let cost = path.len() + 16 + new_cost;
        if idx > start && length + cost > budget {
            batches.push((&paths[start..idx], keep_out(&reached)));
            (start, length) = (idx, 0);
            reached.clear();
            seen.clear();
            length += path.len() + 16 + its.iter().map(|f| exclude_cost(f)).sum::<usize>();
        } else {
            length += cost;
        }
        for folder in its {
            if seen.insert(folder) {
                reached.push(folder);
            }
        }
    }
    if start < paths.len() {
        batches.push((&paths[start..], keep_out(&reached)));
    }
    batches
}

/// What the `-e` of the folder `folder` costs on a command line: the pattern as [`keep_out`]
/// writes it (its escapes counted, code review 2026-11-26, section 13, R10), `-e`, the quotes
/// Windows may add and the separators.
fn exclude_length(folder: &str) -> usize {
    keep_out(&[folder])
        .iter()
        .map(|arg| arg.len() + 3)
        .sum::<usize>()
}

/// Refuses a clean of `paths` one of which reaches more `kept` folders than its excludes fit on
/// one command line ([`clean_batches`]): Windows would cut the command, and git has no other way
/// to be told them (`git clean` reads no exclude file and no pathspec from standard input, and
/// `core.excludesFile` would replace the user's). Hundreds of repositories kept out of one
/// folder; nothing is read from the disk.
fn refuse_a_clean_too_long(paths: &[String], kept: &[String], nothing_done: &str) -> AppResult<()> {
    if kept.is_empty() {
        return Ok(());
    }
    let budget = command_line_budget();
    for path in paths {
        let reached: Vec<&String> = kept
            .iter()
            .filter(|folder| pathspec_reaches(path, folder))
            .collect();
        let length: usize = path.len()
            + 16
            + reached
                .iter()
                .map(|folder| exclude_length(folder))
                .sum::<usize>();
        if length > budget {
            return Err(AppError::Refused(format!(
                "{nothing_done}: '{}' holds {} repositories git clean would delete, more than \
                 CtrlGit can keep out of one git command. Move some of them out of this \
                 repository, or delete the untracked files from the file manager.",
                plain(path),
                reached.len()
            )));
        }
    }
    Ok(())
}

/// A `git clean` (`command`) of `paths` run in as few commands as fit, one path at a time for a
/// command that failed; returns whether it removed anything, from its `Removing …` lines (git's
/// messages are in English here: the environment sets `LC_MESSAGES=C`). A clean of no paths runs
/// nothing. The `kept` repositories are kept out ([`keep_out`]), each by the commands whose paths
/// reach it ([`clean_batches`]).
fn clean_reporting(
    root: &str,
    command: &[&str],
    paths: &[String],
    kept: &[String],
) -> AppResult<bool> {
    let clean = |batch: &[String], excludes: &[String]| -> AppResult<bool> {
        refuse_names_not_utf8(root, batch)?;
        let mut args: Vec<&str> = command.to_vec();
        args.extend(excludes.iter().map(String::as_str));
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        Ok(git_exec(root, &args)?
            .lines()
            .any(|line| line.starts_with("Removing ")))
    };
    refuse_a_clean_too_long(paths, kept, "Nothing was deleted")?;
    let mut removed = false;
    // The ignore files last: a command after the one that deletes them would not know what they
    // ignored.
    let is_rules = |path: &&String| plain(path).rsplit('/').next() == Some(".gitignore");
    let ordered: Vec<String>;
    let paths = if paths.iter().any(|path| is_rules(&path)) {
        let (rules, others): (Vec<&String>, Vec<&String>) = paths.iter().partition(is_rules);
        ordered = others.into_iter().chain(rules).cloned().collect();
        &ordered
    } else {
        paths
    };
    for (batch, excludes) in clean_batches(paths, kept) {
        match clean(batch, &excludes) {
            Ok(any) => removed |= any,
            Err(_) => {
                for path in batch {
                    for (one, excludes) in clean_batches(std::slice::from_ref(path), kept) {
                        removed |= clean(one, &excludes)?;
                    }
                }
            }
        }
    }
    Ok(removed)
}

/// What is on disk at `path`, a tracked file's, below `top`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InPlace {
    There,
    /// Nothing is there: the file is deleted, or a folder it was in.
    Gone,
    /// A file or a link is where one of its folders was, or it can't be looked at: so a name that is not
    /// UTF-8, read with `\u{fffd}` in it.
    Hidden,
}

/// [`InPlace`] of `path`, looked at from the top down: `lstat` of the whole path fails for a file where a
/// folder was as for nothing at all, and goes through a link.
pub(super) fn in_place(top: &Path, path: &str) -> InPlace {
    let mut at = top.to_path_buf();
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(meta) if parts.peek().is_some() && !meta.is_dir() => return InPlace::Hidden,
            Ok(_) => {}
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound && !path.contains('\u{fffd}') =>
            {
                return InPlace::Gone;
            }
            Err(_) => return InPlace::Hidden,
        }
    }
    InPlace::There
}

/// `'a', 'b'` for up to five names, then the first four "and N more": never "and 1 more", which
/// takes the room of the name it hides (the 0.34 plan, phase 1c).
pub(crate) fn quoted_names(list: &[&String]) -> String {
    let quoted: Vec<String> = list.iter().map(|r| format!("'{r}'")).collect();
    match quoted.len() {
        n if n <= 5 => quoted.join(", "),
        n => format!("{} and {} more", quoted[..4].join(", "), n - 4),
    }
}

/// The sentences that say why the `kept` repositories stayed, `None` without any.
pub(crate) fn kept_repositories_sentence(kept: &[KeptRepository]) -> Option<String> {
    let (bare, broken): (Vec<&KeptRepository>, Vec<&KeptRepository>) =
        kept.iter().partition(|kept| kept.bare);
    let mut sentences = Vec::new();
    if !broken.is_empty() {
        let paths: Vec<&String> = broken.iter().map(|kept| &kept.path).collect();
        let (holds, it) = if paths.len() == 1 {
            ("it holds a .git", "it")
        } else {
            ("they hold a .git", "them")
        };
        sentences.push(format!(
            "{} stayed: {holds} that git cannot open (a broken or half-copied repository), \
             which git would delete with all it holds, and CtrlGit does not delete \
             repositories. Delete {it} from the file manager if you mean to.",
            quoted_names(&paths)
        ));
    }
    if !bare.is_empty() {
        let paths: Vec<&String> = bare.iter().map(|kept| &kept.path).collect();
        let (is, it) = if paths.len() == 1 {
            ("it is a bare Git repository", "it")
        } else {
            ("they are bare Git repositories", "them")
        };
        sentences.push(format!(
            "{} stayed: {is} (a repository with no working tree, such as a local remote), \
             which git would delete with its history, and CtrlGit does not delete \
             repositories. Delete {it} from the file manager if you mean to.",
            quoted_names(&paths)
        ));
    }
    (!sentences.is_empty()).then(|| sentences.join(" "))
}

/// What a [`Guard`] kept and moved aside, for the end of a discard ([`Outcome::say`]).
#[derive(Debug, Clone, Default)]
pub(crate) struct Outcome {
    /// The repositories kept out of the clean and of the bin.
    pub(crate) kept: Vec<KeptRepository>,
    /// What stood in the way of a file and stayed.
    pub(crate) blocked: Vec<Blocked>,
    /// What stood in the way of a file and went to the bin first.
    pub(crate) aside: Vec<String>,
    /// Whether the bin took anything.
    pub(crate) binned: bool,
    /// The files saved while the bin took the others, left as they are ([`Guard::look_for_saves`]).
    pub(crate) saved: Vec<String>,
    /// The kept repositories (folders from the top, ending in `/`) whose staged files the discard
    /// took out of the index and left on disk with them: an unstaging, said as done (the 0.34
    /// plan, phase 1b).
    pub(crate) unstaged_in: Vec<String>,
}

impl Outcome {
    /// The end of a discard that left `repositories` ([`Guard::nested_repositories`]), the kept ones and
    /// what stood in the way of a file: `done`, what the rest of the discard said, with what
    /// stayed and why, as an [`AppError::PartlyDone`] when `anything_else` was discarded, else as
    /// a refusal. Nothing changes without one. A linked worktree (its `.git` a file naming a
    /// `worktrees/` folder) is said as such: deleting its folder would leave git's record of it
    /// behind. "(in the Trash)" only when the bin took something, with what stood in the way
    /// and went there.
    pub(crate) fn say(
        &self,
        root: &str,
        done: AppResult<()>,
        repositories: &[String],
        anything_else: bool,
    ) -> AppResult<()> {
        let kept = &self.kept;
        if repositories.is_empty()
            && kept.is_empty()
            && self.blocked.is_empty()
            && self.saved.is_empty()
        {
            return done;
        }
        // A repository in a folder that stood where a file goes is said with that folder.
        let in_blocked = |path: &str| {
            self.blocked.iter().any(|blocked| {
                path.strip_prefix(blocked.way.path())
                    .is_some_and(|rest| rest.starts_with('/'))
            })
        };
        let (worktrees, others): (Vec<&String>, Vec<&String>) = repositories
            .iter()
            .filter(|path| !kept.iter().any(|kept| &kept.path == *path) && !in_blocked(path))
            .partition(|path| is_a_linked_worktree(&Path::new(root).join(path)));
        let mut sentences = Vec::new();
        if !others.is_empty() {
            let (is, it) = if others.len() == 1 {
                ("it is a Git repository", "it")
            } else {
                ("they are Git repositories", "them")
            };
            sentences.push(format!(
                "{} stayed: {is}, which CtrlGit does not delete. Delete {it} from the file \
                 manager if you mean to.",
                quoted_names(&others)
            ));
        }
        if !worktrees.is_empty() {
            let (is, it) = if worktrees.len() == 1 {
                ("it is a worktree", "it")
            } else {
                ("they are worktrees", "them")
            };
            sentences.push(format!(
                "{} stayed: {is}, which CtrlGit does not delete. Remove Worktree… in the sidebar \
                 of the repository {it} belongs to removes {it} (`git worktree remove`).",
                quoted_names(&worktrees)
            ));
        }
        sentences.extend(kept_repositories_sentence(kept));
        sentences.extend(in_the_way_sentence(&self.blocked, ""));
        if !self.saved.is_empty() {
            let names: Vec<&String> = self.saved.iter().collect();
            let (was, it) = match names.len() {
                1 => ("was", "it is"),
                _ => ("were", "they are"),
            };
            sentences.push(format!(
                "{} {was} saved while the discard ran, so {it} left as saved.",
                quoted_names(&names),
            ));
        }
        let text = sentences.join(" ");
        // What left the index and stays on disk: done, though nothing else was.
        let unstaged = (!self.unstaged_in.is_empty()).then(|| {
            let names: Vec<&String> = self.unstaged_in.iter().collect();
            format!("the files of {}", quoted_names(&names))
        });
        let and_then = |message: String| {
            let stop = if message.trim_end().ends_with('.') {
                ""
            } else {
                "."
            };
            match &unstaged {
                Some(unstaged) => format!(
                    "{}{stop} Also, it unstaged {unstaged}, which stay on disk, and {text}",
                    message.trim_end()
                ),
                None => format!("{}{stop} Also, {text}", message.trim_end()),
            }
        };
        match (done, &unstaged) {
            (Ok(()), None) if !anything_else => {
                Err(AppError::Refused(format!("Nothing was discarded: {text}")))
            }
            (Ok(()), Some(unstaged)) if !anything_else => Err(AppError::PartlyDone(format!(
                "Unstaged {unstaged}{}, but {text}",
                self.in_the_bin()
            ))),
            (Ok(()), unstaged) => Err(AppError::PartlyDone(format!(
                "Discarded the other changes{}{}, but {text}",
                unstaged
                    .as_ref()
                    .map(|unstaged| format!(" and unstaged {unstaged}"))
                    .unwrap_or_default(),
                self.in_the_bin()
            ))),
            (Err(AppError::PartlyDone(message)), _) => Err(AppError::PartlyDone(and_then(message))),
            // Refused by what came before (a submodule or an embedded repository was all the
            // rest): still nothing discarded, and these are said too; but for an unstaging.
            (Err(AppError::Refused(message)), None) => Err(AppError::Refused(and_then(message))),
            (Err(AppError::Refused(message)), Some(unstaged)) => {
                let rest = message
                    .strip_prefix("Nothing was discarded: ")
                    .unwrap_or(&message)
                    .trim_end();
                // After "but": "Could not put submodule …" in lower case.
                let mut letters = rest.chars();
                let rest: String = letters
                    .next()
                    .map(|first| first.to_lowercase().chain(letters).collect())
                    .unwrap_or_default();
                let stop = if rest.ends_with('.') { "" } else { "." };
                Err(AppError::PartlyDone(format!(
                    "Unstaged {unstaged}{}, but {rest}{stop} Also, {text}",
                    self.in_the_bin()
                )))
            }
            (Err(other), _) => Err(other),
        }
    }

    /// ` (in the Trash)` when the bin took something, naming what stood in the way of a file
    /// and went there too; else nothing.
    pub(crate) fn in_the_bin(&self) -> String {
        in_the_bin_with(self.binned, &self.aside)
    }
}

/// ` (in the Trash)` when the bin took something of this discard (B3), else nothing.
pub(crate) fn in_the_bin(binned: bool) -> String {
    in_the_bin_with(binned, &[])
}

/// [`in_the_bin`], naming the `aside` paths, which stood where git put back a file and went to
/// the bin too (code review 2026-11-26, section 13, R1 and R2).
pub(crate) fn in_the_bin_with(binned: bool, aside: &[String]) -> String {
    let bin = crate::trash::bin_name();
    match (binned, aside) {
        (false, _) => String::new(),
        (true, []) => format!(" (in the {bin})"),
        (true, aside) => {
            let names: Vec<&String> = aside.iter().collect();
            let it = if names.len() == 1 { "it" } else { "they" };
            format!(
                " (in the {bin}), {} with them: {it} stood where git put back what it has",
                quoted_names(&names)
            )
        }
    }
}

/// Whether `dir` is a linked worktree: its `.git` is a file whose `gitdir:` names a folder in a
/// repository's `worktrees/`. One read of a file of a few bytes.
pub(super) fn is_a_linked_worktree(dir: &Path) -> bool {
    crate::git::gitdir::read_small_text(&dir.join(".git")).is_some_and(|text| {
        text.strip_prefix("gitdir:").is_some_and(|gitdir| {
            let gitdir = gitdir.trim().replace('\\', "/");
            gitdir
                .rsplit_once('/')
                .is_some_and(|(parent, _)| parent.ends_with("/worktrees"))
        })
    })
}

// ---------------------------------------------------------------------------------------------
// The bin.
// ---------------------------------------------------------------------------------------------

/// The files of the index under `pathspecs`, submodules aside: before the first commit, what
/// a discard takes out of the index and deletes.
pub(crate) fn index_files(root: &str, pathspecs: &[String]) -> AppResult<Vec<String>> {
    let mut files = Vec::new();
    for batch in command_line_batches(pathspecs) {
        let mut args = vec!["ls-files", "-z", "--stage", "--"];
        args.extend(batch.iter().map(String::as_str));
        let output = git_exec(root, &args)?;
        files.extend(
            output
                .split('\0')
                .filter_map(|entry| entry.split_once('\t'))
                .filter(|(mode, _)| !mode.starts_with("160000"))
                .map(|(_, path)| path.to_string()),
        );
    }
    files.dedup();
    Ok(files)
}

/// What `git clean -fd` of some pathspecs does ([`untracked_listing`]).
#[derive(Debug, Default)]
pub(crate) struct UntrackedListing {
    /// The untracked files and folders it deletes (a folder ends in `/`).
    pub(crate) files: Vec<String>,
    /// The repositories of their own it keeps there (a folder ending in `/`).
    pub(crate) repositories: Vec<String>,
    /// The ignored files and folders it keeps in a folder that goes otherwise.
    pub(crate) ignored: Vec<String>,
    /// The files and links of each folder of `files` that goes whole, as the walk that found no
    /// repository in it read them ([`files_unless_a_repository`]).
    pub(crate) inside: HashMap<String, Vec<String>>,
}

/// The untracked files and folders under `pathspecs` that `git clean -fd` deletes: not the
/// ignored ones, nor a repository nested in a folder (`clean -fd` keeps both, and both are
/// listed apart), nor the `kept` ones. A folder that is untracked as a whole is one entry
/// (`dir/`), so a build folder of 50 000 files goes to the bin as one item, not 50 000; one that
/// holds a repository or an ignored file (a `.env`, a `node_modules/`) is listed file by file
/// instead, so the bin gets only what git deletes.
/// The listing of the whole tree an action read already (`listed`) answers a pathspec `.`.
fn untracked_listing(
    root: &str,
    pathspecs: &[String],
    kept: &[String],
    listed: &mut Option<Vec<String>>,
) -> AppResult<UntrackedListing> {
    let mut listing = UntrackedListing::default();
    for batch in command_line_batches(pathspecs) {
        let untracked = if batch.len() == 1 && plain(&batch[0]) == "." {
            untracked_of_the_whole_tree(root, listed)?.to_vec()
        } else {
            let mut args = vec![
                "ls-files",
                "-z",
                "--others",
                "--exclude-standard",
                "--directory",
                "--",
            ];
            args.extend(batch.iter().map(String::as_str));
            nul_separated(&git_exec(root, &args)?)
        };
        // The ignored files and folders of the same paths, which `git clean -fd` keeps: a folder
        // holding one goes file by file. One process for the batch, and only when a folder is
        // listed.
        let ignored = if untracked.iter().any(|path| path.ends_with('/')) {
            let mut ignored_args = vec![
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
                "--",
            ];
            ignored_args.extend(batch.iter().map(String::as_str));
            nul_separated(&git_exec(root, &ignored_args)?)
        } else {
            Vec::new()
        };
        let under_kept = |path: &str| kept.iter().any(|folder| path.starts_with(folder.as_str()));
        for path in untracked {
            if under_kept(&path) {
                continue;
            }
            // A file, or a folder that goes whole (no kept repository, ignored file or repository
            // in it): one entry, and the folder's files as the walk read them.
            let whole = if !path.ends_with('/') {
                Some(None)
            } else if !kept.iter().any(|folder| folder.starts_with(&path))
                && !ignored.iter().any(|kept| kept.starts_with(&path))
            {
                files_unless_a_repository(root, &path).map(Some)
            } else {
                None
            };
            if let Some(inside) = whole {
                if let Some(inside) = inside {
                    listing.inside.insert(path.clone(), inside);
                }
                listing.files.push(path);
            } else {
                listing.ignored.extend(
                    ignored
                        .iter()
                        .filter(|kept| kept.starts_with(&path))
                        .cloned(),
                );
                // Its files one by one, without the nested repositories (listed as `sub/`), the
                // ignored files and those of a repository the clean keeps out (git lists them as
                // any file).
                let inside = format!(":(literal){path}");
                let kept_inside: Vec<String> =
                    kept_repositories(root, std::slice::from_ref(&inside))?
                        .into_iter()
                        .map(|kept| kept.path)
                        .chain(kept.iter().cloned())
                        .collect();
                for found in nul_separated(&git_exec(
                    root,
                    &[
                        "ls-files",
                        "-z",
                        "--others",
                        "--exclude-standard",
                        "--",
                        &inside,
                    ],
                )?) {
                    if kept_inside
                        .iter()
                        .any(|folder| found.starts_with(folder.as_str()))
                    {
                        continue;
                    }
                    // Without `--directory` git lists a folder only for a repository of its own.
                    if found.ends_with('/') {
                        listing.repositories.push(found);
                    } else {
                        listing.files.push(found);
                    }
                }
            }
        }
    }
    for list in [
        &mut listing.files,
        &mut listing.repositories,
        &mut listing.ignored,
    ] {
        list.sort_unstable();
        list.dedup();
    }
    Ok(listing)
}

/// Moves `files` (paths from `root`) to the system's bin, in one call; whether there was
/// anything to move. When the bin refuses them the error starts with `nothing_done` and names
/// what it took before it refused ([`bin_refused`]).
pub(crate) fn move_to_bin(root: &str, files: &[String], nothing_done: &str) -> AppResult<bool> {
    move_to_bin_then(root, files, nothing_done, |_| Ok(()))
}

/// [`move_to_bin`], running `before` on the files it is about to take (those on disk), once the
/// checks that refuse it passed: an error there moves nothing.
fn move_to_bin_then(
    root: &str,
    files: &[String],
    nothing_done: &str,
    before: impl FnOnce(&[String]) -> AppResult<()>,
) -> AppResult<bool> {
    // Only what is there, reached without a link: a folder of the path replaced by a link to
    // another place would send that place's file to the bin (git itself refuses a path beyond a
    // link). One look at the disk per file and per folder above it, each folder once.
    let mut real_folders: std::collections::HashMap<String, bool> = Default::default();
    let mut through_no_link = |file: &str| {
        file.match_indices('/').all(|(at, _)| {
            let folder = &file[..at];
            *real_folders.entry(folder.to_string()).or_insert_with(|| {
                std::fs::symlink_metadata(Path::new(root).join(folder))
                    .is_ok_and(|meta| meta.is_dir())
            })
        })
    };
    let mut files: Vec<String> = files
        .iter()
        .filter(|file| {
            let file = file.trim_end_matches('/');
            through_no_link(file) && std::fs::symlink_metadata(Path::new(root).join(file)).is_ok()
        })
        .cloned()
        .collect();
    super::letter_case::one_name_per_file(root, &mut files);
    let files = &files[..];
    if files.is_empty() {
        return Ok(false);
    }
    refuse_a_working_tree_elsewhere(root, nothing_done)?;
    refuse_while_git_is_at_work(root, nothing_done)?;
    refuse_held_open(
        root,
        files,
        nothing_done,
        &format!(
            "the {} would take the files before it and stop there",
            crate::trash::bin_name()
        ),
    )?;
    before(files)?;
    let full: Vec<std::path::PathBuf> = files
        .iter()
        .map(|file| Path::new(root).join(file))
        .collect();
    // What the folders among them hold, for a bin that stops inside one: known before it begins.
    let inside: Vec<PathBuf> = full
        .iter()
        .filter(|path| crate::trash::may_stop_inside(path))
        .flat_map(|path| files_inside(path))
        .collect();
    crate::trash::move_to_trash(&full)
        .map_err(|error| bin_refused(root, files, &inside, nothing_done, &error))?;
    // The files are in the bin: the discard runs to its end whatever *Cancel* says.
    crate::git::exec::past_cancelling();
    Ok(true)
}

/// Refuses a move to the bin when git's working tree is not `root`, the folder opened: a
/// `core.worktree` the user trusted (code review 2026-11-26, C3) has git restore and delete the
/// files of that other folder, while the bin would take those of `root` (other files, or none)
/// and leave git's without a copy (merge of wave 1, phase 1's remainder). One `git rev-parse
/// --show-toplevel`, only when there is something to move; nothing is moved nor discarded. In
/// process, when that is on, the Git directory in the folder opened and no `core.worktree` set
/// say the same with no process (review before 0.32.0, minor 4).
fn refuse_a_working_tree_elsewhere(root: &str, nothing_done: &str) -> AppResult<()> {
    if crate::git::inproc::enabled()
        && std::fs::symlink_metadata(Path::new(root).join(".git")).is_ok()
        && matches!(
            crate::git::inproc::config_string(root, "core.worktree"),
            Ok(None)
        )
    {
        return Ok(());
    }
    let top = git_exec(root, &["rev-parse", "--show-toplevel"])?;
    let top = Path::new(top.trim_end_matches(['\n', '\r']));
    let canonical = |path: &Path| crate::git::discover::canonical_path(path).ok();
    if canonical(top).is_some() && canonical(top) == canonical(Path::new(root)) {
        return Ok(());
    }
    let bin = crate::trash::bin_name();
    Err(AppError::Refused(format!(
        "{nothing_done}: git's working tree for this repository is '{}' (its core.worktree \
         setting), not the folder opened, and the {bin} would take the files of the folder \
         opened instead of those git discards there. Open '{}' to discard there, or turn off \
         Move discarded files to the {bin} in Settings.",
        top.display(),
        top.display()
    )))
}

/// Refuses a move to the bin while another git is at work in the repository: its `index.lock`
/// (or `HEAD.lock`) is there, and git would fail once the bin took the files, leaving them out of
/// the working tree (code review 2026-11-26, section 13, R3). Two `stat`s in the worktree's Git
/// directory, only when there is something to move; nothing is moved nor discarded.
fn refuse_while_git_is_at_work(root: &str, nothing_done: &str) -> AppResult<()> {
    let then = if crate::trash::discards_go_to_trash() {
        format!("the {} took the files", crate::trash::bin_name())
    } else {
        "the untracked files are deleted".to_string()
    };
    refuse_over_a_lock(root, nothing_done, &then)
}

/// [`refuse_while_git_is_at_work`] for an action of several steps: git would fail once `then` ("its
/// folder is emptied").
pub(crate) fn refuse_over_a_lock(root: &str, nothing_done: &str, then: &str) -> AppResult<()> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return Ok(());
    };
    let Some(lock) = ["index.lock", "HEAD.lock"]
        .into_iter()
        .map(|name| dirs.git_dir.join(name))
        .find(|lock| std::fs::symlink_metadata(lock).is_ok())
    else {
        return Ok(());
    };
    Err(AppError::Refused(format!(
        "{nothing_done}: {} ('{}' is there), and \
         git would fail once {then}. Wait for it to finish, then try again; if no \
         git is running, the lock was left by one that stopped, and CtrlGit offers to remove it.",
        super::operation::GIT_AT_WORK,
        lock.display(),
    )))
}

/// Refuses, naming them, when another program holds open one of `paths` (from `root`; a folder
/// for all its files) without sharing its deletion: Windows then lets neither the bin move it nor
/// git delete or replace it, and the action would stop at it halfway (`why`), the files before
/// it in the bin or written (QA8; decided in the 0.34 plan, D-E). Nothing is moved nor
/// discarded. On Windows one opening per file, asking only to delete it (no content read); none
/// elsewhere, where an open file never stops a rename or a delete. Not caught: a program that
/// opens the file after the look, and a program's own `.exe` while it runs, which Windows lets
/// open but not delete (the user guide says both).
pub(crate) fn refuse_held_open(
    root: &str,
    paths: &[String],
    nothing_done: &str,
    why: &str,
) -> AppResult<()> {
    let held = held_open_among(root, paths);
    if held.is_empty() {
        return Ok(());
    }
    let names: Vec<&String> = held.iter().collect();
    let (is, it) = if names.len() == 1 {
        ("is", "it")
    } else {
        ("are", "them")
    };
    Err(AppError::Refused(format!(
        "{nothing_done}: {} {is} open in another program, which keeps Windows from moving, \
         deleting or replacing {it}, and {why}. Close {it} (or the program), then try again.",
        quoted_names(&names)
    )))
}

/// The files of `paths` another program holds open without sharing their deletion (Windows;
/// none elsewhere), sorted. A folder's files are walked, not through links, and never inside a
/// repository (a folder holding a `.git`: a submodule's checkout, which a reset with
/// `submodule.recurse` off leaves, or a repository the guard refuses or keeps before).
fn held_open_among(root: &str, paths: &[String]) -> Vec<String> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const DELETE: u32 = 0x0001_0000;
        const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const ERROR_SHARING_VIOLATION: i32 = 32;
        let held = |path: &Path| {
            std::fs::OpenOptions::new()
                .access_mode(DELETE)
                .share_mode(FILE_SHARE_ALL)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(path)
                .is_err_and(|error| error.raw_os_error() == Some(ERROR_SHARING_VIOLATION))
        };
        let mut found = Vec::new();
        let mut pending: Vec<String> = paths
            .iter()
            .map(|path| path.trim_end_matches('/').to_string())
            .collect();
        while let Some(path) = pending.pop() {
            let full = Path::new(root).join(&path);
            let Ok(meta) = std::fs::symlink_metadata(&full) else {
                continue;
            };
            if meta.is_dir() {
                if std::fs::symlink_metadata(full.join(".git")).is_ok() {
                    continue;
                }
                for entry in std::fs::read_dir(&full).into_iter().flatten().flatten() {
                    pending.push(format!("{path}/{}", entry.file_name().to_string_lossy()));
                }
            } else if held(&full) {
                found.push(path);
            }
        }
        found.sort();
        found.dedup();
        found
    }
    #[cfg(not(windows))]
    {
        let _ = (root, paths);
        Vec::new()
    }
}

/// The files in the folder at `path`, at any depth, links not followed; none for a file. No more than
/// a hundred thousand: it only serves to name some.
fn files_inside(path: &Path) -> Vec<PathBuf> {
    const AT_MOST: usize = 100_000;
    let mut files = Vec::new();
    if !path.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return files;
    }
    let mut folders = vec![path.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if files.len() >= AT_MOST {
                return files;
            }
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(entry.path()),
                _ => files.push(entry.path()),
            }
        }
    }
    files.sort();
    files
}

/// The error of a bin that refused `files` (paths from `root`): it may have taken some first (a
/// bin moves them one by one), which are no longer where they were and are named (B1). One look
/// at the disk per file, only once the bin refused.
///
/// On Linux a bin on another disk copies a folder, then deletes it file by file: one it cannot
/// delete leaves the folder there without the files before it (`inside`, those it held), whose
/// copies are among the bin's files with nothing that tells a file manager of them (DISCARD-6).
fn bin_refused(
    root: &str,
    files: &[String],
    inside: &[PathBuf],
    nothing_done: &str,
    error: &str,
) -> AppError {
    let bin = crate::trash::bin_name();
    let gone: Vec<String> = inside
        .iter()
        .filter(|file| {
            // In a folder still there: one taken whole is named below.
            file.symlink_metadata().is_err()
                && files.iter().any(|path| {
                    let path = Path::new(root).join(path);
                    file.starts_with(&path) && path.symlink_metadata().is_ok()
                })
        })
        .filter_map(|file| {
            let file = file.strip_prefix(root).ok()?;
            Some(file.to_string_lossy().replace('\\', "/"))
        })
        .collect();
    if !gone.is_empty() {
        let place = crate::trash::files_folder()
            .map(|folder| format!(" in '{}'", folder.display()))
            .unwrap_or_default();
        return AppError::General(format!(
            "{nothing_done} by git: the {bin} stopped inside a folder ({error}) and had already \
             taken {}. Their copies are among the {bin}'s files{place}, where a file manager may \
             not list them: copy them back from there. The rest is as it was.",
            super::partial::named(&gone)
        ));
    }
    let taken: Vec<&str> = files
        .iter()
        .filter(|file| Path::new(root).join(file).symlink_metadata().is_err())
        .map(String::as_str)
        .collect();
    let off = format!(
        "turn off Settings → General → Discarded Files → Move discarded files to the {bin} (the palette's Preferences: General)"
    );
    AppError::General(match taken.as_slice() {
        [] => format!(
            "{nothing_done}: the {bin} refused the files ({error}), so git did not run and every file is as it was. To go on without the {bin}, {off}."
        ),
        [one] => format!(
            "{nothing_done} by git: the {bin} took '{one}', then refused the other files ({error}). '{one}' is in the {bin}; the rest is as it was. Put it back from the {bin}, or {off}."
        ),
        [first, ..] => format!(
            "{nothing_done} by git: the {bin} took {} of the files ('{first}'…), then refused the others ({error}). Those are in the {bin}; the rest is as it was. Put them back from the {bin}, or {off}.",
            taken.len()
        ),
    })
}

// ---------------------------------------------------------------------------------------------
// Discarding every change of a repository, and the untracked files of a list.
// ---------------------------------------------------------------------------------------------

/// What [`discard_changes_in`] did.
pub(crate) struct DiscardedIn {
    /// The nested repositories the clean kept ([`Guard::nested_repositories`]).
    pub kept: Vec<String>,
    /// Whether anything else was discarded.
    pub anything_else: bool,
    /// What the guard of the discard kept and moved aside, for its final message.
    pub(crate) outcome: Outcome,
}

impl DiscardedIn {
    /// The end of the discard: `done` with the repositories that stayed ([`Outcome::say`]).
    pub(crate) fn say(
        &self,
        root: &str,
        done: AppResult<()>,
        anything_else: bool,
    ) -> AppResult<()> {
        self.outcome.say(root, done, &self.kept, anything_else)
    }

    /// Whether the bin took anything.
    pub(crate) fn binned(&self) -> bool {
        self.outcome.binned
    }
}

/// The changes of the repository at `root` thrown away: with `restore_tracked` every tracked
/// file back to `HEAD` (out of the index before the first commit), and the untracked files
/// under the pathspecs `untracked` deleted (`git clean -fd`, in as few commands as fit), `.`
/// for all of them. The folders the files named by a `:(literal)` pathspec leave empty go too,
/// as `git clean -fd` of the whole tree takes them. A file added to the index goes, an ignored
/// one (`git add -f`) too, as `git reset --hard` deletes it (B4); a file marked *Assume
/// Unchanged* stays as it is (C4); what stands where a file goes stays or goes to the bin first
/// ([`Guard::plan_discarding`]). Returns the nested repositories the clean kept under
/// `untracked` and those it was kept from deleting ([`kept_repositories`]), as read before it
/// ran ([`ChangesPlan`]), and whether anything else was discarded: a file moved to the bin,
/// one `reset` left changed, which `checkout` then restores (its list of *Unstaged changes after
/// reset*, but a gitlink, which neither moves, and what the guard leaves), a gitlink whose
/// staged commit `reset` took back, or one a clean removed. Once the bin took files, an error
/// says they are there ([`Guard::finish`]).
pub(crate) fn discard_changes_in(
    root: &str,
    restore_tracked: bool,
    untracked: &[String],
) -> AppResult<DiscardedIn> {
    plan_changes_in(root, restore_tracked, untracked)?.run(None)
}

/// What [`discard_changes_in`] reads before its first command: its preview
/// ([`ChangesPlan::preview`]), and what it runs with ([`ChangesPlan::run`]).
pub(crate) struct ChangesPlan<'r> {
    guard: Guard<'r>,
    root: &'r str,
    restore_tracked: bool,
    untracked: Vec<String>,
    has_head: bool,
    /// The files the index adds, which `HEAD` lacks (before the first commit, every file of it).
    added_files: Vec<String>,
    /// The other files whose staged version is not `HEAD`'s: the `reset` throws that version
    /// away even when the disk holds `HEAD`'s, and its list (unstaged changes after it) does not
    /// name them (the release review of 2026-12-07, minor 1).
    staged_files: Vec<String>,
    /// The files in conflict: one `HEAD` lacks is untracked once the `reset` took it out of the
    /// index, and goes.
    unmerged: Vec<String>,
    /// The gitlinks of the index before the reset ([`staged_gitlinks`]).
    gitlinks: Option<StagedGitlinks>,
}

/// Reads what [`discard_changes_in`] would do, changing nothing ([`ChangesPlan`]).
pub(crate) fn plan_changes_in<'r>(
    root: &'r str,
    restore_tracked: bool,
    untracked: &[String],
) -> AppResult<ChangesPlan<'r>> {
    let mut guard = Guard::new(root);
    // The files the index adds, which `HEAD` lacks: their committed version is none, so they go
    // as a discard of files deletes them (`reset` alone would leave them untracked, and a clean
    // keeps an ignored one, B4). The same command lists the other staged files, whose staged
    // version the `reset` throws away, and tells whether there is a `HEAD`: it fails without one
    // (then the branch itself is looked for: a failure alone never says "no commit").
    let added_to_head = || {
        git_exec(
            root,
            &[
                "diff",
                "--cached",
                "--name-status",
                "-z",
                "--no-renames",
                "--ignore-submodules=all",
                "--ita-visible-in-index",
                "HEAD",
                // A file named `HEAD` is not taken for it when there is no commit.
                "--",
            ],
        )
    };
    let (has_head, added_in_head) = if !restore_tracked {
        // The untracked files alone: nothing goes back to a commit.
        (true, None)
    } else {
        match added_to_head() {
            Ok(added) => (true, Some(added)),
            Err(error) if crate::git::exec::is_cancelled(&error.to_string()) => return Err(error),
            Err(_) => match commit_checked_out(root, "Nothing was discarded")? {
                Some(_) => (true, Some(added_to_head()?)),
                None => (false, None),
            },
        }
    };
    // `<status>\0<path>\0`, one pair a file.
    let (mut added_files, mut staged_files, mut unmerged) = (Vec::new(), Vec::new(), Vec::new());
    if let Some(listed) = &added_in_head {
        let fields = nul_separated(listed);
        for pair in fields.chunks(2) {
            if let [status, path] = pair {
                if status == "A" {
                    added_files.push(path.clone());
                } else {
                    staged_files.push(path.clone());
                }
                if status == "U" {
                    unmerged.push(path.clone());
                }
            }
        }
    } else if restore_tracked {
        added_files = index_files(root, &[".".to_string()])?;
    }
    guard.keep_repositories_holding(&added_files)?;
    // A file of a bare or broken repository given itself (the list shows the files of an
    // untracked folder one by one with `status.showUntrackedFiles=all`).
    let given_files: Vec<String> = untracked
        .iter()
        .map(|pathspec| plain(pathspec).to_string())
        .collect();
    guard.keep_repositories_holding(&given_files)?;
    // The repositories the clean would delete in the untracked folders, read before anything
    // runs.
    guard.keep_repositories_under(untracked)?;
    // The gitlinks the index adds (a submodule added or moved with `git mv`; every one before the
    // first commit): the `reset` (or `read-tree --empty`) takes them out of the index, and their
    // folders, untracked from then on, go with the clean. One whose `.git` git does not open is
    // kept; one with no `.git` that holds files is what stands where the index had a file, as a
    // folder where an added file was (the invariant generator's class 12 and its
    // counter-review). Read in process when it can.
    let gitlinks = if restore_tracked && has_head {
        staged_gitlinks(root)
    } else {
        None
    };
    let mut added_files_or_folders = added_files.clone();
    if restore_tracked {
        let added_gitlinks = match (&gitlinks, has_head) {
            (Some(gitlinks), _) => gitlinks.added.clone(),
            (None, true) => gitlinks_head_lacks(root)?,
            (None, false) => index_gitlinks(root)?,
        };
        guard.keep_gitlinks_git_would_delete(&added_gitlinks);
        added_files_or_folders.extend(added_gitlinks.into_iter().filter(|gitlink| {
            std::fs::symlink_metadata(Path::new(root).join(gitlink).join(".git")).is_err()
        }));
    }
    let everything = [".".to_string()];
    let no_gitlinks = BTreeSet::new();
    let tracked = (restore_tracked && has_head).then_some(Tracked {
        pathspecs: &everything,
        base: Some("HEAD"),
        files: &[],
        only_in_head: &[],
        gitlinks: &no_gitlinks,
        conflicts: Conflicts::Restored,
        // `reset`, then `checkout -- .`: a file marked Skip Worktree stays as it is.
        writes_skip_worktree: false,
    });
    guard.plan_discarding(
        tracked,
        added_files_or_folders,
        untracked,
        "Nothing was discarded",
    )?;
    if restore_tracked && has_head {
        // Before the `reset`, which rewrites the entries of the files marked Assume Unchanged
        // with a staged change and drops the mark.
        guard.read_assumed()?;
    }
    if let Some(gitlinks) = &gitlinks {
        // A gitlink staged where `HEAD` has a file is a repository in git's way, named as that.
        let blocked: HashSet<&str> = guard.blocked.iter().map(|b| b.way.path()).collect();
        let kept: Vec<KeptPath> = gitlinks
            .paths
            .iter()
            .filter(|path| !blocked.contains(path.as_str()))
            .map(|path| KeptPath {
                path: format!("{path}/"),
                why: KeptWhy::Submodule,
            })
            .collect();
        guard.also_kept.extend(kept);
    }
    Ok(ChangesPlan {
        guard,
        root,
        restore_tracked,
        untracked: untracked.to_vec(),
        has_head,
        added_files,
        staged_files,
        unmerged,
        gitlinks,
    })
}

impl ChangesPlan<'_> {
    /// What the discard would do, as read ([`Guard::preview`]).
    pub(crate) fn preview(&self) -> WorkingTreePreview {
        self.guard.preview()
    }

    /// The discard as read: refused when it would now lose what `shown` (the preview its
    /// confirmation showed, if any) did not name, before the bin or git touch anything.
    pub(crate) fn run(mut self, shown: Option<&WorkingTreePreview>) -> AppResult<DiscardedIn> {
        let result = self.run_guarded(shown);
        self.guard.finish(result)
    }

    fn run_guarded(&mut self, shown: Option<&WorkingTreePreview>) -> AppResult<DiscardedIn> {
        let (root, guard) = (self.root, &mut self.guard);
        guard.check_asked(shown, "Nothing was discarded")?;
        guard.bin_planned("Nothing was discarded")?;
        let mut anything_else = guard.binned();
        let then = self.restore_tracked.then_some("Nothing was discarded");
        anything_else |= guard.clean_first(Clean::Untracked, &self.untracked, then)?;
        let added = literal_pathspecs(&self.added_files);
        // Only what is still a file or a link: with a pathspec `git clean` deletes a folder
        // (`-d` or not), and one now where an added file was holds files the discard never
        // listed, ignored ones too under `-x` (it stays, or went to the bin first).
        let added: Vec<String> = added
            .into_iter()
            .filter(|pathspec| {
                std::fs::symlink_metadata(Path::new(root).join(plain(pathspec)))
                    .is_ok_and(|meta| !meta.is_dir())
            })
            .collect();
        let everything = [".".to_string()];
        let mut unstaged_before_head: Vec<String> = Vec::new();
        if self.restore_tracked {
            if self.has_head {
                // `--no-quiet` over a `reset.quiet=true`: its list is what this reads. A gitlink
                // in it (a submodule or an embedded repository at another commit) is left by the
                // `checkout`: not something discarded, unless `reset` took back its staged
                // commit; nor is what the guard leaves.
                let unstaged = git_exec(
                    root,
                    &[
                        "-c",
                        "core.quotePath=false",
                        "reset",
                        "--no-quiet",
                        "HEAD",
                        "--",
                    ],
                )?;
                let mut listed = unstaged
                    .lines()
                    .filter_map(|line| line.split_once('\t'))
                    .filter(|(_, path)| !guard.leaves(path));
                anything_else |= match &self.gitlinks {
                    Some(gitlinks) => {
                        gitlinks.staged
                        // A gitlink whose folder is gone is restored by the checkout.
                        || listed.any(|(status, path)| {
                            status == "D" || !gitlinks.paths.contains(path)
                        })
                    }
                    None => listed.next().is_some(),
                };
                // A staged version thrown away though the disk holds `HEAD`'s (a file `MM` put
                // back by hand): the `reset` discarded it, and its list does not say so.
                anything_else |= self.staged_files.iter().any(|path| !guard.leaves(path));
                guard.mark_assumed_again()?;
                guard.look_for_saves(false, &everything)?;
                if let Err(error) = guard.restore(Restore::CheckoutIndex, &everything) {
                    // Nothing in the index for `checkout -- .` to take: `HEAD` with no file (a
                    // first commit made with `--allow-empty`) leaves it empty after the reset,
                    // and a sparse checkout whose folders hold none of `HEAD`'s files leaves only
                    // entries marked Skip Worktree. git then refuses a pathspec that matches
                    // nothing ("pathspec '.' did not match"), and there is nothing to check out:
                    // the discard goes on to the clean. Read only when the checkout failed.
                    if !nothing_to_check_out(root)? {
                        return Err(error);
                    }
                }
            } else {
                // Before the first commit every file of the index goes from it: those inside a
                // repository kept stay on disk, unstaged (read only when one is kept).
                if !guard.kept.is_empty() {
                    let mut args = vec!["--literal-pathspecs", "ls-files", "-z", "--"];
                    args.extend(guard.kept.iter().map(|kept| kept.path.as_str()));
                    let staged = nul_separated(&git_exec(root, &args)?);
                    unstaged_before_head = guard
                        .kept
                        .iter()
                        .filter(|kept| {
                            staged
                                .iter()
                                .any(|file| file.starts_with(kept.path.as_str()))
                        })
                        .map(|kept| kept.path.clone())
                        .collect();
                }
                git_exec(root, &["read-tree", "--empty"])?;
            }
        }
        // A folder of a broken repository whose files were staged (`git add -A` takes them, not
        // its `.git`) is untracked only from here: the read before found it already
        // (`keep_repositories_holding`), and the clean keeps it out.
        // `-x` for these files alone: one added with `git add -f` may be ignored, which `clean`
        // keeps otherwise. Each pathspec is one file of the index; none of a kept repository.
        let mut added: Vec<String> = added
            .into_iter()
            .filter(|pathspec| !guard.in_kept(plain(pathspec)))
            .collect();
        if !guard.bin_cleans {
            if self.has_head && !self.unmerged.is_empty() {
                let still = index_files(root, &literal_pathspecs(&self.unmerged))?;
                added.extend(
                    literal_pathspecs(&self.unmerged)
                        .into_iter()
                        .filter(|path| !still.iter().any(|file| file == plain(path))),
                );
            }
            anything_else |= guard.clean(Clean::FilesEvenIgnored, &added)?;
        }
        anything_else |= guard.clean_last()?;
        let gone: Vec<String> = added
            .into_iter()
            .chain(self.untracked.iter().cloned())
            .collect();
        remove_folders_left_empty(root, &gone);
        // The files the index added inside a repository kept (a broken one's, staged with `git
        // add -A`): the `reset` took them out of the index, and they stay on disk with it.
        let mut outcome = guard.outcome();
        outcome.unstaged_in = unstaged_before_head;
        if self.restore_tracked && self.has_head {
            let mut unstaged_in: Vec<String> = guard
                .kept
                .iter()
                .filter(|kept| {
                    self.added_files
                        .iter()
                        .any(|file| file.starts_with(kept.path.as_str()))
                })
                .map(|kept| kept.path.clone())
                .collect();
            unstaged_in.sort();
            unstaged_in.dedup();
            outcome.unstaged_in = unstaged_in;
        }
        Ok(DiscardedIn {
            kept: guard.nested_repositories(),
            anything_else,
            outcome,
        })
    }
}

/// Whether every entry of the index of `root` is marked Skip Worktree (none at all included):
/// `git checkout -- .` has nothing to take then, and refuses. One `git ls-files -t`.
fn nothing_to_check_out(root: &str) -> AppResult<bool> {
    Ok(nul_separated(&git_exec(root, &["ls-files", "-z", "-t"])?)
        .iter()
        .all(|entry| entry.starts_with("S ")))
}

/// What *Discard All* ([`super::discard_all`]) would do, changing nothing.
pub(crate) fn discard_all_preview(root: &str) -> AppResult<WorkingTreePreview> {
    Ok(plan_changes_in(root, true, &[".".to_string()])?.preview())
}

/// The gitlinks of the index before a `git reset HEAD` ([`discard_changes_in`]).
struct StagedGitlinks {
    /// Their paths.
    paths: HashSet<String>,
    /// Whether one of them records another commit than `HEAD` does at its path (or `HEAD` has
    /// none there): the reset takes that staged change back.
    staged: bool,
    /// Those at a path where `HEAD` has no gitlink (a submodule added or moved with `git mv`):
    /// the reset leaves their folders untracked ([`Guard::keep_gitlinks_git_would_delete`]).
    added: Vec<String>,
}

/// [`StagedGitlinks`], read in process (the index, and `HEAD`'s tree at those paths): no git
/// process. `None` when in-process reads are off or fail: every line of the reset then counts,
/// as before. A gitlink of `HEAD` taken out of the index (`git rm --cached`) is not seen.
fn staged_gitlinks(root: &str) -> Option<StagedGitlinks> {
    if !crate::git::inproc::enabled() {
        return None;
    }
    let index = crate::git::inproc_state::index_gitlinks_with_ids(root).ok()?;
    if index.is_empty() {
        return Some(StagedGitlinks {
            paths: Default::default(),
            staged: false,
            added: Vec::new(),
        });
    }
    let paths: Vec<&str> = index.iter().map(|(path, _)| path.as_str()).collect();
    let in_head = crate::git::inproc_state::gitlinks(root, &paths).ok()?;
    let staged = index.iter().any(|(path, id)| in_head.get(path) != Some(id));
    let added = index
        .iter()
        .filter(|(path, _)| !in_head.contains_key(path))
        .map(|(path, _)| path.clone())
        .collect();
    Some(StagedGitlinks {
        paths: index.into_iter().map(|(path, _)| path).collect(),
        staged,
        added,
    })
}

/// [`StagedGitlinks::added`] read with git, when the in-process read is off or failed: one `git
/// diff --cached --raw` of what the index adds, of which only the gitlinks are kept (whatever
/// `submodule.<name>.ignore` says: `--ignore-submodules=none`, which never looks into a
/// submodule's files with `--cached`).
fn gitlinks_head_lacks(root: &str) -> AppResult<Vec<String>> {
    let listed = git_exec(
        root,
        &[
            "diff",
            "--cached",
            "--raw",
            "-z",
            "--no-renames",
            "--no-abbrev",
            "--diff-filter=A",
            "--ignore-submodules=none",
            "HEAD",
            "--",
        ],
    )?;
    // `:<mode> <mode> <hash> <hash> A\0<path>\0`.
    let mut added = Vec::new();
    let mut fields = listed.split('\0');
    while let Some(meta) = fields.next() {
        let Some(meta) = meta.strip_prefix(':') else {
            continue;
        };
        let path = fields.next().unwrap_or_default();
        if meta.split(' ').nth(1) == Some("160000") && !path.is_empty() {
            added.push(path.to_string());
        }
    }
    Ok(added)
}

/// The gitlinks of the index (paths from the top), before the first commit, where all of them
/// are added: in process when it can, else one `git ls-files --stage`.
fn index_gitlinks(root: &str) -> AppResult<Vec<String>> {
    if crate::git::inproc::enabled()
        && let Ok(index) = crate::git::inproc_state::index_gitlinks_with_ids(root)
    {
        return Ok(index.into_iter().map(|(path, _)| path).collect());
    }
    let listed = git_exec(root, &["ls-files", "--stage", "-z"])?;
    Ok(nul_separated(&listed)
        .into_iter()
        .filter_map(|entry| {
            let (meta, path) = entry.split_once('\t')?;
            meta.starts_with("160000 ").then(|| path.to_string())
        })
        .collect())
}

/// The pathspecs that make `git clean -fd` delete the untracked `files` (relative to `root`, as
/// the repository's status lists them) and nothing else: a folder git lists as untracked as a
/// whole (`ls-files --others --directory`) goes as one pathspec, so a `node_modules` of 20 000
/// files is one `git clean` and one item in the bin, not thousands; the others one by one.
/// A folder goes whole only when it holds one of `files`, every untracked file git finds in it
/// now is one of `files` (`git clean -fd` keeps the ignored ones), and no repository is inside
/// it ([`holds_a_repository`]): git lists nothing of a `.git`, and `clean` deletes one that is
/// not a valid repository (a half-copied clone) and a bare one. Two `git ls-files` for two files
/// or more.
pub(crate) fn untracked_pathspecs(root: &str, files: &[String]) -> AppResult<Vec<String>> {
    if files.len() < 2 {
        return Ok(literal_pathspecs(files));
    }
    let folders: HashSet<String> = nul_separated(&git_exec(
        root,
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--directory",
        ],
    )?)
    .into_iter()
    .filter(|path| path.ends_with('/'))
    .collect();
    // The outermost folder git lists that holds each file, if any.
    let folder_of = |file: &str| -> Option<String> {
        file.match_indices('/')
            .map(|(at, _)| &file[..=at])
            .find(|folder| folders.contains(*folder) && file.len() > folder.len())
            .map(str::to_string)
    };
    let mut candidates: Vec<String> = files.iter().filter_map(|file| folder_of(file)).collect();
    candidates.sort_unstable();
    candidates.dedup();
    let mut whole_candidates = Vec::new();
    for folder in candidates {
        if !holds_a_repository(root, &folder)? {
            whole_candidates.push(folder);
        }
    }
    // What git finds untracked in them now: a folder holding anything not among `files` goes file
    // by file instead.
    let listed: HashSet<&str> = files.iter().map(String::as_str).collect();
    let mut whole: HashSet<String> = whole_candidates.iter().cloned().collect();
    for batch in command_line_batches(&whole_candidates) {
        let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard", "--"];
        let pathspecs = literal_pathspecs(batch);
        args.extend(pathspecs.iter().map(String::as_str));
        for found in nul_separated(&git_exec(root, &args)?) {
            if !listed.contains(found.as_str())
                && let Some(folder) = folder_of(&found)
            {
                whole.remove(&folder);
            }
        }
    }
    let mut pathspecs = Vec::new();
    let mut taken = HashSet::new();
    for file in files {
        match folder_of(file).filter(|folder| whole.contains(folder)) {
            Some(folder) => {
                if taken.insert(folder.clone()) {
                    pathspecs.push(format!(":(literal){folder}"));
                }
            }
            None => pathspecs.push(format!(":(literal){file}")),
        }
    }
    Ok(pathspecs)
}

/// Removes `folder` and the folders in it when they hold no file at all; a link is a file.
fn remove_folders_of_nothing(folder: &Path) {
    if !std::fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_dir()) {
        return;
    }
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            remove_folders_of_nothing(&entry.path());
        }
    }
    let _ = std::fs::remove_dir(folder);
}

/// Removes the folders above the files `pathspecs` named (`:(literal)` ones) that are empty now,
/// up to `root`: `git clean` of a file leaves its folder. Only empty folders, each the first time.
pub(crate) fn remove_folders_left_empty(root: &str, pathspecs: &[String]) {
    let root = Path::new(root);
    let mut folders = BTreeSet::new();
    for path in pathspecs
        .iter()
        .filter_map(|p| p.strip_prefix(":(literal)"))
    {
        let mut folder = Path::new(path.trim_end_matches('/')).parent();
        while let Some(dir) = folder.filter(|dir| !dir.as_os_str().is_empty()) {
            if !folders.insert(dir.to_path_buf()) {
                break;
            }
            folder = dir.parent();
        }
    }
    // The deepest first, each once: a folder empty only once all those under it went is tried
    // after them. One that still holds something stays (`remove_dir` refuses it).
    let mut folders: Vec<_> = folders.into_iter().collect();
    folders.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
    for dir in folders {
        let _ = std::fs::remove_dir(root.join(dir));
    }
}

// ---------------------------------------------------------------------------------------------
// The stash that cleans the untracked files.
// ---------------------------------------------------------------------------------------------

/// Why the checkout's autostash must not run here, `None` when it may: `git stash push
/// --include-untracked` (no pathspec: the form that keeps the index of each file) saves what git
/// lists and then resets and cleans the working tree, so it deletes a repository `clean` would
/// delete ([`kept_repositories`], C5) and overwrites a file marked *Assume Unchanged* that has
/// local changes, which it never saved (`git reset --hard` rewrites such a file, the diff of the
/// stash skips it). git's own autostash (`rebase --autostash`) leaves untracked files alone;
/// here the autostash is refused, saying why, and the checkout's refusal stands. One `git
/// ls-files --others --directory`, and only with files marked *Assume Unchanged* one `git
/// hash-object` of them against the index.
pub(crate) fn autostash_refusal(root: &str) -> AppResult<Option<String>> {
    let (kept, names) = kept_and_refused_names(root, &[".".to_string()], &mut None)?;
    let names = super::letter_case::deleted_unsaved_by_a_stash(root, &names)?;
    let assumed = assumed_with_changes(root)?;
    let in_the_way = what_the_stash_would_delete(root)?;
    let mut sentences = Vec::new();
    if !names.is_empty() {
        let names: Vec<&String> = names.iter().collect();
        let (has, it) = if names.len() == 1 {
            ("has a name", "it")
        } else {
            ("have names", "them")
        };
        sentences.push(format!(
            "{} {has} git keeps in no stash, which would delete {it} without saving {it}: rename {it}, \
             or move {it} out of this repository",
            quoted_names(&names)
        ));
    }
    if !in_the_way.is_empty() {
        let paths: Vec<&String> = in_the_way.iter().collect();
        let (stand, them) = if paths.len() == 1 {
            ("stands", "it")
        } else {
            ("stand", "them")
        };
        sentences.push(format!(
            "{} {stand} where git has a file or a folder, with what the stash would delete \
             without saving it (a Git repository, ignored files, a file where a submodule goes) as \
             it puts back what git has: move {them} out of this repository, or commit or stash \
             your changes yourself",
            quoted_names(&paths)
        ));
    }
    if !kept.is_empty() {
        let paths: Vec<&String> = kept.iter().map(|kept| &kept.path).collect();
        let (them, is) = if paths.len() == 1 {
            ("it", "a broken or bare repository")
        } else {
            ("them", "broken or bare repositories")
        };
        sentences.push(format!(
            "{} is {is} in an untracked folder, which the stash would delete with all it holds \
             (git cleans the untracked folders once they are stashed), and CtrlGit does not \
             delete repositories: move {them} out of this repository, or commit or stash your \
             changes yourself",
            quoted_names(&paths)
        ));
    }
    if !assumed.is_empty() {
        let paths: Vec<&String> = assumed.iter().collect();
        let (is, it, has) = if paths.len() == 1 {
            ("is", "it", "has")
        } else {
            ("are", "them", "have")
        };
        sentences.push(format!(
            "{} {is} marked Assume Unchanged and {has} local changes, which a stash would \
             overwrite without saving them (git skips such files): turn Assume Unchanged off \
             for {it} (Locally Ignored Files), or commit your changes yourself",
            quoted_names(&paths)
        ));
    }
    Ok((!sentences.is_empty()).then(|| {
        format!(
            "CtrlGit did not stash your changes to check out: {}.",
            sentences.join("; and ")
        )
    }))
}

/// What stands where a file of `HEAD` goes that `git stash push --include-untracked` would
/// delete without saving it (a folder ending in `/`): its `reset --hard` writes the file and
/// removes what is in the way, and the stash saves only the untracked files git lists, never a
/// repository nor an ignored file. So a folder where a file goes that holds a repository or an
/// ignored file, an ignored file (or link) where a folder goes, and a file where a submodule's
/// folder goes (code review 2026-11-26, section 13, R1, and the counter-review of phase 9a). One
/// `git diff`; for what is in the way, a walk of a folder and one `git ls-files` of what is
/// ignored. Without a commit, nothing (git does not stash then).
fn what_the_stash_would_delete(root: &str) -> AppResult<Vec<String>> {
    let Ok(diff) = worktree_diff(root, Some("HEAD"), &[".".to_string()], true) else {
        return Ok(Vec::new());
    };
    let gitlinks = diff.gitlinks_in_the_way.clone();
    let files: Vec<(String, bool)> = written_by(&diff, Conflicts::Restored);
    let files: Vec<(&str, bool)> = files
        .iter()
        .map(|(file, gitlink)| (file.as_str(), *gitlink))
        .collect();
    // Whether git ignores `path` or something in it. A folder in the way stands where the index
    // has a file of the same name, and git drops a listed `gen/` whose name the index has
    // (`index_name_is_other`): `--directory` then listed nothing for a folder its `.gitignore`
    // names (`gen/`), and the stash deleted its files unasked (Windows verification of the 0.33
    // plan, phase 8). A folder is listed file by file, which only a folder in the way costs.
    let ignored = |path: &str, directory: bool| -> AppResult<bool> {
        let pathspec = format!(":(literal){path}");
        let mut args = vec![
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
        ];
        if directory {
            args.push("--directory");
        }
        args.extend(["--", pathspec.as_str()]);
        Ok(!git_exec(root, &args)?.is_empty())
    };
    let mut found = Vec::new();
    for way in in_the_way(root, &files) {
        match way {
            InTheWay::Folder { file } => {
                let folder = format!("{file}/");
                if holds_a_repository_at(&Path::new(root).join(&file)) || ignored(&folder, false)? {
                    found.push(folder);
                }
            }
            InTheWay::File { at, .. } => {
                // One the index has no more is an untracked file, which the stash saves.
                let replaced = || -> AppResult<bool> {
                    Ok(gitlinks.contains(&at)
                        && super::set_aside::tracked_among(root, std::slice::from_ref(&at))?
                            .contains_key(&at))
                };
                if replaced()? || ignored(&at, true)? {
                    found.push(at);
                }
            }
        }
    }
    Ok(found)
}

/// The ignored files in `folder` (no `/` at its end), sorted: `git ls-files --others --ignored
/// --directory` of `<folder>/`, which names a folder all ignored once (`node_modules/`), not
/// each of its files; git also lists the files of a folder it names when no pattern names the
/// folder itself, and those go with it. When a `.gitignore` names `folder` itself, `--directory`
/// lists nothing (the index has its name, `index_name_is_other`) or `folder` whole: then the
/// files one by one, without `--directory`.
fn ignored_files_in(root: &str, folder: &str) -> AppResult<Vec<String>> {
    let pathspec = format!(":(literal){folder}/");
    let list = |directory: bool| -> AppResult<Vec<String>> {
        let mut args = vec![
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
        ];
        if directory {
            args.push("--directory");
        }
        args.extend(["--", pathspec.as_str()]);
        let mut names: Vec<String> = git_exec(root, &args)?
            .split('\0')
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect();
        names.sort();
        Ok(names)
    };
    let listed = list(true)?;
    if listed.is_empty()
        || listed
            .iter()
            .any(|name| name.trim_end_matches('/') == folder)
    {
        return list(false);
    }
    // Sorted, a folder comes before what it holds.
    let mut entries: Vec<String> = Vec::new();
    for name in listed {
        if !entries
            .iter()
            .any(|kept| kept.ends_with('/') && name.starts_with(kept.as_str()))
        {
            entries.push(name);
        }
    }
    Ok(entries)
}

/// The files on disk marked *Assume Unchanged* or *Skip Worktree* (by hand or by a sparse
/// checkout) whose content is not the one the index records, sorted: what `git submodule deinit`
/// deletes with them though no status lists it (counter-review of code review 2026-12-01b, M2: a
/// file marked *Skip Worktree* with local changes went for good). One `git ls-files -v` more
/// than [`assumed_with_changes`], and its hashing.
pub(crate) fn marked_with_changes_on_disk(root: &str) -> AppResult<Vec<String>> {
    // `S`, or `s` with both marks; read with git, which names a sparse checkout's marks too.
    let out = git_exec_bytes(root, &["ls-files", "-v", "-z"])?;
    let skipped: BTreeSet<String> = out
        .split(|&b| b == 0)
        .filter(|entry| {
            entry.len() >= 3 && entry[1] == b' ' && entry[0].eq_ignore_ascii_case(&b's')
        })
        .map(|entry| String::from_utf8_lossy(&entry[2..]).into_owned())
        .collect();
    let mut changed = assumed_with_changes(root)?;
    changed.extend(differing_from_index(root, skipped.into_iter().collect())?);
    changed.retain(|path| std::fs::symlink_metadata(Path::new(root).join(path)).is_ok());
    changed.sort();
    changed.dedup();
    Ok(changed)
}

/// The files marked *Assume Unchanged* whose content on disk is not the one the index records:
/// local changes no `git status` lists. One `git hash-object --stdin-paths` (with the
/// attributes' filters, as git stores the file) against one `git ls-files --stage`; nothing
/// without such a file.
pub(super) fn assumed_with_changes(root: &str) -> AppResult<Vec<String>> {
    differing_from_index(root, assume_unchanged_files(root)?.into_iter().collect())
}

/// Of `files` (paths of the index), those whose content on disk is not the one the index
/// records, a file gone from the disk and a name `hash-object` can't read included, sorted.
fn differing_from_index(root: &str, files: Vec<String>) -> AppResult<Vec<String>> {
    let (assumed, odd): (Vec<String>, Vec<String>) = files
        .into_iter()
        .partition(|path| !path.contains(['\n', '\r']) && !path.starts_with('"'));
    // A name `hash-object --stdin-paths` can't read as written (a line break, a leading quote)
    // counts as changed: the autostash is refused rather than risking its changes.
    if assumed.is_empty() {
        return Ok(odd);
    }
    let mut recorded = std::collections::HashMap::new();
    for batch in command_line_batches(&literal_pathspecs(&assumed)) {
        let mut args = vec!["ls-files", "-z", "--stage", "--"];
        args.extend(batch.iter().map(String::as_str));
        // `<mode> <id> <stage>\t<path>`
        for entry in git_exec(root, &args)?.split('\0') {
            if let Some((meta, path)) = entry.split_once('\t')
                && let Some(id) = meta.split(' ').nth(1)
            {
                recorded.insert(path.to_string(), id.to_string());
            }
        }
    }
    let (on_disk, gone): (Vec<String>, Vec<String>) = assumed.into_iter().partition(|path| {
        std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| meta.is_file())
    });
    // A file deleted from the disk: its deletion is a local change the stash does not save.
    let mut changed = gone;
    changed.extend(odd);
    if !on_disk.is_empty() {
        let mut input = on_disk.join("\n");
        input.push('\n');
        let hashed = git_exec_stdin(root, &["hash-object", "--stdin-paths"], &input)?;
        changed.extend(
            on_disk
                .into_iter()
                .zip(hashed.lines())
                .filter(|(path, hash)| recorded.get(path).map(String::as_str) != Some(hash.trim()))
                .map(|(path, _)| path),
        );
    }
    changed.sort();
    Ok(changed)
}

/// What the checkout's autostash would do, changing nothing: refused, saying why, when the stash
/// would destroy what it does not save ([`autostash_refusal`]); otherwise nothing is lost (what
/// it saves comes back with its pop once the checkout is done), and the files marked *Assume
/// Unchanged* (unchanged, or it would be refused) and *Skip Worktree* stay as they are.
pub(crate) fn autostash_preview(root: &str) -> AppResult<WorkingTreePreview> {
    if let Some(why) = autostash_refusal(root)? {
        return Ok(WorkingTreePreview::refused(why));
    }
    let mut guard = Guard::new(root);
    guard.keep_marked_under(&[".".to_string()])?;
    Ok(guard.preview())
}

/// The checkout's autostash: `git stash push --include-untracked -m <message>`, run once
/// [`autostash_refusal`] said nothing stands in its way.
pub(crate) fn autostash_push(root: &str, message: &str) -> AppResult<String> {
    // The checkout it makes way for was refused already: a last look, before anything moves.
    refuse_during_an_operation(root, "check out")?;
    crate::git::head::refuse_a_stash_list_cut(root, "Nothing was checked out")?;
    git_exec(
        root,
        &["stash", "push", "--include-untracked", "-m", message],
    )
}

// ---------------------------------------------------------------------------------------------
// git's own autostash: `git pull --autostash`, `git rebase --autostash`.
// ---------------------------------------------------------------------------------------------

/// The paths of `HEAD` that the `git reset --hard` of git's own autostash writes and that may
/// find something in their way (`true` with a gitlink): the deleted files, those of another type
/// (a gitlink whose folder is a file now), those in conflict. One `git diff`; nothing without a
/// commit (git has no autostash then).
fn written_by_git_autostash(root: &str, nothing_done: &str) -> AppResult<Vec<(String, bool)>> {
    match worktree_diff(root, Some("HEAD"), &[".".to_string()], true) {
        Ok(diff) => Ok(written_by(&diff, Conflicts::Restored)),
        Err(error) => match commit_checked_out(root, nothing_done)? {
            Some(_) => Err(error),
            None => Ok(Vec::new()),
        },
    }
}

impl Guard<'_> {
    /// What git's own autostash deletes without saving it (`git pull --autostash`, `git rebase
    /// --autostash`, the restructuring's residues, phase 4), read before git or the bin touch
    /// anything. git saves the changes of the tracked files with `git stash create`, never an
    /// untracked or ignored file nor a repository, then runs `git reset --hard`, which deletes
    /// what stands where `HEAD` has a file ([`in_the_way`], as Git 2.56 does it): a folder
    /// where it has a file, with all it holds (untracked and ignored files, a repository with
    /// its history); a file or a link where it has a folder, or a submodule. A folder holding
    /// only folders loses nothing. An untracked file where `HEAD` has a file is never touched
    /// (git refuses: "would be overwritten by reset"), nor are the untracked files elsewhere,
    /// the changes of a file marked *Assume Unchanged* or a broken repository in an untracked
    /// folder: unlike the checkout's `stash push --include-untracked`
    /// ([`autostash_refusal`]), git's autostash cleans nothing.
    ///
    /// `written`: the paths the reset writes ([`written_by_git_autostash`]), or those the list
    /// of changes shows deleted or of another type. A repository in the way is refused, starting
    /// with `nothing_done`: the bin does not take repositories, and CtrlGit does not delete
    /// them. The rest is lost; with the bin on it goes there first ([`Guard::bin_planned`]).
    /// A `stat` per path and per folder above it, each once, and a walk of a folder in the way.
    pub(crate) fn plan_git_autostash(
        &mut self,
        written: &[(String, bool)],
        nothing_done: &str,
    ) -> AppResult<()> {
        let root = self.root;
        let (mut repositories, aside) = in_the_way_of_a_reset(root, written);
        if !repositories.is_empty() {
            repositories.sort();
            let names: Vec<&String> = repositories.iter().collect();
            let (holds, it, its) = if names.len() == 1 {
                ("holds a Git repository", "it", "its")
            } else {
                ("hold Git repositories", "them", "their")
            };
            return Err(AppError::Refused(format!(
                "{nothing_done}: {} {holds}, where the last commit has a file. git's autostash \
                 would delete {it} with {its} history (it saves your changes, then resets the \
                 working tree, and it never saves a repository); CtrlGit does not delete \
                 repositories, and the {} does not take them. Move {it} out of this \
                 repository's folder, or commit or stash your changes yourself, then try again.",
                quoted_names(&names),
                crate::trash::bin_name()
            )));
        }
        self.plan_lost_to_the_bin(aside, Vec::new(), nothing_done)
    }

    /// What a stash of the whole working tree deletes without saving it (`git stash push`,
    /// with `include_untracked` `--include-untracked`; the restructuring's residues, phase 4),
    /// read before git or the bin touch anything; as Git 2.56 does it:
    ///
    /// - with the untracked files, what [`autostash_refusal`] reads: a folder where the last
    ///   commit has a file that holds an ignored file or a repository, an ignored file where it
    ///   has a folder, a file where a submodule goes ([`what_the_stash_would_delete`]), and a
    ///   broken or bare repository in an untracked folder the stash cleans
    ///   ([`kept_repositories`]);
    /// - without them, what git's own autostash deletes ([`Guard::plan_git_autostash`]): what
    ///   stands where the last commit has a file, untracked files too, which this stash does
    ///   not save;
    /// - either way, the changes of a file marked *Assume Unchanged*, which the stash skips and
    ///   its `reset --hard` writes over;
    /// - with the untracked files, those whose name git keeps in no stash (`aux.h` on Windows), which
    ///   it leaves out and then deletes (WINDOWS-W1 of the search for lost work): lost, with the bin
    ///   on too.
    ///
    /// A repository is refused, starting with `nothing_done`; the rest is lost, and with the bin
    /// on goes there first (a file marked *Assume Unchanged* whole: the reset then writes the
    /// index's version back, the mark stays). A stash of paths (`stash push -- <paths>`) runs
    /// `checkout` and `clean` of those paths, which stop with an error over what is in the way
    /// and lose nothing of the above: not read. Reads, with the untracked files: one `git
    /// ls-files --others --directory`, one `git diff`, one or two `git ls-files` per thing in the way;
    /// without: one `git diff`; the files marked in process, and one `git hash-object` of them.
    pub(crate) fn plan_a_stash(
        &mut self,
        include_untracked: bool,
        nothing_done: &str,
    ) -> AppResult<()> {
        let root = self.root;
        let mut unsaved = Vec::new();
        let (mut repositories, mut aside) = if include_untracked {
            let mut repositories = Vec::new();
            let mut aside = Vec::new();
            for path in what_the_stash_would_delete(root)? {
                match path.strip_suffix('/') {
                    Some(folder) if holds_a_repository_at(&Path::new(root).join(folder)) => {
                        repositories.push(path);
                    }
                    // The stash saves the untracked files git lists in it, and its reset deletes
                    // the rest: only its ignored files go, a folder all ignored as one (review of
                    // the 0.33, minor 18: binned whole, the folder took them out of the stash).
                    Some(folder) => aside.extend(ignored_files_in(root, folder)?),
                    None => aside.push(path),
                }
            }
            let (kept, names) = kept_and_refused_names(root, &[".".to_string()], &mut None)?;
            repositories.extend(kept.into_iter().map(|kept| kept.path));
            unsaved = super::letter_case::deleted_unsaved_by_a_stash(root, &names)?;
            (repositories, aside)
        } else {
            in_the_way_of_a_reset(root, &written_by_git_autostash(root, nothing_done)?)
        };
        if !repositories.is_empty() {
            repositories.sort();
            repositories.dedup();
            let names: Vec<&String> = repositories.iter().collect();
            let (holds, it, its) = if names.len() == 1 {
                ("holds a Git repository", "it", "its")
            } else {
                ("hold Git repositories", "them", "their")
            };
            return Err(AppError::Refused(format!(
                "{nothing_done}: {} {holds} that the stash would delete with {its} history (in a \
                 folder where the last commit has a file, or broken or bare in an untracked \
                 folder the stash cleans); CtrlGit does not delete repositories, and the {} does \
                 not take them. Move {it} out of this repository's folder, then stash again.",
                quoted_names(&names),
                crate::trash::bin_name()
            )));
        }
        aside.sort();
        aside.dedup();
        let assumed = assumed_with_changes(root)?;
        refuse_read_as_another(&unsaved, nothing_done)?;
        self.plan_lost_to_the_bin(aside, assumed, nothing_done)?;
        // Not to the bin: the Recycle Bin refuses such names too, and would stop the stash.
        self.lost.extend(unsaved);
        Ok(())
    }

    /// Adds `paths` to the versions only the index holds that the action throws away.
    pub(super) fn also_lost_staged(&mut self, mut paths: Vec<String>) {
        self.lost_staged.append(&mut paths);
        self.lost_staged.sort();
        self.lost_staged.dedup();
    }

    /// Plans what an action of git's that takes no paths loses: `aside`, what stands where git
    /// writes a file (a folder ends in `/`), and `files`, other files it writes over; with the
    /// bin on, all of it goes there first ([`Guard::bin_planned`]).
    pub(super) fn plan_lost_to_the_bin(
        &mut self,
        mut aside: Vec<String>,
        files: Vec<String>,
        nothing_done: &str,
    ) -> AppResult<()> {
        let root = self.root;
        aside.sort();
        aside.dedup();
        if self.bin && (!aside.is_empty() || !files.is_empty()) {
            let mut binned: Vec<String> = aside
                .iter()
                .map(|path| path.trim_end_matches('/').to_string())
                .chain(files.iter().cloned())
                .collect();
            binned.sort();
            binned.dedup();
            refuse_binned_names_not_utf8(root, &binned, &HashSet::new(), nothing_done)?;
            drop_nested(&mut binned);
            self.to_bin = binned;
            self.aside = aside.clone();
        }
        self.lost.extend(aside);
        self.lost.extend(files);
        self.looked = true;
        Ok(())
    }
}

/// What stands where a `git reset --hard` to `HEAD` writes `written` ([`in_the_way`]) and goes
/// with it: the repositories (a folder ending in `/`), and the rest. A folder holding only
/// folders loses nothing.
pub(super) fn in_the_way_of_a_reset(
    root: &str,
    written: &[(String, bool)],
) -> (Vec<String>, Vec<String>) {
    let files: Vec<(&str, bool)> = written
        .iter()
        .map(|(path, gitlink)| (path.as_str(), *gitlink))
        .collect();
    let mut repositories: Vec<String> = Vec::new();
    let mut aside: Vec<String> = Vec::new();
    for way in in_the_way(root, &files) {
        match way {
            InTheWay::Folder { file } => {
                let dir = Path::new(root).join(&file);
                if !holds_anything_but_folders(&dir) {
                    continue;
                }
                if holds_a_repository_at(&dir) {
                    repositories.push(format!("{file}/"));
                } else {
                    aside.push(format!("{file}/"));
                }
            }
            InTheWay::File { at, .. } => aside.push(at),
        }
    }
    (repositories, aside)
}

/// What git's own autostash would delete in the repository at `root`, changing nothing
/// ([`Guard::plan_git_autostash`]); a repository in its way is the preview's refusal. `written`:
/// the paths the list of changes shows deleted or of another type (`true` with a gitlink), which
/// costs no git process; `None` reads them (one `git diff`).
pub(crate) fn git_autostash_preview(
    root: &str,
    written: Option<&[(String, bool)]>,
    nothing_done: &str,
) -> AppResult<WorkingTreePreview> {
    let read;
    let written = match written {
        Some(written) => written,
        None => {
            read = written_by_git_autostash(root, nothing_done)?;
            &read
        }
    };
    let mut guard = Guard::new(root);
    match guard.plan_git_autostash(written, nothing_done) {
        Ok(()) => Ok(guard.preview()),
        Err(AppError::Refused(why)) => Ok(WorkingTreePreview::refused(why)),
        Err(error) => Err(error),
    }
}

/// *Stash Anyway* of the question that showed `shown`: what git's autostash would delete, read
/// again before the first command (one `git diff`), refused when it would now lose what the
/// question did not name ([`Guard::check_asked`]); then the bin takes it, with the bin as the
/// question said ([`crate::trash::with_the_bin_as_asked`]). Returns what the bin took, as
/// named (a folder ending in `/`); the action that runs the autostash comes after.
pub(crate) fn git_autostash_asked(
    root: &str,
    shown: &WorkingTreePreview,
    nothing_done: &str,
) -> AppResult<Vec<String>> {
    crate::trash::with_the_bin_as_asked(shown.said_the_bin(), || {
        let written = written_by_git_autostash(root, nothing_done)?;
        let mut guard = Guard::new(root);
        guard.plan_git_autostash(&written, nothing_done)?;
        guard.check_asked(Some(shown), nothing_done)?;
        guard.bin_planned(nothing_done)?;
        Ok(guard.binned_as_named())
    })
}

/// What a stash of the whole working tree would delete in the repository at `root`, changing
/// nothing ([`Guard::plan_a_stash`]); a repository in its way is the preview's refusal.
pub(crate) fn stash_preview(
    root: &str,
    include_untracked: bool,
    nothing_done: &str,
) -> AppResult<WorkingTreePreview> {
    let mut guard = Guard::new(root);
    match guard.plan_a_stash(include_untracked, nothing_done) {
        Ok(()) => Ok(guard.preview()),
        Err(AppError::Refused(why)) => Ok(WorkingTreePreview::refused(why)),
        Err(error) => Err(error),
    }
}

/// *Stash Anyway* of the question that showed `shown` ([`stash_preview`]), before the stash: the
/// same read again, refused when it would now lose what the question did not name; then the bin
/// takes what goes, with the bin as the question said. Returns what the bin took, as named.
pub(crate) fn stash_asked(
    root: &str,
    include_untracked: bool,
    shown: &WorkingTreePreview,
    nothing_done: &str,
) -> AppResult<Vec<String>> {
    crate::trash::with_the_bin_as_asked(shown.said_the_bin(), || {
        let mut guard = Guard::new(root);
        guard.plan_a_stash(include_untracked, nothing_done)?;
        guard.check_asked(Some(shown), nothing_done)?;
        guard.bin_planned(nothing_done)?;
        Ok(guard.binned_as_named())
    })
}

// ---------------------------------------------------------------------------------------------
// Hard Reset: `git reset --hard <commit>`.
// ---------------------------------------------------------------------------------------------

/// What a refusal of a Hard Reset starts with.
const NOTHING_RESET: &str = "Nothing was reset";

/// What a Hard Reset ([`plan_hard_reset`]) reads before its first command: its preview
/// ([`HardResetPlan::preview`]), and what it runs with ([`HardResetPlan::run`]).
pub(crate) struct HardResetPlan<'r> {
    guard: Guard<'r>,
    root: &'r str,
    /// The commit, as its full id: the reset goes where the read looked.
    commit: String,
    /// Files marked *Skip Worktree* or *Assume Unchanged* that the commit changes, on disk with
    /// the content the index records: git looks at their stat data, not their content, and
    /// refuses the reset over one it can't tell is unchanged ([`Guard::plan_a_hard_reset`]).
    marked_written: Vec<String>,
}

/// Reads what `git reset --hard <commit>` would throw away in the repository at `root`, changing
/// nothing ([`Guard::plan_a_hard_reset`]); a refusal is an [`AppError::Refused`] starting with
/// "Nothing was reset". `commit` is anything git takes for a commit; the reset goes to the one
/// it named when read. A full id (what the graph and the reflog pass) is read in process; any
/// other name with one `git rev-parse` more than the guard's read.
pub(crate) fn plan_hard_reset<'r>(root: &'r str, commit: &str) -> AppResult<HardResetPlan<'r>> {
    not_an_option(commit, "revision")?;
    crate::git::exec::refuse_a_repository_gone(Path::new(root))
        .map_err(|gone| AppError::Refused(format!("{NOTHING_RESET}: {gone}")))?;
    refuse_but_at_an_applied_step(root, "reset").map_err(|refusal| {
        let why = refusal.to_string().replacen('A', "a", 1);
        AppError::Refused(format!(
            "{NOTHING_RESET}: {}",
            why.trim_end_matches(" Nothing was changed.")
        ))
    })?;
    let in_process = (crate::git::inproc::enabled()
        && crate::git::inproc_cache::is_object_id(commit))
    .then(|| crate::git::inproc::resolve_commit(root, commit).ok())
    .flatten();
    let id = in_process
        .or_else(|| {
            git_exec(
                root,
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("{commit}^{{commit}}"),
                ],
            )
            .ok()
        })
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            AppError::Refused(format!(
                "{NOTHING_RESET}: '{commit}' is not a commit of this repository."
            ))
        })?;
    let mut guard = Guard::new(root);
    let marked_written = guard.plan_a_hard_reset(&id)?;
    Ok(HardResetPlan {
        guard,
        root,
        commit: id,
        marked_written,
    })
}

impl HardResetPlan<'_> {
    /// What the reset would do, as read ([`Guard::preview`]).
    pub(crate) fn preview(&self) -> WorkingTreePreview {
        self.guard.preview()
    }

    /// What stood where the commit has a file or a folder and goes to the bin first, as named.
    pub(crate) fn aside(&self) -> Vec<String> {
        self.guard.aside().to_vec()
    }

    /// The reset as read: refused when it would now lose what `shown` (the preview its question
    /// showed, if any; an empty one when nothing was asked) did not name, before the bin or git
    /// touch anything ([`Guard::check_asked`]); then the bin takes what the read found
    /// ([`Guard::bin_planned`]), and `git -c submodule.recurse=false reset --hard <commit>` runs.
    /// Returns whether the bin took anything; an error of git once it did says the files are
    /// there ([`Guard::finish`]).
    pub(crate) fn run(mut self, shown: Option<&WorkingTreePreview>) -> AppResult<bool> {
        let result = self.run_guarded(shown);
        self.guard.finish(result)
    }

    fn run_guarded(&mut self, shown: Option<&WorkingTreePreview>) -> AppResult<bool> {
        let root = self.root;
        self.guard.check_asked(shown, NOTHING_RESET)?;
        // A file marked Skip Worktree or Assume Unchanged that the commit changes: git refuses
        // the reset when the file's stat data is not the index's, whatever it holds (a file only
        // touched); or a commit with a name git does not write here. Its own check, run without
        // changing anything (`read-tree -n`), before the bin takes anything; one process, only when
        // there is such a file or something for the bin.
        let check = [
            "-c",
            "submodule.recurse=false",
            "read-tree",
            "-n",
            "--reset",
            "-u",
            &self.commit,
        ];
        if (!self.marked_written.is_empty() || !self.guard.to_bin.is_empty())
            && let Err(error) = git_exec(root, &check)
        {
            let said = git_message(&error).trim().trim_end_matches('.').to_string();
            if self.marked_written.is_empty() || !said.contains("not uptodate") {
                // Another refusal of git's (another git at work, its `index.lock`): said as it is.
                return Err(AppError::Refused(format!(
                    "{NOTHING_RESET}: git's own check before the reset failed ({said})."
                )));
            }
            let names: Vec<&String> = self.marked_written.iter().collect();
            let (is, it) = if names.len() == 1 {
                ("is", "it")
            } else {
                ("are", "them")
            };
            return Err(AppError::Refused(format!(
                "{NOTHING_RESET}: {} {is} marked Skip Worktree or Assume Unchanged, and the \
                 commit has another version of {it}; git looks at such a file's time stamps, not \
                 at what it holds, and refuses to reset over {it} ({}). Turn the mark off for \
                 {it} (Locally Ignored Files), then reset again.",
                quoted_names(&names),
                said
            )));
        }
        // A file another program holds open (Windows): the bin, or git, would stop on it with
        // the working tree half the commit's (QA8; decided in the 0.34 plan, D-E).
        refuse_held_open(
            root,
            &self.guard.written_by_git,
            NOTHING_RESET,
            "the reset would stop at it halfway",
        )?;
        self.guard.bin_planned(NOTHING_RESET)?;
        // What was saved while the bin took the others goes there too: git writes over every file, and
        // that save would have no copy (RESET-6 of the search for lost work).
        // Looked for with nothing in the bin yet too: a file may come while the plan reads.
        // A log a program goes on writing: the reset ends all the same, the other files are gone to the
        // bin by now, and says which.
        let mut goes_on = Vec::new();
        if self.guard.bin {
            for round in 1.. {
                let saved = self.guard.saved_since_the_plan()?;
                if saved.is_empty() {
                    break;
                }
                if round == 5 {
                    goes_on.clone_from(&saved);
                }
                refuse_binned_names_not_utf8(root, &saved, &HashSet::new(), NOTHING_RESET)?;
                self.guard.binned |= move_to_bin(root, &saved, NOTHING_RESET)?;
                if !goes_on.is_empty() {
                    break;
                }
                for path in saved {
                    self.guard.watched.insert(path, None);
                }
            }
        }
        // With nothing for the bin nobody has looked yet.
        refuse_while_git_is_at_work(root, NOTHING_RESET)?;
        // `submodule.recurse` off: with it on, git would force every submodule to the commit
        // recorded and throw away the work inside it, with nothing in the bin.
        let reset = [
            "-c",
            "submodule.recurse=false",
            "reset",
            "--hard",
            "-q",
            &self.commit,
        ];
        let mut done = git_exec(root, &reset);
        // The program made the file again under git, which writes none over one that came: again.
        let mut tries = if goes_on.is_empty() { 0 } else { 5 };
        while tries > 0
            && (done.as_ref()).is_err_and(|error| git_message(error).contains(": File exists"))
        {
            done = git_exec(root, &reset);
            tries -= 1;
        }
        done.map_err(|error| half_reset(root, &self.commit, error))?;
        if !goes_on.is_empty() {
            let (is, it) = match goes_on.len() {
                1 => ("is", "it"),
                _ => ("are", "they"),
            };
            return Err(AppError::PartlyDone(format!(
                "Reset (hard) to {}, but {} {is} saved again and again by another program: what {it} \
                 held is in the {}, but for what was written in the last moments.",
                &self.commit[..7.min(self.commit.len())],
                quoted_names(&goes_on.iter().collect::<Vec<_>>()),
                crate::trash::bin_name(),
            )));
        }
        Ok(self.guard.binned())
    }
}

/// The files and the index back from `commit`, which a checkout had written in both without moving `HEAD`,
/// to `HEAD`: `git read-tree -m -u`, as a checkout goes from one commit to another. git refuses, with
/// nothing changed, over a file changed since or one it does not track. Refused here over an ignored one,
/// which git takes for nothing, and where one of the two has a repository, whose folder it may delete.
pub(super) fn go_back_from_a_written_index(root: &str, commit: &str) -> AppResult<()> {
    super::refuse_during_an_operation(root, "put the files back")?;
    let nothing = |why: &str| {
        AppError::Refused(format!(
            "Nothing was put back: git had written '{}' in the staging area too, and going back is \
             refused: {}",
            super::operation::short_hash(root, commit).unwrap_or_else(|| commit.to_string()),
            why.trim()
        ))
    };
    let between = git_exec(
        root,
        &["diff-tree", "-r", "--raw", "-z", commit, "HEAD", "--"],
    )?;
    let gitlink = between
        .split('\0')
        .filter_map(|entry| entry.strip_prefix(':'))
        .any(|entry| entry.split(' ').take(2).any(|mode| mode == "160000"));
    if gitlink {
        return Err(nothing("a submodule is among what changes."));
    }
    // What stands where `HEAD` has a file that `commit` has not: only `commit`'s own files may.
    let names = |filter: &str, a: &str, b: &str| {
        let args = [
            "diff-tree",
            "-r",
            "-z",
            "--name-only",
            "--no-renames",
            filter,
            a,
            b,
            "--",
        ];
        git_exec(root, &args).map(|out| nul_separated(&out).into_iter().collect::<BTreeSet<_>>())
    };
    let its_own = names("--diff-filter=D", commit, "HEAD")?;
    let new_there = names("--diff-filter=D", "HEAD", commit)?;
    let mut in_the_way = BTreeSet::new();
    // For the others, only a file or a link where one of their folders was.
    for path in names("--diff-filter=d", commit, "HEAD")? {
        let ends = path.match_indices('/').map(|(at, _)| at);
        for end in ends.chain([path.len()]) {
            let at = &path[..end];
            let full = Path::new(root).join(at);
            match full.symlink_metadata() {
                Err(_) => break,
                Ok(there) if !there.is_dir() => {
                    if end < path.len() || new_there.contains(&path) {
                        in_the_way.insert(at.to_string());
                    }
                    break;
                }
                Ok(_) if end == path.len() && new_there.contains(&path) => {
                    in_the_way.extend(files_inside(&full).iter().filter_map(|file| {
                        let file = file.strip_prefix(root).ok()?;
                        Some(file.to_string_lossy().replace('\\', "/"))
                    }));
                }
                Ok(_) => {}
            }
        }
    }
    if let Some(first) = in_the_way.difference(&its_own).next() {
        return Err(nothing(&format!(
            "'{first}' stands where git would write. Move it away, then try again."
        )));
    }
    // `read-tree` looks at the times alone: a file only touched since would stop it. Fails when one did
    // change, which it then says.
    let _ = git_exec(root, &["update-index", "-q", "--refresh"]);
    let args = [
        "-c",
        "submodule.recurse=false",
        "read-tree",
        "-m",
        "-u",
        commit,
        "HEAD",
    ];
    git_exec(root, &args).map(|_| ()).map_err(|error| {
        nothing(&format!(
            "{}. Checking out again goes on with your changes in the files, once what stopped it is solved",
            git_message(&error).trim().trim_end_matches('.')
        ))
    })
}

/// `error` of a `git reset --hard <commit>` that stopped part way: git moves the branch last, so the files
/// it had written show as changes of a branch that has not moved (RESET-8). Named are only those that are
/// the commit's version, never a change of the user's. A few git commands, only then.
fn half_reset(root: &str, commit: &str, error: AppError) -> AppError {
    let said = git_message(&error).trim().to_string();
    if crate::git::exec::is_cancelled(&said)
        || super::checked_out(root).tip.as_deref() == Some(commit)
    {
        return error;
    }
    let differ = |deleted: &str| -> Vec<String> {
        let args = [
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--ignore-submodules=all",
            deleted,
            "HEAD",
            commit,
            "--",
        ];
        let there = |path: &str| std::fs::symlink_metadata(Path::new(root).join(path)).is_ok();
        let listed = git_exec(root, &args).map(|out| nul_separated(&out));
        listed
            .unwrap_or_default()
            .into_iter()
            .filter(|path| !path.contains(['\n', '\r']))
            .filter(|path| there(path) == (deleted == "--diff-filter=d"))
            .collect()
    };
    let same = super::index::same_as_in_commit(root, commit, &differ("--diff-filter=d"));
    let mut written: Vec<String> = same.unwrap_or_default().into_iter().collect();
    written.extend(differ("--diff-filter=D"));
    if written.is_empty() {
        return error;
    }
    written.sort();
    let (are, them) = match written.len() {
        1 => ("is", "it"),
        _ => ("are", "them"),
    };
    AppError::GitError(format!(
        "git stopped part way: the branch has not moved, and {} {are} already as that commit has \
         {them}. Reset again once this is solved, or discard {them}: {said}",
        super::partial::named(&written)
    ))
}

/// Runs `read` so that the *Cancel* of the thread that started it (`cancel`, taken there) stops
/// its git commands too: a read on a thread of its own does not see that thread's flag.
fn cancelled_with<T>(
    cancel: &Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    read: impl FnOnce() -> T,
) -> T {
    match cancel {
        Some(cancel) => crate::git::exec::cancellable(cancel.clone(), read),
        None => read(),
    }
}

/// What a thread of a scope returned; its panic goes on in the thread that waits for it.
fn joined<T>(handle: std::thread::ScopedJoinHandle<'_, T>) -> T {
    handle
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// What `git reset --hard <commit>` would do in the repository at `root`, changing nothing
/// ([`WorkingTreeAction::HardReset`](super::WorkingTreeAction::HardReset)).
pub(crate) fn hard_reset_preview(root: &str, commit: &str) -> AppResult<WorkingTreePreview> {
    Ok(plan_hard_reset(root, commit)?.preview())
}

impl Guard<'_> {
    /// What `git reset --hard <commit>` (`commit` a full id) checks and reads before git or the
    /// bin touch anything, as Git 2.56 does it (the restructuring's residues, phase 2a). Git takes
    /// no paths here: the guard can keep nothing out, only move to the bin what goes, or refuse.
    /// What goes ([`Guard::preview`]; with the bin on, what it takes first):
    ///
    /// - the work of the tracked files that no commit holds: their staged and unstaged changes,
    ///   the files staged as new and those added with `git add -N` (deleted when the commit lacks
    ///   them), the files in conflict; a file whose content is `HEAD`'s loses nothing
    ///   (`ORIG_HEAD` keeps that commit), and before the first commit one with the commit's
    ///   content neither;
    /// - a file marked *Assume Unchanged* with local changes, which git writes over when the
    ///   commit has the index's version;
    /// - an untracked or ignored file where the commit has a file (git writes over it), and what
    ///   stands where the commit writes one of its files ([`in_the_way`]): a folder where it has
    ///   a file goes with all it holds, untracked and ignored files too; an untracked file where
    ///   it has a folder, or a submodule, goes.
    ///
    /// Refused, naming them and why, before anything:
    ///
    /// - a repository (with a `.git`, sound or broken, or bare) in a folder git deletes, or one
    ///   git would write the commit's files into or delete files of the index from: the bin does
    ///   not take repositories, and CtrlGit does not delete them;
    /// - a file marked *Skip Worktree* or *Assume Unchanged* with local changes (or a folder in
    ///   its place) that the commit changes or lacks: git refuses the reset ("not uptodate").
    ///
    /// In a sparse checkout an untracked file outside the patterns where the commit has a file is
    /// named and binned, though git leaves it on disk (a tracked file with changes from then on):
    /// more than git, nothing lost; the patterns are not read.
    ///
    /// Left as git leaves them: the untracked and ignored files nothing writes over, the work
    /// inside submodules (`submodule.recurse` off), a file marked *Skip Worktree* the commit does
    /// not change (named as kept). Returns the files marked either way that the commit changes
    /// and that hold the index's content, for git's own check before the bin
    /// ([`HardResetPlan::run`]).
    ///
    /// Reads: `HEAD` in process (or one `git rev-parse`); then, at the same time, one `git diff
    /// --raw HEAD`, one `git diff --cached --raw HEAD` (against the commit before the first one),
    /// one `git diff-index --cached <commit>` and one `git diff` of the disk against the index:
    /// four processes, which on Windows cost each its start more than what it reads (release
    /// review of 2026-12-06, minor 6). The files marked in process (or one `git ls-files -v`),
    /// and only when such files are on disk one `git ls-files --stage` and one `git hash-object`
    /// of them; a `stat` per folder above the paths the commit writes, each once; one `git
    /// ls-tree` only when something stands in its way.
    pub(crate) fn plan_a_hard_reset(&mut self, commit: &str) -> AppResult<Vec<String>> {
        let root = self.root;
        let bin = self.bin;
        let everything = [".".to_string()];
        let meta = |path: &str| std::fs::symlink_metadata(Path::new(root).join(path)).ok();
        let a_file_on_disk = |path: &str| meta(path).is_some_and(|meta| !meta.is_dir());
        let has_head = commit_checked_out(root, NOTHING_RESET)?.is_some();
        // Before the first commit (an unborn branch) the commit itself is what holds a file: one
        // of the index with its content is no work to lose (counter-review of phase 2a).
        let base = if has_head { "HEAD" } else { commit };

        // Where the index and the commit differ.
        let against_commit = || {
            git_exec(
                root,
                &[
                    "diff-index",
                    "--cached",
                    "--raw",
                    "-z",
                    "--no-abbrev",
                    "--no-renames",
                    "--ignore-submodules=none",
                    commit,
                    "--",
                ],
            )
        };
        // The work no commit holds: what differs from `base` on disk.
        let on_disk = || worktree_diff(root, Some(base), &everything, false);
        // What the index has that `base` does not: `A` a file staged as new (or with `git add
        // -N`), any other status but a deletion a staged version. One read for both.
        let in_the_index = || {
            git_exec(
                root,
                &[
                    "diff",
                    "--cached",
                    "--raw",
                    "-z",
                    "--no-abbrev",
                    "--no-renames",
                    "--ignore-submodules=all",
                    "--ita-visible-in-index",
                    base,
                    "--",
                ],
            )
        };
        // The files whose content on disk is not the index's: git's own answer, by its stat data
        // and, for a file only saved again or touched, by content, whatever the user's
        // `diff.autoRefreshIndex` says (it may then refresh the index's stat data, as `git
        // status` does; never its content). A file rewritten with the same size and time stamp
        // passes for the index's, as with `git status` and the `git diff HEAD` above.
        let not_the_index = || {
            git_exec(
                root,
                &[
                    "-c",
                    "diff.autoRefreshIndex=true",
                    "diff",
                    "--name-only",
                    "-z",
                    "--no-renames",
                    "--ignore-submodules=all",
                ],
            )
        };
        // The four reads, independent of each other, at once: each git process costs its start,
        // ~50 ms on Windows whatever it reads, and the reset reads them all again before it runs
        // (release review of 2026-12-06, minor 6: 15 processes one after the other against
        // v0.28.0's one, 1 043 ms against 251 ms on 5 000 files). *Cancel* stops each of them,
        // as it stops the commands of the thread that asked. A read that failed is read once more
        // alone: a `git diff` that refreshes the index replaces it while another git opens it,
        // which Git for Windows can refuse ("index file open failed: Permission denied").
        let cancel = crate::git::exec::current_cancel();
        let (out, head, staged, unstaged) = std::thread::scope(|scope| {
            let against_commit_read = scope.spawn(|| cancelled_with(&cancel, against_commit));
            let on_disk_read = scope.spawn(|| cancelled_with(&cancel, on_disk));
            let in_the_index_read = scope.spawn(|| cancelled_with(&cancel, in_the_index));
            let not_the_index_read = scope.spawn(|| cancelled_with(&cancel, not_the_index));
            (
                joined(against_commit_read),
                joined(on_disk_read),
                joined(in_the_index_read),
                joined(not_the_index_read),
            )
        });
        let out = out.or_else(|_| against_commit())?;
        let head = head.or_else(|_| on_disk())?;
        let staged = staged.or_else(|_| in_the_index())?;
        let unstaged = unstaged.or_else(|_| not_the_index())?;

        // Where the index and the commit differ: `:<commit's mode> <index's mode> <ids> <status>`.
        let mut commit_has: HashMap<String, String> = HashMap::new();
        let mut commit_lacks: HashSet<String> = HashSet::new();
        // Of `commit_lacks`, the submodules: a file in place of one is read by no diff of files.
        let mut gitlinks_lacked: HashSet<String> = HashSet::new();
        let mut index_lacks: Vec<String> = Vec::new();
        let mut fields = out.split('\0');
        while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
            let mut parts = meta.trim_start_matches(':').split(' ');
            let (Some(theirs), Some(ours), Some(status)) =
                (parts.next(), parts.next(), parts.nth(2))
            else {
                continue;
            };
            if theirs == "000000" {
                commit_lacks.insert(path.to_string());
                if ours == "160000" {
                    gitlinks_lacked.insert(path.to_string());
                }
                continue;
            }
            // A file in conflict has no mode of the index's: it is in the index all the same.
            if ours == "000000" && !status.starts_with('U') {
                index_lacks.push(path.to_string());
            }
            commit_has.insert(path.to_string(), theirs.to_string());
        }

        // The work no commit holds: what differs from `HEAD` in the index or on disk (a file in
        // conflict, a file staged as new or with `git add -N` among them), or every file of the
        // index before the first commit.
        let mut added: Vec<String> = Vec::new();
        let mut staged_versions: Vec<String> = Vec::new();
        // The files the index has another version of than `base`.
        let mut in_the_base: HashSet<&str> = HashSet::new();
        // `:<modes> <base's id> <index's id> <status>`, then the path.
        let mut fields = staged.split('\0');
        while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
            let mut parts = meta.trim_start_matches(':').split(' ');
            let (Some(index_id), Some(status)) = (parts.nth(3), parts.next()) else {
                continue;
            };
            if status.starts_with(['M', 'T']) {
                in_the_base.insert(path);
            }
            if status.starts_with('A') {
                added.push(path.to_string());
            }
            // An entry of `git add -N` holds nothing (git shows it as the empty blob, as it
            // shows a file staged empty): no version of it to lose.
            let holds_nothing = status.starts_with('A') && EMPTY_BLOBS.contains(&index_id);
            if !status.starts_with('D')
                && !status.starts_with('U')
                && !path.is_empty()
                && !holds_nothing
            {
                staged_versions.push(path.to_string());
            }
        }
        let mut lost: BTreeSet<String> = BTreeSet::new();
        lost.extend(head.changed.iter().chain(&head.unmerged).cloned());
        lost.extend(added.iter().cloned());
        // Those whose name is not UTF-8 are found nowhere on disk by the name read: looked for as
        // read, and refused below, never passed over (RESET-1 of the data loss hunt).
        let mut read_as = DiskReadAs::new(root);
        let mut not_utf8: Option<String> =
            lost.iter().find(|path| read_as.at(path).is_some()).cloned();
        lost.retain(|path| a_file_on_disk(path));
        // A version only the index holds, which the reset throws away and the bin does not take:
        // its file gone from the disk (`git add f; rm f`, counter-review of phase 2b), back to
        // `HEAD`'s content (`git add f`, then `f` edited back: no diff against `HEAD` sees it),
        // or holding a third content, which the bin takes instead (release review of
        // 2026-12-06, I1, and its counter-review). Named apart, so the question and the reset
        // without a question see it; not when the commit has that version (the index is the
        // commit's there), which the reset writes back. Whether the disk holds the staged
        // version is the `git diff` of the disk against the index read above.
        let written_by_the_commit =
            |path: &String| commit_has.contains_key(path) || commit_lacks.contains(path);
        let staged_elsewhere: HashSet<&str> = unstaged.split('\0').collect();
        let mut lost_staged: Vec<String> = staged_versions
            .into_iter()
            .filter(|path| written_by_the_commit(path))
            .filter(|path| !lost.contains(path) || staged_elsewhere.contains(path.as_str()))
            .collect();
        lost_staged.sort();

        // The files marked Assume Unchanged or Skip Worktree, which no diff shows as changed on
        // disk (git takes them for the index's).
        let assumed = self.assumed()?.clone();
        let skipped = self.skipped.clone().unwrap_or_default();
        let commit_changes =
            |path: &String| commit_has.contains_key(path) || commit_lacks.contains(path);
        let mut refused_marked: Vec<String> = Vec::new();
        let mut marked_written: Vec<String> = Vec::new();
        let mut to_hash: Vec<String> = Vec::new();
        let mut candidates: Vec<(String, bool)> = Vec::new();
        // What the plan leaves on disk, each with its stamp from before it was read.
        let mut left: HashMap<String, Option<FileStamp>> = HashMap::new();
        for file in assumed.iter().chain(skipped.difference(&assumed)) {
            let only_assumed = !skipped.contains(file);
            if bin && (only_assumed || commit_changes(file)) {
                left.insert(file.clone(), stamp_at(root, file));
            }
            if not_utf8.is_none()
                && (commit_changes(file) || only_assumed)
                && read_as.at(file).is_some()
            {
                not_utf8 = Some(file.clone());
            }
            let Some(found) = meta(file) else {
                // Not on disk: git writes the commit's version, over what stands where its folder goes, or
                // has nothing to delete. One marked Skip Worktree that the commit keeps it leaves missing.
                if only_assumed || commit_changes(file) {
                    candidates.push((file.clone(), false));
                }
                continue;
            };
            if found.is_dir() {
                if commit_changes(file) {
                    refused_marked.push(file.clone());
                } else if only_assumed {
                    // git takes the folder for a change, and writes the file over it.
                    candidates.push((file.clone(), false));
                }
            } else if found.file_type().is_symlink() {
                // A link: its content is where it points, which no hash of the file reads. git's own
                // check decides (its stat data) when the commit changes it; one marked Assume
                // Unchanged the commit keeps may be written over, so it is named (and binned).
                if commit_changes(file) {
                    marked_written.push(file.clone());
                } else if only_assumed {
                    lost.insert(file.clone());
                } else if skipped.len() <= 1000 {
                    lost.remove(file);
                    self.also_kept.push(KeptPath {
                        path: file.clone(),
                        why: KeptWhy::SkipWorktree,
                    });
                }
            } else if commit_changes(file) || only_assumed {
                to_hash.push(file.clone());
            } else if skipped.len() <= 1000 {
                // Skip Worktree, a version the commit does not change: git leaves it as it is.
                lost.remove(file);
                self.also_kept.push(KeptPath {
                    path: file.clone(),
                    why: KeptWhy::SkipWorktree,
                });
            } else {
                lost.remove(file);
            }
        }
        let differs: HashSet<String> = differing_from_index(root, to_hash.clone())?
            .into_iter()
            .collect();
        for file in to_hash {
            match (commit_changes(&file), differs.contains(&file)) {
                (true, true) => refused_marked.push(file),
                // The index's content, written over or deleted: lost only when that content is
                // no commit's (a staged change), as read above.
                (true, false) => marked_written.push(file),
                // Assume Unchanged, the commit has the index's version: git writes it over the
                // local changes.
                (false, true) => {
                    lost.insert(file);
                }
                // The same content stays.
                (false, false) => {
                    lost.remove(&file);
                }
            }
        }

        // An untracked or ignored file where the commit has a file: git writes over it. Still in
        // the folder though its deletion is staged, it is written over by the committed version.
        let deleted: HashSet<&String> = head.deleted.iter().collect();
        let mut written_over = Vec::new();
        for path in &index_lacks {
            let gitlink_or_folder = commit_has
                .get(path)
                .is_some_and(|mode| mode == "160000" || mode == "040000");
            if !gitlink_or_folder && a_file_on_disk(path) {
                lost.insert(path.clone());
                if deleted.contains(path) {
                    written_over.push(path.clone());
                }
            }
        }

        // What stands where the commit writes a file: a folder where it has a file, a file where
        // it has a folder. The paths it writes: those where it differs from the index, and those
        // where the index is the commit's but the disk is not (a file deleted, a folder in its
        // place; a file the index adds that is a folder now).
        candidates.extend(
            commit_has
                .iter()
                .map(|(path, mode)| (path.clone(), mode == "160000")),
        );
        candidates.extend(head.deleted.iter().map(|path| (path.clone(), false)));
        candidates.extend(
            head.gitlinks_in_the_way
                .iter()
                .map(|path| (path.clone(), true)),
        );
        candidates.extend(
            added
                .iter()
                .filter(|path| !commit_has.contains_key(*path))
                .map(|path| (path.clone(), false)),
        );
        // Where the commit has nothing git writes nothing: what stands there stays.
        candidates.retain(|(path, _)| !commit_lacks.contains(path));
        // Not a submodule's folder: a file that comes there may be where the commit makes a folder.
        self.stays_in_the_way
            .extend(commit_lacks.difference(&gitlinks_lacked).cloned());
        candidates.sort();
        candidates.dedup();
        // The same for names that are not UTF-8: what stands there, and an untracked file.
        let not_utf8 = not_utf8.or_else(|| {
            let mut goes = |(path, gitlink): &&(String, bool)| {
                read_as.at(path).is_some_and(|there| match there {
                    ReadAs::File => !gitlink && index_lacks.contains(path),
                    ReadAs::Folder(dir) => !gitlink && holds_anything_but_folders(&dir),
                    ReadAs::FileAbove | ReadAs::Unread => true,
                })
            };
            candidates
                .iter()
                .find(|candidate| goes(candidate))
                .map(|(path, _)| path.to_string())
        });
        if let Some(file) = not_utf8 {
            return Err(AppError::Refused(format!(
                "{NOTHING_RESET}: '{file}' has a name that is not valid UTF-8, so CtrlGit can't tell \
                 what the reset would throw away there, nor move it to the {}. Rename it or move it \
                 away, or commit or stash it, then reset again.",
                crate::trash::bin_name()
            )));
        }
        let written: Vec<(&str, bool)> = candidates
            .iter()
            .map(|(path, gitlink)| (path.as_str(), *gitlink))
            .collect();
        let ways = in_the_way(root, &written);
        // Only where the commit has the file: one read of what it has there.
        let unknown: Vec<String> = ways
            .iter()
            .map(|way| match way {
                InTheWay::Folder { file } | InTheWay::File { file, .. } => file.clone(),
            })
            .filter(|file| !commit_has.contains_key(file))
            .collect();
        let modes = modes_in(root, commit, &unknown)?;
        let mode_of = |file: &String| commit_has.get(file).or_else(|| modes.get(file));
        let mut refused_repositories: Vec<String> = Vec::new();
        let mut aside: Vec<String> = Vec::new();
        for way in ways {
            match &way {
                InTheWay::Folder { file } => {
                    // A gitlink goes where the folder is: git leaves it.
                    if !mode_of(file).is_some_and(|mode| mode != "160000") {
                        self.stays_in_the_way.insert(file.clone());
                        continue;
                    }
                    let dir = Path::new(root).join(file);
                    if !holds_anything_but_folders(&dir) {
                        continue;
                    }
                    if holds_a_repository_at(&dir) {
                        refused_repositories.push(format!("{file}/"));
                    } else {
                        aside.push(format!("{file}/"));
                    }
                }
                InTheWay::File { at, file } => {
                    // A file of the index git deletes itself: its work is read above.
                    let read_above = commit_lacks.contains(at) && !gitlinks_lacked.contains(at);
                    if mode_of(file).is_none() || read_above {
                        self.stays_in_the_way.insert(at.clone());
                        continue;
                    }
                    self.stays_in_the_way.remove(at);
                    aside.push(at.clone());
                }
            }
        }

        // A repository in a folder the commit writes files into or deletes files from: git would
        // write into its working tree, or delete its files (one of a broken repository's staged
        // with `git add -A`). Not a file the reset only puts back as the index has it: a `.git`
        // made in a tracked folder keeps it all the same (counter-review of phase 2a).
        let reached: Vec<String> = commit_has
            .keys()
            .chain(&commit_lacks)
            .chain(&added)
            .cloned()
            .collect();
        for repository in repositories_reached(root, &reached)? {
            if !refused_repositories.contains(&repository) {
                refused_repositories.push(repository);
            }
        }

        refused_repositories.sort();
        refused_marked.sort();
        refused_marked.dedup();
        let mut sentences = Vec::new();
        if !refused_repositories.is_empty() {
            let names: Vec<&String> = refused_repositories.iter().collect();
            let (is, it) = if names.len() == 1 {
                ("is a Git repository", "it")
            } else {
                ("are Git repositories", "them")
            };
            sentences.push(format!(
                "{} {is} in the reset's way: git would delete {it} with {} history, or write \
                 the commit's files into {it} or delete them from {it}; CtrlGit does not delete \
                 repositories, and the {} does not take them. Move {it} out of this \
                 repository's folder, then reset again",
                quoted_names(&names),
                if names.len() == 1 { "its" } else { "their" },
                crate::trash::bin_name()
            ));
        }
        if !refused_marked.is_empty() {
            let names: Vec<&String> = refused_marked.iter().collect();
            let (is, it, has) = if names.len() == 1 {
                ("is", "it", "has")
            } else {
                ("are", "them", "have")
            };
            sentences.push(format!(
                "{} {is} marked Skip Worktree or Assume Unchanged and {has} local changes, and \
                 the commit has another version of {it}: git refuses to reset over such a file. \
                 Turn the mark off for {it} (Locally Ignored Files) to have {it} discarded with \
                 the rest, or move {it} away, then reset again",
                quoted_names(&names)
            ));
        }
        if !sentences.is_empty() {
            return Err(AppError::Refused(format!(
                "{NOTHING_RESET}: {}.",
                sentences.join("; and ")
            )));
        }

        // The submodules stay at the commit they are at, with their work.
        self.also_kept
            .extend(head.gitlinks_moved.iter().map(|path| KeptPath {
                path: format!("{path}/"),
                why: KeptWhy::Submodule,
            }));
        aside.sort();
        aside.dedup();
        lost.extend(aside.iter().cloned());
        written_over.sort();
        if bin {
            let mut files: Vec<String> = lost
                .iter()
                .map(|path| path.trim_end_matches('/').to_string())
                .collect();
            files.sort_unstable();
            files.dedup();
            refuse_binned_names_not_utf8(root, &files, &HashSet::new(), NOTHING_RESET)?;
            drop_nested(&mut files);
            self.to_bin = files;
        }
        if cfg!(windows) {
            let mut written: Vec<String> = commit_has
                .keys()
                .chain(&commit_lacks)
                .chain(&lost)
                .cloned()
                .collect();
            written.sort_unstable();
            written.dedup();
            self.written_by_git = written;
        }
        if bin {
            // For the last look before git writes, once the bin took what is to go.
            let taken: HashSet<&str> = self.to_bin.iter().map(String::as_str).collect();
            let gone = |path: &str| {
                taken.contains(path)
                    || path
                        .match_indices('/')
                        .any(|(at, _)| taken.contains(&path[..at]))
            };
            // Of the files `git diff` lists, the plan leaves only those with a staged change put back by
            // hand to what `base` has: no work to lose, once git says so again. Any other there now came
            // while the plan read, one it read as deleted above all (RESET-6 of the search for lost work).
            let put_back: Vec<String> = staged_elsewhere
                .iter()
                .filter(|path| in_the_base.contains(*path) && !gone(path))
                .map(|path| path.to_string())
                .collect();
            for path in &put_back {
                left.insert(path.clone(), stamp_at(root, path));
            }
            for batch in command_line_batches(&literal_pathspecs(&put_back)) {
                let mut args = vec![
                    "-c",
                    "diff.autoRefreshIndex=true",
                    "diff",
                    "--name-only",
                    "-z",
                    "--no-renames",
                    "--no-ext-diff",
                    "--ignore-submodules=all",
                    base,
                    "--",
                ];
                args.extend(batch.iter().map(String::as_str));
                for path in nul_separated(&git_exec(root, &args)?) {
                    left.remove(&path);
                }
            }
            let watched = staged_elsewhere
                .iter()
                .copied()
                .filter(|path| !path.is_empty())
                .chain(index_lacks.iter().map(String::as_str))
                .chain(left.keys().map(String::as_str))
                .filter(|path| commit_has.get(*path).is_none_or(|mode| mode != "160000"))
                .map(|path| {
                    // A folder where the commit has a file is looked at by itself.
                    let a_folder = || stamp_at(root, path).filter(|(_, folder)| *folder);
                    let there = (!gone(path))
                        .then(|| left.get(path).copied().flatten().or_else(a_folder))
                        .flatten();
                    (path.to_string(), there)
                })
                .collect();
            self.watched = watched;
            self.written_to = candidates;
        }
        self.lost = lost;
        // With the bin off what stands in the way goes all the same (git takes no paths), named
        // as lost and not as put aside.
        if bin {
            self.aside = aside;
        }
        self.written_over = written_over;
        self.lost_staged = lost_staged;
        self.looked = true;
        Ok(marked_written)
    }
}

/// The files of the index under `pathspecs` marked *Skip Worktree*, by the user or by a sparse
/// checkout. One `git ls-files -t` per command line; nothing without a pathspec.
fn skip_worktree_under(root: &str, pathspecs: &[String]) -> AppResult<HashSet<String>> {
    let mut found = HashSet::new();
    for batch in command_line_batches(pathspecs) {
        let mut args = vec!["ls-files", "-z", "-t", "--"];
        args.extend(batch.iter().map(String::as_str));
        found.extend(
            nul_separated(&git_exec(root, &args)?)
                .iter()
                .filter_map(|entry| entry.strip_prefix("S "))
                .map(str::to_string),
        );
    }
    Ok(found)
}

/// Refuses a discard back to `HEAD` that would write `HEAD`'s files into another repository, or
/// replace them, over its own work: a repository (with a `.git`, sound or broken, or a bare one)
/// in a folder above one of the `paths` the restore reaches (from the top) holding files of
/// `HEAD` the index no longer has there (deleted from it, or of another type: a gitlink). The
/// case: a committed folder replaced by a clone staged as a gitlink (`git rm -r --cached d`, `git
/// add d`), where `git restore --staged --worktree --source=HEAD` writes `HEAD`'s `d/x.txt` over
/// the clone's and exits 0. Refused as the *Hard Reset* refuses it (Matteo, 2026-12-16, the 0.34
/// plan, phase 1b). Not a change staged to a file the index still tracks there (`M`): that file
/// is this repository's, and its unstaged change is discarded the same way. A `stat` or two per
/// folder above `paths` (each once), and one `git diff --cached` of the repositories found, only
/// when one is.
fn refuse_repositories_written_from_head(
    root: &str,
    paths: &[String],
    nothing_done: &str,
) -> AppResult<()> {
    let found = repositories_reached(root, paths)?;
    if found.is_empty() {
        return Ok(());
    }
    let mut args = vec![
        "--literal-pathspecs",
        "diff",
        "--cached",
        "--name-only",
        "-z",
        "--no-renames",
        "--ignore-submodules=all",
        "--diff-filter=DT",
        "HEAD",
        "--",
    ];
    args.extend(found.iter().map(String::as_str));
    let staged = nul_separated(&git_exec(root, &args)?);
    let written: Vec<&String> = found
        .iter()
        .filter(|folder| staged.iter().any(|path| path.starts_with(folder.as_str())))
        .collect();
    if written.is_empty() {
        return Ok(());
    }
    let (is, it) = if written.len() == 1 {
        ("is a Git repository", "it")
    } else {
        ("are Git repositories", "them")
    };
    Err(AppError::Refused(format!(
        "{nothing_done}: {} {is} where the last commit has files that this discard writes back: \
         git would write them into {it}, over {} own work, and CtrlGit does not do that. Move {it} out of this repository's folder, then discard \
         again.",
        quoted_names(&written),
        if written.len() == 1 { "its" } else { "their" },
    )))
}

/// The empty blob's id, in a SHA-1 and in a SHA-256 repository: what an entry of `git add -N`
/// shows in a diff of the index.
pub(super) const EMPTY_BLOBS: [&str; 2] = [
    "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391",
    "473a0f4c3be8a93681a267e3b1e9a7dcda1185436fe141f7749120a303721813",
];

/// The repositories in the folders above `paths` (from the top of `root`, strictly below it)
/// that git would reach writing or deleting those files, as folders ending in `/`: one with a
/// `.git` (sound, broken, a submodule's or a worktree's), or a bare one that is no files of
/// `HEAD` ([`committed_bare_repositories`]). A `stat` or two per folder, each folder once; a
/// folder that is not a real folder (a link, a file) ends the look for that path, as git
/// removes it first.
fn repositories_reached(root: &str, paths: &[String]) -> AppResult<Vec<String>> {
    let mut seen: HashMap<String, bool> = HashMap::new();
    let mut found = Vec::new();
    let mut bare = Vec::new();
    for path in paths {
        for (at, _) in path.match_indices('/') {
            let folder = &path[..=at];
            if let Some(passes) = seen.get(folder) {
                if *passes {
                    continue;
                }
                break;
            }
            let dir = Path::new(root).join(folder);
            if !std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir()) {
                seen.insert(folder.to_string(), false);
                break;
            }
            let repository = if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
                Some(false)
            } else if std::fs::symlink_metadata(dir.join("objects")).is_ok() {
                is_bare_to_keep(&dir).then_some(true)
            } else {
                None
            };
            seen.insert(folder.to_string(), repository.is_none());
            match repository {
                Some(true) => bare.push(folder.to_string()),
                Some(false) => found.push(folder.to_string()),
                None => continue,
            }
            break;
        }
    }
    let asked: Vec<&str> = bare.iter().map(String::as_str).collect();
    let committed = committed_bare_repositories(root, &asked)?;
    found.extend(
        bare.into_iter()
            .filter(|folder| !committed.contains(folder)),
    );
    found.sort();
    Ok(found)
}

/// A repository [`repositories_in_tracked_folders`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrackedRepository {
    /// Its folder, from the top of the repository read, ending in `/`.
    pub(crate) folder: String,
    /// Whether it is at a gitlink (an embedded repository), whose files no commit of the
    /// repository read holds: it goes whole. Else it is in a folder of tracked files, whose
    /// commits hold them, and only its `.git` is what no commit holds.
    pub(crate) at_gitlink: bool,
}

impl TrackedRepository {
    /// What the bin takes of it before `git submodule deinit` deletes it, from the same top: the
    /// folder of an embedded repository, the `.git` of one in a tracked folder (taking the
    /// tracked files too would make `deinit` without `--force` refuse, as they would be deleted).
    pub(crate) fn to_bin(&self) -> String {
        if self.at_gitlink {
            self.folder.trim_end_matches('/').to_string()
        } else {
            format!("{}.git", self.folder)
        }
    }
}

/// The repositories of the repository at `repo_root` that no status lists as repositories and
/// that are not in its untracked folders ([`kept_repositories`] finds those): a folder above a
/// file of its index with a `.git`, sound or broken (git takes the index's files for its own and
/// skips the `.git`: a clone copied halfway and added with `git add -A`, a `git init` in a tracked
/// folder), and a gitlink with no `.gitmodules` entry whose folder has a `.git` (an embedded
/// repository). `git submodule deinit` deletes them with the submodule's folder, history and all
/// (the 0.34 plan, phase 1b). The submodules `repo_root` declares are left out: their Git
/// directory is moved into the parent's first, and their work is read on its own. Sorted, the
/// outermost only. One `git ls-files --stage` and a `stat` or two per folder above the index's
/// files, each folder once.
pub(crate) fn repositories_in_tracked_folders(
    repo_root: &str,
) -> AppResult<Vec<TrackedRepository>> {
    let listed = git_exec(repo_root, &["ls-files", "--stage", "-z"])?;
    let declared: HashSet<String> = if Path::new(repo_root).join(".gitmodules").exists() {
        crate::git::parse::declared_submodules(repo_root, false)
            .unwrap_or_default()
            .into_iter()
            .map(|(path, _)| format!("{path}/"))
            .collect()
    } else {
        HashSet::new()
    };
    // Whether each folder looked at ends the look (a repository, a declared submodule, not a
    // real folder) or not.
    let mut seen: HashMap<String, bool> = HashMap::new();
    let mut found: Vec<TrackedRepository> = Vec::new();
    for entry in nul_separated(&listed) {
        let Some((meta, path)) = entry.split_once('\t') else {
            continue;
        };
        // The folders above the file, and a gitlink's own folder.
        let gitlink = meta.starts_with("160000 ");
        let own = gitlink.then(|| format!("{path}/"));
        let folders = path
            .match_indices('/')
            .map(|(at, _)| (path[..=at].to_string(), false))
            .chain(own.map(|folder| (folder, true)));
        for (folder, at_gitlink) in folders {
            if let Some(stop) = seen.get(&folder) {
                if *stop {
                    break;
                }
                continue;
            }
            let dir = Path::new(repo_root).join(&folder);
            let stop = declared.contains(&folder)
                || !std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir());
            let repository = !stop && std::fs::symlink_metadata(dir.join(".git")).is_ok();
            seen.insert(folder.clone(), stop || repository);
            if repository {
                found.push(TrackedRepository { folder, at_gitlink });
            }
            if stop || repository {
                break;
            }
        }
    }
    found.sort_by(|a, b| a.folder.cmp(&b.folder));
    found.dedup_by(|a, b| a.folder == b.folder);
    Ok(found)
}

/// Refuses a move of `HEAD` and the working tree to `target` (a checkout, `reset --keep`) that
/// would delete a repository: where `HEAD` has a gitlink and `target` has a file or a link, at
/// that path or at a folder above it, git deletes the gitlink's folder to write the file, with
/// the repository in it, its `.git` and its uncommitted work, and says only *Switched to*
/// (`git checkout`, `git switch`, `--recurse-submodules` and `reset --keep` alike, Git 2.56; a
/// submodule keeps its history in the Git directory, not its work). Refused, as the *Hard Reset*
/// refuses a repository in its way, when that folder holds a repository at any depth (a `.git`,
/// sound or broken, a submodule's, or a bare one; Matteo, 2026-12-16, the 0.34 plan, phase 1b).
/// The caller's message says what failed ("Checkout failed: "), so the refusal starts with the
/// repository. Where `target` has a folder or nothing at that path git leaves the repository,
/// and nothing is refused. `branch_first`: `target` is the name of `git checkout <name>`, which
/// takes the branch of that name before a tag of it (`rev-parse` takes the tag): read as
/// `refs/heads/<name>` when there is one (looked up in process). One `git diff-tree` of `HEAD`
/// against `target`, and a walk of each such folder only; nothing is refused when either can't be read (an unborn `HEAD`, a name git does
/// not know): git then says what it says.
///
/// With `submodule.recurse` on git moves the submodules too, and does the same inside them:
/// looked at with [`super::submodule::refuse_what_a_recursive_move_deletes`].
pub(crate) fn refuse_repositories_a_move_deletes(
    root: &str,
    target: &str,
    branch_first: bool,
) -> AppResult<()> {
    let target = moves_to(root, target, branch_first);
    refuse_repositories_deleted(root, "HEAD", &target.0, &target.1)?;
    super::submodule::refuse_what_a_recursive_move_deletes(root, &target.0).map(drop)
}

/// [`refuse_repositories_a_move_deletes`] for a fast-forward to `target` (`git merge --ff-only`),
/// which deletes them alike and never goes into the submodules. `shown`: what the message calls
/// `target`.
pub(crate) fn refuse_repositories_a_fast_forward_deletes(
    root: &str,
    target: &str,
    shown: &str,
) -> AppResult<()> {
    refuse_repositories_deleted(root, "HEAD", target, &format!("'{shown}'"))
}

/// Refuses when a move of the working tree at `root` from the commit `from` to the commit `to`,
/// called `whose` in the message, would delete repositories ([`repositories_a_move_deletes`]).
pub(crate) fn refuse_repositories_deleted(
    root: &str,
    from: &str,
    to: &str,
    whose: &str,
) -> AppResult<()> {
    match repositories_a_move_deletes(root, from, to) {
        Some(found) if !found.is_empty() => {
            Err(AppError::Refused(deleted_for_a_file(root, &found, whose)))
        }
        _ => Ok(()),
    }
}

/// What `git checkout` takes `target` for, and how a message calls it ([`refuse_repositories_a_move_deletes`]).
pub(super) fn moves_to(root: &str, target: &str, branch_first: bool) -> (String, String) {
    let full_id = is_full_id(target);
    // A commit named by its id (Undo's) is said as the graph shows it.
    let shown = if full_id { &target[..7] } else { target };
    let shown = shown.strip_prefix("refs/remotes/").unwrap_or(shown);
    let shown = format!("'{shown}'");
    let branch = format!("refs/heads/{target}");
    if branch_first
        && !full_id
        && !target.starts_with("refs/")
        && super::branch::reference_exists(root, &branch)
    {
        return (branch, shown);
    }
    (target.to_string(), shown)
}

/// Whether `name` is the full id of an object.
pub(crate) fn is_full_id(name: &str) -> bool {
    matches!(name.len(), 40 | 64) && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The folders (from the top, ending in `/`, sorted) that git deletes, with what is in them, when it
/// moves the working tree at `root` from the commit `from` to the commit `to`: where `from` has a
/// gitlink and `to` a file or a link, at that path or at a folder above it, and the folder holds a
/// repository, or files (those of a submodule not checked out, which no list shows: CINQUEB-2);
/// where `from` has a folder of files and `to` a file, one that is a repository of its own. `None`
/// when a commit cannot be read. One `git diff-tree`, and a walk of each such folder only.
pub(crate) fn repositories_a_move_deletes(root: &str, from: &str, to: &str) -> Option<Vec<String>> {
    let out = git_exec(
        root,
        &[
            "diff-tree",
            "-r",
            "-z",
            "--no-renames",
            "--no-abbrev",
            "--diff-filter=ADT",
            from,
            to,
            "--",
        ],
    )
    .ok()?;
    // `:<from's mode> <to's mode> <ids> <status>`, then the path.
    let mut gitlinks_gone: Vec<String> = Vec::new();
    let mut files_gone: Vec<&str> = Vec::new();
    let mut files_written: HashSet<String> = HashSet::new();
    let mut fields = out.split('\0');
    while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
        let mut parts = meta.trim_start_matches(':').split(' ');
        let (Some(ours), Some(theirs)) = (parts.next(), parts.next()) else {
            continue;
        };
        if ours == "160000" && theirs != "160000" {
            gitlinks_gone.push(path.to_string());
        } else if theirs == "000000" {
            files_gone.push(path);
        }
        if matches!(theirs, "100644" | "100755" | "120000") {
            files_written.insert(path.to_string());
        }
    }
    let written_over = |path: &str| {
        files_written.contains(path)
            || path
                .match_indices('/')
                .any(|(at, _)| files_written.contains(&path[..at]))
    };
    let mut found: Vec<String> = gitlinks_gone
        .into_iter()
        .filter(|gitlink| written_over(gitlink))
        .filter(|gitlink| holds_something_in(root, gitlink))
        .map(|gitlink| format!("{gitlink}/"))
        .collect();
    // A folder of tracked files where `to` has a file: git deletes them, and a repository made in it
    // since (`git init`), which no list shows (CINQUEB-3 of the search for lost work). A look only at
    // the folders that go this way.
    let folders: BTreeSet<&str> = files_gone
        .iter()
        .flat_map(|file| file.match_indices('/').map(|(at, _)| &file[..at]))
        .filter(|folder| files_written.contains(*folder))
        .collect();
    found.extend(
        folders
            .into_iter()
            .filter(|folder| holds_a_repository_in(root, folder))
            .map(|folder| format!("{folder}/")),
    );
    found.sort();
    found.dedup();
    Some(found)
}

/// Whether the folder at `path` (from the top of `root`), not a link, holds a repository.
pub(crate) fn holds_a_repository_in(root: &str, path: &str) -> bool {
    folder_read_as(root, path).is_some_and(|dir| holds_a_repository_at(&dir))
}

/// Whether the folder at `path`, where the index or a commit has a submodule, holds a repository or
/// any file: git deletes it whole to write a file there.
pub(crate) fn holds_something_in(root: &str, path: &str) -> bool {
    folder_read_as(root, path)
        .is_some_and(|dir| holds_anything_but_folders(&dir) || holds_a_repository_at(&dir))
}

/// The folder at `path`, not a link; one whose name is not UTF-8 by what its name reads as
/// (CINQUEB-6: it was found nowhere, and git deleted it).
fn folder_read_as(root: &str, path: &str) -> Option<PathBuf> {
    let dir = Path::new(root).join(path);
    if std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir()) {
        return Some(dir);
    }
    match DiskReadAs::new(root).at(path) {
        Some(ReadAs::Folder(dir)) => Some(dir),
        _ => None,
    }
}

/// The refusal of a move that would delete the folders `found` of the repository at `root`
/// ([`repositories_a_move_deletes`]) for a file `whose` commit has there: the repositories among
/// them, then the folders of submodules not checked out that hold files.
pub(crate) fn deleted_for_a_file(root: &str, found: &[String], whose: &str) -> String {
    let (repositories, files): (Vec<String>, Vec<String>) = found
        .iter()
        .cloned()
        .partition(|folder| holds_a_repository_in(root, folder.trim_end_matches('/')));
    let mut sentences = Vec::new();
    if !repositories.is_empty() {
        sentences.push(repositories_deleted(&repositories, whose, None));
    }
    if !files.is_empty() {
        let mut named: Vec<String> = files
            .iter()
            .flat_map(|folder| files_in_folder(root, folder))
            .collect();
        named.sort();
        let (is, folder, its) = if files.len() == 1 {
            ("is the folder of a submodule that is", "it", "it holds")
        } else {
            (
                "are the folders of submodules that are",
                "them",
                "they hold",
            )
        };
        sentences.push(format!(
            "{} {is} not checked out, and {whose} has a file there: git would delete {folder} with \
             the files of yours {its} ({}), which no list shows. Move them elsewhere first, then \
             try again.",
            quoted_names(&files.iter().collect::<Vec<_>>()),
            quoted_names(&named.iter().collect::<Vec<_>>())
        ));
    }
    sentences.join(" ")
}

/// The refusal of a move that would delete the repositories `found`, for a file `whose` commit
/// has there; `inside`: the submodule they are in.
pub(crate) fn repositories_deleted(found: &[String], whose: &str, inside: Option<&str>) -> String {
    let names: Vec<&String> = found.iter().collect();
    let there = inside.map_or(String::new(), |submodule| {
        format!("open '{submodule}' for that; ")
    });
    let (is, it, its, deinitialize) = if names.len() == 1 {
        (
            "is a Git repository",
            "it",
            "its",
            "Deinitialize it first if it is a submodule",
        )
    } else {
        (
            "are Git repositories",
            "them",
            "their",
            "Deinitialize the submodules among them first",
        )
    };
    format!(
        "{} {is} where {whose} has a file: git would delete {it} with {its} uncommitted work \
         (and the history a .git folder holds), and CtrlGit does not delete repositories. \
         {deinitialize} ({there}the history of a submodule stays), or move {it} out of this \
         repository's folder, then try again.",
        quoted_names(&names)
    )
}

// ---------------------------------------------------------------------------------------------
// Submodules: `deinit` and the bin of a deleted submodule's clone.
// ---------------------------------------------------------------------------------------------

/// `git submodule deinit [-f] -- <pathspec>` in `root`, the one place it runs (code review
/// 2026-11-26, merge of wave 1, U5). git deletes the submodule's working tree with all it holds
/// (`remove_dir_recursively`, nested repositories too): with `force` its changed, untracked,
/// ignored and *Assume Unchanged* files; without, it refuses when `git rm -n` would (changed and
/// untracked files), and still deletes the ignored files and those marked *Assume Unchanged*,
/// which no status lists. Its history stays in the parent's Git directory (a `.git` folder is
/// moved there first). What goes is said before: [`deleted_unlisted`] for what a status does not
/// show.
///
/// A submodule nested in it whose `.git` is a folder (added from a repository already there)
/// holds its history in its working tree, and `deinit -f` deletes it with the rest (git moves
/// only the submodule's own `.git` folder): `git submodule absorbgitdirs` first moves every one
/// of them into the Git directory, where git keeps a clone (counter-review of phase 5b). Only
/// for a submodule checked out; a failure stops before anything is deleted.
pub(crate) fn deinit_submodule(root: &str, path: &str, force: bool) -> AppResult<()> {
    let pathspec = format!(":(literal){path}");
    absorb_git_dirs(root, path)?;
    let mut args = vec!["submodule", "deinit"];
    if force {
        args.push("-f");
    }
    args.extend(["--", &pathspec]);
    git_exec(root, &args).map(|_| ())
}

/// `git submodule absorbgitdirs -- :(literal)<path>` for the submodule checked out at `path`:
/// a `.git` folder in it, or in a submodule nested in it, goes to the Git directory, where
/// `deinit` keeps it; nothing for one not checked out. Run before anything of it goes to the
/// bin: git refuses some (a gitlink in it that `.gitmodules` does not name), and nothing must be
/// binned for a `deinit` that does not run (counter-review of code review 2026-12-01b, M2).
pub(crate) fn absorb_git_dirs(root: &str, path: &str) -> AppResult<()> {
    if Path::new(root).join(path).join(".git").exists() {
        let pathspec = format!(":(literal){path}");
        git_exec(root, &["submodule", "absorbgitdirs", "--", &pathspec])?;
    }
    Ok(())
}

/// What `git submodule deinit -f` of the submodule checked out at `root` deletes that no `git
/// status` there lists: its ignored files and folders (`git ls-files --others --ignored
/// --exclude-standard --directory`, a folder named once), and its files marked *Assume
/// Unchanged* or *Skip Worktree* whose content is not the one the index records
/// ([`marked_with_changes_on_disk`]; one already deleted from the disk loses nothing more). For the confirmation of *Delete
/// Submodule…* (U5). Two git commands, one more for the *Assume Unchanged* files when there are
/// some; read on a thread, when the dialog opens. Last, the folders git could not look into, which it only
/// warns of.
pub(crate) fn deleted_unlisted(root: &str) -> AppResult<(Vec<String>, Vec<String>, Vec<String>)> {
    let (ignored, said) = crate::git::exec::git_exec_with_stderr(
        root,
        &[
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
        ],
    )?;
    let unread = (said.lines())
        .filter_map(|line| {
            line.split_once("could not open directory '")?
                .1
                .rsplit_once("': ")
        })
        .map(|(folder, _)| format!("{}/", folder.trim_end_matches('/')))
        .collect();
    // *Skip Worktree* ones too (counter-review of code review 2026-12-01b, M2).
    let assumed = marked_with_changes_on_disk(root)?;
    Ok((nul_separated(&ignored), assumed, unread))
}

/// The clone of a deleted submodule (`folder`, in the parent's Git directory) moved to the bin
/// whole, the one place outside a discard that the bin is handed something (U5). The caller has
/// checked that `folder` is that submodule's clone and holds no other one
/// ([`super::submodule::submodule_clone_to_delete`]).
pub(crate) fn bin_submodule_clone(folder: &Path) -> Result<(), String> {
    crate::trash::move_to_trash(&[folder.to_path_buf()])
}

/// `git submodule update --checkout -- <pathspecs>` in `root` (`:(literal)` ones): the
/// submodules a discard puts back at the commit the index records, the one place it runs (U5).
/// git's checkout there refuses to overwrite an untracked file or a file marked *Assume
/// Unchanged* with changes (`would be overwritten`); the callers check first that it costs none
/// of the submodule's work (`why_a_submodule_stays`, `untracked_in_the_way`). The files git could
/// not update are said ([`super::partial::submodule_update_step`]).
pub(crate) fn put_submodules_back(root: &str, pathspecs: &[String]) -> AppResult<String> {
    // `submodule.recurse=false`: with it on (a user's global setting) the checkout inside would
    // move the submodules nested in it too and write over their ignored files, which no question
    // named (code review 2026-12-01, phase 2; the counter-review of 02/12/2026). A nested one at
    // another commit is left and named (`nested_moved`). The `-c` reaches the checkout git runs
    // in the submodule.
    let mut args = vec![
        "-c",
        "submodule.recurse=false",
        "submodule",
        "update",
        "--checkout",
        "--",
    ];
    args.extend(pathspecs.iter().map(String::as_str));
    super::partial::submodule_update_step(root, &args, None)
}

/// What a `git submodule update` of [`update_submodules`] does.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SubmoduleUpdate<'a> {
    /// The submodules (paths from the top, made `:(literal)` here), or every one.
    pub(crate) paths: Option<&'a [String]>,
    /// `--init`: a submodule not initialized yet is cloned and checked out too.
    pub(crate) init: bool,
    /// `--remote`: to the tip of the branch each one tracks, not the commit recorded.
    pub(crate) remote: bool,
    /// `--recursive`: the submodules inside them too.
    pub(crate) recursive: bool,
    /// `--rebase`: the branch checked out in each one is rebased onto the commit recorded.
    pub(crate) rebase: bool,
    /// `--checkout`: checked out at it, whatever `submodule.<name>.update` says.
    pub(crate) checkout: bool,
    /// Added to the message when git could not update some files ([`submodule_update_step`]).
    ///
    /// [`submodule_update_step`]: super::partial::submodule_update_step
    pub(crate) after: Option<&'a str>,
}

/// `git submodule update [--init] [--remote] [--recursive] [-- <paths>]` in `root`, the one place
/// it runs but [`put_submodules_back`] (the restructuring's residues, phase 3): *Update
/// Submodules*, the update after a checkout, the one from the remote, the submodule side of a
/// conflict. git checks each submodule out at its commit with `checkout -f` when it was not
/// checked out (writing over any file of the user's in its folder, with no word): refused before
/// git runs when such a folder holds anything
/// ([`super::submodule::before_an_update`], code review 2026-12-01b, C2), and when a submodule moves
/// to a commit with a file where it has a repository, which git would delete, at any depth (review
/// of the 0.34, I5). In a submodule checked out, git's checkout refuses to write over changed or untracked files
/// (`would be overwritten`) and says the files it could not update
/// ([`super::partial::submodule_update_step`]); like any checkout it writes over an ignored file
/// where the commit has one, as git does (the plan's question 7).
///
/// With a nested repository that runs commands of its own ([`crate::trust_nested`]), one level at a
/// time: the commit a submodule moves to may have it as a submodule. So too when a commit is not
/// here yet: what it does inside is looked at once it is.
///
/// Returns what it left on no branch of the commits made in them, to say: a submodule is checked out with
/// no branch, where a commit is easily made, and `git submodule update` leaves it without a word
/// ([`super::left_behind::HeadsAt`]).
pub(crate) fn update_submodules(root: &str, how: SubmoduleUpdate<'_>) -> AppResult<Option<String>> {
    let free = crate::trust_nested::is_free(Path::new(root));
    let seen = super::submodule::before_an_update(root, how, None, free)?;
    let before = super::left_behind::HeadsAt::read(root, how.paths, how.recursive);
    super::left_behind::updated(run_submodule_update(root, how, seen), &before)
}

/// The update `git pull` does with `submodule.recurse` on: `git submodule update --recursive`,
/// with `--rebase` when the pull rebased, else `--checkout`.
pub(crate) fn update_submodules_pulled(root: &str, rebase: bool) -> AppResult<Option<String>> {
    update_submodules(
        root,
        SubmoduleUpdate {
            recursive: true,
            rebase,
            checkout: !rebase,
            ..Default::default()
        },
    )
}

/// The commit `object_id` kept for the submodule in conflict at `path` (its side or its base):
/// refused first when checking it out would write over files of the user's in its folder
/// (code review 2026-12-01b, C2), then recorded in the index (`git update-index --cacheinfo`)
/// and checked out ([`update_submodules`]). Nothing of the user's is binned: git's checkout in
/// a submodule checked out refuses to write over its changed and untracked files, and says them.
pub(crate) fn keep_a_conflict_commit(root: &str, path: &str, object_id: &str) -> AppResult<()> {
    let paths = [path.to_string()];
    let how = SubmoduleUpdate {
        paths: Some(&paths),
        ..Default::default()
    };
    let free = crate::trust_nested::is_free(Path::new(root));
    let seen = super::submodule::before_an_update(root, how, Some(object_id), free)?;
    git_exec(
        root,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            "160000",
            object_id,
            path,
        ],
    )?;
    let resolved = format!("The conflict of '{path}' is resolved with that commit.");
    run_submodule_update(
        root,
        SubmoduleUpdate {
            after: Some(&resolved),
            ..how
        },
        seen,
    )
    .map_err(|error| match error {
        AppError::PartlyDone(message) => AppError::PartlyDone(message),
        // git refused the checkout (changes inside it the commit would overwrite): they stay,
        // and the commit is recorded all the same.
        error => AppError::PartlyDone(format!(
            "The conflict of '{path}' is resolved with that commit, but git did not check it out \
             in the submodule, which stays where it was with its work: {}",
            git_message(&error).trim()
        )),
    })?;
    Ok(())
}

/// The command of [`update_submodules`], its check done, which saw what `seen` says.
fn run_submodule_update(
    root: &str,
    how: SubmoduleUpdate<'_>,
    seen: super::submodule::Seen,
) -> AppResult<String> {
    if seen == super::submodule::Seen::All && !crate::trust_nested::has_nested(Path::new(root)) {
        return submodule_update_command(root, how);
    }
    let free = crate::trust_nested::is_free(Path::new(root));
    update_submodules_level(root, "", how, 0, free)
}

/// [`run_submodule_update`] a level at a time: the submodules of `root` (whose paths start with
/// `prefix` from the top one), then those inside each one updated, looked at now that it is;
/// `free`: the user trusts the top one.
fn update_submodules_level(
    root: &str,
    prefix: &str,
    how: SubmoduleUpdate<'_>,
    depth: usize,
    free: bool,
) -> AppResult<String> {
    if depth > 0 {
        let here = SubmoduleUpdate {
            recursive: false,
            ..how
        };
        super::submodule::before_an_update(root, here, None, free).map_err(|error| match error {
            AppError::Refused(message) => {
                let submodule = prefix.trim_end_matches('/');
                AppError::PartlyDone(format!(
                    "Submodule '{submodule}' was updated, not those in it. In '{submodule}': {message}"
                ))
            }
            error => error,
        })?;
    }
    crate::trust_nested::before_commits(Path::new(root), &[], "The submodules were not updated")?;
    let updated = submodule_update_command(
        root,
        SubmoduleUpdate {
            recursive: false,
            ..how
        },
    );
    if !how.recursive || depth >= crate::git::parse::NESTED_SUBMODULE_DEPTH {
        return updated;
    }
    let recorded = super::submodule::index_gitlinks_with_ids(root);
    let paths: Vec<String> = match how.paths {
        Some(paths) => paths.to_vec(),
        None => recorded.iter().map(|(path, _)| path.clone()).collect(),
    };
    // Git does not go on into one it could not update: with an error, into those known to be
    // where they should.
    let failed = updated.is_err();
    let stayed = |path: &str, sub: &str| {
        failed
            && (how.remote
                || crate::git::gitdir::detect_operation(Path::new(sub)).is_some()
                || !recorded.iter().any(|(p, id)| {
                    p == path && super::submodule::head_of(sub).as_ref() == Some(id)
                }))
    };
    let taken = super::submodule::taken_by_git(root, how.init);
    let strategies = super::submodule::Strategies::read(root, how);
    // As git, one that fails does not stop the others: the first error is said at the end.
    let mut result = updated;
    for path in paths {
        let sub = Path::new(root).join(&path);
        if !crate::git::parse::is_path_inside(&path)
            || !sub.join(".git").exists()
            || !taken(&path)
            || strategies.of(&path) == super::submodule::Strategy::None
            || super::submodule::index_gitlinks_with_ids(&sub.to_string_lossy()).is_empty()
            || stayed(&path, &sub.to_string_lossy())
        {
            continue;
        }
        let inside = update_submodules_level(
            &sub.to_string_lossy(),
            &format!("{prefix}{path}/"),
            SubmoduleUpdate {
                paths: None,
                remote: how.remote,
                ..how
            },
            depth + 1,
            free,
        );
        result = match (result, inside) {
            (Ok(said), Ok(more)) => Ok(said + &more),
            (Ok(_), Err(error)) => Err(error),
            (Err(error), _) => Err(error),
        };
    }
    result
}

/// `git submodule update` as `how` says.
fn submodule_update_command(root: &str, how: SubmoduleUpdate<'_>) -> AppResult<String> {
    let literal = how.paths.map(literal_pathspecs).unwrap_or_default();
    let mut args = vec!["submodule", "update"];
    if how.init {
        args.push("--init");
    }
    if how.remote {
        args.push("--remote");
    }
    if how.recursive {
        args.push("--recursive");
    }
    if how.rebase {
        args.push("--rebase");
    }
    if how.checkout {
        args.push("--checkout");
    }
    if how.paths.is_some() {
        args.push("--");
        args.extend(literal.iter().map(String::as_str));
    }
    super::partial::submodule_update_step(root, &args, how.after)
}

/// `git rm -f -q -- :(literal)<path>` of the submodule at `path` that *Delete Submodule* takes out
/// of the index and of its folder, the one place it runs: its work is in the bin first when the
/// bin is on, as its confirmation says (`deinit -f` emptied a submodule checked out; one never
/// checked out had its files binned, `bin_not_checked_out`).
pub(crate) fn remove_submodule_entry(root: &str, path: &str) -> AppResult<()> {
    let pathspec = format!(":(literal){path}");
    git_exec(root, &["rm", "-f", "-q", "--", &pathspec]).map(|_| ())
}

/// The side of the conflict of the submodule at `path` that deletes it. `git rm` without `-f`
/// checks the submodule's work only when the current side (stage 2) is the submodule: when the
/// current side is the one that deleted it (a rebase onto a branch that removed it, say), git
/// deletes the folder with all it holds. So the folder is read first: a Git repository in it (a
/// `.git` folder, not absorbed) refuses the side, bin or not (CtrlGit never deletes one); files
/// there without a checkout of the submodule refuse it; a checkout with changes, untracked or
/// ignored files (`git status --porcelain --untracked-files=all --ignored`, in the submodule),
/// or a file marked *Assume Unchanged* or *Skip Worktree* with local changes, which no status
/// lists ([`marked_with_changes_on_disk`]), refuses it. Then `git rm`, which takes the folder out with nothing of the user's in it (the
/// submodule's history stays in `.git/modules`); a refusal of git's of its own ("has local
/// modifications") is said the same way. Nothing goes to the bin. Reads: a `stat` of `.git`, a
/// walk of the folder; one `git status` when it holds a checkout, and when that is clean the
/// marks (`git ls-files -v`, and `hash-object` of the files marked); then one `git rm`.
pub(crate) fn remove_a_conflict_submodule(root: &str, path: &str) -> AppResult<()> {
    let folder = Path::new(root).join(path);
    let dot_git = std::fs::symlink_metadata(folder.join(".git")).ok();
    if dot_git.as_ref().is_some_and(|meta| meta.is_dir()) {
        return Err(AppError::Refused(format!(
            "{NOTHING_CHANGED}: the submodule '{path}' has its Git repository in its folder \
             ('{path}/.git'), which deleting the submodule would delete with its history; \
             CtrlGit does not delete repositories. Move the folder out of the way, or keep the \
             side that has it, then try again."
        )));
    }
    let holds_work = |folder: &Path| -> bool {
        if !holds_anything_but_folders(folder) {
            return false;
        }
        // Files and no checkout of the submodule: all of them would go.
        if !dot_git.as_ref().is_some_and(|meta| meta.is_file()) {
            return true;
        }
        let Some(inside) = folder.to_str() else {
            return true;
        };
        git_exec(
            inside,
            &[
                "status",
                "--porcelain",
                "--untracked-files=all",
                "--ignored",
                "--ignore-submodules=none",
            ],
        )
        .map_or(true, |listed| !listed.trim().is_empty())
            // A file marked Assume Unchanged or Skip Worktree with local changes, which no
            // status lists and `git rm` deletes with the folder, as *Delete Submodule* reads it
            // (the release review of 2026-12-07, minor 2): only when the status is clean.
            || marked_with_changes_on_disk(inside).map_or(true, |marked| !marked.is_empty())
    };
    let refused = || {
        AppError::Refused(format!(
            "{NOTHING_CHANGED}: the submodule '{path}' holds changes, untracked or ignored files, \
             which deleting it would lose. Commit, stash or move them in the submodule, or keep \
             the side that has it, then try again."
        ))
    };
    // The submodules nested in it go with it, and its own status shows nothing of what they ignore or
    // mark (SOTTOMODULI2-4 of the search for lost work): read at every level, as *Delete Submodule*.
    if holds_work(&folder)
        || (dot_git.is_some()
            && super::submodule::work_deinit_deletes(root, path, true)?
                .is_some_and(|work| !work.is_empty()))
    {
        return Err(refused());
    }
    let pathspec = format!(":(literal){path}");
    git_exec(root, &["rm", "-q", "--", &pathspec])
        .map(|_| ())
        .map_err(|error| {
            if git_message(&error).contains("local modifications") {
                refused()
            } else {
                error
            }
        })
}

// ---------------------------------------------------------------------------------------------
// Conflicts: keeping a side or the base, and starting over (the restructuring's residues, phase
// 3).
// ---------------------------------------------------------------------------------------------

/// What a refusal of a side, the base or the delete side of a conflict starts with.
const NOTHING_CHANGED: &str = "Nothing was changed";

/// What a refusal of *Restart Conflict Resolution* starts with.
const NOTHING_RESTARTED: &str = "Nothing was restarted";

/// The versions of a file in the index, each `(mode, object id, stage)`, as `git ls-files
/// --stage` (or `--resolve-undo`) lists them.
pub(crate) type StageRecords = Vec<(String, String, u8)>;

/// Keeps one version of the file in conflict `path` (from the top) in the repository at `root`:
/// the one of stage `stage` (2 ours, `git checkout --ours`; 3 theirs, `--theirs`; 1 the base,
/// `git checkout-index --stage=1 --force`, which applies the filters and the mode as a checkout
/// does), then `git add`; or, when that stage has no file (`chosen` is `None`: that side deleted
/// it), `git rm -f`. Not a submodule's: its side is taken by its caller. git writes over (or
/// deletes) the file as it is, a resolution half done by hand too: when it differs from the
/// version kept (compared by content, as git stores it, never by its conflict markers, which
/// labels, `merge.conflictStyle`, rerere, `-X` and the filters make unreliable) it goes to the
/// bin first, with the bin on, and is lost as with git otherwise. What git deletes to write the
/// file goes there too: a folder at its place with all it holds, a file or a link where a folder
/// of its path goes ([`in_the_way`]); a repository there refuses it, bin or not (CtrlGit never
/// deletes one), and so does anything else there with the bin off: no question named it; a link
/// where a folder of its path is refuses it too (git would write, or delete, through it). Returns
/// what the bin took, as named (a folder ends in `/`).
///
/// Reads: a `stat` of the file and of each folder above it; with the bin on, one `git
/// hash-object` of the file when it is there (a link's target hashed apart), and one more
/// without the filters when it differs.
pub(crate) fn keep_a_conflict_version(
    root: &str,
    path: &str,
    stage: u8,
    chosen: Option<&(String, String)>,
) -> AppResult<Vec<String>> {
    let mut guard = Guard::new(root);
    let versions: Vec<(String, String)> = chosen.cloned().into_iter().collect();
    guard.plan_conflict_files(
        &[(path.to_string(), versions)],
        chosen.is_some(),
        NOTHING_CHANGED,
    )?;
    let literal_path = format!(":(literal){path}");
    let already_the_side = chosen.is_some_and(|(mode, _)| guard.holds_the_version(path, mode));
    let mode = super::conflict::mode_to_stage(root, path, chosen);
    let result = (|| {
        guard.bin_planned(NOTHING_CHANGED)?;
        match (chosen, stage) {
            (None, _) => {
                git_exec(root, &["rm", "-f", "--", &literal_path])?;
                return Ok(());
            }
            (Some(_), _) if already_the_side => String::new(),
            (Some(_), 2) => git_exec(root, &["checkout", "--ours", "--", &literal_path])?,
            (Some(_), 3) => git_exec(root, &["checkout", "--theirs", "--", &literal_path])?,
            (Some(_), stage) => {
                let stage = format!("--stage={stage}");
                git_exec(root, &["checkout-index", &stage, "--force", "--", path])?
            }
        };
        git_exec(root, &["add", "--", &literal_path])?;
        super::conflict::stage_modes(root, &mode)?;
        Ok(())
    })();
    guard.finish(result)?;
    Ok(guard.binned_as_named())
}

/// The mode git would stage for the regular file `meta` describes: executable or not on Unix;
/// elsewhere git cannot tell (`core.fileMode` off), and a side kept as executable is written by
/// git, never taken as already there.
fn regular_file_mode(meta: &std::fs::Metadata) -> &'static str {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 != 0 {
            return "100755";
        }
    }
    #[cfg(not(unix))]
    let _ = meta;
    "100644"
}

/// Puts the conflicts of `targets` (paths from the top) back as git first left them: `git
/// checkout --conflict=merge` writes each file again with its conflict markers, after the
/// versions are put back in the index from `resolve_undo` (`git ls-files --resolve-undo`) for a
/// file already marked resolved; a file a side deleted (no three versions to merge) gets the
/// side that has it, with `git checkout-index --stage=N --force`, as git's merge leaves it. The
/// file as it is now is lost then: it goes to the bin first, with the bin on, unless it holds one
/// of the versions of the conflict (`unmerged`, `resolve_undo`), which *Use Ours*, *Use Theirs*
/// and *Use Base* give back; what stands where git writes a file is binned or refuses it, as for
/// a side ([`keep_a_conflict_version`]). A submodule's conflict is left as git leaves it. Returns
/// what the bin took, as named (a folder ends in `/`). git failing after a file is back is an
/// [`AppError::PartlyDone`] that names the files back.
///
/// Reads: a `stat` per file and per folder above it; with the bin on, one `git hash-object
/// --stdin-paths` for the files on disk (one more without the filters for those that differ,
/// one per link).
pub(crate) fn restart_conflicts(
    root: &str,
    targets: &[String],
    unmerged: &std::collections::BTreeMap<String, StageRecords>,
    resolve_undo: &std::collections::BTreeMap<String, StageRecords>,
) -> AppResult<Vec<String>> {
    let files = restart_files(targets, unmerged, resolve_undo);
    let mut guard = Guard::new(root);
    guard.plan_conflict_files(&files, true, NOTHING_RESTARTED)?;
    let result = (|| {
        guard.bin_planned(NOTHING_RESTARTED)?;
        put_conflicts_back(root, targets, unmerged, resolve_undo)
    })();
    guard.finish(result)?;
    Ok(guard.binned_as_named())
}

/// What [`restart_conflicts`] would do, read now and changing nothing ([`Guard::preview`]): what
/// the bin would take, for its question (`ops::restart_conflicts_bin`).
pub(crate) fn restart_conflicts_preview(
    root: &str,
    targets: &[String],
    unmerged: &std::collections::BTreeMap<String, StageRecords>,
    resolve_undo: &std::collections::BTreeMap<String, StageRecords>,
) -> AppResult<WorkingTreePreview> {
    let files = restart_files(targets, unmerged, resolve_undo);
    let mut guard = Guard::new(root);
    guard.plan_conflict_files(&files, true, NOTHING_RESTARTED)?;
    Ok(guard.preview())
}

/// The files of `targets` with the versions of their conflict, as [`Guard::plan_conflict_files`]
/// takes them: a submodule's conflict is left out (no file of the user's is written over).
fn restart_files(
    targets: &[String],
    unmerged: &std::collections::BTreeMap<String, StageRecords>,
    resolve_undo: &std::collections::BTreeMap<String, StageRecords>,
) -> Vec<(String, Vec<(String, String)>)> {
    let versions_of = |path: &String| -> Vec<(String, String)> {
        unmerged
            .get(path)
            .into_iter()
            .chain(resolve_undo.get(path))
            .flatten()
            .map(|(mode, id, _)| (mode.clone(), id.clone()))
            .collect()
    };
    targets
        .iter()
        .map(|path| (path.clone(), versions_of(path)))
        .filter(|(_, versions)| !versions.iter().any(|(mode, _)| mode == "160000"))
        .collect()
}

/// The commands of [`restart_conflicts`], in as few as fit: the files with both sides (and no
/// submodule) in batches of `git checkout --conflict=merge`, which refuses a whole batch for one
/// file without them; the others, and a batch git still refuses, file by file, a file it refuses
/// alone put back as git's merge left it. git failing once a file is back is an
/// [`AppError::PartlyDone`] naming those back.
fn put_conflicts_back(
    root: &str,
    targets: &[String],
    unmerged: &std::collections::BTreeMap<String, StageRecords>,
    resolve_undo: &std::collections::BTreeMap<String, StageRecords>,
) -> AppResult<()> {
    let stages_of = |path: &String| {
        unmerged
            .get(path)
            .into_iter()
            .chain(resolve_undo.get(path))
            .flatten()
    };
    let (merged, alone): (Vec<String>, Vec<String>) = targets.iter().cloned().partition(|path| {
        let has = |wanted: u8| stages_of(path).any(|(_, _, stage)| *stage == wanted);
        has(2) && has(3) && !stages_of(path).any(|(mode, _, _)| mode == "160000")
    });
    let mut back: Vec<&String> = Vec::new();
    // A file without both sides goes straight to its own way: `checkout --conflict=merge` only
    // fails on it ("does not have all necessary versions"), an error in the Git Console at each
    // restart of a modify/delete (the release review of 2026-12-07, minor 18).
    // A submodule with both sides is tried as before.
    let both_sides = |path: &String| {
        let has = |wanted: u8| stages_of(path).any(|(_, _, stage)| *stage == wanted);
        has(2) && has(3)
    };
    let mut one_by_one: Vec<(&String, bool)> =
        alone.iter().map(|path| (path, both_sides(path))).collect();
    for batch in command_line_batches(&merged) {
        let batch_paths: Vec<String> = batch.iter().map(|p| format!(":(literal){p}")).collect();
        if git_exec_paths(root, &["checkout", "--conflict=merge"], &batch_paths).is_ok() {
            back.extend(batch);
        } else {
            one_by_one.extend(batch.iter().map(|path| (path, true)));
        }
    }
    for (path, merges) in one_by_one {
        put_one_conflict_back(root, path, merges, unmerged, resolve_undo).map_err(|error| {
            if back.is_empty() {
                return error;
            }
            AppError::PartlyDone(format!(
                "The conflicts of {} are back, then git failed on '{path}': {}",
                quoted_names(&back),
                git_message(&error).trim()
            ))
        })?;
        back.push(path);
    }
    Ok(())
}

/// One file of [`put_conflicts_back`]: with `merges` (both sides there), `git checkout
/// --conflict=merge`; when that fails, or for a file a side deleted (or a submodule), its
/// versions put back in the index from `resolve_undo` and the side that has it written, as git's
/// merge leaves it.
fn put_one_conflict_back(
    root: &str,
    path: &String,
    merges: bool,
    unmerged: &std::collections::BTreeMap<String, StageRecords>,
    resolve_undo: &std::collections::BTreeMap<String, StageRecords>,
) -> AppResult<()> {
    let literal_path = format!(":(literal){path}");
    if merges
        && git_exec_paths(
            root,
            &["checkout", "--conflict=merge"],
            std::slice::from_ref(&literal_path),
        )
        .is_ok()
    {
        return Ok(());
    }
    // Modify/delete or add/add conflict where a stage is missing: restore stages from
    // resolve-undo if the file was already staged/removed, then restore the working file.
    if let Some(entries) = resolve_undo.get(path) {
        let mut info = format!("0 0000000000000000000000000000000000000000\t{path}\n");
        for (mode, hash, stage) in entries {
            info.push_str(&format!("{mode} {hash} {stage}\t{path}\n"));
        }
        git_exec_stdin(root, &["update-index", "--index-info"], &info)?;
    }
    let stages = resolve_undo.get(path).or_else(|| unmerged.get(path));
    if let Some(entries) = stages {
        let has_stage = |s: u8| entries.iter().any(|(_, _, stage)| *stage == s);
        // The side that has the file, as git's merge leaves it ("Version HEAD of 'f' left in
        // tree"). `checkout-index`: `git checkout` has no `--stage=` (it went unnoticed, the
        // file stayed as it was).
        let side = [2u8, 3].into_iter().find(|stage| has_stage(*stage));
        if let Some(side) = side {
            let stage = format!("--stage={side}");
            git_exec(root, &["checkout-index", &stage, "--force", "--", path])?;
        }
    }
    Ok(())
}

impl Guard<'_> {
    /// What writing (`writes`) or deleting the files in conflict `files` (paths from the top,
    /// each with the versions it may be written with as `(mode, id)`) throws away, read before
    /// anything is touched ([`keep_a_conflict_version`], [`restart_conflicts`]): a file (or a
    /// link) on disk whose content is none of its versions, compared as git stores it (`git
    /// hash-object` applies the attributes' filters, as `git add` does; a link's target is
    /// hashed apart, and a link is never a file's version nor the reverse), goes to the bin first
    /// with the bin on. When the files are written, what stands where git writes one
    /// ([`in_the_way`]) too: a folder holding only folders loses nothing; one holding a
    /// repository refuses the action; with the bin off anything else there refuses it too,
    /// rather than git deleting what no one asked about. A link where a folder of a file's path
    /// is refuses it, bin or not: git would write or delete through it, or delete the link, and
    /// the bin takes nothing beyond a link. Refusals start with `nothing_done`. With the bin
    /// off, git's way: the files are not compared, nothing reads them.
    fn plan_conflict_files(
        &mut self,
        files: &[(String, Vec<(String, String)>)],
        writes: bool,
        nothing_done: &str,
    ) -> AppResult<()> {
        let root = self.root;
        let bin = self.bin;
        let mut looked: HashSet<&str> = HashSet::new();
        for (file, _) in files {
            for (at, _) in file.match_indices('/') {
                let folder = &file[..at];
                if !looked.insert(folder) {
                    continue;
                }
                let is_link = std::fs::symlink_metadata(Path::new(root).join(folder))
                    .is_ok_and(|meta| meta.file_type().is_symlink());
                if is_link {
                    return Err(AppError::Refused(format!(
                        "{nothing_done}: '{folder}' is a link now, where git expects the folder \
                         of '{file}', and git would write or delete through it, or delete the \
                         link. Move it out of the way, then try again."
                    )));
                }
            }
        }
        if writes {
            let paths: Vec<(&str, bool)> = files
                .iter()
                .map(|(path, _)| (path.as_str(), false))
                .collect();
            for way in in_the_way(root, &paths) {
                let named = match &way {
                    InTheWay::Folder { file } => {
                        let folder = Path::new(root).join(file);
                        if !holds_anything_but_folders(&folder) {
                            continue;
                        }
                        if holds_a_repository_at(&folder) {
                            return Err(AppError::Refused(format!(
                                "{nothing_done}: '{file}/' is a folder now, where git writes the \
                                 file '{file}', and it holds a Git repository, which writing the \
                                 file would delete with its history; CtrlGit does not delete \
                                 repositories. Move the folder out of the way, then try again."
                            )));
                        }
                        format!("{file}/")
                    }
                    InTheWay::File { at, file } => {
                        if !bin {
                            return Err(AppError::Refused(format!(
                                "{nothing_done}: '{at}' is a file now, where git makes the \
                                 folder of '{file}', and git would delete it. Move it out of the \
                                 way, or turn on Move discarded files to the {} in Settings, \
                                 then try again.",
                                crate::trash::bin_name()
                            )));
                        }
                        at.clone()
                    }
                };
                if !bin {
                    return Err(AppError::Refused(format!(
                        "{nothing_done}: '{named}' is a folder now, where git writes a file, and \
                         git would delete it with all it holds. Move it out of the way, or turn \
                         on Move discarded files to the {} in Settings, then try again.",
                        crate::trash::bin_name()
                    )));
                }
                self.lost.insert(named.clone());
                self.aside.push(named.clone());
                self.to_bin.push(named.trim_end_matches('/').to_string());
            }
        }
        if bin {
            let differing = differing_from_versions(root, files)?;
            self.compared = true;
            self.lost.extend(differing.iter().cloned());
            self.to_bin.extend(differing);
        }
        self.to_bin.sort();
        self.to_bin.dedup();
        Ok(())
    }

    /// Whether `path`, the one file of [`Guard::plan_conflict_files`], holds the version of `mode` it was
    /// planned with already, and staging it is enough (review before 0.32.0, minor 4: *Keep modified
    /// version* ran three processes): a regular file the plan compared (`differing_from_versions`) and
    /// left out of the bin, its mode too. Never one that was not compared, as with the bin off.
    fn holds_the_version(&self, path: &str, mode: &str) -> bool {
        self.compared
            && self.to_bin.is_empty()
            && std::fs::symlink_metadata(Path::new(self.root).join(path))
                .is_ok_and(|meta| meta.is_file() && mode == regular_file_mode(&meta))
    }

    /// What the bin took ([`Guard::bin_planned`]), as named: a folder ends in `/`.
    fn binned_as_named(&self) -> Vec<String> {
        if !self.binned {
            return Vec::new();
        }
        self.to_bin
            .iter()
            .map(|path| {
                let folder = format!("{path}/");
                if self.aside.contains(&folder) {
                    folder
                } else {
                    path.clone()
                }
            })
            .collect()
    }
}

/// Of `files` (paths from the top, each with its versions as `(mode, id)`), those on disk as a
/// file or a link whose content is none of their versions (a link compared only with versions
/// that are links, a file only with those that are not), sorted. A folder, or nothing, is not
/// among them. One `git hash-object --stdin-paths` for the files (with the attributes' filters,
/// as git stores them), then one with `--no-filters` for those that differ: a file whose bytes
/// are a version as it is has nothing to lose (`git add` keeps a version's CRLF that the filters
/// would turn into LF, reading the index, which `hash-object` does not; a link checked out as a
/// file with `core.symlinks=false` holds its target); one `git hash-object --stdin --no-filters`
/// per link; a name `hash-object --stdin-paths` can't read as written (a line break, a leading
/// quote), or a link whose target is not UTF-8, counts as differing.
fn differing_from_versions(
    root: &str,
    files: &[(String, Vec<(String, String)>)],
) -> AppResult<Vec<String>> {
    let mut differing = Vec::new();
    let mut regular: Vec<(&String, &Vec<(String, String)>)> = Vec::new();
    for (path, versions) in files {
        let Ok(meta) = std::fs::symlink_metadata(Path::new(root).join(path)) else {
            continue;
        };
        if meta.is_dir() {
            continue;
        }
        let ids = |link: bool| -> Vec<&str> {
            versions
                .iter()
                .filter(|(mode, _)| (mode == "120000") == link)
                .map(|(_, id)| id.as_str())
                .collect()
        };
        if meta.file_type().is_symlink() {
            let ids = ids(true);
            let target = std::fs::read_link(Path::new(root).join(path))
                .ok()
                .and_then(|target| target.to_str().map(|t| t.replace('\\', "/")));
            let same = match (ids.is_empty(), target) {
                (false, Some(target)) => {
                    let id =
                        git_exec_stdin(root, &["hash-object", "--stdin", "--no-filters"], &target)?;
                    ids.contains(&id.trim())
                }
                _ => false,
            };
            if !same {
                differing.push(path.clone());
            }
        } else if versions.is_empty() || path.contains(['\n', '\r']) || path.starts_with('"') {
            differing.push(path.clone());
        } else {
            regular.push((path, versions));
        }
    }
    if !regular.is_empty() {
        let mut input = regular
            .iter()
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        input.push('\n');
        let hashed = git_exec_stdin(root, &["hash-object", "--stdin-paths"], &input)?;
        let filtered_apart: Vec<(&String, &Vec<(String, String)>)> = regular
            .into_iter()
            .zip(hashed.lines())
            .filter(|((_, versions), id)| {
                !versions
                    .iter()
                    .any(|(mode, version)| mode != "120000" && version == id.trim())
            })
            .map(|(file, _)| file)
            .collect();
        if !filtered_apart.is_empty() {
            let mut input = filtered_apart
                .iter()
                .map(|(path, _)| path.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            input.push('\n');
            let raw = git_exec_stdin(
                root,
                &["hash-object", "--no-filters", "--stdin-paths"],
                &input,
            )?;
            for ((path, versions), id) in filtered_apart.into_iter().zip(raw.lines()) {
                if !versions.iter().any(|(_, version)| version == id.trim()) {
                    differing.push(path.clone());
                }
            }
        }
    }
    differing.sort();
    differing.dedup();
    Ok(differing)
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)]

    use super::{bin_refused, move_to_bin};
    use crate::git::exec::{cancellable, git_exec};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// DISCARD-6: a bin on another disk that stops inside a folder had taken some of its files, and
    /// the message said that every file was as it was.
    #[test]
    fn changes_discard_all__a_bin_that_stops_inside_a_folder_names_what_it_took() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_bin_inside_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pkg/ro")).unwrap();
        for file in ["a.txt", "pkg/one.txt", "pkg/ro/two.txt"] {
            std::fs::write(dir.join(file), "x\n").unwrap();
        }
        let inside = super::files_inside(&dir.join("pkg"));
        assert_eq!(inside.len(), 2);
        std::fs::remove_file(dir.join("pkg/one.txt")).unwrap();
        let files = ["pkg".to_string(), "a.txt".to_string()];

        let root = dir.to_str().unwrap();
        let said =
            bin_refused(root, &files, &inside, "Nothing was discarded", "denied").to_string();
        assert!(said.contains("had already taken 'pkg/one.txt'"), "{said}");
        assert!(!said.contains("every file is as it was"), "{said}");

        // Nothing taken: as ever.
        std::fs::write(dir.join("pkg/one.txt"), "x\n").unwrap();
        let said =
            bin_refused(root, &files, &inside, "Nothing was discarded", "denied").to_string();
        assert!(said.contains("every file is as it was"), "{said}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The bin turned on between the plan of a conflict's side and the step that stages it: the file, never
    /// compared with the side chosen, passed for it, and the other side was staged as the resolution
    /// (found by a test that failed beside one that turns the bin on, 02/01/2027).
    #[test]
    fn conflict_use_side__a_file_not_compared_is_not_the_side_chosen() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_bin_twice_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.to_str().unwrap();
        git_exec(root, &["init", "-q", "-b", "main"]).unwrap();
        git_exec(root, &["config", "core.autocrlf", "false"]).unwrap();
        let id_of = |text: &str| {
            std::fs::write(dir.join("f.sh"), text).unwrap();
            let id = git_exec(root, &["hash-object", "-w", "f.sh"]).unwrap();
            id.trim().to_string()
        };
        let theirs = ("100644".to_string(), id_of("theirs\n"));
        let plan = |chosen: &(String, String)| {
            let mut guard = super::Guard::new(root);
            let files = [("f.sh".to_string(), vec![chosen.clone()])];
            guard
                .plan_conflict_files(&files, true, "Nothing was changed")
                .unwrap();
            guard
        };
        let on = |check: &dyn Fn() -> bool| crate::trash::with_the_bin_as_asked(true, check);

        // Planned with the bin off, `f.sh` holding the other side.
        let ours = ("100644".to_string(), id_of("ours\n"));
        let guard = plan(&theirs);
        assert!(!guard.holds_the_version("f.sh", "100644"));
        assert!(!on(&|| guard.holds_the_version("f.sh", "100644")));

        // Compared: the other side is not the one chosen, its own side is, and the mode counts.
        assert!(!on(&|| plan(&theirs).holds_the_version("f.sh", "100644")));
        assert!(on(&|| plan(&ours).holds_the_version("f.sh", "100644")));
        assert!(!on(&|| plan(&ours).holds_the_version("f.sh", "100755")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An action of the guard reads once whether the bin is on, as it begins ([`super::Guard`]'s `bin`): a
    /// second read may be another answer.
    #[test]
    fn the_guard_reads_the_bins_setting_once() {
        let source = include_str!("working_tree_guard.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        let reads: Vec<&str> = code
            .lines()
            .filter(|line| line.contains("discards_go_to_trash()"))
            .map(str::trim)
            .collect();
        assert_eq!(
            reads,
            [
                "bin: crate::trash::discards_go_to_trash(),",
                // Only the words of a refusal.
                "let then = if crate::trash::discards_go_to_trash() {",
            ]
        );
    }

    /// Once the bin took a discard's files, *Cancel* no longer stops the rest of it: the
    /// restore after it put the committed versions back (Windows verification of 2026-12-02:
    /// *Cancel* while the Recycle Bin worked left 1 000 files deleted from the working tree).
    #[test]
    fn cancel_after_the_bin_took_the_files_lets_the_discard_finish() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_guard_cancel_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let root = crate::git::discover::canonical_path(&dir).unwrap();
        let root = root.to_str().unwrap();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.name", "CtrlGit Tests"],
            &["config", "user.email", "tests@example.invalid"],
            &["config", "core.autocrlf", "false"],
        ] {
            git_exec(root, args).unwrap();
        }
        std::fs::write(dir.join("a.txt"), "committed\n").unwrap();
        git_exec(root, &["add", "a.txt"]).unwrap();
        git_exec(root, &["commit", "-q", "-m", "a"]).unwrap();
        std::fs::write(dir.join("a.txt"), "my work\n").unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let set = cancel.clone();
        let after = cancellable(cancel, || {
            let moved = move_to_bin(root, &["a.txt".to_string()], "Nothing was discarded");
            // *Cancel* clicked while the bin worked.
            set.store(true, Ordering::Relaxed);
            moved.map(|_| git_exec(root, &["restore", "--worktree", "--", "a.txt"]))
        });
        let restored = after.expect("the bin took the file");
        assert!(restored.is_ok(), "the restore after the bin: {restored:?}");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "committed\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
