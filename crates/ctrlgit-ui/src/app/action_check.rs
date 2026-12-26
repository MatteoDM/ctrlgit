//! Whether Stage, Unstage and Discard did what they said. git can exit 0 and leave a file as it
//! was: a nested repository is left by `git clean -fd`, a submodule at another commit by `git
//! restore` (the discard puts it back itself, case 42, and says when it cannot), and a change a
//! cache of git missed is not seen at all (docs/reviews/GIT_SEMANTICS_AUDIT.md, 37 and 41). The
//! job leaves what it expects
//! ([`super::JobFollowUp::Expect`]) and the state read by the refresh that follows is compared
//! with it: no git command of its own, a pass over lists already in memory, only after an
//! action.

use std::collections::{HashMap, HashSet};

use ctrlgit_core::types::{RepoState, WorkingState};

/// What a job on the working changes leaves when git did it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expected {
    /// The paths are no longer in the unstaged list (Stage, Stage All).
    Staged,
    /// The paths are no longer in the staged list (Unstage, Unstage All).
    Unstaged,
    /// The paths are no longer in the unstaged list (Discard, *Discard all* of that list).
    Discarded,
    /// The paths are in no list (the graph's *Discard all changes*).
    DiscardedAll,
}

/// An action that git reported done, waiting for the next state read.
#[derive(Debug, Clone)]
pub struct Expectation {
    /// The repository it ran in: a state of another one says nothing about it.
    pub root: String,
    pub kind: Expected,
    /// Files or folders, as the job got them.
    pub paths: Vec<String>,
    /// What the job said when git finished: kept when everything went.
    pub message: String,
}

impl Expectation {
    /// The status message to show instead of the job's, when `working` (the state read after
    /// it) still lists what it should have taken away; `None` when everything went. A
    /// submodule still at another commit or a nested repository left by a discard is said as such;
    /// anything else as git having done nothing to it.
    pub fn unmet(&self, working: &WorkingState, submodules: &HashSet<&str>) -> Option<String> {
        let lists: Vec<_> = match self.kind {
            Expected::Staged | Expected::Discarded => vec![&working.unstaged],
            Expected::Unstaged => vec![&working.staged],
            Expected::DiscardedAll => vec![&working.staged, &working.unstaged, &working.conflicts],
        };
        // The usual answer after a Stage All or a Discard all: nothing to look up.
        if lists.iter().all(|list| list.is_empty()) {
            return None;
        }
        let expected: HashMap<&str, usize> = self
            .paths
            .iter()
            .enumerate()
            .map(|(index, path)| (path.trim_end_matches('/'), index))
            .collect();
        let discard = matches!(self.kind, Expected::Discarded | Expected::DiscardedAll);
        let mut missed = vec![false; self.paths.len()];
        let (mut others, mut kept_submodules, mut repositories) =
            (Vec::new(), Vec::new(), Vec::new());
        let mut seen = HashSet::new();
        for file in lists.into_iter().flatten() {
            // The unstaged row of a submodule listed for the work inside it, which no Stage or
            // Discard here touches (the list and the confirmation say so): still there is what
            // was expected. Its staged entry (a new commit staged) is checked as any other.
            let in_unstaged = || working.unstaged.iter().any(|f| std::ptr::eq(f, file));
            if working.is_work_inside_submodule(&file.path) && in_unstaged() {
                continue;
            }
            // A repository of its own a Stage left out (asked to, or with no commit yet): the
            // job's message says so.
            if matches!(self.kind, Expected::Staged)
                && working.is_repository_staged_as_a_commit(&file.path)
            {
                continue;
            }
            let path = file.path.trim_end_matches('/');
            // The path itself, or a folder of it that the job was given.
            let Some(index) =
                std::iter::successors(Some(path), |p| p.rsplit_once('/').map(|(dir, _)| dir))
                    .find_map(|p| expected.get(p).copied())
            else {
                continue;
            };
            if !seen.insert(file.path.as_str()) {
                continue;
            }
            missed[index] = true;
            if discard && submodules.contains(path) {
                kept_submodules.push(file.path.as_str());
            } else if discard && file.status == "?" && file.path.ends_with('/') {
                // A folder in a list of every untracked file is a repository of its own.
                repositories.push(file.path.as_str());
            } else {
                others.push(file.path.as_str());
            }
        }
        if others.is_empty() && kept_submodules.is_empty() && repositories.is_empty() {
            return None;
        }

        let mut parts = Vec::new();
        if !others.is_empty() {
            let (names, one) = listed(&others);
            let (it, has, is) = if one {
                ("it", "has", "is")
            } else {
                ("them", "have", "are")
            };
            parts.push(match self.kind {
                Expected::Staged | Expected::Discarded => format!(
                    "git reported no error, but {names} still {has} unstaged changes (another \
                     program may have changed {it} again)"
                ),
                Expected::Unstaged => {
                    format!("git reported no error, but {names} {is} still staged")
                }
                Expected::DiscardedAll => format!(
                    "git reported no error, but {names} still {has} changes (another program \
                     may have changed {it} again)"
                ),
            });
        }
        if !kept_submodules.is_empty() {
            let (names, one) = listed(&kept_submodules);
            // Listed for the work inside it was skipped above: what is left is a submodule at
            // another commit, which Discard puts back or fails saying why (case 42), so one still
            // listed after a discard git and CtrlGit reported done was moved again meanwhile.
            let (what, it, its, commit) = if one {
                ("is a submodule", "it", "its sidebar menu", "commit")
            } else {
                ("are submodules", "them", "their sidebar menus", "commits")
            };
            parts.push(format!(
                "{names} {what} still at another commit (another program may have moved {it} \
                 again): Discard Submodule Changes in {its} puts {it} back at the {commit} this \
                 repository records"
            ));
        }
        if !repositories.is_empty() {
            let (names, one) = listed(&repositories);
            let (what, it) = if one {
                ("is a Git repository", "it")
            } else {
                ("are Git repositories", "them")
            };
            parts.push(format!(
                "{names} {what}, which CtrlGit does not delete: delete {it} from the file \
                 manager if you mean to"
            ));
        }
        let text = parts.join("; ");
        let nothing_done = missed.iter().all(|&missed| missed);
        Some(if !others.is_empty() || nothing_done {
            let verb = match self.kind {
                Expected::Staged => "staged",
                Expected::Unstaged => "unstaged",
                Expected::Discarded | Expected::DiscardedAll => "discarded",
            };
            format!("Not {verb}: {text}")
        } else {
            format!("{}, but {text}", self.message)
        })
    }
}

