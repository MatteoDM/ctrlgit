use std::sync::Mutex;
use crate::config::AppConfig;
use crate::types::{Filter, RepoInfo, Scope};
use crate::watcher::WatcherHandle;

pub struct AppState {
    pub current_repo: Mutex<Option<String>>,
    pub commit_limit: Mutex<usize>,
    pub scope: Mutex<Option<Scope>>,
    pub filter: Mutex<Option<Filter>>,
    pub repos: Mutex<Vec<RepoInfo>>,
    pub watcher: Mutex<Option<WatcherHandle>>,
    pub config: Mutex<AppConfig>,
}

impl AppState {
    pub fn new(config: AppConfig) -> Self {
        Self {
            current_repo: Mutex::new(None),
            commit_limit: Mutex::new(100),
            scope: Mutex::new(None),
            filter: Mutex::new(None),
            repos: Mutex::new(Vec::new()),
            watcher: Mutex::new(None),
            config: Mutex::new(config),
        }
    }
}
