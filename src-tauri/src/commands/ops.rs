use crate::git::exec::git_exec;

#[tauri::command]
pub async fn fetch(root: String) -> Result<(), String> {
    git_exec(&root, &["fetch", "--all", "--prune"]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn pull(root: String, action: Option<String>) -> Result<(), String> {
    let act = action.as_deref().unwrap_or("pull");
    let args: Vec<&str> = match act {
        "pullRebase" => vec!["pull", "--rebase"],
        "pullAutostash" => vec!["pull", "--autostash"],
        "pullRebaseAutostash" => vec!["pull", "--rebase", "--autostash"],
        _ => vec!["pull"],
    };
    git_exec(&root, &args).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn push(root: String, force: Option<String>) -> Result<(), String> {
    let mut args = vec!["push"];
    match force.as_deref() {
        Some("force") | Some("--force") => args.push("--force"),
        Some("forceWithLease") | Some("--force-with-lease") => args.push("--force-with-lease"),
        _ => {}
    }
    git_exec(&root, &args).map_err(|e| e.to_string())?;
    Ok(())
}

fn trigger_submodules_update_if_configured(root: &str, state: &crate::state::AppState) {
    let config = state.config.lock().map(|c| c.clone()).unwrap_or_default();
    if config.submodules_update_on_checkout {
        let root_owned = root.to_string();
        let recurse = config.submodules_recurse;
        let in_bg = config.submodules_update_in_background;
        let run_cmd = move || {
            let mut args = vec!["submodule", "update", "--init"];
            if recurse {
                args.push("--recursive");
            }
            let _ = crate::git::exec::git_exec(&root_owned, &args);
        };
        if in_bg {
            std::thread::spawn(run_cmd);
        } else {
            run_cmd();
        }
    }
}

#[tauri::command]
pub async fn checkout(
    root: String,
    target: String,
    ref_name: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    if target == "remote" {
        if let Some(pos) = ref_name.find('/') {
            let local_branch = &ref_name[pos + 1..];
            // If local branch already exists, simply checkout that branch
            if git_exec(&root, &["show-ref", "--verify", "--quiet", &format!("refs/heads/{}", local_branch)]).is_ok() {
                git_exec(&root, &["checkout", local_branch]).map_err(|e| e.to_string())?;
                trigger_submodules_update_if_configured(&root, &state);
                return Ok(());
            }
        }
        // Try checkout --track, fallback to standard checkout
        if git_exec(&root, &["checkout", "--track", &ref_name]).is_err() {
            git_exec(&root, &["checkout", &ref_name]).map_err(|e| e.to_string())?;
        }
        trigger_submodules_update_if_configured(&root, &state);
        return Ok(());
    }

    let mut args = vec!["checkout"];
    if target == "detached" {
        args.push("--detach");
    }
    args.push(&ref_name);
    git_exec(&root, &args).map_err(|e| e.to_string())?;
    trigger_submodules_update_if_configured(&root, &state);
    Ok(())
}

#[tauri::command]
pub async fn clone_repo(
    url: String,
    target_dir: String,
    recurse: Option<bool>,
    in_background: Option<bool>,
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<String, String> {
    let config = state.config.lock().map(|c| c.clone()).unwrap_or_default();
    let recurse_val = recurse.unwrap_or(config.clone_recurse_submodules);
    let in_bg = in_background.unwrap_or(config.clone_in_background);

    let target_path = std::path::Path::new(&target_dir);
    let parent = target_path.parent().unwrap_or(std::path::Path::new("."));
    let parent_str = parent.to_string_lossy().to_string();

    let mut args = vec!["clone".to_string()];
    if recurse_val {
        args.push("--recurse-submodules".to_string());
    }
    args.push(url.clone());
    args.push(target_dir.clone());

    let t_dir = target_dir.clone();

    if in_bg {
        std::thread::spawn(move || {
            use tauri::Emitter;
            let arg_slices: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            let res = crate::git::exec::git_exec(&parent_str, &arg_slices);
            if res.is_ok() {
                let _ = app.emit("clone-finished", &t_dir);
            } else if let Err(e) = res {
                let _ = app.emit("clone-failed", format!("{}", e));
            }
        });
        Ok(format!("Cloning {} in background…", url))
    } else {
        let arg_slices: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        crate::git::exec::git_exec(&parent_str, &arg_slices).map_err(|e| e.to_string())?;
        Ok(t_dir)
    }
}

#[tauri::command]
pub async fn create_branch(
    root: String,
    name: String,
    at: String,
    checkout: Option<bool>,
) -> Result<(), String> {
    if checkout.unwrap_or(false) {
        git_exec(&root, &["checkout", "-b", &name, &at]).map_err(|e| e.to_string())?;
    } else {
        git_exec(&root, &["branch", &name, &at]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_branch(
    root: String,
    name: String,
    force: Option<bool>,
) -> Result<(), String> {
    let flag = if force.unwrap_or(false) { "-D" } else { "-d" };
    git_exec(&root, &["branch", flag, &name]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn rename_branch(
    root: String,
    old_name: String,
    new_name: String,
) -> Result<(), String> {
    git_exec(&root, &["branch", "-m", &old_name, &new_name]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn create_tag(
    root: String,
    name: String,
    at: String,
    message: Option<String>,
) -> Result<(), String> {
    if let Some(msg) = message {
        git_exec(&root, &["tag", "-a", &name, "-m", &msg, &at]).map_err(|e| e.to_string())?;
    } else {
        git_exec(&root, &["tag", &name, &at]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_tag(root: String, name: String) -> Result<(), String> {
    git_exec(&root, &["tag", "-d", &name]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn merge(root: String, ref_name: String) -> Result<(), String> {
    git_exec(&root, &["merge", &ref_name]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn rebase(
    root: String,
    onto: String,
    branch: Option<String>,
) -> Result<(), String> {
    let mut args = vec!["rebase", &onto];
    if let Some(ref b) = branch {
        args.push(b);
    }
    git_exec(&root, &args).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn reset(root: String, hash: String, mode: String) -> Result<(), String> {
    let mode_flag = format!("--{}", mode);
    git_exec(&root, &["reset", &mode_flag, &hash]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn cherry_pick(root: String, hash: String) -> Result<(), String> {
    git_exec(&root, &["cherry-pick", &hash]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn cherry_pick_multiple(root: String, hashes: Vec<String>) -> Result<(), String> {
    if hashes.is_empty() {
        return Ok(());
    }
    // Sort hashes from oldest to newest using git rev-list --no-walk=sorted --reverse
    let mut rev_list_args = vec!["rev-list", "--no-walk=sorted", "--reverse"];
    let hash_slices: Vec<&str> = hashes.iter().map(|s| s.as_str()).collect();
    rev_list_args.extend_from_slice(&hash_slices);

    let sorted_hashes: Vec<String> = match git_exec(&root, &rev_list_args) {
        Ok(output) => {
            let list: Vec<String> = output.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            if list.is_empty() { hashes } else { list }
        }
        Err(_) => hashes,
    };

    let mut cp_args = vec!["cherry-pick"];
    for h in &sorted_hashes {
        cp_args.push(h.as_str());
    }
    git_exec(&root, &cp_args).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn revert(root: String, hash: String) -> Result<(), String> {
    git_exec(&root, &["revert", "--no-edit", &hash]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn revert_multiple(root: String, hashes: Vec<String>) -> Result<(), String> {
    if hashes.is_empty() {
        return Ok(());
    }
    // Reverting multiple commits: newest to oldest so changes undo cleanly
    let mut rev_list_args = vec!["rev-list", "--no-walk=sorted"];
    let hash_slices: Vec<&str> = hashes.iter().map(|s| s.as_str()).collect();
    rev_list_args.extend_from_slice(&hash_slices);

    let sorted_hashes: Vec<String> = match git_exec(&root, &rev_list_args) {
        Ok(output) => {
            let list: Vec<String> = output.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            if list.is_empty() { hashes } else { list }
        }
        Err(_) => hashes,
    };

    let mut rev_args = vec!["revert", "--no-edit"];
    for h in &sorted_hashes {
        rev_args.push(h.as_str());
    }
    git_exec(&root, &rev_args).map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(serde::Deserialize, serde::Serialize, Debug, Clone)]
pub struct InteractiveCherryPickItem {
    pub hash: String,
    pub action: String, // "pick" | "reword" | "drop"
    pub message: Option<String>,
}

#[tauri::command]
pub async fn interactive_cherry_pick(
    root: String,
    items: Vec<InteractiveCherryPickItem>,
) -> Result<(), String> {
    for item in items {
        if item.action == "drop" {
            continue;
        }
        if item.action == "reword" {
            git_exec(&root, &["cherry-pick", &item.hash]).map_err(|e| e.to_string())?;
            if let Some(msg) = item.message {
                if !msg.trim().is_empty() {
                    git_exec(&root, &["commit", "--amend", "-m", &msg]).map_err(|e| e.to_string())?;
                }
            }
        } else {
            git_exec(&root, &["cherry-pick", &item.hash]).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn reword_commit(
    root: String,
    hash: String,
    message: String,
) -> Result<(), String> {
    let head = git_exec(&root, &["rev-parse", "HEAD"]).unwrap_or_default().trim().to_string();
    if head.starts_with(&hash) || hash.starts_with(&head) {
        git_exec(&root, &["commit", "--amend", "-m", &message]).map_err(|e| e.to_string())?;
        return Ok(());
    }
    Err("Only HEAD commit can be reworded directly. For older commits, use Interactive Rebase.".to_string())
}

#[tauri::command]
pub async fn stash_push(
    root: String,
    paths: Option<Vec<String>>,
    staged: Option<bool>,
    message: Option<String>,
) -> Result<(), String> {
    let mut args = vec!["stash", "push"];
    if staged.unwrap_or(false) {
        args.push("--staged");
    } else {
        args.push("--include-untracked");
    }

    let msg_str;
    if let Some(msg) = message {
        args.push("-m");
        msg_str = msg;
        args.push(&msg_str);
    }

    let paths_vec: Vec<String>;
    if let Some(p) = paths {
        if !p.is_empty() {
            args.push("--");
            paths_vec = p;
            for path in &paths_vec {
                args.push(path.as_str());
            }
        }
    }

    git_exec(&root, &args).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn stash_apply(root: String, ref_name: String) -> Result<(), String> {
    git_exec(&root, &["stash", "apply", &ref_name]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn stash_pop(root: String, ref_name: String) -> Result<(), String> {
    git_exec(&root, &["stash", "pop", &ref_name]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn stash_drop(root: String, ref_name: String) -> Result<(), String> {
    git_exec(&root, &["stash", "drop", &ref_name]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn undo(root: String) -> Result<(), String> {
    // Check reflog subject to see if last action was checkout
    let reflog_out = git_exec(&root, &["reflog", "-1", "--format=%gs", "HEAD"]).unwrap_or_default();
    if reflog_out.starts_with("checkout:") {
        git_exec(&root, &["checkout", "@{-1}"]).map_err(|e| e.to_string())?;
    } else {
        git_exec(&root, &["reset", "--mixed", "HEAD@{1}"]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn sync_action(
    action: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let current_opt = state.current_repo.lock().map_err(|e| e.to_string())?.clone();
    let root = current_opt.ok_or_else(|| "No repository selected".to_string())?;

    match action.as_str() {
        "fetch" => fetch(root).await,
        "pull" => pull(root, None).await,
        "pullRebase" => pull(root, Some("pullRebase".to_string())).await,
        "pullAutostash" => pull(root, Some("pullAutostash".to_string())).await,
        "pullRebaseAutostash" => pull(root, Some("pullRebaseAutostash".to_string())).await,
        "push" => push(root, None).await,
        "pushForceWithLease" => push(root, Some("forceWithLease".to_string())).await,
        "pushForce" => push(root, Some("force".to_string())).await,
        _ => Ok(()),
    }
}

#[tauri::command]
pub async fn git_action(
    action: serde_json::Value,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let current_opt = state.current_repo.lock().map_err(|e| e.to_string())?.clone();
    let root = current_opt.ok_or_else(|| "No repository selected".to_string())?;

    let kind = action.get("kind").and_then(|k| k.as_str()).unwrap_or_default();
    match kind {
        "checkout" => {
            let target = action.get("target").and_then(|t| t.as_str()).unwrap_or("branch").to_string();
            let ref_name = action.get("ref").and_then(|r| r.as_str()).unwrap_or_default().to_string();
            let do_rebase = action.get("rebase").and_then(|b| b.as_bool()).unwrap_or(false);
            if do_rebase {
                checkout(root.clone(), target, ref_name.clone(), state.clone()).await?;
                rebase(root, ref_name, None).await
            } else {
                checkout(root, target, ref_name, state).await
            }
        }
        "createBranch" => {
            let name = action.get("name").and_then(|n| n.as_str()).unwrap_or("new-branch").to_string();
            let at = action.get("at").and_then(|a| a.as_str()).unwrap_or("HEAD").to_string();
            create_branch(root, name, at, Some(true)).await
        }
        "renameBranch" => {
            let name = action.get("name").and_then(|n| n.as_str()).unwrap_or_default();
            let new_name = action.get("newName").and_then(|n| n.as_str()).unwrap_or_default();
            if !name.is_empty() && !new_name.is_empty() {
                git_exec(&root, &["branch", "-m", name, new_name]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "deleteBranch" => {
            let name = action.get("name").and_then(|n| n.as_str()).unwrap_or_default().to_string();
            delete_branch(root, name, None).await
        }
        "deleteRemoteBranch" => {
            let name = action.get("name").and_then(|n| n.as_str()).unwrap_or_default();
            let parts: Vec<&str> = name.splitn(2, '/').collect();
            let (remote, branch) = if parts.len() == 2 {
                (parts[0], parts[1])
            } else {
                ("origin", name)
            };
            if !branch.is_empty() {
                git_exec(&root, &["push", remote, "--delete", branch]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "createTag" => {
            let name = action.get("name").and_then(|n| n.as_str()).unwrap_or_default();
            let at = action.get("at").and_then(|a| a.as_str()).unwrap_or("HEAD");
            if !name.is_empty() {
                git_exec(&root, &["tag", name, at]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "deleteTag" => {
            let name = action.get("name").and_then(|n| n.as_str()).unwrap_or_default();
            if !name.is_empty() {
                git_exec(&root, &["tag", "-d", name]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "pushTag" => {
            let name = action.get("name").and_then(|n| n.as_str()).unwrap_or_default();
            if !name.is_empty() {
                git_exec(&root, &["push", "origin", name]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "fastForward" => {
            let name = action.get("name").and_then(|n| n.as_str()).unwrap_or_default();
            git_exec(&root, &["pull", "--ff-only", "origin", name]).map_err(|e| e.to_string())?;
            Ok(())
        }
        "merge" => {
            let ref_name = action.get("ref").and_then(|r| r.as_str()).unwrap_or_default().to_string();
            merge(root, ref_name).await
        }
        "rebase" => {
            let onto = action.get("onto").and_then(|o| o.as_str()).unwrap_or_default().to_string();
            let branch = action.get("branch").and_then(|b| b.as_str()).map(|s| s.to_string());
            rebase(root, onto, branch).await
        }
        "undo" => undo(root).await,
        "cherryPick" => {
            let hash = action.get("hash").and_then(|h| h.as_str()).unwrap_or_default().to_string();
            cherry_pick(root, hash).await
        }
        "cherryPickMany" | "cherryPickMultiple" => {
            let hashes: Vec<String> = action.get("hashes")
                .and_then(|h| h.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            cherry_pick_multiple(root, hashes).await
        }
        "revert" => {
            let hash = action.get("hash").and_then(|h| h.as_str()).unwrap_or_default().to_string();
            revert(root, hash).await
        }
        "revertMany" | "revertMultiple" => {
            let hashes: Vec<String> = action.get("hashes")
                .and_then(|h| h.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            revert_multiple(root, hashes).await
        }
        "reset" => {
            let hash = action.get("hash").and_then(|h| h.as_str()).unwrap_or_default().to_string();
            reset(root, hash, "mixed".to_string()).await
        }
        "stashApply" => {
            let ref_name = action.get("ref").and_then(|r| r.as_str()).unwrap_or_default().to_string();
            stash_apply(root, ref_name).await
        }
        "stashPop" => {
            let ref_name = action.get("ref").and_then(|r| r.as_str()).unwrap_or_default().to_string();
            stash_pop(root, ref_name).await
        }
        "stashDrop" => {
            let ref_name = action.get("ref").and_then(|r| r.as_str()).unwrap_or_default().to_string();
            stash_drop(root, ref_name).await
        }
        "stashBranch" => {
            let name = action.get("name").and_then(|n| n.as_str()).unwrap_or_default();
            let r = action.get("ref").and_then(|r| r.as_str()).unwrap_or("stash@{0}");
            if !name.is_empty() {
                git_exec(&root, &["stash", "branch", name, r]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "stashPush" => {
            let paths: Option<Vec<String>> = action.get("paths")
                .and_then(|p| p.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect());
            let staged = action.get("staged").and_then(|s| s.as_bool());
            let message = action.get("message").and_then(|m| m.as_str()).map(|s| s.to_string());
            stash_push(root, paths, staged, message).await
        }
        "interactiveCherryPick" => {
            let items: Vec<InteractiveCherryPickItem> = action.get("items")
                .and_then(|it| serde_json::from_value(it.clone()).ok())
                .unwrap_or_default();
            interactive_cherry_pick(root, items).await
        }
        "reword" | "rewordCommit" => {
            let hash = action.get("hash").and_then(|h| h.as_str()).unwrap_or_default().to_string();
            let message = action.get("message").and_then(|m| m.as_str()).unwrap_or_default().to_string();
            reword_commit(root, hash, message).await
        }
        "stage" => {
            let paths: Vec<String> = action.get("paths")
                .and_then(|p| p.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            if !paths.is_empty() {
                let mut args = vec!["add", "--"];
                let p_refs: Vec<&str> = paths.iter().map(|s| s.as_str()).collect();
                args.extend(p_refs);
                git_exec(&root, &args).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "unstage" => {
            let paths: Vec<String> = action.get("paths")
                .and_then(|p| p.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            if !paths.is_empty() {
                let mut args = vec!["reset", "HEAD", "--"];
                let p_refs: Vec<&str> = paths.iter().map(|s| s.as_str()).collect();
                args.extend(p_refs);
                git_exec(&root, &args).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "stageAll" => {
            git_exec(&root, &["add", "-A"]).map_err(|e| e.to_string())?;
            Ok(())
        }
        "unstageAll" => {
            git_exec(&root, &["reset", "HEAD"]).map_err(|e| e.to_string())?;
            Ok(())
        }
        "discard" => {
            let paths: Vec<String> = action.get("paths")
                .and_then(|p| p.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            if !paths.is_empty() {
                let mut args = vec!["checkout", "--"];
                let p_refs: Vec<&str> = paths.iter().map(|s| s.as_str()).collect();
                args.extend(p_refs.clone());
                let _ = git_exec(&root, &args);
                let mut clean_args = vec!["clean", "-fd", "--"];
                clean_args.extend(p_refs);
                let _ = git_exec(&root, &clean_args);
            }
            Ok(())
        }
        "discardAll" | "discardChanges" => {
            let paths: Vec<String> = action.get("paths")
                .and_then(|p| p.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            if !paths.is_empty() {
                let mut args = vec!["checkout", "--"];
                let p_refs: Vec<&str> = paths.iter().map(|s| s.as_str()).collect();
                args.extend(p_refs.clone());
                let _ = git_exec(&root, &args);
                let mut clean_args = vec!["clean", "-fd", "--"];
                clean_args.extend(p_refs);
                let _ = git_exec(&root, &clean_args);
            } else {
                git_exec(&root, &["checkout", "--", "."]).map_err(|e| e.to_string())?;
                git_exec(&root, &["clean", "-fd"]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "fixup" => {
            let hash = action.get("hash").and_then(|h| h.as_str()).unwrap_or_default();
            if !hash.is_empty() {
                git_exec(&root, &["commit", &format!("--fixup={}", hash)]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "commit" => {
            let message = action.get("message").and_then(|m| m.as_str()).unwrap_or_default().to_string();
            let amend = action.get("amend").and_then(|a| a.as_bool()).unwrap_or(false);
            crate::commands::staging::commit_changes(Some(root), message, amend, state).await
        }
        "worktreeAdd" => {
            let target_ref = action.get("ref").and_then(|r| r.as_str());
            let is_branch = action.get("isBranch").and_then(|b| b.as_bool()).unwrap_or(false);
            let custom_path = action.get("path").and_then(|p| p.as_str());
            let path = if let Some(p) = custom_path {
                p.to_string()
            } else if let Some(r) = target_ref {
                let safe_r = r.replace('/', "-");
                format!("{}.worktrees/{}", root, safe_r)
            } else {
                format!("{}.worktrees/wt-{}", root, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
            };
            let mut args = vec!["worktree", "add"];
            if !is_branch && target_ref.is_some() {
                args.push("--detach");
            }
            args.push(&path);
            if let Some(r) = target_ref {
                args.push(r);
            }
            git_exec(&root, &args).map_err(|e| e.to_string())?;
            Ok(())
        }
        "worktreeRemove" => {
            let path = action.get("path").and_then(|p| p.as_str()).unwrap_or_default();
            let del_branch = action.get("deleteBranch").and_then(|b| b.as_bool()).unwrap_or(false);
            if !path.is_empty() {
                git_exec(&root, &["worktree", "remove", "--force", path]).map_err(|e| e.to_string())?;
            }
            if del_branch {
                if let Some(b) = action.get("branch").and_then(|b| b.as_str()) {
                    delete_branch(root, b.to_string(), Some(true)).await?;
                }
            }
            Ok(())
        }
        "worktreeRename" => {
            let path = action.get("path").and_then(|p| p.as_str()).unwrap_or_default();
            let new_path = action.get("newPath").and_then(|p| p.as_str()).unwrap_or_default();
            if !path.is_empty() && !new_path.is_empty() {
                git_exec(&root, &["worktree", "move", path, new_path]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "worktreePrune" => {
            git_exec(&root, &["worktree", "prune"]).map_err(|e| e.to_string())?;
            Ok(())
        }
        "worktreeReveal" => {
            let path = action.get("path").and_then(|p| p.as_str()).unwrap_or(&root);
            let _ = std::process::Command::new("xdg-open").arg(path).spawn();
            Ok(())
        }
        "worktreeTerminal" => {
            let path = action.get("path").and_then(|p| p.as_str()).unwrap_or(&root);
            let _ = std::process::Command::new("x-terminal-emulator")
                .current_dir(path)
                .spawn()
                .or_else(|_| std::process::Command::new("gnome-terminal").current_dir(path).spawn());
            Ok(())
        }
        "submoduleRecord" => {
            let path = action.get("path").and_then(|p| p.as_str()).unwrap_or_default();
            if !path.is_empty() {
                git_exec(&root, &["add", "--", path]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "submoduleDeinit" => {
            let path = action.get("path").and_then(|p| p.as_str()).unwrap_or_default();
            if !path.is_empty() {
                git_exec(&root, &["submodule", "deinit", "-f", "--", path]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "submoduleRemove" => {
            let path = action.get("path").and_then(|p| p.as_str()).unwrap_or_default();
            if !path.is_empty() {
                git_exec(&root, &["rm", "-f", "--", path]).map_err(|e| e.to_string())?;
                let mod_dir = std::path::Path::new(&root).join(".git").join("modules").join(path);
                if mod_dir.exists() {
                    let _ = std::fs::remove_dir_all(mod_dir);
                }
            }
            Ok(())
        }
        "submoduleUpdate" => {
            let path = action.get("path").and_then(|p| p.as_str());
            let remote = action.get("remote").and_then(|r| r.as_bool()).unwrap_or(false);
            let mut args = vec!["submodule", "update", "--init", "--recursive"];
            if remote {
                args.push("--remote");
            }
            if let Some(p) = path {
                args.push("--");
                args.push(p);
            }
            git_exec(&root, &args).map_err(|e| e.to_string())?;
            Ok(())
        }
        "submoduleSync" => {
            git_exec(&root, &["submodule", "sync", "--recursive"]).map_err(|e| e.to_string())?;
            Ok(())
        }
        _ => Ok(()),
    }
}
