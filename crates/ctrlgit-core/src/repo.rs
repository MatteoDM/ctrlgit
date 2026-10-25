use crate::config::CtrlGitConfig;
use crate::error::{AppError, AppResult};
use crate::git::exec::git_exec;
use crate::git::inproc_state;
use crate::git::parse::*;
use crate::types::*;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Everything a refresh needs to tell whether the repository changed since the last one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefreshCursor {
    history: Option<u64>,
    status: u64,
    submodules: u64,
    operation: Option<String>,
    submodule_paths: Vec<String>,
}

/// The part of [`RepoState`] that changes when files are edited, staged or conflicted.
#[derive(Debug, Clone)]
pub struct WorkingSnapshot {
    pub working: WorkingState,
    pub changes: usize,
    pub conflict_files: Vec<ConflictFile>,
    pub operation: Option<String>,
    pub operation_detail: Option<OperationDetail>,
    /// `None` when no submodule moved, so the previous list is still valid.
    pub submodules: Option<Vec<Submodule>>,
}

/// Result of [`refresh_repo_state`].
#[derive(Debug, Clone)]
pub enum RefreshOutcome {
    /// History or refs changed (or there was no previous refresh): a complete new state.
    Full(Box<RepoState>),
    /// Only the working tree, operation or submodules changed.
    Working(WorkingSnapshot),
    /// Nothing changed since the cursor was taken.
    Unchanged,
}

impl RepoState {
    /// Applies a working-tree refresh, keeping history, refs and the commit rows.
    pub fn apply_working(&mut self, snapshot: WorkingSnapshot) {
        self.working = snapshot.working;
        self.changes = snapshot.changes;
        self.conflict_files = snapshot.conflict_files;
        self.operation = snapshot.operation;
        self.operation_detail = snapshot.operation_detail;
        if let Some(submodules) = snapshot.submodules {
            self.submodules = submodules;
        }
    }
}

/// Refreshes the repository doing as little work as possible.
///
/// Without a cursor, or when the history fingerprint (HEAD, refs, packed-refs, stash reflog,
/// config — read from the filesystem) moved, the whole state is rebuilt. Otherwise only the
/// status is read, in process when possible ([`working_status`]); submodules are re-inspected
/// only when one of them moved. An idle repository therefore usually costs no git process.
pub fn refresh_repo_state(
    root: &str,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
    cursor: Option<&RefreshCursor>,
) -> AppResult<(RefreshOutcome, RefreshCursor)> {
    let root_path = Path::new(root);
    // Taken before reading anything, so a change made during the refresh is seen next time.
    let history = crate::git::gitdir::history_fingerprint(root_path);

    let Some(previous) = cursor.filter(|c| history.is_some() && c.history == history) else {
        let (state, status) = assemble_repo_state_with_status(root, limit, filter, scope, config)?;
        let submodule_paths: Vec<String> =
            state.submodules.iter().map(|s| s.path.clone()).collect();
        let next = RefreshCursor {
            history,
            status: working_digest(root_path, &status, &state.working),
            submodules: submodule_digest(root_path, &submodule_paths, &state.working),
            operation: state.operation.clone(),
            submodule_paths,
        };
        return Ok((RefreshOutcome::Full(Box::new(state)), next));
    };

    let status_out = working_status(root)?;
    let working = parse_status(&status_out);
    let operation = crate::git::gitdir::detect_operation(root_path);
    let mut next = RefreshCursor {
        history,
        status: working_digest(root_path, &status_out, &working),
        submodules: submodule_digest(root_path, &previous.submodule_paths, &working),
        operation: operation.clone(),
        submodule_paths: previous.submodule_paths.clone(),
    };
    if &next == previous {
        return Ok((RefreshOutcome::Unchanged, next));
    }

    let submodules = (next.submodules != previous.submodules).then(|| {
        let submodules = detect_submodules_with_status(root, &working);
        next.submodule_paths = submodules.iter().map(|s| s.path.clone()).collect();
        next.submodules = submodule_digest(root_path, &next.submodule_paths, &working);
        submodules
    });
    let operation_detail = operation
        .as_deref()
        .and_then(|kind| crate::ops::operation_detail(root, kind));
    let snapshot = WorkingSnapshot {
        changes: change_count(&working),
        conflict_files: conflict_files_from(&working),
        working,
        operation,
        operation_detail,
        submodules,
    };
    Ok((RefreshOutcome::Working(snapshot), next))
}

