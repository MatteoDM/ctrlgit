//! Leaving a merge, rebase, cherry-pick, revert or `git am` in progress (*Abort*, *Skip*): the
//! changes that are not the operation's go with it, though git says nothing. Here they are read
//! first, named by the question ([`WorkingTreePreview`]) and moved to the bin before git runs, by
//! the same guard as the discards.
//!
//! What git does (2.35 to 2.56, the same):
//!
//! - a merge, a cherry-pick, a revert and `git am` go back as `git reset --merge` does: every
//!   staged change is thrown away, files staged as new deleted; what is not staged stays, and a
//!   file staged and changed again since stops git, which then changes nothing. When `HEAD` has
//!   moved since the operation wrote it down, git rewinds nothing;
//! - a rebase goes back as `git reset --hard` does: staged or not, every change goes.
//!
//! Neither tells the operation's own changes (the files it merged by itself, which running it
//! again gives back) from the user's: [`made_by_the_operation`] does.

use super::sparse::other_on_disk;
use super::working_tree_guard::{Guard, assumed_with_changes, in_the_way_of_a_reset, quoted_names};
use super::*;
use crate::git::gitdir::read_small_text;
use std::collections::{HashMap, HashSet};

/// How git goes back.
enum GoesBack {
    /// It does not: `HEAD` moved since, and git leaves everything as it is.
    Nowhere,
    /// `git reset --merge` to this commit, or to `HEAD`.
    Merge(Option<String>),
    /// `git reset --hard` to this commit, or to `HEAD`.
    Hard(Option<String>),
}

fn goes_back(root: &str, git_dir: &Path, kind: &str, skip: bool) -> GoesBack {
    let text = |name: &str| crate::git::gitdir::id_in_file(&git_dir.join(name));
    // Where the operation left `HEAD`: git goes back only from there.
    let moved_since = |name: &str| {
        let left = text(name).unwrap_or_default();
        git_exec(root, &["rev-parse", "--verify", "-q", "HEAD"])
            .is_ok_and(|head| head.trim() != left)
    };
    match kind {
        // Ended by `--quit`, which touches no file; `--skip` fails before it does.
        "rebase" if crate::git::gitdir::rebase_half_made(git_dir) => GoesBack::Nowhere,
        "rebase" if skip => GoesBack::Hard(None),
        "rebase" => GoesBack::Hard(
            text("rebase-merge/orig-head").or_else(|| text("rebase-apply/orig-head")),
        ),
        // Several commits: back to the one before the first. One alone writes no `sequencer`.
        "cherry-pick" | "revert" if !skip => match text("sequencer/head") {
            Some(_) if moved_since("sequencer/abort-safety") => GoesBack::Nowhere,
            head => GoesBack::Merge(head),
        },
        "am" if !skip => {
            if git_dir.join("rebase-apply/dirtyindex").exists()
                || moved_since("rebase-apply/abort-safety")
            {
                GoesBack::Nowhere
            } else {
                GoesBack::Merge(text("ORIG_HEAD"))
            }
        }
        _ => GoesBack::Merge(None),
    }
}

/// One line of `git diff --raw -z --no-renames`: the status, the new side's mode and id, and the
/// old side's id.
struct Changed {
    status: char,
    mode: String,
    id: String,
    old_id: String,
}

fn raw_diff(root: &str, args: &[&str]) -> AppResult<Vec<(String, Changed)>> {
    raw_diff_with(root, args, &[])
}

fn raw_diff_with(
    root: &str,
    args: &[&str],
    env: &[(&str, &str)],
) -> AppResult<Vec<(String, Changed)>> {
    let mut all = vec!["-c", "diff.autoRefreshIndex=true", "diff"];
    all.extend([
        "--raw",
        "-z",
        "--no-abbrev",
        "--no-renames",
        "--ignore-submodules=all",
    ]);
    all.extend(args);
    let out = git_exec_env(root, &all, env)?;
    let mut found = Vec::new();
    let mut fields = out.split('\0');
    // `:<old mode> <new mode> <old id> <new id> <status>`, then the path.
    while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
        let mut parts = meta.trim_start_matches(':').split(' ');
        if let (Some(mode), Some(old_id), Some(id), Some(status)) =
            (parts.nth(1), parts.next(), parts.next(), parts.next())
        {
            found.push((
                path.to_string(),
                Changed {
                    status: status.chars().next().unwrap_or(' '),
                    mode: mode.to_string(),
                    id: id.to_string(),
                    old_id: old_id.to_string(),
                },
            ));
        }
    }
    Ok(found)
}

