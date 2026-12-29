//! A repository whose references are in a reftable (`extensions.refStorage`): no file says which
//! branch is checked out (its `HEAD` always names `refs/heads/.invalid`) nor that a cherry-pick or a
//! revert is stopped (`CHERRY_PICK_HEAD` and `REVERT_HEAD` are references). What this repository's
//! files say elsewhere is asked to git here, once for each time its tables change.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The branch git writes in the `HEAD` file of such a repository, for a git that does not know the
/// format to refuse it.
pub(crate) const NO_BRANCH: &str = "refs/heads/.invalid";

/// The references a worktree has for itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OwnRefs {
    /// The branch checked out, by full name; `None` with `HEAD` on a commit.
    pub branch: Option<String>,
    pub cherry_pick: bool,
    pub revert: bool,
}

/// Which tables the references of Git directory `git_dir` are in: git names a new one at every
/// write, so the list tells a change by itself. `None` when they are in files.
pub(crate) fn tables(git_dir: &Path) -> Option<Vec<u8>> {
    let list = list_of_tables(git_dir);
    super::gitdir::probe(|| {
        crate::contained::read_small_file(&list, super::gitdir::SMALL_FILE_LIMIT)
    })
    .ok()
}

/// The file that lists the tables of Git directory `git_dir`.
pub(crate) fn list_of_tables(git_dir: &Path) -> PathBuf {
    git_dir.join("reftable").join("tables.list")
}

/// The files of the tables of Git directory `git_dir`; none when its references are in files.
pub(crate) fn table_files(git_dir: &Path) -> Vec<PathBuf> {
    let list = tables(git_dir).unwrap_or_default();
    let folder = git_dir.join("reftable");
    String::from_utf8_lossy(&list)
        .lines()
        .map(|name| folder.join(name))
        .collect()
}

/// As many worktrees and submodules as are remembered; a bound, not a limit.
const REMEMBERED: usize = 1024;

/// [`OwnRefs`] of the worktree whose Git directory is `git_dir`, or why git can't tell. `None` when
/// its references are in files. One small file read; a git process only when it changed.
pub(crate) fn own_refs(git_dir: &Path) -> Option<Result<OwnRefs, String>> {
    type Known = HashMap<PathBuf, (Vec<u8>, OwnRefs)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let tables = tables(git_dir)?;
    let lock = || {
        KNOWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if let Some((_, refs)) = lock()
        .get_or_insert_default()
        .get(git_dir)
        .filter(|(read_at, _)| *read_at == tables)
    {
        return Some(Ok(refs.clone()));
    }
    let refs = match ask(git_dir) {
        Ok(refs) => refs,
        Err(error) => return Some(Err(crate::unread::why_of(error))),
    };
    let mut known = lock();
    let known = known.get_or_insert_default();
    if known.len() >= REMEMBERED {
        known.clear();
    }
    known.insert(git_dir.to_path_buf(), (tables, refs.clone()));
    Some(Ok(refs))
}

fn ask(git_dir: &Path) -> crate::error::AppResult<OwnRefs> {
    use crate::git::exec::git_exec;
    super::gitdir::refuse_a_table_never_read(git_dir)?;
    // In the Git directory itself: it may be a worktree's or a submodule's, its folder unknown here.
    let listed = git_exec(
        git_dir,
        &[
            "--git-dir=.",
            "for-each-ref",
            "--include-root-refs",
            "--format=%(refname) %(symref)",
            "HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
        ],
    )?;
    let mut refs = OwnRefs::default();
    let mut head = false;
    for line in listed.lines() {
        match line.split_once(' ').unwrap_or((line, "")) {
            ("HEAD", names) => {
                head = true;
                refs.branch = Some(names.to_string()).filter(|names| !names.is_empty());
            }
            ("CHERRY_PICK_HEAD", _) => refs.cherry_pick = true,
            ("REVERT_HEAD", _) => refs.revert = true,
            _ => {}
        }
    }
    if !head {
        // On a branch with no commit yet, which is not listed.
        let names = git_exec(git_dir, &["--git-dir=.", "symbolic-ref", "HEAD"])?;
        refs.branch = Some(names.trim().to_string());
    }
    Ok(refs)
}
