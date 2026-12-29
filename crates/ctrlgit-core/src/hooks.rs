//! The repository's hooks as the user meets them: which ones git runs here
//! ([`active_hooks`], read with the repository's state, never per frame), which ones each
//! operation runs ([`hooks_run_by`], one table, from githooks(5) and checked against git), and
//! which one most likely stopped an operation that failed ([`hook_stop`]), so the window can say
//! so where the user is looking and offer the way on: skipping the hooks this once, or opening
//! the folder they live in. CtrlGit never deletes, renames or edits a hook: they belong to the
//! repository.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// What installed a hook, when its file says so: the folder the user edits, and the name the
/// window gives it ("the 'commit-msg' hook (husky)").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HookManager {
    Husky,
    Lefthook,
    /// The pre-commit framework (pre-commit.com).
    PreCommit,
    GitLfs,
}

impl HookManager {
    pub fn label(self) -> &'static str {
        match self {
            Self::Husky => "husky",
            Self::Lefthook => "lefthook",
            Self::PreCommit => "pre-commit framework",
            Self::GitLfs => "Git LFS",
        }
    }
}

/// A hook git runs in this repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveHook {
    /// Its name in githooks(5): `pre-commit`, `commit-msg`, ...
    pub name: String,
    /// The file to read or edit: the hook itself, or for husky 9 the script in `.husky/` its
    /// stub runs.
    pub path: String,
    pub manager: Option<HookManager>,
}

/// The hooks git runs in a repository, and the folder they are kept in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoHooks {
    /// By name.
    pub hooks: Vec<ActiveHook>,
    /// The folder *Open Hooks Folder* opens: `core.hooksPath`, `.husky` for husky 9 (whose
    /// `core.hooksPath` is `.husky/_`, stubs the user never edits), or `.git/hooks`.
    pub folder: Option<String>,
}

impl RepoHooks {
    pub fn is_empty(&self) -> bool {
        self.hooks.is_empty()
    }

    pub fn get(&self, name: &str) -> Option<&ActiveHook> {
        self.hooks.iter().find(|hook| hook.name == name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// The hooks of `operation` that git runs here, in the order git runs them.
    pub fn run_by(&self, operation: HookedOperation) -> Vec<&ActiveHook> {
        hooks_run_by(operation)
            .iter()
            .filter_map(|name| self.get(name))
            .collect()
    }

    /// The manager all of `hooks` have, if they have one.
    fn manager_of(hooks: &[&ActiveHook]) -> Option<HookManager> {
        let first = hooks.first()?.manager?;
        hooks
            .iter()
            .all(|hook| hook.manager == Some(first))
            .then_some(first)
    }
}

/// What CtrlGit asks git to do, as far as hooks go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HookedOperation {
    /// `git commit` (the commit box, a cherry-pick, revert or merge finished by a commit).
    Commit,
    /// `git merge` that makes a merge commit (also `git pull` that merges).
    Merge,
    /// A rebase started: `git rebase`, the interactive rebase, `git pull --rebase`.
    RebaseStart,
    /// `git rebase --continue`.
    RebaseContinue,
    /// `git cherry-pick` or `git revert` replaying commits.
    Replay,
    /// `git cherry-pick --continue`, `git revert --continue`, `git merge --continue`: git
    /// commits the stopped step with `git commit`.
    ReplayContinue,
    /// `git am` and `git am --continue`.
    Am,
    /// `git push`.
    Push,
    /// `git checkout` / `git switch`.
    Checkout,
    /// `git pull`: a merge or a rebase, as configured.
    Pull,
}

impl HookedOperation {
    pub const ALL: [Self; 10] = [
        Self::Commit,
        Self::Merge,
        Self::RebaseStart,
        Self::RebaseContinue,
        Self::Replay,
        Self::ReplayContinue,
        Self::Am,
        Self::Push,
        Self::Checkout,
        Self::Pull,
    ];

