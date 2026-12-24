//! The invariants of `discard_invariants.rs`, on random repositories (phase 3 of
//! `docs/reviews/PIANO_RISTRUTTURAZIONE_PASSI_2_4.md`): a generator of our own, with a seed
//! (`common/random_repos.rs`), builds repositories with nested, broken, bare and embedded
//! repositories, worktrees, submodules moved and hidden, files marked *Assume Unchanged* and
//! *Skip Worktree*, ignored and staged files, folders where files were and files where folders
//! were, whole untracked folders; and runs on each an action with a preview
//! (`ops::working_tree_preview`), with the bin on or off. After each:
//!
//! - against the preview, read as the confirmation reads it: the read changed nothing, every file
//!   whose bytes changed (the `.git` of the repositories in it too) is one the preview names as
//!   lost — but a submodule's tracked file put back to the commit recorded (only when its `HEAD`
//!   had it), and the checkout's autostash, whose preview names nothing: every file it changed
//!   must hold what a ref still reaches (a branch, `HEAD`, a stash of the list); no repository's
//!   file changes or appears, nothing kept changes;
//! - against an oracle that is not the guard, the rows of `git status --untracked-files=all` as
//!   the app lists them (its parser; when git refuses, a `.git` it cannot open in a submodule,
//!   the same without looking into submodules, and a row per gitlink): nothing goes, on disk or
//!   in the index, that the action was not given (the rows, the paths, the submodule, the stash's
//!   files), and the preview names nothing beyond the rows; a discard of unstaged changes leaves
//!   the index as it was; no ref moves and no stash goes (the checkout moves `HEAD`), in the
//!   submodules either, and the commit a submodule was at stays reachable; the app's own list
//!   (`repo::working_status`) has the same rows as git's, but a submodule's;
//! - on the message: a refusal changed nothing; an error alone changed nothing; "done in part"
//!   changed something; the bin took something exactly when the result says so; the
//!   repositories the preview keeps are named; with the bin on, what went is in the bin or in
//!   `HEAD`.
//!
//! On a failure it prints the seed of the case and the smallest case (elements taken out while it
//! still fails) that fails the same way. The classes found and not fixed yet (in the roadmap)
//! are left out by the named filters of [`KNOWN`]; `CTRLGIT_INVARIANT_KNOWN=fail` makes them fail
//! too.
//!
//! Out of the normal run (Matteo's choice, 01/12/2026): `#[ignore]`, run by hand before a release
//! and after any change to the guard or to the discards, `cargo test -p ctrlgit-core --test
//! discard_invariants_generated -- --ignored` (`docs/DEVELOPMENT.md`). Alone it runs
//! [`DEFAULT_CASES`] cases from [`DEFAULT_SEED`]; `CTRLGIT_INVARIANT_CASES` and
//! `CTRLGIT_INVARIANT_SEED` (decimal or `0x…`) run more, or one: the seed a failure prints, with
//! `CTRLGIT_INVARIANT_CASES=1`, and `CTRLGIT_INVARIANT_ONLY` (element ids) for its smallest case.
//! `CTRLGIT_INVARIANT_VERBOSE=1` prints each case's rows, preview and result. A case in four is
//! built in a sparse checkout (`random_repos::Sparse`, code review 2026-12-01b, A2), drawn apart
//! from the rest: `CTRLGIT_INVARIANT_SPARSE=off` gives a seed printed before 2026-12-01b the case
//! it stood for. Half the committed files replaced by a folder with a repository get the
//! repository at their very path instead (`random_repos::Change::BecameRepository`, phase 6 of
//! the restructuring's residues), drawn apart too: `CTRLGIT_INVARIANT_AT_THE_FILE=off` gives a
//! seed printed before 2026-12-07 the case it stood for. Three cases in ten have ignore rules not
//! committed and what they ignore (`random_repos::Rules`), with `CTRLGIT_INVARIANT_RULES=off` for a
//! seed printed before 2026-12-24. The tests of the generator itself
//! build no repository, but the seeds of the classes fixed, and stay in the normal run.

mod common;
#[path = "common/random_repos.rs"]
mod random_repos;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{KeptWhy, WorkingTreeAction, WorkingTreePreview, working_tree_preview};
use ctrlgit_core::types::{FileChange, WorkingState};
use random_repos::{ActionSpec, Built, Case, Element, Kind, Pick, git};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The cases a run without `CTRLGIT_INVARIANT_CASES` makes, some 30 s at most in a debug build: a
/// case starts some 60 git processes (the repository's construction, the oracle, the action, the
/// checks), about 11 s for 100 cases on Linux; each costs far more on macOS, and on Windows (an
/// antivirus looks at every process), so fewer there: the same kinds of repository, fewer of
/// them, every action still tried (the seeds make the actions turn, one in ten cases each, so
/// never fewer than 10). Windows 11 with Defender, 2026-12-02: 15 cases took 59.5 s, about 4 s
/// a case, so 10, and one more for the Hard Reset (phase 2a of the restructuring's residues),
/// which the default seed draws as its eleventh case ([`random_repos::RESET_DRAW`]).
const DEFAULT_CASES: u64 = if cfg!(windows) {
    11
} else if cfg!(target_os = "macos") {
    50
} else {
    100
};
/// The cases of the Linux run, which must reach every action (checked).
const COVERING_CASES: u64 = 100;
/// The seed a run without `CTRLGIT_INVARIANT_SEED` starts from: the same cases on every run.
const DEFAULT_SEED: u64 = 0x5EED_0003;

/// The bin's switch is one for the process: the tests that turn it take turns.
static BIN: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_generated_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create the area");
        Self(ctrlgit_core::git::discover::canonical_path(&dir).expect("canonical"))
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A broken invariant.
#[derive(Debug, Clone)]
struct Violation {
    /// Which invariant, a name that does not change with the case.
    invariant: &'static str,
    /// The path it is about, when there is one.
    path: Option<String>,
    detail: String,
    /// Whether that path was an ignored file before the action (`git ls-files --others
    /// --ignored`, read by the test): what the filters of ignored files look at, never the name.
    ignored: bool,
    /// Whether `target` has a file at that path or at a folder above it (what its checkout
    /// writes).
    target_has: bool,
}

impl Violation {
    fn new(invariant: &'static str, path: Option<&str>, detail: impl Into<String>) -> Self {
        Self {
            invariant,
            path: path.map(str::to_string),
            detail: detail.into(),
            ignored: false,
            target_has: false,
        }
    }
}

/// A class of failure found and left for later: its name, and whether a violation of a case is
/// one of it. Each says why in its comment; the plan has its seed and its smallest case. Each is
/// as narrow as the class: the action, the invariant, the path of the element that makes it.
struct Known {
    name: &'static str,
    matches: fn(&Case, &Violation) -> bool,
}

/// The classes the generator found that stay (the plan's *Fase 3: com'è andata*; phase 4 fixed
/// classes 2, 7, 10 and 11 and took their filters out, the fix of 02/12/2026 classes 1 and 12,
/// phase 5 of the restructuring's residues classes 6, 8 and 9, phase 1c of the 0.34 plan classes
/// 4 and 5: [`the_seeds_of_the_classes_fixed_stay_fixed`]): class 3, git's own behaviour, said
/// by the user guide; and the app's list of a repository at a file's path, which loses nothing
/// and has its item in the roadmap. A run leaves them out, so it fails only on what is new;
/// `CTRLGIT_INVARIANT_KNOWN=fail` counts them as failures.
const KNOWN: &[Known] = &[
    // The checkout of `target` (after the autostash or straight away) writes over an ignored file
    // where `target` has a file, as `git checkout` does: `git stash --include-untracked` does not
    // keep ignored files. Git's behaviour, kept (Matteo, 05/12/2026) and said by the user guide
    // (the checkout with changes, 0.34 phase 1c).
    Known {
        name: "checkout-writes-over-an-ignored-file-the-target-has",
        matches: |case, violation| {
            violation.invariant == "autostash-lost"
                && matches!(case.action, ActionSpec::CheckoutWithAutostash)
                && violation.ignored
                && violation.target_has
        },
    },
    // A committed file replaced by a repository at its very path (phase 6 of the restructuring's
    // residues, the shape it taught the generator): `git status` lists ` T f`, the app's own
    // list, read in process, ` D f` and `?? f/`. Nothing is lost by it (the discards of either
    // row keep the repository: `discard_in_the_way.rs`); the list is not git's. Every row that
    // differs must be one of those, of such a file.
    Known {
        name: "the-apps-list-shows-a-repository-at-a-files-path-as-deleted-and-untracked",
        matches: |case, violation| {
            let paths: Vec<String> = case
                .elements
                .iter()
                .filter(|element| {
                    matches!(
                        element.kind,
                        Kind::Tracked {
                            change: random_repos::Change::BecameRepository,
                            ..
                        }
                    )
                })
                .map(Element::path)
                .collect();
            // The rows are quoted in the detail: every other piece is one.
            let rows: Vec<&str> = violation.detail.split('"').skip(1).step_by(2).collect();
            violation.invariant == "app-list-differs-from-git-status"
                && !rows.is_empty()
                && rows.iter().all(|row| {
                    paths.iter().any(|path| {
                        *row == format!("unstaged T {path} None")
                            || *row == format!("unstaged D {path} None")
                            || *row == format!("unstaged ? {path}/ None")
                    })
                })
        },
    },
];