/// Fingerprints `git status` output plus the size and mtime of every changed file and of the
/// index, so editing an already-modified file or re-staging it still counts as a change.
fn working_digest(root: &Path, status_out: &str, working: &WorkingState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    status_out.hash(&mut hasher);
    let index = crate::git::gitdir::resolve_git_dirs(root).map(|dirs| dirs.git_dir.join("index"));
    index
        .and_then(|index| std::fs::metadata(index).ok())
        .map(|meta| (meta.len(), meta.modified().ok()))
        .hash(&mut hasher);
    let changed = working.unstaged.iter().chain(&working.conflicts);
    crate::git::gitdir::file_stamps(root, changed.map(|file| file.path.as_str())).hash(&mut hasher);
    hasher.finish()
}

/// Fingerprints `.gitmodules`, each submodule's own history and its status entries in the
/// parent, so a commit or checkout inside a submodule is noticed without running git there.
fn submodule_digest(root: &Path, paths: &[String], working: &WorkingState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::fs::metadata(root.join(".gitmodules"))
        .ok()
        .map(|meta| (meta.len(), meta.modified().ok()))
        .hash(&mut hasher);
    for path in paths {
        path.hash(&mut hasher);
        crate::git::gitdir::history_fingerprint(&root.join(path)).hash(&mut hasher);
        // A cherry-pick stopping on a conflict leaves HEAD where it was: only its marker shows.
        crate::git::gitdir::detect_operation(&root.join(path)).hash(&mut hasher);
        for file in working
            .staged
            .iter()
            .chain(&working.unstaged)
            .chain(&working.conflicts)
            .filter(|file| &file.path == path)
        {
            file.status.hash(&mut hasher);
        }
    }
    hasher.finish()
}

fn change_count(working: &WorkingState) -> usize {
    working.staged.len() + working.unstaged.len() + working.conflicts.len()
}

fn conflict_files_from(working: &WorkingState) -> Vec<ConflictFile> {
    working
        .conflicts
        .iter()
        .map(|c| ConflictFile {
            path: c.path.clone(),
            conflicts: 1,
            resolvable: Vec::new(),
        })
        .collect()
}

pub fn assemble_repo_state(
    root: &str,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
) -> AppResult<RepoState> {
    assemble_repo_state_with_status(root, limit, filter, scope, config).map(|(state, _)| state)
}

