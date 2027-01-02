//! Remotes: fetch, pull, push (with its lease) and the remotes themselves.

use super::*;

/// `git fetch --all`; with `prune` (the Auto-Prune setting) `--prune` too, removing the
/// remote-tracking branches whose branch is gone from the remote, and never a tag, a note or a branch
/// that is only here ([`Pruning`]). Without it git's own
/// `fetch.prune` / `remote.<name>.prune` decide. Then in the submodules whose commits changed
/// ([`with_submodules`]); returns those left out.
pub fn fetch(root: &str, prune: bool) -> AppResult<NotEntered> {
    let pruning = Pruning::of(root, prune, None);
    let args = pruning.given_to(&["fetch", "--all"]);
    let (fetched, left) = with_submodules(root, prune, || {
        pruning.before_the_fetch(root, &[], true)?;
        let fetched = git_exec(root, &args);
        // What the remotes have: a tag deleted here shows as theirs (until a fetch follows it
        // again).
        let _ = list_remote_tags_after_fetch(root, &fetched);
        fetched
    });
    fetched.map(|_| left)
}

/// After `git fetch --all`: the tag lists of the remotes that answered. When a remote failed
/// (*could not fetch '<remote>'*) the others are still read, and that one keeps its last list;
/// a failure that names no remote (the only one failed, or git did) reads none, nor does a
/// cancelled fetch: each `ls-remote` would wait for the same remote again.
fn list_remote_tags_after_fetch(root: &str, fetched: &AppResult<String>) -> AppResult<()> {
    match fetched {
        Ok(_) => crate::remote_tags::refresh_remote_tags(root),
        Err(_) if fetch_was_cancelled(fetched) => Ok(()),
        Err(error) => {
            let failed = remotes_not_fetched(&error.to_string());
            if failed.is_empty() {
                Ok(())
            } else {
                crate::remote_tags::refresh_remote_tags_except(root, &failed)
            }
        }
    }
}

/// The remotes `git fetch --all` names as failed: *error: could not fetch <remote>* one remote
/// after the other, *could not fetch '<remote>' (exit code: <n>)* with `fetch.parallel` (git's
/// messages are in English, `git::exec::english_messages`).
fn remotes_not_fetched(error: &str) -> Vec<String> {
    error
        .lines()
        .filter_map(|line| {
            let named = line.trim();
            let named = named.strip_prefix("error: ").unwrap_or(named);
            let named = named.strip_prefix("could not fetch ")?;
            let named = match named.strip_prefix('\'') {
                Some(quoted) => quoted.split_once('\'')?.0,
                None => named,
            };
            Some(named.trim().to_string())
        })
        .filter(|remote| !remote.is_empty())
        .collect()
}

/// Whether a fetch or a pull stopped because the user cancelled it: then nothing else runs.
fn fetch_was_cancelled<T>(result: &AppResult<T>) -> bool {
    result
        .as_ref()
        .err()
        .is_some_and(|error| crate::git::exec::is_cancelled(&error.to_string()))
}

/// When `FETCH_HEAD` of `root` was last written: a pull's fetch writes it when it fetched,
/// whatever the merge or rebase after it did.
fn fetch_head_written(root: &str) -> Option<std::time::SystemTime> {
    let dirs = crate::git::gitdir::resolve_git_dirs(std::path::Path::new(root))?;
    std::fs::metadata(dirs.git_dir.join("FETCH_HEAD"))
        .and_then(|meta| meta.modified())
        .ok()
}

/// After a pull: the tag list of `remote`, the one it fetched from (read before the pull: a
/// rebase stopped by a conflict leaves HEAD detached), as after a fetch ([`fetch`]), when its
/// fetch ran (`FETCH_HEAD` written since `before`): a pull stopped by a
/// conflict or a hook has fetched, one that could not reach the remote or was cancelled has
/// not. The other remotes were not asked: their lists stay as the last fetch read them.
fn list_remote_tags_after_pull(
    root: &str,
    remote: &str,
    before: Option<std::time::SystemTime>,
    pulled: &AppResult<String>,
) {
    let fetched = pulled.is_ok()
        || (!fetch_was_cancelled(pulled)
            && fetch_head_written(root).is_some_and(|after| Some(after) != before));
    if fetched {
        let _ = crate::remote_tags::refresh_remote_tags_of(root, Some(remote));
    }
}

/// The remote a `git pull` without arguments fetches from: the checked-out branch's
/// `branch.<name>.remote`, else `origin`, as git chooses. Read in process when it can: a pull
/// starts no git before its own.
pub(super) fn pull_remote(root: &str) -> String {
    current_branch_name(root)
        .and_then(|branch| {
            let key = format!("branch.{branch}.remote");
            if crate::git::inproc::enabled() {
                match crate::git::inproc::config_string(root, &key) {
                    Ok(remote) => return remote,
                    Err(e) => log::debug!("in-process {key} fell back to git: {e}"),
                }
            }
            git_exec(root, &["config", "--get", &key]).ok()
        })
        .map(|remote| remote.trim().to_string())
        .filter(|remote| !remote.is_empty())
        .unwrap_or_else(|| "origin".to_string())
}

/// Fetches every remote without user interaction, for the periodic background fetch.
///
/// Nothing may ask the user — not CtrlGit's dialog, not ssh, not a credential manager: a remote
/// that needs an answer fails instead, and the user's next fetch or pull asks. `FETCH_HEAD` is not written, so a fetch that brings nothing new leaves the
/// repository untouched and does not trigger a refresh.
/// `prune` as for [`fetch`]; nobody asked for this fetch, so it deletes nothing that is only here,
/// even where git's own settings say so ([`Pruning::in_background`]).
///
/// Never inside the submodules (`-c fetch.recurseSubmodules=false`, over `submodule.recurse`
/// too): a fetch there runs with the submodule's own settings and hooks, which nobody asked
/// for in the background. Their commits come with the user's own Fetch or Pull (review of the
/// 0.34, decision of 20/12/2026).
pub fn fetch_in_background(root: &str, prune: bool) -> AppResult<()> {
    let pruning = Pruning::in_background(root, prune);
    let args = pruning.given_to(&[
        "-c",
        "fetch.recurseSubmodules=false",
        "fetch",
        "--all",
        "--no-write-fetch-head",
        "--quiet",
    ]);
    pruning.before_the_fetch(root, &[], true)?;
    let fetched = crate::git::exec::git_exec_without_prompts(root, &args);
    // Also when a remote could not be fetched (one that asks for a password, one offline): the
    // others' lists are read, and that one keeps its last (the 0.33 plan, phase 4).
    let listed = list_remote_tags_after_fetch(root, &fetched);
    fetched?;
    listed
}

/// Whether a failed [`fetch_in_background`] stopped only because a remote needed an answer it
/// may not ask for: the passphrase of an SSH key (ssh in batch mode then says *Permission
/// denied (publickey)*), a host never seen (*Host key verification failed*), or HTTPS
/// credentials (*terminal prompts disabled*). The user's own Fetch asks them in CtrlGit's
/// dialog. ssh's and git's messages are in English (`git::exec::english_messages`).
pub fn background_fetch_needs_an_answer(error: &str) -> bool {
    [
        "Permission denied (publickey",
        "Host key verification failed",
        "terminal prompts disabled",
        "could not read Username",
        "could not read Password",
    ]
    .iter()
    .any(|said| error.contains(said))
}

/// How a pull integrates the remote's commits, from the `ctrlgit.pull.mode` setting or a
/// toolbar choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullMode {
    /// What git would do: `pull.rebase`, `pull.ff` and `branch.<name>.rebase` decide. With none
    /// of them set, a merge (git's own default), passed explicitly so git ≥ 2.33 does not stop
    /// with "Need to specify how to reconcile divergent branches".
    GitConfig,
    Merge,
    /// `--rebase`, or `--rebase=merges` when git is configured to keep merges.
    Rebase,
    FastForwardOnly,
}

impl PullMode {
    /// Reads a setting or action value: `gitConfig`, `merge`, `rebase`, `ffOnly`, or the older
    /// action names (`pull`, `pullRebase`, `pullFfOnly`, ...), with or without `Autostash`.
    pub fn from_setting(value: &str) -> Self {
        let value = value.strip_suffix("Autostash").unwrap_or(value);
        match value {
            "merge" | "pullMerge" => PullMode::Merge,
            "rebase" | "pullRebase" => PullMode::Rebase,
            "ffOnly" | "pullFfOnly" => PullMode::FastForwardOnly,
            _ => PullMode::GitConfig,
        }
    }

    /// The menu label, saying what the pull does.
    pub fn label(self) -> &'static str {
        match self {
            PullMode::GitConfig => "Pull",
            PullMode::Merge => "Pull (merge)",
            PullMode::Rebase => "Pull (rebase)",
            PullMode::FastForwardOnly => "Pull (fast-forward only)",
        }
    }
}

/// What every pull takes from the settings besides its mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PullOptions {
    /// `--autostash`: uncommitted changes are stashed before and applied again after.
    pub autostash: bool,
    /// `--prune` (the Auto-Prune setting): the fetch removes the remote-tracking branches
    /// whose branch is gone from the remote.
    pub prune: bool,
}

/// The `git pull` arguments for `mode`, reading the user's git configuration (one
/// `git config --list`) where the mode depends on it.
pub fn pull_args(root: &str, mode: PullMode, options: PullOptions) -> Vec<String> {
    // (the rebase setting that applies, whether pull.ff is set). Later entries win, as in git,
    // and the branch's own branch.<name>.rebase beats pull.rebase.
    let config = || {
        let branch = git_exec(root, &["branch", "--show-current"]).unwrap_or_default();
        let branch_rebase = format!("branch.{}.rebase", branch.trim());
        let (mut pull_rebase, mut branch_value, mut ff) = (None, None, false);
        for line in git_exec(root, &["config", "--list"])
            .unwrap_or_default()
            .lines()
        {
            match line.split_once('=') {
                Some(("pull.rebase", value)) => pull_rebase = Some(value.to_string()),
                Some((key, value)) if key == branch_rebase => {
                    branch_value = Some(value.to_string())
                }
                Some(("pull.ff", _)) => ff = true,
                _ => {}
            }
        }
        (branch_value.or(pull_rebase), ff)
    };
    let mut args = vec!["pull".to_string()];
    match mode {
        PullMode::GitConfig => {
            let (rebase, ff) = config();
            if rebase.is_none() && !ff {
                args.push("--no-rebase".into());
            }
        }
        PullMode::Merge => args.push("--no-rebase".into()),
        PullMode::Rebase => {
            let keep_merges = config()
                .0
                .is_some_and(|value| value == "merges" || value == "m");
            args.push(
                if keep_merges {
                    "--rebase=merges"
                } else {
                    "--rebase"
                }
                .into(),
            );
        }
        PullMode::FastForwardOnly => args.push("--ff-only".into()),
    }
    if options.autostash {
        args.push("--autostash".into());
    }
    if options.prune {
        args.push("--prune".into());
    }
    args
}

/// The git that first reads `pull.autoStash` (2.51): set, either way, it decides the autostash
/// of `git pull` alone, and `merge.autoStash`, `rebase.autoStash` and the branch's
/// `mergeOptions` count no more (`builtin/pull.c` passes `--autostash` or `--no-autostash` to
/// the merge and the rebase it runs). Older ones ignore it.
pub const PULL_AUTOSTASH_GIT: (u32, u32) = (2, 51);

/// Whether a pull in `mode` with `options` runs git's autostash: `--autostash` (the setting),
/// or, without it, the git configuration as `git pull` reads it (each case proved with Git 2.35.8
/// and 2.56). First `pull.autoStash`, when it is set and the git CtrlGit runs knows it
/// ([`PULL_AUTOSTASH_GIT`]; the release review of 0.30.1, I1). Then a pull that rebases follows
/// `rebase.autoStash`, and one that merges what `git merge` reads: `merge.autoStash`, then
/// `--autostash` or `--no-autostash` in `branch.<name>.mergeOptions` ([`merge_autostash_on`];
/// minor 2 of that review). A fast-forward only pull, and one in git's own mode, rebase when the
/// rebase setting that applies says so (`branch.<name>.rebase`, else `pull.rebase`, as
/// [`pull_args`] reads it), and merge otherwise, `pull.ff = only` included. Read in process
/// when possible: no git process. The git's version is the one the window's git check read;
/// asked only with `pull.autoStash` set.
pub fn pull_autostashes(root: &str, mode: PullMode, options: PullOptions) -> bool {
    options.autostash
        || pull_autostash_by_configuration(&AutostashConfig::read(root, None), mode).is_some()
}