    /// The operation that continues the one in progress (`detect_operation`'s kind).
    pub fn continuing(kind: &str) -> Option<Self> {
        match kind {
            "rebase" => Some(Self::RebaseContinue),
            "cherry-pick" | "revert" | "merge" => Some(Self::ReplayContinue),
            "am" => Some(Self::Am),
            _ => None,
        }
    }
}

/// The hooks git runs for `operation` that can stop it, in the order git runs them
/// (githooks(5); each row checked with git 2.56, `tests/test_hooks.rs`). Hooks that run after
/// the work is done (`post-commit`, `post-merge`, `post-rewrite`) stop nothing and are not
/// listed; `post-checkout` is, because its exit code becomes the checkout's, after HEAD moved.
///
/// | Operation | Hooks |
/// |---|---|
/// | commit | pre-commit, prepare-commit-msg, commit-msg |
/// | merge (with a commit) | pre-merge-commit, prepare-commit-msg, commit-msg |
/// | rebase start | pre-rebase, then prepare-commit-msg for each commit |
/// | rebase continue | prepare-commit-msg (`pre-commit` and `commit-msg` do not run, even with staged changes) |
/// | cherry-pick, revert | prepare-commit-msg |
/// | continue of cherry-pick, revert, merge | pre-commit, prepare-commit-msg, commit-msg |
/// | am | applypatch-msg, pre-applypatch |
/// | push | pre-push |
/// | checkout, switch | post-checkout (after the checkout) |
/// | pull | those of the merge, or those of the rebase |
///
/// A commit reworded in an interactive rebase also runs `pre-commit` and `commit-msg`; git then
/// stops as at an *edit* step, with nothing to tell the two apart, so they are not listed.
pub fn hooks_run_by(operation: HookedOperation) -> &'static [&'static str] {
    use HookedOperation::*;
    match operation {
        Commit | ReplayContinue => &["pre-commit", "prepare-commit-msg", "commit-msg"],
        Merge => &["pre-merge-commit", "prepare-commit-msg", "commit-msg"],
        RebaseStart => &["pre-rebase", "prepare-commit-msg"],
        RebaseContinue => &["prepare-commit-msg"],
        Replay => &["prepare-commit-msg"],
        Am => &["applypatch-msg", "pre-applypatch"],
        Push => &["pre-push"],
        Checkout => &["post-checkout"],
        Pull => &[
            "pre-merge-commit",
            "pre-rebase",
            "prepare-commit-msg",
            "commit-msg",
        ],
    }
}

/// A hook that most likely stopped an operation: which one (or which ones, when git does not
/// say and several could have), and the last lines it printed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookStop {
    pub operation: HookedOperation,
    /// One name when known; else every hook of the operation that runs here.
    pub hooks: Vec<String>,
    pub manager: Option<HookManager>,
    /// The last lines of what the hook printed (the whole output is in the Git Console).
    pub tail: Vec<String>,
}

