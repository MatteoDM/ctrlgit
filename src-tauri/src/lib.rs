pub mod commands;
pub mod config;
pub mod error;
pub mod git;
pub mod state;
pub mod types;
pub mod watcher;

use tauri::Manager;
use crate::config::load_config;
use crate::git::discover::discover_repos;
use crate::state::AppState;
use crate::watcher::start_watcher;

pub fn run() {
    let config = load_config();
    let app_state = AppState::new(config);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_fs::init())
        .manage(app_state)
        .setup(|app| {
            let handle = app.handle().clone();
            let state = app.state::<AppState>();

            // Check if a path argument was passed via command line
            let cli_target = std::env::args().nth(1).and_then(|arg| {
                let p = std::path::PathBuf::from(&arg);
                if p.exists() {
                    Some(p.canonicalize().unwrap_or(p).to_string_lossy().to_string())
                } else {
                    None
                }
            });

            // Discover repos in the target path, working directory and parent directory
            let mut search_paths = Vec::new();
            if let Some(ref target) = cli_target {
                search_paths.push(target.clone());
            }
            let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            search_paths.push(cwd.to_string_lossy().to_string());
            if let Some(parent) = cwd.parent() {
                search_paths.push(parent.to_string_lossy().to_string());
            }
            let discovered = discover_repos(search_paths);

            if !discovered.is_empty() {
                if let Ok(mut repos) = state.repos.lock() {
                    *repos = discovered.clone();
                }
                let first_root = if let Some(ref target) = cli_target {
                    discovered.iter()
                        .find(|r| r.root == *target || target.starts_with(&r.root))
                        .map(|r| r.root.clone())
                        .unwrap_or_else(|| discovered[0].root.clone())
                } else {
                    discovered[0].root.clone()
                };

                if let Ok(mut cur) = state.current_repo.lock() {
                    *cur = Some(first_root.clone());
                }
                if let Ok(w_handle) = start_watcher(&first_root, handle) {
                    if let Ok(mut w) = state.watcher.lock() {
                        *w = Some(w_handle);
                    }
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Repo
            commands::repo::ready,
            commands::repo::refresh,
            commands::repo::get_repos,
            commands::repo::select_repo,
            commands::repo::open_folder,
            commands::repo::open_in_new_window,
            commands::repo::get_state,
            commands::repo::set_scope,
            commands::repo::set_filter,
            // Graph
            commands::graph::get_commits,
            commands::graph::load_more,
            commands::graph::get_detail,
            commands::graph::get_patch,
            // Refs
            commands::refs::get_branches,
            commands::refs::get_remote_branches,
            commands::refs::get_tags,
            commands::refs::get_stashes,
            commands::refs::get_worktrees,
            // Ops
            commands::ops::fetch,
            commands::ops::pull,
            commands::ops::push,
            commands::ops::checkout,
            commands::ops::create_branch,
            commands::ops::delete_branch,
            commands::ops::rename_branch,
            commands::ops::create_tag,
            commands::ops::delete_tag,
            commands::ops::merge,
            commands::ops::rebase,
            commands::ops::reset,
            commands::ops::cherry_pick,
            commands::ops::cherry_pick_multiple,
            commands::ops::interactive_cherry_pick,
            commands::ops::reword_commit,
            commands::ops::revert,
            commands::ops::revert_multiple,
            commands::ops::stash_push,
            commands::ops::stash_apply,
            commands::ops::stash_pop,
            commands::ops::stash_drop,
            commands::ops::undo,
            commands::ops::sync_action,
            commands::ops::git_action,
            // Staging
            commands::staging::get_working_state,
            commands::staging::stage,
            commands::staging::unstage,
            commands::staging::stage_all,
            commands::staging::unstage_all,
            commands::staging::discard,
            commands::staging::discard_all,
            commands::staging::commit_changes,
            commands::staging::get_hunks,
            commands::staging::stage_hunk,
            commands::staging::unstage_hunk,
            commands::staging::discard_hunk,
            // Diff
            commands::diff::get_file_diff,
            commands::diff::get_commit_diff,
            commands::diff::get_comparison,
            commands::diff::get_file_blame,
            // Search
            commands::search::search_loaded,
            commands::search::search_history,
            commands::search::find_commits,
            // Ops extended
            commands::ops::clone_repo,
            // Config
            config::get_app_config,
            config::set_app_config_key,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