/// What turns git's autostash on for a pull in `mode` with `options`, as its question names it:
/// the key of the git configuration that [`pull_autostashes`] found on (`pull.autoStash`,
/// `rebase.autoStash`, `merge.autoStash`, `branch.<name>.mergeOptions`). `None` when the pull
/// asks for it itself (*Pull with autostash*, `--autostash`), or nothing turns it on. With
/// *Pull with autostash* off the user would not know why git autostashes (the counter-review
/// of the fixes of 0.30.1). Read in process when possible.
pub fn pull_autostash_said(root: &str, mode: PullMode, options: PullOptions) -> Option<String> {
    if options.autostash {
        return None;
    }
    pull_autostash_by_configuration(&AutostashConfig::read(root, None), mode)
}

/// Whether a pull in `mode` rebases, as [`pull_args`] reads the configuration.
pub(super) fn pull_rebases(config: &AutostashConfig, mode: PullMode) -> bool {
    let text = |key: &str| config.text(key);
    match mode {
        PullMode::Rebase => true,
        PullMode::Merge => false,
        PullMode::FastForwardOnly | PullMode::GitConfig => {
            let branch_rebase = super::current_branch_name(config.root)
                .and_then(|branch| text(&format!("branch.{branch}.rebase")));
            branch_rebase
                .or_else(|| text("pull.rebase"))
                .is_some_and(|value| {
                    !matches!(
                        value.to_ascii_lowercase().as_str(),
                        "false" | "no" | "off" | "0" | ""
                    )
                })
        }
    }
}

/// The key of `config` that turns git's autostash on for a pull in `mode` run without
/// `--autostash`, or `None` when it stays off ([`pull_autostashes`]).
fn pull_autostash_by_configuration(config: &AutostashConfig, mode: PullMode) -> Option<String> {
    if let Some(on) = pull_autostash_set(config) {
        return on.then(|| PULL_AUTOSTASH_KEY.to_string());
    }
    if pull_rebases(config, mode) {
        let key = AutostashSetting::Rebase.key();
        return (config.boolean(key) == Some(true)).then(|| key.to_string());
    }
    let options = branch_merge_options(config, None);
    if !merge_options_autostash(config, &options) {
        return None;
    }
    match options.autostash {
        Some(true) => branch_merge_options_key(config, None),
        _ => Some(AutostashSetting::Merge.key().to_string()),
    }
}

/// The key of `pull.autoStash`, as git's documentation names it.
pub const PULL_AUTOSTASH_KEY: &str = "pull.autoStash";

/// `pull.autoStash` of the repository at `root`, when it is set and the git CtrlGit runs reads
/// it ([`PULL_AUTOSTASH_GIT`]). With a git whose version is unknown, `true` counts (asking when
/// git may not autostash costs a question) and `false` does not (not asking when it may would
/// cost the files).
pub fn pull_autostash_setting(root: &str) -> Option<bool> {
    pull_autostash_set(&AutostashConfig::read(root, None))
}

/// [`pull_autostash_setting`] from `config`.
fn pull_autostash_set(config: &AutostashConfig) -> Option<bool> {
    let on = config.boolean(PULL_AUTOSTASH_KEY)?;
    match super::git_version(config.root) {
        Some((major, minor, _)) => ((major, minor) >= PULL_AUTOSTASH_GIT).then_some(on),
        None => on.then_some(true),
    }
}

/// The setting of git's configuration that turns its autostash on for a command run without
/// `--autostash` (the release review of 2026-12-07, I2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostashSetting {
    /// `merge.autoStash`: `git merge`, a fast-forward (`git merge --ff-only`) included.
    Merge,
    /// `rebase.autoStash`: `git rebase`.
    Rebase,
}

impl AutostashSetting {
    /// The configuration's key, as git's documentation names it.
    pub fn key(self) -> &'static str {
        match self {
            AutostashSetting::Merge => "merge.autoStash",
            AutostashSetting::Rebase => "rebase.autoStash",
        }
    }
}

/// Whether git's configuration of the repository at `root` (its own, the user's or the
/// system's, as git reads it) turns `setting` on: then `git merge` or `git rebase` stashes the
/// changes and resets the working tree first, as `--autostash` does, and its reset deletes what
/// the stash does not save ([`git_autostash_preview`]). Only `merge.autoStash` counts for a merge
/// and only `rebase.autoStash` for a rebase (each proved with Git 2.56). Read in process when
/// possible: no git process.
pub fn setting_autostashes(root: &str, setting: AutostashSetting) -> bool {
    AutostashConfig::read(root, None).boolean(setting.key()) == Some(true)
}

/// Whether `git merge` of `target` (named as [`merge`] and [`fast_forward`] take it) into
/// `into` (the branch checked out when `None`), with `--ff-only` when `fast_forward_only`, runs
/// git's autostash: `merge.autoStash` on ([`setting_autostashes`]), or `--autostash` in
/// `branch.<into>.mergeOptions` (and `--no-autostash` there turns it off), and a merge that
/// moves the branch. git stashes only then: "Already up to date.", a fast-forward it can't do
/// (`--ff-only`, also from `merge.ff = only` or the branch's options) and branches with no
/// history in common leave the working tree as it is (each proved with Git 2.56). The
/// configuration is read first, in process; the history (`git merge-base`, one to three) only
/// when the autostash would run.
pub fn merge_autostashes(
    root: &str,
    target: &str,
    into: Option<&str>,
    fast_forward_only: bool,
) -> bool {
    let config = AutostashConfig::read(root, into);
    let options = branch_merge_options(&config, into);
    if !merge_options_autostash(&config, &options) {
        return false;
    }
    let ff_only = merge_ff_only(&config, &options, fast_forward_only);
    // A full name (`refs/remotes/origin/feat`) is what git reads first: no branch to look for
    // under it (the release review of 0.31, minor 3).
    let target = if target.starts_with("refs/") {
        target.to_string()
    } else {
        super::branch_revision(root, target)
    };
    let into = match into {
        Some(branch) => super::branch_revision(root, branch),
        None => "HEAD".to_string(),
    };
    if super::is_in_history_of(root, &target, &into) {
        return false;
    }
    if super::is_in_history_of(root, &into, &target) {
        return true;
    }
    // Two lines of history: a merge, unless only a fast-forward was asked for, or they have no
    // commit in common (git refuses unrelated histories before it stashes, unless the branch's
    // options allow them).
    !ff_only
        && super::not_an_option(&target, "reference").is_ok()
        && (options.allow_unrelated_histories
            || git_exec(root, &["merge-base", &into, &target]).is_ok())
}

/// Whether `git merge` into branch `into` makes a merge commit even where a fast-forward would
/// do: `--no-ff` last in `branch.<into>.mergeOptions`, or else `merge.ff` false. Read in process
/// when possible, as the autostash's configuration (one read, when a drop menu opens).
pub fn merge_always_commits(root: &str, into: &str) -> bool {
    let config = AutostashConfig::read(root, Some(into));
    match branch_merge_options(&config, Some(into)).fast_forward {
        Some(last) => last == "no-ff",
        None => config.text("merge.ff").is_some_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "false" | "no" | "off" | "0"
            )
        }),
    }
}

/// Whether `git merge` into `into` (the branch checked out when `None`) runs with its autostash
/// on, as the configuration and the branch's `mergeOptions` say, wherever the branches point:
/// what a merge known only later (a pull request's, after its fetch) and a pull that merges are
/// asked about with. In process when possible.
pub fn merge_autostash_on(root: &str, into: Option<&str>) -> bool {
    let config = AutostashConfig::read(root, into);
    merge_options_autostash(&config, &branch_merge_options(&config, into))
}

/// `branch.<into>.mergeOptions` (the branch checked out when `into` is `None`), which
/// `git merge` reads after the rest of its configuration and before its command line, read as
/// it reads them ([`MergeOptions::parse`]).
pub(super) fn branch_merge_options(config: &AutostashConfig, into: Option<&str>) -> MergeOptions {
    branch_merge_options_key(config, into)
        .and_then(|key| config.text(&key))
        .map(|options| MergeOptions::parse(&options))
        .unwrap_or_default()
}

/// `branch.<into>.mergeOptions`, the key (the branch checked out when `into` is `None`).
fn branch_merge_options_key(config: &AutostashConfig, into: Option<&str>) -> Option<String> {
    let branch = match into {
        Some(branch) => Some(branch.to_string()),
        None => super::current_branch_name(config.root),
    };
    branch.map(|branch| format!("branch.{branch}.mergeOptions"))
}

/// `merge.autoStash`, then the last `--autostash` or `--no-autostash` of the branch's
/// `options`: whether `git merge` autostashes. Options git refuses stop it before anything.
pub(super) fn merge_options_autostash(config: &AutostashConfig, options: &MergeOptions) -> bool {
    if options.refused {
        return false;
    }
    options
        .autostash
        .unwrap_or_else(|| config.boolean(AutostashSetting::Merge.key()) == Some(true))
}

/// `merge.ff=only` (git reads `only` as written), then the branch's `options`, which come after
/// it, then the command line's `--ff-only` (`fast_forward_only`): whether only a fast-forward
/// is done. Read only when the autostash is on.
fn merge_ff_only(
    config: &AutostashConfig,
    options: &MergeOptions,
    fast_forward_only: bool,
) -> bool {
    if fast_forward_only {
        return true;
    }
    options
        .ff_only
        .unwrap_or_else(|| config.text("merge.ff").is_some_and(|value| value == "only"))
}

/// What turns git's autostash on for a merge into `into` (the branch checked out when `None`),
/// as the question names it: `branch.<into>.mergeOptions` when they say `--autostash`, else
/// `merge.autoStash`. Read in process when possible.
pub fn merge_autostash_said(root: &str, into: Option<&str>) -> String {
    let config = AutostashConfig::read(root, into);
    let key = branch_merge_options_key(&config, into);
    let said_by_the_branch = key
        .as_deref()
        .and_then(|key| config.text(key))
        .is_some_and(|options| MergeOptions::parse(&options).autostash == Some(true));
    match key {
        Some(key) if said_by_the_branch => key,
        _ => AutostashSetting::Merge.key().to_string(),
    }
}

/// The git configuration a decision about git's autostash reads: from a repository opened for
/// it alone, outside the pool of in-process reads ([`crate::git::inproc::unpooled_config`]), so
/// that a setting in a file the pool does not watch, or under an `includeIf "onbranch:"` of a
/// branch checked out since, is read as git will read it (the release review of 0.30.1, minor
/// 3). No git process; with in-process reads off, or an opening that fails, `git config` for
/// each key.
pub(super) struct AutostashConfig<'a> {
    root: &'a str,
    file: Option<gix::config::File>,
}

impl<'a> AutostashConfig<'a> {
    /// The configuration `git merge` into `into` reads (the branch checked out when `None`):
    /// a branch checked out before the merge has its own `includeIf "onbranch:"` files. With
    /// `git config` (in-process reads off) they are those of the branch checked out now.
    pub(super) fn read(root: &'a str, into: Option<&str>) -> Self {
        let file = if crate::git::inproc::enabled() {
            crate::git::inproc::unpooled_config(root, into)
                .inspect_err(|e| log::debug!("in-process configuration fell back to git: {e}"))
                .ok()
        } else {
            None
        };
        Self { root, file }
    }

    /// `git config --get <key>`.
    pub(super) fn text(&self, key: &str) -> Option<String> {
        match &self.file {
            Some(file) => file
                .string(key)
                .map(|value| crate::git::inproc::lossy(value.as_ref())),
            None => git_exec(self.root, &["config", "--get", key])
                .ok()
                .map(|value| value.trim().to_string()),
        }
    }

    /// `git config --get-all <key>`.
    pub(super) fn texts(&self, key: &str) -> Vec<String> {
        match &self.file {
            Some(file) => (file.strings(key).into_iter().flatten())
                .map(|value| crate::git::inproc::lossy(value.as_ref()))
                .collect(),
            None => git_exec(self.root, &["config", "--get-all", key])
                .map(|values| values.lines().map(str::to_string).collect())
                .unwrap_or_default(),
        }
    }

    /// `git config --type=bool --get <key>`; a value git would refuse as a boolean is asked of
    /// git, which says what it reads.
    fn boolean(&self, key: &str) -> Option<bool> {
        if let Some(file) = &self.file
            && let Ok(value) = file.boolean(key)
        {
            return value;
        }
        git_exec(self.root, &["config", "--type=bool", "--get", key])
            .ok()
            .map(|value| value.trim() == "true")
    }
}