impl HookStop {
    /// "The 'commit-msg' hook (husky)", "The 'pre-commit' or 'commit-msg' hook".
    pub fn who(&self) -> String {
        let names = match self.hooks.as_slice() {
            [one] => format!("'{one}'"),
            [rest @ .., last] => format!(
                "{} or '{last}'",
                rest.iter()
                    .map(|name| format!("'{name}'"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            [] => String::new(),
        };
        match self.manager {
            Some(manager) => format!("The {names} hook ({})", manager.label()),
            None => format!("The {names} hook"),
        }
    }

    /// Whether skipping `prepare-commit-msg` is needed: `--no-verify` skips only `pre-commit`
    /// and `commit-msg` (and `pre-merge-commit`, `pre-push`, `pre-applypatch`).
    pub fn needs_all_hooks_off(&self) -> bool {
        self.hooks
            .iter()
            .any(|name| !matches!(name.as_str(), "pre-commit" | "commit-msg" | "pre-push"))
    }
}

/// What, in an error, means something else than a hook stopped the operation: a lock, the
/// identity, the signature, a conflict, the network, a refused push, files in the way. Checked
/// after git's own words naming a hook, which win. Never a bare `fatal:`: a hook that runs git
/// prints git's errors too (`fatal: ref HEAD is not a symbolic ref` from a hook that reads the
/// branch name on a rebase's detached HEAD).
const OTHER_CAUSES: &[&str] = &[
    ".lock': File exists",
    "index.lock",
    "Please tell me who you are",
    "empty ident name",
    "unable to auto-detect email address",
    "gpg failed to sign",
    "error: gpg",
    "failed to write commit object",
    "CONFLICT (",
    "Merge conflict in",
    "Recorded preimage",
    // A replay that stopped at a conflict (a hook that stopped one is named by git first).
    "error: could not apply ",
    "nothing to commit",
    "nothing added to commit",
    "no changes added to commit",
    "is now empty",
    "would be overwritten",
    "untracked working tree files",
    "Your local changes",
    "[rejected]",
    "[remote rejected]",
    "non-fast-forward",
    "Could not read from remote repository",
    "Authentication failed",
    "Could not resolve host",
    "unable to access",
    "Permission denied (publickey",
    "could not read Username",
    "unmerged files",
    "cannot do a partial commit",
    "cannot amend",
    "empty commit message",
    "Patch failed at",
    "patch does not apply",
    "You have unstaged changes",
    "cannot rebase:",
    "invalid upstream",
    "Not possible to fast-forward",
    "no tracking information",
    "unrelated histories",
    "not something we can merge",
    "bad revision",
    "is a merge but no -m option",
    // A push of a ref that isn't there (a tag deleted meanwhile): refused before `pre-push`.
    "does not match any",
    "src refspec",
    // A submodule's own push failed first: its hook, never this repository's.
    crate::ops::SUBMODULE_PUSH_FAILED,
    // Git LFS refused files someone else locked (`git lfs pre-push` passing judgement on locks
    // is the lock's doing, said as such).
    "Cannot update locked files",
    HEAD_MOVED_BEFORE_REWORD,
];

/// Why the last commit's reword asked from its dialog did not run: another commit or checkout
/// came first. Nothing ran, so no hook is named for it.
pub const HEAD_MOVED_BEFORE_REWORD: &str = "the last commit changed since the dialog opened (a commit or a checkout elsewhere), and nothing was reworded: open it again.";

/// The hook that most likely stopped `operation`, which failed with `error`: one git named
/// (`'prepare-commit-msg' hook failed`, `The pre-rebase hook refused`), else the hooks of the
/// operation that run here, when the error has no other known cause. `None` when no such hook
/// exists here, or there are conflicts (`conflicts`): those stop an operation without a hook.
pub fn hook_stop(
    operation: HookedOperation,
    error: &str,
    hooks: &RepoHooks,
    conflicts: bool,
) -> Option<HookStop> {
    // Stopped by the user's Cancel while a hook ran: the user's doing (code review of
    // 2026-11-25, M6).
    if conflicts || hooks.is_empty() || crate::git::exec::is_cancelled(error) {
        return None;
    }
    let named = named_hook(error).and_then(|name| hooks.get(&name));
    let stopped: Vec<&ActiveHook> = match named {
        Some(hook) => vec![hook],
        None => {
            if OTHER_CAUSES.iter().any(|cause| error.contains(cause)) {
                return None;
            }
            // Only the hooks git left a trace of: an error of git's own is never put on them.
            let candidates: Vec<&ActiveHook> = hooks
                .run_by(operation)
                .into_iter()
                .filter(|hook| leaves_a_trace(operation, &hook.name, error))
                .collect();
            // When git doesn't say which, the hook often does (`husky - commit-msg script
            // failed`): one of them named in the output is the one.
            let said: Vec<&ActiveHook> = candidates
                .iter()
                .copied()
                .filter(|hook| names_hook(error, &hook.name))
                .collect();
            if said.len() == 1 { said } else { candidates }
        }
    };
    if stopped.is_empty() {
        return None;
    }
    let names: Vec<String> = stopped.iter().map(|hook| hook.name.clone()).collect();
    Some(HookStop {
        operation,
        tail: output_tail(own_output(error, &names), 3),
        hooks: names,
        manager: RepoHooks::manager_of(&stopped),
    })
}

/// What the hooks in `hooks` printed in `error`: the output from where the step they stopped
/// began. A rebase prints `Rebasing (2/3)` before each step, so what came before the last one is
/// the steps before, such as a `post-checkout` hook that ran as the rebase checked out its base. A hook
/// manager says when another hook of its failed (`husky - post-checkout script failed (code 1)`):
/// that hook's output ends there.
fn own_output<'a>(error: &'a str, hooks: &[String]) -> &'a str {
    let mut from = 0;
    if let Some(at) = error.rfind("Rebasing (") {
        // The progress is written over itself: the step's output follows its `\r` or its line.
        let rest = &error[at..];
        from = at + rest.find(['\r', '\n']).map_or(rest.len(), |end| end + 1);
    }
    let mut start = 0;
    for line in error.split_inclusive('\n') {
        let end = start + line.len();
        if start >= from
            && let Some(other) = failed_hook_named(line)
            && !hooks.contains(&other)
        {
            from = end;
        }
        start = end;
    }
    &error[from.min(error.len())..]
}

/// The hook a line says failed, only as husky and git say it: `husky - post-checkout script
/// failed (code 1)` (husky 9), `husky - post-checkout hook exited with code 1 (error)` (husky 8),
/// `husky > pre-commit hook failed (add --no-verify to bypass)` (husky 4), `error:
/// 'prepare-commit-msg' hook failed`. A hook's own words ("the lockfile
/// update script failed") are never taken for another hook's failure.
fn failed_hook_named(line: &str) -> Option<String> {
    let line = strip_ansi(line);
    let line = line.trim();
    let (name, _) = [
        ("husky - ", " script failed"),
        ("husky - ", " hook exited with code "),
        ("husky > ", " hook failed"),
        ("error: '", "' hook failed"),
    ]
    .iter()
    .find_map(|(before, after)| line.strip_prefix(before)?.split_once(after))?;
    crate::trust::HOOK_NAMES
        .contains(&name)
        .then(|| name.to_string())
}

/// Whether `error` is what git leaves when its hook `hook` refused `operation` without git naming
/// it (checked with git 2.56): a commit's hooks leave only their own output; a merge's, `Not
/// committing merge`; a rebase continued, `could not commit staged changes`; a reword's amend,
/// its `exec` line failed ([`reword_failed`]); `pre-push`, `failed
/// to push some refs` with no ref the remote refused; `post-checkout`, a checkout done. A rebase
/// start, a cherry-pick and a revert have git name the hook itself ([`named_hook`]).
fn leaves_a_trace(operation: HookedOperation, hook: &str, error: &str) -> bool {
    use HookedOperation::*;
    match (operation, hook) {
        (Commit | ReplayContinue | Am, _) => true,
        (Merge | Pull, "pre-merge-commit" | "prepare-commit-msg" | "commit-msg") => {
            error.contains("Not committing merge")
        }
        (RebaseContinue, "prepare-commit-msg") => {
            error.contains("could not commit staged changes") || reword_failed(error)
        }
        (RebaseStart, "prepare-commit-msg") => reword_failed(error),
        (Push, "pre-push") => error.contains("failed to push some refs") && !error.contains("! ["),
        (Checkout, "post-checkout") => checked_out(error),
        _ => false,
    }
}

/// Whether `error` is a rebase stopped at the `exec` line of a reword of CtrlGit's
/// (`warning: execution failed: git commit --amend … --no-verify -F …`): with `--no-verify`, only
/// `prepare-commit-msg` can make that amend fail, and git does not name it.
fn reword_failed(error: &str) -> bool {
    [
        crate::interactive_rebase::REWORD_EXEC,
        crate::interactive_rebase::REWORD_EXEC_BEFORE,
    ]
    .iter()
    .any(|command| error.contains(&format!("execution failed: {command}")))
}

/// The hook git names in `error`: `error: 'prepare-commit-msg' hook failed` (the sequencer),
/// `The pre-rebase hook refused to rebase.`.
fn named_hook(error: &str) -> Option<String> {
    for line in error.lines() {
        let line = line.trim();
        if let Some(rest) = line.split("error: '").nth(1)
            && let Some((name, after)) = rest.split_once('\'')
            && after.trim_start().starts_with("hook failed")
        {
            return Some(name.to_string());
        }
        if let Some(rest) = line.split("The ").nth(1)
            && let Some((name, after)) = rest.split_once(' ')
            && after.starts_with("hook refused")
        {
            return Some(name.trim_matches('\'').to_string());
        }
    }
    None
}

/// Whether `text` has the hook `name` as a word of its own: `commit-msg` is not named in
/// `prepare-commit-msg`.
fn names_hook(text: &str, name: &str) -> bool {
    let part_of_a_name = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(part_of_a_name) && !after.is_some_and(part_of_a_name)
    })
}