/// Every file under `root` (its own `.git` aside, but the `.git` of every repository in it)
/// with its content; a link as its target.
fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = path
                .strip_prefix(root)
                .expect("under the root")
                .to_string_lossy()
                .replace('\\', "/");
            if name == ".git" {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_symlink() {
                let target = fs::read_link(&path).unwrap_or_default();
                files.insert(name, target.to_string_lossy().as_bytes().to_vec());
            } else {
                files.insert(name, fs::read(&path).unwrap_or_default());
            }
        }
    }
    files
}

/// The bin's files and their contents (empty when the bin is empty).
fn bin_contents() -> BTreeMap<String, Vec<u8>> {
    let bin = ctrlgit_core::trash::stand_in_folder();
    if bin.is_dir() {
        snapshot(&bin)
    } else {
        BTreeMap::new()
    }
}

/// The index as `ls-files` shows it, the marks of *Assume Unchanged* and *Skip Worktree* too.
fn index(root: &Path) -> String {
    git(root, &["ls-files", "-s", "-v"])
}

/// The list as the app shows it: `git status --porcelain=v1 -z --untracked-files=all` (every
/// untracked file; a folder only for a repository of its own), without the optional locks as the
/// app reads it (a status that writes the index would clear there the Skip Worktree bit of a
/// sparse checkout's file on disk, A2 of the review of 2026-12-01b), read by the app's own parser, a
/// rename one row with its old path. When `git status` refuses (a submodule or an embedded
/// repository whose `.git` is broken: *gitfile does not point to a valid repository*), the same
/// without looking into submodules (`--ignore-submodules=all`), which git still lists, and a row
/// for each gitlink: an oracle that is still not CtrlGit's code. `None` when that fails too, and the action is given
/// no row. The second value says whether git refused the first.
fn list(root: &Path) -> (Option<WorkingState>, bool) {
    let status = |extra: &[&str]| {
        let out = common::git()
            .args([
                "--no-optional-locks",
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
            ])
            .args(extra)
            .current_dir(root)
            .output()
            .expect("run git status");
        out.status
            .success()
            .then(|| ctrlgit_core::git::parse::parse_status(&String::from_utf8_lossy(&out.stdout)))
    };
    match status(&[]) {
        Some(list) => (Some(list), false),
        None => {
            // That hides the gitlinks' rows too: each gitlink of the index or of `HEAD` is given a
            // row, as the app shows one for a submodule it cannot read.
            let mut list = status(&["--ignore-submodules=all"]);
            if let Some(list) = &mut list {
                let gitlinks = git(root, &["ls-files", "-s"])
                    .lines()
                    .chain(git(root, &["ls-tree", "-r", "HEAD"]).lines())
                    .filter(|line| line.starts_with("160000 "))
                    .filter_map(|line| line.split_once('\t').map(|(_, path)| path.to_string()))
                    .collect::<BTreeSet<_>>();
                for path in gitlinks {
                    list.unstaged.push(FileChange {
                        status: "M".to_string(),
                        path,
                        old_path: None,
                    });
                }
            }
            (list, true)
        }
    }
}

/// The paths of the stash *Undo Stash Apply* takes back (its files, its untracked ones), read by
/// git, not by CtrlGit's plan: what the action may touch.
fn stash_paths(root: &Path) -> Vec<String> {
    let out = common::git()
        .args([
            "stash",
            "show",
            "--name-only",
            "--include-untracked",
            "stash@{0}",
        ])
        .current_dir(root)
        .output()
        .expect("run git stash show");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

/// Every path a row of `list` shows: staged, unstaged, in conflict, and the old path of a rename.
fn every_row(list: &WorkingState) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for row in list
        .staged
        .iter()
        .chain(&list.unstaged)
        .chain(&list.conflicts)
    {
        for path in std::iter::once(&row.path).chain(row.old_path.as_ref()) {
            if !all.contains(path) {
                all.push(path.clone());
            }
        }
    }
    all
}

/// Whether `path` is `given` or under it (`given` a folder with or without its `/`; `.` all).
fn covered(path: &str, given: &[String]) -> bool {
    let path = path.trim_end_matches('/');
    given.iter().any(|given| {
        let given = given.trim_end_matches('/');
        given == "." || path == given || path.starts_with(&format!("{given}/"))
    })
}

/// The action resolved against the repository as it is, and what it may touch (independent of
/// the guard): `None` for the autostash, which the stash's objects judge instead.
struct Resolved {
    action: WorkingTreeAction,
    scope: Option<Vec<String>>,
    /// The paths of the list the confirmation would show, for `beyond` (discards only).
    listed: Option<Vec<String>>,
}

fn resolve(case: &Case, built: &Built, list: &WorkingState) -> Resolved {
    let all = every_row(list);
    // The paths the elements picked give a discard of files: their rows, or their folder. The
    // app's *Discard Changes in Folder…* gives the rows under the folder (`expand`); only the core
    // API gives a folder itself, as `DiscardFiles` (back to `HEAD`) does here: no window calls it.
    let given = |rows: &[&FileChange], expand: bool| {
        let folders: Vec<&str> = case
            .elements
            .iter()
            .filter(|element| element.pick == Pick::Folder && !element.folder.is_empty())
            .map(|element| element.folder)
            .collect();
        let mut given: Vec<String> = Vec::new();
        let mut push = |path: String| {
            if !given.contains(&path) {
                given.push(path);
            }
        };
        for row in rows {
            let owner: Option<&Element> = case.elements.iter().find(|e| {
                e.owns(&row.path) || row.old_path.as_deref().is_some_and(|old| e.owns(old))
            });
            if expand && folders.iter().any(|folder| row.path.starts_with(folder)) {
                push(row.path.clone());
                continue;
            }
            match owner {
                Some(element) if element.pick == Pick::Folder && !element.folder.is_empty() => {
                    if !expand {
                        push(element.folder.to_string())
                    }
                }
                // A rename with both of its paths, as a discard of it is given them.
                Some(element) if element.pick != Pick::No => {
                    push(row.path.clone());
                    row.old_path.iter().for_each(|old| push(old.clone()));
                }
                None if case.rest => {
                    push(row.path.clone());
                    row.old_path.iter().for_each(|old| push(old.clone()));
                }
                _ => {}
            }
        }
        given
    };
    let submodule = || {
        built
            .submodule
            .clone()
            .unwrap_or_else(|| "no-submodule".to_string())
    };
    match case.action {
        ActionSpec::DiscardFiles => {
            let rows: Vec<&FileChange> = list
                .staged
                .iter()
                .chain(&list.unstaged)
                .chain(&list.conflicts)
                .collect();
            let paths = given(&rows, false);
            Resolved {
                action: WorkingTreeAction::DiscardFiles(paths.clone()),
                scope: Some(paths.clone()),
                listed: Some(paths),
            }
        }
        ActionSpec::DiscardUnstagedFiles => {
            let paths = given(&list.unstaged.iter().collect::<Vec<_>>(), true);
            Resolved {
                action: WorkingTreeAction::DiscardUnstagedFiles(paths.clone()),
                scope: Some(paths.clone()),
                listed: Some(paths),
            }
        }
        ActionSpec::DiscardUnstagedChanges => {
            let files = list.unstaged.clone();
            let paths: Vec<String> = files
                .iter()
                .flat_map(|file| std::iter::once(&file.path).chain(file.old_path.as_ref()))
                .cloned()
                .collect();
            Resolved {
                action: WorkingTreeAction::DiscardUnstagedChanges(files),
                scope: Some(paths.clone()),
                listed: Some(paths),
            }
        }
        ActionSpec::DiscardAll => Resolved {
            action: WorkingTreeAction::DiscardAll,
            scope: Some(all.clone()),
            listed: Some(all),
        },
        ActionSpec::PutBack => Resolved {
            action: WorkingTreeAction::PutBack {
                target: "target".to_string(),
                paths: built.half_done.clone(),
            },
            scope: Some(built.half_done.clone()),
            listed: None,
        },
        ActionSpec::UndoStashApply => Resolved {
            action: WorkingTreeAction::UndoStashApply,
            scope: Some(stash_paths(&built.root)),
            listed: None,
        },
        ActionSpec::Restore {
            rev,
            remove_if_absent,
        } => Resolved {
            action: WorkingTreeAction::Restore {
                rev: rev.name().to_string(),
                paths: built.restore_paths.clone(),
                remove_if_absent,
            },
            scope: Some(built.restore_paths.clone()),
            listed: None,
        },
        ActionSpec::CheckoutWithAutostash => Resolved {
            action: WorkingTreeAction::CheckoutWithAutostash,
            scope: None,
            listed: None,
        },
        ActionSpec::DiscardSubmodule { remove_untracked } => Resolved {
            action: WorkingTreeAction::DiscardSubmodule {
                path: submodule(),
                remove_untracked,
            },
            scope: Some(vec![submodule()]),
            listed: None,
        },
        ActionSpec::Deinit { force } => Resolved {
            action: WorkingTreeAction::Deinit {
                path: submodule(),
                force,
            },
            scope: Some(vec![submodule()]),
            listed: None,
        },
        // The whole working tree: what goes that no row shows (an ignored file where the commit
        // has a file, a local change of a file marked Assume Unchanged) is named by the preview,
        // which the invariants hold it to.
        ActionSpec::HardReset { rev } => Resolved {
            action: WorkingTreeAction::HardReset {
                commit: rev.name().to_string(),
            },
            scope: None,
            listed: None,
        },
    }
}

