pub mod config;
pub mod error;
pub mod git;
pub mod ops;
pub mod repo;
pub mod types;
pub mod watcher;

pub use config::GitardoConfig;
pub use error::{AppError, AppResult};
pub use ops::*;
pub use repo::*;
pub use types::*;
pub use watcher::*;