/// What `branch.<name>.mergeOptions` says to `git merge`, read as git reads it (the release
/// review of 0.30.1, minor 12): split as git splits a command line (`split_cmdline`: single and
/// double quotes, backslashes), then each long option as `parse_options` takes it, a unique
/// abbreviation included (`--autos` is `--autostash`; `--a` is ambiguous, and no option).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct MergeOptions {
    /// The last `--autostash` (`true`) or `--no-autostash`.
    autostash: Option<bool>,
    /// The last `--ff-only` (`true`), `--ff` or `--no-ff` (`false`).
    ff_only: Option<bool>,
    /// Which of `--ff`, `--no-ff` and `--ff-only` came last.
    fast_forward: Option<&'static str>,
    /// The last `--[no-]allow-unrelated-histories`: a merge of histories with no commit in
    /// common, which git otherwise refuses before it stashes.
    pub(super) allow_unrelated_histories: bool,
    /// The last `--strategy`, `-s` (several are tried in turn: rare, and read as the last).
    pub(super) strategy: Option<String>,
    /// Every `--strategy-option`, `-X`.
    pub(super) strategy_options: Vec<String>,
    /// A string git cannot split (a quote not closed, a backslash at the end): every
    /// `git merge` into the branch stops ("Bad branch.<name>.mergeoptions string") before it
    /// does anything.
    pub(super) refused: bool,
}

/// The long options of `git merge` (Git 2.56: `git merge --git-completion-helper-all`; 2.45
/// lacks `compact-summary`), against which an abbreviation must be unique. A newer git can only
/// make one ambiguous, and an option read as none here then asks too often, never too little.
const MERGE_LONG_OPTIONS: &[&str] = &[
    "abort",
    "allow-unrelated-histories",
    "autostash",
    "cleanup",
    "commit",
    "compact-summary",
    "continue",
    "edit",
    "ff",
    "ff-only",
    "file",
    "gpg-sign",
    "into-name",
    "log",
    "message",
    "overwrite-ignore",
    "progress",
    "quiet",
    "quit",
    "rerere-autoupdate",
    "signoff",
    "squash",
    "stat",
    "strategy",
    "strategy-option",
    "summary",
    "verbose",
    "verify",
    "verify-signatures",
    "no-abort",
    "no-allow-unrelated-histories",
    "no-autostash",
    "no-cleanup",
    "no-commit",
    "no-compact-summary",
    "no-continue",
    "no-edit",
    "no-ff",
    "no-gpg-sign",
    "no-into-name",
    "no-log",
    "no-message",
    "no-overwrite-ignore",
    "no-progress",
    "no-quiet",
    "no-quit",
    "no-rerere-autoupdate",
    "no-signoff",
    "no-squash",
    "no-stat",
    "no-strategy",
    "no-strategy-option",
    "no-summary",
    "no-verbose",
    "no-verify",
    "no-verify-signatures",
];

/// Long options of `git merge` whose value may be the next argument (`--strategy ours`).
const MERGE_OPTIONS_WITH_A_VALUE: &[&str] = &[
    "cleanup",
    "file",
    "into-name",
    "message",
    "strategy",
    "strategy-option",
];

impl MergeOptions {
    fn parse(text: &str) -> Self {
        let mut options = MergeOptions::default();
        let Some(args) = split_cmdline(text) else {
            options.refused = true;
            return options;
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            if arg == "--" || arg == "--end-of-options" {
                break;
            }
            if let Some(long) = arg.strip_prefix("--") {
                let (name, value) = match long.split_once('=') {
                    Some((name, value)) => (name, Some(value)),
                    None => (long, None),
                };
                let Some(option) = merge_long_option(name) else {
                    continue;
                };
                match option {
                    "autostash" => options.autostash = Some(true),
                    "no-autostash" => options.autostash = Some(false),
                    "ff-only" => {
                        options.ff_only = Some(true);
                        options.fast_forward = Some("ff-only");
                    }
                    "ff" | "no-ff" => {
                        options.ff_only = Some(false);
                        options.fast_forward = Some(option);
                    }
                    "allow-unrelated-histories" => options.allow_unrelated_histories = true,
                    "no-allow-unrelated-histories" => options.allow_unrelated_histories = false,
                    "no-strategy" => options.strategy = None,
                    "no-strategy-option" => options.strategy_options.clear(),
                    _ if MERGE_OPTIONS_WITH_A_VALUE.contains(&option) => {
                        let next = || args.next().map(String::as_str);
                        if let Some(value) = value.or_else(next) {
                            options.takes(option, value);
                        }
                    }
                    _ => {}
                }
            } else if let Some(shorts) = arg.strip_prefix('-') {
                // Short options, bundled too (`-qm <message>`): the first of `-m`, `-F`, `-s`
                // and `-X` takes the rest of the word, or the next argument whatever it looks
                // like (`-qm --no-autostash` is a message); `-S` takes the rest as its key.
                let mut letters = shorts.chars();
                while let Some(letter) = letters.next() {
                    match letter {
                        'm' | 'F' | 's' | 'X' => {
                            let rest = letters.as_str();
                            let value = match rest {
                                "" => args.next().map(String::as_str),
                                rest => Some(rest),
                            };
                            match (letter, value) {
                                ('s', Some(value)) => options.takes("strategy", value),
                                ('X', Some(value)) => options.takes("strategy-option", value),
                                _ => {}
                            }
                            break;
                        }
                        'S' => break,
                        _ => {}
                    }
                }
            }
        }
        options
    }

    /// `value`, given to the long option `option`.
    fn takes(&mut self, option: &str, value: &str) {
        match option {
            "strategy" => self.strategy = Some(value.to_string()),
            "strategy-option" => self.strategy_options.push(value.to_string()),
            _ => {}
        }
    }
}

/// The long option of `git merge` that `name` stands for: itself, or the only one it is an
/// abbreviation of. `None` when it is none, or several.
fn merge_long_option(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return None;
    }
    if let Some(exact) = MERGE_LONG_OPTIONS.iter().find(|option| **option == name) {
        return Some(exact);
    }
    let mut found = MERGE_LONG_OPTIONS
        .iter()
        .filter(|option| option.starts_with(name));
    match (found.next(), found.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// `text` split into arguments as git's `split_cmdline` splits an alias or `mergeOptions`:
/// whitespace between arguments; within single quotes everything as written; within double
/// quotes and outside quotes a backslash takes the next character as it is. `None` for a quote
/// left open or a backslash at the end, which git refuses.
fn split_cmdline(text: &str) -> Option<Vec<String>> {
    let mut args = Vec::new();
    let mut arg = String::new();
    let mut started = false;
    let mut quoted: Option<char> = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match quoted {
            None if c.is_ascii_whitespace() => {
                if started {
                    args.push(std::mem::take(&mut arg));
                    started = false;
                }
            }
            None if c == '\'' || c == '"' => {
                quoted = Some(c);
                started = true;
            }
            Some(quote) if c == quote => quoted = None,
            _ if c == '\\' && quoted != Some('\'') => {
                arg.push(chars.next()?);
                started = true;
            }
            _ => {
                arg.push(c);
                started = true;
            }
        }
    }
    if quoted.is_some() {
        return None;
    }
    if started {
        args.push(arg);
    }
    Some(args)
}

/// What git's own autostash (`git pull --autostash`, and `git rebase --autostash` of the
/// interactive rebase, the drop and the squash) would delete without saving it in the repository
/// at `root`, read now without changing anything (the restructuring's residues, phase 4): what
/// stands where the last commit has a file, which its `git reset --hard` deletes (a folder with
/// what it holds; a file where a folder or a submodule goes). Empty `lost`: nothing to ask. A
/// repository in the way is the preview's refusal, starting with `nothing_done` ("Nothing was
/// pulled"). With the bin on, [`WorkingTreePreview::to_trash`] is what *Stash Anyway* puts
/// there first, and a bin that would not keep it is the refusal.
///
/// `written`: the paths the list of changes shows deleted, or of another type (`true` for a
/// submodule), from what the window already read: no git process, a `stat` per path and per
/// folder above it, and a walk of a folder in the way. `None` reads them with one `git diff`.
pub fn git_autostash_preview(
    root: &str,
    written: Option<&[(String, bool)]>,
    nothing_done: &str,
) -> AppResult<WorkingTreePreview> {
    super::working_tree_guard::git_autostash_preview(root, written, nothing_done).map(|preview| {
        super::working_tree_preview::with_unknown_extensions(
            root,
            super::working_tree_preview::refused_by_the_bin(root, preview),
        )
    })
}

/// *Stash Anyway* of the question that showed `shown` ([`git_autostash_preview`]), before the
/// action that runs git's autostash: reads again (one `git diff`) and refuses, starting with
/// `nothing_done`, when something the question did not name would now go; then the bin takes
/// what goes, with the bin as the question said. Returns what the bin took (a folder ends in
/// `/`), empty with the bin off: what goes is then lost, as the question said.
pub fn git_autostash_asked(
    root: &str,
    shown: &WorkingTreePreview,
    nothing_done: &str,
) -> AppResult<Vec<String>> {
    super::working_tree_guard::git_autostash_asked(root, shown, nothing_done)
}

/// `git pull`, as `mode` and `options` say; returns the submodules it did not fetch in
/// ([`with_submodules`]).
pub fn pull(root: &str, mode: PullMode, options: PullOptions) -> AppResult<NotEntered> {
    let remote = pull_remote(root);
    let pruning = Pruning::of(root, options.prune, Some(&remote));
    let auto_prune = options.prune;
    let options = PullOptions {
        prune: pruning.option.is_some(),
        ..options
    };
    let args = pull_args(root, mode, options);
    let pruned = (&pruning, auto_prune);
    run_pull(root, mode, options, &args, &remote, None, pruned)
}

/// Runs the `git pull` of `args` from `remote`, then fetches in the submodules whose commits
/// changed, as git does itself in a repository the user trusts (`ops::submodule_fetch`). `from`:
/// the branch in full, when `args` name it with the remote; else the upstream.
///
/// With a nested repository that runs commands of its own ([`crate::trust_nested`]) git is kept
/// out of the submodules: the pull runs in steps (`ops::pull_steps`), and with
/// `submodule.recurse` on the submodules are updated after it. So too with a submodule checked out:
/// what the fetch brought is looked at before it is merged, as git deletes the submodule's folder
/// where a new commit has a file ([`crate::over_repositories`]), and the submodules before they are
/// updated (`working_tree_guard::update_submodules`). As git, a pull that rebases is then
/// refused with local commits that change one.
fn run_pull(
    root: &str,
    mode: PullMode,
    options: PullOptions,
    args: &[String],
    remote: &str,
    from: Option<(&str, &str)>,
    (pruning, auto_prune): (&Pruning, bool),
) -> AppResult<NotEntered> {
    refuse_during_an_operation(root, "pull")?;
    // Before the fetch: with it damaged nothing can be merged into the branch.
    commit_checked_out(root, "Nothing was pulled")?;
    let top = Path::new(root);
    // A pull that merges what git may refuse, at the cost of files here, is looked at too once
    // fetched (`ops::refused_merge`).
    let may_cost = || {
        mode != PullMode::FastForwardOnly
            && !pull_rebases(&AutostashConfig::read(root, None), mode)
            && super::refused_merge::at_risk(root)
    };
    let in_steps = crate::trust_nested::has_nested(top)
        || crate::over_repositories::has_some(top)
        // git alone writes over an untracked file there: looked at once fetched.
        || super::sparse::is_sparse(root)
        || may_cost();
    let updates = in_steps && updates_submodules(root);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let before = fetch_head_written(root);
    let tip = || super::checked_out(root).tip;
    let was_at = tip();
    let mut rebased = false;
    let mut done = false;
    let (pulled, mut left) = with_submodules(root, auto_prune, || {
        pruning.before_the_fetch(root, &[], false)?;
        let words = ("Pulled", "pulled");
        let pulled =
            super::hidden_autostash::with_the_changes_back(root, words, "FETCH_HEAD", || {
                if in_steps {
                    let how = super::pull_steps::Pull {
                        mode,
                        options,
                        args: &args,
                        from,
                        updates,
                        settings: &pruning.settings,
                    };
                    super::pull_steps::pull_in_steps(root, how, &mut rebased)
                } else {
                    let settings = pruning.settings.iter().map(String::as_str);
                    let args: Vec<&str> = settings.chain(args.iter().copied()).collect();
                    git_exec(root, &args)
                }
            });
        list_remote_tags_after_pull(root, remote, before, &pulled);
        done = pulled.is_ok();
        pulled
    });
    // The branch moved before the submodules were fetched, and before they are updated: said, never
    // "failed" or "cancelled".
    let pulled_or_not = || {
        if tip() == was_at {
            "Already up to date."
        } else {
            "Pulled."
        }
    };
    let pulled_but = |what: &str, cancelled: &str, error: AppError| {
        let why = git_message(&error).trim().to_string();
        let why = if crate::git::exec::is_cancelled(&why) {
            cancelled.to_string()
        } else {
            why
        };
        AppError::PartlyDone(format!("{} {what}{why}", pulled_or_not()))
    };
    pulled.map_err(|error| {
        if !done {
            return error;
        }
        pulled_but(
            super::partial::PULLED_NOT_THE_SUBMODULES,
            "the fetch was cancelled. Fetch in them, or update them, when you need their commits.",
            error,
        )
    })?;
    if let Some(was_at) = &was_at
        && tip().as_ref() != Some(was_at)
        && pull_rebases(&AutostashConfig::read(root, None), mode)
    {
        left.left = super::left_behind::dropped_by_a_pull(root, was_at, from);
    }
    if updates {
        let updated = super::working_tree_guard::update_submodules_pulled(root, rebased);
        let in_them = updated.map_err(|error| match error {
            AppError::Refused(message) => {
                AppError::PartlyDone(format!("{} {message}", pulled_or_not()))
            }
            error @ AppError::PartlyDone(_) => error,
            error => pulled_but(
                super::partial::SUBMODULES_NOT_UPDATED,
                "the update was cancelled. Update them when you need their files.",
                error,
            ),
        })?;
        left.left = match (left.left.take(), in_them) {
            (Some(dropped), Some(in_them)) => Some(format!("{dropped}. {in_them}")),
            (dropped, in_them) => dropped.or(in_them),
        };
    }
    Ok(left)
}