/// What the action said, whatever its type.
#[derive(Debug)]
enum Said {
    /// Done; `binned` when the result says whether the bin took something, `message` when it
    /// has one.
    Done {
        binned: Option<bool>,
        message: Option<String>,
    },
    Partly(String),
    Refused(String),
    Failed(String),
}

impl Said {
    fn of<T>(result: ctrlgit_core::AppResult<T>, done: impl FnOnce(T) -> Said) -> Said {
        match result {
            Ok(value) => done(value),
            Err(AppError::PartlyDone(message)) => Said::Partly(message),
            Err(AppError::Refused(message)) => Said::Refused(message),
            Err(other) => Said::Failed(other.to_string()),
        }
    }

    fn message(&self) -> Option<&str> {
        match self {
            Said::Done { message, .. } => message.as_deref(),
            Said::Partly(message) | Said::Refused(message) | Said::Failed(message) => Some(message),
        }
    }
}

fn plain(binned: Option<bool>) -> Said {
    Said::Done {
        binned,
        message: None,
    }
}

fn run_action(root: &Path, action: &WorkingTreeAction, shown: &WorkingTreePreview) -> Said {
    let root_str = root.to_str().expect("UTF-8");
    match action {
        WorkingTreeAction::LeaveOperation { .. } => {
            unreachable!("generated in leaving_an_operation.rs")
        }
        WorkingTreeAction::DiscardFiles(paths) => Said::of(
            ctrlgit_core::ops::discard_files_asked(root_str, paths, shown),
            |()| plain(None),
        ),
        WorkingTreeAction::DiscardUnstagedFiles(paths) => Said::of(
            ctrlgit_core::ops::discard_unstaged_files_asked(root_str, paths, shown),
            |done| plain(Some(done.binned)),
        ),
        WorkingTreeAction::DiscardUnstagedChanges(files) => Said::of(
            ctrlgit_core::ops::discard_unstaged_changes_asked(root_str, files, shown),
            |done| plain(Some(done.binned)),
        ),
        WorkingTreeAction::DiscardAll => Said::of(
            ctrlgit_core::ops::discard_all_asked(root_str, shown),
            |done| plain(Some(done.binned)),
        ),
        WorkingTreeAction::PutBack { target, paths } => Said::of(
            ctrlgit_core::ops::put_back_half_done(root_str, target, paths),
            |done| Said::Done {
                binned: None,
                message: done.repositories_note,
            },
        ),
        // As the app runs it: the plan its question showed, read again by the action.
        WorkingTreeAction::UndoStashApply => Said::of(
            ctrlgit_core::ops::stash_apply_undo_plan(root_str)
                .and_then(|asked| ctrlgit_core::ops::undo_stash_apply_asked(root_str, &asked)),
            |_| plain(None),
        ),
        WorkingTreeAction::Restore {
            rev,
            paths,
            remove_if_absent,
        } => Said::of(
            ctrlgit_core::ops::restore_files_from(root_str, rev, paths, *remove_if_absent),
            |_| plain(None),
        ),
        WorkingTreeAction::CheckoutWithAutostash => Said::of(
            ctrlgit_core::ops::checkout_with_autostash(root_str, "target", || {
                let out = common::git()
                    .args(["checkout", "-q", "target"])
                    .current_dir(root)
                    .output()
                    .map_err(|e| AppError::General(e.to_string()))?;
                if out.status.success() {
                    Ok(())
                } else {
                    Err(AppError::GitError(
                        String::from_utf8_lossy(&out.stderr).to_string(),
                    ))
                }
            }),
            |((), message)| Said::Done {
                binned: None,
                message,
            },
        ),
        WorkingTreeAction::DiscardSubmodule {
            path,
            remove_untracked,
        } => {
            let shown = match ctrlgit_core::ops::submodule_discard_preview(root_str, path) {
                Ok(shown) => shown,
                Err(error) => return Said::of::<()>(Err(error), |()| plain(None)),
            };
            Said::of(
                ctrlgit_core::ops::discard_submodule_changes(
                    root_str,
                    path,
                    &shown,
                    *remove_untracked,
                ),
                |done| plain(Some(done.binned)),
            )
        }
        WorkingTreeAction::Deinit { path, force } => Said::of(
            ctrlgit_core::ops::deinit_submodule(root_str, path, *force),
            |()| plain(None),
        ),
        // As the question of phase 2b will run it: the preview it showed, read again.
        WorkingTreeAction::HardReset { commit } => Said::of(
            ctrlgit_core::ops::hard_reset_asked(root_str, commit, shown),
            |done| plain(Some(done.binned)),
        ),
    }
}

/// A submodule or an embedded repository, as it was before the action.
struct Gitlink {
    path: String,
    /// Its `HEAD` before the action.
    head: Option<String>,
    /// The commits the parent records for it, in `HEAD` and in the index.
    recorded: Vec<String>,
    /// Its Git directory (in the parent's `.git/modules` for a submodule) and its refs, when git
    /// can open it.
    git_dir: Option<(PathBuf, Refs)>,
}