/// Of the staged files `mine`, those the step the operation stopped at made by itself, which
/// running it again gives back; and the files it left in conflict, whose work the question speaks
/// of as such.
///
/// The step is merged again with `git merge-tree` (2.38, or 2.40 for a commit replayed), which
/// touches nothing; with an older git, or against no commit, its changes are applied again as a
/// patch, as the patch of a `git am` is ([`made_by_a_patch`]). Of a merge replayed git does not
/// write down which parent it was compared with: each is tried, and the one that explains most
/// tells the conflicts. A file as a commit applied has it is the operation's too, whatever git
/// made of the rest (several branches merged at once, a patch an older git takes only whole).
/// With nothing to apply the files in conflict are those the index remembers (`git ls-files
/// --resolve-undo`).
fn made_by_the_operation(
    root: &str,
    git_dir: &Path,
    mine: &[(String, Changed)],
) -> AppResult<(HashSet<String>, HashSet<String>)> {
    let commits = |name: &str| -> Vec<String> {
        read_small_text(&git_dir.join(name))
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && line.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(str::to_string)
            .collect()
    };
    let one = |name: &str| commits(name).into_iter().next();
    let parents_of = |commit: &str| -> AppResult<Vec<String>> {
        let line = git_exec(root, &["rev-list", "--parents", "-n1", commit])?;
        let parents: Vec<String> = line
            .split_whitespace()
            .skip(1)
            .map(str::to_string)
            .collect();
        if parents.is_empty() {
            let empty = git_exec_stdin(root, &["hash-object", "-t", "tree", "--stdin"], "")?;
            return Ok(vec![empty.trim().to_string()]);
        }
        Ok(parents)
    };
    // What the step is: each a merge into `HEAD` of a commit (or a tree), from a base.
    let merged = commits("MERGE_HEAD");
    let steps: Vec<(Option<String>, String)> = if !merged.is_empty() {
        merged.iter().map(|theirs| (None, theirs.clone())).collect()
    } else if let Some(picked) = one("CHERRY_PICK_HEAD").or_else(|| one("REBASE_HEAD")) {
        parents_of(&picked)?
            .into_iter()
            .map(|parent| (Some(parent), picked.clone()))
            .collect()
    } else if let Some(reverted) = one("REVERT_HEAD") {
        parents_of(&reverted)?
            .into_iter()
            .map(|parent| (Some(reverted.clone()), parent))
            .collect()
    } else {
        Vec::new()
    };
    let mut made: HashSet<String> = HashSet::new();
    let mut conflicts: Option<(usize, HashSet<String>)> = None;
    let mut found = |ids: HashMap<String, String>, left: HashSet<String>| {
        let explained: Vec<&String> = mine
            .iter()
            .filter(|(path, changed)| ids.get(path) == Some(&changed.id))
            .map(|(path, _)| path)
            .collect();
        if conflicts
            .as_ref()
            .is_none_or(|(most, _)| explained.len() > *most)
        {
            conflicts = Some((explained.len(), left));
        }
        made.extend(explained.into_iter().cloned());
    };
    for (base, theirs) in &steps {
        if let Ok((tree, left)) = super::preview::merge_tree(root, base.as_deref(), "HEAD", theirs)
        {
            let ids = raw_diff(root, &["HEAD", &tree, "--"])?
                .into_iter()
                .map(|(path, changed)| (path, changed.id))
                .collect();
            found(ids, left.into_iter().collect());
            continue;
        }
        let base = match base {
            Some(base) => Some(base.clone()),
            None => git_exec(root, &["merge-base", "HEAD", theirs])
                .ok()
                .map(|base| base.trim().to_string()),
        };
        let patched = base.and_then(|base| {
            made_by_a_patch(root, git_dir, mine, |patch| {
                let mut args = vec!["diff", "--full-index"];
                args.extend(super::patch::PATCH_OPTIONS);
                args.extend([base.as_str(), theirs, "--"]);
                git_exec_bytes(root, &args).is_ok_and(|text| std::fs::write(patch, text).is_ok())
            })
        });
        if let Some((ids, left)) = patched {
            found(ids, left);
        }
    }
    if steps.is_empty()
        && !git_dir.join("rebase-apply/rebasing").exists()
        && let Some((ids, left)) = made_by_a_patch(root, git_dir, mine, |patch| {
            crate::git::gitdir::regular_bytes(&git_dir.join("rebase-apply/patch"))
                .is_ok_and(|text| std::fs::write(patch, text).is_ok())
        })
    {
        found(ids, left);
    }
    let conflicts = match conflicts {
        Some((_, conflicts)) => conflicts,
        // `<mode> <id> <stage>\t<path>`.
        None => git_exec(root, &["ls-files", "--resolve-undo", "-z"])?
            .split('\0')
            .filter_map(|entry| entry.split_once('\t'))
            .map(|(_, path)| path.to_string())
            .collect(),
    };
    let rest: Vec<&(String, Changed)> = mine
        .iter()
        .filter(|(path, _)| {
            !made.contains(path) && !conflicts.contains(path) && !path.contains('\n')
        })
        .collect();
    if !rest.is_empty() && !steps.is_empty() {
        let theirs: HashSet<&String> = steps.iter().map(|(_, theirs)| theirs).collect();
        for theirs in theirs {
            let asked: String = rest
                .iter()
                .map(|(path, _)| format!("{theirs}:{path}\n"))
                .collect();
            // `<id> blob <size>`, or what was asked and `missing`.
            let answers = git_exec_stdin(root, &["cat-file", "--batch-check"], &asked)?;
            for ((path, changed), answer) in rest.iter().zip(answers.lines()) {
                if answer.split(' ').next() == Some(changed.id.as_str()) {
                    made.insert(path.clone());
                }
            }
        }
    }
    Ok((made, conflicts))
}

