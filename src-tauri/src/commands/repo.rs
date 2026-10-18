use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use crate::error::AppResult;
use crate::git::discover::{discover_repos, find_repo_root};
use crate::git::exec::git_exec;
use crate::git::parse::*;
use crate::state::AppState;
use crate::types::*;
use crate::watcher::start_watcher;

#[tauri::command]
pub async fn get_repos(state: State<'_, AppState>) -> Result<Vec<RepoInfo>, String> {
    let repos = state.repos.lock().map_err(|e| e.to_string())?.clone();
    Ok(repos)
}

#[tauri::command]
pub async fn select_repo(
    root: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<RepoState, String> {
    let path = PathBuf::from(&root);
    if !path.exists() {
        return Err(format!("Repository path does not exist: {}", root));
    }

    // Update current repo
    {
        let mut cur = state.current_repo.lock().map_err(|e| e.to_string())?;
        *cur = Some(root.clone());
    }

    // Reset limit and active filters
    if let Ok(mut limit) = state.commit_limit.lock() {
        *limit = 100;
    }
    if let Ok(mut sc) = state.scope.lock() {
        *sc = None;
    }
    if let Ok(mut fl) = state.filter.lock() {
        *fl = None;
    }

    // Start or replace watcher
    if let Ok(handle) = start_watcher(&root, app) {
        if let Ok(mut watcher_lock) = state.watcher.lock() {
            *watcher_lock = Some(handle);
        }
    }

    let repo_state = assemble_repo_state(&root, &state).map_err(|e| e.to_string())?;
    Ok(repo_state)
}

#[tauri::command]
pub async fn open_folder(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Option<String>, String> {
    let folder = app.dialog().file().blocking_pick_folder();
    if let Some(folder_path) = folder {
        let path_buf = folder_path
            .as_path()
            .ok_or_else(|| "Failed to get selected path".to_string())?
            .to_path_buf();
        let path_str = path_buf.to_string_lossy().to_string();

        let discovered = discover_repos(vec![path_str.clone()]);
        if !discovered.is_empty() {
            {
                let mut repos = state.repos.lock().map_err(|e| e.to_string())?;
                for repo in &discovered {
                    if !repos.iter().any(|r| r.root == repo.root) {
                        repos.push(repo.clone());
                    }
                }
            }

            let first_root = discovered[0].root.clone();
            let _ = select_repo(first_root.clone(), state, app).await?;
            return Ok(Some(first_root));
        } else if let Some(root) = find_repo_root(&path_buf) {
            let root_str = root.to_string_lossy().to_string();
            let name = path_buf
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "repo".to_string());
            let repo_info = RepoInfo {
                root: root_str.clone(),
                name,
            };
            {
                let mut repos = state.repos.lock().map_err(|e| e.to_string())?;
                if !repos.iter().any(|r| r.root == repo_info.root) {
                    repos.push(repo_info);
                }
            }
            let _ = select_repo(root_str.clone(), state, app).await?;
            return Ok(Some(root_str));
        }
        return Ok(Some(path_str));
    }
    Ok(None)
}

#[tauri::command]
pub async fn ready() -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub async fn refresh(state: State<'_, AppState>, app: AppHandle) -> Result<(), String> {
    let current_opt = state.current_repo.lock().map_err(|e| e.to_string())?.clone();
    if let Some(root) = current_opt {
        let repo_state = assemble_repo_state(&root, &state).map_err(|e| e.to_string())?;
        use tauri::Emitter;
        let _ = app.emit("repo-state", repo_state);
    }
    Ok(())
}

#[tauri::command]
pub async fn get_state(state: State<'_, AppState>) -> Result<Option<RepoState>, String> {
    let current_opt = state.current_repo.lock().map_err(|e| e.to_string())?.clone();
    match current_opt {
        Some(root) => {
            let repo_state = assemble_repo_state(&root, &state).map_err(|e| e.to_string())?;
            Ok(Some(repo_state))
        }
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn set_scope(
    scope: Option<Scope>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    {
        let mut s = state.scope.lock().map_err(|e| e.to_string())?;
        *s = scope;
    }
    refresh(state, app).await
}

#[tauri::command]
pub async fn set_filter(
    filter: Option<Filter>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    {
        let mut f = state.filter.lock().map_err(|e| e.to_string())?;
        *f = filter;
    }
    refresh(state, app).await
}

pub fn assemble_repo_state(root: &str, state: &AppState) -> AppResult<RepoState> {
    let repo_path = Path::new(root);
    let name = repo_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo")
        .to_string();

    let head = git_exec(root, &["rev-parse", "--verify", "--quiet", "HEAD"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let branch = git_exec(root, &["symbolic-ref", "--quiet", "HEAD"])
        .ok()
        .map(|s| s.trim().replace("refs/heads/", ""))
        .filter(|s| !s.is_empty());

    let refs_out = git_exec(root, &["for-each-ref", &format!("--format={}", REF_FORMAT)]).unwrap_or_default();
    let parsed_refs = parse_refs(&refs_out);

    let stash_out = git_exec(root, &["stash", "list", "-z", &format!("--format={}", STASH_FORMAT)]).unwrap_or_default();
    let stashes = parse_stashes(&stash_out);

    let worktree_out = git_exec(root, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    let worktrees = parse_worktrees(&worktree_out, root);

    let remote_out = git_exec(root, &["remote"]).unwrap_or_default();
    let remotes = parse_remotes(&remote_out);

    let status_out = git_exec(root, &["status", "--porcelain=v1", "-z", "--untracked-files=all"]).unwrap_or_default();
    let working = parse_status(&status_out);

    let identity_out = git_exec(root, &["config", "--get-regexp", "^user\\.(name|email)$"]).unwrap_or_default();
    let identity = parse_identity(&identity_out);

    let op = detect_operation(repo_path);

    let bisect = detect_bisect(root);

    let commit_limit = state.commit_limit.lock().map(|l| *l).unwrap_or(100);
    let count_arg = format!("--max-count={}", commit_limit);

    let current_scope = state.scope.lock().map(|s| s.clone()).unwrap_or(None);
    let current_filter = state.filter.lock().map(|f| f.clone()).unwrap_or(None);

    let mut log_args: Vec<String> = vec![
        "log".to_string(),
        "-z".to_string(),
        count_arg,
        format!("--format={}", LOG_FORMAT),
    ];

    let mut path_arg: Option<String> = None;

    if let Some(ref filter) = current_filter {
        match filter {
            Filter::Path { path, .. } => {
                path_arg = Some(path.clone());
            }
            Filter::Ref { r#ref, .. } => {
                log_args.push(r#ref.clone());
            }
            Filter::Message { query } => {
                log_args.push(format!("--grep={}", query));
            }
            Filter::Author { query } => {
                log_args.push(format!("--author={}", query));
            }
            Filter::Pickaxe { query } => {
                log_args.push("-S".to_string());
                log_args.push(query.clone());
            }
            Filter::Regex { query } => {
                log_args.push("-G".to_string());
                log_args.push(query.clone());
            }
        }
    }

    if !matches!(current_filter, Some(Filter::Ref { .. })) {
        match &current_scope {
            Some(Scope::Current) => {
                log_args.push("HEAD".to_string());
            }
            Some(Scope::Local) => {
                log_args.push("--branches".to_string());
            }
            Some(Scope::Refs { refs }) => {
                for r in refs {
                    log_args.push(r.clone());
                }
            }
            None => {
                log_args.push("--all".to_string());
            }
        }
    }

    if let Some(p) = path_arg {
        log_args.push("--".to_string());
        log_args.push(p);
    }

    // Commit log with dynamic limit, scope and filter
    let str_log_args: Vec<&str> = log_args.iter().map(|s| s.as_str()).collect();
    let log_out = git_exec(root, &str_log_args).unwrap_or_default();
    let commits = parse_log(&log_out);
    let has_more = commits.len() >= commit_limit;

    let rows: Vec<Row> = commits
        .into_iter()
        .map(|commit| Row {
            hash: commit.hash,
            parents: commit.parents,
            author: commit.author,
            email: commit.email,
            date: commit.date,
            subject: commit.subject,
            graph: GraphRow {
                col: 0,
                color: 0,
                top: Vec::new(),
                bottom: Vec::new(),
            },
        })
        .collect();

    let recent_moves = git_exec(root, &["reflog", "--max-count=50", "--format=%gs", "HEAD"]).unwrap_or_default();
    let recent_branches = parse_recent_branches(&recent_moves, &parsed_refs.branches, branch.as_deref());

    let conflict_files: Vec<ConflictFile> = working
        .conflicts
        .iter()
        .map(|c| ConflictFile {
            path: c.path.clone(),
            conflicts: 1,
            resolvable: Vec::new(),
        })
        .collect();

    let github = detect_github_info(root);

    let repos = state.repos.lock().map(|r| r.clone()).unwrap_or_default();

    let config = state.config.lock().map(|c| c.clone()).unwrap_or_default();

    let changes_count = working.staged.len() + working.unstaged.len() + working.conflicts.len();

    Ok(RepoState {
        root: root.to_string(),
        name,
        head,
        branch,
        branches: parsed_refs.branches,
        remote_branches: parsed_refs.remote_branches,
        tags: parsed_refs.tags,
        stashes,
        worktrees,
        submodules: detect_submodules(root),
        remotes,
        rows,
        has_more,
        changes: changes_count,
        working,
        conflict_files,
        operation: op,
        bisect,
        identity,
        filter: current_filter,
        scope: current_scope,
        recent_branches,
        favorites: Vec::new(),
        default_pull: if config.pull_rebase {
            if config.pull_autostash { "pullRebaseAutostash".to_string() } else { "pullRebase".to_string() }
        } else if config.pull_autostash {
            "pullAutostash".to_string()
        } else {
            "pull".to_string()
        },
        repos,
        github,
        pulls: HashMap::new(),
        agents_window: false,
        worktrees_root: Some(config.worktrees_folder),
        open_branches: config.branches_open_in,
        home: None,
        parent_repo: git_exec(root, &["rev-parse", "--show-superproject-working-tree"])
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(|p| {
                let name = Path::new(&p)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("repo")
                    .to_string();
                RepoInfo { root: p, name }
            }),
    })
}

fn detect_operation(repo_path: &Path) -> Option<String> {
    let git_dir = repo_path.join(".git");
    if git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists() {
        return Some("rebase".to_string());
    }
    if git_dir.join("MERGE_HEAD").exists() {
        return Some("merge".to_string());
    }
    if git_dir.join("CHERRY_PICK_HEAD").exists() {
        return Some("cherry-pick".to_string());
    }
    if git_dir.join("REVERT_HEAD").exists() {
        return Some("revert".to_string());
    }
    if git_dir.join("sequencer/todo").exists() {
        if let Ok(todo) = fs::read_to_string(git_dir.join("sequencer/todo")) {
            if todo.starts_with("revert") {
                return Some("revert".to_string());
            }
            return Some("cherry-pick".to_string());
        }
    }
    None
}

fn detect_bisect(root: &str) -> Option<Bisect> {
    let out = git_exec(root, &["for-each-ref", "--format=%(refname) %(objectname)", "refs/bisect"]).ok()?;
    if out.trim().is_empty() {
        return None;
    }
    let (good, bad, skipped) = parse_bisect_refs(&out);
    Some(Bisect {
        good,
        bad,
        skipped,
        suspects: None,
    })
}

fn parse_recent_branches(subjects: &str, branches: &[Branch], current: Option<&str>) -> Vec<String> {
    let branch_names: std::collections::HashSet<&str> = branches.iter().map(|b| b.name.as_str()).collect();
    let mut recent = Vec::new();

    for line in subjects.lines() {
        if let Some(rest) = line.strip_prefix("checkout: moving from ") {
            if let Some(pos) = rest.find(" to ") {
                let from = &rest[..pos];
                let to = &rest[pos + 4..];
                for candidate in [to, from] {
                    if Some(candidate) != current
                        && branch_names.contains(candidate)
                        && !recent.contains(&candidate.to_string())
                    {
                        recent.push(candidate.to_string());
                    }
                }
            }
        }
        if recent.len() >= 5 {
            break;
        }
    }

    recent
}

fn detect_github_info(root: &str) -> Option<GitHubInfo> {
    let out = git_exec(root, &["remote", "get-url", "origin"]).ok()?;
    let url = out.trim();
    // Match git@github.com:owner/repo.git or https://github.com/owner/repo.git
    if url.contains("github.com") {
        let path_part = if let Some(idx) = url.find("github.com:") {
            &url[idx + 11..]
        } else if let Some(idx) = url.find("github.com/") {
            &url[idx + 11..]
        } else {
            return None;
        };
        let clean = path_part.trim_end_matches(".git").trim_matches('/');
        let parts: Vec<&str> = clean.split('/').collect();
        if parts.len() >= 2 {
            return Some(GitHubInfo {
                owner: parts[0].to_string(),
                repo: parts[1].to_string(),
            });
        }
    }
    None
}

#[tauri::command]
pub async fn open_in_new_window(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(format!("Path does not exist: {}", path));
    }
    let canonical = p.canonicalize().unwrap_or(p);
    let path_str = canonical.to_string_lossy().to_string();

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe)
        .arg(&path_str)
        .spawn()
        .map_err(|e| format!("Failed to launch new instance: {}", e))?;
    Ok(())
}
