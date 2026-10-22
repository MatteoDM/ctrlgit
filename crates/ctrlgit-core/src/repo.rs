use crate::config::CtrlGitConfig;
use crate::error::{AppError, AppResult};
use crate::git::exec::git_exec;
use crate::git::parse::*;
use crate::types::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

pub fn assemble_repo_state(
    root: &str,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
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

    let (
        head,
        branch,
        parsed_refs,
        stashes,
        worktrees,
        remotes,
        working,
        identity,
        op,
        bisect,
        parent_repo,
        submodules,
        recent_moves,
    ) = std::thread::scope(|s| {
        let t_head = s.spawn(|| {
            git_exec(root, &["rev-parse", "--verify", "--quiet", "HEAD"])
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        });
        let t_branch = s.spawn(|| {
            git_exec(root, &["symbolic-ref", "--quiet", "HEAD"])
                .ok()
                .map(|s| s.trim().replace("refs/heads/", ""))
                .filter(|s| !s.is_empty())
        });
        let t_refs = s.spawn(|| {
            let refs_out = git_exec(root, &["for-each-ref", &format!("--format={}", REF_FORMAT)])
                .unwrap_or_default();
            parse_refs(&refs_out)
        });
        let t_stashes = s.spawn(|| {
            let stash_out = git_exec(
                root,
                &["stash", "list", "-z", &format!("--format={}", STASH_FORMAT)],
            )
            .unwrap_or_default();
            parse_stashes(&stash_out)
        });
        let t_worktrees = s.spawn(|| {
            let worktree_out =
                git_exec(root, &["worktree", "list", "--porcelain"]).unwrap_or_default();
            parse_worktrees(&worktree_out, root)
        });
        let t_remotes = s.spawn(|| {
            let remote_out = git_exec(root, &["remote"]).unwrap_or_default();
            parse_remotes(&remote_out)
        });
        let t_status = s.spawn(|| {
            let status_out = git_exec(
                root,
                &[
                    "status",
                    "--porcelain=v1",
                    "-z",
                    "--untracked-files=all",
                    "--ignore-submodules=dirty",
                ],
            )
            .unwrap_or_default();
            parse_status(&status_out)
        });
        let t_identity = s.spawn(|| {
            let identity_out = git_exec(root, &["config", "--get-regexp", "^user\\.(name|email)$"])
                .unwrap_or_default();
            parse_identity(&identity_out)
        });
        let t_op = s.spawn(|| detect_operation(repo_path));
        let t_bisect = s.spawn(|| detect_bisect(root));
        let t_parent = s.spawn(|| {
            git_exec(root, &["rev-parse", "--show-superproject-working-tree"])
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
                })
        });
        let t_submodules = s.spawn(|| detect_submodules(root));
        let t_reflog = s.spawn(|| {
            git_exec(root, &["reflog", "--max-count=50", "--format=%gs", "HEAD"])
                .unwrap_or_default()
        });

        (
            t_head.join().unwrap(),
            t_branch.join().unwrap(),
            t_refs.join().unwrap(),
            t_stashes.join().unwrap(),
            t_worktrees.join().unwrap(),
            t_remotes.join().unwrap(),
            t_status.join().unwrap(),
            t_identity.join().unwrap(),
            t_op.join().unwrap(),
            t_bisect.join().unwrap(),
            t_parent.join().unwrap(),
            t_submodules.join().unwrap(),
            t_reflog.join().unwrap(),
        )
    });

    let internal_stash_hashes = internal_stash_commit_hashes(root, &stashes);
    let (commits, has_more) = if let Some(Filter::Message { query }) = filter {
        let search_cap = limit.max(2000);
        let mut matched =
            search_commits_universal(root, query, search_cap, &parsed_refs, &stashes, scope);
        matched.retain(|commit| !internal_stash_hashes.contains(&commit.hash));
        let more = matched.len() > search_cap;
        matched.truncate(search_cap);
        (matched, more)
    } else {
        // Fetch enough rows to survive filtering synthetic stash snapshots,
        // plus one visible sentinel row to determine whether more exists.
        let count_to_fetch = limit + internal_stash_hashes.len() + 1;
        let count_arg = format!("--max-count={}", count_to_fetch);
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
                    log_args.push("--parents".to_string());
                    path_arg = Some(path.clone());
                }
                Filter::Ref { r#ref, .. } => {
                    log_args.push(r#ref.clone());
                }
                Filter::Message { .. } => unreachable!(),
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
                    for s in stashes.iter().take(25) {
                        log_args.push(s.hash.clone());
                    }
                }
                Some(Scope::Local) => {
                    log_args.push("--branches".to_string());
                    for s in stashes.iter().take(25) {
                        log_args.push(s.hash.clone());
                    }
                }
                Some(Scope::Refs { refs }) => {
                    for r in refs {
                        log_args.push(r.clone());
                    }
                }
                None => {
                    add_user_history_refs(&mut log_args, &stashes[..stashes.len().min(25)]);
                }
            }
        }

        if let Some(p) = path_arg {
            log_args.push("--".to_string());
            log_args.push(p);
        }

        let str_log_args: Vec<&str> = log_args.iter().map(|s| s.as_str()).collect();
        let log_out = git_exec(root, &str_log_args).unwrap_or_default();
        let mut parsed = parse_log(&log_out);
        parsed.retain(|commit| !internal_stash_hashes.contains(&commit.hash));
        let more = parsed.len() > limit;
        parsed.truncate(limit);
        (parsed, more)
    };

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

    let recent_branches =
        parse_recent_branches(&recent_moves, &parsed_refs.branches, branch.as_deref());

    let conflict_files: Vec<ConflictFile> = working
        .conflicts
        .iter()
        .map(|c| ConflictFile {
            path: c.path.clone(),
            conflicts: 1,
            resolvable: Vec::new(),
        })
        .collect();

    let github = detect_github_info(root, &remotes);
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
        submodules,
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
            if config.pull_autostash {
                "pullRebaseAutostash".to_string()
            } else {
                "pullRebase".to_string()
            }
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