/// Whether git's output says the checkout happened: what `checkout` / `switch` print once HEAD
/// moved, before `post-checkout` runs.
pub(crate) fn checked_out(output: &str) -> bool {
    [
        "Switched to branch '",
        "Switched to a new branch '",
        "Switched and reset to branch '",
        "Note: switching to '",
        "HEAD is now at ",
        "Already on '",
    ]
    .iter()
    .any(|said| output.contains(said))
}

/// The last `lines` lines of what a hook printed in `error`, without git's own lines (`error:`,
/// `hint:`, the progress of a rebase), the prefixes CtrlGit adds, and terminal colours.
pub fn output_tail(error: &str, lines: usize) -> Vec<String> {
    let clean = strip_ansi(error);
    let mut kept: Vec<String> = clean
        .lines()
        // A rebase's progress is written over itself with `\r`: its last state.
        .map(|line| line.rsplit('\r').next().unwrap_or(line).trim_end())
        .enumerate()
        .map(|(at, line)| {
            let mut line = line;
            for prefix in ["Git error: ", "Error: "] {
                line = line.strip_prefix(prefix).unwrap_or(line);
            }
            // "Continue rebase failed: Git error: <first line>", "Failed to push tag 'v1':
            // Git error: <first line>": CtrlGit's sentence before git's, on the first line
            // only; the hook's own lines are kept whole.
            if at == 0
                && let Some((_, rest)) = line.split_once(": Git error: ")
            {
                line = rest;
            }
            line.to_string()
        })
        .filter(|line| !line.trim().is_empty())
        .filter(|line| !is_gits_own_line(line))
        .collect();
    let start = kept.len().saturating_sub(lines);
    kept.drain(..start);
    for line in &mut kept {
        if line.chars().count() > 200 {
            *line = line.chars().take(199).collect::<String>() + "…";
        }
    }
    kept
}

