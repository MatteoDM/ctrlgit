use crate::error::AppResult;
use crate::git::exec::{git_exec, git_exec_stdin};
use crate::git::parse::*;
use crate::types::*;

#[derive(serde::Deserialize, serde::Serialize, Debug, Clone)]
pub struct InteractiveCherryPickItem {
    pub hash: String,
    pub action: String, // "pick" | "reword" | "drop"
    pub message: Option<String>,
}

pub fn fetch(root: &str) -> AppResult<()> {
    git_exec(root, &["fetch", "--all", "--prune"])?;
    Ok(())
}

pub fn pull(root: &str, action: Option<&str>) -> AppResult<()> {
    let args: Vec<&str> = match action.unwrap_or("pull") {
        "pullRebase" => vec!["pull", "--rebase"],
        "pullAutostash" => vec!["pull", "--autostash"],
        "pullRebaseAutostash" => vec!["pull", "--rebase", "--autostash"],
        _ => vec!["pull"],
    };
    git_exec(root, &args)?;
    Ok(())
}

pub fn push(root: &str, force: Option<&str>) -> AppResult<()> {
    let mut args = vec!["push"];
    match force {
        Some("force") | Some("--force") => args.push("--force"),
        Some("forceWithLease") | Some("--force-with-lease") => args.push("--force-with-lease"),
        _ => {}
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn checkout(root: &str, ref_name: &str, update_submodules: bool, recurse_submodules: bool) -> AppResult<()> {
    // If ref starts with origin/, checkout a tracking local branch if needed
    if ref_name.starts_with("origin/") {
        let branch_name = &ref_name["origin/".len()..];
        if git_exec(root, &["checkout", branch_name]).is_err() {
            let _ = git_exec(root, &["checkout", "-b", branch_name, "--track", ref_name]);
        }
    } else {
        git_exec(root, &["checkout", ref_name])?;
    }

    if update_submodules {
        let mut sub_args = vec!["submodule", "update", "--init"];
        if recurse_submodules {
            sub_args.push("--recursive");
        }
        let root_owned = root.to_string();
        std::thread::spawn(move || {
            let _ = git_exec(&root_owned, &sub_args);
        });
    }

    Ok(())
}

pub fn create_branch(root: &str, name: &str, at: &str, checkout_after: bool) -> AppResult<()> {
    if checkout_after {
        git_exec(root, &["checkout", "-b", name, at])?;
    } else {
        git_exec(root, &["branch", name, at])?;
    }
    Ok(())
}

pub fn delete_branch(root: &str, name: &str, force: bool) -> AppResult<()> {
    let flag = if force { "-D" } else { "-d" };
    git_exec(root, &["branch", flag, name])?;
    Ok(())
}

pub fn rename_branch(root: &str, old_name: &str, new_name: &str) -> AppResult<()> {
    git_exec(root, &["branch", "-m", old_name, new_name])?;
    Ok(())
}

pub fn delete_remote_branch(root: &str, remote_branch: &str) -> AppResult<()> {
    let parts: Vec<&str> = remote_branch.splitn(2, '/').collect();
    let (remote, branch) = if parts.len() == 2 {
        (parts[0], parts[1])
    } else {
        ("origin", remote_branch)
    };
    if !branch.is_empty() {
        git_exec(root, &["push", remote, "--delete", branch])?;
    }
    Ok(())
}

pub fn create_tag(root: &str, name: &str, at: &str, message: Option<&str>) -> AppResult<()> {
    if let Some(msg) = message {
        git_exec(root, &["tag", "-a", name, "-m", msg, at])?;
    } else {
        git_exec(root, &["tag", name, at])?;
    }
    Ok(())
}

pub fn delete_tag(root: &str, name: &str) -> AppResult<()> {
    git_exec(root, &["tag", "-d", name])?;
    Ok(())
}

pub fn push_tag(root: &str, name: &str) -> AppResult<()> {
    git_exec(root, &["push", "origin", name])?;
    Ok(())
}

pub fn merge(root: &str, ref_name: &str) -> AppResult<()> {
    git_exec(root, &["merge", ref_name])?;
    Ok(())
}

pub fn rebase(root: &str, onto: &str, branch: Option<&str>) -> AppResult<()> {
    let mut args = vec!["rebase", onto];
    if let Some(b) = branch {
        args.push(b);
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn reset(root: &str, hash: &str, mode: &str) -> AppResult<()> {
    let mode_flag = format!("--{}", mode);
    git_exec(root, &["reset", &mode_flag, hash])?;
    Ok(())
}

pub fn cherry_pick(root: &str, hash: &str) -> AppResult<()> {
    git_exec(root, &["cherry-pick", hash])?;
    Ok(())
}

pub fn cherry_pick_multiple(root: &str, hashes: &[String]) -> AppResult<()> {
    if hashes.is_empty() {
        return Ok(());
    }
    let mut rev_list_args = vec!["rev-list", "--no-walk=sorted", "--reverse"];
    let hash_slices: Vec<&str> = hashes.iter().map(|s| s.as_str()).collect();
    rev_list_args.extend_from_slice(&hash_slices);

    let sorted_hashes: Vec<String> = match git_exec(root, &rev_list_args) {
        Ok(output) => {
            let list: Vec<String> = output.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            if list.is_empty() { hashes.to_vec() } else { list }
        }
        Err(_) => hashes.to_vec(),
    };

    let mut cp_args = vec!["cherry-pick"];
    for h in &sorted_hashes {
        cp_args.push(h.as_str());
    }
    git_exec(root, &cp_args)?;
    Ok(())
}

pub fn interactive_cherry_pick(root: &str, items: &[InteractiveCherryPickItem]) -> AppResult<()> {
    for item in items {
        if item.action == "drop" {
            continue;
        }
        if item.action == "reword" {
            git_exec(root, &["cherry-pick", &item.hash])?;
            if let Some(ref msg) = item.message {
                if !msg.trim().is_empty() {
                    git_exec(root, &["commit", "--amend", "-m", msg])?;
                }
            }
        } else {
            git_exec(root, &["cherry-pick", &item.hash])?;
        }
    }
    Ok(())
}

pub fn revert(root: &str, hash: &str) -> AppResult<()> {
    git_exec(root, &["revert", "--no-edit", hash])?;
    Ok(())
}

pub fn revert_multiple(root: &str, hashes: &[String]) -> AppResult<()> {
    if hashes.is_empty() {
        return Ok(());
    }
    let mut rev_list_args = vec!["rev-list", "--no-walk=sorted"];
    let hash_slices: Vec<&str> = hashes.iter().map(|s| s.as_str()).collect();
    rev_list_args.extend_from_slice(&hash_slices);

    let sorted_hashes: Vec<String> = match git_exec(root, &rev_list_args) {
        Ok(output) => {
            let list: Vec<String> = output.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            if list.is_empty() { hashes.to_vec() } else { list }
        }
        Err(_) => hashes.to_vec(),
    };

    let mut rev_args = vec!["revert", "--no-edit"];
    for h in &sorted_hashes {
        rev_args.push(h.as_str());
    }
    git_exec(root, &rev_args)?;
    Ok(())
}

pub fn stash_push(
    root: &str,
    paths: Option<&[String]>,
    staged: bool,
    message: Option<&str>,
) -> AppResult<()> {
    let mut args = vec!["stash", "push"];
    if staged {
        args.push("--staged");
    } else {
        args.push("--include-untracked");
    }

    if let Some(msg) = message {
        args.push("-m");
        args.push(msg);
    }

    if let Some(p) = paths {
        if !p.is_empty() {
            args.push("--");
            for path in p {
                args.push(path.as_str());
            }
        }
    }

    git_exec(root, &args)?;
    Ok(())
}

pub fn stash_apply(root: &str, ref_name: &str) -> AppResult<()> {
    git_exec(root, &["stash", "apply", ref_name])?;
    Ok(())
}

pub fn stash_pop(root: &str, ref_name: &str) -> AppResult<()> {
    git_exec(root, &["stash", "pop", ref_name])?;
    Ok(())
}

pub fn stash_drop(root: &str, ref_name: &str) -> AppResult<()> {
    git_exec(root, &["stash", "drop", ref_name])?;
    Ok(())
}

pub fn stage_files(root: &str, paths: &[String]) -> AppResult<()> {
    if !paths.is_empty() {
        let mut args = vec!["add", "--"];
        for p in paths {
            args.push(p.as_str());
        }
        git_exec(root, &args)?;
    }
    Ok(())
}

pub fn stage_all(root: &str) -> AppResult<()> {
    git_exec(root, &["add", "-A"])?;
    Ok(())
}

pub fn unstage_files(root: &str, paths: &[String]) -> AppResult<()> {
    if !paths.is_empty() {
        let mut args = vec!["reset", "HEAD", "--"];
        for p in paths {
            args.push(p.as_str());
        }
        git_exec(root, &args)?;
    }
    Ok(())
}

pub fn unstage_all(root: &str) -> AppResult<()> {
    git_exec(root, &["reset", "HEAD"])?;
    Ok(())
}

pub fn discard_files(root: &str, paths: &[String]) -> AppResult<()> {
    if !paths.is_empty() {
        let mut args = vec!["checkout", "--"];
        for p in paths {
            args.push(p.as_str());
        }
        let _ = git_exec(root, &args);

        let mut clean_args = vec!["clean", "-fd", "--"];
        for p in paths {
            clean_args.push(p.as_str());
        }
        let _ = git_exec(root, &clean_args);
    }
    Ok(())
}

pub fn discard_all(root: &str) -> AppResult<()> {
    git_exec(root, &["checkout", "--", "."])?;
    git_exec(root, &["clean", "-fd"])?;
    Ok(())
}

pub fn commit_changes(root: &str, message: &str, amend: bool) -> AppResult<()> {
    let mut args = vec!["commit", "-m", message];
    if amend {
        args.push("--amend");
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn update_submodules(root: &str, paths: Option<&[String]>, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "update", "--init"];
    if recursive {
        args.push("--recursive");
    }
    if let Some(p) = paths {
        for path in p {
            args.push(path.as_str());
        }
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn get_file_diff(root: &str, source: &DiffSource, file_path: &str, status: &str) -> AppResult<String> {
    let mut args = vec!["diff", "-U5", "--no-color", "--no-ext-diff", "--submodule=short"];

    let hash_ref;
    let parent_ref;
    match source {
        DiffSource::Commit { hash, parent } => {
            if let Some(p) = parent {
                parent_ref = p.clone();
                args.push(&parent_ref);
                hash_ref = hash.clone();
                args.push(&hash_ref);
            } else {
                // Root commit: diff against empty tree
                let empty_tree = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
                args.push(empty_tree);
                hash_ref = hash.clone();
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
    args.push(file_path);

    if status == "?" {
        if let Ok(untracked_diff) = git_exec(root, &["diff", "-U5", "--no-color", "--no-index", "/dev/null", file_path]) {
            return Ok(untracked_diff);
        }
    }

    let output = git_exec(root, &args).unwrap_or_default();
    Ok(output)
}

pub fn get_commit_diff(root: &str, hash: &str) -> AppResult<Vec<FilePatch>> {
    let files_out = git_exec(
        root,
        &["diff-tree", "-r", "--root", "--no-commit-id", "--name-status", "-z", "-m", "--first-parent", hash],
    )?;

    let files = parse_diff_stat(&files_out);

    let patch_out = git_exec(
        root,
        &["show", "--patch", "-U5", "-m", "--first-parent", "--no-color", "--submodule=short", hash],
    )?;

    let patches = parse_patch(&files, &patch_out, 5000).unwrap_or_default();
    Ok(patches)
}

pub fn stage_hunk(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--cached", "-"], patch)?;
    Ok(())
}

pub fn unstage_hunk(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--cached", "--reverse", "-"], patch)?;
    Ok(())
}

pub fn discard_hunk(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--reverse", "-"], patch)?;
    Ok(())
}

pub fn get_blame(root: &str, file_path: &str) -> AppResult<String> {
    let output = git_exec(root, &["blame", "--line-porcelain", "--", file_path])?;
    Ok(output)
}

pub fn get_compare_diff(root: &str, base: &str, target: &str) -> AppResult<String> {
    let output = git_exec(root, &["diff", "-U5", "--stat", "--patch", "--no-color", base, target])?;
    Ok(output)
}

pub fn get_compare_files(root: &str, base: &str, target: &str) -> AppResult<Vec<FileChange>> {
    let output = git_exec(root, &["diff", "--name-status", "-z", base, target])?;
    Ok(parse_diff_stat(&output))
}

pub fn get_compare_file_diff(root: &str, base: &str, target: &str, path: &str) -> AppResult<String> {
    let output = git_exec(root, &["diff", "-U5", "--no-color", base, target, "--", path])?;
    Ok(output)
}

pub fn search_commits(root: &str, query: &str, mode: &str) -> AppResult<Vec<String>> {
    let mut args = vec!["log", "--format=%H", "-n", "100"];
    let pattern;
    match mode {
        "author" => {
            pattern = format!("--author={}", query);
            args.push(&pattern);
        }
        "hash" => {
            args.push(query);
        }
        _ => {
            pattern = format!("--grep={}", query);
            args.push(&pattern);
        }
    }

    let output = git_exec(root, &args).unwrap_or_default();
    let hashes: Vec<String> = output.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    Ok(hashes)
}

pub fn bisect_start(root: &str, bad: Option<&str>, good: Option<&str>) -> AppResult<()> {
    let mut args = vec!["bisect", "start"];
    if let (Some(b), Some(g)) = (bad, good) {
        args.push(b);
        args.push(g);
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn bisect_good(root: &str, hash: Option<&str>) -> AppResult<()> {
    let mut args = vec!["bisect", "good"];
    if let Some(h) = hash {
        args.push(h);
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn bisect_bad(root: &str, hash: Option<&str>) -> AppResult<()> {
    let mut args = vec!["bisect", "bad"];
    if let Some(h) = hash {
        args.push(h);
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn bisect_reset(root: &str) -> AppResult<()> {
    git_exec(root, &["bisect", "reset"])?;
    Ok(())
}

pub fn rebase_continue(root: &str) -> AppResult<()> {
    git_exec(root, &["rebase", "--continue"])?;
    Ok(())
}

pub fn rebase_abort(root: &str) -> AppResult<()> {
    git_exec(root, &["rebase", "--abort"])?;
    Ok(())
}

pub fn merge_abort(root: &str) -> AppResult<()> {
    git_exec(root, &["merge", "--abort"])?;
    Ok(())
}

pub fn undo(root: &str) -> AppResult<String> {
    let reflog_out = git_exec(root, &["reflog", "-1", "--format=%gs", "HEAD"]).unwrap_or_default();
    if reflog_out.starts_with("checkout:") {
        git_exec(root, &["checkout", "@{-1}"])?;
        Ok("Undid branch checkout".to_string())
    } else {
        git_exec(root, &["reset", "--mixed", "HEAD@{1}"])?;
        Ok("Undid commit / reset to previous HEAD".to_string())
    }
}

pub fn reword_commit(root: &str, hash: &str, message: &str) -> AppResult<()> {
    let head = git_exec(root, &["rev-parse", "HEAD"]).unwrap_or_default().trim().to_string();
    if head.starts_with(hash) || hash.starts_with(&head) {
        git_exec(root, &["commit", "--amend", "-m", message])?;
        Ok(())
    } else {
        Err(crate::error::AppError::GitError(
            "Only HEAD commit can be reworded directly. For older commits, use Interactive Rebase.".to_string(),
        ))
    }
}

pub fn worktree_add(root: &str, path: &str, branch: Option<&str>, create_branch: bool) -> AppResult<()> {
    let mut args = vec!["worktree", "add"];
    if create_branch {
        if let Some(b) = branch {
            let trimmed = b.trim();
            if !trimmed.is_empty() {
                args.push("-b");
                args.push(trimmed);
            }
        }
        args.push(path);
    } else {
        args.push(path);
        if let Some(b) = branch {
            let trimmed = b.trim();
            if !trimmed.is_empty() {
                args.push(trimmed);
            }
        }
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn worktree_remove(root: &str, path: &str, force: bool) -> AppResult<()> {
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(path);
    git_exec(root, &args)?;
    Ok(())
}

pub fn worktree_lock(root: &str, path: &str, reason: Option<&str>) -> AppResult<()> {
    let mut args = vec!["worktree", "lock"];
    if let Some(r) = reason {
        let trimmed = r.trim();
        if !trimmed.is_empty() {
            args.push("--reason");
            args.push(trimmed);
        }
    }
    args.push(path);
    git_exec(root, &args)?;
    Ok(())
}

pub fn worktree_unlock(root: &str, path: &str) -> AppResult<()> {
    git_exec(root, &["worktree", "unlock", path])?;
    Ok(())
}

pub fn worktree_prune(root: &str) -> AppResult<()> {
    git_exec(root, &["worktree", "prune"])?;
    Ok(())
}

pub fn get_file_blame(root: &str, file_path: &str) -> AppResult<FileBlameResult> {
    let raw = git_exec(root, &["blame", "--line-porcelain", "--", file_path])?;
    let lines = parse_blame(&raw);
    let full_path = std::path::Path::new(root).join(file_path);
    let content = if full_path.exists() {
        std::fs::read_to_string(&full_path)
            .unwrap_or_default()
            .lines()
            .map(|s| s.to_string())
            .collect()
    } else {
        git_exec(root, &["show", &format!("HEAD:{}", file_path)])
            .unwrap_or_default()
            .lines()
            .map(|s| s.to_string())
            .collect()
    };
    Ok(FileBlameResult {
        path: file_path.to_string(),
        revision: None,
        lines,
        content,
    })
}

pub fn get_repo_files(root: &str) -> AppResult<Vec<String>> {
    let output = git_exec(root, &["ls-files"])?;
    Ok(output.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
}

pub fn get_file_content(root: &str, file_path: &str) -> AppResult<String> {
    let p = std::path::Path::new(root).join(file_path);
    if p.exists() {
        match std::fs::read_to_string(&p) {
            Ok(s) => return Ok(s),
            Err(_) => {
                // Return notice for binary files or UTF-8 decode issues
            }
        }
    }
    let output = git_exec(root, &["show", &format!("HEAD:{}", file_path)])?;
    Ok(output)
}

pub fn open_terminal(path: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        if std::process::Command::new("wt.exe")
            .arg("-d")
            .arg(path)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
        std::process::Command::new("cmd.exe")
            .args(["/c", "start", "cmd.exe"])
            .current_dir(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-a", "Terminal", path])
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(term) = std::env::var("TERMINAL") {
            if !term.trim().is_empty() {
                if std::process::Command::new(&term)
                    .current_dir(path)
                    .spawn()
                    .is_ok()
                {
                    return Ok(());
                }
            }
        }

        if std::process::Command::new("xdg-terminal-exec")
            .current_dir(path)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }

        let candidates = [
            "foot",
            "x-terminal-emulator",
            "gnome-terminal",
            "ptyxis",
            "alacritty",
            "kitty",
            "konsole",
            "wezterm",
            "xfce4-terminal",
            "xterm",
        ];

        for &cand in &candidates {
            if which::which(cand).is_ok() {
                let mut cmd = std::process::Command::new(cand);
                cmd.current_dir(path);
                if cand == "gnome-terminal" || cand == "xfce4-terminal" || cand == "ptyxis" {
                    cmd.arg(format!("--working-directory={}", path));
                }
                if cmd.spawn().is_ok() {
                    return Ok(());
                }
            }
        }

        Err("No terminal emulator found. Set $TERMINAL or install foot/xterm.".to_string())
    }
}

