//! Names that are one thing under two spellings: a file whose name differs from another's only by
//! case, where the disk ignores it (Windows, macOS), and a branch or a tag next to its twin.
//! And the names git takes in no index, or that Windows reads as another file's.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::set_aside::{Disk, tracked_among};
use super::*;

/// `name` as a disk that ignores case compares it.
fn folded(name: &str) -> String {
    name.to_lowercase()
}

/// Whether git takes the disk of the repository at `root` for one that ignores case
/// (`core.ignoreCase`, which `git init` and `git clone` set from the disk). In process, or one `git
/// config`.
pub(crate) fn ignores_case(root: &str) -> bool {
    if let Ok(value) = crate::git::inproc::config_string(root, "core.ignorecase") {
        return value.is_some_and(|value| is_true(&value));
    }
    git_exec(root, &["config", "--type=bool", "--get", "core.ignorecase"])
        .is_ok_and(|value| value.trim() == "true")
}

fn is_true(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "yes" | "on" | "1" | ""
    )
}

/// Leaves in `paths` (from the top, a folder may end in `/`) one name for each file or folder on disk:
/// of two that differ only by case, where the disk ignores it, the one the disk has. After a rename
/// that changes only the case, git lists the old name and the new one, and the bin took the file under
/// the first, then failed on the second (DISCARD-W1 of the search for lost work). Two files stay two
/// where the disk tells them apart. Reads the disk only for names that have a twin: a listing of each
/// folder above them.
pub(super) fn one_name_per_file(root: &str, paths: &mut Vec<String>) {
    let plain = |path: &str| path.trim_end_matches('/').to_string();
    let mut spellings: HashMap<String, HashSet<String>> = HashMap::new();
    for path in paths.iter() {
        let path = plain(path);
        spellings.entry(folded(&path)).or_default().insert(path);
    }
    // A twin of the path itself, or of a folder above it that goes whole.
    let twins = |path: &str| {
        let whole = folded(path);
        spellings[&whole].len() > 1
            || path.match_indices('/').any(|(at, _)| {
                spellings
                    .get(&folded(&path[..at]))
                    .is_some_and(|others| !others.contains(&path[..at]))
            })
    };
    let twinned: HashSet<String> = paths
        .iter()
        .map(|path| plain(path))
        .filter(|path| twins(path))
        .collect();
    if twinned.is_empty() {
        return;
    }
    let mut disk = Disk::new(Path::new(root));
    let on_disk: HashMap<&String, String> = twinned
        .iter()
        .filter_map(|path| Some((path, disk.spelling(path)?)))
        .collect();
    let given: HashSet<String> = paths.iter().map(|path| plain(path)).collect();
    let mut seen: HashSet<String> = HashSet::new();
    paths.retain(|path| {
        let path = plain(path);
        let Some(spelling) = on_disk.get(&path) else {
            return true;
        };
        // Under a folder given by the name the disk has: it goes with it.
        if *spelling != path
            && (given.contains(spelling)
                || spelling
                    .match_indices('/')
                    .any(|(at, _)| given.contains(&spelling[..at])))
        {
            return false;
        }
        seen.insert(spelling.clone())
    });
}

/// The other names of the files at `paths` (from the top): the one the disk has and the one the index
/// has, where they differ from the one given only by case and the disk ignores it. The version before
/// a rename of `Readme.txt` to `readme.txt` is asked for by the old name, which no status lists, and it
/// is written over the file with the new one (RESTOREFILE-W2). Nothing where the disk tells cases apart.
/// In process: a listing of each folder above the paths, and the index.
pub(super) fn other_names(root: &str, paths: &[String]) -> AppResult<Vec<String>> {
    if paths.is_empty() || !ignores_case(root) {
        return Ok(Vec::new());
    }
    let mut disk = Disk::new(Path::new(root));
    let there: Vec<(&String, String)> = paths
        .iter()
        .filter_map(|path| Some((path, disk.spelling(path)?)))
        .collect();
    let asked: Vec<String> = there.iter().map(|(path, _)| (*path).clone()).collect();
    let tracked = tracked_among(root, &asked)?;
    let mut others = Vec::new();
    for (path, on_disk) in there {
        if on_disk != *path {
            others.push(on_disk.clone());
        }
        // The same file only when the index's name leads to it too.
        if let Some(name) = tracked.get(path)
            && *name != *path
            && disk.spelling(name).as_ref() == Some(&on_disk)
        {
            others.push(name.clone());
        }
    }
    others.sort();
    others.dedup();
    others.retain(|other| !paths.contains(other));
    Ok(others)
}

/// The names of `paths` that differ from another one of them only by case.
pub(super) fn with_a_twin<'a>(paths: impl Iterator<Item = &'a str> + Clone) -> Vec<&'a str> {
    let mut count: HashMap<String, usize> = HashMap::new();
    for path in paths.clone() {
        *count.entry(folded(path)).or_default() += 1;
    }
    paths.filter(|path| count[&folded(path)] > 1).collect()
}

/// The name in `existing` that differs from `name` only by case, letters with accents included.
/// `None` when `name` itself is there: git says so. For a repository whose
/// [`crate::types::RepoState::refs_ignore_case`] is on.
pub fn taken_in_another_case<'a>(
    name: &str,
    existing: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let wanted = folded(name);
    let mut twin = None;
    for other in existing {
        if other == name {
            return None;
        }
        if twin.is_none() && folded(other) == wanted {
            twin = Some(other);
        }
    }
    twin
}