/// How many files a patch git does not take whole is applied to one by one.
const PATCHED_ONE_BY_ONE: usize = 200;

/// The id of each file the patch `write` writes to the file it is given makes, and those it leaves
/// in conflict: `git apply --3way --cached`, as `git am -3` applies one, in an index read from
/// `HEAD` in a temporary folder; the user's index and files are not touched. A git that takes
/// nothing of a patch one file of which it can't apply is given the files of `mine` one by one.
/// `None` when it can't be done.
fn made_by_a_patch(
    root: &str,
    git_dir: &Path,
    mine: &[(String, Changed)],
    write: impl FnOnce(&Path) -> bool,
) -> Option<(HashMap<String, String>, HashSet<String>)> {
    let folder = crate::mergetool::private_temp_dir("ctrlgit-patch-index").ok()?;
    let (patch, index) = (folder.join("patch"), folder.join("index"));
    let index = index.to_string_lossy().into_owned();
    let env = [("GIT_INDEX_FILE", index.as_str())];
    // For a file the patch adds and `HEAD` has, `--cached` or not, git looks at the one on disk, and
    // writes it when it is gone: it is given an empty folder for the working tree.
    let empty = folder.join("files");
    let (git_dir, empty) = (std::path::absolute(git_dir).ok()?, empty.to_string_lossy());
    let git_dir = git_dir.to_string_lossy();
    let apart = [env[0], ("GIT_DIR", &*git_dir), ("GIT_WORK_TREE", &*empty)];
    let made = (|| {
        std::fs::create_dir(&*empty).ok()?;
        if !write(&patch) {
            return None;
        }
        git_exec_env(root, &["read-tree", "HEAD"], &env).ok()?;
        let patch = patch.to_string_lossy();
        let differs = || raw_diff_with(root, &["--cached", "HEAD", "--"], &env).ok();
        // Fails when it leaves conflicts, which the index then has.
        let apply = ["apply", "--3way", "--cached"];
        let whole = git_exec_env(&*empty, &[&apply[..], &[&patch]].concat(), &apart);
        let made = differs()?;
        if whole.is_ok() || !made.is_empty() {
            return Some(made);
        }
        for (path, _) in mine.iter().take(PATCHED_ONE_BY_ONE) {
            // A pattern: what it would read as one is taken as written.
            let mut only = "--include=".to_string();
            for c in path.chars() {
                if matches!(c, '*' | '?' | '[' | ']' | '\\') {
                    only.push('\\');
                }
                only.push(c);
            }
            let _ = git_exec_env(&*empty, &[&apply[..], &[&only, &patch]].concat(), &apart);
        }
        differs()
    })();
    let _ = std::fs::remove_dir_all(&folder);
    let (conflicts, made): (Vec<_>, Vec<_>) = made?
        .into_iter()
        .partition(|(_, changed)| changed.status == 'U');
    let conflicts: HashSet<String> = conflicts.into_iter().map(|(path, _)| path).collect();
    let made = made
        .into_iter()
        .filter(|(path, _)| !conflicts.contains(path))
        .map(|(path, changed)| (path, changed.id))
        .collect();
    Some((made, conflicts))
}

