use crate::config::CtrlGitConfig;
use crate::error::{AppError, AppResult};
use crate::git::exec::{git_exec, git_exec_stdin, git_exec_stream_until};
use crate::git::inproc_state;
use crate::git::inproc_state::{Given, LogWalk};
use crate::git::mailmap::Mailmap;
use crate::git::parse::*;
use crate::rows::{HistoryKey, HistoryRead, Known, Rows, Shown, WalkedAt};
use crate::types::*;
use crate::unread::{self, or_unread};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Everything a refresh needs to tell whether the repository changed since the last one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefreshCursor {
    history: Option<u64>,
    status: u64,
    submodules: u64,
    operation: Option<String>,
    submodule_paths: Vec<String>,
    /// The paths `.gitmodules` declares that have no gitlink, so are no submodule
    /// ([`crate::git::parse::read_submodules_and_unlisted`]): their rows in the list are watched, so
    /// that a gitlink staged there again lists the submodule on the next tick.
    unlisted_submodule_paths: Vec<String>,
    /// What is read of each checked-out submodule's own working tree on a refresh.
    submodule_looks: Vec<(String, SubmoduleLook)>,
    /// The uncommitted work found in those submodules: `(changed, untracked)` by path.
    submodule_dirt: Vec<(String, Option<(i32, Option<i32>)>)>,
    /// Whether the submodules' working trees were looked at (the setting when read).
    submodule_look_inside: bool,
    /// When those working trees were last read.
    submodules_read_at: ReadAt,
    /// The submodules whose `ignore` is `all` ([`hidden_submodules`]): their change in the
    /// working tree is left out of the list, as `git status` leaves it out.
    hidden_submodules: Vec<String>,
    /// Why the operation in progress could not be read.
    operation_unread: Option<String>,
    /// The commit checked out could not be read, so no tick says what changed since it: whether the
    /// repository's files say why, and so when it is back.
    commit_unread: Option<bool>,
    /// Where the other worktrees are ([`crate::git::gitdir::other_worktrees_stamp`]).
    worktrees: Option<u64>,
    /// A part a tick does not read could not be: when all is read again.
    try_again: TryAgain,
}

/// When all of a repository is read again by itself, as a part of it could not be: what was in the way
/// may go (another program's hold on a file) and leave no trace the refresh sees. Each time twice as
/// late, up to five minutes: a branch damaged for good costs a whole read, on a large repository too.
/// Not part of what a refresh compares, as [`ReadAt`].
#[derive(Debug, Clone, Copy, Default)]
struct TryAgain(Option<(std::time::Instant, std::time::Duration)>);

impl TryAgain {
    const FIRST: std::time::Duration = std::time::Duration::from_secs(10);
    const LAST: std::time::Duration = std::time::Duration::from_secs(300);

    fn due(self) -> bool {
        self.0.is_some_and(|(since, wait)| since.elapsed() >= wait)
    }

    /// From now, after this one ran out (or the first time).
    fn next(self) -> Self {
        let wait = self
            .0
            .map_or(Self::FIRST, |(_, wait)| (wait * 2).min(Self::LAST));
        Self(Some((std::time::Instant::now(), wait)))
    }
}