/// Builds the full state and returns the `git status` output it used.
fn assemble_repo_state_with_status(
    root: &str,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
) -> AppResult<(RepoState, String)> {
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
        (status_out, working),
        identity,
        op,
        bisect,
        parent_repo,
        recent_moves,
    ) = std::thread::scope(|s| {
        let t_head = s.spawn(|| {
            read_or_git(root, inproc_state::head_commit, &["rev-parse", "--verify", "--quiet", "HEAD"])
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        });
        let t_branch = s.spawn(|| {
            read_or_git(root, inproc_state::head_branch, &["symbolic-ref", "--quiet", "HEAD"])
                .ok()
                .map(|s| s.trim().replace("refs/heads/", ""))
                .filter(|s| !s.is_empty())
        });
        let t_refs = s.spawn(|| {
            let format = format!("--format={}", REF_FORMAT);
            let refs_out = read_or_git(root, inproc_state::refs_output, &["for-each-ref", &format])
                .unwrap_or_default();
            parse_refs(&refs_out)
        });
        let t_stashes = s.spawn(|| {
            let format = format!("--format={}", STASH_FORMAT);
            let stash_out =
                read_or_git(root, inproc_state::stash_output, &["stash", "list", "-z", &format])
                    .unwrap_or_default();
            parse_stashes(&stash_out)
        });
        let t_worktrees = s.spawn(|| {
            let worktree_out =
                read_or_git(root, inproc_state::worktree_output, &["worktree", "list", "--porcelain"])
                    .unwrap_or_default();
            let mut worktrees = parse_worktrees(&worktree_out, root);
            for worktree in worktrees.iter_mut().filter(|w| !w.current && !w.prunable) {
                worktree.operation = crate::git::gitdir::detect_operation(Path::new(&worktree.path));
            }
            worktrees
        });
        let t_remotes = s.spawn(|| {
            let remote_out =
                read_or_git(root, inproc_state::remote_output, &["remote"]).unwrap_or_default();
            parse_remotes(&remote_out)
        });
        let t_status = s.spawn(|| {
            let status_out = working_status(root).unwrap_or_default();
            let working = parse_status(&status_out);
            (status_out, working)
        });
        let t_identity = s.spawn(|| {
            let identity_out = read_or_git(
                root,
                inproc_state::identity_output,
                &["config", "--get-regexp", "^user\\.(name|email)$"],
            )
            .unwrap_or_default();
            parse_identity(&identity_out)
        });
        let t_op = s.spawn(|| crate::git::gitdir::detect_operation(repo_path));
        let t_bisect = s.spawn(|| detect_bisect(root));
        let t_parent = s.spawn(|| {
            read_or_git(
                root,
                inproc_state::superproject_output,
                &["rev-parse", "--show-superproject-working-tree"],
            )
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
        let t_reflog = s.spawn(|| {
            read_or_git(
                root,
                |root| inproc_state::head_reflog_messages(root, 50),
                &["reflog", "--max-count=50", "--format=%gs", "HEAD"],
            )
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
            t_reflog.join().unwrap(),
        )
    });

    let internal_stash_hashes = internal_stash_commit_hashes(&stashes);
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

        let mut parsed = match graph_log_inproc(root, filter, scope, &stashes, count_to_fetch) {
            Some(commits) => commits,
            None => {
                let str_log_args: Vec<&str> = log_args.iter().map(|s| s.as_str()).collect();
                parse_log(&git_exec(root, &str_log_args).unwrap_or_default())
            }
        };
        parsed.retain(|commit| !internal_stash_hashes.contains(&commit.hash));
        let more = parsed.len() > limit;
        parsed.truncate(limit);
        (parsed, more)
    };

    let rows: Vec<Row> = children_before_parents(commits)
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

    let conflict_files = conflict_files_from(&working);
    let submodules = detect_submodules_with_status(root, &working);

    let github = detect_github_info(root, &remotes);
    let changes_count = change_count(&working);

    let state = RepoState {
        root: root.to_string(),
        name,
        head,
        branch,
        branches: parsed_refs.branches,
        remote_branches: parsed_refs.remote_branches,
        remote_only_tags: crate::remote_tags::remote_only_tags(root, &parsed_refs.tags),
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
        operation_detail: op.as_deref().and_then(|kind| crate::ops::operation_detail(root, kind)),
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
    };
    Ok((state, status_out))
}

/// `commits` reordered so every commit comes after all of its children in the list, otherwise
/// in the order given. `git log`'s default order is by committer date alone, so a commit dated
/// before its parent (clock skew) is listed after that parent; the graph would leave the
/// child's lane open to the bottom, waiting for a parent it already drew above.
fn children_before_parents(commits: Vec<Commit>) -> Vec<Commit> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let index: HashMap<&str, usize> =
        commits.iter().enumerate().map(|(i, c)| (c.hash.as_str(), i)).collect();
    let mut misplaced = false;
    let mut children = vec![0usize; commits.len()];
    for (i, commit) in commits.iter().enumerate() {
        for parent in &commit.parents {
            if let Some(&p) = index.get(parent.as_str()) {
                children[p] += 1;
                misplaced |= p < i;
            }
        }
    }
    if !misplaced {
        return commits;
    }
    // Kahn's algorithm, always taking the earliest ready commit: an already valid prefix stays put.
    let mut ready: BinaryHeap<Reverse<usize>> =
        (0..commits.len()).filter(|&i| children[i] == 0).map(Reverse).collect();
    let mut order = Vec::with_capacity(commits.len());
    while let Some(Reverse(i)) = ready.pop() {
        order.push(i);
        for parent in &commits[i].parents {
            if let Some(&p) = index.get(parent.as_str()) {
                children[p] -= 1;
                if children[p] == 0 {
                    ready.push(Reverse(p));
                }
            }
        }
    }
    drop(index);
    let mut slots: Vec<Option<Commit>> = commits.into_iter().map(Some).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

fn internal_stash_commit_hashes(stashes: &[Stash]) -> HashSet<String> {
    // A stash commit's first parent is the base commit; later parents are
    // Git's synthetic index and optional untracked-file snapshots.
    stashes
        .iter()
        .flat_map(|stash| stash.snapshot_parents.iter().cloned())
        .collect()
}

/// HEAD is walked too: during a rebase or cherry-pick it is detached, and the commits replayed so
/// far belong to no branch until the operation ends. `--ignore-missing` keeps an unborn HEAD from
/// failing the log.
/// The graph's `git log` read in process, for the filters and scopes it reproduces: the same
/// start points as the arguments built in [`assemble_repo_state`]. `None` runs git.
fn graph_log_inproc(
    root: &str,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    stashes: &[Stash],
    max_count: usize,
) -> Option<Vec<Commit>> {
    use crate::git::inproc_state::{LogTip, log};
    if !crate::git::inproc::enabled() {
        return None;
    }
    let stashes = stashes.iter().take(25).map(|s| s.hash.as_str());
    let tips: Vec<LogTip<'_>> = match (filter, scope) {
        (Some(Filter::Ref { r#ref, .. }), _) => vec![LogTip::Required(r#ref)],
        (Some(_), _) => return None,
        (None, None) => [LogTip::Prefix("refs/heads/"), LogTip::Prefix("refs/remotes/"), LogTip::Prefix("refs/tags/"), LogTip::Rev("HEAD")]
            .into_iter()
            .chain(stashes.map(LogTip::Rev))
            .collect(),
        (None, Some(Scope::Current)) => std::iter::once(LogTip::Required("HEAD"))
            .chain(stashes.map(LogTip::Required))
            .collect(),
        (None, Some(Scope::Local)) => std::iter::once(LogTip::Prefix("refs/heads/"))
            .chain(stashes.map(LogTip::Required))
            .collect(),
        (None, Some(Scope::Refs { refs })) => refs.iter().map(|r| LogTip::Required(r)).collect(),
    };
    match log(root, &tips, max_count) {
        Ok(commits) => Some(commits),
        Err(e) => {
            log::debug!("in-process log fell back to git: {e}");
            None
        }
    }
}

fn add_user_history_refs(args: &mut Vec<String>, stashes: &[Stash]) {
    args.extend([
        "--branches".to_string(),
        "--remotes".to_string(),
        "--tags".to_string(),
        "--ignore-missing".to_string(),
        "HEAD".to_string(),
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
    let internal_stash_hashes = internal_stash_commit_hashes(&stashes);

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

/// The output of `git <args>`, read in process by `read` when possible; the git command runs
/// when in-process reads are off or `read` declines.
fn read_or_git<T: Into<ReadOutput>>(
    root: &str,
    read: impl FnOnce(&str) -> Result<T, String>,
    args: &[&str],
) -> AppResult<String> {
    if crate::git::inproc::enabled() {
        match read(root) {
            Ok(out) => return out.into().0.ok_or_else(|| AppError::General("not found".into())),
            Err(e) => log::debug!("in-process `git {}` fell back to git: {e}", args.join(" ")),
        }
    }
    git_exec(root, args)
}

/// What a command printed; `None` where the command fails (`rev-parse --verify` of an unborn
/// HEAD, `symbolic-ref` of a detached one).
struct ReadOutput(Option<String>);

impl From<String> for ReadOutput {
    fn from(out: String) -> Self {
        Self(Some(out))
    }
}

impl From<Option<String>> for ReadOutput {
    fn from(out: Option<String>) -> Self {
        Self(out)
    }
}

/// `git status` with [`STATUS_ARGS`], read in process when possible: the periodic refresh runs
/// it every few seconds, and a `git` process can cost a second on Windows.
pub fn working_status(root: &str) -> AppResult<String> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::status_porcelain(root) {
            Ok(out) => return Ok(out),
            Err(e) => log::debug!("in-process status fell back to git: {e}"),
        }
    }
    git_exec(root, STATUS_ARGS)
}

/// A commit's details and changed files. Commits named by full id are remembered, so going
/// back to one, or to one [`prefetch_commit_detail`] read, is instant.
pub fn get_commit_detail(root: &str, hash: &str) -> AppResult<Option<CommitDetail>> {
    use crate::git::inproc_cache;
    if let Some(detail) = inproc_cache::commit_detail(root, hash) {
        return Ok(Some(detail));
    }
    let mode = inproc_cache::read_mode();
    let detail = read_commit_detail(root, hash)?;
    if let Some(detail) = &detail {
        inproc_cache::put_commit_detail(root, mode, hash, detail);
    }
    Ok(detail)
}

/// The details of commit `hash` if they are already cached; never reads the repository.
pub fn cached_commit_detail(root: &str, hash: &str) -> Option<CommitDetail> {
    crate::git::inproc_cache::commit_detail(root, hash)
}

/// Reads and caches the details of commit `hash` in process, for a later click; does nothing
/// when that would take a `git` process.
pub fn prefetch_commit_detail(root: &str, hash: &str) {
    use crate::git::{inproc, inproc_cache};
    let mode = inproc_cache::read_mode();
    if !inproc::enabled() || inproc_cache::commit_detail(root, hash).is_some() {
        return;
    }
    if let Ok(Some(detail)) = inproc::commit_detail(root, hash) {
        inproc_cache::put_commit_detail(root, mode, hash, &detail);
    }
}

fn read_commit_detail(root: &str, hash: &str) -> AppResult<Option<CommitDetail>> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::commit_detail(root, hash) {
            Ok(detail) => return Ok(detail),
            Err(e) => log::debug!("in-process commit detail of {hash} fell back to git: {e}"),
        }
    }
    get_commit_detail_cli(root, hash)
}

/// [`get_commit_detail`] through `git show` and `git diff-tree`; tests compare both paths.
#[doc(hidden)]
pub fn get_commit_detail_cli(root: &str, hash: &str) -> AppResult<Option<CommitDetail>> {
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

fn detect_bisect(root: &str) -> Option<Bisect> {
    let out = read_or_git(
        root,
        inproc_state::bisect_output,
        &["for-each-ref", "--format=%(refname) %(objectname)", "refs/bisect"],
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
    let out = read_or_git(
        root,
        |root| inproc_state::remote_url(root, remote_to_check),
        &["remote", "get-url", remote_to_check],
    )
    .ok()?;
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