/// What the working tree held when a run of jobs and Git actions started in a repository: HEAD,
/// the paths listed as changed and how many stashes there were. Kept until the run ends, so
/// that a command stopped while it was updating the files can be told by what it left
/// (docs/reviews/GIT_SEMANTICS_AUDIT.md, 46). A set of the paths already in memory, once per
/// run: no git, no file read.
#[derive(Debug, Clone, Default)]
pub struct BeforeWrites {
    pub head: Option<String>,
    pub branch: Option<String>,
    pub changed: HashSet<String>,
    pub stashes: usize,
    /// The submodules with changes inside them: the user's work, never files a stopped
    /// `submodule update` wrote.
    pub submodules_with_work: HashSet<String>,
}

impl BeforeWrites {
    /// From the state shown.
    pub fn of(repo: &RepoState) -> Self {
        Self {
            head: repo.head.clone(),
            branch: repo.branch.clone(),
            changed: changed_paths(&repo.working).map(str::to_string).collect(),
            stashes: repo.stashes.len(),
            submodules_with_work: repo
                .submodules
                .iter()
                .filter(|sub| sub.changes.unwrap_or(0) > 0)
                .map(|sub| sub.path.clone())
                .collect(),
        }
    }
}

/// Every path a change list holds. Files git rewrites show among the unstaged ones (index
/// untouched: HEAD did not move) or the conflicts; the staged list counts too, so a file the
/// user had staged is never taken for one git wrote.
fn changed_paths(working: &WorkingState) -> impl Iterator<Item = &str> {
    working
        .unstaged
        .iter()
        .chain(&working.staged)
        .chain(&working.conflicts)
        .map(|file| file.path.as_str())
}

