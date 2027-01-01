//! What a refresh could not read is said, never shown as empty (plan by roots, R2): the part of
//! [`RepoState`] that failed is listed in [`RepoState::unread`] with the reason, the window goes on
//! showing it as it was last read ([`RepoState::keep_what_was_read`]), and what acts on it refuses
//! ([`RepoState::not_read`]). `tests/unread_reads.rs` fails for a read that turns its error into an
//! empty answer.

use crate::error::{AppError, AppResult};
use crate::git::exec::git_exec;
use crate::git::parse::*;
use crate::git::{head, inproc_state};
use crate::repo::{LeftOut, WorkingSnapshot, read_or, read_or_git, refs_with_git_and_left_out};
use crate::types::*;
use std::mem::take;

/// Why a read failed, in git's own words: without the "Git error: " it is shown with elsewhere.
pub(crate) fn why_of(error: AppError) -> String {
    let said = match error {
        AppError::GitError(message) => message,
        other => other.to_string(),
    };
    said.trim().to_string()
}

/// How [`RepoState::not_read`] starts.
pub const NOT_NOW: &str = "Not now: ";

/// The references of the window's lists, and the ones git leaves out of them because it can't read
/// them, with why.
#[derive(Default)]
pub(crate) struct ReadRefs {
    pub refs: ParsedRefs,
    pub left_out: Vec<LeftOut>,
}

pub(crate) fn refs(root: &str) -> Result<ReadRefs, String> {
    let format = format!("--format={REF_FORMAT}");
    let mut left_out = Vec::new();
    let out = read_or(root, inproc_state::refs_output, &format, || {
        let (out, names) = refs_with_git_and_left_out(root)?;
        left_out = names;
        Ok(out)
    })
    .map_err(why_of)?;
    Ok(ReadRefs {
        refs: parse_refs(&out),
        left_out,
    })
}

pub(crate) fn stashes(root: &str) -> Result<Vec<Stash>, String> {
    // Again after a moment: git fails when another one drops a stash between two looks of its own.
    read_stashes(root).or_else(|_| {
        std::thread::sleep(std::time::Duration::from_millis(50));
        read_stashes(root)
    })
}

fn read_stashes(root: &str) -> Result<Vec<Stash>, String> {
    let format = format!("--format={STASH_FORMAT}");
    let mut asked_git = false;
    let out = read_or(root, inproc_state::stash_output, "stash list", || {
        asked_git = true;
        git_exec(root, &["stash", "list", "-z", &format])
    })
    .map_err(why_of)?;
    // git lists none, and says nothing, when the file of `refs/stash` is damaged.
    if asked_git
        && out.is_empty()
        && let Some(why) = head::reference_damaged(root, "refs/stash")
    {
        return Err(why);
    }
    let listed = parse_stashes(&out);
    let first = listed.first().map(|stash| stash.hash.as_str());
    match head::stash_list_lost(root, first) {
        Some(why) => Err(why),
        None => Ok(listed),
    }
}

pub(crate) fn remotes(root: &str) -> Result<(Vec<String>, Vec<RemoteDetail>), String> {
    let listed =
        read_or_git(root, inproc_state::remote_v_output, &["remote", "-v"]).map_err(why_of)?;
    let details = parse_remotes_v(&listed);
    if !details.is_empty() {
        return Ok((details.iter().map(|r| r.name.clone()).collect(), details));
    }
    let names = read_or_git(root, inproc_state::remote_output, &["remote"]).map_err(why_of)?;
    Ok((parse_remotes(&names), details))
}

/// The status, as git writes it, and what it says, with the files ignored only here.
pub(crate) fn changes(root: &str) -> Result<(String, WorkingState), String> {
    let status = crate::repo::working_status(root).map_err(|error| {
        let why = why_of(error);
        // git may name an object that never was, read from half an index.
        match index_damaged(root) {
            Some(damage) if !why.starts_with(&damage) => format!("{damage}\n{why}"),
            _ => why,
        }
    })?;
    let mut working = parse_status(&status);
    working.git_view_out_of_date = crate::git::status_choice::git_view_out_of_date(root);
    for file in crate::ops::list_locally_ignored_files(root).map_err(why_of)? {
        match file.kind {
            LocalIgnoreKind::AssumeUnchanged => working.assume_unchanged.push(file.path),
            LocalIgnoreKind::SkipWorktree => working.skip_worktree.push(file.path),
        }
    }
    Ok((status, working))
}