/// `git pull <remote> refs/heads/<branch>`: what `mode` says, with `remote`'s `branch` instead
/// of the upstream, named in full so a tag of its name is never taken. The upstream is left as
/// it is.
pub fn pull_from(
    root: &str,
    mode: PullMode,
    options: PullOptions,
    remote: &str,
    branch: &str,
) -> AppResult<NotEntered> {
    let (remote, branch) = (remote.trim(), branch.trim());
    if remote.is_empty() || branch.is_empty() {
        return Err(AppError::General(
            "Choose a remote and a branch to pull from.".to_string(),
        ));
    }
    if remote.starts_with('-') || branch.starts_with('-') {
        return Err(AppError::General(format!(
            "'{remote} {branch}' is not a remote branch."
        )));
    }
    let pruning = Pruning::of(root, options.prune, Some(remote)).of_one_branch();
    let auto_prune = options.prune;
    let options = PullOptions {
        prune: pruning.option.is_some(),
        ..options
    };
    let mut args = pull_args(root, mode, options);
    args.push(remote.to_string());
    // The remote's branch in full: `git pull origin b` fetches a tag `b` when the remote has
    // both, and says "Already up to date". git writes the same merge message for
    // `refs/heads/b` ("Merge branch 'b' of …") and still updates `origin/b`.
    args.push(if branch.starts_with("refs/") {
        branch.to_string()
    } else {
        format!("refs/heads/{branch}")
    });
    let from = args.last().cloned().unwrap_or_default();
    let (from, pruned) = (Some((remote, from.as_str())), (&pruning, auto_prune));
    run_pull(root, mode, options, &args, remote, from, pruned)
}

/// Whether a failed `git push` is git refusing to guess where to push: with `push.default`
/// `simple` (git's default) the upstream's name must be the branch's, and here it isn't.
/// Messages are in English (`git::exec::english_messages`).
pub fn is_upstream_name_mismatch(error: &str) -> bool {
    error.contains("upstream branch of your current branch does not match")
}

/// `git push [--set-upstream] <remote> refs/heads/<branch>:refs/heads/<remote_branch>`: the
/// current branch sent to a branch the user named, which may have another name, as
/// `git push origin HEAD:main` does. With `set_upstream` it becomes the branch's upstream.
pub fn push_to(root: &str, remote: &str, remote_branch: &str, set_upstream: bool) -> AppResult<()> {
    let branch = current_branch_name(root).ok_or_else(|| {
        AppError::GitError(
            "Cannot push from detached HEAD; check out a local branch first.".to_string(),
        )
    })?;
    let (remote, remote_branch) = (remote.trim(), remote_branch.trim());
    let remote_branch = remote_branch
        .strip_prefix("refs/heads/")
        .unwrap_or(remote_branch);
    if remote.is_empty() || remote.starts_with('-') {
        return Err(AppError::General("Choose a remote to push to.".to_string()));
    }
    if git_exec(root, &["check-ref-format", "--branch", remote_branch]).is_err()
        || remote_branch.starts_with('-')
    {
        return Err(AppError::General(format!(
            "'{remote_branch}' is not a valid branch name."
        )));
    }
    let refspec = format!("refs/heads/{branch}:refs/heads/{remote_branch}");
    let mut args = vec!["push"];
    if set_upstream {
        args.push("--set-upstream");
    }
    args.extend([remote, refspec.as_str()]);
    // A tag `push.followTags` sends along is recorded as the remote's (the targeted review of
    // 0.33, I1).
    push_to_remote(root, remote, &args)?;
    Ok(())
}

/// Pushes any local branch (even if not checked out) to a specific remote and remote branch.
/// Optional force mode ("force", "forceWithLease").
pub fn push_branch_to(
    root: &str,
    local_branch: &str,
    remote: &str,
    remote_branch: &str,
    set_upstream: bool,
    force: Option<&str>,
) -> AppResult<String> {
    let local_branch = local_branch.trim();
    let remote = remote.trim();
    let remote_branch = remote_branch
        .trim()
        .strip_prefix("refs/heads/")
        .unwrap_or(remote_branch);
    if remote.is_empty() || remote.starts_with('-') {
        return Err(AppError::General("Choose a remote to push to.".to_string()));
    }
    // A name git refuses, or the check stopped: a push cancelled meanwhile says so, not that
    // the name is wrong.
    let refused = |name: &str| -> AppResult<bool> {
        match git_exec(root, &["check-ref-format", "--branch", name]) {
            Ok(_) => Ok(name.starts_with('-')),
            Err(error) if crate::git::exec::is_cancelled(&error.to_string()) => Err(error),
            Err(_) => Ok(true),
        }
    };
    if refused(local_branch)? {
        return Err(AppError::General(format!(
            "'{local_branch}' is not a valid local branch name."
        )));
    }
    if refused(remote_branch)? {
        return Err(AppError::General(format!(
            "'{remote_branch}' is not a valid remote branch name."
        )));
    }
    let refspec = format!("refs/heads/{local_branch}:refs/heads/{remote_branch}");
    let mut args = vec!["push"];
    if set_upstream {
        args.push("--set-upstream");
    }
    // Never a bare `--force-with-lease`: the background fetch moves the remote-tracking branch,
    // which would make it always pass (see `lease_on_integrated_tip`).
    let lease;
    match force {
        Some("force") | Some("--force") => args.push("--force"),
        Some("forceWithLease") | Some("--force-with-lease") => {
            let tracking = format!("refs/remotes/{remote}/{remote_branch}");
            let remote_ref = format!("refs/heads/{remote_branch}");
            lease = lease_on_integrated_tip(root, local_branch, &tracking, Some(&remote_ref))?;
            args.push(lease.as_str());
        }
        _ => {}
    }
    args.extend([remote, refspec.as_str()]);
    let output = push_to_remote(root, remote, &args)?;
    let msg = if output.trim().is_empty() {
        format!("Pushed '{local_branch}' to '{remote}/{remote_branch}'")
    } else {
        format!(
            "Pushed '{local_branch}' to '{remote}/{remote_branch}': {}",
            output.trim()
        )
    };
    Ok(msg)
}

pub fn push(root: &str, force: Option<&str>) -> AppResult<()> {
    push_with(root, force, false, None)
}

/// Pushes `branch` as [`push`] does, only while it is still the branch checked out: a push asked
/// for one branch (*Force Push…* for 'main', *Push Anyway* after the submodules' question) never
/// pushes another one checked out since, behind a slow push or from a terminal (code review of
/// 2026-11-25, C2). A force push names the branch in its refspec
/// (`<remote> refs/heads/<branch>:<remote ref>`) wherever git's own `git push` would update that
/// remote branch (`%(push)`), so a checkout made after the check changes nothing; where git would
/// refuse a plain push (`push.default=nothing`, `simple` with an upstream of another name), the
/// push stays plain and git says why.
pub fn push_checked_out(root: &str, branch: &str, force: Option<&str>) -> AppResult<()> {
    not_an_option(branch, "branch")?;
    push_with(root, force, false, Some(branch))
}

/// The sentence of a push refused because `branch` is no longer the branch checked out: the
/// one every such refusal says, the retry without hooks and the submodules' question included.
pub fn no_longer_checked_out(branch: &str) -> AppError {
    AppError::Refused(format!(
        "Nothing was pushed: '{branch}' is no longer checked out. Check it out and push again."
    ))
}

/// Pushes the current branch as [`push`] does after its `pre-push` hook refused, this once
/// without it (`git push --no-verify`). When that hook also uploads Git LFS objects (`git lfs
/// pre-push`), they are uploaded first (`git lfs push <remote> <branch>`), so the remote never
/// gets pointers to files it doesn't have.
pub fn push_without_hooks(root: &str) -> AppResult<()> {
    upload_lfs_before_push(root, None, &[])?;
    push_with(root, None, true, None)
}

/// Before a push made without hooks: when the repository's `pre-push` hook uploads Git LFS
/// objects (`git lfs pre-push`, or the repository uses LFS), uploads those `refs` need to
/// `remote` first (`git lfs push <remote> <refs>`), so the remote never gets pointers to files it
/// doesn't have. No `refs`: the branch checked out; no `remote`: where `git push` sends it, read
/// for the first of `refs` (a branch, by its name or as `refs/heads/<name>`). A branch is named in
/// full (`refs/heads/<name>`): a bare name is a tag's when a tag shares it, as for git.
pub fn upload_lfs_before_push(root: &str, remote: Option<&str>, refs: &[String]) -> AppResult<()> {
    let hooks = crate::hooks::active_hooks(root);
    if !crate::hooks::push_needs_lfs_upload(root, &hooks) {
        return Ok(());
    }
    let mut refs = refs.to_vec();
    if refs.is_empty() {
        let branch = current_branch_name(root).ok_or_else(|| {
            AppError::GitError(
                "Cannot push from detached HEAD; check out a local branch first.".to_string(),
            )
        })?;
        refs.push(format!("refs/heads/{branch}"));
    }
    let remote = match remote {
        Some(remote) => remote.to_string(),
        None => push_remote(
            root,
            refs.first()
                .map(|name| name.strip_prefix("refs/heads/").unwrap_or(name)),
        )?,
    };
    for name in std::iter::once(&remote).chain(&refs) {
        not_an_option(name, "push target")?;
    }
    let mut args = vec!["lfs", "push", remote.as_str()];
    args.extend(refs.iter().map(String::as_str));
    git_exec(root, &args)?;
    Ok(())
}

fn push_with(
    root: &str,
    force: Option<&str>,
    no_verify: bool,
    expected: Option<&str>,
) -> AppResult<()> {
    let with_lease = matches!(force, Some("forceWithLease") | Some("--force-with-lease"));
    let mut force_args: Vec<String> = Vec::new();
    match force {
        Some("force") | Some("--force") => force_args.push("--force".into()),
        _ if with_lease => force_args.push("--force-with-lease".into()),
        _ => {}
    }

    let branch = current_branch_name(root).ok_or_else(|| {
        AppError::GitError(
            "Cannot push from detached HEAD; check out a local branch first.".to_string(),
        )
    })?;
    if expected.is_some_and(|expected| expected != branch) {
        return Err(no_longer_checked_out(expected.unwrap_or_default()));
    }

    let upstream_ref = git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(upstream)",
            &format!("refs/heads/{}", branch),
        ],
    )?;
    let upstream_ref = upstream_ref.trim();
    if !upstream_ref.is_empty() {
        // On where the push really goes: a fork's pushRemote, or `push.default=current`, is not
        // the upstream. Read only for a force push.
        let target = if force.is_some() {
            Some(config_entries(root).and_then(|config| push_target(root, &branch, &config)))
        } else {
            None
        };
        if with_lease {
            // Where git can't name it (an upstream in this repository, a mirror): on the
            // upstream, as before.
            force_args = vec![match &target {
                Some(Ok(target)) => lease_on_integrated_tip(
                    root,
                    &branch,
                    &target.tracking,
                    Some(&target.remote_ref),
                )?,
                _ => lease_on_integrated_tip(root, &branch, upstream_ref, None)?,
            }];
        }
        let mut args = vec!["push"];
        if no_verify {
            args.push("--no-verify");
        }
        args.extend(force_args.iter().map(String::as_str));
        // A force push of a branch named by the question: that branch, where git pushes it.
        let refspec;
        if expected.is_some()
            && let Some(Ok(target)) = &target
            && target.git_pushes_here
        {
            refspec = format!("refs/heads/{branch}:{}", target.remote_ref);
            args.extend([target.remote.as_str(), refspec.as_str()]);
        }
        match &target {
            Some(Ok(target)) => push_to_remote(root, &target.remote, &args)?,
            _ => git_exec(root, &args)?,
        };
        return Ok(());
    }

    let remote = push_remote(root, Some(&branch)).map_err(|error| {
        if let AppError::General(_) = error {
            // A name refused because git would read it as an option: said as it is.
            return error;
        }
        let message = if git_exec(root, &["remote"]).is_ok_and(|remotes| remotes.trim().is_empty()) {
            "No remote is configured; add a remote before pushing."
        } else {
            "This branch has no upstream and multiple remotes are configured. Set branch.<name>.pushRemote or remote.pushDefault."
        };
        AppError::GitError(message.to_string())
    })?;

    // No upstream yet, but the remote may have a branch of that name already, which a fetch
    // brought as `<remote>/<branch>`: the lease is on that, never a bare one.
    if with_lease {
        let tracking = format!("refs/remotes/{remote}/{branch}");
        let remote_ref = format!("refs/heads/{branch}");
        force_args = vec![lease_on_integrated_tip(
            root,
            &branch,
            &tracking,
            Some(&remote_ref),
        )?];
    }
    let mut args = vec!["push"];
    if no_verify {
        args.push("--no-verify");
    }
    args.extend(force_args.iter().map(String::as_str));
    // In full: `git push <remote> <name>` refuses a name a tag shares ("src refspec matches more
    // than one"); the upstream set is the same.
    let refspec = format!("refs/heads/{branch}");
    args.extend(["--set-upstream", remote.as_str(), refspec.as_str()]);
    push_to_remote(root, &remote, &args)?;
    Ok(())
}

