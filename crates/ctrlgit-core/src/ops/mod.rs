//! Every Git operation CtrlGit runs, one module per subject. Each module is re-exported here,
//! so `ops::push` (and `ctrlgit_core::push`) name what they always named.

use crate::error::{AppError, AppResult};
use crate::git::exec::{
    git_exec, git_exec_bytes, git_exec_env, git_exec_stdin, git_exec_stdin_raw, git_exec_stream,
};
use crate::git::head::commit_checked_out;
use crate::git::parse::*;
use crate::types::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

mod branch;
mod clone;
pub(crate) mod commands_ahead;
mod conflict;
mod diff;
mod ended;
mod git_view;
mod gitignore;
mod grep;
mod head_moves;
mod held_files;
mod hidden_autostash;
mod history;
mod in_progress;
mod index;
mod init;
mod leaving;
mod left_behind;
mod letter_case;
mod lfs;
mod line_history;
mod lost;
mod nested;
mod operation;
mod partial;
mod patch;
mod permissions;
mod picked_lines;
mod preview;
mod prune;
mod pull_steps;
mod range_diff;
mod refused_merge;
mod remote;
mod replay;
mod restore;
mod reword;
mod set_aside;
mod sparse;
pub(crate) mod sparse_untracked;
mod speedups;
mod stash;
mod submodule;
mod submodule_fetch;
mod submodule_push;
mod tag;
mod tools;
mod twin_blocks;
mod undo;
mod working_tree_guard;
mod working_tree_preview;
mod worktree;
mod worktree_loss;

pub use branch::*;
pub use clone::*;
pub use commands_ahead::{
    CommandsAhead, FILE_NAME as REBASE_COMMANDS_FILE, keep_commands_in, let_commands_run,
};
pub use conflict::*;
pub use diff::*;
pub use git_view::*;
pub use gitignore::*;
pub use grep::*;
pub use hidden_autostash::{PUT_IN_THE_STASH_LIST, list_the_autostash, note_of};
pub(crate) use hidden_autostash::{after_a_rebase, left_by_a_merge, with_the_changes_back};
pub use history::*;
pub use in_progress::*;
pub use index::*;
pub use init::*;
pub use left_behind::{
    CommitsLeft, NO_LONGER_IN_THE_BRANCH, ON_NO_BRANCH, and_left, commits_only_a_remote_has,
    commits_only_in, with_what_head_leaves, with_what_submodules_leave,
};
pub(crate) use left_behind::{by_a_checkout, by_the_bisect, detached_at};
pub(crate) use letter_case::refs_ignore_case;
pub use letter_case::{git_refuses_the_name, taken_in_another_case, twin_sentence};
pub use lfs::*;
pub use line_history::*;
pub use lost::*;
pub use nested::*;
pub use operation::*;
pub use partial::*;
pub use patch::*;
pub use picked_lines::*;
pub use preview::*;
pub(crate) use prune::{Pruning, RemoteFetch};
pub use range_diff::*;
pub use remote::*;
pub use replay::*;
pub use restore::*;
pub use reword::*;
pub use set_aside::*;
pub use sparse::*;
pub use speedups::*;
pub use stash::*;
pub use submodule::*;
pub use submodule_fetch::NotEntered;
pub(crate) use submodule_fetch::{updates_submodules, with_submodules};
pub use submodule_push::*;
pub use tag::*;
pub use tools::*;
pub use undo::*;
pub(crate) use working_tree_guard::{
    deleted_for_a_file, holds_something_in, refuse_repositories_a_fast_forward_deletes,
    refuse_repositories_deleted, repositories_a_move_deletes,
};
pub use working_tree_preview::*;
pub use worktree::*;
pub use worktree_loss::{
    ForgottenWorktree, UnsentCommit, UnsentSubmodule, WorktreeLoss, forgotten_worktrees,
    submodule_clone_loss, worktree_loss,
};

#[cfg(test)]
mod editor_name_tests;
#[cfg(test)]
mod platform_tests;
#[cfg(test)]
mod rerere_and_lfs_tests;
#[cfg(test)]
mod tests;

/// Refuses a revision, reference or remote name that git would read as an option. git accepts
/// reference names that start with `-` (`refs/tags/--output=<file>`), and a remote hands them out
/// with any fetch; passed on a command line, `--output=<file>` makes `git diff` or `git log`
/// write over that file, and a branch named `-f` makes `git checkout` throw changes away. Spaces before
/// the dash do not hide it: some callers take them off after.
pub(crate) fn not_an_option<'a>(value: &'a str, what: &str) -> AppResult<&'a str> {
    if value.trim_start().starts_with('-') {
        return Err(AppError::General(format!(
            "'{value}' is not a valid {what}: git would read it as an option."
        )));
    }
    Ok(value)
}

/// Whether `path`, written in a file CtrlGit keeps in the Git directory, is one of the working tree, from
/// its top with `/`: nothing above it, no place of its own, and nothing in a Git folder.
pub(crate) fn is_a_path_of_the_working_tree(path: &str) -> bool {
    // The characters HFS+ leaves out of a name, as git knows them (`core.protectHFS`).
    let unseen = |c: char| matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}');
    let plain = |part: &str| {
        let mut of = Path::new(part).components();
        matches!(
            (of.next(), of.next()),
            (Some(std::path::Component::Normal(name)), None) if name == part
        ) && !part.replace(unseen, "").eq_ignore_ascii_case(".git")
    };
    path.split('/').all(plain) && !git_refuses_the_name(path)
}

/// `error`, when it is git refusing the option `--<option>` it doesn't know yet, said with the
/// version `what` needs and the one in use (`git --version` in `root`): the README asks for a recent enough git, but nothing checks it, and
/// LTS distributions ship older ones (Ubuntu 22.04 has 2.34).
fn needs_newer_git(
    root: &str,
    error: AppError,
    option: &str,
    version: &str,
    what: &str,
) -> AppError {
    let text = error.to_string();
    let refused = [
        format!("unknown option `{option}'"),
        format!("unknown option '{option}'"),
    ]
    .iter()
    .any(|refusal| text.contains(refusal.as_str()));
    if !refused {
        return error;
    }
    let installed = git_exec(root, &["--version"]).unwrap_or_default();
    let installed = installed.trim();
    AppError::GitError(if installed.is_empty() {
        format!("{what} needs Git {version} or newer.")
    } else {
        format!("{what} needs Git {version} or newer; this is {installed}.")
    })
}

/// A boolean of the configuration git reads for `root` (every file, includes):
/// `git config --type=bool --get <key>`, read in process when possible. `None` when unset.
pub fn config_bool(root: &str, key: &str) -> Option<bool> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_state::config_bool(root, key) {
            Ok(value) => return value,
            Err(e) => log::debug!("in-process config {key} fell back to git: {e}"),
        }
    }
    git_exec(root, &["config", "--type=bool", "--get", key])
        .ok()
        .map(|value| value.trim() == "true")
}