fn internal_stash_commit_hashes(root: &str, stashes: &[Stash]) -> HashSet<String> {
    let mut internal_hashes = HashSet::new();
    for stash in stashes {
        let Ok(output) = git_exec(root, &["rev-list", "--parents", "-n", "1", &stash.hash]) else {
            continue;
        };
        // A stash commit's first parent is the base commit; later parents are
        // Git's synthetic index and optional untracked-file snapshots.
        internal_hashes.extend(output.split_whitespace().skip(2).map(str::to_string));
    }
    internal_hashes
}

fn add_user_history_refs(args: &mut Vec<String>, stashes: &[Stash]) {
    args.extend([
        "--branches".to_string(),
        "--remotes".to_string(),
        "--tags".to_string(),
    ]);
    args.extend(stashes.iter().map(|stash| stash.hash.clone()));
}

pub fn get_commits(root: &str, offset: usize, limit: usize) -> AppResult<Vec<Row>> {
    let stashes = git_exec(
        root,
        &["stash", "list", "-z", &format!("--format={}", STASH_FORMAT)],
    )
    .map(|output| parse_stashes(&output))
    .unwrap_or_default();
    let internal_stash_hashes = internal_stash_commit_hashes(root, &stashes);

    let count_to_fetch = offset
        .saturating_add(limit)
        .saturating_add(internal_stash_hashes.len());
    let count_arg = format!("--max-count={}", count_to_fetch);
    let format_arg = format!("--format={}", LOG_FORMAT);
    let mut log_args = vec!["log".to_string(), "-z".to_string(), count_arg, format_arg];
    add_user_history_refs(&mut log_args, &stashes);
    let str_log_args: Vec<&str> = log_args.iter().map(String::as_str).collect();
    let output = git_exec(root, &str_log_args)?;

    let commits: Vec<_> = parse_log(&output)
        .into_iter()
        .filter(|commit| !internal_stash_hashes.contains(&commit.hash))
        .skip(offset)
        .take(limit)
        .collect();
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

    let mut detail = parse_commit_detail(&detail_out, Vec::new());

    if let Some(ref mut d) = detail {
        let parent1 = d.parents.first().cloned();
        let files_out = if let Some(ref p1) = parent1 {
            git_exec(
                root,
                &[
                    "diff-tree",
                    "-r",
                    "--no-commit-id",
                    "--name-status",
                    "-z",
                    p1,
                    hash,
                ],
            )
            .unwrap_or_default()
        } else {
            // Root commit (no parents)
            git_exec(
                root,
                &[
                    "diff-tree",
                    "-r",
                    "--root",
                    "--no-commit-id",
                    "--name-status",
                    "-z",
                    hash,
                ],
            )
            .unwrap_or_default()
        };

        d.files = parse_diff_stat(&files_out);

        // If this is a stash commit with untracked files (3 parents), also collect untracked files from ^3
        if d.parents.len() >= 3 {
            if let Ok(untracked_files_out) = git_exec(
                root,
                &[
                    "diff-tree",
                    "-r",
                    "--root",
                    "--no-commit-id",
                    "--name-status",
                    "-z",
                    &format!("{}^3", hash),
                ],
            ) {
                let untracked_files = parse_diff_stat(&untracked_files_out);
                if !untracked_files.is_empty() {
                    d.untracked = Some(UntrackedFiles {
                        hash: format!("{}^3", hash),
                        files: untracked_files,
                    });
                }
            }
        }
    }

    Ok(detail)
}

fn detect_operation(repo_path: &Path) -> Option<String> {
    let repo_root = repo_path.to_str()?;
    let git_dir = git_exec(repo_root, &["rev-parse", "--absolute-git-dir"]).ok()?;
    let git_dir = Path::new(git_dir.trim());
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
    let out = git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/bisect",
        ],
    )
    .ok()?;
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