/// The remote `git push` sends `branch` to: `branch.<name>.pushRemote`, `remote.pushDefault`,
/// `branch.<name>.remote`, then `origin`, as git chooses, or the only remote when there is no
/// `origin`. Without a branch (detached HEAD) only `remote.pushDefault` applies. An error when
/// none of those gives one: no remote, or several and none chosen. A name that starts with `-`
/// is refused: it comes from the repository's configuration, and on the command line git would
/// read `--receive-pack=<command>` as an option and run the command.
pub fn push_remote(root: &str, branch: Option<&str>) -> AppResult<String> {
    if let Some(value) = branch {
        not_an_option(value, "branch")?;
    }
    let remote = configured_push_remote(root, branch)?;
    not_an_option(&remote, "remote")?;
    Ok(remote)
}

fn configured_push_remote(root: &str, branch: Option<&str>) -> AppResult<String> {
    let mut keys = vec!["remote.pushDefault".to_string()];
    if let Some(branch) = branch {
        keys.insert(0, format!("branch.{branch}.pushRemote"));
        keys.push(format!("branch.{branch}.remote"));
    }
    let configured = keys
        .iter()
        .find_map(|key| git_exec(root, &["config", "--get", key]).ok())
        .map(|remote| remote.trim().to_string())
        .filter(|remote| !remote.is_empty() && remote != ".");
    if let Some(remote) = configured {
        return Ok(remote);
    }
    let remotes = git_exec(root, &["remote"])?;
    let names: Vec<&str> = remotes
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    match names[..] {
        [] => Err(AppError::GitError(
            "No remote is configured; add a remote first.".to_string(),
        )),
        [only] => Ok(only.to_string()),
        _ if names.contains(&"origin") => Ok("origin".to_string()),
        _ => Err(AppError::GitError(format!(
            "There are several remotes ({}) and none is set for this branch: set remote.pushDefault.",
            names.join(", ")
        ))),
    }
}

/// The remote tags are pushed to and deleted from: the one `git push` uses for the current
/// branch ([`push_remote`]), so a fork whose branch pushes to `upstream`, or a repository with no
/// `origin`, gets its tags in the same place.
pub fn tag_remote(root: &str) -> AppResult<String> {
    push_remote(root, current_branch_name(root).as_deref())
}

/// The `--force-with-lease=<remote ref>:<sha>` of a safe force push of `branch`, after checking
/// that the remote branch's last known tip (`upstream_ref`, e.g. `refs/remotes/origin/main`) is
/// part of what `branch` has been: its tip now or any commit its reflog went through.
///
/// A bare `--force-with-lease` only compares the remote with `origin/main`, which every fetch
/// moves — the background fetch included — so it would overwrite commits the user never saw.
/// This is what git's `--force-if-includes` checks, done here so it works with any git version.
///
/// `remote_ref` is the branch on the remote the lease is on; `None` is the branch's upstream
/// (`branch.<name>.merge`).
fn lease_on_integrated_tip(
    root: &str,
    branch: &str,
    upstream_ref: &str,
    remote_ref: Option<&str>,
) -> AppResult<String> {
    let local = format!("refs/heads/{branch}");
    let remote_ref = match remote_ref {
        Some(remote_ref) => remote_ref.to_string(),
        None => git_exec(
            root,
            &["config", "--get", &format!("branch.{branch}.merge")],
        )
        .map(|merge| merge.trim().to_string())
        .unwrap_or_else(|_| local.clone()),
    };
    let Ok(tip) = git_exec(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{upstream_ref}^{{commit}}"),
        ],
    ) else {
        // No remote-tracking branch: nothing of the remote's is known here, so the push goes
        // only where the remote has no such branch (an empty expected value). Never a bare
        // lease, which would take whatever a fetch brings meanwhile.
        return Ok(format!("--force-with-lease={remote_ref}:"));
    };
    let tip = tip.trim().to_string();
    let mut history: Vec<String> = git_exec(root, &["log", "-g", "--format=%H", &local])
        .unwrap_or_default()
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    history.push(local.clone());
    history.sort();
    history.dedup();
    // `<tip> ^<history>…`: prints the tip when no state of the branch contained it. Each
    // commit to leave out is written `^<commit>`, which every git reads on `--stdin`: before 2.43
    // git refuses a `--not` there (2.39) or reads it differently (2.42).
    let mut input = format!("{tip}\n");
    for rev in &history {
        input.push('^');
        input.push_str(rev);
        input.push('\n');
    }
    let missing = git_exec_stdin(root, &["rev-list", "-n", "1", "--stdin"], &input)?;
    if !missing.trim().is_empty() {
        let remote_branch = upstream_ref
            .strip_prefix("refs/remotes/")
            .unwrap_or(upstream_ref);
        // The commits no state of the branch had: an old version of one of its own commits (an
        // amend, a rebase) is not one of them (code review of 2026-11-25, B1).
        let unseen = git_exec_stdin(root, &["rev-list", "--count", "--stdin"], &input)
            .map(|count| count.trim().to_string())
            .unwrap_or_else(|_| "some".to_string());
        // CtrlGit's refusal, not git's error: what matters first, since the status bar may show
        // only the start of it (the targeted review of 0.32, minor 18).
        return Err(AppError::Refused(format!(
            "{NOTHING_PUSHED}'{remote_branch}' has {unseen} commit(s) \
             '{branch}' never had, which a force push would delete.{UNLEASED_FORCE_HINT}"
        )));
    }
    Ok(format!("--force-with-lease={remote_ref}:{tip}"))
}

/// How a push refused with nothing sent is said: the lease over commits the branch never had,
/// and a push the remote refused from the drop menu. Shown as it is, never after "… failed:",
/// and as a failure.
pub const NOTHING_PUSHED: &str = "Nothing pushed: ";

/// A ref a push updated on the remote, as git's report names it (`git push` prints one line per
/// ref on its standard error: ` <flag> <summary> <from> -> <to>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushedRef {
    /// The name on the remote, shortened as git prints it (`rel`, `main`).
    pub to: String,
    /// The local name it came from; empty for a deletion.
    pub from: String,
    /// A tag the push created (`[new tag]`), as `push.followTags` sends one with a branch.
    pub new_tag: bool,
    /// Whether it is a branch for sure: git's report names a tag moved by force, or any ref
    /// deleted, as it names a branch.
    pub branch: bool,
}

/// The refs a push updated, read from git's report (its standard error, or the error of a push
/// that failed): the lines flagged ` ` (fast-forward), `+` (forced), `-` (deleted) and `*` (new).
/// A refused ref (`!`) or one already up to date (`=`) is not one. A push the remote refused for
/// one ref may still have updated others: with `push.followTags` the annotated tags of the branch
/// go in the same push (the targeted review of 0.33, I1). git's messages are English
/// (`english_messages`).
pub fn refs_a_push_updated(report: &str) -> Vec<PushedRef> {
    let mut refs = Vec::new();
    for line in report.lines() {
        let mut chars = line.chars();
        let (Some(' '), Some(flag), Some(' ')) = (chars.next(), chars.next(), chars.next()) else {
            continue;
        };
        if !matches!(flag, ' ' | '+' | '-' | '*') {
            continue;
        }
        let rest = chars.as_str().trim_start();
        // The summary: `[new tag]`, `[deleted]`… or `abc..def`.
        let (summary, names) = if rest.starts_with('[') {
            match rest.find(']') {
                Some(end) => (&rest[..=end], rest[end + 1..].trim_start()),
                None => continue,
            }
        } else {
            match rest.split_once(' ') {
                Some((summary, names)) => (summary, names.trim_start()),
                None => continue,
            }
        };
        // Ref names hold no space: what follows the last name is git's reason, `(forced update)`.
        let (from, to) = match names.split_once(" -> ") {
            Some((from, to)) => (from.trim(), to.split(' ').next().unwrap_or_default()),
            None if flag == '-' => ("", names.split(' ').next().unwrap_or_default()),
            None => continue,
        };
        if to.is_empty() {
            continue;
        }
        refs.push(PushedRef {
            to: to.to_string(),
            from: from.to_string(),
            new_tag: flag == '*' && summary == "[new tag]",
            // git shortens the names of branches and tags only: `refs/notes/commits` stays whole.
            branch: (flag == ' ' && !to.starts_with("refs/")) || summary == "[new branch]",
        });
    }
    refs
}

/// What a push whose report is `report` sent, in a few words (*Pushed tag 'rel'*), or `None`
/// when git updated nothing there: a refused push says "Nothing pushed" only then.
pub fn what_a_push_sent(report: &str) -> Option<String> {
    let refs = refs_a_push_updated(report);
    if refs.is_empty() {
        return None;
    }
    let tags: Vec<String> = refs
        .iter()
        .filter(|r| r.new_tag)
        .map(|r| format!("'{}'", r.to))
        .collect();
    let others: Vec<String> = refs
        .iter()
        .filter(|r| !r.new_tag)
        .map(|r| format!("'{}'", r.to))
        .collect();
    let mut parts = Vec::new();
    match tags.len() {
        0 => {}
        1 => parts.push(format!("tag {}", tags[0])),
        _ => parts.push(format!("tags {}", tags.join(", "))),
    }
    if !others.is_empty() {
        parts.push(others.join(", "));
    }
    Some(format!("Pushed {}", parts.join(" and ")))
}

/// What a push refused for its branch sent all the same, as a sentence for the dialog of the
/// refusal: *The tag 'rel' was sent: only the branch was refused.* `None` when git sent nothing.
pub fn sent_beside_a_refused_branch(report: &str) -> Option<String> {
    let refs = refs_a_push_updated(report);
    let named = |of_kind: fn(&PushedRef) -> bool| -> Vec<String> {
        refs.iter()
            .filter(|r| of_kind(r))
            .map(|r| format!("'{}'", r.to))
            .collect()
    };
    // As many names as a line takes: a first push may send hundreds of tags.
    let said = |what: &str, names: Vec<String>| match names.as_slice() {
        [] => None,
        [one] => Some((format!("{what} {one}"), false)),
        [first, second, third, rest @ ..] if !rest.is_empty() => Some((
            format!("{what}s {first}, {second}, {third} and {} more", rest.len()),
            true,
        )),
        more => Some((format!("{what}s {}", more.join(", ")), true)),
    };
    let parts: Vec<(String, bool)> = [
        said("tag", named(|r| r.new_tag)),
        said("branch", named(|r| r.branch)),
        said("ref", named(|r| !r.new_tag && !r.branch)),
    ]
    .into_iter()
    .flatten()
    .collect();
    let many = match parts.as_slice() {
        [] => return None,
        [(_, many)] => *many,
        _ => true,
    };
    let what: Vec<String> = parts.into_iter().map(|(what, _)| what).collect();
    let what = what.join(" and the ").replace("branchs ", "branches ");
    let was = if many { "were" } else { "was" };
    Some(format!(
        "The {what} {was} sent: only the branch was refused."
    ))
}

/// A refusal that starts with [`NOTHING_PUSHED`], said after what the push sent all the same
/// (`report`, git's words): *Pushed tag 'rel'; not done: …*. As it is when git sent nothing.
pub fn refusal_after_what_was_sent(report: &str, refusal: String) -> String {
    match (
        what_a_push_sent(report),
        refusal.strip_prefix(NOTHING_PUSHED),
    ) {
        (Some(sent), Some(rest)) => format!("{sent}; not done: {rest}"),
        _ => refusal,
    }
}