/// What is wrong with the index file and the way out, when it is certain that it is damaged: it can be
/// read, and what it holds does not have the checksum at its end. git does not look at that: from
/// half an index it lists files that never were, or names an object that is not there. `None` for a
/// file that can't be opened, which may be sound, and where the checksum is not written
/// (`index.skipHash`) or not SHA-1. Reads the whole file: only after a status failed.
pub(crate) fn index_damaged(root: &str) -> Option<String> {
    let dirs = crate::git::gitdir::resolve_git_dirs(std::path::Path::new(root))?;
    let config = crate::git::gitdir::state_bytes(&dirs.common_dir.join("config")).ok()?;
    let config = String::from_utf8_lossy(&config).to_ascii_lowercase();
    if config.contains("objectformat") {
        return None;
    }
    let file = dirs.git_dir.join("index");
    let bytes = crate::git::gitdir::regular_bytes(&file).ok()?;
    let whole = bytes.starts_with(b"DIRC") && bytes.len() >= 32;
    if whole {
        let (held, end) = bytes.split_at(bytes.len() - 20);
        let mut hasher = gix::hash::hasher(gix::hash::Kind::Sha1);
        hasher.update(held);
        let sum = hasher.try_finalize().ok()?;
        if end.iter().all(|byte| *byte == 0) || sum.as_slice() == end {
            return None;
        }
    }
    let file = crate::git::discover::simplify_verbatim_path(file);
    let file = file.display();
    let operation = crate::git::gitdir::detect_operation(std::path::Path::new(root));
    Some(match operation {
        None => format!(
            "the index, '{file}', is damaged. Move it away and run git reset: nothing in the files \
             changes, and what was staged is to be staged again."
        ),
        // `git reset` would end the operation.
        Some(kind) => {
            // Else the files left out are listed as deleted.
            let sparse = crate::ops::config_bool(root, "core.sparseCheckout") == Some(true);
            let then = match sparse {
                // It may take their folders away, with what git ignores in them.
                true => {
                    ", then git sparse-checkout reapply, which may delete the folders left out with \
                     the ignored files in them: nothing else"
                }
                false => ": nothing",
            };
            format!(
                "the index, '{file}', is damaged. Move it away and run git read-tree HEAD{then} \
                 in the files changes, and the {kind} stays in progress. What was staged is to be staged \
                 again, and the files that were in conflict looked at again: no list says any more which \
                 they are."
            )
        }
    })
}

/// `git config --get-regexp` of the settings the window shows; none of them set is an answer.
pub(crate) fn settings(root: &str) -> Result<String, String> {
    let read = read_or_git(
        root,
        inproc_state::identity_output,
        &["config", "--get-regexp", IDENTITY_CONFIG_PATTERN],
    );
    read.or_else(none_found).map_err(why_of)
}

/// git's exit code 1 with not a word is "nothing found", for `git config --get`.
pub(crate) fn none_found(error: AppError) -> AppResult<String> {
    match error {
        AppError::GitError(said) if said.trim() == "git config exited with status 1" => {
            Ok(String::new())
        }
        error => Err(error),
    }
}

/// `part` as it was read; what an empty one is, and its reason in `unread`, when it was not.
pub(crate) fn or_unread<T: Default>(
    read: Result<T, String>,
    part: RepoPart,
    unread: &mut Vec<UnreadPart>,
) -> T {
    read.unwrap_or_else(|why| {
        log::warn!("{} not read: {why}", part.name());
        if !unread.iter().any(|known| known.part == part) {
            unread.push(UnreadPart::whole(part, why));
        }
        T::default()
    })
}

impl UnreadPart {
    pub(crate) fn whole(part: RepoPart, why: impl Into<String>) -> Self {
        Self {
            part,
            why: why.into(),
            only: Vec::new(),
            kept: false,
        }
    }

    /// The history, read but for what comes before `commit`, which is missing.
    pub(crate) fn cut_short(why: String, commit: String) -> Self {
        Self {
            only: vec![commit],
            ..Self::whole(RepoPart::History, why)
        }
    }
}

impl RepoState {
    /// Why `part` could not be read, the last time it was tried: the whole of it, not a branch or two
    /// git leaves out ([`UnreadPart::only`]).
    pub fn unread(&self, part: RepoPart) -> Option<&UnreadPart> {
        self.unread
            .iter()
            .find(|unread| unread.part == part && unread.only.is_empty())
    }

