//! Whether Stage, Unstage and Discard did what they said. git can exit 0 and leave a file as it
//! was: a submodule checked out at another commit is left alone by `git restore`, a nested
//! repository by `git clean -fd`, and a change a cache of git missed is not seen at all
//! (docs/reviews/GIT_SEMANTICS_AUDIT.md, 37 and 41). The job leaves what it expects
//! ([`super::JobFollowUp::Expect`]) and the state read by the refresh that follows is compared
//! with it: no git command of its own, a pass over lists already in memory, only after an
//! action.

use std::collections::{HashMap, HashSet};

use ctrlgit_core::types::WorkingState;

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
    /// submodule left at another commit or a nested repository left by a discard is said as
    /// such; anything else as git having done nothing to it.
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
            let (what, its, it) = if one {
                ("is a submodule", "its", "it")
            } else {
                ("are submodules", "their", "them")
            };
            parts.push(format!(
                "{names} {what} at another commit, which Discard leaves alone: Discard Submodule \
                 Changes in {its} sidebar menu puts {it} back at the commit this repository \
                 records"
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
                "Not discarded: 'deps/lib' is a submodule at another commit, which Discard \
                 leaves alone: Discard Submodule Changes in its sidebar menu puts it back at the \
                 commit this repository records"
            )
        );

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
    }
}