/// Records in the remote tag list ([`crate::remote_tags`]) the tags a push to `remote` created,
/// read from its report: the label of a tag sent with `push.followTags` shows it published
/// without waiting for the next fetch. Their commits are read in one `git rev-parse` (a run of
/// them past the command line's length), and the list is written once, however many tags went
/// (a first push of a repository with a thousand tags sends them all). A tag whose commit can't
/// be read is left to that fetch.
fn remember_tags_sent(root: &str, remote: &str, report: &str) {
    let sent: Vec<(String, String)> = refs_a_push_updated(report)
        .into_iter()
        .filter(|r| r.new_tag)
        .map(|r| {
            let local = if r.from.is_empty() {
                r.to.clone()
            } else {
                r.from.clone()
            };
            (local, r.to)
        })
        .collect();
    if sent.is_empty() {
        return;
    }
    let revisions: Vec<String> = sent
        .iter()
        .map(|(local, _)| format!("refs/tags/{local}^{{commit}}"))
        .collect();
    let mut commits: Vec<String> = Vec::with_capacity(sent.len());
    for batch in super::index::command_line_batches(&revisions) {
        let mut args = vec!["rev-parse"];
        args.extend(batch.iter().map(String::as_str));
        match git_exec(root, &args) {
            Ok(out) if out.lines().count() == batch.len() => {
                commits.extend(out.lines().map(|l| l.trim().to_string()));
            }
            // One of them is not a commit (a tag of a tree): those of this run wait for the
            // next fetch, as they would have one by one.
            _ => commits.extend(batch.iter().map(|_| String::new())),
        }
    }
    let known: Vec<(String, String)> = sent
        .into_iter()
        .zip(commits)
        .filter(|(_, commit)| !commit.is_empty())
        .map(|((_, tag), commit)| (tag, commit))
        .collect();
    let _ = crate::remote_tags::remember_remote_tags(root, remote, &known);
}

/// `git push <args>` to `remote`, remembering the tags it created there ([`remember_tags_sent`]),
/// whether the push succeeded or was refused for another ref. Returns git's standard output.
fn push_to_remote(root: &str, remote: &str, args: &[&str]) -> AppResult<String> {
    match crate::git::exec::git_exec_with_stderr(root, args) {
        Ok((stdout, stderr)) => {
            remember_tags_sent(root, remote, &stderr);
            Ok(stdout)
        }
        Err(error) => {
            remember_tags_sent(root, remote, &error.to_string());
            Err(error)
        }
    }
}

/// What a lease refused for commits the branch never had suggests: where no plain `--force` is
/// offered (the drop menu's force push), the caller says something else instead.
pub const UNLEASED_FORCE_HINT: &str =
    " Pull them first, or use Force Push (--force) if they must go.";

/// How many of the commits only the remote has [`explain_push_refusal`] lists.
pub const REFUSAL_LIST: usize = 200;

/// How many commits never in the branch [`explain_push_refusal`] walks when the remote has more
/// than [`REFUSAL_LIST`] of its own: a bound on what it keeps, not on what it lists.
const NEVER_HAD_SCAN: usize = 10_000;

/// Up to how many commits only the branch has [`explain_push_refusal`] reads for the commits
/// they re-apply (their `-x` lines, their patch ids): beyond, none is taken as re-applied.
const REAPPLIED_SCAN: usize = 1_000;

/// The commits `tips` reach and none of `hidden` does (`git rev-list --stdin`, the revisions on
/// its standard input: a reflog can hold more than a command line), at most `limit` of them.
/// `hidden` are revisions (commits or names), each written `^<revision>`.
fn commits_not_reached(
    root: &str,
    tips: &[&str],
    hidden: &[String],
    limit: Option<usize>,
) -> AppResult<std::collections::HashSet<String>> {
    let mut input = String::new();
    for tip in tips {
        input.push_str(tip);
        input.push('\n');
    }
    // `^<commit>`, never a `--not` line: git before 2.43 refuses it on `--stdin` or reads it
    // differently.
    for rev in hidden {
        input.push('^');
        input.push_str(rev);
        input.push('\n');
    }
    let max = limit.map(|n| format!("--max-count={n}"));
    let mut args = vec!["rev-list"];
    args.extend(max.as_deref());
    args.push("--stdin");
    Ok(git_exec_stdin(root, &args, &input)?
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect())
}

/// The commits `messages` say they were cherry-picked from: the full id of each
/// `(cherry picked from commit <id>)` line `git cherry-pick -x` writes.
fn cherry_picked_from(messages: &str) -> std::collections::HashSet<String> {
    const SAID: &str = "(cherry picked from commit ";
    messages
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix(SAID)?;
            let id = rest.strip_suffix(')')?;
            (matches!(id.len(), 40 | 64) && id.chars().all(|c| c.is_ascii_hexdigit()))
                .then(|| id.to_ascii_lowercase())
        })
        .collect()
}

/// Those of `commits` that change something (`git diff-tree --stdin`, which prints a commit only
/// when it has changes; a merge prints nothing). `git cherry` gives every empty commit the same
/// patch id, so an empty commit of the branch would stand for any empty commit of a colleague,
/// one pulled and dropped included, and replacing the remote would delete it (counter-review of
/// 2026-11-25): an empty commit is known as re-applied by its `-x` line only, which *Integrate
/// and Replace* writes.
fn changing_something(root: &str, commits: Vec<String>) -> AppResult<Vec<String>> {
    if commits.is_empty() {
        return Ok(commits);
    }
    let mut input = commits.join("\n");
    input.push('\n');
    let printed = git_exec_stdin(
        root,
        &["diff-tree", "--stdin", "-r", "--root", "--name-only"],
        &input,
    )?;
    let printed: std::collections::HashSet<&str> = printed.lines().map(str::trim).collect();
    Ok(commits
        .into_iter()
        .filter(|id| printed.contains(id.as_str()))
        .collect())
}

/// A commit the remote branch has and the local one hasn't, as a rejected push explains it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteOnlyCommit {
    pub id: String,
    pub summary: String,
    pub author: String,
    /// Authored with the repository's `user.email`.
    pub mine: bool,
    /// Part of the branch here at some point: its tip, or a commit its reflog went through.
    pub had: bool,
    /// Re-applied in the branch: a commit of the branch names it as the one it was cherry-picked
    /// from (`git cherry-pick -x`, as *Integrate and Replace* does), or makes the same change
    /// (the same patch id, as `git cherry` finds it).
    pub reapplied: bool,
    /// A merge commit (more than one parent).
    pub merge: bool,
}

impl RemoteOnlyCommit {
    /// Whether replacing the remote branch loses nothing of it: an old version of the user's own
    /// commit, or one already re-applied in the branch.
    ///
    /// Someone else's commit the branch had through a merge of the user's, since undone, is not
    /// counted, even when another remote-tracking branch still has it (second counter-review of
    /// 24/11/2026): a `git pull` merge puts the colleague's commits pushed onto this very branch
    /// off its first-parent line too, and a remote-tracking branch may be one the server deleted
    /// long ago (third counter-review of 24/11/2026, F2 and F3).
    pub fn replaced_safely(&self) -> bool {
        (self.had && self.mine) || self.reapplied
    }
}

/// What the commits only the remote has are, which decides what a rejected push offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalKind {
    /// Every one is the user's and was in the branch here: it was rewritten here (amend, reword,
    /// rebase, squash, reset, undo). A force push replaces the old version; a pull would bring it
    /// back.
    Rewritten,
    /// All the user's, some never in the branch here: pushed from another computer of theirs, or
    /// an older version of a branch deleted and created again. Pull first; replacing it is a
    /// second, confirmed step.
    OwnUnverified,
    /// Some are someone else's — never in the branch, or pulled and then dropped by a reset: a
    /// pull brings them in. `rewritten_too` when the branch also dropped commits of the user's it
    /// had, which a pull brings back as well.
    Others { rewritten_too: bool },
    /// Nothing known only to the remote: the remote-tracking branch is behind the remote and
    /// could not be fetched.
    Unknown,
}

/// Why `git push` of `branch` was refused as *non-fast-forward* / *fetch first*: the commits
/// only `remote_branch` has, each with whether the branch had it and who wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushRefusal {
    pub branch: String,
    /// The remote-tracking branch of where the push goes, `origin/feature`.
    pub remote_branch: String,
    /// Its commit: what a replacing push leases on ([`push_replacing`]).
    pub tip: String,
    /// The commits only the remote has, newest first, at most [`REFUSAL_LIST`].
    pub remote_only: Vec<RemoteOnlyCommit>,
    /// Whether there are more than [`REFUSAL_LIST`].
    pub more: bool,
    /// How many commits the branch has that the remote branch hasn't: what a push sends.
    pub ahead: usize,
}

impl PushRefusal {
    pub fn kind(&self) -> RefusalKind {
        if self.remote_only.is_empty() {
            return RefusalKind::Unknown;
        }
        let rewritten_here = self.remote_only.iter().any(|c| c.had && c.mine);
        if !self.more
            && rewritten_here
            && self
                .remote_only
                .iter()
                .all(RemoteOnlyCommit::replaced_safely)
        {
            RefusalKind::Rewritten
        } else if !self.more
            && self
                .remote_only
                .iter()
                .all(|c| c.mine || c.replaced_safely())
        {
            RefusalKind::OwnUnverified
        } else {
            RefusalKind::Others {
                rewritten_too: rewritten_here,
            }
        }
    }

    /// The commits *Integrate and Replace* re-applies on the new version, oldest first, when it
    /// can: the branch was rewritten here and someone pushed on top of the old version
    /// ([`RefusalKind::Others`] with `rewritten_too`), every commit is listed, none of those to
    /// re-apply is a merge, and every other commit is one replacing loses nothing of
    /// ([`RemoteOnlyCommit::replaced_safely`]) — a colleague's commit pulled and then dropped
    /// by a reset would be deleted, so then it is not offered.
    pub fn to_integrate(&self) -> Option<Vec<&RemoteOnlyCommit>> {
        // The commits not listed are not known: one of them may be a colleague's pulled and
        // dropped (third counter-review of 24/11/2026, F1).
        if self.more
            || self.kind()
                != (RefusalKind::Others {
                    rewritten_too: true,
                })
        {
            return None;
        }
        let picked: Vec<&RemoteOnlyCommit> = self
            .remote_only
            .iter()
            .rev()
            .filter(|c| !c.had && !c.reapplied)
            .collect();
        let rest_safe = self
            .remote_only
            .iter()
            .all(|c| c.replaced_safely() || (!c.had && !c.reapplied));
        (!picked.is_empty() && rest_safe && picked.iter().all(|c| !c.merge)).then_some(picked)
    }
}

/// The repository's configuration, once (`git config -z --list`): key (section and name in
/// lower case, as git prints them) and value, in the order git reads them.
fn config_entries(root: &str) -> AppResult<Vec<(String, String)>> {
    let raw = git_exec(root, &["config", "-z", "--list"])?;
    Ok(raw
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .map(|entry| match entry.split_once('\n') {
            Some((key, value)) => (key.to_string(), value.to_string()),
            None => (entry.to_string(), "true".to_string()),
        })
        .collect())
}

/// The last value of `key` (the one git uses).
fn config_value<'a>(config: &'a [(String, String)], key: &str) -> Option<&'a str> {
    config
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// Where `git push` of `branch` goes, as git decides it.
struct PushTarget {
    /// The remote it pushes to.
    remote: String,
    /// The branch it updates there (`refs/heads/…`).
    remote_ref: String,
    /// The remote-tracking branch that shows it here.
    tracking: String,
    /// Whether the branch has an upstream (`branch.<name>.remote` and `.merge`).
    has_upstream: bool,
    /// Whether a plain `git push` of the branch updates `remote_ref` on `remote`: git's own
    /// `%(push)` names `tracking`, or the push goes to another remote than the upstream's with
    /// `push.default=simple`, which git then does as `current` while `%(push)` stays empty (a
    /// fork's `pushRemote`; counter-review of 2026-11-25). Not where git refuses a plain push
    /// (`push.default=nothing`, `simple` with an upstream of another name).
    git_pushes_here: bool,
}