    /// Whether the branch or tag `full` (`refs/heads/x`), missing here, may be there all the same: the
    /// lists can't be read (as shown they may have been read without it), or git leaves it out as it
    /// can't read it.
    pub fn may_be_unread(&self, full: &str) -> bool {
        let checked_out = || {
            let branch = self.branch.as_deref();
            branch.is_some_and(|branch| full.strip_prefix("refs/heads/") == Some(branch))
        };
        self.unread(RepoPart::Branches).is_some()
            || self.unread.iter().any(|u| u.only.iter().any(|n| n == full))
            || (self.unread(RepoPart::Commit).is_some() && checked_out())
    }

    /// Why an action that goes by `parts` does not run now, when one of them could not be read: said
    /// where the action is off, or in place of running it.
    pub fn not_read(&self, parts: &[RepoPart]) -> Option<String> {
        let unread = parts.iter().find_map(|part| self.unread(*part))?;
        let why = unread.why.lines().next().unwrap_or_default();
        Some(format!(
            "{NOT_NOW}{} can't be read ({})",
            unread.part.name(),
            why.trim_end_matches('.')
        ))
    }

    /// Puts in this state, just read, what `before` had of each part that could not be read, and marks
    /// it as shown from before. Moved, not copied: `before` is the state this one replaces.
    /// Nothing of another repository, nor the history of another search or scope.
    pub fn keep_what_was_read(&mut self, before: &mut RepoState) {
        if self.unread.is_empty() || before.root != self.root {
            return;
        }
        let mut unread = take(&mut self.unread);
        for entry in &mut unread {
            // Never read there either: what it shows is no more than what this read found.
            let never = |part| {
                (before.unread.iter())
                    .any(|old| old.part == part && old.only.is_empty() && !old.kept)
            };
            if entry.part == RepoPart::History && !entry.only.is_empty() {
                continue;
            }
            if !entry.only.is_empty() {
                entry.kept = self.keep_the_branches(&entry.only, before);
                continue;
            }
            if never(entry.part) {
                continue;
            }
            entry.kept = match entry.part {
                RepoPart::Commit => {
                    // Another branch checked out since: its commit is not the one of before.
                    let same = self.branch.is_none() || self.branch == before.branch;
                    if same {
                        self.head = before.head.clone();
                        self.branch = before.branch.clone();
                    }
                    // git leaves the branch out of the list too.
                    if let Some(branch) = &self.branch {
                        self.keep_the_branches(&[format!("refs/heads/{branch}")], before);
                    }
                    // Nor does its list of worktrees know what this one has checked out.
                    if same && !before.worktrees.is_empty() {
                        self.worktrees = take(&mut before.worktrees);
                    }
                    same
                }
                RepoPart::Branches => {
                    self.branches = take(&mut before.branches);
                    self.remote_branches = take(&mut before.remote_branches);
                    self.tags = take(&mut before.tags);
                    self.refs_on_no_commit = take(&mut before.refs_on_no_commit);
                    self.remote_only_tags = take(&mut before.remote_only_tags);
                    self.tags_on_remotes = take(&mut before.tags_on_remotes);
                    self.remote_tag_lists_read = take(&mut before.remote_tag_lists_read);
                    self.unlisted_tips = take(&mut before.unlisted_tips);
                    self.cuts = before.cuts;
                    self.rewritten_here = before.rewritten_here.take();
                    // Kept in references too.
                    if self.bisect.is_none() {
                        self.bisect = before.bisect.take();
                    }
                    true
                }
                RepoPart::History => {
                    // With something else hidden meanwhile the rows last read are better than none;
                    // not under a solo, nor from a commit down, which would call its own the
                    // commits of other branches. Nor when one is left, whose commits are not the
                    // whole history.
                    let part = |scope: &Option<Scope>| {
                        matches!(scope, Some(Scope::Refs { .. } | Scope::From { .. }))
                    };
                    let alone = part(&self.scope) || part(&before.scope);
                    let same = self.filter == before.filter
                        && (!alone || self.scope == before.scope)
                        && self.first_parent == before.first_parent;
                    if same {
                        self.rows = take(&mut before.rows);
                        self.history = before.history.take();
                        // Without its place the next page would be asked for with the whole history,
                        // which can't be read.
                        self.has_more = before.has_more && self.history.is_some();
                        if before.has_more && !self.has_more {
                            // They do not end there: read again as soon as they can be.
                            self.rows.cut_short();
                        }
                        self.search = before.search.take();
                    }
                    same
                }
                RepoPart::Changes => {
                    self.working = take(&mut before.working);
                    self.changes = before.changes;
                    self.conflict_files = take(&mut before.conflict_files);
                    self.stash_applied = before.stash_applied.take();
                    if self.operation == before.operation {
                        self.operation_detail = before.operation_detail.take();
                    }
                    // Read beside the list of changes, which says which of them moved.
                    self.submodules = take(&mut before.submodules);
                    true
                }
                RepoPart::Operation => {
                    self.operation = before.operation.take();
                    self.operation_detail = before.operation_detail.take();
                    self.bisect = before.bisect.take();
                    true
                }
                RepoPart::Stashes => {
                    self.stashes = take(&mut before.stashes);
                    true
                }
                RepoPart::Worktrees => {
                    // Taken already with the commit checked out.
                    if self.worktrees.is_empty() {
                        self.worktrees = take(&mut before.worktrees);
                    }
                    true
                }
                RepoPart::Submodules => {
                    // Taken already with the changes.
                    if self.submodules.is_empty() {
                        self.submodules = take(&mut before.submodules);
                    }
                    true
                }
                RepoPart::Remotes => {
                    self.remotes = take(&mut before.remotes);
                    self.remote_details = take(&mut before.remote_details);
                    true
                }
                RepoPart::Settings => {
                    self.identity = before.identity.clone();
                    self.hooks = before.hooks.clone();
                    self.mailmap = before.mailmap.clone();
                    true
                }
            };
        }
        self.unread = unread;
    }