/// The files of the step a rebase was cut in (a squash, a merge) that git had written, not yet in the index,
/// and that are as *Abort* writes them: it refuses over them as over the user's
/// ([`track_what_a_cut_step_wrote`]).
fn written_by_a_cut_step(root: &str) -> Vec<String> {
    let found = || {
        let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
        let cut = super::operation::cut_at(root, &git_dir)?;
        super::operation::cut_for_good(&cut)?;
        let start = crate::git::gitdir::id_in_file(&git_dir.join("rebase-merge/orig-head"))?;
        let start = start.as_str();
        let args = [
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=D",
            start,
            "--",
        ];
        let written = git_exec(root, &args).ok()?;
        let written: std::collections::BTreeSet<&str> = written
            .split('\0')
            .filter(|path| !path.is_empty())
            .collect();
        let there = super::refused_merge::untracked_in_the_way(root, &written).ok()?;
        let there: Vec<String> = there
            .into_iter()
            .filter(|path| written.contains(path.as_str()) && !path.contains(['\n', '\r']))
            .filter(|path| {
                std::fs::symlink_metadata(Path::new(root).join(path))
                    .is_ok_and(|meta| meta.is_file())
            })
            .collect();
        let same = super::index::same_as_in_commit(root, start, &there).ok()?;
        // Or just made, with nothing in it yet: there is nothing of anyone's to lose.
        let empty = |path: &String| {
            std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| meta.len() == 0)
        };
        let files = there
            .iter()
            .filter(|path| same.contains(*path) || empty(path));
        Some(files.cloned().collect::<Vec<_>>())
    };
    found().unwrap_or_default()
}

/// Before *Abort* of a rebase cut in a step: git's own files of it are tracked, and git goes over them.
pub(super) fn track_what_a_cut_step_wrote(root: &str) -> AppResult<()> {
    let files = written_by_a_cut_step(root);
    if files.is_empty() {
        return Ok(());
    }
    git_exec_paths(root, &["add"], &literal_pathspecs(&files))
}

/// Refuses when git would refuse to go back, as it does before it changes anything: over a file it
/// does not track, nor ignores, where it writes one of `written`. Asked before the bin takes the
/// user's files, which would then be gone with the operation still stopped.
fn refuse_what_git_refuses(
    root: &str,
    written: &[(String, String)],
    nothing_done: &str,
) -> AppResult<()> {
    let written = written.iter().map(|(path, _)| path.as_str()).collect();
    let mut in_the_way = super::refused_merge::untracked_in_the_way(root, &written)?;
    if !in_the_way.is_empty() {
        let its_own = written_by_a_cut_step(root);
        in_the_way.retain(|path| !its_own.contains(path));
    }
    if in_the_way.is_empty() {
        return Ok(());
    }
    let (is, it) = match in_the_way.len() {
        1 => ("is", "it"),
        _ => ("are", "them"),
    };
    Err(AppError::Refused(format!(
        "{nothing_done}: {} {is} not tracked, and git, which writes files back there, refuses to \
         write over {it}. Move {it} away, then try again.",
        quoted_names(&in_the_way.iter().collect::<Vec<_>>())
    )))
}

/// What a refusal starts with.
fn nothing_done(skip: bool) -> &'static str {
    if skip {
        "Nothing was skipped"
    } else {
        "Nothing was aborted"
    }
}

