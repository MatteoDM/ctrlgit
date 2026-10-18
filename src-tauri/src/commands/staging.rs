use crate::git::exec::{git_exec, git_exec_stdin};
use crate::git::parse::*;
use crate::types::*;

fn resolve_root(root: Option<String>, state: &crate::state::AppState) -> Result<String, String> {
    if let Some(r) = root {
        if !r.is_empty() {
            return Ok(r);
        }
    }
    let current_opt = state.current_repo.lock().map_err(|e| e.to_string())?.clone();
    current_opt.ok_or_else(|| "No repository selected".to_string())
}

#[tauri::command]
pub async fn get_working_state(
    root: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<WorkingState, String> {
    let r = resolve_root(root, &state)?;
    let output = git_exec(
        &r,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    ).map_err(|e| e.to_string())?;

    Ok(parse_status(&output))
}

#[tauri::command]
pub async fn stage(
    root: Option<String>,
    paths: Vec<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let r = resolve_root(root, &state)?;
    let mut args = vec!["add", "--"];
    for p in &paths {
        args.push(p);
    }
    git_exec(&r, &args).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn unstage(
    root: Option<String>,
    paths: Vec<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let r = resolve_root(root, &state)?;
    let has_head = git_exec(&r, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    let mut args = if has_head {
        vec!["restore", "--staged", "--"]
    } else {
        vec!["rm", "--cached", "-r", "--"]
    };
    for p in &paths {
        args.push(p);
    }
    git_exec(&r, &args).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn stage_all(
    root: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let r = resolve_root(root, &state)?;
    git_exec(&r, &["add", "--all"]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn unstage_all(
    root: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let r = resolve_root(root, &state)?;
    let has_head = git_exec(&r, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    if has_head {
        git_exec(&r, &["reset"]).map_err(|e| e.to_string())?;
    } else {
        git_exec(&r, &["rm", "--cached", "-r", "--", "."]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn discard(
    root: Option<String>,
    paths: Vec<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let r = resolve_root(root, &state)?;
    let working = get_working_state(Some(r.clone()), state).await?;
    let untracked_set: std::collections::HashSet<String> = working
        .unstaged
        .into_iter()
        .filter(|f| f.status == "?")
        .map(|f| f.path)
        .collect();

    let mut restore_paths = Vec::new();
    let mut clean_paths = Vec::new();

    for p in paths {
        if untracked_set.contains(&p) {
            clean_paths.push(p);
        } else {
            restore_paths.push(p);
        }
    }

    if !restore_paths.is_empty() {
        let mut args = vec!["restore", "--"];
        for p in &restore_paths {
            args.push(p);
        }
        git_exec(&r, &args).map_err(|e| e.to_string())?;
    }

    if !clean_paths.is_empty() {
        let mut args = vec!["clean", "-f", "--"];
        for p in &clean_paths {
            args.push(p);
        }
        git_exec(&r, &args).map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[tauri::command]
pub async fn discard_all(
    root: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let r = resolve_root(root, &state)?;
    let has_head = git_exec(&r, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    if has_head {
        git_exec(&r, &["restore", "--source=HEAD", "--staged", "--worktree", "--", "."])
            .map_err(|e| e.to_string())?;
    }
    git_exec(&r, &["clean", "-f", "-d", "--", "."]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn commit_changes(
    root: Option<String>,
    message: String,
    amend: bool,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let r = resolve_root(root, &state)?;
    let mut args = vec!["commit"];
    if amend {
        args.push("--amend");
    }
    if !message.trim().is_empty() {
        args.push("-m");
        args.push(&message);
    } else if amend {
        args.push("--no-edit");
    } else {
        return Err("A commit message is required".to_string());
    }

    git_exec(&r, &args).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_hunks(
    root: Option<String>,
    path: String,
    staged: bool,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<FileHunks, String> {
    let r = resolve_root(root, &state)?;
    let mut args = vec!["diff", "--no-color"];
    if staged {
        args.push("--cached");
    }
    args.push("--");
    args.push(&path);

    let output = git_exec(&r, &args).map_err(|e| e.to_string())?;
    Ok(parse_hunks(&output))
}

#[tauri::command]
pub async fn stage_hunk(
    root: Option<String>,
    _path: String,
    patch: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let r = resolve_root(root, &state)?;
    git_exec_stdin(&r, &["apply", "--cached", "-"], &patch).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn unstage_hunk(
    root: Option<String>,
    _path: String,
    patch: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let r = resolve_root(root, &state)?;
    git_exec_stdin(&r, &["apply", "--cached", "--reverse", "-"], &patch)
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn discard_hunk(
    root: Option<String>,
    _path: String,
    patch: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let r = resolve_root(root, &state)?;
    git_exec_stdin(&r, &["apply", "--reverse", "-"], &patch).map_err(|e| e.to_string())?;
    Ok(())
}