/// [`PushTarget`] of `branch`, as `git push` without arguments decides it. The remote is git's
/// own answer (`%(push:remotename)`: `branch.<name>.pushRemote`, `remote.pushDefault`,
/// `branch.<name>.remote`, `origin`). A push refspec of that remote (`remote.<name>.push`, as
/// `refs/heads/*:refs/heads/users/me/*`) gives the branch updated (`%(push:remoteref)`);
/// otherwise, pushing to the upstream's remote with `push.default` other than `current` /
/// `matching`, it is the upstream's (`branch.<name>.merge`), and else (a fork's pushRemote, no
/// upstream, `push.default=current`) the one of the same name. An error when git pushes into this
/// repository (upstream `.`), mirrors the remote, or the branch has no remote-tracking branch
/// under `refs/remotes/`: no explanation then.
fn push_target(root: &str, branch: &str, config: &[(String, String)]) -> AppResult<PushTarget> {
    let refs = git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(upstream)%00%(push:remotename)%00%(push:remoteref)%00%(push)",
            &format!("refs/heads/{branch}"),
        ],
    )?;
    let mut fields = refs.trim_end_matches(['\n', '\r']).split('\0');
    let upstream = fields.next().unwrap_or_default().to_string();
    let git_remote = fields.next().unwrap_or_default().to_string();
    let push_ref = fields.next().unwrap_or_default().to_string();
    let push_tracking = fields.next().unwrap_or_default().to_string();
    let git_push = push_tracking.clone();

    let up_remote = config_value(config, &format!("branch.{branch}.remote"))
        .filter(|remote| !remote.is_empty());
    let merge = config_value(config, &format!("branch.{branch}.merge")).filter(|m| !m.is_empty());
    let remote = if git_remote.is_empty() {
        // No answer from git (no upstream, no pushDefault): the only remote, or `origin`.
        let mut remotes: Vec<&str> = config
            .iter()
            .filter_map(|(key, _)| {
                let rest = key.strip_prefix("remote.")?;
                ["url", "pushurl", "fetch"]
                    .iter()
                    .find_map(|name| rest.strip_suffix(&format!(".{name}")[..]))
            })
            .collect();
        remotes.sort_unstable();
        remotes.dedup();
        match remotes[..] {
            [only] => only.to_string(),
            _ if remotes.contains(&"origin") => "origin".to_string(),
            [] => {
                return Err(AppError::GitError(
                    "No remote is configured; add a remote first.".to_string(),
                ));
            }
            _ => {
                return Err(AppError::GitError(
                    "This branch has no upstream and several remotes are configured: set remote.pushDefault.".to_string(),
                ));
            }
        }
    } else {
        git_remote
    };
    if remote == "." {
        return Err(AppError::General(format!(
            "'{branch}' pushes into this repository, not to a remote."
        )));
    }
    not_an_option(&remote, "remote")?;
    if config_value(config, &format!("remote.{remote}.mirror")).is_some_and(|v| v == "true") {
        return Err(AppError::General(format!(
            "'{remote}' is a mirror: a push updates every branch there."
        )));
    }
    let has_upstream = up_remote.is_some_and(|r| r != ".") && merge.is_some();
    let push_default = config_value(config, "push.default")
        .unwrap_or("simple")
        .to_ascii_lowercase();
    let push_refspec = !push_ref.is_empty();
    let (remote_ref, tracking) = if !push_ref.is_empty() {
        (push_ref, push_tracking)
    } else if let (Some(up_remote), Some(merge)) = (up_remote, merge)
        && up_remote == remote
        && !matches!(push_default.as_str(), "current" | "matching")
    {
        let tracking = if upstream.is_empty() {
            format!(
                "refs/remotes/{remote}/{}",
                merge.strip_prefix("refs/heads/").unwrap_or(merge)
            )
        } else {
            upstream
        };
        (merge.to_string(), tracking)
    } else {
        (
            format!("refs/heads/{branch}"),
            format!("refs/remotes/{remote}/{branch}"),
        )
    };
    if !tracking.starts_with("refs/remotes/") || !remote_ref.starts_with("refs/heads/") {
        return Err(AppError::General(format!(
            "'{branch}' pushes to '{remote_ref}', which no remote-tracking branch shows here."
        )));
    }
    let triangular_simple = !push_refspec
        && push_default == "simple"
        && up_remote.is_some_and(|up| up != remote)
        && remote_ref == format!("refs/heads/{branch}");
    let git_pushes_here = (!git_push.is_empty() && git_push == tracking) || triangular_simple;
    Ok(PushTarget {
        remote,
        remote_ref,
        tracking,
        has_upstream,
        git_pushes_here,
    })
}

/// Where a push of `branch` goes, as a refused push explains it ([`explain_push_refusal`]):
/// what *Confirm Force Push* names (code review of 2026-11-25, M3: a fork's `pushRemote` was
/// confirmed as the upstream).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushDestination {
    /// The remote it pushes to.
    pub remote: String,
    /// The branch it updates there, `main`.
    pub remote_branch: String,
    /// Its remote-tracking branch, `fork/main`.
    pub tracking: String,
    /// Whether the remote-tracking branch exists here: what the remote branch had when last
    /// fetched is known.
    pub known: bool,
}

/// [`PushDestination`] of `branch`: git's `%(push:remotename)` and `%(push:remoteref)`, then
/// `push.default`, as [`explain_push_refusal`] reads them. Run on a thread, never per frame.
pub fn push_destination(root: &str, branch: &str) -> AppResult<PushDestination> {
    not_an_option(branch, "branch")?;
    let config = config_entries(root)?;
    let target = push_target(root, branch, &config)?;
    let known = super::branch::reference_exists(root, &target.tracking);
    Ok(PushDestination {
        remote_branch: target
            .remote_ref
            .strip_prefix("refs/heads/")
            .unwrap_or(&target.remote_ref)
            .to_string(),
        tracking: target
            .tracking
            .strip_prefix("refs/remotes/")
            .unwrap_or(&target.tracking)
            .to_string(),
        remote: target.remote,
        known,
    })
}

/// The branch checked out among `branches`, when it was rewritten here after it was pushed and
/// its upstream, as last fetched, still has the old version: [`RefusalKind::Rewritten`] known
/// before any push, so the toolbar offers to replace it (`inproc_push::rewritten_here`, in
/// process, its reflog read only when the branch is behind its upstream). With in-process reads
/// off, or anything it can't follow, `None`: a refused push still explains itself.
pub fn rewritten_here(root: &str, branches: &[Branch]) -> Option<PushRefusal> {
    let branch = branches.iter().find(|b| b.current)?;
    let upstream = branch.upstream.as_ref()?;
    let behind = usize::try_from(upstream.behind).ok()?;
    if upstream.gone || behind == 0 || behind > REFUSAL_LIST || !crate::git::inproc::enabled() {
        return None;
    }
    let ahead = usize::try_from(upstream.ahead).unwrap_or(0);
    crate::git::inproc_push::rewritten_here(root, &branch.name, ahead)
        .inspect_err(|e| log::debug!("whether '{}' was rewritten here: {e}", branch.name))
        .ok()
        .flatten()
}

/// Brings the remote branch `git push` of `branch` updates into its remote-tracking branch
/// (`git fetch <remote> +<branch>:<tracking>`), after a refused push: the remote may have
/// commits no fetch brought yet (*fetch first*, or a *non-fast-forward* whose new commits came
/// through another branch), which [`explain_push_refusal`] has to see. From where the push goes:
/// a remote whose pushes go to another URL than its fetches read (`pushurl`, a mirror read and
/// the real repository written) is fetched from that URL, as `git push` itself updates the
/// remote-tracking branch from there. Read from the fetch URL, a mirror behind showed the same
/// commits again and again, and the replacement's lease on them was refused each time (*stale
/// info*: plan after review 2026-11-25, phase 7).
pub fn fetch_push_target(root: &str, branch: &str) -> AppResult<()> {
    not_an_option(branch, "branch")?;
    let config = config_entries(root)?;
    let target = push_target(root, branch, &config)?;
    let refspec = format!("+{}:{}", target.remote_ref, target.tracking);
    let source = match other_push_url(root, &target.remote, &config)? {
        Some(url) => url,
        None => target.remote.clone(),
    };
    git_exec(
        root,
        &[
            "fetch",
            "--no-write-fetch-head",
            "--quiet",
            "--no-recurse-submodules",
            // The URL is the repository's to choose: never read as an option (code review
            // 2026-11-26, C1).
            "--end-of-options",
            &source,
            &refspec,
        ],
    )?;
    Ok(())
}

/// The URL `git push` to `remote` goes to when the settings may send it elsewhere than fetches
/// read: a `remote.<remote>.pushurl`, or a `url.<base>.pushInsteadOf` (`git remote get-url
/// --push`, the first one: one process, only then). `None` otherwise, and when they are the
/// same.
fn other_push_url(
    root: &str,
    remote: &str,
    config: &[(String, String)],
) -> AppResult<Option<String>> {
    let has_push_url = config_value(config, &format!("remote.{remote}.pushurl")).is_some();
    let rewritten = config
        .iter()
        .any(|(key, _)| key.starts_with("url.") && key.ends_with(".pushinsteadof"));
    if !has_push_url && !rewritten {
        return Ok(None);
    }
    // Only the line's end taken off: a URL may start with a space, and `" --upload-pack=…"`
    // trimmed would be an option (code review 2026-11-26, C1).
    let first = |output: String| output.lines().next().unwrap_or_default().to_string();
    let push = first(git_exec(
        root,
        &["remote", "get-url", "--push", "--", remote],
    )?);
    let fetch = first(git_exec(root, &["remote", "get-url", "--", remote])?);
    Ok((!push.is_empty() && push != fetch).then_some(push))
}

/// Explains a push of `branch` refused because the remote has commits it hasn't: each commit
/// only the remote-tracking branch of where the push goes has, whether the branch had it (its
/// tip or its reflog, as [`lease_on_integrated_tip`] checks) and whether it is the user's
/// (`user.email`). Read once, after git refused, never per frame.
pub fn explain_push_refusal(root: &str, branch: &str) -> AppResult<PushRefusal> {
    not_an_option(branch, "branch")?;
    let config = config_entries(root)?;
    let target = push_target(root, branch, &config)?;
    let tip = git_exec(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{}^{{commit}}", target.tracking),
        ],
    )?
    .trim()
    .to_string();
    let local = format!("refs/heads/{branch}");
    let me = config_value(&config, "user.email")
        .map(|email| email.trim().to_lowercase())
        .unwrap_or_default();

    // The commits only the remote has, newest first: what the dialogs list.
    let limit = format!("--max-count={}", REFUSAL_LIST + 1);
    let log = git_exec(
        root,
        &[
            "log",
            &limit,
            "--encoding=UTF-8",
            "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%s",
            &tip,
            "--not",
            &local,
            "--",
        ],
    )?;
    let mut remote_only: Vec<RemoteOnlyCommit> = log
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(5, '\u{1f}');
            let id = fields.next()?.trim().to_string();
            let parents = fields.next()?.split_whitespace().count();
            let author = fields.next()?.to_string();
            let email = fields.next()?.trim().to_lowercase();
            let summary = fields.next().unwrap_or_default().to_string();
            Some(RemoteOnlyCommit {
                had: false,
                mine: !me.is_empty() && email == me,
                reapplied: false,
                merge: parents > 1,
                id,
                summary,
                author,
            })
        })
        .collect();
    let more = remote_only.len() > REFUSAL_LIST;
    remote_only.truncate(REFUSAL_LIST);

    // Which of them the branch had: those a state it went through reaches (its reflog, as
    // `git log -g` lists it, and its tip). What no state reaches is among the commits only the
    // remote has, so at most REFUSAL_LIST of them unless there are more; then the walk stops at
    // NEVER_HAD_SCAN, and a commit listed that it did not reach is taken as never had, which
    // only makes the dialogs more careful (counter-review of 24/11/2026: a remote branch with a
    // huge foreign history put it all in memory).
    let mut history: Vec<String> = git_exec(root, &["log", "-g", "--format=%H", &local])
        .unwrap_or_default()
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    history.push(local.clone());
    history.sort();
    history.dedup();
    let never = commits_not_reached(
        root,
        &[tip.as_str()],
        &history,
        more.then_some(NEVER_HAD_SCAN),
    )?;
    let complete = !more || never.len() < NEVER_HAD_SCAN;
    for commit in &mut remote_only {
        commit.had = complete && !never.contains(&commit.id);
    }

    let ahead = git_exec(root, &["rev-list", "--count", &format!("{tip}..{local}")])
        .ok()
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0);

    // Commits re-applied in the branch: a commit of the branch says it was cherry-picked from it
    // (`-x`, as *Integrate and Replace* does), so after a conflict resolved there the next push
    // still knows them; or makes the same change (`git cherry`: the same patch id), so a commit
    // picked by hand is never picked again into an empty cherry-pick (third counter-review of
    // 24/11/2026, F4). Someone else's commit the branch had counts too: pulled, then rewritten by
    // a reword or a rebase below it, it is in the branch again under a new id, and replacing the
    // remote loses nothing of it (code review of 2026-11-25, M2). Only when the branch's own
    // commits are few enough to read.
    if !more && ahead <= REAPPLIED_SCAN && remote_only.iter().any(|c| !(c.had && c.mine)) {
        let messages = git_exec(
            root,
            &[
                "log",
                "--fixed-strings",
                "--grep=(cherry picked from commit ",
                "--encoding=UTF-8",
                "--format=%B%x00",
                &local,
                "--not",
                &tip,
                "--",
            ],
        )?;
        let mut picked = cherry_picked_from(&messages);
        let same_change: Vec<String> = git_exec(root, &["cherry", &local, &tip])?
            .lines()
            .filter_map(|line| line.strip_prefix("- "))
            .map(|id| id.trim().to_string())
            .collect();
        picked.extend(changing_something(root, same_change)?);
        for commit in &mut remote_only {
            commit.reapplied = !(commit.had && commit.mine) && picked.contains(&commit.id);
        }
    }

    Ok(PushRefusal {
        branch: branch.to_string(),
        remote_branch: target
            .tracking
            .strip_prefix("refs/remotes/")
            .unwrap_or(&target.tracking)
            .to_string(),
        tip,
        remote_only,
        more,
        ahead,
    })
}

