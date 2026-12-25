//! Where git keeps the uncommitted changes it sets aside before a pull, a merge or a rebase
//! (`--autostash`): `MERGE_AUTOSTASH`, or the `autostash` file of the rebase's folder. Neither is
//! in the list of stashes. git puts them back when the operation ends; one stopped before it began
//! leaves them there, and nothing shows them.

use super::*;

/// Whether a merge, a pull or a rebase has uncommitted changes set aside in the repository of the
/// worktree at `root`, in this worktree or in any other. A few probes per worktree, no git process;
/// with the reftable format, where `MERGE_AUTOSTASH` is no file, one.
pub(crate) fn changes_set_aside_anywhere(root: &str) -> bool {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return false;
    };
    let linked: Vec<PathBuf> = std::fs::read_dir(dirs.common_dir.join("worktrees"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    let mut git_dirs = std::iter::once(&dirs.common_dir).chain(&linked);
    if git_dirs.any(|dir| {
        dir.join("MERGE_AUTOSTASH").is_file()
            || dir.join("rebase-merge/autostash").is_file()
            || dir.join("rebase-apply/autostash").is_file()
    }) {
        return true;
    }
    if !dirs.common_dir.join("reftable").is_dir() {
        return false;
    }
    let mut args = vec![
        "rev-parse".to_string(),
        "--revs-only".to_string(),
        "main-worktree/MERGE_AUTOSTASH".to_string(),
    ];
    args.extend(linked.iter().filter_map(|dir| {
        let name = dir.file_name()?.to_str()?;
        Some(format!("worktrees/{name}/MERGE_AUTOSTASH"))
    }));
    git_exec(root, &args).is_ok_and(|found| !found.trim().is_empty())
}