fn parse_recent_branches(
    subjects: &str,
    branches: &[Branch],
    current: Option<&str>,
) -> Vec<String> {
    let branch_names: std::collections::HashSet<&str> =
        branches.iter().map(|b| b.name.as_str()).collect();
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

fn detect_github_info(root: &str, remotes: &[String]) -> Option<GitHubInfo> {
    if remotes.is_empty() {
        return None;
    }
    let remote_to_check = if remotes.iter().any(|r| r == "origin") {
        "origin"
    } else {
        &remotes[0]
    };
    let out = git_exec(root, &["remote", "get-url", remote_to_check]).ok()?;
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

fn search_commits_universal(
    root: &str,
    query: &str,
    limit: usize,
    parsed_refs: &ParsedRefs,
    stashes: &[Stash],
    scope: Option<&Scope>,
) -> Vec<Commit> {
    let q_lower = query.trim().to_lowercase();
    if q_lower.is_empty() {
        return Vec::new();
    }

    let mut target_hashes: HashSet<String> = HashSet::new();

    // 1. Check matching tags, branches, remote branches, stashes
    for tag in &parsed_refs.tags {
        if tag.name.to_lowercase().contains(&q_lower) {
            target_hashes.insert(tag.hash.clone());
        }
    }
    for b in &parsed_refs.branches {
        if b.name.to_lowercase().contains(&q_lower) {
            target_hashes.insert(b.hash.clone());
        }
    }
    for rb in &parsed_refs.remote_branches {
        if rb.name.to_lowercase().contains(&q_lower) {
            target_hashes.insert(rb.hash.clone());
        }
    }
    for s in stashes {
        if s.r#ref.to_lowercase().contains(&q_lower) || s.message.to_lowercase().contains(&q_lower)
        {
            target_hashes.insert(s.hash.clone());
        }
    }

    // 2. Check direct commit hash (prefix or full SHA across repo)
    let q_trimmed = query.trim();
    if q_trimmed.len() >= 3 && q_trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        if let Ok(disambiguated) = git_exec(
            root,
            &["rev-parse", &format!("--disambiguate={}", q_trimmed)],
        ) {
            for line in disambiguated.lines() {
                let h = line.trim();
                if !h.is_empty() {
                    target_hashes.insert(h.to_string());
                }
            }
        }
        if let Ok(resolved) = git_exec(
            root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{}^{{commit}}", q_trimmed),
            ],
        ) {
            let r_hash = resolved.trim().to_string();
            if !r_hash.is_empty() {
                target_hashes.insert(r_hash);
            }
        }
    }

    let mut all_commits: Vec<Commit> = Vec::new();
    let mut seen_hashes: HashSet<String> = HashSet::new();

    // 3. Fetch commit details for matched refs & SHAs
    if !target_hashes.is_empty() {
        let mut no_walk_args: Vec<String> = vec![
            "log".to_string(),
            "-z".to_string(),
            "--no-walk".to_string(),
            format!("--format={}", LOG_FORMAT),
        ];
        for h in &target_hashes {
            no_walk_args.push(h.clone());
        }
        let str_args: Vec<&str> = no_walk_args.iter().map(|s| s.as_str()).collect();
        if let Ok(out) = git_exec(root, &str_args) {
            for c in parse_log(&out) {
                if seen_hashes.insert(c.hash.clone()) {
                    all_commits.push(c);
                }
            }
        }
    }

    // Default history includes user-facing refs, not private refs such as agent checkpoints.
    let mut scope_args: Vec<String> = Vec::new();
    match scope {
        Some(Scope::Current) => scope_args.push("HEAD".to_string()),
        Some(Scope::Local) => scope_args.push("--branches".to_string()),
        Some(Scope::Refs { refs }) => {
            for r in refs {
                scope_args.push(r.clone());
            }
        }
        None => add_user_history_refs(&mut scope_args, stashes),
    }

    let max_fetch = limit.max(2000);
    let count_arg = format!("--max-count={}", max_fetch + 50);

    // 4. Git log --grep (case-insensitive across commit messages)
    let mut grep_args = vec![
        "log".to_string(),
        "-z".to_string(),
        "-i".to_string(),
        format!("--grep={}", q_trimmed),
        count_arg.clone(),
        format!("--format={}", LOG_FORMAT),
    ];
    grep_args.extend(scope_args.clone());
    let str_grep: Vec<&str> = grep_args.iter().map(|s| s.as_str()).collect();
    if let Ok(out) = git_exec(root, &str_grep) {
        for c in parse_log(&out) {
            if seen_hashes.insert(c.hash.clone()) {
                all_commits.push(c);
            }
        }
    }

    // 5. Git log --author (case-insensitive across author name and email)
    let mut author_args = vec![
        "log".to_string(),
        "-z".to_string(),
        "-i".to_string(),
        format!("--author={}", q_trimmed),
        count_arg,
        format!("--format={}", LOG_FORMAT),
    ];
    author_args.extend(scope_args);
    let str_author: Vec<&str> = author_args.iter().map(|s| s.as_str()).collect();
    if let Ok(out) = git_exec(root, &str_author) {
        for c in parse_log(&out) {
            if seen_hashes.insert(c.hash.clone()) {
                all_commits.push(c);
            }
        }
    }

    // 6. Sort all commits by commit date descending
    all_commits.sort_by(|a, b| b.date.cmp(&a.date));
    all_commits
}