/// Force-pushes `branch`, which must still be the one checked out, where `git push` sends it,
/// only while the remote branch is still at `expected_tip`
/// (`git push --force-with-lease=<remote ref>:<expected_tip> <remote> <branch>:<remote ref>`):
/// the commit the user saw listed before choosing to replace it. If anyone pushed since, git
/// refuses (*stale info*). Without an upstream the branch becomes the upstream.
pub fn push_replacing(root: &str, branch: &str, expected_tip: &str) -> AppResult<()> {
    let expected_tip = expected_tip.trim();
    if expected_tip.is_empty() || !expected_tip.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::General(format!(
            "'{expected_tip}' is not a commit id."
        )));
    }
    not_an_option(branch, "branch")?;
    let current = current_branch_name(root).unwrap_or_default();
    if current != branch {
        return Err(no_longer_checked_out(branch));
    }
    let config = config_entries(root)?;
    let target = push_target(root, branch, &config)?;
    let lease = format!("--force-with-lease={}:{expected_tip}", target.remote_ref);
    let refspec = format!("refs/heads/{branch}:{}", target.remote_ref);
    let mut args = vec!["push", lease.as_str()];
    if !target.has_upstream {
        args.push("--set-upstream");
    }
    args.extend([target.remote.as_str(), refspec.as_str()]);
    push_to_remote(root, &target.remote, &args)?;
    Ok(())
}

/// Why [`integrate_and_replace`] stopped.
#[derive(Debug)]
pub enum IntegrateError {
    /// Before or while re-applying the commits: nothing changed, or a cherry-pick is in
    /// progress (a conflict), to resolve and continue as any other.
    Picking(AppError),
    /// The commits are re-applied on the branch, but the force push failed (the remote moved
    /// since it was last fetched: *stale info*).
    Pushing(AppError),
}

impl std::fmt::Display for IntegrateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IntegrateError::Picking(e) | IntegrateError::Pushing(e) => write!(f, "{e}"),
        }
    }
}

/// *Integrate and Replace*: someone pushed `commits` on top of the old version of `branch`,
/// which was rewritten here. They are re-applied on the branch as it is now, oldest first, each
/// saying which commit it was picked from (`git cherry-pick -x`, so that a conflict resolved
/// and continued leaves them known as re-applied: [`RemoteOnlyCommit::reapplied`]), then the
/// remote branch is replaced with a lease on `expected_tip` ([`push_replacing`]). `branch` must
/// be the one checked out.
pub fn integrate_and_replace(
    root: &str,
    branch: &str,
    commits: &[String],
    expected_tip: &str,
) -> Result<(), IntegrateError> {
    not_an_option(branch, "branch").map_err(IntegrateError::Picking)?;
    if commits.is_empty()
        || commits
            .iter()
            .any(|c| c.is_empty() || !c.chars().all(|ch| ch.is_ascii_hexdigit()))
    {
        return Err(IntegrateError::Picking(AppError::General(
            "No commits to integrate.".to_string(),
        )));
    }
    let current = current_branch_name(root).unwrap_or_default();
    if current != branch {
        return Err(IntegrateError::Picking(AppError::General(format!(
            "Nothing was integrated: '{branch}' is no longer checked out. Check it out and push again."
        ))));
    }
    // Before the marker is written over: one of a series stopped here may be there.
    super::refuse_during_an_operation(root, "integrate and push")
        .map_err(IntegrateError::Picking)?;
    // Kept until the picks are done: a pick stopped at a conflict and resolved to nothing is
    // kept empty when continued, as the picks that did not stop ([`INTEGRATE_MARKER`]).
    let marker = crate::git::gitdir::resolve_git_dirs(std::path::Path::new(root))
        .map(|dirs| dirs.git_dir.join(INTEGRATE_MARKER));
    if let Some(folder) = marker.as_deref().and_then(Path::parent) {
        let ids = format!("{}\n", commits.join("\n"));
        let _ = crate::git::gitdir::write_own_file(folder, INTEGRATE_MARKER, &ids);
    }
    let picked = super::cherry_pick_recording_origin(root, commits);
    // Refused before it started (something staged): there is nothing the marker is about.
    let stopped =
        picked.is_err() && crate::git::gitdir::detect_operation(Path::new(root)).is_some();
    if let Some(marker) = &marker
        && !stopped
    {
        let _ = std::fs::remove_file(marker);
    }
    picked.map_err(IntegrateError::Picking)?;
    push_replacing(root, branch, expected_tip).map_err(IntegrateError::Pushing)
}

/// In the Git directory while *Integrate and Replace* re-applies commits: their ids, one a line.
/// A pick of theirs stopped at a conflict and resolved to nothing is then kept as an empty
/// commit when continued ([`crate::ops::continue_operation`]), with its `-x` line, as the picks
/// that did not stop are: skipped, it would be offered again at every push (counter-review of
/// 2026-11-25). A cherry-pick of anything else continues as git's does.
pub const INTEGRATE_MARKER: &str = "ctrlgit-integrate";

/// Whether the cherry-pick stopped in `root` is one of *Integrate and Replace*'s whose result is
/// empty: kept as such when continued.
pub(super) fn integrate_pick_left_empty(root: &str) -> bool {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(std::path::Path::new(root)) else {
        return false;
    };
    let read = |name: &str| crate::git::gitdir::state_text(&dirs.git_dir.join(name)).ok();
    let (Some(marker), Some(picking)) = (read(INTEGRATE_MARKER), read("CHERRY_PICK_HEAD")) else {
        return false;
    };
    let picking = picking.trim();
    marker.lines().any(|id| id.trim() == picking)
        && git_exec(root, &["diff", "--cached", "--name-only", "HEAD", "--"])
            .is_ok_and(|staged| staged.trim().is_empty())
}

/// Adds a new git remote: `git remote add <name> <url>`.
pub fn add_remote(root: &str, name: &str, url: &str) -> AppResult<()> {
    let name = name.trim();
    let url = url.trim();
    if name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    if name.starts_with("-")
        || name.contains(" ")
        || name.contains("	")
        || name.contains(
            "
",
        )
    {
        return Err(AppError::General(format!(
            "Invalid remote name: \x27{name}\x27"
        )));
    }
    if url.is_empty() {
        return Err(AppError::General("Remote URL cannot be empty".to_string()));
    }
    git_exec(root, &["remote", "add", name, url])?;
    Ok(())
}

/// Renames an existing git remote: `git remote rename <old_name> <new_name>`.
pub fn rename_remote(root: &str, old_name: &str, new_name: &str) -> AppResult<()> {
    let old_name = old_name.trim();
    let new_name = new_name.trim();
    if old_name.is_empty() || new_name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    if new_name.starts_with("-")
        || new_name.contains(" ")
        || new_name.contains("	")
        || new_name.contains(
            "
",
        )
    {
        return Err(AppError::General(format!(
            "Invalid remote name: \x27{new_name}\x27"
        )));
    }
    not_an_option(old_name, "remote")?;
    git_exec(root, &["remote", "rename", old_name, new_name])?;
    Ok(())
}

/// Changes the fetch and optional push URL for a remote: `git remote set-url <name> <new_url>`.
/// Without a push URL of its own (`push_url` `None`, empty or the fetch URL), git pushes to the
/// fetch URL: every `remote.<name>.pushurl` of the repository goes (`git config --unset-all`),
/// or pushes would keep going to the old address. A push URL already among them leaves them as
/// they are (several stay several); another replaces them (`git remote set-url --push`, which
/// git refuses over several), as the dialog shows one (M1, plan 0.34 phase 2, approved by
/// Matteo on 17/12/2026).
pub fn set_remote_url(
    root: &str,
    name: &str,
    new_url: &str,
    push_url: Option<&str>,
) -> AppResult<()> {
    let name = name.trim();
    let new_url = new_url.trim();
    if name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    if new_url.is_empty() {
        return Err(AppError::General("Remote URL cannot be empty".to_string()));
    }
    not_an_option(name, "remote")?;
    git_exec(root, &["remote", "set-url", name, new_url])?;
    let key = format!("remote.{name}.pushurl");
    // The repository's own (`--local`: one in the user's file is not this dialog's to remove),
    // listed whole: `--get-all` exits 1 when there is none. git prints the key's section and
    // name in lower case, the remote's name as it is.
    let listing = git_exec(root, &["config", "--local", "-z", "--list"])?;
    let configured: Vec<&str> = crate::git::parse::config_z_entries(&listing)
        .filter(|(entry, _)| *entry == key)
        .map(|(_, url)| url.trim())
        .filter(|url| !url.is_empty())
        .collect();
    match push_url
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != new_url)
    {
        Some(push) if configured.contains(&push) => {}
        Some(push) => {
            if !configured.is_empty() {
                git_exec(root, &["config", "--local", "--unset-all", &key])?;
            }
            git_exec(root, &["remote", "set-url", "--push", name, push])?;
        }
        None if !configured.is_empty() => {
            git_exec(root, &["config", "--local", "--unset-all", &key])?;
        }
        None => {}
    }
    Ok(())
}

/// Removes a git remote: `git remote remove <name>`.
pub fn remove_remote(root: &str, name: &str) -> AppResult<()> {
    not_an_option(name, "remote")?;
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    git_exec(root, &["remote", "remove", name])?;
    Ok(())
}

/// Prunes stale remote-tracking branches, and nothing else: `git remote prune <name>`
/// ([`super::prune::stale_branches`]).
pub fn prune_remote(root: &str, name: &str) -> AppResult<String> {
    not_an_option(name, "remote")?;
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    super::prune::stale_branches(root, &[name])
}

/// Fetches a specific remote, optionally pruning stale branches:
/// `git fetch [--prune] <name>`.
/// Then in the submodules whose commits changed ([`with_submodules`]); returns those left out.
pub fn fetch_remote_named(root: &str, name: &str, prune: bool) -> AppResult<NotEntered> {
    not_an_option(name, "remote")?;
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    let pruning = Pruning::of(root, prune, Some(name));
    let args = pruning.given_to(&["fetch", name]);
    let (fetched, left) = with_submodules(root, prune, || {
        pruning.before_the_fetch(root, &[], false)?;
        git_exec(root, &args)
    });
    fetched?;
    // Its tag list too, as a fetch of every remote reads theirs: *Delete Tag* then knows what
    // it has (the targeted review of 0.33, minor 5). An unreachable remote keeps its last list.
    let _ = crate::remote_tags::refresh_remote_tags_of(root, Some(name));
    Ok(left)
}

/// Prunes stale branches for all configured remotes: one `git remote prune <remotes>...`.
pub fn prune_all_remotes(root: &str) -> AppResult<String> {
    let remotes_out = git_exec(root, &["remote"])?;
    let remotes: Vec<&str> = remotes_out
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty() && not_an_option(name, "remote").is_ok())
        .collect();
    if remotes.is_empty() {
        return Ok("No remote is configured".to_string());
    }
    let out = super::prune::stale_branches(root, &remotes)?;
    let pruned: Vec<&str> = out.lines().filter(|l| l.contains("[pruned]")).collect();
    Ok(match pruned.len() {
        0 => "No stale remote branches to prune".to_string(),
        1 => "Pruned 1 stale remote branch".to_string(),
        n => format!("Pruned {n} stale remote branches"),
    })
}

/// `origin/feature/x` as (`origin`, `feature/x`), taking the longest remote name that matches,
/// since both remote and branch names may hold slashes.
pub fn split_remote_branch(remotes: &[String], name: &str) -> Option<(String, String)> {
    remotes
        .iter()
        .filter(|remote| {
            name.len() > remote.len() + 1
                && name.starts_with(remote.as_str())
                && name.as_bytes()[remote.len()] == b'/'
        })
        .max_by_key(|remote| remote.len())
        .map(|remote| (remote.clone(), name[remote.len() + 1..].to_string()))
}