/// Reads what leaving the operation throws away beside its own changes and its conflicts, changing
/// nothing. Two `git diff`, or three; only when they find something, the step's own result
/// ([`made_by_the_operation`]) and git's check that it can go back.
fn plan<'r>(root: &'r str, kind: &str, skip: bool) -> AppResult<Guard<'r>> {
    let nothing_done = nothing_done(skip);
    let mut guard = Guard::new(root);
    let Some(git_dir) = crate::git::gitdir::resolve_git_dirs(Path::new(root)).map(|d| d.git_dir)
    else {
        return Ok(guard);
    };
    // Ended meanwhile (in a terminal), or another one: git refuses, and nothing is its own.
    let pick = |kind: &str| matches!(kind, "cherry-pick" | "revert");
    if !crate::git::gitdir::detect_operation(Path::new(root))
        .is_some_and(|now| now == kind || (pick(&now) && pick(kind)))
    {
        return Ok(guard);
    }
    let (hard, to) = match goes_back(root, &git_dir, kind, skip) {
        GoesBack::Nowhere => return Ok(guard),
        GoesBack::Merge(to) => (false, to),
        GoesBack::Hard(to) => (true, to),
    };
    let staged_against =
        |commit: &str| raw_diff(root, &["--cached", "--ita-visible-in-index", commit, "--"]);
    let staged = staged_against("HEAD").or_else(|error| {
        // `git am` on a branch with no commit yet: against nothing.
        if commit_checked_out(root, nothing_done)?.is_some() {
            return Err(error);
        }
        let empty = git_exec_stdin(root, &["hash-object", "-t", "tree", "--stdin"], "")?;
        staged_against(empty.trim())
    })?;
    let on_disk = raw_diff(root, &["--"])?;
    let mut conflicts: HashSet<String> = staged
        .iter()
        .chain(&on_disk)
        .filter(|(_, changed)| changed.status == 'U')
        .map(|(path, _)| path.clone())
        .collect();
    // The files whose content on disk is not the staged one; those gone from the disk apart.
    let (gone, changed_again): (Vec<_>, Vec<_>) = on_disk
        .into_iter()
        .filter(|(path, _)| !conflicts.contains(path))
        .partition(|(_, changed)| changed.status == 'D');
    let gone: HashSet<String> = gone.into_iter().map(|(path, _)| path).collect();
    let changed_again: HashSet<String> = changed_again.into_iter().map(|(path, _)| path).collect();

    // The staged files git takes back: all, or those that differ from where it goes.
    let against = match &to {
        Some(commit) => Some(staged_against(commit)?),
        None => None,
    };
    let is_a_file = |path: &str| {
        std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| !meta.is_dir())
    };
    // What git writes back that the index does not have, with the id it has there: a file of the
    // user's in its place stops git, or, ignored, is written over.
    let written_back: Vec<(String, String)> = against
        .as_ref()
        .unwrap_or(&staged)
        .iter()
        .filter(|(_, changed)| changed.status == 'D')
        .map(|(path, changed)| (path.clone(), changed.old_id.clone()))
        .collect();
    if !written_back.is_empty() {
        refuse_what_git_refuses(root, &written_back, nothing_done)?;
    }
    let taken_back: Option<HashSet<String>> =
        against.map(|against| against.into_iter().map(|(path, _)| path).collect());
    // `git reset --hard` takes back every change, whatever the commit it goes to.
    let goes = |path: &String| hard || taken_back.as_ref().is_none_or(|back| back.contains(path));
    if !hard {
        let mut in_the_way: Vec<&String> = match &taken_back {
            Some(back) => back.intersection(&changed_again).collect(),
            None => staged
                .iter()
                .map(|(path, _)| path)
                .filter(|path| changed_again.contains(*path))
                .collect(),
        };
        if !in_the_way.is_empty() {
            in_the_way.sort();
            in_the_way.dedup();
            let (it, has) = if in_the_way.len() == 1 {
                ("it", "has")
            } else {
                ("them", "have")
            };
            return Err(AppError::Refused(format!(
                "{nothing_done}: {} {has} changes that are not staged, and git would have to take \
                 {it} back, which it refuses. Stage the rest of {it} (it then goes with what is \
                 staged) or unstage {it}, then try again.",
                quoted_names(&in_the_way)
            )));
        }
    }

    // The user's, until told otherwise: the staged files, and for a rebase the others too.
    let mine: Vec<(String, Changed)> = staged
        .into_iter()
        .filter(|(path, changed)| {
            !matches!(changed.status, 'D' | 'U') && changed.mode != "160000" && goes(path)
        })
        .collect();
    let assumed = if hard {
        assumed_with_changes(root)?
    } else {
        Vec::new()
    };
    let also: Vec<&String> = if hard {
        changed_again.iter().chain(&assumed).collect()
    } else {
        Vec::new()
    };
    let written: Vec<(String, bool)> = gone
        .iter()
        .filter(|_| hard)
        .chain(written_back.iter().map(|(path, _)| path))
        .map(|path| (path.clone(), false))
        .collect();
    let (repositories, aside) = in_the_way_of_a_reset(root, &written);
    if !repositories.is_empty() {
        let names: Vec<&String> = repositories.iter().collect();
        return Err(AppError::Refused(format!(
            "{nothing_done}: {} is where a file of the last commit goes and holds a Git \
             repository, which git would delete with its history; CtrlGit does not delete \
             repositories. Move it out of this repository's folder, then try again.",
            quoted_names(&names)
        )));
    }
    let written_over: Vec<(String, String)> = written_back
        .into_iter()
        .filter(|(path, _)| is_a_file(path))
        .collect();
    if mine.is_empty() && also.is_empty() && aside.is_empty() && written_over.is_empty() {
        return Ok(guard);
    }
    let made = if mine.is_empty() && also.iter().all(|path| conflicts.contains(*path)) {
        HashSet::new()
    } else {
        let (made, resolved) = made_by_the_operation(root, &git_dir, &mine)?;
        conflicts.extend(resolved);
        made
    };
    let mut lost: Vec<String> = also
        .into_iter()
        .filter(|path| !conflicts.contains(*path) && is_a_file(path))
        .cloned()
        .collect();
    let mut lost_staged = Vec::new();
    for (path, changed) in mine {
        if conflicts.contains(&path) || made.contains(&path) {
            continue;
        }
        if path.contains(char::REPLACEMENT_CHARACTER) && !is_a_file(&path) {
            // A name that is not UTF-8 is read with that character: the file is there, and the
            // bin, which can't be handed it, refuses it.
            lost.push(path);
            continue;
        }
        if changed_again.contains(&path) || !is_a_file(&path) {
            // The bin takes what is on disk: the version only the index holds is named apart. A
            // file added with `git add -N` has none.
            if !super::working_tree_guard::EMPTY_BLOBS.contains(&changed.id.as_str()) {
                lost_staged.push(path);
            }
        } else {
            lost.push(path);
        }
    }
    lost.extend(
        other_on_disk(root, &written_over)?
            .into_iter()
            .filter(|path| !conflicts.contains(path)),
    );
    lost.sort();
    lost.dedup();
    guard.also_lost_staged(lost_staged);
    guard.plan_lost_to_the_bin(aside, lost, nothing_done)?;
    Ok(guard)
}

