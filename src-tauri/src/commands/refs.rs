use crate::git::exec::git_exec;
use crate::git::parse::*;
use crate::types::*;

#[tauri::command]
pub async fn get_branches(root: String) -> Result<Vec<Branch>, String> {
    let output = git_exec(
        &root,
        &[
            "for-each-ref",
            &format!("--format={}", REF_FORMAT),
            "refs/heads",
        ],
    ).map_err(|e| e.to_string())?;

    Ok(parse_branches(&output))
}

#[tauri::command]
pub async fn get_remote_branches(root: String) -> Result<Vec<NamedRef>, String> {
    let output = git_exec(
        &root,
        &[
            "for-each-ref",
            &format!("--format={}", REF_FORMAT),
            "refs/remotes",
        ],
    ).map_err(|e| e.to_string())?;

    let parsed = parse_refs(&output);
    Ok(parsed.remote_branches)
}

#[tauri::command]
pub async fn get_tags(root: String) -> Result<Vec<NamedRef>, String> {
    let output = git_exec(
        &root,
        &[
            "for-each-ref",
            &format!("--format={}", REF_FORMAT),
            "refs/tags",
        ],
    ).map_err(|e| e.to_string())?;

    Ok(parse_tags(&output))
}

#[tauri::command]
pub async fn get_stashes(root: String) -> Result<Vec<Stash>, String> {
    let output = git_exec(
        &root,
        &[
            "stash",
            "list",
            "-z",
            &format!("--format={}", STASH_FORMAT),
        ],
    ).map_err(|e| e.to_string())?;

    Ok(parse_stashes(&output))
}

#[tauri::command]
pub async fn get_worktrees(root: String) -> Result<Vec<Worktree>, String> {
    let output = git_exec(&root, &["worktree", "list", "--porcelain"])
        .map_err(|e| e.to_string())?;

    Ok(parse_worktrees(&output, &root))
}