/// Whether two branches (or tags) whose names differ only by case are one file here: the disk ignores
/// case, and the repository keeps its references as files (not in a `reftable`). In process, or two
/// `git config`.
pub(crate) fn refs_ignore_case(root: &str) -> bool {
    if !ignores_case(root) {
        return false;
    }
    let storage = crate::git::inproc::config_string(root, "extensions.refstorage").or_else(|_| {
        Ok::<_, AppError>(
            git_exec(root, &["config", "--get", "extensions.refstorage"])
                .ok()
                .map(|value| value.trim().to_string()),
        )
    });
    !matches!(storage, Ok(Some(storage)) if storage.to_ascii_lowercase().starts_with("reftable"))
}

/// Refuses to make a branch (`refs/heads/`) or a tag (`refs/tags/`) `name` next to one whose name
/// differs only by case, where the disk ignores it. git takes it when the first is in `packed-refs`, as
/// after a clone or a `gc`: the new one then hides it, and deleting either may delete both (REFS-W1).
/// `renamed` is the branch being renamed: `feat` to `Feat` is fine. One `git for-each-ref`, only on such
/// a disk.
pub(crate) fn refuse_taken_in_another_case(
    root: &str,
    space: &str,
    name: &str,
    renamed: Option<&str>,
) -> AppResult<()> {
    if !refs_ignore_case(root) {
        return Ok(());
    }
    let listed = git_exec(root, &["for-each-ref", "--format=%(refname)", space])?;
    let existing = listed
        .lines()
        .filter_map(|reference| reference.strip_prefix(space))
        .filter(|other| Some(*other) != renamed);
    match taken_in_another_case(name, existing) {
        Some(other) => Err(AppError::Refused(format!(
            "Nothing was changed: {}.",
            twin_sentence(
                if space == "refs/tags/" {
                    "tag"
                } else {
                    "branch"
                },
                name,
                other
            )
        ))),
        None => Ok(()),
    }
}

/// Why a branch or a tag (`what`) can't be named `name` next to `other`.
pub fn twin_sentence(what: &str, name: &str, other: &str) -> String {
    format!(
        "a {what} named '{other}' exists, and this disk does not tell '{name}' from it: git would take one \
         for the other. Give it another name, or rename that one"
    )
}

/// Whether git takes a file at `path` in no index, so in no commit and no stash: a name that Windows
/// keeps for a device (`aux.h`, `com1.log`), there; one Windows could read as `.git` (`git~1`),
/// everywhere. The rules are git's own (`verify_path`, `is_valid_win32_path`).
pub fn git_refuses_the_name(path: &str) -> bool {
    refused_by_git(path, cfg!(windows))
}

/// Whether Windows reads `path` as another file's: a dot or a space at the end of a part is dropped
/// (`odd.` is `odd`).
pub(super) fn windows_reads_as_another(path: &str) -> bool {
    path.split('/')
        .any(|part| part.ends_with(['.', ' ']) && !matches!(part, "." | ".."))
}

fn refused_by_git(path: &str, windows: bool) -> bool {
    path.split('/').any(|part| {
        read_as_the_git_folder(part)
            || (windows && (windows_reads_as_another(part) || is_a_device(part)))
    })
}

fn read_as_the_git_folder(part: &str) -> bool {
    let part = part.split(':').next().unwrap_or_default();
    let name = part.trim_end_matches(['.', ' ']);
    name.eq_ignore_ascii_case("git~1") || (name.eq_ignore_ascii_case(".git") && name != part)
}

fn is_a_device(part: &str) -> bool {
    let stem = part.split(['.', ':']).next().unwrap_or_default();
    let stem = stem.trim_end_matches(' ').to_ascii_lowercase();
    matches!(
        stem.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$"
    ) || (["com", "lpt"].iter().any(|port| stem.starts_with(port))
        && stem.len() == 4
        && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// Of `candidates` (untracked files whose name git refuses), those `git stash --include-untracked`
/// deletes without saving them: not the ones git ignores, which it leaves. One `git ls-files`, only
/// with a candidate.
pub(super) fn deleted_unsaved_by_a_stash(
    root: &str,
    candidates: &[String],
) -> AppResult<Vec<String>> {
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for batch in command_line_batches(&literal_pathspecs(candidates)) {
        let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard", "--"];
        args.extend(batch.iter().map(String::as_str));
        found.extend(
            git_exec(root, &args)?
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(str::to_string),
        );
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    #[test]
    fn stash_save__the_names_git_keeps_in_no_stash() {
        for (name, everywhere, on_windows) in [
            ("aux.h", false, true),
            ("src/AUX", false, true),
            ("con.d/notes.txt", false, true),
            ("com1.log", false, true),
            ("lpt9", false, true),
            ("nul .txt", false, true),
            ("odd.", false, true),
            ("odd ", false, true),
            ("git~1", true, true),
            ("a/GIT~1 .", true, true),
            (".git.", true, true),
            ("com0.log", false, false),
            ("com10.log", false, false),
            ("auxiliary.h", false, false),
            ("console.log", false, false),
            (".gitignore", false, false),
            ("git~2", false, false),
            (".hidden", false, false),
            ("a.b/c", false, false),
        ] {
            assert_eq!(refused_by_git(name, false), everywhere, "{name}");
            assert_eq!(refused_by_git(name, true), on_windows, "{name} on Windows");
        }
    }

    #[test]
    fn branch_create__the_twin_of_a_name_is_the_one_that_differs_only_by_case() {
        let names = ["main", "feat/Ünder", "Fix"];
        assert_eq!(taken_in_another_case("fix", names), Some("Fix"));
        assert_eq!(
            taken_in_another_case("FEAT/ünder", names),
            Some("feat/Ünder")
        );
        assert_eq!(taken_in_another_case("Fix", names), None);
        assert_eq!(taken_in_another_case("fixes", names), None);
        assert_eq!(
            taken_in_another_case("a", ["A", "a"]),
            None,
            "git says it is there"
        );
    }
}