/// What leaving operation `kind` (`skip`: its commit alone) would throw away beside its own
/// changes and its conflicts, changing nothing
/// ([`WorkingTreeAction::LeaveOperation`](super::WorkingTreeAction::LeaveOperation)).
pub(crate) fn leaving_preview(root: &str, kind: &str, skip: bool) -> AppResult<WorkingTreePreview> {
    let mut preview = plan(root, kind, skip)?.preview();
    preview.half_made_rebase = kind == "rebase" && super::operation::rebase_half_made(root);
    if kind == "rebase" && !skip && !preview.half_made_rebase {
        preview.commits_made = commits_made_at_the_stops(root)?;
    }
    if skip && preview.half_made_rebase {
        preview.refusal = Some(super::operation::cannot_go_on("Nothing was skipped"));
    }
    Ok(preview)
}

/// The commits made during the rebase in progress in `root` beside those it replayed, and still in
/// `HEAD`: by hand at its stops, or by a command of its plan (`exec`). `git rebase --abort` takes
/// them off the branch with no word. Newest first, `<short id> <subject>`.
///
/// The reflog tells them, back to the start of the rebase: git writes `rebase (pick): …` for its own
/// and CtrlGit `rebase (reword): …` for the message of a reworded one; `commit: …`,
/// `cherry-pick: …` are others'. Two git processes, only in the question of *Abort* and its answer.
pub(super) fn commits_made_at_the_stops(root: &str) -> AppResult<Vec<String>> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return Ok(Vec::new());
    };
    commits_made_at_the_stops_of(&dirs.git_dir, &|args| git_exec(root, args))
}