/// A command stopped while it was updating the files (*Cancel* during a checkout, a reset, a
/// pull, a stash...), waiting for the state read once nothing runs in its repository.
#[derive(Debug, Clone)]
pub struct HalfDone {
    pub root: String,
    pub before: BeforeWrites,
    /// What the status said: "Checkout cancelled".
    pub cancelled: String,
    /// The stash holding the user's own changes, when a checkout with autostash was stopped.
    pub stash: Option<ctrlgit_core::ops::AutostashName>,
    /// What was being checked out, when the command stopped was a checkout: it can be put back
    /// or finished (`half_done`).
    pub target: Option<super::half_done::CheckingOut>,
    /// The error of a checkout that failed on its own, not by *Cancel*: the status bar keeps it.
    pub failed: Option<String>,
    /// What became of the changes git had set aside itself (`ops::note_of`): back in the files, or
    /// in the list of stashes.
    pub note: Option<String>,
}

impl HalfDone {
    /// What to say instead of "… cancelled", from `repo` as read after it; `None` when there
    /// is nothing more to say. HEAD did not move (git moves it last) and:
    /// - files are listed as changed that were not before: git had already written them, and
    ///   they now look like changes of the user's on the branch of before;
    /// - a stash was added: git had saved the changes and not finished putting the files back;
    /// - a submodule still at another commit than the one recorded has changes inside it that
    ///   it had not before: git was checking it out (`submodule update`, a checkout that updates
    ///   submodules) and had written some of its files, which the next update refuses to
    ///   overwrite; *Discard Submodule Changes* puts them back and checks the recorded commit
    ///   out (plan after review 2026-11-25, phase 7).
    ///
    /// When HEAD moved the command had done its part, and "cancelled" says the rest; a checkout says
    /// where it is, as "cancelled" reads as if nothing had been.
    pub fn left(&self, repo: &RepoState) -> Option<String> {
        if self.failed.is_some() {
            return None;
        }
        if self.moved(repo) {
            return self.switched(repo, "");
        }
        let elsewhere = repo.branch != self.before.branch && self.target.is_some();
        if elsewhere && self.written(repo).is_empty() {
            return self.switched(repo, ", and had not reset it");
        }
        let half_updated: Vec<String> = repo
            .submodules
            .iter()
            .filter(|sub| {
                sub.is_moved()
                    && sub.changes.unwrap_or(0) > 0
                    && !self.before.submodules_with_work.contains(&sub.path)
            })
            .map(|sub| format!("'{}'", sub.path))
            .collect();
        let written = self.written(repo).len();
        let mut parts = Vec::new();
        if written > 0 {
            let on = match repo.branch.as_ref().or(self.before.branch.as_ref()) {
                Some(branch) if elsewhere => format!("on '{branch}', which it had checked out"),
                Some(branch) => format!("on '{branch}'"),
                None => "on the commit checked out".to_string(),
            };
            let back = if elsewhere {
                "have it as it was"
            } else {
                "go back to where you were"
            };
            let (files, it, mine) = if written == 1 {
                (
                    "1 file, which now shows as a change".to_string(),
                    "it",
                    "it was not among your changes listed before",
                )
            } else {
                (
                    format!("{written} files, which now show as changes"),
                    "them",
                    "your changes listed before are not among them",
                )
            };
            parts.push(match &self.stash {
                // The user's own changes went to the stash and git rewrote some of those files
                // too: what the list shows now is git's, wherever it was listed before.
                Some(stash) => format!(
                    "git had already changed {files} {on}. Your own changes are kept in the \
                     stash {stash}: Discard {it} and apply the stash to {back}."
                ),
                None => format!(
                    "git had already changed {files} {on}. Discard {it} to {back} \
                     ({mine})."
                ),
            });
        }
        if let Some(stash) = self.stash.as_ref().filter(|_| written == 0) {
            parts.push(format!("Your own changes are kept in the stash {stash}."));
        } else if self.stash.is_none()
            && self.note.is_none()
            && repo.stashes.len() > self.before.stashes
        {
            parts.push(format!(
                "git had already saved your changes in a stash and had not finished putting \
                     the files back. {}",
                ctrlgit_core::ops::IN_THE_STASH
            ));
        }
        if !half_updated.is_empty() {
            let (submodule, stays, it, its) = match half_updated.as_slice() {
                [one] => (
                    format!("submodule {one}"),
                    "stays at its commit",
                    "it",
                    "its sidebar menu",
                ),
                more => (
                    format!("submodules {}", super::prompt_modal::listed_names(more)),
                    "stay at their commits",
                    "them",
                    "their sidebar menus",
                ),
            };
            parts.push(format!(
                "git had already written files in {submodule}, which {stays}: they show as \
                 changes inside {it}, and the next update refuses to overwrite them. Discard \
                 Submodule Changes in {its}, with its untracked files deleted, discards them and \
                 checks out the commit recorded."
            ));
        }
        (!parts.is_empty()).then(|| {
            parts.extend(self.note.clone());
            format!("{}: {}", self.cancelled, parts.join(" "))
        })
    }
}