fn rev_parse(dir: &Path, rev: &str) -> Option<String> {
    let out = common::git()
        .args(["rev-parse", "--verify", "-q", rev])
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The content of `path` in `commit` of the repository at `dir`, `None` when it has none.
fn committed(dir: &Path, commit: &str, path: &str) -> Option<Vec<u8>> {
    let out = common::git()
        .args(["cat-file", "blob", &format!("{commit}:{path}")])
        .current_dir(dir)
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

fn gitlinks(root: &Path, built: &Built) -> Vec<Gitlink> {
    built
        .gitlinks
        .iter()
        .map(|path| {
            let mut recorded = Vec::new();
            for line in [
                git(root, &["ls-tree", "HEAD", "--", path]),
                git(root, &["ls-files", "-s", "--", path]),
            ] {
                if let Some(hash) = line
                    .split_whitespace()
                    .find(|word| word.len() >= 40 && word.chars().all(|c| c.is_ascii_hexdigit()))
                {
                    recorded.push(hash.to_string());
                }
            }
            let head = rev_parse(&root.join(path), "HEAD");
            // Only a repository of its own: a broken `.git` makes git find the parent.
            let git_dir = head
                .as_ref()
                .and_then(|_| git_dir_of(&root.join(path)))
                .filter(|dir| dir != &root.join(".git"))
                .map(|dir| {
                    let refs = refs(&dir);
                    (dir, refs)
                });
            Gitlink {
                path: path.clone(),
                head,
                recorded,
                git_dir,
            }
        })
        .collect()
}

/// Whether the content of `path`, inside a gitlink, went from `before` to `after` by a checkout
/// of the commit recorded that cost nothing of the user's: what it held was what its `HEAD` had
/// (a commit keeps it), and what it holds is what a recorded commit has.
fn put_back_to_recorded(
    root: &Path,
    links: &[Gitlink],
    path: &str,
    before: &[u8],
    after: Option<&Vec<u8>>,
) -> bool {
    links.iter().any(|link| {
        let Some(inside) = path.strip_prefix(&format!("{}/", link.path)) else {
            return false;
        };
        if inside == ".git" || inside.starts_with(".git/") {
            return false;
        }
        let dir = root.join(&link.path);
        let kept_by_head = link
            .head
            .as_deref()
            .is_some_and(|head| committed(&dir, head, inside).as_deref() == Some(before));
        kept_by_head
            && link
                .recorded
                .iter()
                .any(|recorded| committed(&dir, recorded, inside).as_ref() == after)
    })
}

/// Whether `path`, in a submodule, is its `.git` link or a file of its HEAD as it was: a file its
/// clone in the Git directory still holds when `deinit` deletes it (code review 2026-12-01b, M2:
/// `deinit` puts in the bin only what neither a commit nor the clone holds).
fn kept_by_its_clone(links: &[Gitlink], path: &str, before: &[u8]) -> bool {
    links.iter().any(|link| {
        let Some(inside) = path.strip_prefix(&format!("{}/", link.path)) else {
            return false;
        };
        if inside == ".git" {
            return true;
        }
        let (Some((git_dir, _)), Some(head)) = (&link.git_dir, &link.head) else {
            return false;
        };
        let out = common::git()
            .arg(format!("--git-dir={}", git_dir.display()))
            .args(["cat-file", "blob", &format!("{head}:{inside}")])
            .output();
        out.is_ok_and(|out| out.status.success() && out.stdout == before)
    })
}

/// The hash git gives `content` as a blob (nothing written).
fn blob_hash(root: &Path, content: &[u8]) -> String {
    use std::io::Write;
    let mut hashing = common::git()
        .args(["hash-object", "--stdin"])
        .current_dir(root)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("start git hash-object");
    hashing
        .stdin
        .take()
        .expect("stdin")
        .write_all(content)
        .expect("send the content");
    let out = hashing.wait_with_output().expect("git hash-object");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Every object a ref of the repository at `root` reaches (branches, tags, `HEAD`, and every
/// stash of the list with its index and untracked parents), by hash: what the user can still
/// get back. A dropped stash's objects are still in the object database, unreachable: not here
/// (counter-review of phase 3).
fn reachable_objects(root: &Path) -> HashSet<String> {
    let stashes = git(root, &["stash", "list", "--format=%H"]);
    let mut args = vec!["rev-list", "--objects", "--all"];
    args.extend(stashes.lines());
    git(root, &args)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

/// The index as `ls-files -s` shows it, by path and stage: what is staged.
fn staged(root: &Path) -> BTreeMap<(String, String), String> {
    git(root, &["ls-files", "-s"])
        .lines()
        .filter_map(|line| {
            let (meta, path) = line.split_once('\t')?;
            let stage = meta.split_whitespace().nth(2)?.to_string();
            Some(((path.to_string(), stage), meta.to_string()))
        })
        .collect()
}

/// The refs of a repository (`git_dir` its Git directory): every ref but the stash's, `HEAD`
/// (the branch it names, or its commit), and the stashes of the list, newest first.
#[derive(Debug, PartialEq, Eq)]
struct Refs {
    refs: BTreeMap<String, String>,
    head: String,
    stashes: Vec<String>,
}

fn refs(git_dir: &Path) -> Refs {
    let dir = format!("--git-dir={}", git_dir.display());
    let refs = git(
        git_dir,
        &[&dir, "for-each-ref", "--format=%(refname) %(objectname)"],
    )
    .lines()
    .filter_map(|line| line.split_once(' '))
    .filter(|(name, _)| *name != "refs/stash")
    .map(|(name, id)| (name.to_string(), id.to_string()))
    .collect();
    let head = common::git()
        .args([dir.as_str(), "symbolic-ref", "-q", "HEAD"])
        .current_dir(git_dir)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_else(|| {
            git(git_dir, &[&dir, "rev-parse", "HEAD"])
                .trim()
                .to_string()
        });
    let stashes = git(git_dir, &[&dir, "stash", "list", "--format=%H"])
        .lines()
        .map(str::to_string)
        .collect();
    Refs {
        refs,
        head,
        stashes,
    }
}

/// The Git directory of the repository at `dir`, when git can open it.
fn git_dir_of(dir: &Path) -> Option<PathBuf> {
    let out = common::git()
        .args(["rev-parse", "--absolute-git-dir"])
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}

/// How the case went, for the run's numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ran {
    /// The preview could not be read: the action is not run (its confirmation would not start).
    PreviewError,
    Refused,
    Done,
    Partly,
    Failed,
}

struct Outcome {
    ran: Ran,
    /// Whether `git status` refused to list the repository (the app's own read stood in).
    git_refused: bool,
    /// Whether no list could be read at all.
    no_list: bool,
    violations: Vec<Violation>,
}

const REPOSITORY_KINDS: [KeptWhy; 5] = [
    KeptWhy::Repository,
    KeptWhy::Worktree,
    KeptWhy::BrokenRepository,
    KeptWhy::BareRepository,
    KeptWhy::InTheWayRepository,
];

/// Builds `case`, runs its action and checks every invariant.
fn run_case(case: &Case) -> Outcome {
    let area = Area::new(&format!("{:x}", case.seed));
    let built = random_repos::build(case, &area.0);
    let root = built.root.clone();
    let root_str = root.to_str().expect("UTF-8").to_string();
    ctrlgit_core::trash::set_discard_to_trash(case.bin);
    let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());

    let (listed, git_refused) = list(&root);
    let no_list = listed.is_none();
    let list = listed.unwrap_or_default();
    let mut violations = Vec::new();
    // The list the app shows is the list git shows, but for the rows of submodules and embedded
    // repositories, which the app reads in its own way (work inside a submodule, `ignore = all`).
    // The app reads the machine's configuration: with `status.showUntrackedFiles=no` there it
    // lists no untracked file, as asked, and the two lists can't be compared.
    if !git_refused
        && !untracked_files_hidden(&root)
        && let Ok(text) = ctrlgit_core::repo::working_status(&root_str)
    {
        let gitlink_row = |path: &str| {
            case.elements.iter().any(|element| {
                matches!(element.kind, Kind::Submodule { .. } | Kind::Embedded { .. })
                    && element.owned().iter().any(|owned| owned == path)
            })
        };
        let rows = |state: &WorkingState| -> BTreeSet<String> {
            let tagged = |kind: &str, rows: &[FileChange]| -> Vec<String> {
                rows.iter()
                    .filter(|row| !gitlink_row(&row.path))
                    .map(|row| format!("{kind} {} {} {:?}", row.status, row.path, row.old_path))
                    .collect()
            };
            tagged("staged", &state.staged)
                .into_iter()
                .chain(tagged("unstaged", &state.unstaged))
                .chain(tagged("conflict", &state.conflicts))
                .collect()
        };
        let app = rows(&ctrlgit_core::git::parse::parse_status(&text));
        let git_rows = rows(&list);
        if app != git_rows {
            let only_git: Vec<&String> = git_rows.difference(&app).collect();
            let only_app: Vec<&String> = app.difference(&git_rows).collect();
            violations.push(Violation::new(
                "app-list-differs-from-git-status",
                only_git
                    .first()
                    .or(only_app.first())
                    .and_then(|row| row.split(' ').nth(2)),
                format!("only in git status: {only_git:?}; only in the app's list: {only_app:?}"),
            ));
        }
    }
    let resolved = resolve(case, &built, &list);
    let links = gitlinks(&root, &built);
    let head = rev_parse(&root, "HEAD").expect("a HEAD");
    // The commit a Hard Reset goes to, read before it.
    let reset_to = match &resolved.action {
        WorkingTreeAction::HardReset { commit } => {
            Some(rev_parse(&root, &format!("{commit}^{{commit}}")).expect("a commit"))
        }
        _ => None,
    };
    let before = snapshot(&root);
    let index_before = index(&root);
    let staged_before = staged(&root);
    let refs_before = refs(&root.join(".git"));
    // What git has, by path, to tell what stands in its way.
    let paths_in = |rev: &str| -> HashSet<String> {
        common::git()
            .args(["ls-tree", "-r", "-z", "--name-only", rev])
            .current_dir(&root)
            .output()
            .map(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .split('\0')
                    .filter(|path| !path.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let in_target = paths_in("target");
    let ignored: HashSet<String> = git(
        &root,
        &[
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
        ],
    )
    .split('\0')
    .filter(|path| !path.is_empty())
    .map(str::to_string)
    .collect();
    let mut fail = |invariant: &'static str, path: Option<&str>, detail: String| {
        violations.push(Violation::new(invariant, path, detail));
    };

    // The preview changes nothing.
    let preview = working_tree_preview(&root_str, &resolved.action);
    if snapshot(&root) != before || index(&root) != index_before || !bin_contents().is_empty() {
        fail(
            "preview-changed-something",
            None,
            format!("the preview of {:?} changed something", resolved.action),
        );
    }
    let preview = match preview {
        Ok(preview) => preview,
        Err(error) => {
            // A read that fails: the confirmation shows the error and runs nothing.
            let _ = error;
            return Outcome {
                ran: Ran::PreviewError,
                git_refused,
                no_list,
                violations,
            };
        }
    };

    // The preview against itself and against the rows.
    // A folder goes to the bin whole (named without its `/`), and is lost by its files.
    for trashed in &preview.to_trash {
        let lost_inside = preview
            .lost
            .iter()
            .any(|lost| lost.starts_with(&format!("{trashed}/")));
        if !case.bin || !(preview.loses(trashed) || lost_inside) {
            fail(
                "to-trash-not-lost",
                Some(trashed),
                format!("to the bin (bin {}) but not lost: {preview:#?}", case.bin),
            );
        }
    }
    for kept in &preview.kept {
        if kept.why == KeptWhy::Submodule {
            continue;
        }
        let folder = kept.path.trim_end_matches('/');
        if let Some(lost) = preview.lost.iter().find(|lost| {
            let lost_trim = lost.trim_end_matches('/');
            lost_trim == folder
                || (kept.path.ends_with('/') && lost.starts_with(&kept.path))
                || (lost.ends_with('/') && folder.starts_with(lost.as_str()))
        }) {
            fail(
                "kept-and-lost",
                Some(&kept.path),
                format!("kept as {:?} and lost as '{lost}'", kept.why),
            );
        }
    }
    for repository in &built.repositories {
        // A path in the repository, or a folder holding it.
        if let Some(lost) = preview.lost.iter().find(|lost| {
            lost.starts_with(repository.as_str())
                || (lost.ends_with('/') && repository.starts_with(lost.as_str()))
        }) {
            fail(
                "repository-named-lost",
                Some(repository),
                format!("'{lost}' is named as lost"),
            );
        }
    }
    if let Some(listed) = &resolved.listed
        && preview.refusal.is_none()
    {
        let beyond = preview.beyond(&root_str, listed);
        if !beyond.is_empty() {
            fail(
                "preview-beyond-the-rows",
                beyond.first().map(String::as_str),
                format!("the preview loses what no row given shows: {beyond:?}"),
            );
        }
    }

    // The action, as its confirmation runs it.
    let said = run_action(&root, &resolved.action, &preview);
    let after = snapshot(&root);
    let index_after = index(&root);
    let bin = bin_contents();
    let ran = match &said {
        Said::Done { .. } => Ran::Done,
        Said::Partly(_) => Ran::Partly,
        Said::Refused(_) => Ran::Refused,
        Said::Failed(_) => Ran::Failed,
    };
    let staged_after = staged(&root);
    let refs_after = refs(&root.join(".git"));
    let changed: Vec<&String> = before
        .iter()
        .filter(|(path, content)| after.get(*path) != Some(content))
        .map(|(path, _)| path)
        .collect();
    // A file put back where there was none (a deleted file restored) is a change too, not a loss.
    let appeared = after.keys().any(|path| !before.contains_key(path));
    let anything_changed =
        !changed.is_empty() || appeared || index_after != index_before || !bin.is_empty();
    if std::env::var_os("CTRLGIT_INVARIANT_VERBOSE").is_some() {
        println!(
            "case {:#x}: {:?}\nrows: {list:?}\npreview: {preview:#?}\nsaid: {said:?}\nchanged: \
             {changed:?}\nbin: {:?}",
            case.seed,
            resolved.action,
            bin.keys().collect::<Vec<_>>()
        );
    }
    let is_autostash = resolved.action == WorkingTreeAction::CheckoutWithAutostash;
    // What the user can still get back after the autostash: the objects a ref reaches.
    let reachable = if is_autostash && !matches!(said, Said::Refused(_)) {
        reachable_objects(&root)
    } else {
        HashSet::new()
    };

    // A refusal changed nothing; so does an action its preview refuses.
    if let Said::Refused(message) = &said
        && anything_changed
    {
        fail(
            "refused-but-changed",
            changed.first().map(|path| path.as_str()),
            format!("refused ({message}) but changed {changed:?}"),
        );
    }
    if let Some(refusal) = &preview.refusal
        && !is_autostash
        && matches!(said, Said::Done { .. } | Said::Partly(_))
    {
        fail(
            "preview-refused-action-ran",
            None,
            format!("the preview refused ({refusal}), the action said {said:?}"),
        );
    }
    if let Said::Failed(message) = &said
        && anything_changed
    {
        fail(
            "failed-but-changed",
            changed.first().map(|path| path.as_str()),
            format!("failed ({message}) after changing {changed:?}"),
        );
    }

    // Every changed file is named lost (or is a submodule put back, or the autostash's), is in
    // what the action was given, is no repository's and no kept path's.
    for path in &changed {
        let before_content = &before[path.as_str()];
        let after_content = after.get(path.as_str());
        let named = preview.loses(path);
        let put_back =
            !named && put_back_to_recorded(&root, &links, path, before_content, after_content);
        // A Hard Reset writes over or deletes what `HEAD` holds, which its commit keeps (the
        // reflog, `ORIG_HEAD`): nothing of the user's is lost there.
        let in_head = reset_to.is_some()
            && !named
            && committed(&root, &head, path).as_ref() == Some(before_content);
        if !named && !put_back && !is_autostash && !in_head {
            fail(
                "lost-not-named",
                Some(path),
                format!(
                    "'{path}' changed ({}), not named as lost",
                    if after_content.is_some() {
                        "rewritten"
                    } else {
                        "gone"
                    }
                ),
            );
        }
        // An ignored file where git puts back a folder of a path given (a committed folder the
        // user replaced with an ignored file): git writes the path given there, and so the
        // action reaches it; with the bin on it goes there first. No list shows it: the preview
        // must say it is ignored (class 9, Matteo's answer of 05/12/2026), which the
        // confirmation's note names.
        let in_the_way_of_given = |scope: &[String]| {
            let under = format!("{path}/");
            ignored.contains(path.as_str()) && scope.iter().any(|given| given.starts_with(&under))
        };
        if let Some(scope) = &resolved.scope
            && !covered(path, scope)
        {
            if !in_the_way_of_given(scope) {
                fail(
                    "beyond-what-it-was-given",
                    Some(path),
                    format!("'{path}' changed, not under anything given: {scope:?}"),
                );
            } else if !preview.aside_ignored.contains(path) {
                fail(
                    "ignored-in-gits-way-not-said",
                    Some(path),
                    format!(
                        "'{path}' is an ignored file where git puts back a folder given, and \
                         the preview does not say it is ignored: {:?}",
                        preview.aside_ignored
                    ),
                );
            }
        }
        if let Some(repository) = built
            .repositories
            .iter()
            .find(|repository| path.starts_with(repository.as_str()))
        {
            fail(
                "repository-changed",
                Some(path),
                format!("'{path}' of the repository '{repository}' changed"),
            );
        }
        if let Some(kept) = preview.kept.iter().find(|kept| {
            kept.why != KeptWhy::Submodule
                && (path.as_str() == kept.path.trim_end_matches('/')
                    || (kept.path.ends_with('/') && path.starts_with(kept.path.as_str())))
        }) {
            fail(
                "kept-changed",
                Some(path),
                format!("'{path}' changed, kept as {:?}", kept.why),
            );
        }
        if is_autostash
            && !matches!(said, Said::Refused(_))
            && !reachable.contains(&blob_hash(&root, before_content))
        {
            fail(
                "autostash-lost",
                Some(path),
                format!("'{path}' changed and no ref reaches what it held: {said:?}"),
            );
        }
    }
    // No tracked file goes missing and hidden (code review 2026-12-01b, A2): a file of the index
    // that was on disk and that git took for an ordinary one (no Skip Worktree in its view) is
    // not gone after the action with git's view marking it Skip Worktree, which no list shows.
    // The checkout of `target` applies the sparse checkout's patterns, as git's does, and so does
    // a Hard Reset (Git 2.56: a file outside the patterns found on disk is deleted and marked
    // again, its changes with it, which its preview names as lost and the bin takes).
    if !is_autostash && reset_to.is_none() {
        let marks = |index: &str| -> BTreeMap<String, char> {
            index
                .lines()
                .filter_map(|line| {
                    let (meta, path) = line.split_once('\t')?;
                    Some((path.to_string(), meta.chars().next()?))
                })
                .collect()
        };
        let (marks_before, marks_after) = (marks(&index_before), marks(&index_after));
        for (path, mark) in &marks_after {
            if mark.eq_ignore_ascii_case(&'s')
                && marks_before
                    .get(path)
                    .is_some_and(|before| before.eq_ignore_ascii_case(&'h'))
                && before.contains_key(path)
                && !after.contains_key(path)
            {
                fail(
                    "tracked-file-hidden",
                    Some(path),
                    format!(
                        "'{path}' was on disk and listed as any file; it is gone and marked Skip \
                         Worktree, which no list shows: {said:?}"
                    ),
                );
            }
        }
    }

    // Nothing appears in a repository either (a lock left, a file written into it).
    for path in after.keys().filter(|path| !before.contains_key(*path)) {
        if let Some(repository) = built
            .repositories
            .iter()
            .find(|repository| path.starts_with(repository.as_str()))
        {
            fail(
                "repository-changed",
                Some(path),
                format!("'{path}' appeared in the repository '{repository}'"),
            );
        }
    }

    // The index: a discard of unstaged changes leaves what is staged as it is; no action changes
    // an entry of what it was not given.
    let index_changes: Vec<&(String, String)> = staged_before
        .keys()
        .chain(staged_after.keys())
        .filter(|key| staged_before.get(*key) != staged_after.get(*key))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let unstaged_only = matches!(
        resolved.action,
        WorkingTreeAction::DiscardUnstagedFiles(_) | WorkingTreeAction::DiscardUnstagedChanges(_)
    );
    for (path, stage) in &index_changes {
        if unstaged_only {
            fail(
                "staged-work-changed",
                Some(path),
                format!(
                    "'{path}' (stage {stage}) changed in the index: {:?} → {:?}",
                    staged_before.get(&(path.clone(), stage.clone())),
                    staged_after.get(&(path.clone(), stage.clone()))
                ),
            );
        }
        if let Some(scope) = &resolved.scope
            && !covered(path, scope)
        {
            fail(
                "index-beyond-what-it-was-given",
                Some(path),
                format!("'{path}' changed in the index, not under anything given: {scope:?}"),
            );
        }
    }

    // The refs: no action moves a branch or drops a stash; the checkout moves `HEAD` and may
    // add the stash its changes stayed in.
    // A Hard Reset that ran moves the branch `HEAD` names (or `HEAD`) to its commit, and nothing
    // else.
    let refs_kept = if is_autostash && !matches!(said, Said::Refused(_)) {
        refs_after.refs == refs_before.refs
            && refs_after.stashes.ends_with(&refs_before.stashes)
            && (refs_after.head == refs_before.head || refs_after.head == "refs/heads/target")
    } else if let Some(commit) = reset_to
        .as_ref()
        .filter(|_| matches!(said, Said::Done { .. } | Said::Partly(_)))
    {
        let mut expected = refs_before.refs.clone();
        if let Some(branch) = expected.get_mut(&refs_before.head) {
            *branch = commit.clone();
        }
        refs_after.refs == expected
            && refs_after.stashes == refs_before.stashes
            && (refs_after.head == refs_before.head
                || (!refs_before.head.starts_with("refs/") && refs_after.head == *commit))
    } else {
        refs_after == refs_before
    };
    if !refs_kept {
        fail(
            "refs-changed",
            None,
            format!("before {refs_before:?}, after {refs_after:?}"),
        );
    }
    // A submodule's or an embedded repository's refs stay, and the commit its `HEAD` was at
    // stays reachable: going back to the commit recorded leaves a commit on no branch to the
    // reflog. *Discard Submodule Changes* says so in its own question (`unreachable_commits`).
    for link in &links {
        let (Some(head_before), Some((git_dir, refs_before))) = (&link.head, &link.git_dir) else {
            continue;
        };
        // No action deletes a submodule's repository (`deinit` keeps `.git/modules`): with it go
        // its branches, its stashes, its commits on no branch.
        if !git_dir.exists() {
            fail(
                "submodule-git-dir-gone",
                Some(&link.path),
                format!("{} is gone: {said:?}", git_dir.display()),
            );
            continue;
        }
        let refs_now = refs(git_dir);
        if refs_now.refs != refs_before.refs || refs_now.stashes != refs_before.stashes {
            fail(
                "submodule-refs-changed",
                Some(&link.path),
                format!("before {refs_before:?}, after {refs_now:?}"),
            );
        }
        let own = matches!(
            &resolved.action,
            WorkingTreeAction::DiscardSubmodule { path, .. } if *path == link.path
        );
        let dir = format!("--git-dir={}", git_dir.display());
        let reached = git(git_dir, &[&dir, "rev-list", "--all"])
            .lines()
            .any(|commit| commit == head_before);
        if !reached && !own {
            fail(
                "submodule-commit-left",
                Some(&link.path),
                format!("its commit {head_before} is reached by no ref now: {said:?}"),
            );
        }
    }
    for (file, content) in &built.outside {
        if fs::read(file).ok().as_ref() != Some(content) {
            fail(
                "outside-changed",
                None,
                format!("{} outside the repository changed", file.display()),
            );
        }
    }

    // The bin: used only when on, said when used; with it on, what went is there or in a commit.
    let binned = !bin.is_empty();
    if binned && !case.bin {
        fail(
            "bin-used-while-off",
            None,
            format!("{:?}", bin.keys().collect::<Vec<_>>()),
        );
    }
    let bin_name = ctrlgit_core::trash::bin_name();
    let says_bin = match &said {
        Said::Done { binned, .. } => *binned,
        Said::Partly(message) => Some(message.contains(&format!("in the {bin_name}"))),
        _ => None,
    };
    if let Some(says) = says_bin
        && says != binned
    {
        fail(
            "bin-not-said",
            None,
            format!("the bin took {:?}; the result says {said:?}", bin.keys()),
        );
    }
    let uses_bin = !matches!(
        resolved.action,
        WorkingTreeAction::PutBack { .. } | WorkingTreeAction::CheckoutWithAutostash
    );
    if case.bin && uses_bin && !matches!(said, Said::Refused(_)) {
        let in_bin: HashSet<&Vec<u8>> = bin.values().collect();
        for path in &changed {
            let content = &before[path.as_str()];
            if in_bin.contains(content)
                || committed(&root, &head, path).as_ref() == Some(content)
                || put_back_to_recorded(&root, &links, path, content, after.get(path.as_str()))
                || kept_by_its_clone(&links, path, content)
                || built
                    .repositories
                    .iter()
                    .any(|repository| path.starts_with(repository.as_str()))
            {
                continue;
            }
            fail(
                "not-in-the-bin",
                Some(path),
                format!("'{path}' went with the bin on, and is neither in the bin nor in HEAD"),
            );
        }
    }

    // The repositories the preview keeps are named by the message of a discard that ran.
    let names_repositories = matches!(
        resolved.action,
        WorkingTreeAction::DiscardFiles(_)
            | WorkingTreeAction::DiscardUnstagedFiles(_)
            | WorkingTreeAction::DiscardUnstagedChanges(_)
            | WorkingTreeAction::DiscardAll
            | WorkingTreeAction::PutBack { .. }
    );
    // A long list is said as its first names "and N more" (never "and 1 more"): those not named
    // must be counted by it (decided in the 0.34 plan, phase 1c; seed 0xdfa74a250c4279c1).
    if names_repositories && matches!(said, Said::Done { .. } | Said::Partly(_)) {
        let message = said.message().unwrap_or_default();
        let unnamed: Vec<&ctrlgit_core::ops::KeptPath> = preview
            .kept
            .iter()
            .filter(|kept| {
                REPOSITORY_KINDS.contains(&kept.why)
                    && !message.contains(&format!("'{}'", kept.path))
            })
            .collect();
        // Only the tail of a sentence that names a kept repository counts, never one of a list
        // of files elsewhere in the message.
        let named_repository = |sentence: &str| {
            preview.kept.iter().any(|kept| {
                REPOSITORY_KINDS.contains(&kept.why)
                    && sentence.contains(&format!("'{}'", kept.path))
            })
        };
        let counted: usize = message
            .split(['\n', ';'])
            .flat_map(|line| line.split(". "))
            .filter(|sentence| named_repository(sentence))
            .flat_map(|sentence| {
                sentence
                    .match_indices(" and ")
                    .filter_map(move |(at, and)| {
                        let rest = &sentence[at + and.len()..];
                        let (number, after) = rest.split_once(' ')?;
                        after
                            .starts_with("more")
                            .then(|| number.parse::<usize>().ok())
                            .flatten()
                            .filter(|count| *count >= 2)
                    })
            })
            .sum();
        if unnamed.len() > counted {
            for kept in unnamed {
                fail(
                    "kept-repository-not-said",
                    Some(&kept.path),
                    format!(
                        "'{}' kept as {:?}, not named nor counted by: {said:?}",
                        kept.path, kept.why
                    ),
                );
            }
        }
    }
    if let Said::Partly(message) = &said
        && !anything_changed
    {
        fail(
            "partly-but-nothing-changed",
            None,
            format!("said done in part, nothing changed: {message}"),
        );
    }

    let above = |path: &str| -> Vec<String> {
        path.match_indices('/')
            .map(|(at, _)| path[..at].to_string())
            .collect()
    };
    for violation in &mut violations {
        let Some(path) = violation.path.clone() else {
            continue;
        };
        let path = path.trim_end_matches('/').to_string();
        violation.ignored = ignored.contains(&path);
        violation.target_has = std::iter::once(path.clone())
            .chain(above(&path))
            .any(|path| in_target.contains(&path));
    }
    Outcome {
        ran,
        git_refused,
        no_list,
        violations,
    }
}

/// Whether the machine's git configuration (read as the app reads it, not isolated) hides the
/// untracked files from the list: `status.showUntrackedFiles=no`.
fn untracked_files_hidden(root: &Path) -> bool {
    std::process::Command::new("git")
        .args(["config", "--get", "status.showUntrackedFiles"])
        .current_dir(root)
        .output()
        .is_ok_and(|out| {
            matches!(
                String::from_utf8_lossy(&out.stdout).trim(),
                "no" | "false" | "off" | "0"
            )
        })
}

/// [`run_case`], a panic (a fixture's git failing, the app's code) caught and said as a
/// violation, so the run goes on and the report gives the case's seed.
fn run_case_caught(case: &Case) -> Outcome {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_case(case))).unwrap_or_else(
        |panic| {
            let why = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|why| why.to_string()))
                .unwrap_or_default();
            Outcome {
                ran: Ran::Failed,
                git_refused: false,
                no_list: false,
                violations: vec![Violation::new("panicked", None, why)],
            }
        },
    )
}

/// The case of `seed`, with only the elements `CTRLGIT_INVARIANT_ONLY` names (their ids,
/// separated by commas) when it is set: the smallest case a report printed, run again.
fn case_of(seed: u64) -> Case {
    let mut case = Case::generate(seed);
    if let Ok(only) = std::env::var("CTRLGIT_INVARIANT_ONLY") {
        let ids: Vec<usize> = only
            .split(',')
            .filter(|id| !id.trim().is_empty())
            .map(|id| {
                id.trim()
                    .parse()
                    .unwrap_or_else(|_| panic!("CTRLGIT_INVARIANT_ONLY={only}"))
            })
            .collect();
        case.elements.retain(|element| ids.contains(&element.id));
    }
    case
}

fn known(case: &Case, violation: &Violation) -> Option<&'static str> {
    KNOWN
        .iter()
        .find(|known| (known.matches)(case, violation))
        .map(|known| known.name)
}