/// [`commits_made_at_the_stops`] of the rebase in the Git directory `git_dir`, where `read` runs git: a
/// worktree's whose folder may be gone.
pub(super) fn commits_made_at_the_stops_of(
    git_dir: &Path,
    read: &dyn Fn(&[&str]) -> AppResult<String>,
) -> AppResult<Vec<String>> {
    let folder = ["rebase-merge", "rebase-apply"]
        .iter()
        .map(|folder| git_dir.join(folder))
        .find(|folder| folder.join("onto").is_file());
    let Some(folder) = folder else {
        return Ok(Vec::new());
    };
    let mut args = vec!["rev-list".to_string(), "HEAD".to_string()];
    args.extend(
        ["onto", "orig-head"]
            .iter()
            .filter_map(|name| crate::git::gitdir::id_in_file(&folder.join(name)))
            .map(|id| format!("^{id}")),
    );
    args.push("--".to_string());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let on_the_way: HashSet<String> = read(&args)?.lines().map(str::to_string).collect();
    if on_the_way.is_empty() {
        return Ok(Vec::new());
    }
    let began = std::fs::metadata(folder.join("onto"))
        .and_then(|file| file.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |time| time.as_secs());
    // No reflog (`core.logAllRefUpdates` off): nothing tells them apart, nor brings them back.
    let reflog = read(&[
        "log",
        "-g",
        "--encoding=UTF-8",
        "--date=unix",
        "--format=%H%x00%h%x00%gd%x00%gs%x00%s",
        "HEAD",
        "--",
    ])
    .unwrap_or_default();
    let mut seen = HashSet::new();
    let mut made = Vec::new();
    for entry in reflog.lines() {
        let fields: Vec<&str> = entry.splitn(5, '\0').collect();
        let [id, short, when, action, subject] = fields[..] else {
            continue;
        };
        // `HEAD@{1798216076}`. The first step of a rebase may be left out of the reflog's `(start)`.
        let when = when
            .rsplit_once("@{")
            .and_then(|(_, when)| when.trim_end_matches('}').parse::<u64>().ok())
            .unwrap_or_default();
        if when < began
            || action
                .split(':')
                .next()
                .unwrap_or_default()
                .contains("(start)")
        {
            break;
        }
        let word = action.split([':', ' ']).next().unwrap_or_default();
        if ["commit", "cherry-pick", "revert", "merge", "pull", "am"].contains(&word)
            && on_the_way.contains(id)
            && seen.insert(id)
        {
            made.push(format!("{short} {subject}"));
        }
    }
    Ok(made)
}

/// Runs `leave`, git's `--abort` or `--skip` of operation `kind`, once what it throws away of the
/// user's is read again: refused when it is more than the question named (`shown`), then moved to
/// the bin when discards go there. Returns whether the bin took anything.
///
/// A `--skip` that goes on and stops at a later step is an error of git's, but it skipped: the
/// error is then handed on as it is, never as a discard that failed halfway.
pub(super) fn leaving(
    root: &str,
    kind: &str,
    skip: bool,
    shown: Option<&WorkingTreePreview>,
    leave: impl FnOnce() -> AppResult<()>,
) -> AppResult<bool> {
    let nothing_done = nothing_done(skip);
    let mut guard = plan(root, kind, skip)?;
    guard.check_asked(shown, nothing_done)?;
    guard.bin_planned(nothing_done)?;
    let at = guard.binned().then(|| step_stopped_at(root));
    match leave() {
        Err(error) if at.is_some_and(|at| at == step_stopped_at(root)) => guard.finish(Err(error)),
        other => other.map(|()| guard.binned()),
    }
}

/// What tells one stop of an operation from the next: the commit applied and how many are done.
fn step_stopped_at(root: &str) -> Vec<Option<String>> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return Vec::new();
    };
    [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "REBASE_HEAD",
        "rebase-merge/msgnum",
        "rebase-apply/next",
        "sequencer/todo",
    ]
    .iter()
    .map(|name| read_small_text(&dirs.git_dir.join(name)))
    .collect()
}
