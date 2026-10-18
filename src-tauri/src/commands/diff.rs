use crate::git::exec::git_exec;
use crate::git::parse::*;
use crate::types::*;

pub fn resolve_root(root: Option<String>, state: &crate::state::AppState) -> Result<String, String> {
    if let Some(r) = root {
        if !r.is_empty() {
            return Ok(r);
        }
    }
    let current_opt = state.current_repo.lock().map_err(|e| e.to_string())?.clone();
    current_opt.ok_or_else(|| "No repository selected".to_string())
}

#[tauri::command]
pub async fn get_file_diff(
    root: Option<String>,
    source: DiffSource,
    file: FileChange,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<String, String> {
    let r = resolve_root(root, &state)?;
    let mut args = vec!["diff", "--no-color", "--no-ext-diff", "--submodule=short"];

    let hash_ref;
    let parent_ref;
    match &source {
        DiffSource::Commit { hash, parent } => {
            if let Some(p) = parent {
                parent_ref = p.clone();
                args.push(&parent_ref);
                hash_ref = hash.clone();
                args.push(&hash_ref);
            } else if git_exec(&r, &["rev-parse", "--verify", &format!("{}^1", hash)]).is_ok() {
                parent_ref = format!("{}^1", hash);
                args.push(&parent_ref);
                hash_ref = hash.clone();
                args.push(&hash_ref);
            } else {
                hash_ref = format!("{}^!", hash);
                args.push(&hash_ref);
            }
        }
        DiffSource::Worktree => {
            args.push("HEAD");
        }
        DiffSource::Staged => {
            args.push("--cached");
        }
        DiffSource::Unstaged | DiffSource::Conflict => {
            // standard diff against working tree
        }
        DiffSource::Compare { from, to } => {
            args.push(from.as_str());
            args.push(to.as_str());
        }
    }

    args.push("--");
    args.push(&file.path);

    // If file is untracked and status is '?', standard diff will return empty
    if file.status == "?" {
        if let Ok(untracked_diff) = git_exec(
            &r,
            &["diff", "--no-color", "--no-index", "/dev/null", &file.path],
        ) {
            return Ok(untracked_diff);
        }
    }

    let output = git_exec(&r, &args).unwrap_or_default();
    Ok(output)
}

#[tauri::command]
pub async fn get_commit_diff(
    root: Option<String>,
    hash: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Vec<FilePatch>, String> {
    let r = resolve_root(root, &state)?;
    let files_out = git_exec(
        &r,
        &["diff-tree", "-r", "--root", "--no-commit-id", "--name-status", "-z", "-m", "--first-parent", &hash],
    ).map_err(|e| e.to_string())?;

    let files = parse_diff_stat(&files_out);

    let patch_out = git_exec(
        &r,
        &["show", "--patch", "-m", "--first-parent", "--no-color", "--submodule=short", &hash],
    ).map_err(|e| e.to_string())?;

    let patches = parse_patch(&files, &patch_out, 5000).unwrap_or_default();
    Ok(patches)
}

#[tauri::command]
pub async fn get_comparison(
    root: Option<String>,
    from: String,
    to: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Comparison, String> {
    let r = resolve_root(root, &state)?;
    let output = git_exec(&r, &["diff", "--no-color", "--name-status", "-z", &from, &to])
        .map_err(|e| e.to_string())?;
    let files = parse_diff_stat(&output);
    Ok(Comparison { from, to, files })
}

#[tauri::command]
pub async fn get_file_blame(
    root: Option<String>,
    path: String,
    revision: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<FileBlameResult, String> {
    let r = resolve_root(root, &state)?;
    let mut args = vec!["blame", "--line-porcelain"];
    let rev_str;
    if let Some(rev) = &revision {
        rev_str = rev.clone();
        args.push(&rev_str);
    }
    args.push("--");
    args.push(&path);

    let blame_out = git_exec(&r, &args).map_err(|e| e.to_string())?;
    let lines = parse_blame(&blame_out);

    let content_out = if let Some(rev) = &revision {
        git_exec(&r, &["show", &format!("{}:{}", rev, path)]).unwrap_or_default()
    } else {
        std::fs::read_to_string(std::path::Path::new(&r).join(&path)).unwrap_or_default()
    };
    let content: Vec<String> = content_out.lines().map(|s| s.to_string()).collect();

    Ok(FileBlameResult {
        path,
        revision,
        lines,
        content,
    })
}
