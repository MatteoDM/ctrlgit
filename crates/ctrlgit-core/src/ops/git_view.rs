//! *Refresh Git's View*: makes `git status` see the files as they are again, when its caches
//! missed changes (review 2026-11-20, section 4).

use crate::error::{AppError, AppResult};
use crate::git::exec::git_exec_env;
use crate::git::status_choice;

/// What [`refresh_git_view`] says when it worked.
pub const GIT_VIEW_REFRESHED: &str =
    "Git's view of the working tree is up to date: git status sees the files as they are";

/// Rewrites the index from the files themselves, without git's untracked cache (its list of
/// each folder's untracked files) and file system monitor: `git -c core.fsmonitor=false -c
/// core.untrackedCache=false status --porcelain` *with* git's optional locks, so the index is
/// written. The next `git status`, CtrlGit's or one in a terminal, builds both caches again
/// from the files. The configuration is not touched.
///
/// Without the locks (as CtrlGit's reads run) the index is not written and nothing is
/// repaired; `git update-index --refresh` repairs the monitor's view but not the untracked
/// cache. Afterwards `git status` is compared with CtrlGit's own read: an error says when it
/// still differs (another git holding `index.lock`, for one).
pub fn refresh_git_view(root: &str) -> AppResult<String> {
    // `git_command` puts `-c core.fsmonitor=false` first.
    git_exec_env(
        root,
        &["-c", "core.untrackedCache=false", "status", "--porcelain"],
        &[("GIT_OPTIONAL_LOCKS", "1")],
    )?;
    status_choice::forget(Some(root));
    if crate::git::inproc::enabled()
        && let Ok(before) = crate::git::inproc::status_porcelain(root)
    {
        let git = crate::repo::working_status_with_git(root)?;
        if let Ok(after) = crate::git::inproc::status_porcelain(root)
            && status_choice::judge(root, &before, &git, &after)
                == status_choice::Judgement::Disagrees
        {
            return Err(AppError::General(
                "git status still disagrees with the files: another git may be writing the \
                 index (.git/index.lock). Try again once it is done."
                    .to_string(),
            ));
        }
    }
    Ok(GIT_VIEW_REFRESHED.to_string())
}