impl HalfDone {
    /// Whether HEAD is where the command was to take it. Not yet when *Reset Local to Here* had
    /// switched to its branch and not reset it.
    fn moved(&self, repo: &RepoState) -> bool {
        if repo.head == self.before.head && repo.branch == self.before.branch {
            return false;
        }
        !self
            .target
            .as_ref()
            .is_some_and(|what| what.waits_for_its_reset(repo))
    }

    /// What a checkout cancelled once git had switched says.
    fn switched(&self, repo: &RepoState, and: &str) -> Option<String> {
        let what = self.target.as_ref()?;
        let on = match &repo.branch {
            Some(branch) => format!("'{branch}'"),
            None => format!("'{}'", what.target),
        };
        let kept = match (&self.stash, &what.how) {
            (Some(stash), _)
                if repo
                    .stashes
                    .iter()
                    .any(|kept| kept.hash.starts_with(&stash.id)) =>
            {
                format!(
                    " Your own changes are kept in the stash {stash}: apply it to have them back."
                )
            }
            (_, super::half_done::How::Stash(stash))
                if repo.stashes.iter().any(|kept| kept.hash == stash.id) =>
            {
                format!(
                    " The stash {} is still in the list: apply it to have its changes.",
                    stash.named()
                )
            }
            _ => String::new(),
        };
        Some(format!(
            "{}, but git had already switched to {on}{and}.{kept}",
            self.cancelled
        ))
    }

    /// The paths listed as changed in `repo` that were not before, each once: what git had
    /// already written. None when HEAD moved. After a checkout with autostash every listed path
    /// counts, those listed before too: the stash took the user's changes, the files went back
    /// to HEAD, and a file listed now is one git rewrote (code review 2026-11-25, A8); Put Back
    /// still puts back only the files that are the target's version. Not what `git stash -u`
    /// never takes, which is still the user's: a nested repository, a submodule.
    pub fn written<'a>(&self, repo: &'a RepoState) -> Vec<&'a str> {
        // A failed checkout that applied the user's changes again in conflict: theirs to resolve.
        if self.moved(repo) || (self.failed.is_some() && !repo.working.conflicts.is_empty()) {
            return Vec::new();
        }
        let mut seen = HashSet::new();
        let submodules: HashSet<&str> = match self.stash {
            Some(_) => repo.submodules.iter().map(|s| s.path.as_str()).collect(),
            None => HashSet::new(),
        };
        let stashed = |path: &str| {
            self.stash.is_some()
                && !repo.working.is_nested_repository(path)
                && !submodules.contains(path.trim_end_matches('/'))
        };
        // A submodule listed for the work inside it is the user's work, not a file git wrote
        // (read again by the refresh after the cancel, it can show for the first time).
        changed_paths(&repo.working)
            .filter(|path| !repo.working.is_work_inside_submodule(path))
            .filter(|path| {
                (!self.before.changed.contains(*path) || stashed(path)) && seen.insert(*path)
            })
            .collect()
    }
}

/// The stash a cancelled checkout with autostash left the user's changes in, from its error
/// ("… Your uncommitted changes are kept in the stash 'CtrlGit autostash …' (1a2b3c4): …"),
/// with the id git gave it when it made it: another stash with the same message is never it.
pub fn autostash_named(error: &str) -> Option<ctrlgit_core::ops::AutostashName> {
    ctrlgit_core::ops::AutostashName::named_in(error)
}