    /// Applies a working-tree refresh, keeping history, refs and the commit rows; and what was shown of
    /// the changes and of the operation when they could not be read ([`WorkingSnapshot::unread`]).
    pub fn apply_working(&mut self, snapshot: WorkingSnapshot) {
        let read = |part| !snapshot.unread.iter().any(|unread| unread.part == part);
        let (changes, operation) = (read(RepoPart::Changes), read(RepoPart::Operation));
        if operation && (changes || self.operation != snapshot.operation) {
            self.operation_detail = snapshot.operation_detail;
        }
        if operation {
            self.operation = snapshot.operation;
        }
        if changes {
            self.working = snapshot.working;
            self.changes = snapshot.changes;
            self.conflict_files = snapshot.conflict_files;
            self.stash_applied = snapshot.stash_applied;
        }
        let submodules = snapshot.submodules.is_some();
        if let Some(submodules) = snapshot.submodules {
            self.submodules = submodules;
        }
        let worktrees = snapshot.worktrees.is_some();
        if let Some(worktrees) = snapshot.worktrees {
            self.worktrees = worktrees;
        }
        self.changes_set_aside = snapshot.changes_set_aside;
        for mut unread in snapshot.unread {
            // Never read since the repository was opened: there is nothing to keep.
            unread.kept = self.unread(unread.part).is_none_or(|known| known.kept);
            self.unread.retain(|known| known.part != unread.part);
            self.unread.push(unread);
        }
        self.unread.retain(|unread| match unread.part {
            RepoPart::Changes => !changes,
            RepoPart::Operation => !operation,
            RepoPart::Submodules => !submodules,
            RepoPart::Worktrees => !worktrees,
            _ => true,
        });
        self.unread.sort_by_key(|unread| unread.part);
    }

    /// The branches of `before` git no longer lists because it can't read them (`names`), back in the
    /// lists: whether any was.
    fn keep_the_branches(&mut self, names: &[String], before: &RepoState) -> bool {
        let mut kept = false;
        for name in names {
            if let Some(name) = name.strip_prefix("refs/heads/") {
                if let Some(old) = before.branches.iter().find(|b| b.name == name)
                    && !self.branches.iter().any(|b| b.name == name)
                {
                    self.branches.push(old.clone());
                    kept = true;
                }
                continue;
            }
            let (short, now, then) = if let Some(name) = name.strip_prefix("refs/remotes/") {
                (name, &mut self.remote_branches, &before.remote_branches)
            } else if let Some(name) = name.strip_prefix("refs/tags/") {
                (name, &mut self.tags, &before.tags)
            } else {
                continue;
            };
            if let Some(old) = then.iter().find(|r| r.name == short)
                && !now.iter().any(|r| r.name == short)
            {
                now.push(old.clone());
                (self.refs_on_no_commit).extend(before.on_no_commit(name).cloned());
                kept = true;
            }
        }
        kept
    }
}
