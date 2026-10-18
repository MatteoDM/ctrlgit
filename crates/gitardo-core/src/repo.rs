use std::collections::HashMap;
use std::fs;
use std::path::Path;
use crate::config::GitardoConfig;
use crate::error::{AppError, AppResult};
use crate::git::exec::git_exec;
use crate::git::parse::*;
use crate::types::*;

pub fn assemble_repo_state(
    root: &str,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &GitardoConfig,
) -> AppResult<RepoState> {
    let repo_path = Path::new(root);
    if !repo_path.exists() {
        return Err(AppError::General(format!("Path does not exist: {}", root)));
    }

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

    let count_arg = format!("--max-count={}", limit);
    let mut log_args: Vec<String> = vec![
        "log".to_string(),
        "-z".to_string(),
        count_arg,
        format!("--format={}", LOG_FORMAT),
    ];

    let mut path_arg: Option<String> = None;
    if let Some(f) = filter {
        match f {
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

    if !matches!(filter, Some(Filter::Ref { .. })) {
        match scope {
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

    let str_log_args: Vec<&str> = log_args.iter().map(|s| s.as_str()).collect();
    let log_out = git_exec(root, &str_log_args).unwrap_or_default();
    let commits = parse_log(&log_out);
    let has_more = commits.len() >= limit;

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
    let changes_count = working.staged.len() + working.unstaged.len() + working.conflicts.len();

    let parent_repo = git_exec(root, &["rev-parse", "--show-superproject-working-tree"])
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
        });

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
        filter: filter.cloned(),
        scope: scope.cloned(),
        recent_branches,
        favorites: Vec::new(),
        default_pull: if config.pull_rebase {
            if config.pull_autostash { "pullRebaseAutostash".to_string() } else { "pullRebase".to_string() }
        } else if config.pull_autostash {
            "pullAutostash".to_string()
        } else {
            "pull".to_string()
        },
        repos: Vec::new(),
        github,
        pulls: HashMap::new(),
        agents_window: false,
        worktrees_root: Some(config.worktrees_folder.clone()),
        open_branches: config.branches_open_in.clone(),
        home: None,
        parent_repo,
    })
}

pub fn get_commits(root: &str, offset: usize, limit: usize) -> AppResult<Vec<Row>> {
    let skip_arg = format!("--skip={}", offset);
    let count_arg = format!("--max-count={}", limit);
    let format_arg = format!("--format={}", LOG_FORMAT);

    let output = git_exec(
        root,
        &["log", "-z", &skip_arg, &count_arg, &format_arg, "--all"],
    )?;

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

pub fn get_commit_detail(root: &str, hash: &str) -> AppResult<Option<CommitDetail>> {
    let format_arg = format!("--format={}", DETAIL_FORMAT);
    let detail_out = git_exec(root, &["show", "-s", "-z", &format_arg, hash])?;

    let files_out = git_exec(
        root,
        &["diff-tree", "-r", "--root", "--no-commit-id", "--name-status", "-z", "-m", "--first-parent", hash],
    ).unwrap_or_default();

    let files = parse_diff_stat(&files_out);
    let mut detail = parse_commit_detail(&detail_out, files);

    if let Ok(untracked_files_out) = git_exec(
        root,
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
