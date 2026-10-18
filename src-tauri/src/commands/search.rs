use crate::git::exec::git_exec;
use crate::types::*;

#[tauri::command]
pub async fn search_loaded(
    rows_json: String,
    query: String,
) -> Result<Vec<String>, String> {
    let rows: Vec<Row> = serde_json::from_str(&rows_json).map_err(|e| e.to_string())?;
    let q = query.to_lowercase();

    let matched_hashes: Vec<String> = rows
        .into_iter()
        .filter(|row| {
            row.hash.to_lowercase().contains(&q)
                || row.subject.to_lowercase().contains(&q)
                || row.author.to_lowercase().contains(&q)
                || row.email.to_lowercase().contains(&q)
        })
        .map(|row| row.hash)
        .collect();

    Ok(matched_hashes)
}

#[tauri::command]
pub async fn search_history(
    root: String,
    search: Search,
) -> Result<Vec<String>, String> {
    let mut args: Vec<String> = vec![
        "log".to_string(),
        "--format=%H".to_string(),
        "--all".to_string(),
        "-n".to_string(),
        "200".to_string(),
    ];

    match search {
        Search::Message { query } => {
            args.push(format!("--grep={}", query));
        }
        Search::Author { query } => {
            args.push(format!("--author={}", query));
        }
        Search::Pickaxe { query } => {
            args.push("-S".to_string());
            args.push(query);
        }
        Search::Regex { query } => {
            args.push("-G".to_string());
            args.push(query);
        }
    }

    let str_args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let output = git_exec(&root, &str_args).map_err(|e| e.to_string())?;
    let hashes: Vec<String> = output
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|h| !h.is_empty())
        .collect();

    Ok(hashes)
}

#[tauri::command]
pub async fn find_commits(
    root: Option<String>,
    search: Search,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Vec<String>, String> {
    let r = crate::commands::diff::resolve_root(root, &state)?;
    search_history(r, search).await
}
