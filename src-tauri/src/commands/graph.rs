use crate::git::exec::git_exec;
use crate::git::parse::*;
use crate::types::*;

#[tauri::command]
pub async fn get_commits(
    root: String,
    offset: usize,
    limit: usize,
) -> Result<Vec<Row>, String> {
    let skip_arg = format!("--skip={}", offset);
    let count_arg = format!("--max-count={}", limit);
    let format_arg = format!("--format={}", LOG_FORMAT);

    let output = git_exec(
        &root,
        &[
            "log",
            "-z",
            &skip_arg,
            &count_arg,
            &format_arg,
            "--all",
        ],
    ).map_err(|e| e.to_string())?;

    let commits = parse_log(&output);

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

    Ok(rows)
}

#[tauri::command]
pub async fn load_more(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<crate::types::RepoState, String> {
    let current_opt = state.current_repo.lock().map_err(|e| e.to_string())?.clone();
    let root = current_opt.ok_or_else(|| "No repository selected".to_string())?;

    if let Ok(mut limit) = state.commit_limit.lock() {
        *limit += 100;
    }

    crate::commands::repo::assemble_repo_state(&root, &state).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_detail(
    root: Option<String>,
    hash: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Option<CommitDetail>, String> {
    let r = crate::commands::diff::resolve_root(root, &state)?;
    let format_arg = format!("--format={}", DETAIL_FORMAT);
    let detail_out = git_exec(&r, &["show", "-s", "-z", &format_arg, &hash])
        .map_err(|e| e.to_string())?;

    let files_out = git_exec(
        &r,
        &["diff-tree", "-r", "--root", "--no-commit-id", "--name-status", "-z", "-m", "--first-parent", &hash],
    ).unwrap_or_default();

    let files = parse_diff_stat(&files_out);

    let mut detail = parse_commit_detail(&detail_out, files);

    // If this commit has a 3rd parent (e.g. untracked files stash commit hash^3)
    if let Ok(untracked_files_out) = git_exec(
        &r,
        &["diff-tree", "-r", "--root", "--no-commit-id", "--name-status", "-z", &format!("{}^3", hash)],
    ) {
        let untracked_files = parse_diff_stat(&untracked_files_out);
        if !untracked_files.is_empty() {
            if let Some(ref mut d) = detail {
                d.untracked = Some(UntrackedFiles {
                    hash: format!("{}^3", hash),
                    files: untracked_files,
                });
            }
        }
    }

    Ok(detail)
}

#[tauri::command]
pub async fn get_patch(
    root: Option<String>,
    hash: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Option<Vec<FilePatch>>, String> {
    let r = crate::commands::diff::resolve_root(root, &state)?;
    let files_out = git_exec(
        &r,
        &["diff-tree", "-r", "--root", "--no-commit-id", "--name-status", "-z", "-m", "--first-parent", &hash],
    ).map_err(|e| e.to_string())?;
    let files = parse_diff_stat(&files_out);

    let patch_out = git_exec(
        &r,
        &["show", "--patch", "-m", "--first-parent", "--no-color", "--submodule=short", &hash],
    ).map_err(|e| e.to_string())?;

    let patches = parse_patch(&files, &patch_out, 5000);
    Ok(patches)
}
