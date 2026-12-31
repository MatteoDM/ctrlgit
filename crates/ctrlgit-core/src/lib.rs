pub mod account_credentials;
pub mod ai;
pub use ai::*;
pub mod askpass;
pub mod autolinks;
pub mod avatars;
pub mod bisect;
pub mod ci_status;
pub mod commit_message;
pub mod commit_search;
pub mod config;
mod config_merge;
pub mod conflict_text;
pub mod contained;
pub mod crash_log;
pub mod credential_cache;
pub mod difftool;
pub mod encoding;
pub mod error;
pub mod forge;
pub use forge::*;
pub mod fuzzy;
pub mod git;
#[cfg(test)]
#[path = "../tests/common/held_shell.rs"]
mod held_shell;
pub mod hex_diff;
pub mod history_search;
pub mod hooks;
pub mod hosting;
pub mod inline_diff;
pub mod interactive_rebase;
pub mod launch_env;
pub mod mergetool;
pub mod ops;
mod over_repositories;
pub mod perf_report;
pub mod prefetch;
pub mod remote_tags;
pub mod repo;
pub mod rows;
pub mod secrets;
pub mod ssh;
pub mod templates;
#[cfg(test)]
mod test_http;
#[cfg(test)]
mod test_isolation;
pub mod text_diff;
pub mod trash;
pub mod trust;
mod trust_batch;
pub mod trust_keys;
pub mod trust_nested;
pub mod types;
mod unread;
pub mod update_check;
pub mod watcher;
pub mod whole_files;
mod worker_pool;

pub use bisect::*;
pub use commit_search::CommitSearchQuery;
pub use config::CtrlGitConfig;
pub use error::{AppError, AppResult};
pub use fuzzy::*;
pub use git::exec::{
    GitCommandLogEntry, clear_git_command_log, get_git_command_log, get_git_command_log_summary,
    git_exec, git_exec_bytes, git_exec_env, git_exec_stdin, git_exec_stdin_env,
    git_exec_without_prompts, log_git_command,
};
pub use hex_diff::*;
pub use interactive_rebase::*;
pub use ops::*;
pub use repo::*;
pub use types::*;
pub use unread::NOT_NOW;
pub use watcher::*;