fn is_gits_own_line(line: &str) -> bool {
    let line = line.trim_start();
    if line.starts_with("hint:") || line.starts_with("error: '") && line.ends_with("hook failed") {
        return true;
    }
    // What `git cherry-pick` and `git revert` add as they give up (`die("%s failed")`; 2.39 to
    // 2.45 at least, not 2.56), after the hook's own lines: the panel's title says it already,
    // and it took one of the hook's three lines (review before 0.32.0, minor 26).
    if matches!(
        line.trim_end(),
        "fatal: cherry-pick failed" | "fatal: revert failed"
    ) {
        return true;
    }
    // A hook's own `error: Missing JIRA issue key` stays; git's lines around it go.
    [
        "error: failed to push some refs",
        "error: could not commit staged changes",
        "error: could not apply ",
        "error: The pre-rebase hook refused",
        "Rebasing (",
        "Executing: ",
        "warning: execution failed: ",
        "You can fix the problem, and then run",
        "The rebase stopped; ",
        "Could not apply ",
        "You can amend the commit now",
        "git commit --amend",
        "git rebase --continue",
        "Once you are satisfied with your changes",
        "Not committing merge",
        "Applying: ",
        "Patch failed at",
        "When you have resolved this problem",
        "If you prefer to skip this patch",
        "To restore the original branch",
        "Switched to ",
        "Already on '",
        "Note: switching to '",
        "HEAD is now at ",
        "Your branch is ",
    ]
    .iter()
    .any(|start| line.starts_with(start))
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                // Parameters, then one final byte in `@`..`~`.
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// The hooks git runs in the repository at `root`, with `core.hooksPath` read here (one `git
/// config`, or in process). For the state's refresh, which has the setting already, see
/// [`active_hooks_with`].
pub fn active_hooks(root: &str) -> RepoHooks {
    let hooks_path = crate::git::exec::git_exec(root, &["config", "--get", "core.hooksPath"])
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    active_hooks_with(root, &hooks_path)
}

/// Whether git may run `hook` (any, with `None`) in the repository at `root`: one of its hooks folder,
/// or one set in the settings (`hook.<name>.event`), turned off or not. Two reads of the settings at
/// most: asked only once a command was cancelled or failed.
pub(crate) fn may_run(root: &str, hook: Option<&str>) -> bool {
    let folder = active_hooks(root);
    if hook.map_or(!folder.is_empty(), |hook| folder.has(hook)) {
        return true;
    }
    let set = ["config", "--get-regexp", r"^hook\..*\.event$"];
    crate::git::exec::git_exec(root, &set).is_ok_and(|set| {
        set.lines()
            .filter_map(|line| line.split_whitespace().last())
            .any(|event| hook.is_none_or(|hook| hook == event))
    })
}

/// The hooks git runs in the repository at `root` whose `core.hooksPath` is `hooks_path` (empty
/// when unset): one look at the hooks folder, and a read of a hook's file only when it is new
/// or changed (to name what installed it). Runs no git.
pub fn active_hooks_with(root: &str, hooks_path: &str) -> RepoHooks {
    let root_path = Path::new(root);
    let hooks_path = hooks_path.trim();
    let dir = if hooks_path.is_empty() {
        match crate::git::gitdir::resolve_git_dirs(root_path) {
            Some(dirs) => dirs.common_dir.join("hooks"),
            None => return RepoHooks::default(),
        }
    } else {
        // Relative to where hooks run: the top of the working tree (githooks(5)).
        let expanded = crate::ssh::expand_home(hooks_path);
        if expanded.is_absolute() {
            expanded
        } else {
            root_path.join(expanded)
        }
    };
    // husky 9: `core.hooksPath=.husky/_`, a stub for every hook that runs `.husky/<name>`
    // when the user wrote one.
    let husky_scripts = (dir.file_name().is_some_and(|name| name == "_")
        && dir.join("h").is_file())
    .then(|| dir.parent().map(Path::to_path_buf))
    .flatten();
    let folder = husky_scripts.clone().unwrap_or_else(|| dir.clone());
    let Ok(read) = std::fs::read_dir(&dir) else {
        return RepoHooks {
            hooks: Vec::new(),
            folder: Some(shown(root_path, &folder)),
        };
    };
    let mut hooks: Vec<ActiveHook> = read
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !crate::trust::is_hook_name(&name) {
                return None;
            }
            let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
            let path = entry.path();
            // A directory with a hook's name is not run; a symlink is followed.
            let metadata = std::fs::metadata(&path).ok()?;
            if !metadata.is_file() || !crate::trust::is_executable(&path) {
                return None;
            }
            let (file, manager) = match &husky_scripts {
                Some(scripts) => {
                    let script = scripts.join(&name);
                    if !script.is_file() {
                        return None;
                    }
                    (script, Some(HookManager::Husky))
                }
                None => {
                    let manager = manager_of(&path, &metadata);
                    (path, manager)
                }
            };
            Some(ActiveHook {
                name,
                path: shown(root_path, &file),
                manager,
            })
        })
        .collect();
    hooks.sort_by(|a, b| a.name.cmp(&b.name));
    hooks.dedup_by(|a, b| a.name == b.name);
    RepoHooks {
        hooks,
        folder: Some(shown(root_path, &folder)),
    }
}

/// `path` relative to the working tree when inside it (`.husky/pre-commit`), else whole.
fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(Path::to_path_buf)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/")
}

/// The full path of a hook or folder [`RepoHooks`] shows.
pub fn hook_file(root: &str, shown: &str) -> PathBuf {
    let path = Path::new(shown);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(root).join(path)
    }
}

/// What installed a hook, by its content: read once per file, size and modification time.
type ManagerCache = HashMap<PathBuf, (u64, Option<SystemTime>, Option<HookManager>)>;
static MANAGERS: Mutex<Option<ManagerCache>> = Mutex::new(None);
/// How many hook files [`MANAGERS`] remembers before starting over.
const MANAGERS_KEPT: usize = 512;

fn manager_of(path: &Path, metadata: &std::fs::Metadata) -> Option<HookManager> {
    let key = (metadata.len(), metadata.modified().ok());
    let mut cache = MANAGERS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some((len, modified, manager)) = cache.get(path)
        && (*len, *modified) == key
    {
        return *manager;
    }
    // A hook is a short script; a larger file (a binary) is read only in part.
    let content = read_start(path, 64 * 1024);
    let manager = manager_in(&content);
    if cache.len() >= MANAGERS_KEPT {
        cache.clear();
    }
    cache.insert(path.to_path_buf(), (key.0, key.1, manager));
    manager
}