/// The violations of `case` no known class explains (all of them with `report_known`).
fn unexplained(case: &Case, outcome: &Outcome, report_known: bool) -> Vec<Violation> {
    outcome
        .violations
        .iter()
        .filter(|violation| report_known || known(case, violation).is_none())
        .cloned()
        .collect()
}

/// Takes elements out of `case` one at a time while `fails` still holds, until none can go.
fn minimize(case: &Case, fails: impl Fn(&Case) -> bool) -> Case {
    let mut smallest = case.clone();
    loop {
        let mut smaller = None;
        for at in 0..smallest.elements.len() {
            let mut trial = smallest.clone();
            trial.elements.remove(at);
            if fails(&trial) {
                smaller = Some(trial);
                break;
            }
        }
        match smaller {
            Some(trial) => smallest = trial,
            None => return smallest,
        }
    }
}

fn env_number(name: &str) -> Option<u64> {
    let value = std::env::var(name).ok()?;
    let value = value.trim();
    let parsed = match value.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => value.parse(),
    };
    Some(parsed.unwrap_or_else(|_| panic!("{name}={value}: not a number")))
}

#[derive(Default)]
struct Tally {
    by_action: BTreeMap<&'static str, BTreeMap<String, u32>>,
    known: BTreeMap<&'static str, u32>,
    bins: [u32; 2],
    git_refused: u32,
    no_list: u32,
}