/// The first three of `paths` quoted, and how many more; whether it is just one.
fn listed(paths: &[&str]) -> (String, bool) {
    let quoted: Vec<String> = paths
        .iter()
        .take(3)
        .map(|path| format!("'{path}'"))
        .collect();
    let names = match paths.len() {
        1..=3 => match quoted.as_slice() {
            [one] => one.clone(),
            [first @ .., last] => format!("{} and {last}", first.join(", ")),
            [] => String::new(),
        },
        more => format!("{} and {} more", quoted.join(", "), more - 3),
    };
    (names, paths.len() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ctrlgit_core::types::FileChange;

    fn change(status: &str, path: &str) -> FileChange {
        FileChange {
            status: status.to_string(),
            path: path.to_string(),
            old_path: None,
        }
    }

    fn expect(kind: Expected, paths: &[&str], message: &str) -> Expectation {
        Expectation {
            root: "/repo".to_string(),
            kind,
            paths: paths.iter().map(|p| p.to_string()).collect(),
            message: message.to_string(),
        }
    }

    fn working(staged: &[FileChange], unstaged: &[FileChange]) -> WorkingState {
        WorkingState {
            staged: staged.to_vec(),
            unstaged: unstaged.to_vec(),
            ..Default::default()
        }
    }

    #[test]
    fn what_went_says_nothing_and_what_stayed_is_named() {
        let none = HashSet::new();
        let staged = expect(Expected::Staged, &["a.txt", "b.txt"], "Staged 2 file(s)");
        // Gone from the unstaged list (staged, or equal to the index once filtered: C1).
        let after = working(&[change("M", "a.txt")], &[change("M", "c.txt")]);
        assert_eq!(staged.unmet(&after, &none), None);

        let after = working(&[change("M", "a.txt")], &[change("M", "b.txt")]);
        assert_eq!(
            staged.unmet(&after, &none).as_deref(),
            Some(
                "Not staged: git reported no error, but 'b.txt' still has unstaged changes \
                 (another program may have changed it again)"
            )
        );

        let unstaged = expect(Expected::Unstaged, &["a.txt"], "Unstaged 1 file(s)");
        // Nothing staged to begin with is no alarm: it is in no staged list after.
        assert_eq!(
            unstaged.unmet(&working(&[], &[change("M", "a.txt")]), &none),
            None
        );
        assert_eq!(
            unstaged
                .unmet(&working(&[change("M", "a.txt")], &[]), &none)
                .as_deref(),
            Some("Not unstaged: git reported no error, but 'a.txt' is still staged")
        );
    }

    #[test]
    fn a_folder_given_to_the_job_covers_the_files_under_it() {
        let none = HashSet::new();
        let staged = expect(Expected::Staged, &["dir"], "Staged 1 file(s)");
        let after = working(
            &[],
            &[change("M", "dir/x/y.txt"), change("M", "directory.txt")],
        );
        assert!(
            staged
                .unmet(&after, &none)
                .is_some_and(|message| message.contains("'dir/x/y.txt' still has")
                    && !message.contains("directory.txt"))
        );
        assert_eq!(
            staged.unmet(&working(&[], &[change("M", "directory.txt")]), &none),
            None
        );
    }

    #[test]
    fn a_discard_names_a_submodule_and_a_nested_repository_for_what_they_are() {
        let submodules: HashSet<&str> = ["deps/lib"].into_iter().collect();
        let discard = expect(Expected::Discarded, &["deps/lib"], "Discarded 1 file(s)");
        let after = working(&[], &[change("M", "deps/lib")]);
        assert_eq!(
            discard.unmet(&after, &submodules).as_deref(),
            Some(
                "Not discarded: 'deps/lib' is a submodule still at another commit (another \
                 program may have moved it again): Discard Submodule Changes in its sidebar menu \
                 puts it back at the commit this repository records"
            )
        );
        // Several, with a file discarded next to them: the file's discard is said first.
        let submodules: HashSet<&str> = ["deps/a", "deps/b"].into_iter().collect();
        let discard = expect(
            Expected::Discarded,
            &["a.txt", "deps/a", "deps/b"],
            "Discarded 3 file(s)",
        );
        let after = working(&[], &[change("M", "deps/a"), change("M", "deps/b")]);
        assert_eq!(
            discard.unmet(&after, &submodules).as_deref(),
            Some(
                "Discarded 3 file(s), but 'deps/a' and 'deps/b' are submodules still at another \
                 commit (another program may have moved them again): Discard Submodule Changes \
                 in their sidebar menus puts them back at the commits this repository records"
            )
        );
        let submodules: HashSet<&str> = ["deps/lib"].into_iter().collect();

        // Discard all of the unstaged list: the rest went, the repository stayed.
        let all = expect(
            Expected::Discarded,
            &["a.txt", "nested/", "scratch.txt"],
            "Discarded the unstaged changes of 3 file(s)",
        );
        let after = working(&[], &[change("?", "nested/")]);
        assert_eq!(
            all.unmet(&after, &submodules).as_deref(),
            Some(
                "Discarded the unstaged changes of 3 file(s), but 'nested/' is a Git repository, \
                 which CtrlGit does not delete: delete it from the file manager if you mean to"
            )
        );

        // The graph's Discard all: staged changes and conflicts count too.
        let everything = expect(
            Expected::DiscardedAll,
            &["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"],
            "Discarded all working tree changes",
        );
        let after = WorkingState {
            staged: vec![change("M", "a.txt")],
            unstaged: vec![
                change("M", "b.txt"),
                change("D", "c.txt"),
                change("M", "d.txt"),
            ],
            conflicts: vec![change("U", "e.txt")],
            ..Default::default()
        };
        assert_eq!(
            everything.unmet(&after, &submodules).as_deref(),
            Some(
                "Not discarded: git reported no error, but 'a.txt', 'b.txt', 'c.txt' and 2 more \
                 still have changes (another program may have changed them again)"
            )
        );
    }

    #[test]
    fn a_stage_of_a_submodule_or_a_folder_left_is_said_as_git_doing_nothing() {
        // Only a discard leaves submodules and repositories alone on purpose.
        let submodules: HashSet<&str> = ["deps/lib"].into_iter().collect();
        let staged = expect(Expected::Staged, &["deps/lib"], "Staged 1 file(s)");
        let message = staged
            .unmet(&working(&[], &[change("M", "deps/lib")]), &submodules)
            .expect("still unstaged");
        assert!(
            message.starts_with("Not staged: git reported no error"),
            "{message}"
        );
    }

    fn repo(head: &str, branch: &str, unstaged: &[FileChange], stashes: usize) -> RepoState {
        let stash: ctrlgit_core::types::Stash = serde_json::from_value(serde_json::json!({
            "ref": "stash@{0}", "hash": "s", "message": "m", "date": 0
        }))
        .unwrap();
        RepoState {
            head: Some(head.to_string()),
            branch: Some(branch.to_string()),
            working: working(&[], unstaged),
            stashes: vec![stash; stashes],
            ..Default::default()
        }
    }

    fn half_done(before: &RepoState, stash: Option<&ctrlgit_core::ops::AutostashName>) -> HalfDone {
        HalfDone {
            root: "/repo".to_string(),
            before: BeforeWrites::of(before),
            cancelled: "Checkout cancelled".to_string(),
            stash: stash.cloned(),
            target: None,
            failed: None,
            note: None,
        }
    }

    /// Plan after review 2026-11-25, phase 7 (roadmap "File scritti dentro un sottomodulo da un
    /// `submodule update` annullato"): a `submodule update` cancelled while it wrote the
    /// submodule's files leaves it at its commit with those files as changes inside it, which
    /// the list does not show (`--ignore-submodules=dirty`); the status said only "cancelled",
    /// and the next update failed on them. It names the submodule and what puts it right; a
    /// submodule whose work was there before is the user's and never named.
    #[test]
    fn a_cancelled_submodule_update_names_the_submodule_it_left_half_written() {
        let submodule = |path: &str, head: &str, changes: i32| ctrlgit_core::types::Submodule {
            path: path.to_string(),
            recorded: Some("r1".to_string()),
            head: Some(head.to_string()),
            changes: Some(changes),
            initialized: true,
            ..Default::default()
        };
        let mut before = repo("c1", "main", &[], 0);
        before.submodules = vec![submodule("sub", "old", 0), submodule("mine", "old", 2)];
        let cancelled = HalfDone {
            cancelled: "Update of submodule 'sub' cancelled".to_string(),
            ..half_done(&before, None)
        };
        let mut after = before.clone();
        after.submodules = vec![submodule("sub", "old", 7), submodule("mine", "old", 2)];
        assert_eq!(
            cancelled.left(&after).as_deref(),
            Some(
                "Update of submodule 'sub' cancelled: git had already written files in \
                 submodule 'sub', which stays at its commit: they show as changes inside it, \
                 and the next update refuses to overwrite them. Discard Submodule Changes in its \
                 sidebar menu, with its untracked files deleted, discards them and checks out \
                 the commit recorded."
            )
        );
        // Nothing written before the cancel: nothing more to say.
        assert_eq!(cancelled.left(&before), None);
        // At the recorded commit (the update went through): not half written.
        after.submodules[0].head = Some("r1".to_string());
        assert_eq!(cancelled.left(&after), None);
    }

    /// Case 46: a checkout cancelled halfway leaves the files git had written as changes on the
    /// branch of before; the user's own changes, listed before, are not counted.
    #[test]
    fn a_cancel_that_left_files_written_says_how_many_on_which_branch() {
        let before = repo("c1", "main", &[change("M", "mine.txt")], 0);
        let cancelled = half_done(&before, None);
        let after = repo(
            "c1",
            "main",
            &[
                change("M", "mine.txt"),
                change("M", "dir/a.txt"),
                change("D", "dir/b.txt"),
                change("?", "dir/new.txt"),
            ],
            0,
        );
        assert_eq!(
            cancelled.left(&after).as_deref(),
            Some(
                "Checkout cancelled: git had already changed 3 files, which now show as changes \
                 on 'main'. Discard them to go back to where you were (your changes listed \
                 before are not among them)."
            )
        );
        // Nothing written yet: "cancelled" says it all.
        assert_eq!(cancelled.left(&before), None);
        // HEAD moved: git had finished the checkout itself.
        assert_eq!(
            cancelled.left(&repo("c2", "other", &[change("M", "x")], 0)),
            None
        );
    }

    #[test]
    fn a_cancelled_autostash_or_stash_says_where_the_changes_are() {
        let error = "Checkout failed: Error: Git error: git was stopped while it was updating \
                     the files. Cancelled before it finished\nYour uncommitted changes are kept \
                     in the stash 'CtrlGit autostash before checking out 'other'' (1a2b3c4): Git \
                     error: Cancelled before it finished";
        let stash = autostash_named(error);
        assert_eq!(
            stash,
            Some(ctrlgit_core::ops::AutostashName {
                message: "CtrlGit autostash before checking out 'other'".to_string(),
                id: "1a2b3c4".to_string(),
            })
        );
        let before = repo("c1", "main", &[], 0);
        let after = repo("c1", "main", &[change("M", "dir/a.txt")], 1);
        assert_eq!(
            half_done(&before, stash.as_ref()).left(&after).as_deref(),
            Some(
                "Checkout cancelled: git had already changed 1 file, which now shows as a change \
                 on 'main'. Your own changes are kept in the stash 'CtrlGit autostash before \
                 checking out 'other'' (1a2b3c4): Discard it and apply the stash to go back to where you \
                 were."
            )
        );
        // Code review 2026-11-25, A8: with the autostash a file listed before is git's now
        // (the stash took the user's change), so it counts as written.
        let before = repo("c1", "main", &[change("M", "a.txt")], 0);
        let after = repo(
            "c1",
            "main",
            &[change("M", "a.txt"), change("?", "many/")],
            1,
        );
        assert_eq!(
            half_done(&before, stash.as_ref()).written(&after),
            ["a.txt", "many/"]
        );
        assert_eq!(half_done(&before, None).written(&after), ["many/"]);
        // What `git stash -u` leaves: a nested repository, a submodule at another commit.
        let leaves = |files: &[FileChange], stashes: usize| {
            let mut state = repo("c1", "main", files, stashes);
            state.working.nested_repositories = vec!["nested/".to_string()];
            state.submodules = vec![ctrlgit_core::types::Submodule {
                path: "sub".to_string(),
                ..Default::default()
            }];
            state
        };
        let before = leaves(&[change("?", "nested/"), change("M", "sub")], 0);
        let after = leaves(
            &[
                change("?", "nested/"),
                change("M", "sub"),
                change("M", "a.txt"),
            ],
            1,
        );
        assert_eq!(
            half_done(&before, stash.as_ref()).written(&after),
            ["a.txt"]
        );
        // Nothing written yet: only where the changes are.
        assert_eq!(
            half_done(&before, stash.as_ref())
                .left(&repo("c1", "main", &[], 1))
                .as_deref(),
            Some(
                "Checkout cancelled: Your own changes are kept in the stash 'CtrlGit autostash \
                 before checking out 'other'' (1a2b3c4)."
            )
        );
        // A stash push stopped while it put the files back: saved, and still in the files.
        let before = repo(
            "c1",
            "main",
            &[change("M", "a.txt"), change("M", "b.txt")],
            0,
        );
        let after = repo("c1", "main", &[change("M", "b.txt")], 1);
        let stopped = HalfDone {
            cancelled: "Stash cancelled".to_string(),
            ..half_done(&before, None)
        };
        assert_eq!(
            stopped.left(&after).as_deref(),
            Some(
                "Stash cancelled: git had already saved your changes in a stash and had not finished \
                 putting the files back. What was saved is whole only in the stash (stash@{0}): in \
                 the files it may be gone, or there in part. Do not drop the stash before you have \
                 applied it."
            )
        );
    }

    #[test]
    fn a_hundred_thousand_files_are_checked_in_one_pass_over_the_lists() {
        // A hash lookup per listed file and folder of it, never paths × list: the time is
        // printed (`--nocapture`), not asserted, as a loaded runner would make it flaky.
        let paths: Vec<String> = (0..100_000)
            .map(|n| format!("d{}/f{n}.txt", n % 1000))
            .collect();
        let staged = Expectation {
            root: "/repo".to_string(),
            kind: Expected::Staged,
            paths: paths.clone(),
            message: String::new(),
        };
        let after = working(
            &[],
            &paths.iter().map(|p| change("M", p)).collect::<Vec<_>>(),
        );
        let started = std::time::Instant::now();
        let message = staged
            .unmet(&after, &HashSet::new())
            .expect("all still listed");
        eprintln!("checked 100 000 files in {:?}", started.elapsed());
        assert!(message.contains("and 99997 more"), "{message}");
        // All staged: the staged list is not looked at, the unstaged one is empty.
        let staged_list = working(&after.unstaged, &[]);
        let started = std::time::Instant::now();
        assert!(staged.unmet(&staged_list, &HashSet::new()).is_none());
        eprintln!("checked an empty list in {:?}", started.elapsed());
        // Another 100 000 files still unstaged, none of them staged by the job.
        let others = working(
            &[],
            &(0..100_000)
                .map(|n| change("M", &format!("e{}/g{n}.txt", n % 1000)))
                .collect::<Vec<_>>(),
        );
        let started = std::time::Instant::now();
        assert!(staged.unmet(&others, &HashSet::new()).is_none());
        eprintln!("checked 100 000 other files in {:?}", started.elapsed());

        // Case 46: what a run of jobs keeps when it starts (once per run, not per job), and
        // the look after a cancel, with 100 000 files listed.
        let listed = RepoState {
            head: Some("c1".to_string()),
            working: others.clone(),
            ..Default::default()
        };
        let started = std::time::Instant::now();
        let before = BeforeWrites::of(&listed);
        eprintln!("kept 100 000 listed files in {:?}", started.elapsed());
        let cancelled = HalfDone {
            root: "/repo".to_string(),
            before,
            cancelled: "Checkout cancelled".to_string(),
            stash: None,
            target: None,
            failed: None,
            note: None,
        };
        let started = std::time::Instant::now();
        assert_eq!(cancelled.left(&listed), None);
        eprintln!(
            "looked at 100 000 files after a cancel in {:?}",
            started.elapsed()
        );
    }
}