fn read_start(path: &Path, limit: u64) -> String {
    use std::io::Read;
    let mut bytes = Vec::new();
    if let Ok((file, _)) = crate::contained::open_regular(path, true) {
        let _ = file.take(limit).read_to_end(&mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn manager_in(content: &str) -> Option<HookManager> {
    if content.contains("husky") {
        Some(HookManager::Husky)
    } else if content.contains("lefthook") || content.contains("LEFTHOOK") {
        Some(HookManager::Lefthook)
    } else if content.contains("pre-commit.com") || content.contains("generated by pre-commit") {
        Some(HookManager::PreCommit)
    } else if content.contains("git lfs ") || content.contains("git-lfs") {
        Some(HookManager::GitLfs)
    } else {
        None
    }
}

/// Whether pushing without the `pre-push` hook could skip uploading Git LFS files: the hook
/// mentions Git LFS (`git lfs pre-push`, alone or among husky's commands), or the repository
/// stores files in it (`filter=lfs` in its `.gitattributes`, a folder's too), whatever runs the hook (lefthook
/// runs Git LFS's hooks by itself). A push without it would leave the remote with pointers to
/// files it doesn't have.
pub fn push_needs_lfs_upload(root: &str, hooks: &RepoHooks) -> bool {
    let Some(hook) = hooks.get("pre-push") else {
        return false;
    };
    hook.manager == Some(HookManager::GitLfs)
        || read_start(&hook_file(root, &hook.path), 64 * 1024).contains("lfs")
        || crate::ops::get_lfs_local_state(root).has_lfs_attributes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hooks(names: &[&str]) -> RepoHooks {
        RepoHooks {
            hooks: names
                .iter()
                .map(|name| ActiveHook {
                    name: name.to_string(),
                    path: format!(".git/hooks/{name}"),
                    manager: None,
                })
                .collect(),
            folder: Some(".git/hooks".to_string()),
        }
    }

    #[test]
    fn the_hook_git_names_is_the_one_that_stopped_it() {
        let error = "Continue rebase failed: Git error: Rebasing (1/2)\rHOOK SAYS NO\nerror: 'prepare-commit-msg' hook failed\nCould not apply 769d6d0... # A";
        let stop = hook_stop(
            HookedOperation::RebaseContinue,
            error,
            &hooks(&["commit-msg", "prepare-commit-msg"]),
            false,
        )
        .expect("a hook stopped it");
        assert_eq!(stop.hooks, ["prepare-commit-msg"]);
        assert_eq!(stop.tail, ["HOOK SAYS NO"]);
        assert_eq!(stop.who(), "The 'prepare-commit-msg' hook");
        let refused = "Rebase failed: Git error: NO\nerror: The pre-rebase hook refused to rebase.";
        let stop = hook_stop(
            HookedOperation::RebaseStart,
            refused,
            &hooks(&["pre-rebase"]),
            false,
        )
        .expect("pre-rebase refused it");
        assert_eq!(stop.hooks, ["pre-rebase"]);
    }

    #[test]
    fn a_hook_is_named_only_when_it_exists_and_nothing_else_explains_the_failure() {
        let error = "Commit failed: Git error: subject must reference a ticket";
        // No hooks: nothing to name.
        assert_eq!(
            hook_stop(HookedOperation::Commit, error, &RepoHooks::default(), false),
            None
        );
        // Hooks of other operations only.
        assert_eq!(
            hook_stop(HookedOperation::Commit, error, &hooks(&["pre-push"]), false),
            None
        );
        // Conflicts stop an operation without a hook.
        assert_eq!(
            hook_stop(
                HookedOperation::Commit,
                error,
                &hooks(&["commit-msg"]),
                true
            ),
            None
        );
        // A known other cause.
        for other in [
            "fatal: Unable to create '/r/.git/index.lock': File exists.",
            "*** Please tell me who you are.",
            "error: gpg failed to sign the data",
            "CONFLICT (content): Merge conflict in f",
            "! [rejected] main -> main (fetch first)",
        ] {
            assert_eq!(
                hook_stop(
                    HookedOperation::Commit,
                    other,
                    &hooks(&["pre-commit", "commit-msg"]),
                    false
                ),
                None,
                "{other}"
            );
        }
        // Two could have: both are named.
        let stop = hook_stop(
            HookedOperation::Commit,
            error,
            &hooks(&["commit-msg", "pre-commit", "pre-push"]),
            false,
        )
        .expect("a commit hook stopped it");
        assert_eq!(stop.hooks, ["pre-commit", "commit-msg"]);
        assert_eq!(stop.who(), "The 'pre-commit' or 'commit-msg' hook");
        assert!(!stop.needs_all_hooks_off());
        // The hook's own words name it ("husky - prepare-commit-msg: ..."), as a word of its
        // own: `commit-msg` is not named by `prepare-commit-msg`.
        let husky = "Continue rebase failed: Git error: husky - prepare-commit-msg: no JIRA key\nerror: could not commit staged changes.";
        let stop = hook_stop(
            HookedOperation::RebaseContinue,
            husky,
            &hooks(&["commit-msg", "prepare-commit-msg"]),
            false,
        )
        .unwrap();
        assert_eq!(stop.hooks, ["prepare-commit-msg"]);
        assert!(names_hook(
            "husky - commit-msg script failed (code 1)",
            "commit-msg"
        ));
        assert!(!names_hook("prepare-commit-msg", "commit-msg"));
        assert!(!names_hook("pre-commit-hooks", "pre-commit"));
    }

    #[test]
    fn an_error_of_gits_own_is_never_put_on_a_hook() {
        let husky = hooks(&["pre-commit", "commit-msg", "pre-push", "prepare-commit-msg"]);
        for (operation, error) in [
            (
                HookedOperation::RebaseStart,
                "error: cannot rebase: You have unstaged changes.",
            ),
            (
                HookedOperation::RebaseStart,
                "fatal: invalid upstream 'nope'",
            ),
            (
                HookedOperation::Pull,
                "hint: Diverging branches\nfatal: Not possible to fast-forward, aborting.",
            ),
            (
                HookedOperation::Pull,
                "There is no tracking information for the current branch.",
            ),
            (
                HookedOperation::Merge,
                "fatal: refusing to merge unrelated histories",
            ),
            (HookedOperation::Replay, "fatal: bad revision 'nope'"),
            (
                HookedOperation::Push,
                "error: src refspec refs/tags/v1 does not match any\nerror: failed to push some refs to 'origin'",
            ),
            (
                HookedOperation::Commit,
                &format!("Reword failed: {HEAD_MOVED_BEFORE_REWORD}"),
            ),
            (
                HookedOperation::Push,
                &format!(
                    "{} ('main' of 'lib'), so this repository was not pushed: error: failed to push some refs",
                    crate::ops::SUBMODULE_PUSH_FAILED
                ),
            ),
            (
                HookedOperation::Push,
                "Remote \"origin\" does not support the Git LFS locking API.\nCannot update locked files.\nerror: failed to push some refs to 'origin'",
            ),
            (
                HookedOperation::Push,
                "Cannot push from detached HEAD; check out a local branch first.",
            ),
            (
                HookedOperation::Push,
                "No remote is configured; add a remote before pushing.",
            ),
            (
                HookedOperation::Push,
                " ! [remote rejected] main -> main (pre-receive hook declined)\nerror: failed to push some refs",
            ),
        ] {
            assert_eq!(hook_stop(operation, error, &husky, false), None, "{error}");
        }
        // What git leaves when the hook refused, it names.
        let push = "tests failed\nerror: failed to push some refs to 'origin'";
        assert_eq!(
            hook_stop(HookedOperation::Push, push, &husky, false)
                .unwrap()
                .hooks,
            ["pre-push"]
        );
        let merge = "nope\nNot committing merge; use 'git commit' to complete the merge.";
        assert_eq!(
            hook_stop(HookedOperation::Pull, merge, &husky, false)
                .unwrap()
                .hooks,
            ["prepare-commit-msg", "commit-msg"]
        );
        // The hook's own `error:` line is its words, kept.
        let jira = "error: Missing JIRA issue key in the message";
        assert_eq!(
            hook_stop(HookedOperation::Commit, jira, &husky, false)
                .unwrap()
                .tail,
            [jira]
        );
    }

    #[test]
    fn post_checkout_is_named_only_once_git_has_switched() {
        let hooks = hooks(&["post-checkout"]);
        let switched = "Switched to branch 'A'\nHOOK post-checkout SAYS NO";
        let stop = hook_stop(HookedOperation::Checkout, switched, &hooks, false).unwrap();
        assert_eq!(stop.hooks, ["post-checkout"]);
        let refused = "error: pathspec 'nope' did not match any file(s) known to git";
        assert_eq!(
            hook_stop(HookedOperation::Checkout, refused, &hooks, false),
            None
        );
    }

    /// A drop on Windows (git 2.56): the rebase checked out its base and `post-checkout` failed
    /// there, then `prepare-commit-msg` stopped the first commit replayed. The note quotes the hook
    /// that stopped it, never the other one (manual check 2026-11-25).
    #[test]
    fn the_tail_is_what_the_hook_that_stopped_printed_not_the_steps_before() {
        let hooks = hooks(&["post-checkout", "prepare-commit-msg"]);
        let husky = "Drop failed: Git error: husky post-checkout: failing on purpose\n\
                     husky - post-checkout script failed (code 1)\n\
                     Rebasing (1/2)\rhusky prepare-commit-msg: refusing to commit without a branch\n\
                     husky - prepare-commit-msg script failed (code 1)\n\
                     error: 'prepare-commit-msg' hook failed\n\
                     Could not apply e75d6ab... # commit 6 (not pushed)";
        let stop = hook_stop(HookedOperation::RebaseStart, husky, &hooks, false).unwrap();
        assert_eq!(stop.hooks, ["prepare-commit-msg"]);
        assert_eq!(
            stop.tail,
            [
                "husky prepare-commit-msg: refusing to commit without a branch",
                "husky - prepare-commit-msg script failed (code 1)"
            ]
        );
        let by_hand = "Drop failed: Git error: post-checkout: failing on purpose\n\
                       Rebasing (1/2)\rprepare-commit-msg: refusing to commit without a branch\n\
                       error: 'prepare-commit-msg' hook failed\n\
                       Could not apply 8880fd0... # commit 6 (not pushed)";
        let stop = hook_stop(HookedOperation::RebaseStart, by_hand, &hooks, false).unwrap();
        assert_eq!(
            stop.tail,
            ["prepare-commit-msg: refusing to commit without a branch"]
        );
        // Whatever printed it, with no rebase progress to go by: a line in which husky says
        // another hook failed ends that hook's output (husky 9 and husky 4 lines).
        let merge = "husky - post-checkout script failed (code 1)\n\
                     lint: 2 problems\n\
                     husky > pre-merge-commit hook failed (add --no-verify to bypass)\n\
                     Not committing merge; use 'git commit' to complete the merge.";
        assert_eq!(
            output_tail(own_output(merge, &["pre-merge-commit".into()]), 3),
            [
                "lint: 2 problems",
                "husky > pre-merge-commit hook failed (add --no-verify to bypass)"
            ]
        );
        // The hook's own words that only look like a failure of another stay.
        assert_eq!(
            failed_hook_named("husky - post-checkout script failed (code 1)").as_deref(),
            Some("post-checkout")
        );
        assert_eq!(
            failed_hook_named("husky - post-checkout hook exited with code 1 (error)").as_deref(),
            Some("post-checkout"),
            "husky 8"
        );
        let husky8 = "npm ERR! missing script: postinstall\n\
                      husky - post-checkout hook exited with code 1 (error)\n\
                      no JIRA key in the branch name\n\
                      husky - prepare-commit-msg hook exited with code 1 (error)";
        assert_eq!(
            output_tail(own_output(husky8, &["prepare-commit-msg".into()]), 3),
            [
                "no JIRA key in the branch name",
                "husky - prepare-commit-msg hook exited with code 1 (error)"
            ]
        );
        assert_eq!(
            failed_hook_named("error: 'prepare-commit-msg' hook failed").as_deref(),
            Some("prepare-commit-msg")
        );
        for own_words in [
            "the upload script failed: try again",
            "the lockfile update script failed",
            "DB update hook failed",
        ] {
            assert_eq!(failed_hook_named(own_words), None, "{own_words}");
        }
    }

    #[test]
    fn the_tail_is_the_hooks_last_lines_without_colours_or_gits_own() {
        let error = "Commit failed: Git error: \u{1b}[31m✖ eslint found 3 problems\u{1b}[0m\nline 2\nline 3\nline 4\nhint: see above";
        assert_eq!(output_tail(error, 3), ["line 2", "line 3", "line 4"]);
        let error = "Failed to push tag 'v1': Git error: pre-push: running tests...\npre-push: 3 failed\nerror: failed to push some refs to 'origin'";
        assert_eq!(
            output_tail(error, 3),
            ["pre-push: running tests...", "pre-push: 3 failed"]
        );
        let error = "Commit failed: Git error: lint\nwrapper: Git error: in step 2";
        assert_eq!(
            output_tail(error, 3),
            ["lint", "wrapper: Git error: in step 2"]
        );
        let long = "x".repeat(300);
        assert_eq!(output_tail(&long, 3)[0].chars().count(), 200);
    }

    #[test]
    fn the_tail_leaves_out_the_line_older_gits_add_as_a_pick_gives_up() {
        let error = "Git error: JIRA: no ticket key\nerror: 'prepare-commit-msg' hook failed\nfatal: cherry-pick failed";
        assert_eq!(output_tail(error, 3), ["JIRA: no ticket key"]);
        let error = "Git error: JIRA: no ticket key\nfatal: revert failed";
        assert_eq!(output_tail(error, 3), ["JIRA: no ticket key"]);
        // A hook's own `fatal:` stays.
        assert_eq!(
            output_tail("fatal: ticket service down", 3),
            ["fatal: ticket service down"]
        );
    }

    #[test]
    fn managers_are_told_by_the_hooks_content() {
        assert_eq!(
            manager_in("#!/bin/sh\n. \"$(dirname \"$0\")/_/husky.sh\"\nnpx lint-staged"),
            Some(HookManager::Husky)
        );
        assert_eq!(
            manager_in("#!/bin/sh\ncall_lefthook run \"pre-commit\" \"$@\""),
            Some(HookManager::Lefthook)
        );
        assert_eq!(
            manager_in(
                "#!/usr/bin/env bash\n# File generated by pre-commit: https://pre-commit.com"
            ),
            Some(HookManager::PreCommit)
        );
        assert_eq!(
            manager_in("#!/bin/sh\ngit lfs pre-push \"$@\""),
            Some(HookManager::GitLfs)
        );
        assert_eq!(manager_in("#!/bin/sh\nexit 1"), None);
    }
}