/// Random repositories, every action with a preview, the bin on and off: nothing goes that the
/// preview did not name or that the action was not given, and the message says what happened.
#[test]
#[ignore = "by hand, before a release and after a change to the guard or the discards: see docs/DEVELOPMENT.md"]
fn generated_repositories_lose_only_what_the_preview_names() {
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let seed = env_number("CTRLGIT_INVARIANT_SEED").unwrap_or(DEFAULT_SEED);
    let cases = env_number("CTRLGIT_INVARIANT_CASES").unwrap_or(DEFAULT_CASES);
    let report_known = std::env::var("CTRLGIT_INVARIANT_KNOWN").is_ok_and(|v| v == "fail");
    let started = Instant::now();
    let mut tally = Tally::default();
    // One failure per invariant, action and known class (none for a new one) is minimized and
    // reported; the others are counted.
    type Key = (Option<&'static str>, &'static str, &'static str);
    let mut failures: BTreeMap<Key, (Case, Vec<Violation>, u32)> = BTreeMap::new();
    for index in 0..cases {
        let case = case_of(random_repos::case_seed(seed, index));
        let outcome = run_case_caught(&case);
        *tally
            .by_action
            .entry(case.action.name())
            .or_default()
            .entry(format!("{:?}", outcome.ran))
            .or_default() += 1;
        tally.bins[usize::from(case.bin)] += 1;
        tally.no_list += u32::from(outcome.no_list);
        tally.git_refused += u32::from(outcome.git_refused);
        for violation in &outcome.violations {
            if let Some(name) = known(&case, violation) {
                *tally.known.entry(name).or_default() += 1;
            }
        }
        let left = unexplained(&case, &outcome, report_known);
        let keys: BTreeSet<Key> = left
            .iter()
            .map(|violation| {
                (
                    known(&case, violation),
                    violation.invariant,
                    case.action.name(),
                )
            })
            .collect();
        for key in keys {
            failures
                .entry(key)
                .and_modify(|(_, _, count)| *count += 1)
                .or_insert_with(|| (case.clone(), left.clone(), 1));
        }
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
    let elapsed = started.elapsed();
    println!(
        "{cases} cases from seed {seed:#x} in {elapsed:.1?} (bin off {}, on {}; git status \
         refused {}, no list {})",
        tally.bins[0], tally.bins[1], tally.git_refused, tally.no_list
    );
    for (action, ran) in &tally.by_action {
        println!("  {action}: {ran:?}");
    }
    for (name, count) in &tally.known {
        println!("  known class {name}: {count} violations");
    }

    let mut report = Vec::new();
    for ((class, invariant, action), (case, violations, count)) in &failures {
        let (class, invariant) = (*class, *invariant);
        let same = |trial: &Case, violation: &Violation| {
            violation.invariant == invariant && known(trial, violation) == class
        };
        let smallest = minimize(case, |trial| {
            unexplained(trial, &run_case_caught(trial), report_known)
                .iter()
                .any(|violation| same(trial, violation))
        });
        let outcome = run_case_caught(&smallest);
        let ids: Vec<String> = smallest
            .elements
            .iter()
            .map(|element| element.id.to_string())
            .collect();
        let first = violations
            .iter()
            .find(|violation| same(case, violation))
            .expect("the violation");
        report.push(format!(
            "{invariant} in {action}{}, {count} case(s); first: seed {:#x} \
             (CTRLGIT_INVARIANT_SEED={:#x} CTRLGIT_INVARIANT_CASES=1)\n  {}: {}\n  smallest \
             case (CTRLGIT_INVARIANT_ONLY={}): {smallest:#?}\n  its violations: {:#?}",
            class.map_or(String::new(), |class| format!(" (known class {class})")),
            case.seed,
            case.seed,
            first.path.as_deref().unwrap_or("-"),
            first.detail,
            ids.join(","),
            outcome.violations
        ));
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
    let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    assert!(report.is_empty(), "{}", report.join("\n\n"));

    // Every platform's default run tries every action (the seeds make them turn); the Linux one,
    // with more cases, sees each run (not refused, its preview read) at least once.
    if seed == DEFAULT_SEED && std::env::var_os("CTRLGIT_INVARIANT_ONLY").is_none() {
        for action in ActionSpec::NAMES {
            let ran = tally.by_action.get(action).cloned().unwrap_or_default();
            assert!(
                cases < 11 || !ran.is_empty(),
                "the default cases never tried {action}"
            );
            assert!(
                cases < COVERING_CASES
                    || ["Done", "Partly"]
                        .iter()
                        .any(|how| ran.get(*how).is_some_and(|count| *count > 0)),
                "the default cases never ran {action}: {ran:?}"
            );
        }
        assert!(
            cases < 10 || tally.bins.iter().all(|count| *count > 0),
            "both bins"
        );
    }
}

/// The generator gives the same case for the same seed, on every run and every platform (the
/// numbers come from the seed alone), and different cases for different seeds.
#[test]
fn the_same_seed_gives_the_same_case() {
    let one = Case::generate(0x1234);
    assert_eq!(one, Case::generate(0x1234));
    assert_eq!(random_repos::case_seed(0x1234, 0), 0x1234);
    let distinct: BTreeSet<String> = (0..50)
        .map(|index| format!("{:?}", Case::generate(random_repos::case_seed(7, index))))
        .collect();
    assert!(distinct.len() > 45, "{} distinct cases", distinct.len());
    // Pinned: a change to the generator changes the cases a seed printed by an earlier run
    // stands for, and the plan's smallest cases with it. FNV-1a of each case as printed.
    let fnv = |text: String| {
        text.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
        })
    };
    let printed: Vec<u64> = [DEFAULT_SEED, 0x4f10_5aa6_4dd5_9803, 0x8d8e_45bf_dd0e_5adc]
        .into_iter()
        .map(|seed| fnv(format!("{:?}", Case::generate(seed))))
        .collect();
    // `CTRLGIT_INVARIANT_SPARSE=off` gives the cases of before the sparse checkout.
    let pinned = if std::env::var("CTRLGIT_INVARIANT_SPARSE").is_ok_and(|v| v == "off") {
        PINNED_WITHOUT_SPARSE
    } else {
        PINNED
    };
    assert_eq!(
        printed, pinned,
        "the generator changed: the plan's seeds stand for other cases"
    );
    // The seeds of a run make the action turn.
    let actions: BTreeSet<&str> = (0..10)
        .map(|index| {
            Case::generate(random_repos::case_seed(DEFAULT_SEED, index))
                .action
                .name()
        })
        .collect();
    assert_eq!(actions.len(), 10, "{actions:?}");
    // The eleventh is a Hard Reset, drawn apart ([`random_repos::RESET_DRAW`]).
    assert_eq!(
        Case::generate(random_repos::case_seed(DEFAULT_SEED, 10))
            .action
            .name(),
        "HardReset"
    );
}

/// What `the_same_seed_gives_the_same_case` pins.
/// (24/12/2026: the second seed got ignore rules not committed, `CTRLGIT_INVARIANT_RULES`.)
const PINNED: [u64; 3] = [
    4955048892226852117,
    8507375050364163899,
    15187488910029229622,
];
/// The same with `CTRLGIT_INVARIANT_SPARSE=off`: the cases of before the sparse checkout.
const PINNED_WITHOUT_SPARSE: [u64; 3] = [
    1192538719528004416,
    8507375050364163899,
    15187488910029229622,
];

/// The minimization takes out every element the failure does not need, and keeps those it does.
#[test]
fn the_minimization_keeps_only_what_the_failure_needs() {
    let case = (0..200)
        .map(|index| Case::generate(random_repos::case_seed(11, index)))
        .find(|case| {
            case.elements.len() >= 4
                && case
                    .elements
                    .iter()
                    .any(|e| matches!(e.kind, Kind::Nested { .. }))
                && case
                    .elements
                    .iter()
                    .any(|e| matches!(e.kind, Kind::Tracked { .. }))
        })
        .expect("a case with a nested repository, a tracked file and more");
    let fails = |case: &Case| {
        case.elements
            .iter()
            .any(|e| matches!(e.kind, Kind::Nested { .. }))
            && case
                .elements
                .iter()
                .any(|e| matches!(e.kind, Kind::Tracked { .. }))
    };
    let smallest = minimize(&case, fails);
    assert_eq!(smallest.elements.len(), 2, "{smallest:#?}");
    assert!(fails(&smallest));
    assert_eq!(
        (smallest.seed, smallest.action, smallest.bin),
        (case.seed, case.action, case.bin)
    );
    // The elements keep their names: a smaller case builds the same paths for them.
    for element in &smallest.elements {
        assert!(case.elements.contains(element), "{element:?}");
    }
}

/// A class phase 5 of the restructuring's residues fixed, as [`the_seeds_of_the_classes_fixed_stay_fixed`]
/// runs it: its smallest case, what that case must hold to stand for the class, and how its
/// action ends.
struct Fixed {
    class: u8,
    seed: u64,
    elements: &'static [usize],
    ran: Ran,
    stands_for: fn(&Case) -> bool,
}

fn has_change(case: &Case, change: random_repos::Change, pick: Option<Pick>) -> bool {
    case.elements.iter().any(|element| {
        matches!(element.kind, Kind::Tracked { change: c, .. } if c == change)
            && pick.is_none_or(|pick| element.pick == pick)
    })
}

/// The smallest cases of the classes phase 5 of the restructuring's residues fixed (the plan's
/// *Fase 5: com'è andata*), in the normal run: each case as its seed and its elements build it,
/// which must still stand for its class (the elements that make it, the way the action ends),
/// breaking no invariant, with no class left out.
///
/// - 6, `an-assumed-file-with-a-staged-change-given-twice-is-kept-and-lost`: a discard back to
///   `HEAD` (API only) of `a/b/e4.txt`, staged, then marked Assume Unchanged and changed, given by
///   its row and by its folder `a/b/`: named kept and lost before the fix of 06/12/2026
///   (`4875dd2c`); now lost only, and in the bin. And `c/e7.txt`, the same with the bin off,
///   beside an untracked file of `c/` and a nested repository that keeps the discard partly
///   done: named lost, the folder's exclusion left it as it was (found by the long run of phase
///   5); now back to `HEAD`.
/// - 8, `everything-stayed-said-as-the-other-changes-discarded`: a discard of the unstaged rows of
///   `a/e0.txt`, a folder now (kept with the bin off), and of `a/e3`, an embedded repository at
///   another commit; and a discard back to `HEAD` of the folder `logs/`, which holds only a file
///   become a folder with a repository; and a discard back to `HEAD` of the folder `a/`, which
///   holds a submodule and the committed folder `a/e6/` become a file (kept with the bin off),
///   found by the long run of phase 5 after the first two were fixed. Everything stays:
///   *Nothing was discarded*, not *Discarded the other changes*.
/// - 9, `an-ignored-file-in-gits-way-goes-to-the-bin-with-no-row`: *Discard all changes* with the
///   bin on, the committed folder `logs/e0/` become an ignored file: it goes to the bin, and the
///   preview says it is an ignored file, which its confirmation names.
#[test]
fn the_seeds_of_the_classes_fixed_stay_fixed() {
    use random_repos::Change;
    let _bin = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let fixed = [
        Fixed {
            class: 6,
            seed: 0x5ce9_7cac_cce2_6332,
            elements: &[2, 4],
            ran: Ran::Done,
            stands_for: |case| {
                matches!(case.action, ActionSpec::DiscardFiles)
                    && case.elements.iter().any(|element| {
                        matches!(
                            element.kind,
                            Kind::Tracked {
                                change: Change::StagedThenAssumed,
                                ..
                            }
                        ) && element.pick == Pick::Rows
                            && case.elements.iter().any(|other| {
                                other.pick == Pick::Folder
                                    && !other.folder.is_empty()
                                    && element.path().starts_with(other.folder)
                            })
                    })
            },
        },
        Fixed {
            class: 6,
            seed: 0x22e5_493e_832a_8a92,
            elements: &[4, 5, 7],
            ran: Ran::Partly,
            stands_for: |case| {
                matches!(case.action, ActionSpec::DiscardFiles)
                    && !case.bin
                    && has_change(case, Change::StagedThenAssumed, Some(Pick::Rows))
                    && case
                        .elements
                        .iter()
                        .any(|element| element.pick == Pick::Folder && element.folder == "c/")
            },
        },
        Fixed {
            class: 8,
            seed: 0x0812_aaa4_377c_c131,
            elements: &[0, 3],
            ran: Ran::Refused,
            stands_for: |case| {
                matches!(case.action, ActionSpec::DiscardUnstagedFiles)
                    && !case.bin
                    && has_change(case, Change::BecameFolder, Some(Pick::Rows))
                    && case
                        .elements
                        .iter()
                        .any(|element| matches!(element.kind, Kind::Embedded { .. }))
            },
        },
        Fixed {
            class: 8,
            seed: 0x45ff_9af7_61f7_11d6,
            elements: &[1],
            ran: Ran::Refused,
            stands_for: |case| {
                matches!(case.action, ActionSpec::DiscardFiles)
                    && !case.bin
                    && has_change(case, Change::BecameFolderWithRepository, Some(Pick::Folder))
            },
        },
        Fixed {
            class: 8,
            seed: 0xf530_69fa_e359_4ec6,
            elements: &[1, 6],
            ran: Ran::Refused,
            stands_for: |case| {
                matches!(case.action, ActionSpec::DiscardFiles)
                    && !case.bin
                    && case.elements.iter().any(|element| {
                        element.kind == Kind::FolderBecameFile && element.pick == Pick::Folder
                    })
                    && case
                        .elements
                        .iter()
                        .any(|element| matches!(element.kind, Kind::Submodule { .. }))
            },
        },
        Fixed {
            class: 9,
            seed: 0x0def_67a5_356d_58fd,
            elements: &[0],
            ran: Ran::Done,
            stands_for: |case| {
                matches!(case.action, ActionSpec::DiscardAll)
                    && case.bin
                    && case.elements.iter().any(|element| {
                        element.kind == Kind::FolderBecameFile && element.folder == "logs/"
                    })
            },
        },
        // Class 5: a file marked Skip Worktree with local changes `target` changes, beside a
        // file replaced by a folder: the autostash is refused before the stash.
        Fixed {
            class: 5,
            seed: 0x860b_7016_dedd_a19f,
            elements: &[0, 1],
            ran: Ran::Refused,
            stands_for: |case| {
                matches!(case.action, ActionSpec::CheckoutWithAutostash)
                    && case.elements.iter().any(|element| {
                        matches!(
                            element.kind,
                            Kind::Tracked {
                                change: Change::SkipWorktree,
                                on_target: true,
                                ..
                            }
                        )
                    })
            },
        },
        // Class 5 where git's first refusal does not name the marked file (untracked files in
        // the way come first): every marked file with local changes the target changes is
        // looked for (generator run of the 0.34 plan's phase 1c).
        Fixed {
            class: 5,
            seed: 0xaf7f_dfeb_b54b_cfb3,
            elements: &[0, 1, 2, 3, 4, 5, 6, 7],
            ran: Ran::Refused,
            stands_for: |case| {
                matches!(case.action, ActionSpec::CheckoutWithAutostash)
                    && case.elements.iter().any(|element| {
                        matches!(
                            element.kind,
                            Kind::Tracked {
                                change: Change::SkipWorktree,
                                on_target: true,
                                ..
                            }
                        )
                    })
            },
        },
        // "and N more": five broken repositories kept by *Discard all changes*, the message
        // names them all (never "and 1 more").
        Fixed {
            class: 13,
            seed: 0xdfa7_4a25_0c42_79c1,
            elements: &[0, 1, 3, 4, 5],
            ran: Ran::Partly,
            stands_for: |case| matches!(case.action, ActionSpec::DiscardAll) && case.bin,
        },
    ];
    for fixed in &fixed {
        let mut case = Case::generate(fixed.seed);
        case.elements
            .retain(|element| fixed.elements.contains(&element.id));
        assert!(
            case.elements.len() == fixed.elements.len() && (fixed.stands_for)(&case),
            "class {}: seed {:#x} no longer stands for it (the generator changed): {case:#?}",
            fixed.class,
            fixed.seed
        );
        let outcome = run_case_caught(&case);
        assert!(
            outcome.violations.is_empty(),
            "class {}, seed {:#x}: {:#?}",
            fixed.class,
            fixed.seed,
            outcome.violations
        );
        assert_eq!(
            outcome.ran, fixed.ran,
            "class {}, seed {:#x}",
            fixed.class, fixed.seed
        );
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
    let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
}