impl PartialEq for TryAgain {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for TryAgain {}

/// When the submodules' working trees were last read (`None`: on the next refresh). Not part of
/// what a refresh compares: reading them again finds the repository unchanged when nothing
/// moved.
#[derive(Debug, Clone, Copy, Default)]
struct ReadAt(Option<std::time::Instant>);

impl PartialEq for ReadAt {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for ReadAt {}

impl RefreshCursor {
    /// Reads the submodules' working trees on the next refresh, whatever the interval says:
    /// when the window comes back, where they were probably edited.
    pub fn read_submodules_next_time(&mut self) {
        self.submodules_read_at = ReadAt(None);
    }
}

/// How often an idle refresh reads the submodules' own working trees
/// (`ctrlgit.submodules.statusIntervalSeconds`, 5 s to an hour). A full refresh, which follows
/// every git action, and the window coming back read them anyway.
fn submodule_read_interval(config: &CtrlGitConfig) -> std::time::Duration {
    std::time::Duration::from_secs(u64::from(
        config.submodules_status_interval_seconds.clamp(5, 3600),
    ))
}

/// The part of [`RepoState`] that changes when files are edited, staged or conflicted.
#[derive(Debug, Clone)]
pub struct WorkingSnapshot {
    pub working: WorkingState,
    pub changes: usize,
    pub conflict_files: Vec<ConflictFile>,
    pub operation: Option<String>,
    pub operation_detail: Option<OperationDetail>,
    pub changes_set_aside: bool,
    pub stash_applied: Option<crate::ops::StashApplied>,
    /// `None` when no submodule moved, so the previous list is still valid.
    pub submodules: Option<Vec<Submodule>>,
    /// `None` when no other worktree moved.
    pub worktrees: Option<Vec<Worktree>>,
    /// The changes or the operation in progress, when they could not be read: what this holds of them
    /// is nothing, and [`RepoState::apply_working`] leaves what was shown.
    pub unread: Vec<UnreadPart>,
}

/// Result of [`refresh_repo_state`].
// One value per refresh, moved straight into the app: boxing `Working` too would only add an
// allocation.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum RefreshOutcome {
    /// History or refs changed (or there was no previous refresh): a complete new state.
    Full(Box<RepoState>),
    /// Only the working tree, operation or submodules changed.
    Working(WorkingSnapshot),
    /// Nothing changed since the cursor was taken.
    Unchanged,
    /// A submodule that came since the repository was looked at would have git run these commands
    /// of its own: it was not read, and *Trust This Repository?* is to be asked
    /// ([`crate::trust_nested`]).
    NotTrusted(Vec<crate::trust::RepoCommand>),
}

impl RepoState {
    /// How many changes are this repository's own, leaving out the submodules listed only for
    /// the work inside them (which `git stash`, a patch or a discard here don't reach).
    pub fn own_changes(&self) -> usize {
        self.changes
            .saturating_sub(self.working.work_inside_submodules.len())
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
    refresh_what_is_shown(
        root,
        limit,
        filter,
        scope,
        config,
        cursor,
        &Shown::default(),
    )
}

/// [`refresh_repo_state`] of a repository on screen: a full read gives again the commits `shown`
/// has without reading them, and where the history did not move the very same rows
/// ([`Rows::same_history`]). `shown` is of the repository at `root`.
pub fn refresh_what_is_shown(
    root: &str,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
    cursor: Option<&RefreshCursor>,
    shown: &Shown,
) -> AppResult<(RefreshOutcome, RefreshCursor)> {
    crate::git::inproc::config_checked_once(|| {
        refresh(root, limit, filter, scope, config, cursor, shown)
    })
}

fn refresh(
    root: &str,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
    cursor: Option<&RefreshCursor>,
    shown: &Shown,
) -> AppResult<(RefreshOutcome, RefreshCursor)> {
    // The one above it is not the repository of this tab.
    crate::git::exec::refuse_a_repository_gone(Path::new(root))?;
    crate::git::gitdir::refuse_a_file_never_read(Path::new(root))?;
    if cursor.is_none() {
        crate::git::gitdir::refuse_a_file_never_read_inside(Path::new(root))?;
    }
    // Before anything reads a submodule that came since the repository was looked at.
    let commands = crate::trust_nested::commands_in_the_index(root)?;
    if !commands.is_empty() {
        return Ok((
            RefreshOutcome::NotTrusted(commands),
            cursor.cloned().unwrap_or_default(),
        ));
    }
    read(root, limit, filter, scope, config, cursor, shown)
}

/// [`refresh`], its submodules looked at.
fn read(
    root: &str,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
    cursor: Option<&RefreshCursor>,
    shown: &Shown,
) -> AppResult<(RefreshOutcome, RefreshCursor)> {
    let root_path = Path::new(root);
    // Taken before reading anything, so a change made during the refresh is seen next time.
    let history = crate::git::gitdir::history_to_read(root_path)?;
    let worktrees_at = crate::git::gitdir::other_worktrees_stamp(root_path);

    let tried = cursor
        .map(|c| c.try_again)
        .filter(|again| again.due())
        .unwrap_or_default();
    // Read as before, a branch whose file can't be opened gives another answer, not another stamp.
    let commit_is_back = |c: &RefreshCursor| {
        c.commit_unread == Some(true) && !crate::git::head::unread_in_files(root)
    };
    let same = |c: &&RefreshCursor| history.is_some() && c.history == history;
    let previous = cursor
        .filter(same)
        .filter(|c| !c.try_again.due() && !commit_is_back(c));
    // What a tick reads of the changes; not without the commit they are changes of.
    let tick = previous
        .filter(|c| c.commit_unread.is_none())
        .map(|c| (c, unread::changes(root)));
    let status_moved = |c: &RefreshCursor, status: &str, working: &mut WorkingState| {
        working.index_stamp = index_stamp(root_path);
        let digest = working_digest(
            root_path,
            status,
            working,
            &c.hidden_submodules,
            &c.submodule_paths,
        );
        (digest != c.status, digest)
    };
    let tick = match tick {
        Some((c, Ok((status, mut working)))) => {
            let (moved, digest) = status_moved(c, &status, &mut working);
            // The branch became unreadable with nothing else changed: every file is staged to git.
            (!(moved && crate::git::head::unread_in_files(root)))
                .then_some((c, Ok((status, working, digest))))
        }
        Some((c, Err(why))) => Some((c, Err(why))),
        None => None,
    };
    if let Some(previous) = previous.filter(|c| c.commit_unread.is_some()) {
        return Ok((RefreshOutcome::Unchanged, previous.clone()));
    }

    let Some((previous, changes)) = tick else {
        let (mut state, status, unlisted_submodule_paths) =
            assemble_repo_state_with_status(root, limit, filter, scope, config, history, shown)?;
        state.working.index_stamp = index_stamp(root_path);
        let submodule_paths: Vec<String> =
            state.submodules.iter().map(|s| s.path.clone()).collect();
        let hidden = hidden_submodules(&state.submodules);
        let next = RefreshCursor {
            history,
            status: working_digest(
                root_path,
                &status,
                &state.working,
                &hidden,
                &submodule_paths,
            ),
            submodules: submodule_digest(
                root_path,
                &submodule_paths,
                &unlisted_submodule_paths,
                &state.working,
                &hidden,
            ),
            hidden_submodules: hidden,
            operation: state.operation.clone(),
            submodule_paths,
            unlisted_submodule_paths,
            submodule_looks: submodule_looks(&state.submodules, config),
            submodule_dirt: dirt_of(&state.submodules),
            submodule_look_inside: config.submodules_show_status_badges,
            submodules_read_at: ReadAt(Some(std::time::Instant::now())),
            operation_unread: why_not_read(&state.unread, RepoPart::Operation),
            worktrees: worktrees_at,
            commit_unread: state
                .unread(RepoPart::Commit)
                .map(|_| crate::git::head::unread_in_files(root)),
            try_again: match state.unread.iter().all(|u| u.part == RepoPart::Changes) {
                true => TryAgain::default(),
                false => tried.next(),
            },
        };
        // As a tick that can't read them says it: nothing new while the reason is the same.
        let next = match why_not_read(&state.unread, RepoPart::Changes) {
            // The submodules shown stay with them: read again with them, whatever these are.
            Some(why) => RefreshCursor {
                status: unread_digest(&why),
                submodules: unread_digest(&why),
                ..next
            },
            None => next,
        };
        return Ok((RefreshOutcome::Full(Box::new(state)), next));
    };

    let (operation, operation_unread) = match crate::git::gitdir::operation_or_unread(root_path) {
        Ok(operation) => (operation, None),
        Err(why) => (previous.operation.clone(), Some(why)),
    };
    let mut unread: Vec<UnreadPart> = Vec::new();
    if let Some(why) = &operation_unread {
        unread.push(UnreadPart::whole(RepoPart::Operation, why.clone()));
    }
    let (status_out, mut working, status) = match changes {
        Ok(read) => read,
        Err(why) => {
            // The list stays as it was shown, and so do the submodules beside it.
            let mut next = RefreshCursor {
                status: unread_digest(&why),
                operation: operation.clone(),
                operation_unread,
                worktrees: worktrees_at,
                ..previous.clone()
            };
            if &next == previous {
                return Ok((RefreshOutcome::Unchanged, next));
            }
            let worktrees = worktrees_moved(root, &mut next, previous, &mut unread);
            unread.push(UnreadPart::whole(RepoPart::Changes, why));
            let working = WorkingState::default();
            let snapshot = WorkingSnapshot {
                changes: 0,
                stash_applied: None,
                conflict_files: Vec::new(),
                operation_detail: crate::ops::operation_detail_with(
                    root,
                    operation.as_deref(),
                    &working,
                ),
                working,
                changes_set_aside: crate::ops::left_by_a_merge(root),
                operation,
                submodules: None,
                worktrees,
                unread,
            };
            return Ok((RefreshOutcome::Working(snapshot), next));
        }
    };
    // The submodules' own working trees, read once the interval has passed (or when asked,
    // `read_submodules_next_time`), and only in process: with git it would be a process per
    // submodule. Otherwise they are read again when something else about the submodules
    // changed. A submodule that can't be read in process keeps what was found before.
    let due = previous
        .submodules_read_at
        .0
        .is_none_or(|at| at.elapsed() >= submodule_read_interval(config));
    let statuses = (due && !previous.submodule_looks.is_empty() && crate::git::inproc::enabled())
        .then(|| submodule_worktree_statuses(root, &previous.submodule_looks));
    let submodule_dirt = match &statuses {
        Some(statuses) => {
            let looks: HashMap<&str, SubmoduleLook> = previous
                .submodule_looks
                .iter()
                .map(|(path, look)| (path.as_str(), *look))
                .collect();
            previous
                .submodule_dirt
                .iter()
                .map(|(path, before)| {
                    let now = match (statuses.get(path), looks.get(path.as_str()).copied()) {
                        (Some(status), Some(look)) => submodule_dirt(Some(status), look),
                        _ => *before,
                    };
                    (path.clone(), now)
                })
                .collect()
        }
        None => previous.submodule_dirt.clone(),
    };
    let hidden = &previous.hidden_submodules;
    let mut next = RefreshCursor {
        history,
        status,
        submodules: submodule_digest(
            root_path,
            &previous.submodule_paths,
            &previous.unlisted_submodule_paths,
            &working,
            hidden,
        ),
        hidden_submodules: hidden.clone(),
        operation: operation.clone(),
        submodule_paths: previous.submodule_paths.clone(),
        unlisted_submodule_paths: previous.unlisted_submodule_paths.clone(),
        submodule_looks: previous.submodule_looks.clone(),
        submodule_dirt,
        submodule_look_inside: config.submodules_show_status_badges,
        submodules_read_at: if statuses.is_some() {
            ReadAt(Some(std::time::Instant::now()))
        } else {
            previous.submodules_read_at
        },
        operation_unread,
        commit_unread: None,
        worktrees: worktrees_at,
        try_again: previous.try_again,
    };
    if &next == previous {
        return Ok((RefreshOutcome::Unchanged, next));
    }

    let worktrees = worktrees_moved(root, &mut next, previous, &mut unread);
    let submodules = (next.submodules != previous.submodules
        || next.submodule_dirt != previous.submodule_dirt
        || next.submodule_look_inside != previous.submodule_look_inside)
        .then(|| {
            let read = crate::git::parse::read_submodules_and_unlisted(
                root,
                &working,
                config.submodules_show_status_badges,
                statuses.as_ref(),
            );
            let (submodules, unlisted) = match read {
                Ok(read) => read,
                Err(error) => {
                    unread.push(UnreadPart::whole(
                        RepoPart::Submodules,
                        unread::why_of(error),
                    ));
                    next.try_again = TryAgain::default().next();
                    return None;
                }
            };
            next.submodule_paths = submodules.iter().map(|s| s.path.clone()).collect();
            next.unlisted_submodule_paths = unlisted;
            let hidden = hidden_submodules(&submodules);
            if hidden != next.hidden_submodules || next.submodule_paths != previous.submodule_paths
            {
                // What `ignore = all` hides, or which submodules are declared, changed
                // (`.gitmodules` edited): the files hashed as a full refresh would, or the next
                // tick takes the change for another one.
                next.status = working_digest(
                    root_path,
                    &status_out,
                    &working,
                    &hidden,
                    &next.submodule_paths,
                );
            }
            next.hidden_submodules = hidden;
            next.submodules = submodule_digest(
                root_path,
                &next.submodule_paths,
                &next.unlisted_submodule_paths,
                &working,
                &next.hidden_submodules,
            );
            next.submodule_looks = submodule_looks(&submodules, config);
            next.submodule_dirt = dirt_of(&submodules);
            if config.submodules_show_status_badges {
                next.submodules_read_at = ReadAt(Some(std::time::Instant::now()));
            }
            Some(submodules)
        })
        .flatten();
    hide_ignored_submodules(&mut working, &next.hidden_submodules);
    list_work_inside_submodules(
        &mut working,
        next.submodule_dirt.iter().map(|(path, dirt)| {
            let dirty =
                dirt.is_some_and(|(changed, untracked)| changed > 0 || untracked.unwrap_or(0) > 0);
            (path.as_str(), dirty)
        }),
    );
    mark_nested_repositories(root_path, &mut working);
    let operation_detail = crate::ops::operation_detail_with(root, operation.as_deref(), &working);
    let conflict_files = conflict_files_from(&working);
    let stash_applied = stash_applied_of(root, operation.as_deref(), &conflict_files);
    let snapshot = WorkingSnapshot {
        changes: change_count(&working),
        stash_applied,
        conflict_files,
        working,
        changes_set_aside: crate::ops::left_by_a_merge(root),
        operation,
        operation_detail,
        submodules,
        worktrees,
        unread,
    };
    Ok((RefreshOutcome::Working(snapshot), next))
}

/// The other worktrees, when one moved since `previous`. Their names in the graph and in the sidebar, never
/// the history: a rebase in another worktree moves its `HEAD` at each step.
fn worktrees_moved(
    root: &str,
    next: &mut RefreshCursor,
    previous: &RefreshCursor,
    unread: &mut Vec<UnreadPart>,
) -> Option<Vec<Worktree>> {
    if next.worktrees == previous.worktrees {
        return None;
    }
    match read_worktrees(root) {
        Ok(worktrees) => Some(worktrees),
        Err(error) => {
            let why = unread::why_of(error);
            unread.push(UnreadPart::whole(RepoPart::Worktrees, why));
            next.try_again = TryAgain::default().next();
            None
        }
    }
}

fn why_not_read(unread: &[UnreadPart], part: RepoPart) -> Option<String> {
    let unread = unread.iter().find(|unread| unread.part == part)?;
    Some(unread.why.clone())
}

/// What stands for the status in a [`RefreshCursor`] when it could not be read, for `why`.
fn unread_digest(why: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    ("not read", why).hash(&mut hasher);
    hasher.finish()
}

/// The size and modification time of the index (the worktree's own in a linked worktree), read
/// once per refresh, after the status: [`WorkingState::index_stamp`].
fn index_stamp(root: &Path) -> Option<crate::git::gitdir::FileStamp> {
    crate::git::gitdir::resolve_git_dirs(root)
        .and_then(|dirs| std::fs::metadata(dirs.git_dir.join("index")).ok())
        .map(|meta| crate::git::gitdir::stamp_of(&meta))
}

/// Fingerprints `git status` output plus the size and mtime of every changed file and of the
/// index ([`WorkingState::index_stamp`], read before), so editing an already-modified file or re-staging it still counts as a change, and
/// whether git's view was found out of date. `declared` are the submodules `submodule_digest`
/// fingerprints with the same cursor: their history is not read twice.
fn working_digest(
    root: &Path,
    status_out: &str,
    working: &WorkingState,
    hidden: &[String],
    declared: &[String],
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    status_out.hash(&mut hasher);
    working.git_view_out_of_date.hash(&mut hasher);
    working.index_stamp.hash(&mut hasher);
    let hidden = path_set(hidden);
    let declared = path_set(declared);
    let changed: Vec<&FileChange> = looking_at(working.unstaged.iter().chain(&working.conflicts))
        .filter(|file| {
            !working.is_work_inside_submodule(&file.path) && !hidden.contains(file.path.as_str())
        })
        .collect();
    let metadata =
        crate::git::gitdir::file_metadata(root, changed.iter().map(|file| file.path.as_str()));
    for (file, meta) in changed.iter().zip(&metadata) {
        meta.as_ref()
            .map(crate::git::gitdir::stamp_of)
            .hash(&mut hasher);
        // A changed row that is a folder is a gitlink (an embedded repository, a submodule) at
        // another commit: a commit or checkout in it changes neither the line nor the folder,
        // so its history is hashed too. Only for such rows (the metadata was read anyway), and
        // not for a declared submodule: `submodule_digest` hashes its history in the same
        // cursor, which a refresh compares whole (review 2026-11-26, B11: read twice a tick).
        if file.status != "?"
            && meta.as_ref().is_some_and(std::fs::Metadata::is_dir)
            && !declared.contains(file.path.as_str())
        {
            crate::git::gitdir::history_fingerprint(&root.join(&file.path)).hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// `paths`, for a question per row of the list of changes.
fn path_set(paths: &[String]) -> HashSet<&str> {
    paths.iter().map(String::as_str).collect()
}

thread_local! {
    static ROWS_LOOKED_AT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many rows of the list of changes the refreshes of this thread went over, each pass
/// counted: a pass per submodule was 60 million of them with 300 submodules and 200 000 changes
/// (tests).
#[doc(hidden)]
pub fn rows_looked_at_on_this_thread() -> usize {
    ROWS_LOOKED_AT.with(std::cell::Cell::get)
}

/// `rows`, counted ([`rows_looked_at_on_this_thread`]) as they are gone over.
fn looking_at<'a>(
    rows: impl Iterator<Item = &'a FileChange>,
) -> impl Iterator<Item = &'a FileChange> {
    rows.inspect(|_| ROWS_LOOKED_AT.with(|rows| rows.set(rows.get() + 1)))
}

/// The submodules whose `ignore` is `all` (`submodule.<name>.ignore`, else
/// `diff.ignoreSubmodules`, compared exactly as git does: `All` is no value for it): git never
/// takes them for modified in the working tree. Only gitlinks: a path `.gitmodules` still
/// declares but that is a file now is listed as any file.
fn hidden_submodules(submodules: &[Submodule]) -> Vec<String> {
    submodules
        .iter()
        .filter(|s| s.ignore.as_deref() == Some("all"))
        .filter(|s| s.recorded.is_some() || s.staged.is_some() || s.conflicted)
        .map(|s| s.path.clone())
        .collect()
}

/// Takes out of the unstaged changes the submodules `ignore = all` hides (`hidden`), as `git
/// status` does: the status is read with `--ignore-submodules=dirty`, which overrides it, so
/// one at another commit would show. A new commit staged for one still shows, as in git.
fn hide_ignored_submodules(working: &mut WorkingState, hidden: &[String]) {
    if !hidden.is_empty() {
        let hidden = path_set(hidden);
        ROWS_LOOKED_AT.with(|rows| rows.set(rows.get() + working.unstaged.len()));
        working
            .unstaged
            .retain(|file| !hidden.contains(file.path.as_str()));
    }
    working.hidden_submodules = hidden.to_vec();
}

/// Lists among the unstaged changes each submodule with uncommitted work inside it
/// (`dirt`: by path, whether [`read_submodules`] found changed or untracked files there, as
/// `submodule.<name>.ignore` and *Show submodule status* let it look), as `git status` does
/// (` M <path>`, "modified content" / "untracked content"): the status is read with
/// `--ignore-submodules=dirty`, which leaves out a submodule at its recorded commit. One already
/// listed (at another commit) or in conflict stays as it is. Their paths go to
/// [`WorkingState::work_inside_submodules`]. In memory: no git, no file read.
fn list_work_inside_submodules<'a>(
    working: &mut WorkingState,
    dirt: impl Iterator<Item = (&'a str, bool)>,
) {
    let mut dirty: Vec<&str> = dirt
        .filter(|(_, dirty)| *dirty)
        .map(|(path, _)| path)
        .collect();
    if dirty.is_empty() {
        return;
    }
    // One pass over the list for all the submodules. Listed already (at another commit, in
    // conflict), or no longer a submodule here (`git rm --cached`: a staged deletion and an
    // untracked folder, as git lists it).
    let wanted: HashSet<&str> = dirty.iter().copied().collect();
    let listed: HashSet<&str> = looking_at(working.unstaged.iter().chain(&working.conflicts))
        .map(|file| file.path.strip_suffix('/').unwrap_or(&file.path))
        .chain(
            looking_at(working.staged.iter())
                .filter(|file| file.status == "D")
                .map(|file| file.path.as_str()),
        )
        .filter(|path| wanted.contains(path))
        .collect();
    dirty.retain(|path| !listed.contains(path));
    // In order: `WorkingState::is_work_inside_submodule` looks it up so.
    dirty.sort_unstable();
    dirty.dedup();
    for path in dirty {
        working.unstaged.push(FileChange {
            status: "M".to_string(),
            path: path.to_string(),
            old_path: None,
        });
        working.work_inside_submodules.push(path.to_string());
    }
}

/// Finds the untracked folders of the list that are Git repositories of their own
/// ([`WorkingState::nested_repositories`]). The untracked files are listed one by one
/// (`--untracked-files=all`), so git lists a folder (`?? nested/`) only when it found a
/// repository there and did not look inside; a probe of its `.git` (a folder, or the file of a
/// worktree or of a submodule taken out of the index) says so for certain. One probe per such
/// folder, on the refresh's thread, only when the status changed; for each one found, a few
/// more say whether it has a commit yet ([`crate::git::gitdir::has_no_commit_yet`]). And a probe
/// per type-changed row ([`WorkingState::nested_where_files_were`]).
fn mark_nested_repositories(root: &Path, working: &mut WorkingState) {
    // With whether each `.git` is a folder (not a link to one), which the commit check reuses.
    let nested: Vec<(String, bool)> = working
        .unstaged
        .iter()
        .filter(|file| file.status == "?" && file.path.ends_with('/'))
        .filter_map(|file| {
            let meta = std::fs::symlink_metadata(root.join(&file.path).join(".git")).ok()?;
            Some((file.path.clone(), meta.is_dir()))
        })
        .collect();
    working.nested_without_commit = nested
        .iter()
        .filter(|(path, is_dir)| {
            crate::git::gitdir::has_no_commit_yet_with(&root.join(path), is_dir.then_some(true))
        })
        .map(|(path, _)| path.clone())
        .collect();
    working.nested_repositories = nested.into_iter().map(|(path, _)| path).collect();
    // A clone where a committed file was: git lists ` T f` (its HEAD names a commit) and `git
    // add f` records that commit, as for a nested repository (the targeted review of 0.33, I2).
    working.nested_where_files_were = working
        .unstaged
        .iter()
        .filter(|file| file.status == "T")
        // A real folder: a link to a checkout put there is recorded as a link (`120000`), not
        // as a commit, and the probe below would follow it.
        .filter(|file| {
            std::fs::symlink_metadata(root.join(&file.path)).is_ok_and(|m| m.file_type().is_dir())
        })
        .filter(|file| std::fs::symlink_metadata(root.join(&file.path).join(".git")).is_ok())
        .map(|file| file.path.clone())
        .collect();
}

/// Fingerprints `.gitmodules`, each submodule's own history and its status entries in the
/// parent, so a commit or checkout inside a submodule is noticed without running git there; and
/// the status entries of the paths `.gitmodules` declares with no gitlink (`unlisted`), so a
/// gitlink staged there again is noticed too, with no probe of the disk.
fn submodule_digest(
    root: &Path,
    paths: &[String],
    unlisted: &[String],
    working: &WorkingState,
    hidden: &[String],
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::fs::metadata(root.join(".gitmodules"))
        .ok()
        .map(|meta| (meta.len(), meta.modified().ok()))
        .hash(&mut hasher);
    // The rows of each path, from one pass over the list: staged, unstaged, in conflict.
    let mut rows: HashMap<&str, Vec<(bool, &str)>> = paths
        .iter()
        .chain(unlisted)
        .map(|path| (path.as_str(), Vec::new()))
        .collect();
    if !rows.is_empty() {
        let staged = looking_at(working.staged.iter()).map(|file| (false, file));
        let unstaged = looking_at(working.unstaged.iter()).map(|file| (true, file));
        let conflicts = looking_at(working.conflicts.iter()).map(|file| (false, file));
        for (unstaged, file) in staged.chain(unstaged).chain(conflicts) {
            if let Some(rows) = rows.get_mut(file.path.as_str()) {
                rows.push((unstaged, &file.status));
            }
        }
    }
    let hidden = path_set(hidden);
    // A cherry-pick stopping on a conflict leaves HEAD where it was: only its marker shows.
    let histories = crate::worker_pool::map(paths, |path| {
        crate::git::gitdir::history_and_operation(&root.join(path))
    });
    for (path, history) in paths.iter().zip(histories) {
        path.hash(&mut hasher);
        history.hash(&mut hasher);
        // The unstaged row added for the work inside it is not git's: left out, as a tick
        // hashes the status before adding it.
        // Nor the change `ignore = all` hides, gone from the list a full refresh hashes.
        let added = working.is_work_inside_submodule(path) || hidden.contains(path.as_str());
        for (unstaged, status) in &rows[path.as_str()] {
            if !(*unstaged && added) {
                status.hash(&mut hasher);
            }
        }
    }
    for path in unlisted {
        path.hash(&mut hasher);
        for (_, status) in &rows[path.as_str()] {
            status.hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// What of each checked-out submodule's working tree a refresh reads: nothing with the
/// setting off, else what `submodule.<name>.ignore` lets `git status` look at.
fn submodule_looks(
    submodules: &[Submodule],
    config: &CtrlGitConfig,
) -> Vec<(String, SubmoduleLook)> {
    if !config.submodules_show_status_badges {
        return Vec::new();
    }
    submodules
        .iter()
        .filter(|s| s.initialized)
        .map(|s| {
            let look = SubmoduleLook::from_ignore(s.ignore.as_deref());
            // Read without its untracked files (the parent hides them): looked at so again.
            let look = if s.changes.is_some() && s.untracked.is_none() {
                look.min(SubmoduleLook::Tracked)
            } else {
                look
            };
            (s.path.clone(), look)
        })
        .filter(|(_, look)| *look != SubmoduleLook::Nothing)
        .collect()
}

/// The `(changes, untracked)` found in each submodule, by path: what a tick compares.
fn dirt_of(submodules: &[Submodule]) -> Vec<(String, Option<(i32, Option<i32>)>)> {
    submodules
        .iter()
        .map(|s| {
            (
                s.path.clone(),
                s.changes.map(|changes| (changes, s.untracked)),
            )
        })
        .collect()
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
    crate::git::inproc::config_checked_once(|| {
        let fingerprint = crate::git::gitdir::history_fingerprint(Path::new(root));
        let shown = Shown::default();
        assemble_repo_state_with_status(root, limit, filter, scope, config, fingerprint, &shown)
    })
    .map(|(state, _, _)| state)
}

/// Builds the full state and returns the `git status` output it used. `fingerprint` is the
/// history's, taken before anything was read; the state's [`HistoryCursor`] keeps it. What `shown`
/// has of the history is not read again ([`refresh_what_is_shown`]).
fn assemble_repo_state_with_status(
    root: &str,
    limit: usize,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    config: &CtrlGitConfig,
    fingerprint: Option<u64>,
    shown: &Shown,
) -> AppResult<(RepoState, String, Vec<String>)> {
    let repo_path = Path::new(root);
    if !repo_path.exists() {
        return Err(AppError::General(format!("Path does not exist: {}", root)));
    }

    let name = repo_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo")
        .to_string();

    crate::git::inproc::follow_the_replaced(root);
    // The threads' reads share one look at the configuration.
    let checks = crate::git::inproc::config_checks(root);
    let (
        head,
        branch,
        refs,
        stashes,
        worktrees,
        remotes,
        changes,
        settings,
        op,
        bisect,
        parent_repo,
    ) = std::thread::scope(|s| {
        let t_head = checks.spawn(s, || crate::git::head::commit_shown(root));
        let t_branch = checks.spawn(s, || {
            read_or_git(
                root,
                inproc_state::head_branch,
                &["symbolic-ref", "--quiet", "HEAD"],
            )
            .ok()
            .map(|s| s.trim().replace("refs/heads/", ""))
            // git gives no name for a branch whose file is damaged: `HEAD` still says it.
            .or_else(|| crate::git::gitdir::read_head_branch(repo_path))
            .filter(|s| !s.is_empty())
        });
        let t_refs = checks.spawn(s, || {
            let read = unread::refs(root)?;
            // Read only when the branch checked out is behind its upstream.
            let rewritten = crate::ops::rewritten_here(root, &read.refs.branches);
            Ok((read, rewritten))
        });
        let t_stashes = checks.spawn(s, || unread::stashes(root));
        let t_worktrees = checks.spawn(s, || read_worktrees(root).map_err(unread::why_of));
        let t_remotes = checks.spawn(s, || unread::remotes(root));
        let t_status = checks.spawn(s, || unread::changes(root));
        let t_identity = checks.spawn(s, || {
            let identity_out = unread::settings(root)?;
            let mut identity = parse_identity(&identity_out);
            // Read only when configured: most repositories pay nothing.
            identity.commit_template = crate::commit_message::read_template(
                root,
                &identity.commit_template_path,
                &identity.comment_string,
            );
            // One look at the hooks folder, where `core.hooksPath` just read says it is.
            let hooks = crate::hooks::active_hooks_with(root, &identity.hooks_path);
            Ok((identity, hooks, Mailmap::of(root, &identity_out)))
        });
        let t_op = checks.spawn(s, || crate::git::gitdir::operation_or_unread(repo_path));
        let t_bisect = checks.spawn(s, || detect_bisect(root));
        let t_parent = checks.spawn(s, || {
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
        )
    });

    // A part that can't be read is named with its reason, and what it would hold is empty here: the
    // window puts back what it showed ([`RepoState::keep_what_was_read`]).
    let mut unread: Vec<UnreadPart> = Vec::new();
    let head = or_unread(head, RepoPart::Commit, &mut unread);
    let branch = branch.filter(|_| unread.is_empty() || !crate::git::head::head_file_damaged(root));
    let (refs, rewritten_here) = match refs {
        Ok((read, rewritten)) => (read, rewritten),
        Err(why) => {
            let none = or_unread(Err(why), RepoPart::Branches, &mut unread);
            (none, None)
        }
    };
    let (parsed_refs, left_out) = (refs.refs, refs.left_out);
    let stashes = or_unread(stashes, RepoPart::Stashes, &mut unread);
    let mut worktrees = or_unread(worktrees, RepoPart::Worktrees, &mut unread);
    // git lists this one with no branch then, as detached.
    if unread.iter().any(|part| part.part == RepoPart::Commit) {
        for here in worktrees.iter_mut().filter(|worktree| worktree.current) {
            here.branch = branch.clone();
            // Zeros: shown by its folder, without a branch.
            here.hash.clear();
        }
    }
    let (remotes, remote_details) = or_unread(remotes, RepoPart::Remotes, &mut unread);
    // With the branch checked out unreadable git answers all the same, with every file staged.
    let of_the_commit = |unread: &[UnreadPart]| {
        let commit = unread.iter().find(|part| part.part == RepoPart::Commit);
        commit.map(|part| part.why.clone())
    };
    let changes = match of_the_commit(&unread) {
        Some(why) => Err(why),
        None => changes,
    };
    let (status_out, working) = or_unread(changes, RepoPart::Changes, &mut unread);
    let (identity, hooks, mailmap) = or_unread(settings, RepoPart::Settings, &mut unread);
    let op = or_unread(op, RepoPart::Operation, &mut unread);
    // Kept in references.
    let bisect = or_unread(bisect, RepoPart::Branches, &mut unread);
    let checked_out = branch.as_ref().map(|branch| format!("refs/heads/{branch}"));
    // The one checked out is said already, with the commit.
    let left_out: Vec<LeftOut> = left_out
        .into_iter()
        .filter(|lost| head.is_some() || checked_out.as_ref() != Some(&lost.name))
        .collect();
    if let Some(first) = left_out.first() {
        unread.push(UnreadPart {
            part: RepoPart::Branches,
            why: first.why.clone(),
            only: left_out.iter().map(|lost| lost.name.clone()).collect(),
            kept: false,
        });
    }
    let refs_unread = unread
        .iter()
        .find(|part| part.part == RepoPart::Branches && part.only.is_empty())
        .map(|part| part.why.clone());

    // The branch shown alone (the first of its scope, its remote branch after it) left out: without
    // it the history of `HEAD` would stand for its own.
    let alone_unread = match scope {
        Some(Scope::Refs { refs }) => refs.first(),
        _ => None,
    };
    let alone_unread = alone_unread
        .and_then(|name| left_out.iter().find(|lost| lost.name == *name))
        .map(|lost| lost.why.clone());

    let internal_stash_hashes = internal_stash_commit_hashes(&stashes);
    let chosen_scope = scope;
    let current_scope = scope_on_current_refs(scope, &parsed_refs);
    let scope = current_scope.as_ref();
    let first_parent = config.graph_first_parent.contains(root);
    let cuts = crate::git::gitdir::cuts_of(root);
    // What the rows depend on, when each part of it could be read.
    let of_the_history = |part| {
        use RepoPart::{Branches, Commit, History, Stashes};
        matches!(part, Branches | Commit | History | Stashes)
    };
    let key_of = |asked: &AskedOfGit| {
        let read = !unread.iter().any(|unread| of_the_history(unread.part));
        let fingerprint = fingerprint.filter(|_| read && crate::git::inproc::enabled())?;
        let mut internal: Vec<String> = internal_stash_hashes.iter().cloned().collect();
        internal.sort_unstable();
        Some(HistoryKey {
            root: root.to_string(),
            fingerprint,
            tips: tips_read(&parsed_refs, head.as_deref(), &stashes),
            cuts,
            git_args: asked.args.clone(),
            git_stdin: asked.stdin.clone(),
            internal,
            lookahead: LOOKAHEAD.load(std::sync::atomic::Ordering::Relaxed),
        })
    };
    let (rows, has_more, history) =
        // The commits a question finds are looked for apart ([`crate::history_search`]): a refresh
        // brings what they are looked for in, and never waits for them.
        if matches!(filter, Some(Filter::Message { .. })) {
            (Rows::default(), false, None)
        } else {
            let ask = |scope: Option<&Scope>| -> AskedOfGit {
                let scope = scope.cloned().map(|scope| by_commit(scope, &parsed_refs));
                let scope = scope.as_ref();
                let mut log_args: Vec<String> = Vec::new();
                if first_parent {
                    log_args.push("--first-parent".to_string());
                }
                let mut path_arg: Option<String> = None;
                if let Some(f) = filter {
                    match f {
                        Filter::Path { path, .. } => {
                            log_args.push("--parents".to_string());
                            path_arg = clean_path(path);
                        }
                        Filter::Ref { r#ref, .. } => {
                            log_args.push(r#ref.clone());
                        }
                        Filter::Message { .. } => unreachable!(),
                        Filter::Author { query } => {
                            // Text, not a regular expression: `[bot]` matches "[bot]" only.
                            log_args.push("--fixed-strings".to_string());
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

                let mut stdin_tips: Vec<String> = Vec::new();
                if !matches!(filter, Some(Filter::Ref { .. })) {
                    let (args, tips) = tips_git_reads(
                        view_tips(scope, &parsed_refs.tags, &stashes),
                        &parsed_refs,
                        !left_out.is_empty(),
                        of_the_commit(&unread).is_some(),
                    );
                    log_args.extend(args);
                    stdin_tips = tips;
                }

                if !stdin_tips.is_empty() {
                    log_args.push("--stdin".to_string());
                }
                if let Some(p) = path_arg {
                    log_args.push("--".to_string());
                    log_args.push(p);
                }
                AskedOfGit {
                    args: log_args,
                    stdin: stdin_tips.join("\n"),
                    scope: scope.cloned(),
                }
            };
            // Before the walk, whose own refs are read after: moved meanwhile, the next refresh sees
            // another fingerprint.
            let asked = ask(scope);
            let key = key_of(&asked);
            let still = key.as_ref().is_some_and(|key| {
                shown.rows.read().is_some_and(|read| read.key == *key)
                    && (!shown.has_more || shown.rows.len() >= limit)
                    // The commit the graph is shown from is in no reference: git may have thrown it
                    // away, and moved none.
                    && match scope {
                        Some(Scope::From { commit }) => {
                            inproc_state::has_commit(root, commit).unwrap_or(false)
                        }
                        _ => true,
                    }
            });
            let names = shown.rows.read().map(|read| read.names.clone());
            let names = names.unwrap_or_default();
            // Looked up only by a walk in process.
            let known = std::cell::LazyCell::new(|| Arc::new(shown.known(limit)));
            let start = |asked: AskedOfGit| -> HistoryWalk {
                let source = match graph_walk_inproc(
                    root,
                    filter,
                    asked.scope.as_ref(),
                    &stashes,
                    &parsed_refs.tags,
                    first_parent,
                ) {
                    Some(walk) => WalkSource::InProcess(walk),
                    None => WalkSource::Git {
                        shown_hashes: HashSet::new(),
                    },
                };
                let known = match &source {
                    WalkSource::InProcess(_) => Arc::clone(&known),
                    WalkSource::Git { .. } => Arc::default(),
                };
                HistoryWalk {
                    fingerprint,
                    source,
                    git_args: asked.args,
                    git_stdin: asked.stdin,
                    walked: 0,
                    exhausted: false,
                    pending: VecDeque::new(),
                    shown: 0,
                    failed: None,
                    git_stopped: None,
                    internal: internal_stash_hashes.clone(),
                    solo_stashes: Vec::new(),
                    names: names.clone(),
                    known,
                }
            };
            if still {
                (shown.rows.clone(), shown.has_more, shown.history.clone())
            } else {
            let mut walk = start(asked);
            let mut parsed = walk.first_page(root, limit);
            // Solo mode walks only the soloed refs; a stash made on a commit of that history is
            // part of it too, so the walk is repeated with it as one more tip. With a clock behind
            // it can bring up a commit that was further down, with a stash of its own: again,
            // until none is left out.
            if let Some(Scope::Refs { refs }) = scope
                && !matches!(filter, Some(Filter::Ref { .. }))
            {
                let mut based: HashSet<String> = HashSet::new();
                loop {
                    let known = based.len();
                    based.extend(walk.stashes_based_on(&stashes, &parsed));
                    if based.len() == known {
                        break;
                    }
                    let with = stashes.iter().map(|stash| &stash.hash);
                    let with = with.filter(|hash| based.contains(*hash));
                    let refs = refs.iter().chain(with).cloned().collect();
                    walk = HistoryWalk {
                        // Read again meanwhile, where the history moved.
                        fingerprint: walk.fingerprint,
                        ..start(ask(Some(&Scope::Refs { refs })))
                    };
                    parsed = walk.first_page(root, limit);
                }
                walk.solo_stashes = stashes
                    .iter()
                    .filter(|s| !based.contains(&s.hash))
                    .cloned()
                    .collect();
            }
            // Which branches it starts from is not known, when some are hidden or one is alone.
            let by_the_branches = matches!(scope, Some(Scope::Muted { .. } | Scope::Refs { .. }));
            let failed = walk.failed.take();
            // A commit that is missing, as after a disk error: what the walk gave is the history
            // but for what comes before it.
            let cut_short = walk.cut_short().filter(|_| failed.is_none());
            let failed = refs_unread
                .filter(|_| by_the_branches)
                .or(alone_unread)
                .or(failed);
            // Nothing to walk before the first commit, whatever git says of it.
            let nothing_yet = head.is_none()
                && unread.is_empty()
                && stashes.is_empty()
                && parsed_refs.branches.is_empty()
                && parsed_refs.remote_branches.is_empty()
                && parsed_refs.tags.is_empty();
            if let Some(why) = failed.filter(|_| !nothing_yet) {
                // For the branch checked out, when that is what git stopped at.
                let why = of_the_commit(&unread).unwrap_or(why);
                or_unread::<()>(Err(why), RepoPart::History, &mut unread);
                (Rows::default(), false, None)
            } else {
                walk.known = Arc::default();
                // One short of a missing commit is read again: it may be back (a `git fetch`), and moves
                // no reference. So is what git read, which depends on settings the key does not have.
                let whole = cut_short.is_none() && matches!(walk.source, WalkSource::InProcess(_));
                if let Some((why, missing)) = cut_short {
                    unread.push(UnreadPart::cut_short(why, missing));
                }
                let read = key.filter(|_| whole).map(|key| HistoryRead {
                    key,
                    names: walk.names.clone(),
                });
                let rows = Rows::of_a_read(children_before_parents(parsed), read);
                let more = walk.has_more();
                (rows, more, more.then(|| HistoryCursor(Arc::new(walk))))
            }
            }
        };
    // Without the branch checked out it is not the history, though git gave the others'. With a
    // search on, none was read.
    let searching = matches!(filter, Some(Filter::Message { .. }));
    if let Some(why) = of_the_commit(&unread).filter(|_| !searching) {
        or_unread::<()>(Err(why), RepoPart::History, &mut unread);
    }

    let conflict_files = conflict_files_from(&working);
    let submodules = crate::git::parse::read_submodules_and_unlisted(
        root,
        &working,
        config.submodules_show_status_badges,
        None,
    );
    let (submodules, unlisted_submodules) = or_unread(
        submodules.map_err(unread::why_of),
        RepoPart::Submodules,
        &mut unread,
    );
    let mut working = working;
    hide_ignored_submodules(&mut working, &hidden_submodules(&submodules));
    list_work_inside_submodules(
        &mut working,
        submodules.iter().map(|s| (s.path.as_str(), s.is_dirty())),
    );
    mark_nested_repositories(Path::new(root), &mut working);

    let changes_count = change_count(&working);
    let operation_detail = crate::ops::operation_detail_with(root, op.as_deref(), &working);
    let stash_applied = stash_applied_of(root, op.as_deref(), &conflict_files);

    unread.sort_by_key(|unread| unread.part);
    let remote_tags = crate::remote_tags::remote_tags_seen(root, &parsed_refs.tags);
    let state = RepoState {
        root: root.to_string(),
        name,
        head,
        branch,
        branches: parsed_refs.branches,
        remote_branches: parsed_refs.remote_branches,
        remote_only_tags: remote_tags.remote_only,
        tags_on_remotes: remote_tags.on_remotes,
        remote_tag_lists_read: remote_tags.read,
        tags: parsed_refs.tags,
        refs_on_no_commit: parsed_refs.on_no_commit,
        refs_ignore_case: crate::ops::refs_ignore_case(root),
        stashes,
        worktrees,
        unread,
        submodules,
        remotes,
        remote_details,
        rows,
        has_more,
        history,
        changes: changes_count,
        working,
        conflict_files,
        operation_detail,
        changes_set_aside: crate::ops::left_by_a_merge(root),
        operation: op,
        bisect,
        identity,
        filter: filter.cloned(),
        search: None,
        mailmap,
        unlisted_tips: parsed_refs.unlisted,
        cuts,
        scope: chosen_scope.cloned(),
        first_parent,
        favorites: Vec::new(),
        default_pull: config.pull_mode.clone(),
        repos: Vec::new(),
        agents_window: false,
        worktrees_root: Some(config.worktrees_folder.clone()),
        open_branches: config.branches_open_in.clone(),
        home: None,
        parent_repo,
        rewritten_here,
        stash_applied,
        hooks,
    };
    Ok((state, status_out, unlisted_submodules))
}

/// The stash CtrlGit applied that git left in conflict (`ops::stash_applied_with`): read only
/// with files in conflict and no operation in progress.
fn stash_applied_of(
    root: &str,
    operation: Option<&str>,
    conflicts: &[ConflictFile],
) -> Option<crate::ops::StashApplied> {
    if operation.is_some() || conflicts.is_empty() {
        return None;
    }
    let paths: Vec<String> = conflicts.iter().map(|file| file.path.clone()).collect();
    crate::ops::stash_applied_with(root, &paths)
}

/// The authors' names and emails of a history, each kept once and shared by its rows (the Linux
/// kernel: 1.5 million rows, about 30 000 authors). The walk's clones share it: a page clones the
/// walk, and the names of the pages before are the ones the next page meets again.
#[derive(Clone, Default)]
pub(crate) struct Names(Arc<std::sync::Mutex<HashSet<Arc<str>>>>);

impl std::fmt::Debug for Names {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Names")
    }
}

impl Names {
    /// The graph rows of `commits`, which git gave, in their order.
    fn rows(&self, commits: Vec<Commit>) -> Vec<Arc<Row>> {
        let by_git = |commit| Given::Read(commit, WalkedAt::default());
        self.rows_given(commits.into_iter().map(by_git))
    }

    /// The graph rows of `commits`, in their order.
    fn rows_given(&self, commits: impl Iterator<Item = Given>) -> Vec<Arc<Row>> {
        let mut names = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut name = |text: String| -> Arc<str> {
            if let Some(kept) = names.get(text.as_str()) {
                return kept.clone();
            }
            let kept: Arc<str> = text.into();
            names.insert(kept.clone());
            kept
        };
        commits
            .map(|commit| match commit {
                Given::Known(row) => row,
                Given::Read(commit, walked_at) => Arc::new(Row {
                    hash: commit.hash,
                    parents: commit.parents,
                    author: name(commit.author),
                    email: name(commit.email),
                    date: commit.date,
                    subject: commit.subject,
                    description: commit.description,
                    walked_at,
                }),
            })
            .collect()
    }

    /// The graph row of one commit.
    pub(crate) fn row(&self, commit: Commit) -> Arc<Row> {
        let mut rows = self.rows(vec![commit]);
        rows.swap_remove(0)
    }
}

/// Where the graph's history stopped, kept with the rows it was read with
/// ([`RepoState::history`]): [`load_more_history`] reads the commits that follow without
/// walking, reading or laying out the ones already shown again.
#[derive(Clone)]
pub struct HistoryCursor(Arc<HistoryWalk>);

impl HistoryCursor {
    /// The commits read past the rows it was taken with.
    pub(crate) fn past_the_rows(&self) -> impl Iterator<Item = &Arc<Row>> {
        self.0.pending.iter()
    }
}

impl std::fmt::Debug for HistoryCursor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let source = match &self.0.source {
            WalkSource::InProcess(_) => "in process",
            WalkSource::Git { .. } => "git",
        };
        f.debug_struct("HistoryCursor")
            .field("walked", &self.0.walked)
            .field("source", &source)
            .finish_non_exhaustive()
    }
}

/// What [`load_more_history`] found.
#[derive(Debug)]
pub enum HistoryPage {
    /// The rows that follow the ones the cursor was taken with, to append to them: the same
    /// rows, in the same order, as reading the whole history again with a larger limit.
    More {
        rows: Vec<Arc<Row>>,
        has_more: bool,
        /// Where these rows end; `None` at the end of the history.
        cursor: Option<HistoryCursor>,
        /// The history does not go on past a commit that is missing.
        cut_short: Option<UnreadPart>,
    },
    /// The history moved since the cursor was taken, or appending would not give what a full
    /// read gives (a commit dated before a parent already shown, a stash based on a commit of
    /// the page in solo mode, an in-process read that git must take over): read the state
    /// again with the larger limit.
    Reload,
}

/// The `count` rows that follow the ones `cursor` was taken with.
pub fn load_more_history(root: &str, cursor: HistoryCursor, count: usize) -> HistoryPage {
    crate::git::inproc::config_checked_once(|| {
        let fingerprint = crate::git::gitdir::history_fingerprint(Path::new(root));
        let mut walk = Arc::unwrap_or_clone(cursor.0);
        if fingerprint.is_none() || fingerprint != walk.fingerprint {
            return HistoryPage::Reload;
        }
        let Ok(page) = walk.advance(root, count) else {
            return HistoryPage::Reload;
        };
        if walk.misplaced(&page) || !walk.stashes_based_on(&walk.solo_stashes, &page).is_empty() {
            return HistoryPage::Reload;
        }
        if let WalkSource::Git { shown_hashes } = &mut walk.source {
            shown_hashes.extend(page.iter().map(|c| c.hash.clone()));
        }
        let has_more = walk.has_more();
        let cut_short = (walk.cut_short()).map(|(why, commit)| UnreadPart::cut_short(why, commit));
        HistoryPage::More {
            cut_short,
            rows: children_before_parents(page),
            has_more,
            cursor: has_more.then(|| HistoryCursor(Arc::new(walk))),
        }
    })
}

/// Why [`HistoryWalk::advance`] gives nothing: a reference moved while git read the history in more
/// than one command.
const HISTORY_MOVED: &str = "the history moved while it was read";

/// The most commits the walk reads past the page it gives, to see whether one of them has a parent
/// in the page ([`HistoryWalk::page_len`]). The kernel's history has 396 such pairs in 800 000
/// commits: 373 within 500 commits of each other, 392 within 10 000, the other 4 further. One this
/// misses costs a full read of the history, which grows with it (16 s at 600 000 rows).
const MAX_LOOKAHEAD: usize = 10_000;
/// The least: reading ahead on the first read of a repository costs about 12 µs a commit, 100 to
/// 200 ms for [`MAX_LOOKAHEAD`] on the kernel, and a full read of the few rows loaded then is cheap.
const MIN_LOOKAHEAD: usize = 2_000;

/// No override: [`lookahead`] decides.
const LOOKAHEAD_BY_ROWS: usize = usize::MAX;

static LOOKAHEAD: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(LOOKAHEAD_BY_ROWS);

/// Fixes the commits read ahead; the tests of paging set a small number to have pages to ask for
/// on small histories, and `0` to have a child further from its parent than the lookahead.
#[doc(hidden)]
pub fn set_history_lookahead(commits: usize) {
    LOOKAHEAD.store(commits, std::sync::atomic::Ordering::Relaxed);
}

/// Commits to read past the `target` ones a page reaches: as many as there are rows already, between
/// [`MIN_LOOKAHEAD`] and [`MAX_LOOKAHEAD`]. A child it misses costs a full read of the rows loaded,
/// so the more there are, the further it is worth looking. A function of the rows alone: a full read
/// of as many rows looks as far as the page that reached them did.
fn lookahead(target: usize) -> usize {
    match LOOKAHEAD.load(std::sync::atomic::Ordering::Relaxed) {
        LOOKAHEAD_BY_ROWS => target.clamp(MIN_LOOKAHEAD, MAX_LOOKAHEAD),
        fixed => fixed,
    }
}

thread_local! {
    static COMMITS_WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static COMMITS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many commits the graph's history walks read on this thread so far, for tests that check
/// a refresh did not walk the history again.
#[doc(hidden)]
pub fn history_commits_walked_on_this_thread() -> usize {
    COMMITS_WALKED.with(std::cell::Cell::get)
}

/// Of those, how many were read from their objects or by git, the others being at hand.
#[doc(hidden)]
pub fn history_commits_read_on_this_thread() -> usize {
    COMMITS_READ.with(std::cell::Cell::get)
}

/// The graph's walk of the history: what was given, what waits to be shown, and how to go on.
#[derive(Clone)]
struct HistoryWalk {
    /// The history fingerprint the walk started at; another history is not continued.
    fingerprint: Option<u64>,
    source: WalkSource,
    /// The `git log` arguments after the count and the format: revisions, filter and path.
    git_args: Vec<String>,
    /// The revisions `git_args` reads with `--stdin`, one per line.
    git_stdin: String,
    /// Commits the walk gave, shown or not: where git's `--skip` resumes.
    walked: usize,
    /// The walk gave fewer commits than asked: there are no more.
    exhausted: bool,
    /// Commits walked but not shown yet, in walk order.
    pending: VecDeque<Arc<Row>>,
    /// Commits shown, the stash snapshots left out.
    shown: usize,
    /// Why the first page could not be read, in process and then with git.
    failed: Option<String>,
    /// Why git stopped before the end of the history.
    git_stopped: Option<String>,
    /// Stash snapshot commits (index, untracked files), walked but never shown.
    internal: HashSet<String>,
    /// Solo mode: the stashes not among the tips; one based on a commit walked later would
    /// have been a tip of a full read.
    solo_stashes: Vec<Stash>,
    /// The names of the rows given, each kept once.
    names: Names,
    /// The commits at hand as the first page is read; none after.
    known: Arc<Known>,
}

#[derive(Clone)]
enum WalkSource {
    InProcess(LogWalk),
    /// `git log --skip` with the walk's `git_args`; `shown_hashes` are the rows' commits,
    /// which the in-process walk knows itself.
    Git {
        shown_hashes: HashSet<String>,
    },
}

impl HistoryWalk {
    /// [`Self::advance`] from the start, again where a reference moved while git read in more than
    /// one command.
    fn settled_page(&mut self, root: &str, limit: usize) -> Result<Vec<Arc<Row>>, String> {
        /// Where something keeps writing to the repository, the last read is shown as it comes: the
        /// next refresh sees that the history moved.
        const TRIES: usize = 3;
        let from_the_start = self.clone();
        let mut tries = 1;
        loop {
            match self.advance(root, limit) {
                Err(why) if why == HISTORY_MOVED && tries < TRIES => {}
                page => return page,
            }
            tries += 1;
            let now = crate::git::gitdir::history_fingerprint(Path::new(root));
            *self = HistoryWalk {
                // Without one nothing is compared, and no page is appended to these rows.
                fingerprint: now.filter(|_| tries < TRIES),
                ..from_the_start.clone()
            };
        }
    }

    /// The first `limit` commits shown: what one `git log --max-count=<limit + snapshots + 1>`
    /// gives, without the stash snapshots. An in-process walk that fails hands it to git.
    fn first_page(&mut self, root: &str, limit: usize) -> Vec<Arc<Row>> {
        let page = self.settled_page(root, limit);
        let page = match page {
            Ok(page) => page,
            Err(e) if matches!(self.source, WalkSource::Git { .. }) => {
                self.failed = Some(e);
                Vec::new()
            }
            Err(e) => {
                log::debug!("in-process log fell back to git: {e}");
                *self = HistoryWalk {
                    source: WalkSource::Git {
                        shown_hashes: HashSet::new(),
                    },
                    walked: 0,
                    exhausted: false,
                    pending: VecDeque::new(),
                    shown: 0,
                    ..self.clone()
                };
                self.settled_page(root, limit).unwrap_or_else(|e| {
                    self.failed = Some(e);
                    Vec::new()
                })
            }
        };
        if let WalkSource::Git { shown_hashes } = &mut self.source {
            shown_hashes.extend(page.iter().map(|c| c.hash.clone()));
        }
        page
    }

    /// The next `count` commits to show, and the few more a commit and its parent need to be in the
    /// same page ([`Self::page_len`]). The walk reaches [`lookahead`] commits past what a full read
    /// of all the rows shown so far would: `shown + snapshots + 1` commits, the last one telling
    /// whether there are more.
    fn advance(&mut self, root: &str, count: usize) -> Result<Vec<Arc<Row>>, String> {
        let shown_after = self.shown + count;
        let target = shown_after + self.internal.len() + 1;
        let mut reach = target + lookahead(target);
        let take = loop {
            if !self.exhausted && self.walked < reach {
                let want = reach - self.walked;
                let commits = match &mut self.source {
                    WalkSource::InProcess(walk) => {
                        let given = walk.next_given(root, want, &self.known)?;
                        let read = given.iter().filter(|one| matches!(one, Given::Read(..)));
                        let read = read.count();
                        COMMITS_READ.with(|n| n.set(n.get() + read));
                        self.names.rows_given(given.into_iter())
                    }
                    WalkSource::Git { .. } => {
                        let mut log_args = vec!["log".to_string(), "-z".to_string()];
                        if self.walked > 0 {
                            log_args.push(format!("--skip={}", self.walked));
                        }
                        log_args.push(format!("--max-count={}", want));
                        log_args.push("--encoding=UTF-8".to_string());
                        log_args.push(format!("--format={}", LOG_FORMAT));
                        log_args.extend(self.git_args.iter().cloned());
                        let mut out = Vec::new();
                        let ended = git_exec_stream_until(
                            root,
                            &log_args,
                            &[],
                            Some(self.git_stdin.as_bytes()),
                            &|| false,
                            &mut |written| out.extend_from_slice(written),
                        );
                        let commits = parse_log(&String::from_utf8_lossy(&out));
                        if let Err(error) = ended {
                            let why = unread::why_of(error);
                            // git stops at a commit that is missing, after those it wrote.
                            if commits.is_empty() && self.walked == 0 {
                                return Err(why);
                            }
                            self.git_stopped = Some(why);
                        }
                        // `--skip` counts from the references as they are now: after one moved, a
                        // commit would come twice, or not at all.
                        if self.walked > 0
                            && self.fingerprint.is_some()
                            && crate::git::gitdir::history_fingerprint(Path::new(root))
                                != self.fingerprint
                        {
                            return Err(HISTORY_MOVED.to_string());
                        }
                        COMMITS_READ.with(|n| n.set(n.get() + commits.len()));
                        self.names.rows(commits)
                    }
                };
                self.exhausted = commits.len() < want;
                self.walked += commits.len();
                // The last try of [`Self::settled_page`], that nothing compares: what a reference
                // that moved brings again is left out, and a read of nothing else ends it.
                let commits = match self.source {
                    WalkSource::Git { .. } if self.fingerprint.is_none() => {
                        let read: HashSet<&str> =
                            self.pending.iter().map(|c| c.hash.as_str()).collect();
                        let new = |c: &Arc<Row>| !read.contains(c.hash.as_str());
                        let new: Vec<Arc<Row>> = commits.into_iter().filter(new).collect();
                        self.exhausted |= new.is_empty();
                        new
                    }
                    _ => commits,
                };
                COMMITS_WALKED.with(|n| n.set(n.get() + commits.len()));
                self.pending.extend(commits);
            }
            let take = self.page_len(count);
            // A page that takes in everything read, or leaves only stash snapshots, leaves no
            // commit waiting to tell whether there are more (`has_more`): read further, and look
            // again, since a commit read now may have a parent in the page.
            let more_waiting = self
                .pending
                .iter()
                .skip(take)
                .any(|c| !self.internal.contains(&c.hash));
            if more_waiting || self.exhausted {
                break take;
            }
            reach = self.walked + lookahead(target).max(1);
        };
        let mut page = Vec::new();
        for commit in self.pending.drain(..take) {
            if !self.internal.contains(&commit.hash) {
                page.push(commit);
            }
        }
        self.shown += page.len();
        Ok(page)
    }

    /// How many of the commits waiting go in the page of `count` commits to show: `count` of them,
    /// and more while a commit of those that stay has a parent among those that go. Git's order is
    /// by date alone, so a commit dated before its parent (clock skew) comes after it; a full read
    /// puts the child first ([`children_before_parents`]), which a page appended to rows already
    /// shown cannot do for a parent in an earlier page. The page grows to hold both instead, and
    /// the full read of this many rows gives the same rows. A child further than [`MAX_LOOKAHEAD`]
    /// from its parent is not seen in time: the page is the one that asks for a full read
    /// ([`HistoryWalk::misplaced`]).
    fn page_len(&self, count: usize) -> usize {
        let mut shown = 0;
        let mut len = 0;
        for commit in &self.pending {
            if shown == count {
                break;
            }
            len += 1;
            if !self.internal.contains(&commit.hash) {
                shown += 1;
            }
        }
        if len == self.pending.len() {
            return len;
        }
        let index: HashMap<&str, usize> = self
            .pending
            .iter()
            .enumerate()
            .map(|(i, c)| (c.hash.as_str(), i))
            .collect();
        // (parent, child): the parent comes out first, the child later.
        let inverted: Vec<(usize, usize)> = self
            .pending
            .iter()
            .enumerate()
            .flat_map(|(child, c)| {
                let index = &index;
                c.parents
                    .iter()
                    .filter_map(move |p| index.get(p.as_str()).map(|&parent| (parent, child)))
            })
            .filter(|(parent, child)| parent < child)
            .collect();
        loop {
            let crossing = inverted
                .iter()
                .filter(|(parent, child)| *parent < len && len <= *child)
                .map(|(_, child)| *child)
                .max();
            match crossing {
                Some(child) => len = child + 1,
                None => return len,
            }
        }
    }

    /// Why the history does not go on past a commit that is missing, and which, when that is known.
    fn cut_short(&self) -> Option<(String, String)> {
        match &self.source {
            WalkSource::InProcess(walk) => Some((
                walk.missing_said()?,
                walk.first_missing().unwrap_or_default(),
            )),
            WalkSource::Git { .. } => Some((self.git_stopped.clone()?, String::new())),
        }
    }

    /// Whether a commit walked after the rows shown so far is still to be shown.
    fn has_more(&self) -> bool {
        self.pending
            .iter()
            .any(|c| !self.internal.contains(&c.hash))
    }

    /// Whether a commit of `page` has a parent among the rows shown before it: git's order
    /// put a commit dated before its parent after it, and the full read would have moved
    /// that parent below the commit ([`children_before_parents`]), which appending can't do.
    fn misplaced(&self, page: &[Arc<Row>]) -> bool {
        let in_page: HashSet<&str> = page.iter().map(|c| c.hash.as_str()).collect();
        let waiting: HashSet<&str> = self.pending.iter().map(|c| c.hash.as_str()).collect();
        let shown_before = |hash: &str| match &self.source {
            WalkSource::InProcess(walk) => {
                walk.gave(hash) && !self.internal.contains(hash) && !waiting.contains(hash)
            }
            WalkSource::Git { shown_hashes } => shown_hashes.contains(hash),
        };
        page.iter()
            .flat_map(|c| &c.parents)
            .any(|p| !in_page.contains(p.as_str()) && shown_before(p))
    }

    /// The stashes based on a commit of `page` or waiting to be shown.
    fn stashes_based_on(&self, stashes: &[Stash], page: &[Arc<Row>]) -> Vec<String> {
        // The commit waiting that tells whether there are more rows, not the ones read ahead: a
        // full read of these rows does not reach them.
        let walked: HashSet<&str> = page
            .iter()
            .chain(self.pending.front())
            .map(|c| c.hash.as_str())
            .collect();
        stashes
            .iter()
            .filter(|s| s.parent_hash.as_deref().is_some_and(|p| walked.contains(p)))
            .map(|s| s.hash.clone())
            .collect()
    }
}

/// `commits` reordered so every commit comes after all of its children in the list, otherwise
/// in the order given. `git log`'s default order is by committer date alone, so a commit dated
/// before its parent (clock skew) is listed after that parent; the graph would leave the
/// child's lane open to the bottom, waiting for a parent it already drew above.
fn children_before_parents(commits: Vec<Arc<Row>>) -> Vec<Arc<Row>> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let index: HashMap<&str, usize> = commits
        .iter()
        .enumerate()
        .map(|(i, c)| (c.hash.as_str(), i))
        .collect();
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
    let mut ready: BinaryHeap<Reverse<usize>> = (0..commits.len())
        .filter(|&i| children[i] == 0)
        .map(Reverse)
        .collect();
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
    let mut slots: Vec<Option<Arc<Row>>> = commits.into_iter().map(Some).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

/// What the graph asks of `git log`, or of the walk in process that gives the same.
struct AskedOfGit {
    args: Vec<String>,
    /// The revisions `args` reads with `--stdin`, one per line.
    stdin: String,
    /// The scope they are of, its branches by commit.
    scope: Option<Scope>,
}

/// The commits the references, `HEAD` and the stashes were read at, in a number.
fn tips_read(refs: &ParsedRefs, head: Option<&str>, stashes: &[Stash]) -> u64 {
    let mut tips = DefaultHasher::new();
    head.hash(&mut tips);
    for branch in &refs.branches {
        (&branch.name, &branch.hash).hash(&mut tips);
    }
    for named in [&refs.remote_branches, &refs.tags, &refs.unlisted] {
        named.len().hash(&mut tips);
        for named in named {
            (&named.name, &named.hash).hash(&mut tips);
        }
    }
    for stash in stashes {
        stash.hash.hash(&mut tips);
    }
    tips.finish()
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
/// `scope` on the refs just read rather than the ones it was chosen on: a muted scope walks
/// every branch that is not muted — one created, fetched or deleted since is walked or left
/// out, where `git log` would refuse a deleted one and the graph would come back empty — and a
/// solo scope leaves out a soloed branch that is gone (all gone: `HEAD`).
fn scope_on_current_refs(scope: Option<&Scope>, refs: &ParsedRefs) -> Option<Scope> {
    let exists = |r: &str| {
        if let Some(name) = r.strip_prefix("refs/heads/") {
            refs.branches.iter().any(|b| b.name == name)
        } else if let Some(name) = r.strip_prefix("refs/remotes/") {
            refs.remote_branches.iter().any(|b| b.name == name)
        } else {
            true
        }
    };
    match scope? {
        Scope::Refs { refs: tips } => {
            let mut tips: Vec<String> = tips.iter().filter(|r| exists(r)).cloned().collect();
            if tips.is_empty() {
                tips.push("HEAD".to_string());
            }
            Some(Scope::Refs { refs: tips })
        }
        Scope::Muted {
            muted_branches,
            muted_tags,
            muted_stashes,
            hide_tags,
            hide_stashes,
            ..
        } => {
            let shown = |name: &String| !muted_branches.contains(name);
            let local = refs.branches.iter().map(|b| &b.name).filter(|n| shown(n));
            let remote = refs
                .remote_branches
                .iter()
                .map(|b| &b.name)
                .filter(|n| shown(n));
            let visible_refs = local
                .map(|n| format!("refs/heads/{n}"))
                .chain(remote.map(|n| format!("refs/remotes/{n}")))
                .collect();
            Some(Scope::Muted {
                visible_refs,
                muted_branches: muted_branches.clone(),
                muted_tags: muted_tags.clone(),
                muted_stashes: muted_stashes.clone(),
                hide_tags: *hide_tags,
                hide_stashes: *hide_stashes,
            })
        }
        other => Some(other.clone()),
    }
}

/// `scope` ([`scope_on_current_refs`]) with the branches by the commit `refs` has them on: a name is
/// not looked for again. One deleted meanwhile, or whose file can't be opened just then, would be left
/// out of the graph with nothing said (`--ignore-missing`).
fn by_commit(scope: Scope, refs: &ParsedRefs) -> Scope {
    let local = refs
        .branches
        .iter()
        .map(|b| (format!("refs/heads/{}", b.name), &b.hash));
    let remote = refs
        .remote_branches
        .iter()
        .map(|b| (format!("refs/remotes/{}", b.name), &b.hash));
    let commits: HashMap<String, &String> = local.chain(remote).collect();
    let on = |names: Vec<String>| -> Vec<String> {
        let commit = |name: String| commits.get(&name).map_or(name, |commit| (*commit).clone());
        names.into_iter().map(commit).collect()
    };
    match scope {
        Scope::Refs { refs } => Scope::Refs { refs: on(refs) },
        Scope::Muted {
            visible_refs,
            muted_branches,
            muted_tags,
            muted_stashes,
            hide_tags,
            hide_stashes,
        } => Scope::Muted {
            visible_refs: on(visible_refs),
            muted_branches,
            muted_tags,
            muted_stashes,
            hide_tags,
            hide_stashes,
        },
        other => other,
    }
}

/// The graph's `git log` walked in process, for the filters and scopes it reproduces: the same
/// start points as the arguments built in [`assemble_repo_state`], following only first parents
/// with `first_parent` (`--first-parent`). `None` runs git.
fn graph_walk_inproc(
    root: &str,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
    stashes: &[Stash],
    tags: &[NamedRef],
    first_parent: bool,
) -> Option<LogWalk> {
    use crate::git::inproc_state::LogTip;
    if !crate::git::inproc::enabled() {
        return None;
    }
    let stashes = stashes.iter().map(|s| s.hash.as_str());
    let tips: Vec<LogTip<'_>> = match (filter, scope) {
        (Some(Filter::Ref { r#ref, .. }), _) => vec![LogTip::Required(r#ref)],
        (Some(_), _) => return None,
        (None, None) => [
            LogTip::Prefix("refs/heads/"),
            LogTip::Prefix("refs/remotes/"),
            LogTip::Prefix("refs/tags/"),
            LogTip::Rev("HEAD"),
        ]
        .into_iter()
        .chain(stashes.map(LogTip::Rev))
        .collect(),
        (None, Some(Scope::Current)) => std::iter::once(LogTip::Rev("HEAD"))
            .chain(stashes.map(LogTip::Rev))
            .collect(),
        (None, Some(Scope::Local)) => std::iter::once(LogTip::Prefix("refs/heads/"))
            .chain(stashes.map(LogTip::Rev))
            .collect(),
        // By commit ([`by_commit`]), with the stashes made on its commits.
        (None, Some(Scope::Refs { refs })) => refs.iter().map(|r| LogTip::Rev(r)).collect(),
        (None, Some(Scope::From { commit })) => vec![LogTip::Required(commit)],
        (
            None,
            Some(Scope::Muted {
                visible_refs,
                hide_tags,
                hide_stashes,
                muted_tags,
                muted_stashes,
                ..
            }),
        ) => {
            let mut tips: Vec<LogTip<'_>> = visible_refs
                .iter()
                .map(|r| LogTip::Rev(r.as_str()))
                .collect();
            if !*hide_tags && muted_tags.is_empty() {
                tips.push(LogTip::Prefix("refs/tags/"));
            } else if !*hide_tags || !muted_tags.is_empty() {
                let mut tags: Vec<&NamedRef> = tags
                    .iter()
                    .filter(|tag| tag_shown(*hide_tags, muted_tags, &tag.name))
                    .collect();
                tags.sort_by(|a, b| a.name.cmp(&b.name));
                tips.extend(tags.iter().map(|tag| LogTip::Rev(&tag.hash)));
            }
            tips.push(LogTip::Rev("HEAD"));
            for s in stashes {
                if *hide_stashes == muted_stashes.iter().any(|m| m == s) {
                    tips.push(LogTip::Rev(s));
                }
            }
            tips
        }
    };
    match LogWalk::start_with(root, &tips, first_parent) {
        Ok(walk) => Some(walk),
        Err(e) => {
            log::debug!("in-process log fell back to git: {e}");
            None
        }
    }
}

/// Where the graph's history starts from in a scope: what goes on `git log`'s command line, and
/// what goes on its standard input. Stashes, solo and hidden tips go there: a repository can have
/// more of them than a command line holds (32 767 characters on Windows). The search of the whole
/// history starts from them too, so that it finds what the graph shows.
fn view_tips(
    scope: Option<&Scope>,
    tags: &[NamedRef],
    stashes: &[Stash],
) -> (Vec<String>, Vec<String>) {
    let all_stashes = || stashes.iter().map(|s| s.hash.clone()).collect();
    // A branch with no commit yet (`git checkout --orphan`) is no error: the others are shown.
    let head = || vec!["--ignore-missing".to_string(), "HEAD".to_string()];
    match scope {
        Some(Scope::Current) => (head(), all_stashes()),
        Some(Scope::Local) => (vec!["--branches".to_string()], all_stashes()),
        Some(Scope::Refs { refs }) => (vec!["--ignore-missing".to_string()], refs.clone()),
        // Without `--ignore-missing`: gone, it is said rather than shown as an empty history.
        Some(Scope::From { commit }) => (Vec::new(), vec![commit.clone()]),
        Some(Scope::Muted {
            visible_refs,
            hide_tags,
            hide_stashes,
            muted_tags,
            muted_stashes,
            ..
        }) => {
            // In the order the walk in process starts from: what comes first of one second goes by it.
            let args = vec!["--ignore-missing".to_string()];
            let mut tips = visible_refs.clone();
            let mut tags: Vec<&NamedRef> = tags
                .iter()
                .filter(|tag| tag_shown(*hide_tags, muted_tags, &tag.name))
                .collect();
            tags.sort_by(|a, b| a.name.cmp(&b.name));
            // By commit: git looks for each name in turn, and one that is not UTF-8 is not found.
            tips.extend(tags.iter().map(|tag| tag.hash.clone()));
            tips.push("HEAD".to_string());
            tips.extend(
                stashes
                    .iter()
                    .filter(|s| {
                        let listed =
                            muted_stashes.contains(&s.r#ref) || muted_stashes.contains(&s.hash);
                        *hide_stashes == listed
                    })
                    .map(|s| s.hash.clone()),
            );
            (args, tips)
        }
        None => {
            let mut args = Vec::new();
            add_user_history_refs(&mut args, &[]);
            (args, all_stashes())
        }
    }
}

/// `tips` ([`view_tips`]), with `left_out` the branches and tags of `refs` one by one in place of
/// `--branches`, `--remotes` and `--tags`: a single one git can't read fails the whole `git log`
/// ("bad object"), and the graph of every other branch with it. Nor `HEAD`, when the branch checked
/// out is the one (`head_unread`).
fn tips_git_reads(
    (mut args, mut tips): (Vec<String>, Vec<String>),
    refs: &ParsedRefs,
    left_out: bool,
    head_unread: bool,
) -> (Vec<String>, Vec<String>) {
    if head_unread {
        args.retain(|arg| arg != "HEAD");
        tips.retain(|tip| tip != "HEAD");
    }
    if !left_out && !head_unread {
        return (args, tips);
    }
    let named = |refs: &[NamedRef]| refs.iter().map(|r| r.hash.clone()).collect::<Vec<_>>();
    let mut kept = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--branches" => tips.extend(refs.branches.iter().map(|b| b.hash.clone())),
            "--remotes" => tips.extend(named(&refs.remote_branches)),
            "--tags" => tips.extend(named(&refs.tags)),
            _ => kept.push(arg),
        }
    }
    (kept, tips)
}

/// The commits a graph shows, to look for one past the rows it has loaded or for what a question
/// finds among them all. Its path, scope and refs are those of the state it was made of.
#[derive(Debug, Clone)]
pub struct GraphView {
    refs: ParsedRefs,
    head: Option<String>,
    pub(crate) stashes: Vec<Stash>,
    pub(crate) scope: Option<Scope>,
    pub(crate) path: Option<String>,
    pub(crate) first_parent: bool,
    pub(crate) mailmap: Mailmap,
    /// [`RepoState::cuts`].
    pub(crate) cuts: u64,
    /// Why the branch shown alone can't be read: `HEAD`'s history would stand for its own.
    pub(crate) alone_unread: Option<String>,
}

/// Where a commit is in the graph ([`GraphView::commit_down`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitDown {
    /// After this many others.
    After(usize),
    /// Not among as many as were looked through.
    Farther,
    /// The graph does not show it.
    NotShown,
}

impl GraphView {
    pub fn of(state: &RepoState) -> Self {
        let alone = match &state.scope {
            Some(Scope::Refs { refs }) => refs.first(),
            _ => None,
        };
        let alone_unread = alone.and_then(|name| {
            let unread = state.unread.iter().find(|part| part.only.contains(name));
            unread.map(|part| part.why.clone())
        });
        Self {
            refs: ParsedRefs {
                branches: state.branches.clone(),
                remote_branches: state.remote_branches.clone(),
                tags: state.tags.clone(),
                unlisted: state.unlisted_tips.clone(),
                on_no_commit: state.refs_on_no_commit.clone(),
            },
            head: state.head.clone(),
            stashes: state.stashes.clone(),
            scope: state.scope.clone(),
            path: match &state.filter {
                Some(Filter::Path { path, .. }) => clean_path(path),
                Some(Filter::Message { path, .. }) => path.as_deref().and_then(clean_path),
                _ => None,
            },
            first_parent: state.first_parent,
            mailmap: state.mailmap.clone(),
            cuts: state.cuts,
            alone_unread,
        }
    }

    /// This graph filtered by `path`, or by none.
    pub fn on_path(mut self, path: Option<&str>) -> Self {
        self.path = path.and_then(clean_path);
        self
    }

    /// The graph of every branch, tag and stash, whatever this one leaves out.
    pub fn whole(&self) -> Self {
        Self {
            scope: None,
            path: None,
            ..self.clone()
        }
    }

    /// Whether `other` is the same graph, of the same commits: a search of one answers for the
    /// other.
    pub fn is_same(&self, other: &Self) -> bool {
        let same = |refs: &[NamedRef], others: &[NamedRef]| refs == others;
        let branches = |view: &Self| -> Vec<(String, String)> {
            let branches = view.refs.branches.iter();
            branches.map(|b| (b.name.clone(), b.hash.clone())).collect()
        };
        let stashes = |view: &Self| -> Vec<(String, String)> {
            let stashes = view.stashes.iter();
            stashes
                .map(|s| (s.message.clone(), s.hash.clone()))
                .collect()
        };
        self.shows_as(other)
            && self.head == other.head
            && self.cuts == other.cuts
            && self.mailmap.stamp() == other.mailmap.stamp()
            && self.alone_unread == other.alone_unread
            && self.refs.unlisted == other.refs.unlisted
            && same(&self.refs.remote_branches, &other.refs.remote_branches)
            && same(&self.refs.tags, &other.refs.tags)
            && branches(self) == branches(other)
            && stashes(self) == stashes(other)
    }

    /// Whether the two leave out the same: the scope and the path, whatever the refs are at.
    pub fn shows_as(&self, other: &Self) -> bool {
        self.path == other.path
            && same_scope(
                (self.scope.as_ref(), &self.among()),
                (other.scope.as_ref(), &other.among()),
            )
    }

    fn among(&self) -> Among<'_> {
        Among {
            branches: &self.refs.branches,
            remote_branches: &self.refs.remote_branches,
            tags: &self.refs.tags,
            stashes: &self.stashes,
        }
    }

    /// This view with its scope on the refs it has ([`scope_on_current_refs`]).
    pub(crate) fn on_its_refs(&self) -> Self {
        Self {
            scope: scope_on_current_refs(self.scope.as_ref(), &self.refs),
            ..self.clone()
        }
    }

    pub(crate) fn names_by_commit(&self) -> HashMap<String, Vec<String>> {
        names_by_commit(self.scope.as_ref(), &self.refs, &self.stashes)
    }

    pub(crate) fn internal_stash_commits(&self) -> HashSet<String> {
        internal_stash_commit_hashes(&self.stashes)
    }

    /// The commits the graph starts from, in the order of its walk ([`view_tips`]): those its
    /// refs were at when they were read, so that a search and the names it finds by are of one
    /// moment.
    pub(crate) fn starts(&self) -> Vec<String> {
        let (args, tips) = view_tips(self.scope.as_ref(), &self.refs.tags, &self.stashes);
        let hashes = |refs: &[NamedRef], unlisted: &[NamedRef]| -> Vec<String> {
            let mut refs: Vec<&NamedRef> = refs.iter().chain(unlisted).collect();
            refs.sort_by(|a, b| a.name.cmp(&b.name));
            refs.iter().map(|r| r.hash.clone()).collect()
        };
        let named = |name: &str| -> Option<String> {
            let of = |refs: &[NamedRef], name: &str| {
                refs.iter().find(|r| r.name == name).map(|r| r.hash.clone())
            };
            if let Some(name) = name.strip_prefix("refs/heads/") {
                let branch = self.refs.branches.iter().find(|b| b.name == name)?;
                Some(branch.hash.clone())
            } else if let Some(name) = name.strip_prefix("refs/remotes/") {
                of(&self.refs.remote_branches, name)
            } else if let Some(name) = name.strip_prefix("refs/tags/") {
                of(&self.refs.tags, name)
            } else if name == "HEAD" {
                self.head.clone()
            } else {
                Some(name.to_string())
            }
        };
        let mut starts = Vec::new();
        for arg in args {
            match arg.as_str() {
                "--branches" => {
                    let mut branches: Vec<&Branch> = self.refs.branches.iter().collect();
                    branches.sort_by(|a, b| a.name.cmp(&b.name));
                    starts.extend(branches.iter().map(|b| b.hash.clone()));
                }
                "--remotes" => {
                    // Each in its place by name, as git: commits of one second go by it.
                    let (listed, unlisted) = (&self.refs.remote_branches, &self.refs.unlisted);
                    starts.extend(hashes(listed, unlisted));
                }
                "--tags" => starts.extend(hashes(&self.refs.tags, &[])),
                "HEAD" => starts.extend(self.head.clone()),
                _ => {}
            }
        }
        starts.extend(tips.iter().filter_map(|tip| named(tip)));
        let mut seen = HashSet::new();
        starts.retain(|hash| !hash.is_empty() && seen.insert(hash.clone()));
        starts
    }

    /// Whether a branch, a tag, `HEAD` or a stash still has the commit `hash` in its history,
    /// whatever the graph shows of them. One rewritten or reset away is in none.
    pub fn is_held(&self, root: &str, hash: &str) -> AppResult<bool> {
        let lost = self.not_held(root, std::slice::from_ref(&hash.to_string()))?;
        Ok(lost.is_empty())
    }

    /// Those of `hashes` that are not ([`Self::is_held`]): one git for them all.
    pub fn not_held(&self, root: &str, hashes: &[String]) -> AppResult<HashSet<String>> {
        let stashes: Vec<String> = self.stashes.iter().map(|s| s.hash.clone()).collect();
        let error = match self.past_every_reference(root, hashes, &stashes) {
            Ok(lost) => return Ok(lost),
            Err(error) => error,
        };
        // Pruned too, git does not know the commit itself; or a stash dropped since they were read.
        let known = ["cat-file", "--batch-check"];
        let asked = hashes.iter().chain(&stashes).map(String::as_str);
        let input = crate::interactive_rebase::stdin_lines(asked);
        let said = crate::git::exec::git_exec_stdin(root, &known, &input)?;
        let pruned = said
            .lines()
            .filter_map(|line| line.strip_suffix(" missing"));
        let pruned: HashSet<String> = pruned.map(str::to_string).collect();
        if pruned.is_empty() {
            return Err(error);
        }
        let there = |hashes: &[String]| -> Vec<String> {
            let there = hashes.iter().filter(|hash| !pruned.contains(*hash));
            there.cloned().collect()
        };
        let mut lost = self.past_every_reference(root, &there(hashes), &there(&stashes))?;
        lost.extend(hashes.iter().filter(|hash| pruned.contains(*hash)).cloned());
        Ok(lost)
    }

    /// Those of `hashes` no branch, tag, `HEAD` or one of `stashes` has in its history, as `git rev-list` lists them:
    /// read until all are, as what they alone have before them can be long.
    fn past_every_reference(
        &self,
        root: &str,
        hashes: &[String],
        stashes: &[String],
    ) -> AppResult<HashSet<String>> {
        let mut lost = HashSet::new();
        if hashes.is_empty() {
            return Ok(lost);
        }
        // The commits first: git reads them there, before the `--not`, which reaches them or not by its
        // version, and before the `--ignore-missing` of the references, under which one that is not in
        // the repository would be held.
        let mut args = ["rev-list", "--stdin", "--not"]
            .map(str::to_string)
            .to_vec();
        add_user_history_refs(&mut args, &[]);
        let hidden = stashes.iter().map(|stash| format!("^{stash}"));
        let input: Vec<String> = hashes.iter().cloned().chain(hidden).collect();
        let input = crate::interactive_rebase::stdin_lines(input.iter().map(String::as_str));
        let asked: HashSet<&str> = hashes.iter().map(String::as_str).collect();
        let all_are = AtomicBool::new(false);
        let mut rest = String::new();
        git_exec_stream_until(
            root,
            &args,
            &[],
            Some(input.as_bytes()),
            &|| all_are.load(Ordering::Relaxed),
            &mut |bytes| {
                rest.push_str(&String::from_utf8_lossy(bytes));
                let whole = rest.rfind('\n').map_or(0, |end| end + 1);
                let listed = rest[..whole].lines().filter(|id| asked.contains(id));
                lost.extend(listed.map(str::to_string));
                rest.drain(..whole);
                if lost.len() == asked.len() {
                    all_are.store(true, Ordering::Relaxed);
                }
            },
        )?;
        Ok(lost)
    }

    /// How far down the graph the commit `hash` is, through `most` commits at most: `git
    /// rev-list` from the graph's own tips, in its order, read until it names it or `stop` is set.
    ///
    /// Under a path with the parents, as the graph is read: asked for them git goes through other commits
    /// of the merges, and with [`Self::first_parent`] it lists others.
    pub fn commit_down(
        &self,
        root: &str,
        hash: &str,
        most: usize,
        stop: &AtomicBool,
    ) -> AppResult<CommitDown> {
        let mut args = vec!["rev-list".to_string(), "--ignore-missing".to_string()];
        if self.first_parent {
            args.push("--first-parent".to_string());
        }
        if self.path.is_some() {
            args.push("--parents".to_string());
        }
        args.push("--stdin".to_string());
        if let Some(path) = &self.path {
            args.extend(["--".to_string(), path.clone()]);
        }
        let starts = self.on_its_refs().starts();
        let input = crate::interactive_rebase::stdin_lines(starts.iter().map(String::as_str));
        let enough = AtomicBool::new(false);
        let (mut before, mut found) = (0, false);
        let mut rest = String::new();
        git_exec_stream_until(
            root,
            &args,
            &[],
            Some(input.as_bytes()),
            &|| enough.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed),
            &mut |bytes| {
                rest.push_str(&String::from_utf8_lossy(bytes));
                let whole = rest.rfind('\n').map_or(0, |end| end + 1);
                for line in rest[..whole].lines() {
                    if found || before >= most {
                        break;
                    }
                    // Its parents come after it on the line, when they are asked for.
                    found = line.split(' ').next() == Some(hash);
                    before += usize::from(!found);
                }
                rest.drain(..whole);
                if found || before >= most {
                    enough.store(true, Ordering::Relaxed);
                }
            },
        )?;
        Ok(match (found, before >= most) {
            (true, _) => CommitDown::After(before),
            (false, true) => CommitDown::Farther,
            (false, false) => CommitDown::NotShown,
        })
    }
}

/// The branches, tags and stashes a scope was chosen among.
struct Among<'a> {
    branches: &'a [Branch],
    remote_branches: &'a [NamedRef],
    tags: &'a [NamedRef],
    stashes: &'a [Stash],
}

impl<'a> Among<'a> {
    fn of(state: &'a RepoState) -> Self {
        Self {
            branches: &state.branches,
            remote_branches: &state.remote_branches,
            tags: &state.tags,
            stashes: &state.stashes,
        }
    }

    /// `scope` with nothing in it that is gone: a branch hidden and then deleted hides nothing.
    fn of_what_is_there(&self, scope: Option<&Scope>) -> Option<Scope> {
        let mut scope = as_chosen(scope);
        if let Some(Scope::Muted {
            muted_branches,
            muted_tags,
            muted_stashes,
            hide_tags,
            hide_stashes,
            ..
        }) = &mut scope
        {
            let named = |refs: &[NamedRef], name: &String| refs.iter().any(|r| r.name == *name);
            muted_branches.retain(|name| {
                self.branches.iter().any(|b| b.name == *name) || named(self.remote_branches, name)
            });
            muted_tags.retain(|name| named(self.tags, name));
            muted_stashes.retain(|name| {
                let is = |stash: &Stash| stash.hash == *name || stash.r#ref == *name;
                self.stashes.iter().any(is)
            });
            let hidden = [&*muted_branches, &*muted_tags, &*muted_stashes];
            if !*hide_tags && !*hide_stashes && hidden.iter().all(|names| names.is_empty()) {
                return None;
            }
        }
        scope
    }
}

/// `scope` as it was chosen, whatever the refs are at and in whatever order it lists them.
fn as_chosen(scope: Option<&Scope>) -> Option<Scope> {
    let mut scope = scope.cloned();
    if let Some(Scope::Muted {
        visible_refs,
        muted_branches,
        muted_tags,
        muted_stashes,
        ..
    }) = &mut scope
    {
        visible_refs.clear();
        for names in [muted_branches, muted_tags, muted_stashes] {
            names.sort_unstable();
        }
    }
    scope
}

/// Whether two scopes leave out the same: as they were chosen, or of what there is.
fn same_scope(
    (one, among): (Option<&Scope>, &Among),
    (other, among_others): (Option<&Scope>, &Among),
) -> bool {
    as_chosen(one) == as_chosen(other)
        || among.of_what_is_there(one) == among_others.of_what_is_there(other)
}

/// Whether a read with this filter and scope is of the graph `shown` shows.
pub fn shows_what_is_asked(
    shown: &RepoState,
    filter: Option<&Filter>,
    scope: Option<&Scope>,
) -> bool {
    let among = Among::of(shown);
    shown.filter.as_ref() == filter && same_scope((shown.scope.as_ref(), &among), (scope, &among))
}

/// Whether two reads of a repository are of one graph, its history moved or not: nothing else is
/// hidden, shown alone or filtered.
pub fn same_graph(one: &RepoState, other: &RepoState) -> bool {
    one.root == other.root
        && one.filter == other.filter
        && one.first_parent == other.first_parent
        && same_scope(
            (one.scope.as_ref(), &Among::of(one)),
            (other.scope.as_ref(), &Among::of(other)),
        )
}

/// A path filter as git takes it after `--`; `None` when it is the whole repository.
fn clean_path(path: &str) -> Option<String> {
    let clean = path.trim_start_matches('/');
    (!clean.is_empty()).then(|| clean.to_string())
}

/// The names a search finds a commit by, those the graph draws on it: its branches, tags and
/// stashes, these by what they say too. Not a hidden one, though its commit is another's as well,
/// nor in solo a branch that is not the soloed one.
fn names_by_commit(
    scope: Option<&Scope>,
    refs: &ParsedRefs,
    stashes: &[Stash],
) -> HashMap<String, Vec<String>> {
    let branch_shown = |kind: &str, name: &String, current: bool| match scope {
        Some(Scope::Refs { refs }) => refs.contains(&format!("refs/{kind}/{name}")),
        Some(Scope::Muted { muted_branches, .. }) => current || !muted_branches.contains(name),
        _ => true,
    };
    let mut names: HashMap<String, Vec<String>> = HashMap::new();
    let mut add = |hash: &str, name: &str| {
        names
            .entry(hash.to_string())
            .or_default()
            .push(name.to_string());
    };
    for branch in &refs.branches {
        if branch_shown("heads", &branch.name, branch.current) {
            add(&branch.hash, &branch.name);
        }
    }
    for branch in &refs.remote_branches {
        if branch_shown("remotes", &branch.name, false) {
            add(&branch.hash, &branch.name);
        }
    }
    for tag in &refs.tags {
        if !matches!(scope, Some(Scope::Muted { hide_tags, muted_tags, .. })
            if !tag_shown(*hide_tags, muted_tags, &tag.name))
        {
            add(&tag.hash, &tag.name);
        }
    }
    // A hidden stash is not walked, so its names find nothing.
    for stash in stashes {
        add(&stash.hash, &stash.r#ref);
        add(&stash.hash, &stash.message);
    }
    names
}

/// Whether a muted scope walks the tag `name`: every tag but the listed ones, or with all tags
/// hidden (`hide_all`) only the listed ones, shown again one by one.
fn tag_shown(hide_all: bool, listed: &[String], name: &str) -> bool {
    hide_all == listed.iter().any(|t| t == name)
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

pub fn get_commits(root: &str, offset: usize, limit: usize) -> AppResult<Vec<Arc<Row>>> {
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
    let mut log_args = vec![
        "log".to_string(),
        "-z".to_string(),
        "--encoding=UTF-8".to_string(),
        count_arg,
        format_arg,
    ];
    add_user_history_refs(&mut log_args, &stashes);
    let str_log_args: Vec<&str> = log_args.iter().map(String::as_str).collect();
    let output = git_exec(root, &str_log_args)?;

    let commits: Vec<_> = parse_log(&output)
        .into_iter()
        .filter(|commit| !internal_stash_hashes.contains(&commit.hash))
        .skip(offset)
        .take(limit)
        .collect();
    Ok(Names::default().rows(commits))
}

/// The output of `git <args>`, read in process by `read` when possible; the git command runs
/// when in-process reads are off or `read` declines.
pub(crate) fn read_or_git<T: Into<ReadOutput>>(
    root: &str,
    read: impl FnOnce(&str) -> Result<T, String>,
    args: &[&str],
) -> AppResult<String> {
    read_or(root, read, &args.join(" "), || git_exec(root, args))
}

/// The output `read` gives in process when possible, else `with_git`'s (`what` names the read in
/// the log).
pub(crate) fn read_or<T: Into<ReadOutput>>(
    root: &str,
    read: impl FnOnce(&str) -> Result<T, String>,
    what: &str,
    with_git: impl FnOnce() -> AppResult<String>,
) -> AppResult<String> {
    if crate::git::inproc::enabled() {
        match read(root) {
            Ok(out) => {
                return out
                    .into()
                    .0
                    .ok_or_else(|| AppError::General("not found".into()));
            }
            Err(e) => log::debug!("in-process `{what}` fell back to git: {e}"),
        }
    }
    with_git()
}

/// `git for-each-ref --format=REF_FORMAT`, the refs as git gives them when they are not read in
/// process. Before 2.44 git peels `%(*objectname)` once: a tag of a tag gave the inner tag, not what
/// both point to, as git 2.44 and the read in process give it. Its type says so (`tag`), and only then
/// one process more peels those to the end.
pub fn refs_with_git(root: &str) -> AppResult<String> {
    refs_with_git_and_left_out(root).map(|(out, _)| out)
}

/// The references of the lists, those the read in process gives: with the others too, one of them that is
/// damaged (`refs/stash`) failed them all.
const LISTED_REFS: [&str; 3] = ["refs/heads", "refs/remotes", "refs/tags"];

/// [`refs_with_git`], and the branches and tags, by full name, that can't be listed, because their file
/// is damaged or the commit they name is missing. git only warns of the first ("ignoring broken ref")
/// and goes on; the second fails the whole command, and is found then, with three more. Not a symbolic
/// reference that names a branch that is gone (`origin/HEAD`), which says nothing is damaged.
pub(crate) fn refs_with_git_and_left_out(root: &str) -> AppResult<(String, Vec<LeftOut>)> {
    let format = format!("--format={REF_FORMAT}");
    let list = |missing: &[LeftOut]| {
        let excluded: Vec<String> = missing
            .iter()
            .map(|lost| format!("--exclude={}", lost.name))
            .collect();
        let mut args = vec!["for-each-ref", &format];
        args.extend(excluded.iter().map(String::as_str));
        args.extend(LISTED_REFS);
        crate::git::exec::git_exec_with_stderr(root, &args)
    };
    let mut left_out = Vec::new();
    let (out, said) = match list(&[]) {
        Ok(read) => read,
        Err(error) if crate::git::exec::is_cancelled(&error.to_string()) => return Err(error),
        Err(error) => {
            left_out = refs_to_nothing(root).unwrap_or_default();
            let Some(lost) = left_out.first() else {
                return Err(error);
            };
            // Too old a git for `--exclude` (2.42), or something else that is wrong: said at least of
            // the first one found.
            list(&left_out).map_err(|_| AppError::GitError(lost.why.clone()))?
        }
    };
    let broken = said
        .lines()
        .filter_map(|line| line.strip_prefix("warning: ignoring broken ref "))
        .filter(|name| {
            LISTED_REFS
                .iter()
                .any(|kind| name.strip_prefix(kind).is_some_and(|n| n.starts_with('/')))
        });
    for name in broken {
        left_out.push(LeftOut {
            why: crate::git::head::reference_damaged(root, name)
                .unwrap_or_else(|| format!("git can't read {name}")),
            name: name.to_string(),
        });
    }
    peel_to_the_end(root, out).map(|out| (out, left_out))
}

/// A branch or a tag that can't be listed, by full name, and why.
pub(crate) struct LeftOut {
    pub name: String,
    pub why: String,
}

/// The branches and tags that name an object the repository does not have, or an annotated tag of one:
/// two git commands.
fn refs_to_nothing(root: &str) -> AppResult<Vec<LeftOut>> {
    let mut args = vec!["for-each-ref", "--format=%(objectname) %(refname)"];
    args.extend(LISTED_REFS);
    let listed = git_exec(root, &args)?;
    let refs: Vec<(&str, &str)> = listed.lines().filter_map(|l| l.split_once(' ')).collect();
    // `^{}`: through a tag, to what it tags.
    let ids: String = refs.iter().map(|(id, _)| format!("{id}^{{}}\n")).collect();
    let checked = git_exec_stdin(root, &["cat-file", "--batch-check=%(objecttype)"], &ids)?;
    Ok(refs
        .iter()
        .zip(checked.lines())
        .filter(|(_, said)| said.ends_with(" missing"))
        .map(|((id, name), _)| LeftOut {
            name: name.to_string(),
            why: format!(
                "{name} names {id}, a commit or a tag of one that is not in this repository: fetch it, \
                 or delete {name}"
            ),
        })
        .collect())
}

/// `out` with what each tag of a tag points to, through every tag between, and its type
/// ([`refs_with_git`]).
fn peel_to_the_end(root: &str, out: String) -> AppResult<String> {
    let of_a_tag = |line: &str| line.ends_with(&format!("{FIELD_SEP}tag"));
    let peeled: String = (out.lines().filter(|line| of_a_tag(line)))
        .filter_map(|line| line.split(FIELD_SEP).nth(1))
        .map(|id| format!("{id}^{{}}\n"))
        .collect();
    if peeled.is_empty() {
        return Ok(out);
    }
    let check = ["cat-file", "--batch-check=%(objectname) %(objecttype)"];
    let Ok(said) = git_exec_stdin(root, &check, &peeled) else {
        return Ok(out);
    };
    let mut said = said.lines();
    let mut fixed = String::with_capacity(out.len());
    for line in out.lines() {
        let mut fields: Vec<&str> = line.split(FIELD_SEP).collect();
        if of_a_tag(line)
            && let Some((id, kind)) = said.next().and_then(|said| said.split_once(' '))
            && kind != "missing"
        {
            (fields[2], fields[9]) = (id, kind);
        }
        fixed.push_str(&fields.join(&FIELD_SEP.to_string()));
        fixed.push('\n');
    }
    Ok(fixed)
}

/// What `id` (a full one) is, through tags, when it is no commit. Read in process when possible, else
/// `git cat-file --batch-check`; neither downloads anything in a partial clone.
pub fn no_commit(root: &str, id: &str) -> AppResult<Option<NoCommit>> {
    if crate::git::inproc::enabled() {
        match inproc_state::no_commit(root, id) {
            Ok(said) => return Ok(said),
            Err(e) => log::debug!("in-process look at {id} fell back to git: {e}"),
        }
    }
    let said = crate::git::exec::git_exec_stdin_env(
        root,
        &["cat-file", "--batch-check=%(objecttype)"],
        &format!("{id}^{{}}\n"),
        &[("GIT_NO_LAZY_FETCH", "1")],
    )?;
    match said.trim() {
        "commit" => Ok(None),
        "tree" => Ok(Some(NoCommit::Folder)),
        "blob" => Ok(Some(NoCommit::File)),
        said if said.ends_with(" missing") => Ok(Some(NoCommit::Missing)),
        said => Err(AppError::GitError(format!("git says of {id}: {said}"))),
    }
}

/// The first git whose `worktree list --porcelain` takes `-z`: before it, a path is written as
/// it is, and one with a line break in its name reads as two lines.
pub const WORKTREE_LIST_Z_GIT: (u32, u32) = (2, 36);

/// `git worktree list --porcelain`, with `-z` from git 2.36 ([`WORKTREE_LIST_Z_GIT`]): each
/// path as it is, whatever it holds (spaces at its ends, a line break). An older git, or one
/// whose version can't be read, lists without it. [`parse_worktrees`] reads both.
pub(crate) fn worktree_list_with_git(root: &str) -> AppResult<String> {
    let nul = crate::ops::git_version(root)
        .is_some_and(|(major, minor, _)| (major, minor) >= WORKTREE_LIST_Z_GIT);
    let args: &[&str] = if nul {
        &["worktree", "list", "--porcelain", "-z"]
    } else {
        &["worktree", "list", "--porcelain"]
    };
    git_exec(root, args)
}

/// `git worktree list --porcelain` as `read` gives it, read a second time when the first read
/// fails. git dies with "failed to read '.git/worktrees/<name>/locked'" when an unlock deletes
/// that file between git's look for it and its read, and a refresh does not wait for the lock
/// or unlock the user runs meanwhile: the failure became an empty list, the sidebar said "(No
/// worktrees)", and the worktree could not be removed or locked from it until the next full
/// refresh (seen in the Windows suite under load). The second read, a moment later, sees the lock
/// as it is now: the pause lets a file an antivirus still holds while it is deleted (a share
/// without POSIX delete) go first, and costs nothing when the first read succeeds. Every `git
/// worktree list` goes through here; what a second failure means is the caller's.
pub(crate) fn worktree_listing(mut read: impl FnMut() -> AppResult<String>) -> AppResult<String> {
    read().or_else(|error| {
        log::debug!("`git worktree list` failed, read again: {error}");
        std::thread::sleep(std::time::Duration::from_millis(50));
        read()
    })
}

/// The worktrees of the repository at `root`, as `git worktree list` lists them
/// ([`worktree_listing`]), the current one marked, with the operation in progress in each other
/// one and the local branch a rebase or a bisect holds in each
/// (`gitdir::detect_worktree_operation`): a few probes per worktree, never per branch, and a
/// git process only when the list can't be read in process. A branch being rebased or bisected
/// there is listed detached, and is still checked out there to git.
pub fn read_worktrees(root: &str) -> AppResult<Vec<Worktree>> {
    let listing = worktree_listing(|| {
        read_or(
            root,
            inproc_state::worktree_output,
            "worktree list --porcelain",
            || worktree_list_with_git(root),
        )
    })?;
    let mut worktrees = parse_worktrees(&listing, root);
    mark_current_worktree_by_real_path(&mut worktrees, root);
    // A worktree whose folder is gone still holds its branches to git until it is pruned: read
    // from its Git directory, found from the repository (only when there is such a worktree).
    if worktrees.iter().any(|w| w.prunable) {
        let held = crate::git::gitdir::held_branches(Path::new(root));
        let same = |folder: &Path, path: &str| {
            let plain = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_string();
            plain(&folder.to_string_lossy()) == plain(path)
        };
        for worktree in worktrees.iter_mut().filter(|w| w.prunable) {
            worktree.held_branches = held
                .iter()
                .filter(|(_, folder, _)| same(folder, &worktree.path))
                .map(|(branch, _, _)| branch.clone())
                .collect();
        }
    }
    for worktree in worktrees.iter_mut().filter(|w| !w.prunable) {
        let (operation, held) =
            crate::git::gitdir::detect_worktree_operation(Path::new(&worktree.path));
        worktree.held_branches = held;
        // The current one's is `RepoState::operation`.
        if !worktree.current {
            worktree.operation = operation;
        }
    }
    Ok(worktrees)
}

/// The local branches a rebase or a bisect holds in a worktree of the repository at `root`
/// (`gitdir::held_branches`), by full name (`refs/heads/a`): that worktree's folder, what holds
/// the branch, and whether it is the worktree at `root`. `%(worktreepath)` of `git for-each-ref`
/// leaves them out (HEAD is detached there), but git refuses to move them or delete them, and to
/// check them out but for the branches of a rebase's `update-refs` ([`HeldBy::refuses_checkout`]).
/// A branch held twice is named with what refuses most.
pub(crate) fn held_branches(
    root: &str,
) -> std::collections::HashMap<String, (String, crate::types::HeldBy, bool)> {
    let mut held = std::collections::HashMap::new();
    for (branch, folder, here) in crate::git::gitdir::held_branches(Path::new(root)) {
        let entry = (folder.to_string_lossy().into_owned(), branch.by, here);
        held.entry(format!("refs/heads/{}", branch.name))
            .and_modify(|old: &mut (String, crate::types::HeldBy, bool)| {
                if !old.1.refuses_checkout() {
                    *old = entry.clone();
                }
            })
            .or_insert(entry);
    }
    held
}

/// What a command printed; `None` where the command fails (`rev-parse --verify` of an unborn
/// HEAD, `symbolic-ref` of a detached one).
pub(crate) struct ReadOutput(Option<String>);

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

/// The local branches with their upstreams and how far ahead and behind them they are, as the
/// refresh reads them (`git for-each-ref`, in process when possible): no network.
pub fn local_branches(root: &str) -> AppResult<Vec<Branch>> {
    let format = format!("--format={}", REF_FORMAT);
    let out = read_or(root, inproc_state::refs_output, &format, || {
        refs_with_git(root)
    })?;
    Ok(parse_refs(&out).branches)
}

/// `git status` with [`STATUS_ARGS`], read in process when possible: the periodic refresh runs
/// it every few seconds, and a `git` process can cost a second on Windows.
pub fn working_status(root: &str) -> AppResult<String> {
    use crate::git::status_choice::{self, Pick, Reader};
    use std::time::Instant;
    if !crate::git::inproc::enabled() {
        return working_status_with_git(root);
    }
    // With a sparse index `git status` reads only the cone, while the in-process read expands
    // the whole index (16 times slower than git with 600 000 files). Then the faster of the
    // two, timed in this repository, reads (`status_choice`), and git is judged against the
    // files whenever it is timed: its untracked cache can be out of date. Not for git's file
    // system monitor: CtrlGit's git never asks it (`git::exec::ignore_fsmonitor`), so it makes
    // git no faster, and a change it missed is shown.
    let timed = crate::git::inproc::config_string(root, "index.sparse")
        .ok()
        .flatten()
        .is_some_and(|value| crate::ops::is_true(&value));
    let pick = if timed {
        status_choice::next_pick(root)
    } else {
        Pick::Only(Reader::InProcess)
    };
    if pick != Pick::Only(Reader::Git) {
        let started = Instant::now();
        match crate::git::inproc::status_porcelain(root) {
            Ok(out) if pick == Pick::Sandwich => {
                status_choice::record(root, Reader::InProcess, started.elapsed());
                return Ok(sandwich(root, out));
            }
            Ok(out) => {
                if timed {
                    status_choice::record(root, Reader::InProcess, started.elapsed());
                }
                return Ok(out);
            }
            // git would answer from it all the same, with files that are not there.
            Err(e)
                if (e.starts_with(crate::git::inproc::INDEX_NOT_READ)
                    || crate::git::inproc::index_not_read(root))
                    && let Some(damage) = unread::index_damaged(root) =>
            {
                return Err(AppError::Refused(damage));
            }
            Err(e) => {
                log::debug!("in-process status fell back to git: {e}");
                // Read by git anyway: counted as the slower, so it is not tried on every
                // refresh (only when the other reader is timed again).
                if timed {
                    status_choice::in_process_declined(root);
                }
            }
        }
    }
    let started = Instant::now();
    let out = working_status_with_git(root)?;
    if timed {
        status_choice::record(root, Reader::Git, started.elapsed());
    }
    Ok(out)
}

/// The rest of a sandwich read of the status, after the in-process read `before`: `git
/// status`, timed, then the in-process read again, which is the one returned; git's output is
/// judged against the two (`status_choice::judge`).
fn sandwich(root: &str, before: String) -> String {
    use crate::git::status_choice::{self, Reader};
    use std::time::{Duration, Instant};
    let started = Instant::now();
    let git = match working_status_with_git(root) {
        Ok(git) => git,
        Err(e) => {
            log::debug!("git status of the sandwich failed: {e}");
            status_choice::record(root, Reader::Git, Duration::from_secs(3600));
            return before;
        }
    };
    status_choice::record(root, Reader::Git, started.elapsed());
    match crate::git::inproc::status_porcelain(root) {
        Ok(after) => {
            status_choice::judge(root, &before, &git, &after);
            after
        }
        Err(e) => {
            log::debug!("in-process status after git's declined: {e}");
            before
        }
    }
}

/// [`working_status`] from `git status`, following `status.showUntrackedFiles=no` as the
/// in-process read does: `--untracked-files=all` would override the user's setting.
pub fn working_status_with_git(root: &str) -> AppResult<String> {
    let args = if untracked_files_hidden(root) {
        crate::git::parse::STATUS_ARGS_NO_UNTRACKED
    } else {
        STATUS_ARGS
    };
    git_exec(root, args)
}

/// Whether `status.showUntrackedFiles` hides the untracked files of the repository at `root`
/// from its status. Read in process when it can be: one git process for the status, not two.
pub fn untracked_files_hidden(root: &str) -> bool {
    const KEY: &str = "status.showUntrackedFiles";
    let setting =
        match crate::git::inproc::enabled().then(|| crate::git::inproc::config_string(root, KEY)) {
            Some(Ok(value)) => value,
            _ => git_exec(root, &["config", "--get", KEY]).ok(),
        };
    crate::git::parse::hides_untracked_files(setting.as_deref())
}

/// A commit's details and changed files. Commits named by full id are remembered, so going
/// back to one, or to one [`prefetch_commit_detail`] read, is instant.
pub fn get_commit_detail(root: &str, hash: &str) -> AppResult<Option<CommitDetail>> {
    crate::git::inproc::config_checked_once(|| commit_detail(root, hash))
}

fn commit_detail(root: &str, hash: &str) -> AppResult<Option<CommitDetail>> {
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
    crate::ops::not_an_option(hash, "revision")?;
    let format_arg = format!("--format={}", DETAIL_FORMAT);
    let detail_out = git_exec(
        root,
        &["show", "-s", "-z", "--encoding=UTF-8", &format_arg, hash],
    )?;

    let mut detail = parse_commit_detail(&detail_out, Vec::new());

    if let Some(ref mut d) = detail {
        let parent1 = d.parents.first().cloned();
        let files_out = if let Some(ref p1) = parent1 {
            git_exec(
                root,
                &[
                    "diff-tree",
                    "-r",
                    "-M",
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
        if d.parents.len() >= 3
            && let Ok(untracked_files_out) = git_exec(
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
            )
        {
            let untracked_files = parse_diff_stat(&untracked_files_out);
            if !untracked_files.is_empty() {
                d.untracked = Some(UntrackedFiles {
                    hash: format!("{}^3", hash),
                    files: untracked_files,
                });
            }
        }
    }

    Ok(detail)
}

/// Git lists worktrees by their real path, which can differ in spelling from the root the
/// repository was opened with: a symlinked directory (macOS `/var` is `/private/var`), a
/// Windows 8.3 short name (`RUNNER~1`). When no listed path matches the root as text, the
/// paths are compared once resolved, so the open worktree is never taken for a linked one.
fn mark_current_worktree_by_real_path(worktrees: &mut [Worktree], root: &str) {
    if worktrees.iter().any(|w| w.current) {
        return;
    }
    let Ok(real_root) = crate::git::gitdir::probe(|| Path::new(root).canonicalize()) else {
        return;
    };
    if let Some(worktree) = worktrees.iter_mut().find(|w| {
        crate::git::gitdir::probe(|| Path::new(&w.path).canonicalize())
            .is_ok_and(|real| real == real_root)
    }) {
        worktree.current = true;
    }
}

fn detect_bisect(root: &str) -> Result<Option<Bisect>, String> {
    let out = read_or_git(
        root,
        inproc_state::bisect_output,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/bisect",
        ],
    )
    .map_err(unread::why_of)?;
    if out.trim().is_empty() {
        return Ok(None);
    }
    let (good, bad, skipped) = parse_bisect_refs(&out);
    Ok(Some(Bisect {
        good,
        bad,
        skipped,
        suspects: None,
    }))
}

/// How the error of [`read_file_raw_bytes`] ends when the path is a submodule at that revision:
/// a submodule's commit is no file, and `git show <rev>:<path>` would print that commit when
/// the parent has it.
pub const NOT_A_FILE: &str = "is a submodule: it has no file to show";

/// Whether `bytes`, what `git show <target>` printed, is a commit's log rather than a file's
/// contents: `commit <id>` and a line end, as git prints a commit object. Only then is git asked
/// what `target` is, so a file's read costs nothing more.
fn shows_a_commit(root: &str, target: &str, bytes: &[u8]) -> bool {
    let Some(rest) = bytes.strip_prefix(b"commit ") else {
        return false;
    };
    let id_len = rest.iter().take_while(|b| b.is_ascii_hexdigit()).count();
    if !(id_len == 40 || id_len == 64) || rest.get(id_len) != Some(&b'\n') {
        return false;
    }
    crate::git::exec::git_exec_bytes(root, &["cat-file", "-t", target])
        .is_ok_and(|kind| kind.trim_ascii() == b"commit")
}

/// Reads raw file bytes from disk or a git revision/index.
/// - `revision = None`: reads working copy file from disk, only as a regular file inside the
///   repository (`contained`: a symbolic link to a device or out of it is refused; a file not
///   there is a `NotFound` I/O error).
/// - `revision = Some(":")`: reads staged file from git index.
/// - `revision = Some(rev)`: reads file at revision `rev` via `git show <rev>:<path>`; a submodule
///   there is refused ([`NOT_A_FILE`]).
pub fn read_file_raw_bytes(
    root: &str,
    revision: Option<&str>,
    file_path: &str,
) -> AppResult<Vec<u8>> {
    let clean_path = file_path.trim_start_matches('/');
    match revision {
        None => {
            use crate::contained::{Refusal, read_regular_file_within};
            read_regular_file_within(root, clean_path, u64::MAX).map_err(|refusal| match refusal {
                Refusal::Missing => AppError::IoError(std::io::ErrorKind::NotFound.into()),
                refusal => AppError::Refused(refusal.describe(clean_path)),
            })
        }
        Some(rev) => {
            crate::ops::not_an_option(rev, "revision")?;
            if crate::git::inproc::enabled() {
                match crate::git::inproc::blob_at(root, rev, clean_path) {
                    Ok(bytes) => return Ok(bytes),
                    Err(e) if e.starts_with(crate::git::inproc::SUBMODULE_AT) => {
                        return Err(AppError::Refused(format!("{clean_path} {NOT_A_FILE}")));
                    }
                    Err(e) => log::debug!("in-process blob read fell back to git: {e}"),
                }
            }
            let target = if rev == ":" {
                format!(":{clean_path}")
            } else {
                format!("{rev}:{clean_path}")
            };
            let bytes = crate::git::exec::git_exec_bytes(root, &["show", &target])?;
            // With in-process reads off, a submodule whose commit the parent has too: the same
            // refusal as in process, not that commit's log shown as the file.
            if shows_a_commit(root, &target, &bytes) {
                return Err(AppError::Refused(format!("{clean_path} {NOT_A_FILE}")));
            }
            Ok(bytes)
        }
    }
}

/// The object a Git LFS pointer file names (`version https://git-lfs.github.com/spec/v1`,
/// `oid sha256:…`, `size …`): what git stores for a file tracked in LFS.
pub fn lfs_pointer_oid(bytes: &[u8]) -> Option<&str> {
    if bytes.len() > 1024 {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    if !text.starts_with("version https://git-lfs.github.com/spec/") {
        return None;
    }
    let oid = text
        .lines()
        .find_map(|line| line.strip_prefix("oid sha256:"))?
        .trim();
    (oid.len() == 64 && oid.bytes().all(|b| b.is_ascii_hexdigit())).then_some(oid)
}

/// The file a Git LFS pointer stands for, from the repository's LFS cache (`lfs/objects` in
/// the git dir, nothing downloaded); anything else, or a file not downloaded, as it is.
fn with_lfs_content(root: &str, bytes: Vec<u8>) -> Vec<u8> {
    let Some(oid) = lfs_pointer_oid(&bytes) else {
        return bytes;
    };
    let Ok(common) = git_exec(root, &["rev-parse", "--git-common-dir"]) else {
        return bytes;
    };
    let object = Path::new(root)
        .join(common.trim())
        .join("lfs")
        .join("objects")
        .join(&oid[0..2])
        .join(&oid[2..4])
        .join(oid);
    std::fs::read(object).unwrap_or(bytes)
}

/// Reads raw bytes for image diffing before and after versions according to the given `DiffSource`.
/// Returns `(old_bytes, new_bytes)`; files tracked in Git LFS are read from its cache.
pub fn read_diff_images_raw_bytes(
    root: &str,
    source: &DiffSource,
    file: &FileChange,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    crate::git::inproc::config_checked_once(|| {
        let (old, new) = read_diff_sides_raw_bytes(root, source, file);
        (
            old.map(|bytes| with_lfs_content(root, bytes)),
            new.map(|bytes| with_lfs_content(root, bytes)),
        )
    })
}

/// The bytes of the image file `path` as the file view shows it: the working tree copy, or the
/// committed one when it isn't on disk (one the working tree has but refuses, a link out of the
/// repository, is not shown). A file tracked in Git LFS is read from its cache.
pub fn read_file_image_raw_bytes(root: &str, path: &str) -> Option<Vec<u8>> {
    let bytes = match read_file_raw_bytes(root, None, path) {
        Err(AppError::IoError(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            read_file_raw_bytes(root, Some("HEAD"), path)
        }
        read => read,
    };
    bytes.ok().map(|bytes| with_lfs_content(root, bytes))
}

fn read_diff_sides_raw_bytes(
    root: &str,
    source: &DiffSource,
    file: &FileChange,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let old_path = file.old_path.as_deref().unwrap_or(&file.path);
    let new_path = &file.path;
    let status = file.status.as_str();

    match source {
        DiffSource::Commit { hash, parent } => {
            let old_bytes = if status == "A" {
                None
            } else {
                let parent_rev = parent
                    .as_deref()
                    .map(|p| p.to_string())
                    .unwrap_or_else(|| format!("{hash}^"));
                read_file_raw_bytes(root, Some(&parent_rev), old_path).ok()
            };
            let new_bytes = if status == "D" {
                None
            } else {
                read_file_raw_bytes(root, Some(hash), new_path).ok()
            };
            (old_bytes, new_bytes)
        }
        DiffSource::Compare { from, to } => {
            // Either side can be the files on disk, in Compare.
            let read = |rev: &str, path: &str| {
                read_file_raw_bytes(root, (rev != crate::ops::WORKING_TREE).then_some(rev), path)
                    .ok()
            };
            let old_bytes = if status == "A" {
                None
            } else {
                read(from, old_path)
            };
            let new_bytes = if status == "D" {
                None
            } else {
                read(to, new_path)
            };
            (old_bytes, new_bytes)
        }
        DiffSource::Staged => {
            let old_bytes = if status == "A" {
                None
            } else {
                read_file_raw_bytes(root, Some("HEAD"), old_path).ok()
            };
            let new_bytes = if status == "D" {
                None
            } else {
                read_file_raw_bytes(root, Some(":"), new_path).ok()
            };
            (old_bytes, new_bytes)
        }
        DiffSource::Unstaged | DiffSource::Worktree => {
            let old_bytes = if status == "A" || status == "?" {
                None
            } else {
                read_file_raw_bytes(root, Some(":"), old_path)
                    .or_else(|_| read_file_raw_bytes(root, Some("HEAD"), old_path))
                    .ok()
            };
            let new_bytes = if status == "D" {
                None
            } else {
                read_file_raw_bytes(root, None, new_path).ok()
            };
            (old_bytes, new_bytes)
        }
        DiffSource::Conflict => {
            let old_bytes = read_file_raw_bytes(root, Some("HEAD"), old_path).ok();
            let new_bytes = read_file_raw_bytes(root, None, new_path).ok();
            (old_bytes, new_bytes)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A part that stays unread has the whole repository read again less and less often.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn repo_refresh__an_unread_part_is_tried_again_later_and_later() {
        let waits: Vec<u64> =
            std::iter::successors(Some(TryAgain::default().next()), |again| Some(again.next()))
                .take(7)
                .map(|again| again.0.unwrap().1.as_secs())
                .collect();
        assert_eq!(waits, [10, 20, 40, 80, 160, 300, 300]);
        assert!(!TryAgain::default().due() && !TryAgain::default().next().due());
    }

    /// Between the read of the references and that of the history a branch is deleted, or its file
    /// can't be opened (an antivirus): its commits are shown all the same. In process the whole graph
    /// was empty; git, told to ignore what is missing, left the branch out. Nothing said so.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn graph_hide_ref__a_branch_that_goes_or_cannot_be_read_meanwhile_is_still_shown() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_branch_gone_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.to_str().unwrap();
        let git = |args: &[&str]| crate::git::exec::git_exec(root, args).unwrap();
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.name", "T"]);
        git(&["config", "user.email", "t@example.invalid"]);
        git(&["commit", "-q", "--allow-empty", "-m", "base"]);
        git(&["checkout", "-q", "-b", "aside"]);
        git(&["commit", "-q", "--allow-empty", "-m", "of the side"]);
        git(&["checkout", "-q", "main"]);
        let (out, _) = refs_with_git_and_left_out(root).unwrap();
        let refs = crate::git::parse::parse_refs(&out);
        let hidden = Scope::Muted {
            visible_refs: Vec::new(),
            muted_branches: vec!["another".to_string()],
            muted_tags: Vec::new(),
            muted_stashes: Vec::new(),
            hide_tags: false,
            hide_stashes: false,
        };
        let solo = Scope::Refs {
            refs: vec!["refs/heads/aside".to_string()],
        };
        let file = dir.join(".git/refs/heads/aside");
        for damaged in [false, true] {
            match damaged {
                false => std::fs::remove_file(&file).unwrap(),
                true => std::fs::write(&file, "no commit").unwrap(),
            }
            for scope in [&hidden, &solo] {
                let scope = scope_on_current_refs(Some(scope), &refs).map(|s| by_commit(s, &refs));
                let walk = graph_walk_inproc(root, None, scope.as_ref(), &[], &[], false);
                let here = walk.expect("in process").next(root, 10).expect("read");
                let (args, tips) = view_tips(scope.as_ref(), &[], &[]);
                let args: Vec<String> = ["log", "-z", &format!("--format={LOG_FORMAT}")]
                    .map(str::to_string)
                    .into_iter()
                    .chain(args)
                    .chain(["--stdin".to_string()])
                    .collect();
                let (tips, mut out) = (tips.join("\n"), Vec::new());
                let mut take = |written: &[u8]| out.extend_from_slice(written);
                let stdin = Some(tips.as_bytes());
                git_exec_stream_until(root, &args, &[], stdin, &|| false, &mut take).unwrap();
                let there = parse_log(&String::from_utf8_lossy(&out));
                for read in [here, there] {
                    let read: Vec<&str> = read.iter().map(|c| c.subject.as_str()).collect();
                    assert_eq!(read, ["of the side", "base"], "{damaged} {scope:?}");
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An unlock that deletes a worktree's `locked` file while `git worktree list` reads it makes
    /// git die: the refresh read the list again, and the worktree stays listed. The race is made
    /// certain here with a `locked` git finds and cannot read (a folder), gone before the second
    /// read as the unlock leaves it.
    #[test]
    fn a_worktree_list_cut_short_by_an_unlock_is_read_again() {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_worktree_unlock_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let top = dir.to_str().unwrap();
        crate::git::exec::git_exec(top, &["init", "-q", "-b", "main", "repo"]).unwrap();
        let repo = dir.join("repo");
        let root = repo.to_str().unwrap();
        crate::git::exec::git_exec(
            root,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "base",
            ],
        )
        .unwrap();
        let side = dir.join("side");
        crate::git::exec::git_exec(
            root,
            &["worktree", "add", "-q", "--detach", side.to_str().unwrap()],
        )
        .unwrap();
        let locked = repo.join(".git/worktrees/side/locked");
        let list = || crate::git::exec::git_exec(root, &["worktree", "list", "--porcelain"]);

        let mut reads = 0;
        let out = worktree_listing(|| {
            reads += 1;
            if reads == 1 {
                std::fs::create_dir(&locked).unwrap();
                let cut = list();
                std::fs::remove_dir(&locked).unwrap();
                let error = cut.expect_err("git dies on a `locked` it cannot read");
                assert!(error.to_string().contains("failed to read"), "{error}");
                return Err(error);
            }
            list()
        })
        .expect("read again");
        assert_eq!(reads, 2);
        let worktrees = parse_worktrees(&out, root);
        assert_eq!(worktrees.len(), 2, "{out}");
        assert!(worktrees[1].path.ends_with("/side"), "{out}");

        // Read once when git answers; the second failure is the caller's.
        let mut reads = 0;
        assert!(
            worktree_listing(|| {
                reads += 1;
                list()
            })
            .is_ok_and(|out| !out.is_empty())
        );
        assert_eq!(reads, 1);
        let mut reads = 0;
        assert!(
            worktree_listing(|| {
                reads += 1;
                Err(AppError::GitError("fatal".into()))
            })
            .is_err()
        );
        assert_eq!(reads, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A gitlink row at another commit: its history is hashed once a tick, by `submodule_digest`
    /// for a declared submodule and by `working_digest` for an embedded repository, never by
    /// both (review 2026-11-26, B11). A commit inside either is still noticed.
    #[test]
    fn a_moved_submodules_history_is_read_once_a_tick() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_repo_digest_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let git_dir = |root: &Path, commit: &str| {
            std::fs::create_dir_all(root.join(".git/refs/heads")).unwrap();
            std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
            std::fs::write(root.join(".git/refs/heads/main"), format!("{commit}\n")).unwrap();
        };
        git_dir(&dir, "1111111111111111111111111111111111111111");
        git_dir(&dir.join("lib"), "2222222222222222222222222222222222222222");
        let working = WorkingState {
            unstaged: vec![FileChange {
                status: "M".to_string(),
                path: "lib".to_string(),
                old_path: None,
            }],
            ..WorkingState::default()
        };
        let declared = vec!["lib".to_string()];
        let probes = |declared: &[String]| {
            let before = crate::git::gitdir::probes_on_this_thread();
            let digest = working_digest(&dir, " M lib", &working, &[], declared);
            (digest, crate::git::gitdir::probes_on_this_thread() - before)
        };
        let (_, declared_probes) = probes(&declared);
        let (embedded, embedded_probes) = probes(&[]);
        // The parent's `.git` is found once a refresh, for the index's stamp the digest hashes
        // (history.files-tab reads that stamp too: no probe of its own); an embedded
        // repository's `.git` by the digest.
        let before = crate::git::gitdir::probes_on_this_thread();
        let _ = index_stamp(&dir);
        assert_eq!(crate::git::gitdir::probes_on_this_thread() - before, 2);
        assert_eq!(declared_probes, 0);
        assert_eq!(embedded_probes, 2);

        let (declared_digest, _) = probes(&declared);
        let submodules = submodule_digest(&dir, &declared, &[], &working, &[]);
        std::fs::write(
            dir.join("lib/.git/refs/heads/main"),
            "3333333333333333333333333333333333333333\n\n",
        )
        .unwrap();
        assert_ne!(probes(&[]).0, embedded, "an embedded one's commit");
        assert_eq!(probes(&declared).0, declared_digest);
        assert_ne!(
            submodule_digest(&dir, &declared, &[], &working, &[]),
            submodules,
            "a declared one's commit"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
