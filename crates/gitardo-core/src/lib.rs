pub mod config;
pub mod error;
pub mod git;
pub mod ops;
pub mod repo;
pub mod types;
pub mod watcher;

pub use config::GitardoConfig;
pub use error::{AppError, AppResult};
pub use git::exec::{clear_git_command_log, get_git_command_log, get_git_command_log_summary, git_exec, git_exec_stdin, log_git_command, GitCommandLogEntry};
pub use ops::*;
pub use repo::*;
pub use types::*;
pub use watcher::*;
