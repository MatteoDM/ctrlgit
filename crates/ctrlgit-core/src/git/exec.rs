use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitCommandLogEntry {
    pub id: u64,
    pub timestamp_str: String,
    pub repo_path: String,
    pub command: String,
    pub duration_ms: u64,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl GitCommandLogEntry {
    /// A command that worked but said `warning:` (or `error:`) on stderr, or `Warning:`, as the one of a
    /// checkout that leaves commits on no branch. Most commands write their news there too (`To
    /// origin`, `Switched to branch`), which is no warning.
    pub fn has_warning(&self) -> bool {
        self.success
            && self.stderr.lines().any(|line| {
                let line = line.trim_start();
                ["warning:", "error:", "fatal:"].iter().any(|start| {
                    line.get(..start.len())
                        .is_some_and(|said| said.eq_ignore_ascii_case(start))
                })
            })
    }

    /// A merge, rebase, cherry-pick, revert, pull, `am` or stash apply that stopped on
    /// conflicts: git exits 1 and prints `CONFLICT (...)`, but that is the expected stop before
    /// resolving them, which the app shows on its own (banner, Resolve Conflicts), not a failure.
    pub fn stopped_on_conflicts(&self) -> bool {
        if self.success || self.exit_code != Some(1) {
            return false;
        }
        let mut words = self.command.split_whitespace().skip(1); // "git"
        let mut subcommand = "";
        while let Some(word) = words.next() {
            if word == "-c" || word == "-C" {
                words.next();
            } else if !word.starts_with('-') {
                subcommand = word;
                break;
            }
        }
        matches!(
            subcommand,
            "merge" | "rebase" | "cherry-pick" | "revert" | "pull" | "am" | "stash"
        ) && self
            .stdout
            .lines()
            .chain(self.stderr.lines())
            .any(|line| line.trim_start().starts_with("CONFLICT ("))
    }

    /// What the console's *Errors & Warnings* lists and counts.
    pub fn needs_attention(&self) -> bool {
        (!self.success && !self.stopped_on_conflicts()) || self.has_warning()
    }
}

static NEXT_CMD_ID: AtomicU64 = AtomicU64::new(1);
static COMMAND_LOG: RwLock<Option<VecDeque<GitCommandLogEntry>>> = RwLock::new(None);
const MAX_LOG_ENTRIES: usize = 120;

fn safe_truncate_str(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        s
    } else {
        let mut idx = max_bytes;
        while idx > 0 && !s.is_char_boundary(idx) {
            idx -= 1;
        }
        &s[..idx]
    }
}

/// Whether exit code 1 of `args` is git's "no" to a question, not an error: a config key not
/// set (`config --get`), a commit not an ancestor (`merge-base --is-ancestor`), no differences
/// (`diff --quiet`), a revision that doesn't exist (`rev-parse --verify --quiet`); and a dry run
/// of `git rm` that git refuses, which says why on stderr (exit 128 is still an error).
fn is_negative_answer(args: &[&str], exit_code: Option<i32>, stderr: &str) -> bool {
    if exit_code != Some(1) {
        return false;
    }
    let has = |flag: &str| args.contains(&flag);
    let command = args
        .iter()
        .find(|a| !a.starts_with('-') && **a != "-c")
        .copied()
        .unwrap_or("");
    // Its options only, before `--`: what follows is paths.
    let options = args.split(|arg| *arg == "--").next().unwrap_or(args);
    if command == "rm"
        && options
            .iter()
            .any(|arg| *arg == "-n" || *arg == "--dry-run")
    {
        return true;
    }
    if !stderr.trim().is_empty() {
        return false;
    }
    match command {
        "config" => has("--get") || has("--get-all") || has("--get-regexp"),
        "merge-base" => has("--is-ancestor"),
        "grep" => has("-q"),
        "diff" | "diff-index" | "diff-files" => has("--quiet") || has("--exit-code"),
        "rev-parse" => has("--verify") && (has("--quiet") || has("-q")),
        _ => false,
    }
}

/// `arg` with the secrets of a URL in it hidden, as the console is often on screen: the password
/// (`https://me:token@host/repo` is shown as `https://me:***@host/repo`) and a user that is a
/// token (`https://ghp_…@github.com/…` as `https://***@github.com/…`, see [`looks_like_token`]).
/// Anything else as it is: `git@` and a person's name tell who git spoke as.
fn without_url_password(arg: &str) -> std::borrow::Cow<'_, str> {
    let Some(scheme_end) = arg.find("://") else {
        return arg.into();
    };
    let start = scheme_end + 3;
    let authority_end = arg[start..]
        .find(['/', '?', '#'])
        .map_or(arg.len(), |at| start + at);
    let authority = &arg[start..authority_end];
    let Some(at) = authority.rfind('@') else {
        return arg.into();
    };
    let userinfo = &authority[..at];
    let (user, password) = match userinfo.find(':') {
        Some(colon) => (&userinfo[..colon], Some(&userinfo[colon + 1..])),
        None => (userinfo, None),
    };
    let hide_user = looks_like_token(user);
    if !hide_user && password.is_none() {
        return arg.into();
    }
    let user = if hide_user { "***" } else { user };
    let password = if password.is_some() { ":***" } else { "" };
    format!("{}{user}{password}{}", &arg[..start], &arg[start + at..]).into()
}

/// `text` (what git printed: `git remote -v`, `git config`, a fetch's error) with the secrets of
/// every URL in it hidden as [`without_url_password`] hides them (code review 2026-11-21, 4). A
/// URL's host ends at a `/`, `?`, `#`, a quote or a space. The text itself when there is nothing
/// to hide: one look for `://`, no copy.
fn without_url_secrets(text: &str) -> std::borrow::Cow<'_, str> {
    let mut shown: Option<String> = None;
    // How much of `text` is in `shown` already, and where to look for the next URL.
    let (mut copied, mut search) = (0, 0);
    while let Some(found) = text[search..].find("://") {
        let start = search + found + 3;
        let end = text[start..]
            .find(|c: char| matches!(c, '/' | '?' | '#' | '\'' | '"' | '`') || c.is_whitespace())
            .map_or(text.len(), |at| start + at);
        search = end;
        let authority = &text[start..end];
        let Some(at) = authority.rfind('@') else {
            continue;
        };
        let userinfo = &authority[..at];
        let (user, password) = match userinfo.find(':') {
            Some(colon) => (&userinfo[..colon], Some(&userinfo[colon + 1..])),
            None => (userinfo, None),
        };
        let hide_user = looks_like_token(user);
        if !hide_user && password.is_none() {
            continue;
        }
        let shown = shown.get_or_insert_with(|| String::with_capacity(text.len()));
        shown.push_str(&text[copied..start]);
        shown.push_str(if hide_user { "***" } else { user });
        if password.is_some() {
            shown.push_str(":***");
        }
        copied = start + at;
    }
    match shown {
        None => text.into(),
        Some(mut shown) => {
            shown.push_str(&text[copied..]);
            shown.into()
        }
    }
}

/// Whether the user of a URL is a token rather than a name (review 2026-11-18): it starts with
/// the prefix of a GitHub or GitLab token, or it is 32 characters or more of letters, digits,
/// `_` and `-` only (an old GitHub token is 40 hex digits, an Azure DevOps one 52 letters). A
/// name with `.`, `%` or `@` (an e-mail address) or a short one (`x-access-token`) is not.
fn looks_like_token(user: &str) -> bool {
    const PREFIXES: [&str; 7] = [
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "glpat-",
    ];
    PREFIXES.iter().any(|prefix| user.starts_with(prefix))
        || (user.len() >= 32
            && user
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')))
}

/// What the console keeps of `text`, git's output: the secrets of its URLs hidden
/// ([`without_url_secrets`]), then cut at `limit` bytes. Hidden before the cut, so that a URL
/// the cut would split is still recognised, but only in the part kept and a margin past it: an
/// output of megabytes is not read whole for the console.
fn for_console(text: &str, limit: usize) -> String {
    let hidden = without_url_secrets(safe_truncate_str(text, limit + 512));
    if text.len() <= limit {
        return hidden.into_owned();
    }
    format!(
        "{}...\n[truncated {} bytes]",
        safe_truncate_str(&hidden, limit),
        text.len() - safe_truncate_str(text, limit).len()
    )
}

pub fn log_git_command(
    repo_path: &Path,
    args: &[&str],
    duration_ms: u64,
    success: bool,
    exit_code: Option<i32>,
    stdout: &str,
    stderr: &str,
) {
    // A question git answers "no" with exit 1 is not a failure the console should flag.
    let success = success || is_negative_answer(args, exit_code, stderr);
    let now = chrono::Local::now();
    let timestamp_str = now.format("%H:%M:%S%.3f").to_string();

    let mut logged_stdout = for_console(stdout, 8_000);
    // `-z` output separates its records with NULs, which the console can't show: one per line.
    if logged_stdout.contains('\0') {
        logged_stdout = logged_stdout.replace('\0', "\n");
    }

    let shown: Vec<std::borrow::Cow<'_, str>> =
        args.iter().map(|arg| without_url_password(arg)).collect();
    let entry = GitCommandLogEntry {
        // Numbered as it joins the log.
        id: 0,
        timestamp_str,
        repo_path: repo_path.display().to_string(),
        command: format!("git {}", shown.join(" ")),
        duration_ms,
        success,
        exit_code,
        stdout: logged_stdout,
        stderr: for_console(stderr, 4_000),
    };

    #[cfg(test)]
    RECORDED.with(|recorded| {
        if let Some(commands) = recorded.borrow_mut().as_mut() {
            commands.push((entry.repo_path.clone(), entry.command.clone()));
        }
    });
    join_log(&COMMAND_LOG, &NEXT_CMD_ID, entry);
}

/// Numbers `entry` and adds it to `log`, dropping the oldest entry past [`MAX_LOG_ENTRIES`].
fn join_log(
    log: &RwLock<Option<VecDeque<GitCommandLogEntry>>>,
    ids: &AtomicU64,
    mut entry: GitCommandLogEntry,
) {
    let mut lock = log
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Numbered under the log's lock: the entries are kept in the order of their ids, so the
    // last one has the highest id, which callers take as a mark to count what runs after it.
    // Numbered before, a command of another thread that finished at the same time could join
    // the log after one with a higher id (seen in `tests/status_choice.rs` on CI, 0.34 phase 4b).
    entry.id = ids.fetch_add(1, Ordering::Relaxed);
    let queue = lock.get_or_insert_with(VecDeque::new);
    if queue.len() >= MAX_LOG_ENTRIES {
        queue.pop_front();
    }
    queue.push_back(entry);
}

/// What the window's thread asked of git and of the disk since it was marked
/// ([`mark_window_thread`]): the budgets of M3 (QA15–QA19) are proved by counting it, never by
/// timing (`docs/spec/quality.md`). Each git process [`git_command`] makes there, and each read
/// of the disk wrapped in [`disk_read`]: those that ask the system for a file per call, or many
/// (the configuration check and repository open of every in-process read,
/// [`crate::git::inproc`]; the lookup of an AI's CLI on PATH and in its install folders,
/// [`crate::ai`]; that of the merge tools' presets, [`crate::mergetool`]; those of `git` and
/// `git-lfs`; git's recorded resolutions, `ops::get_rerere_info`; a file of the working tree
/// looked at or opened, [`crate::contained`]; the Git LFS patterns, `ops::get_lfs_local_state`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowThreadWork {
    /// The git commands, as the console shows them.
    pub git: Vec<String>,
    /// What each counted read of the disk was for.
    pub disk_reads: Vec<&'static str>,
}

impl WindowThreadWork {
    /// Nothing asked of git or of the disk.
    pub fn is_empty(&self) -> bool {
        self.git.is_empty() && self.disk_reads.is_empty()
    }
}

/// The most entries [`WindowThreadWork`] keeps of each kind: a window running for days asks git
/// now and then on its thread (a write the user clicked), which nobody takes.
const WINDOW_WORK_KEPT: usize = 256;

thread_local! {
    /// Set on the window's thread by [`mark_window_thread`]: what it asked since.
    static WINDOW_THREAD_WORK: std::cell::RefCell<Option<WindowThreadWork>> =
        const { std::cell::RefCell::new(None) };
}

/// Marks this thread as the window's: from now on the git processes it starts and the reads of
/// the disk [`disk_read`] wraps are counted ([`take_window_thread_work`]). The app marks the
/// thread its window runs on (and the end-to-end tests the thread that drives the app).
pub fn mark_window_thread() {
    WINDOW_THREAD_WORK.with(|work| {
        work.borrow_mut()
            .get_or_insert_with(WindowThreadWork::default);
    });
}

/// What this thread, the window's, asked of git and of the disk since it was marked or last
/// asked, which starts again from nothing. Nothing on a thread not marked.
pub fn take_window_thread_work() -> WindowThreadWork {
    WINDOW_THREAD_WORK.with(|work| {
        work.borrow_mut()
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    })
}

/// Counts `what` among the window's work when this is its thread.
fn count_on_window_thread(record: impl FnOnce(&mut WindowThreadWork)) {
    WINDOW_THREAD_WORK.with(|work| {
        if let Some(work) = work.borrow_mut().as_mut() {
            record(work);
            work.git.truncate(WINDOW_WORK_KEPT);
            work.disk_reads.truncate(WINDOW_WORK_KEPT);
        }
    });
}

/// Counts a git process started outside [`git_command`] (a clone, `git --version`, Git
/// Credential Manager's `git credential`, the configuration files' origins) among the window's
/// work when this is its thread: `args`, its arguments.
pub(crate) fn started_git<S: AsRef<str>>(args: &[S]) {
    count_on_window_thread(|work| {
        let shown: Vec<_> = args
            .iter()
            .map(|arg| without_url_password(arg.as_ref()).into_owned())
            .collect();
        work.git.push(format!("git {}", shown.join(" ")));
    });
}

/// Runs `read`, a read of the disk that asks the system for one file or many, counted as `what`
/// when it runs on the window's thread ([`WindowThreadWork`] says which reads are wrapped).
pub fn disk_read<T>(what: &'static str, read: impl FnOnce() -> T) -> T {
    count_on_window_thread(|work| work.disk_reads.push(what));
    read()
}

#[cfg(test)]
thread_local! {
    /// The commands this thread runs while [`record_commands`] records them.
    static RECORDED: std::cell::RefCell<Option<Vec<(String, String)>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `run` and returns, with its result, every git command it ran on this thread (where, and
/// the command as the console shows it): the console keeps the last 120 of all threads, which
/// the tests running alongside can push out.
#[cfg(test)]
pub(crate) fn record_commands<T>(run: impl FnOnce() -> T) -> (T, Vec<(String, String)>) {
    RECORDED.with(|recorded| *recorded.borrow_mut() = Some(Vec::new()));
    let result = run();
    let commands = RECORDED.with(|recorded| recorded.borrow_mut().take().unwrap_or_default());
    (result, commands)
}

pub fn get_git_command_log() -> Vec<GitCommandLogEntry> {
    let lock = COMMAND_LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    lock.as_ref()
        .map(|queue| queue.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn get_git_command_log_summary() -> (usize, usize) {
    if let Some(queue) = COMMAND_LOG
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
    {
        let total = queue.len();
        let err_count = queue.iter().filter(|e| e.needs_attention()).count();
        return (total, err_count);
    }
    (0, 0)
}

pub fn clear_git_command_log() {
    if let Some(queue) = COMMAND_LOG
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()
    {
        queue.clear();
    }
}

/// Why [`run_stoppable`] brought no output back.
#[derive(Debug)]
pub(crate) enum RunStop {
    /// It could not be started.
    Failed(std::io::Error),
    TimedOut,
    Cancelled,
}

/// Runs `cmd` with `input` on its standard input, to its end, and stops it with everything it
/// started when `timeout` passes or `cancel` is set. What it is given never shows in a process
/// list, unlike an argument, and has no length limit: Windows allows about 32 KB of those.
pub(crate) fn run_stoppable(
    cmd: Command,
    input: &[u8],
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<std::process::Output, RunStop> {
    run_stoppable_in(cmd, input, timeout, cancel, StopScope::Everything)
}

/// What a stop of [`run_stoppable_in`] ends, besides the process it started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum StopScope {
    /// Everything it started, but the [`GIT_DAEMONS`].
    #[default]
    Everything,
    /// git and the programs git runs for it (a shell, a credential helper such as Git Credential
    /// Manager), not what those opened for the user: a browser a sign-in started, which may be
    /// the only window of the user's browser.
    GitOnly,
}

/// [`run_stoppable`], stopping what `scope` says when it has to stop.
pub(crate) fn run_stoppable_in(
    mut cmd: Command,
    input: &[u8],
    timeout: Duration,
    cancel: &AtomicBool,
    scope: StopScope,
) -> Result<std::process::Output, RunStop> {
    fn read_aside(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = pipe.read_to_end(&mut text);
            text
        })
    }

    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // A group of its own, stopped whole; git alone otherwise, so a browser it led to open stays.
    #[cfg(unix)]
    if scope == StopScope::Everything {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(RunStop::Failed)?;
    let tree = ProcessTree::of(&child, scope);
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        stop_process_tree(&mut child, &tree);
        return Err(RunStop::Failed(std::io::Error::other(
            "the process started without its pipes",
        )));
    };
    // Apart: a full pipe would otherwise hold the process, and this function with it.
    let input = input.to_vec();
    std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let (stdout, stderr) = (read_aside(stdout), read_aside(stderr));

    let deadline = Instant::now() + timeout;
    let mut pause = PollPause::default();
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            stop_process_tree(&mut child, &tree);
            return Err(RunStop::Cancelled);
        }
        if Instant::now() >= deadline {
            stop_process_tree(&mut child, &tree);
            return Err(RunStop::TimedOut);
        }
        // Collected last: until then its number stays its group's. A program that left the group
        // may hold the pipes long after the process ended, and a stop would signal whatever
        // group had that number meanwhile.
        if stdout.is_finished()
            && stderr.is_finished()
            && let Some(status) = child.try_wait().map_err(RunStop::Failed)?
        {
            break status;
        }
        pause.sleep();
    };
    Ok(std::process::Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// What reaches everything a started process starts, when it has to be stopped: on Unix its
/// process group, which needs nothing kept here; on Windows the job object it was put in.
#[derive(Default)]
pub(crate) struct ProcessTree {
    #[cfg(windows)]
    job: Option<Job>,
    scope: StopScope,
}

impl ProcessTree {
    #[cfg_attr(not(windows), allow(unused_variables))]
    pub(crate) fn of(child: &std::process::Child, scope: StopScope) -> Self {
        Self {
            #[cfg(windows)]
            job: Job::holding(child),
            scope,
        }
    }
}

/// A Windows job object holding a started process: what it starts joins the job, and stopping
/// the job stops all of them. `taskkill /T` walks parent ids instead, and misses a process whose
/// parent has already gone (a shell killed while it started `sleep`, a hook that left a program
/// in the background), which then holds git's output pipes open: CtrlGit waited for it until it
/// ended. Closing the handle stops nothing: a `git gc --auto` left running by a command that
/// ended goes on.
#[cfg(windows)]
struct Job(windows_sys::Win32::Foundation::HANDLE);

// SAFETY: a handle of a job object is the process's, not a thread's: the system calls made with it
// (assigning, listing, terminating) may come from any thread, also at once, and it is closed once,
// in `Drop`. A streamed read stops its git from the thread that watches it.
#[cfg(windows)]
unsafe impl Send for Job {}
#[cfg(windows)]
// SAFETY: as above.
unsafe impl Sync for Job {}

/// The git commands that stay running on purpose after the command that started them, for the
/// commands after: the fsmonitor daemon (`core.fsmonitor=true`, set by Scalar) and the
/// credential cache. Git for Windows starts them in the job of the command that started them,
/// so stopping a command spares them by name. On Unix the fsmonitor daemon leaves the process
/// group by itself (`setsid`) since git 2.55; an older git's daemon (Apple's git 2.50 on macOS)
/// and the credential cache do not, and stop with the group: the next command starts them again.
const GIT_DAEMONS: [&str; 2] = ["fsmonitor--daemon", "credential-cache--daemon"];

/// Whether `command_line`, as Windows keeps it, runs one of the [`GIT_DAEMONS`]: as an argument
/// of git (`git.exe fsmonitor--daemon run --detach`) or as its own program
/// (`git-fsmonitor--daemon.exe`).
#[cfg_attr(not(windows), allow(dead_code))]
fn runs_a_git_daemon(command_line: &str) -> bool {
    command_line
        .split_whitespace()
        .map(|word| word.trim_matches('"'))
        .map(|word| word.strip_suffix(".exe").unwrap_or(word))
        .any(|word| GIT_DAEMONS.iter().any(|daemon| word.ends_with(daemon)))
}

#[cfg(windows)]
impl Job {
    /// `None` when Windows refuses (no job left, or a parent job that forbids it): the stop then
    /// relies on `taskkill /T` alone.
    fn holding(child: &std::process::Child) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
        // SAFETY: no security attributes and no name: a new unnamed job, or null.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return None;
        }
        let job = Self(handle);
        // SAFETY: both handles are open: the job just made, and the child not yet waited for.
        let assigned = unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) } != 0;
        assigned.then_some(job)
    }

    /// Stops every process in the job but the [`GIT_DAEMONS`] (with [`StopScope::GitOnly`], only
    /// git's own programs). One by one, not with `TerminateJobObject`, which would stop those
    /// too. A process may start another between the listing and its end: the listing is read
    /// again until it brings nothing new.
    fn stop_all(&self, scope: StopScope) {
        let mut stopped = std::collections::HashSet::new();
        for _ in 0..20 {
            let Some(ids) = self.process_ids() else {
                // The list could not be read: everything, daemons too, rather than nothing; but
                // never what a sign-in opened for the user.
                if scope == StopScope::Everything {
                    // SAFETY: the handle is open until `drop`.
                    unsafe {
                        windows_sys::Win32::System::JobObjects::TerminateJobObject(self.0, 1)
                    };
                }
                return;
            };
            let new: Vec<u32> = ids.into_iter().filter(|id| !stopped.contains(id)).collect();
            if new.is_empty() {
                return;
            }
            for id in new {
                stop_unless_spared(id, scope);
                stopped.insert(id);
            }
        }
    }

    /// The ids of the processes still running in the job.
    fn process_ids(&self) -> Option<Vec<u32>> {
        use windows_sys::Win32::System::JobObjects::{
            JOBOBJECT_BASIC_PROCESS_ID_LIST, JobObjectBasicProcessIdList, QueryInformationJobObject,
        };
        let header = std::mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList);
        let word = std::mem::size_of::<usize>();
        let mut room = 64;
        for _ in 0..8 {
            // `usize` words: the alignment the list needs.
            let mut buffer = vec![0usize; header.div_ceil(word) + room];
            let bytes = u32::try_from(buffer.len() * word).ok()?;
            // SAFETY: the handle is open until `drop`; `buffer` has `bytes` writable bytes,
            // aligned for the list.
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0,
                    JobObjectBasicProcessIdList,
                    buffer.as_mut_ptr().cast(),
                    bytes,
                    std::ptr::null_mut(),
                )
            } != 0;
            // SAFETY: the buffer starts with the list's header, filled in or still zero.
            let list = unsafe { &*buffer.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() };
            let (assigned, listed) = (
                list.NumberOfAssignedProcesses as usize,
                list.NumberOfProcessIdsInList as usize,
            );
            if ok && listed >= assigned {
                let ids = &buffer[header / word..header / word + listed];
                return Some(
                    ids.iter()
                        .filter_map(|&id| u32::try_from(id).ok())
                        .collect(),
                );
            }
            if !ok && assigned == 0 {
                return None; // Not a list too small: the header was not filled in.
            }
            // Too small (`ERROR_MORE_DATA`): again with room for all of them, and a few more.
            room = assigned.max(room) + 16;
        }
        None
    }
}

/// Stops the process `id`, unless it runs one of the [`GIT_DAEMONS`] or, with
/// [`StopScope::GitOnly`], anything but git's own programs. A process that is gone already, or
/// that cannot be opened, is left as it is.
#[cfg(windows)]
fn stop_unless_spared(id: u32, scope: StopScope) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
    };
    // SAFETY: plain integers in, a handle or null out.
    let process =
        unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
    if process.is_null() {
        return;
    }
    let line = command_line(process);
    let spared = match scope {
        StopScope::Everything => line.is_some_and(|line| runs_a_git_daemon(&line)),
        StopScope::GitOnly => !line.is_some_and(|line| is_git_program(&line)),
    };
    if !spared {
        // SAFETY: the handle was just opened with `PROCESS_TERMINATE`.
        unsafe { TerminateProcess(process, 1) };
    }
    // SAFETY: opened above, closed only here.
    unsafe { CloseHandle(process) };
}

/// Whether `command_line` starts git or a program git runs for itself: `git`, `git-*` (Git
/// Credential Manager is `git-credential-manager`), the shell of a `!` helper and the small
/// programs a helper script runs. A browser, or anything else a helper opened for the user, is
/// not.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_git_program(command_line: &str) -> bool {
    let line = command_line.trim_start();
    let program = match line.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or(quoted),
        None => line.split_whitespace().next().unwrap_or(line),
    };
    let name = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    name == "git"
        || name.starts_with("git-")
        || matches!(name, "sh" | "bash" | "dash" | "cat" | "sleep")
}

/// The command line `process` was started with, `None` when Windows does not give it.
#[cfg(windows)]
fn command_line(process: windows_sys::Win32::Foundation::HANDLE) -> Option<String> {
    use windows_sys::Wdk::System::Threading::{
        NtQueryInformationProcess, ProcessCommandLineInformation,
    };
    use windows_sys::Win32::Foundation::UNICODE_STRING;
    let mut needed = 0u32;
    // SAFETY: an empty buffer: Windows only writes the size it needs to `needed`.
    unsafe {
        NtQueryInformationProcess(
            process,
            ProcessCommandLineInformation,
            std::ptr::null_mut(),
            0,
            &mut needed,
        )
    };
    let words = (needed as usize)
        .div_ceil(8)
        .max(std::mem::size_of::<UNICODE_STRING>() / 8 + 1);
    // `u64` words: the alignment `UNICODE_STRING` needs.
    let mut buffer = vec![0u64; words];
    let bytes = u32::try_from(buffer.len() * 8).ok()?;
    // SAFETY: `buffer` has `bytes` writable bytes, aligned for `UNICODE_STRING`.
    let status = unsafe {
        NtQueryInformationProcess(
            process,
            ProcessCommandLineInformation,
            buffer.as_mut_ptr().cast(),
            bytes,
            &mut needed,
        )
    };
    if status < 0 {
        return None;
    }
    // SAFETY: on success the buffer starts with a `UNICODE_STRING` whose text follows it, in
    // the same buffer, `Length` bytes long.
    let text = unsafe {
        let string = &*buffer.as_ptr().cast::<UNICODE_STRING>();
        if string.Buffer.is_null() {
            return None;
        }
        std::slice::from_raw_parts(string.Buffer, usize::from(string.Length) / 2)
    };
    Some(String::from_utf16_lossy(text))
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `holding` and is closed only here.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// Stops a process started in a group of its own ([`run_stoppable`], a [`cancellable`] git) and
/// whatever it started: a CLI is often a shim that hands over to another program, git starts ssh
/// and git-lfs. On Unix the group first gets `SIGTERM`, which git answers by removing its lock
/// files (`index.lock`, a ref's lock) before it exits; what is still there after [`STOP_GRACE`]
/// gets `SIGKILL` ([`stop_group`]). On Windows the processes of the job ([`Job`]) are stopped,
/// but for the daemons git leaves running on purpose ([`GIT_DAEMONS`]), then `taskkill /T` for
/// what started before the process joined it.
///
/// Returns whether anything was stopped by force, without the chance to remove its lock files:
/// always on Windows; on Unix when the process, or something it started, had not ended on
/// `SIGTERM` by itself. It can take [`STOP_GRACE`]: never on the window's thread.
pub(crate) fn stop_process_tree(child: &mut std::process::Child, tree: &ProcessTree) -> bool {
    stop_process_tree_with_hooks(child, tree, false)
}

/// [`stop_process_tree`] without asking first: on Unix `SIGKILL` for the whole group, waited for
/// [`STOP_GRACE`] at most. For a clone, whose git empties the folder when it is asked to end, with the
/// files others put there: the caller takes away what git left.
pub(crate) fn kill_process_tree(child: &mut std::process::Child, tree: &ProcessTree) {
    #[cfg(unix)]
    if let (StopScope::Everything, Ok(group)) = (tree.scope, i32::try_from(child.id())) {
        // SAFETY: `kill` only reads its two integers. `process_group(0)` made the group.
        let signal = |signal| unsafe { libc::kill(-group, signal) } == 0;
        signal(libc::SIGKILL);
        let deadline = Instant::now() + STOP_GRACE;
        while child.try_wait().is_ok() && signal(0) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    // What is left on Unix, everything on Windows, where stopping is always by force.
    stop_process_tree(child, tree);
}

/// [`stop_process_tree`] of a git that may be running the repository's hooks (`hooks`): on Unix
/// the group first gets `SIGINT`, as `Ctrl+C` gives it in a terminal, and [`HOOK_GRACE`] to end on
/// it. A hook may have taken the user's changes out of the files while it checks what is staged
/// (the pre-commit framework, lint-staged) and puts them back only then: `SIGTERM` ended it with
/// the changes out (FORGEHOOKS-1 of the search for lost work of 24/12/2026).
#[cfg_attr(not(unix), allow(unused_variables))]
fn stop_process_tree_with_hooks(
    child: &mut std::process::Child,
    tree: &ProcessTree,
    hooks: bool,
) -> bool {
    #[cfg_attr(windows, allow(unused_mut))]
    let mut forced = true;
    #[cfg(unix)]
    if let (StopScope::Everything, Ok(group)) = (tree.scope, i32::try_from(child.id())) {
        forced = stop_group(child, group, hooks.then_some(HOOK_GRACE));
    }
    #[cfg(windows)]
    {
        if let Some(job) = &tree.job {
            job.stop_all(tree.scope);
        }
        // `taskkill /T` walks every process git started, a browser too.
        if tree.scope == StopScope::Everything {
            let mut taskkill = Command::new("taskkill");
            hide_console_window(&mut taskkill);
            let _ = taskkill
                .args(["/T", "/F", "/PID", &child.id().to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    forced
}

/// How long the processes of a stopped group get to end on `SIGTERM` before `SIGKILL`.
#[cfg(unix)]
const STOP_GRACE: Duration = Duration::from_secs(2);

/// How long a group that may be running a hook gets to end on `SIGINT` before `SIGTERM`: enough
/// for a hook to write the user's changes back (a `git apply` stopped halfway would leave half of
/// them), and an end for one that ignores it.
#[cfg(unix)]
const HOOK_GRACE: Duration = Duration::from_secs(10);

/// Stops the process group `group`, led by `child`: with `interrupt`, `SIGINT` and that long to
/// end on it; `SIGTERM`, then `SIGKILL` for what is still
/// there after [`STOP_GRACE`]. The whole group is waited for, not `child` alone: in `git submodule
/// update` it is a `git checkout` that `child` started that holds the submodule's `index.lock`,
/// and it may still be removing it when `child` has gone. Returns whether `SIGKILL` was needed.
///
/// `SIGKILL` goes only to a group just seen with a process in it: once empty its number can be
/// another group's. A process that has ended stays in the group until its parent collects it:
/// `child` is collected here, one whose parent has gone by the system's first process (`init`),
/// at once.
#[cfg(unix)]
fn stop_group(child: &mut std::process::Child, group: i32, interrupt: Option<Duration>) -> bool {
    // SAFETY: `kill` only reads its two integers. `process_group(0)` or `setsid` made the group.
    let signal = |signal| unsafe { libc::kill(-group, signal) } == 0;
    // Whether the whole group ended within `grace` of the signal `ask`.
    let mut ends_on = |ask, grace: Duration| {
        signal(ask);
        let deadline = Instant::now() + grace;
        let mut pause = PollPause::default();
        loop {
            let _ = child.try_wait();
            // Signal 0 only asks. An error is nobody left (macOS answers `EPERM` for a group of
            // ended processes), or nobody CtrlGit may signal: nothing to wait for either way.
            if !signal(0) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            pause.sleep();
        }
    };
    if interrupt.is_some_and(|grace| ends_on(libc::SIGINT, grace))
        || ends_on(libc::SIGTERM, STOP_GRACE)
    {
        return false;
    }
    signal(libc::SIGKILL);
    true
}

/// Whether *Cancel* of `args` may stop a hook of the repository at `root`: a command that runs
/// some (`git push` only its `pre-push`), where the repository has any. A fetch and a clone run
/// none, nor does anything in a repository without: they stop as always. Asked once the user
/// cancelled, so it costs a command that is not cancelled nothing.
#[cfg_attr(not(unix), allow(dead_code))]
fn may_be_in_a_hook(root: &Path, args: &[&str]) -> bool {
    let runs = match git_subcommand(args) {
        Some("push") => Some("pre-push"),
        Some(
            "commit" | "merge" | "pull" | "rebase" | "cherry-pick" | "revert" | "am" | "checkout"
            | "switch" | "worktree",
        ) => None,
        _ => return false,
    };
    let Some(root) = root.to_str() else {
        return true;
    };
    // The flag that stopped the command would stop the read too.
    let cancel = CANCEL.with(|current| current.borrow_mut().take());
    let may = crate::hooks::may_run(root, runs);
    CANCEL.with(|current| *current.borrow_mut() = cancel);
    may
}

/// Stops a console program started from the GUI from opening its own console window on
/// Windows. Every `git` call would otherwise flash a `cmd` window. No-op elsewhere.
pub(crate) fn hide_console_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Whether Windows runs `program` through `cmd.exe`: a `.cmd` or `.bat` shim such as VS Code's
/// `code.cmd`. That `cmd.exe` is a console program, whose window [`hide_console_window`] keeps
/// from opening next to the editor or merge tool it starts.
pub(crate) fn runs_through_cmd(program: &Path) -> bool {
    program
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("cmd") || extension.eq_ignore_ascii_case("bat")
        })
}

/// The `git` executable chosen in Settings, used instead of the one on PATH when set.
static GIT_OVERRIDE: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Uses `path` for every git command from now on, or the `git` on PATH when `None`. Cheap to
/// call every frame: it only takes the write lock when the choice changes.
pub fn set_git_executable(path: Option<&Path>) {
    if GIT_OVERRIDE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_deref()
        == path
    {
        return;
    }
    *GIT_OVERRIDE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = path.map(Path::to_path_buf);
}

/// The `git` executable chosen in Settings, if one is.
pub fn custom_git_executable() -> Option<PathBuf> {
    GIT_OVERRIDE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Finds the `git` on PATH using the `which` crate, ignoring the one chosen in Settings.
pub fn find_system_git() -> AppResult<PathBuf> {
    // Searching PATH (with PATHEXT on Windows) costs file system lookups on every git call;
    // the location doesn't change while the app runs, so it is resolved once.
    static GIT_BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    if let Some(path) = GIT_BIN.get() {
        return Ok(path.clone());
    }
    let path = disk_read("git looked up on PATH", || which::which("git"))
        .map_err(|e| AppError::GitError(format!("Git executable not found in PATH: {}", e)))?;
    Ok(GIT_BIN.get_or_init(|| path).clone())
}

/// The `git` executable to run: the one chosen in Settings, else the one on PATH.
pub fn find_git() -> AppResult<PathBuf> {
    if let Some(path) = custom_git_executable() {
        return Ok(path);
    }
    find_system_git()
}

/// Characters of arguments one git command line may carry next to a few others. Windows cuts a
/// command line at 32 767 characters (`CreateProcess` fails, "The filename or extension is too
/// long"), so a pathspec per submodule of a repository with hundreds of them is split over a
/// few commands. The same budget as `ops::index`'s for the paths of a selection.
pub(crate) const COMMAND_LINE_BUDGET: usize = 24_000;

/// `args` in runs that each fit on one command line ([`COMMAND_LINE_BUDGET`]), in their order;
/// one longer than the budget goes alone.
pub(crate) fn command_line_runs<S: AsRef<str>>(args: &[S]) -> Vec<&[S]> {
    let mut runs = Vec::new();
    let (mut start, mut length) = (0, 0);
    for (idx, arg) in args.iter().enumerate() {
        // Quotes and a separator.
        let cost = arg.as_ref().len() + 3;
        if idx > start && length + cost > COMMAND_LINE_BUDGET {
            runs.push(&args[start..idx]);
            (start, length) = (idx, 0);
        }
        length += cost;
    }
    if start < args.len() {
        runs.push(&args[start..]);
    }
    runs
}

/// Executes a git command in the given repository path.
pub fn git_exec<P: AsRef<Path>, S: AsRef<str>>(repo_path: P, args: &[S]) -> AppResult<String> {
    git_exec_internal(repo_path.as_ref(), args, None, &[])
}

/// [`git_exec`] for what runs without the user asking for it — the periodic fetch, the remote
/// tags read after a fetch: git, ssh and credential managers may not ask anything (see
/// [`crate::askpass::forbid_prompts`]), a remote that needs an answer fails instead.
pub fn git_exec_without_prompts<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
) -> AppResult<String> {
    git_exec_raw(repo_path.as_ref(), args, None, &[], false).map(|(stdout, _)| {
        String::from_utf8(stdout)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    })
}

/// [`git_exec_without_prompts`] for a git command that starts a program of the user's
/// (`git difftool`): the program gets none of CtrlGit's askpass, session credentials or kept
/// passphrase ([`crate::askpass::withheld_secrets`]). git itself may still use the user's own
/// credential helper.
pub fn git_exec_withholding_secrets<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
) -> AppResult<String> {
    let withheld = crate::askpass::withheld_secrets();
    let envs: Vec<(&str, &str)> = withheld
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    git_exec_raw(repo_path.as_ref(), args, None, &envs, false).map(|(stdout, _)| {
        String::from_utf8(stdout)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    })
}

/// [`git_exec`] returning the output as git wrote it, for text that may not be UTF-8 (a file
/// read in another encoding).
pub fn git_exec_bytes<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
) -> AppResult<Vec<u8>> {
    git_exec_raw(repo_path.as_ref(), args, None, &[], true).map(|(stdout, _)| stdout)
}

/// [`git_exec_bytes`], stopped with what it started once `timeout` passes: for a read of a
/// repository not trusted yet, whose files git may wait on for good (a FIFO its settings include,
/// code review 2026-12-01).
pub(crate) fn git_exec_bytes_within(
    repo_path: &Path,
    args: &[&str],
    timeout: Duration,
) -> AppResult<Vec<u8>> {
    let (success, stdout, stderr) = git_run_within(repo_path, args, None, timeout)?;
    if success {
        Ok(stdout)
    } else {
        Err(AppError::GitError(stderr.trim().to_string()))
    }
}

/// [`git_exec_bytes_within`] with `stdin` as git's standard input, and what git wrote also when
/// it failed: whether it succeeded, and its output. Only for a command that writes little to its
/// standard error.
pub(crate) fn git_exec_stdin_within(
    repo_path: &Path,
    args: &[&str],
    stdin: Vec<u8>,
    timeout: Duration,
) -> AppResult<(bool, Vec<u8>)> {
    git_run_within(repo_path, args, Some(stdin), timeout)
        .map(|(success, stdout, _)| (success, stdout))
}

/// Whether git succeeded, its output and its standard error; an error when it did not start or
/// did not end within `timeout`.
fn git_run_within(
    repo_path: &Path,
    args: &[&str],
    stdin: Option<Vec<u8>>,
    timeout: Duration,
) -> AppResult<(bool, Vec<u8>, String)> {
    let started = Instant::now();
    let git_bin = find_git()?;
    // As [`git_exec_bytes`] runs it: what this reads never asks (and with prompts off `setsid`
    // would make the start a `fork`, 0.3 ms more a process here).
    let mut cmd = git_command(&git_bin, repo_path, args, &[], true)?;
    cmd.stdin(match stdin {
        Some(_) => Stdio::piped(),
        None => Stdio::null(),
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let failed = |error: String| {
        let duration_ms = started.elapsed().as_millis() as u64;
        log_git_command(repo_path, args, duration_ms, false, None, "", &error);
        Err(AppError::GitError(error))
    };
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(error) => return failed(format!("{GIT_NOT_STARTED}: {error}")),
    };
    // Written on a thread of its own: git answers while it reads. It ends when git has read it
    // all or is gone.
    if let (Some(mut pipe), Some(input)) = (child.stdin.take(), stdin) {
        std::thread::spawn(move || {
            use std::io::Write;
            let _ = pipe.write_all(&input);
        });
    }
    // Both pipes read on one thread, which sends them once git closed them: no polling, the
    // answer is taken at once (the trust check starts a few `git config`, a millisecond each).
    // Read in turn: what this reads (`git config --list`) writes little to stderr.
    let (tx, rx) = std::sync::mpsc::channel();
    let (out, err) = (child.stdout.take(), child.stderr.take());
    std::thread::spawn(move || {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        if let Some(mut out) = out {
            let _ = out.read_to_end(&mut stdout);
        }
        if let Some(mut err) = err {
            let _ = err.read_to_end(&mut stderr);
        }
        let _ = tx.send((stdout, stderr));
    });
    let (stdout, stderr) = match rx.recv_timeout(timeout) {
        Ok(output) => output,
        Err(_) => {
            // git itself: what it reads here starts nothing.
            let _ = child.kill();
            let _ = child.wait();
            return failed(format!(
                "git did not answer within {} s and was stopped",
                timeout.as_secs()
            ));
        }
    };
    let status = match child.wait() {
        Ok(status) => status,
        Err(error) => return failed(format!("Failed waiting for git: {error}")),
    };
    let stderr = String::from_utf8_lossy(&stderr).into_owned();
    log_git_command(
        repo_path,
        args,
        started.elapsed().as_millis() as u64,
        status.success(),
        status.code(),
        "",
        &stderr,
    );
    Ok((status.success(), stdout, stderr))
}

/// [`git_exec_bytes`] with extra environment variables: a diff read through another index
/// (`GIT_INDEX_FILE`).
pub(crate) fn git_exec_bytes_env<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    envs: &[(&str, &str)],
) -> AppResult<Vec<u8>> {
    git_exec_raw(repo_path.as_ref(), args, None, envs, true).map(|(stdout, _)| stdout)
}

/// [`git_exec_stdin`] returning the output as git wrote it (`git cat-file --batch`, whose
/// objects may hold bytes that aren't UTF-8).
pub(crate) fn git_exec_stdin_bytes<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    stdin_data: &str,
) -> AppResult<Vec<u8>> {
    git_exec_raw(
        repo_path.as_ref(),
        args,
        Some(stdin_data.as_bytes()),
        &[],
        true,
    )
    .map(|(stdout, _)| stdout)
}

/// [`git_exec_stdin`] passing standard input as bytes: a patch whose files may not be UTF-8.
pub(crate) fn git_exec_stdin_raw<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    stdin_data: &[u8],
) -> AppResult<String> {
    git_exec_raw(repo_path.as_ref(), args, Some(stdin_data), &[], true).map(|(stdout, _)| {
        String::from_utf8(stdout)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    })
}

/// Executes a git command and returns both (stdout, stderr) as Strings.
pub(crate) fn git_exec_with_stderr<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
) -> AppResult<(String, String)> {
    let (stdout_bytes, stderr_bytes) = git_exec_raw(repo_path.as_ref(), args, None, &[], true)?;
    let stdout = String::from_utf8(stdout_bytes)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    let stderr = String::from_utf8(stderr_bytes)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    Ok((stdout, stderr))
}

/// [`git_exec_with_stderr`] with extra environment variables: what a command that succeeded
/// wrote on its standard error too, which a checkout needs (`ops::partial::checkout_step`).
pub(crate) fn git_exec_env_with_stderr<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    envs: &[(&str, &str)],
) -> AppResult<(String, String)> {
    git_exec_raw(repo_path.as_ref(), args, None, envs, true).map(|(stdout, stderr)| {
        (
            String::from_utf8_lossy(&stdout).into_owned(),
            String::from_utf8_lossy(&stderr).into_owned(),
        )
    })
}

/// Executes a git command with extra environment variables, e.g. to forbid credential prompts.
pub fn git_exec_env<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    envs: &[(&str, &str)],
) -> AppResult<String> {
    git_exec_internal(repo_path.as_ref(), args, None, envs)
}

/// Executes a git command in the given repository path, passing standard input.
/// [`git_exec_stdin`], with what git wrote on its standard error too: a warning of a command
/// that succeeded (`(stdout, stderr)`).
pub(crate) fn git_exec_stdin_with_stderr<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    stdin_data: &str,
) -> AppResult<(String, String)> {
    git_exec_raw(
        repo_path.as_ref(),
        args,
        Some(stdin_data.as_bytes()),
        &[],
        false,
    )
    .map(|(stdout, stderr)| {
        (
            String::from_utf8_lossy(&stdout).into_owned(),
            String::from_utf8_lossy(&stderr).into_owned(),
        )
    })
}

pub fn git_exec_stdin<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    stdin_data: &str,
) -> AppResult<String> {
    git_exec_internal(repo_path.as_ref(), args, Some(stdin_data), &[])
}

/// Executes a git command with standard input and extra environment variables.
pub fn git_exec_stdin_env<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    stdin_data: &str,
    envs: &[(&str, &str)],
) -> AppResult<String> {
    git_exec_internal(repo_path.as_ref(), args, Some(stdin_data), envs)
}

fn git_exec_internal<S: AsRef<str>>(
    repo_path: &Path,
    args: &[S],
    stdin_data: Option<&str>,
    envs: &[(&str, &str)],
) -> AppResult<String> {
    git_exec_raw(repo_path, args, stdin_data.map(str::as_bytes), envs, true).map(|(stdout, _)| {
        String::from_utf8(stdout)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    })
}

/// Keeps a fetch out of the submodules, over `submodule.recurse` and
/// `submodule.<name>.fetchRecurseSubmodules` too, with every git (`--no-recurse-submodules` is not
/// passed on by the `fetch --all` of an old one).
const NOT_IN_THE_SUBMODULES: &str = "fetch.recurseSubmodules=false";

/// For the commands that begin a rebase: git writes a line of its list for each commit, with the subject
/// alone and in UTF-8, whatever the settings say. The list is git's own and nobody edits it: CtrlGit
/// writes a plan's by itself. A `-c` reaches the rebase in a submodule too.
const A_LIST_OF_ONE_LINE_PER_COMMIT: [&str; 2] =
    ["rebase.instructionFormat=", "i18n.logOutputEncoding=UTF-8"];

/// The `git` process for `args`, with everything each run of git gets. Prints it to the trace.
/// Refused in a folder with no `.git`, where git would act on the repository above it
/// ([`refuse_without_a_repository`]).
fn git_command(
    git_bin: &Path,
    repo_path: &Path,
    str_args: &[&str],
    envs: &[(&str, &str)],
    prompts: bool,
) -> AppResult<Command> {
    refuse_options_never_given(str_args)?;
    let folder = folder_git_runs_in(repo_path, str_args);
    let dot_git = dot_git_of(&folder);
    if dot_git == DotGit::Absent {
        refuse_without_a_repository(&folder, str_args, envs)?;
    }
    super::gitdir::refuse_a_file_never_read(&folder)?;
    // Not println!: it panics when stdout is a pipe the reader already closed (`ctrlgit | head`).
    let _ = writeln!(
        std::io::stdout(),
        "[git] {} $ git {}",
        repo_path.display(),
        str_args
            .iter()
            .map(|arg| without_url_password(arg))
            .collect::<Vec<_>>()
            .join(" ")
    );
    started_git(str_args);

    let mut cmd = Command::new(git_bin);
    hide_console_window(&mut cmd);
    cmd.current_dir(repo_path);
    let command = git_subcommand(str_args);
    let config = command == Some("config");
    if !config {
        ignore_fsmonitor(&mut cmd);
        no_signatures_in_logs(&mut cmd);
        if command.is_some_and(leaves_the_submodules) {
            // Over the setting: see there.
            cmd.arg("-c").arg("submodule.recurse=false");
        }
        if command.is_some_and(|command| ["rebase", "pull", "submodule"].contains(&command)) {
            for setting in A_LIST_OF_ONE_LINE_PER_COMMIT {
                cmd.arg("-c").arg(setting);
            }
        }
    }
    refuse_hidden_bare_repositories(&mut cmd, &folder, dot_git, !config);
    let mut without_hooks = false;
    if command.is_some_and(|command| {
        (hooks_skipped_on_this_thread() && command != "config")
            || (skip_hooks_when_replaying() && replays_commits(command))
    }) && let Some(off) = no_hooks_config()
    {
        for setting in off {
            cmd.arg("-c").arg(setting);
        }
        without_hooks = true;
    }
    // A command built by hand to run without hooks ([`no_hooks_args`]).
    let without_hooks =
        without_hooks || (command != Some("config") && has_no_hooks_folder(str_args));
    // Never inside the submodules by itself, whatever the settings say: CtrlGit looks at what
    // each one runs before it fetches there (`ops::submodule_fetch`).
    if matches!(command, Some("fetch" | "pull" | "remote" | "submodule"))
        && !crate::trust_nested::is_free(repo_path)
    {
        cmd.arg("-c").arg(NOT_IN_THE_SUBMODULES);
    }
    if !config {
        for setting in crate::trust_nested::settings_to_stay_out(repo_path) {
            cmd.arg("-c").arg(setting);
        }
    }
    if command == Some("push") && only_as_on_demand_on_this_thread() {
        cmd.arg("-c").arg("push.recurseSubmodules=on-demand");
    }
    match command {
        // *Retry without pre-rebase*: `git rebase --no-verify` skips that hook alone (a file of
        // the hooks folder or one set in the settings); the commits replayed run theirs.
        Some("rebase") if pre_rebase_skipped_on_this_thread() && starts_a_rebase(str_args) => {
            let at = subcommand_at(str_args).map_or(0, |at| at + 1);
            cmd.args(&str_args[..at]);
            cmd.arg("--no-verify");
            cmd.args(&str_args[at..]);
        }
        _ => {
            cmd.args(str_args);
        }
    }

    // No terminal prompts: questions go to CtrlGit's dialog, or nowhere.
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    // ssh may still be answered the kept passphrase of CtrlGit's key when git may not ask.
    let ssh_may_ask = if prompts {
        crate::askpass::let_git_ask(&mut cmd);
        true
    } else {
        crate::askpass::forbid_prompts(&mut cmd)
    };
    // The SSH mode of Settings (`GIT_SSH_COMMAND`); nothing in the System mode.
    crate::ssh::apply(&mut cmd, ssh_may_ask);
    english_messages(&mut cmd);
    cmd.envs(envs.iter().copied());
    // After `envs`: their own `GIT_CONFIG_COUNT` entries stay, these follow.
    if without_hooks {
        for name in config_hooks_off_by_name(repo_path, command) {
            crate::askpass::add_config_entry(&mut cmd, &format!("hook.{name}.enabled"), "false");
        }
    }

    // Disable optional locks on read-only inspection commands to avoid contention, unless the
    // caller asks for them (*Refresh Git's View*: a `git status` that writes the index).
    if command.is_some_and(is_read_only)
        && !envs.iter().any(|(key, _)| *key == "GIT_OPTIONAL_LOCKS")
    {
        cmd.env("GIT_OPTIONAL_LOCKS", "0");
    }
    Ok(cmd)
}

/// Refuses `args` when one of them, before `--`, is an option that makes git write a file of its
/// choice (`--output`) or start a program (`--upload-pack`, `--receive-pack`, `--exec`): no command of
/// CtrlGit's gives these, so it is a name or a revision git would take for an option. The callers
/// look first ([`crate::ops::not_an_option`], [`super::gitdir::object_id`]): this is for one that did
/// not. *Export Archive* alone names its file to git, and its revision is looked at there.
fn refuse_options_never_given(args: &[&str]) -> AppResult<()> {
    let Some(at) = subcommand_at(args) else {
        return Ok(());
    };
    let writes = matches!(
        args[at],
        "blame"
            | "diff"
            | "diff-files"
            | "diff-index"
            | "diff-tree"
            | "format-patch"
            | "log"
            | "range-diff"
            | "reflog"
            | "rev-list"
            | "shortlog"
            | "show"
            | "whatchanged"
    ) || (args[at] == "stash" && matches!(args.get(at + 1), Some(&"show" | &"list")));
    let starts = matches!(
        args[at],
        "archive" | "clone" | "fetch" | "ls-remote" | "pull" | "push" | "remote" | "submodule"
    );
    if !writes && !starts {
        return Ok(());
    }
    let mut before = "";
    for arg in args[at + 1..].iter().copied() {
        if matches!(arg, "--" | "--end-of-options") {
            break;
        }
        // The text looked for, whatever it is.
        let is_a_value = matches!(before, "-S" | "-G");
        before = arg;
        let name = arg.split_once('=').map_or(arg, |(name, _)| name);
        let never_given = (writes && name == "--output")
            // git takes these shortened too.
            || (starts
                && name.len() > 2
                && ["--upload-pack", "--receive-pack", "--exec"]
                    .iter()
                    .any(|option| option.starts_with(name)));
        if never_given && !is_a_value {
            return Err(AppError::General(format!(
                "'{}' is not a valid name or revision: git would read it as an option.",
                without_url_password(arg)
            )));
        }
    }
    Ok(())
}

/// The commands that ask nothing of a repository, or make one.
const WITHOUT_A_REPOSITORY: &[&str] = &[
    "check-ref-format",
    "clone",
    "config",
    "credential",
    "hash-object",
    "help",
    "init",
    "ls-remote",
    "var",
    "version",
];

/// Refuses a git that needs a repository in `folder`, which has no `.git`: git would look above it
/// and act on another repository. The tab of a submodule deinitialized in a terminal showed the
/// repository above, and a *Hard Reset* there threw its uncommitted changes away (ALTRUI-8 of the
/// data loss hunt). Not a Git folder itself (`.git/modules/<name>`), nor a command that names one.
/// Every action comes through here, and `folder`'s `.git` was looked at already for
/// [`refuse_hidden_bare_repositories`]: with one there, nothing more is read.
fn refuse_without_a_repository(
    folder: &Path,
    args: &[&str],
    envs: &[(&str, &str)],
) -> AppResult<()> {
    let needs_one = git_subcommand(args).is_some_and(|command| {
        !WITHOUT_A_REPOSITORY.contains(&command)
            && !(command == "lfs" && args.last() == Some(&"version"))
    });
    let options = &args[..subcommand_at(args).unwrap_or(args.len())];
    let named = options.iter().any(|arg| arg.starts_with("--git-dir"))
        || envs.iter().any(|(name, _)| *name == "GIT_DIR");
    if !needs_one || named || !folder.is_dir() || git_directory_shape(folder) != Some(false) {
        return Ok(());
    }
    refuse_a_repository_gone(folder)
}

/// How [`refuse_a_repository_gone`] starts.
pub const REPOSITORY_GONE: &str = "This is no longer a Git repository";

/// Refuses when the working tree at `root` has no `.git` any more: what reads or runs something
/// there by another way than git ([`refuse_without_a_repository`]). One `lstat`.
pub fn refuse_a_repository_gone(root: &Path) -> AppResult<()> {
    let shown = root.display();
    // The path last: the status bar shows the start of a line.
    let why = match std::fs::symlink_metadata(root.join(".git")) {
        Ok(_) => return Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            format!(
                "{REPOSITORY_GONE}, its .git is gone: '{shown}'. CtrlGit does nothing there: git would \
                 act on the repository above it, if there is one."
            )
        }
        Err(error) => {
            format!("'{shown}' can't be read as a Git repository: its .git ({error}). Try again.")
        }
    };
    Err(AppError::Refused(why))
}

/// [`refuse_a_repository_gone`], and also when git skips the `.git` that is there (an empty folder, one
/// with no `HEAD`, a link to nowhere): for a program that runs a git of its own in `root` (`gh`,
/// `glab`), which would go up to the repository above. The git CtrlGit starts is stopped there
/// ([`stop_looking_above`]).
pub(crate) fn refuse_unless_git_takes_it(root: &Path) -> AppResult<()> {
    refuse_a_repository_gone(root)?;
    match dot_git_of(root) {
        DotGit::Taken => Ok(()),
        _ => Err(AppError::Refused(format!(
            "The .git of '{}' is empty or damaged, and git does not take it for a repository.",
            root.display()
        ))),
    }
}

/// Runs git and hands over what it writes as it comes, for a read too long to wait for. Setting
/// `cancel`, also from `on_output`, ends git at once, even while it writes nothing, and is not an
/// error. The console logs the command, not what it wrote.
pub(crate) fn git_exec_stream<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    envs: &[(&str, &str)],
    cancel: &AtomicBool,
    on_output: &mut dyn FnMut(&[u8]),
) -> AppResult<()> {
    git_exec_stream_until(
        repo_path,
        args,
        envs,
        None,
        &|| cancel.load(Ordering::Relaxed),
        on_output,
    )
}

/// [`git_exec_stream`] with `input` on git's standard input, ended once `stopped` says so. git is
/// ended with what it started: on Windows the `git.exe` found can be a launcher, and the git it
/// runs, still walking the history, holds the output open after the launcher is gone.
pub(crate) fn git_exec_stream_until<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    envs: &[(&str, &str)],
    input: Option<&[u8]>,
    stopped: &(dyn Fn() -> bool + Sync),
    on_output: &mut dyn FnMut(&[u8]),
) -> AppResult<()> {
    if stopped() {
        return Ok(());
    }
    let start_time = Instant::now();
    let repo_path = repo_path.as_ref();
    let git_bin = find_git()?;
    let str_args: Vec<&str> = args.iter().map(|s| s.as_ref()).collect();
    let mut cmd = git_command(&git_bin, repo_path, &str_args, envs, true)?;
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    // A group of its own, stopped whole.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let spawned = cmd.spawn().map_err(|e| {
        let message = format!("{GIT_NOT_STARTED}: {e}");
        log_git_command(
            repo_path,
            &str_args,
            start_time.elapsed().as_millis() as u64,
            false,
            None,
            "",
            &message,
        );
        AppError::GitError(message)
    });
    let mut child = spawned?;
    let tree = ProcessTree::of(&child, StopScope::Everything);
    let stdin = child.stdin.take();
    let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(AppError::General(
            "git started without its output".to_string(),
        ));
    };

    let (status, errors) = std::thread::scope(|scope| {
        if let (Some(input), Some(mut stdin)) = (input, stdin) {
            // Aside too, and dropped once written, so git sees the end of its input.
            scope.spawn(move || {
                let _ = stdin.write_all(input);
            });
        }
        // Read aside: git would stop when a full pipe of messages went unread.
        let errors = scope.spawn(move || {
            let mut text = Vec::new();
            let _ = stderr.read_to_end(&mut text);
            text
        });
        // Apart from the reading, which can't see `stopped` while git writes nothing.
        let child = &mut child;
        let tree = &tree;
        let watcher = scope.spawn(move || {
            let mut pause = PollPause::default();
            loop {
                if stopped() {
                    stop_process_tree(child, tree);
                    return child.wait();
                }
                match child.try_wait() {
                    Ok(Some(status)) => return Ok(status),
                    Ok(None) => pause.sleep(),
                    Err(e) => return Err(e),
                }
            }
        });
        let mut buffer = vec![0; 64 * 1024];
        while !stopped() {
            match stdout.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => on_output(&buffer[..read]),
            }
        }
        drop(stdout);
        (watcher.join(), errors.join())
    });

    let stderr = String::from_utf8_lossy(&errors.unwrap_or_default()).into_owned();
    let status = status.ok().and_then(Result::ok);
    let success = stopped() || status.is_some_and(|s| s.success());
    let code = status.and_then(|s| s.code());
    log_git_command(
        repo_path,
        &str_args,
        start_time.elapsed().as_millis() as u64,
        success,
        code,
        "",
        &stderr,
    );
    if success {
        Ok(())
    } else if stderr.trim().is_empty() {
        Err(AppError::GitError(format!(
            "git {} exited with status {}",
            // The command, not a `-c` before it (counter-review of the 0.34 phase 9b).
            git_subcommand(&str_args)
                .or(str_args.first().copied())
                .unwrap_or(""),
            code.unwrap_or(-1)
        )))
    } else {
        Err(AppError::GitError(stderr.trim().to_string()))
    }
}

/// Before the system's reason, when git could not be started at all.
pub(crate) const GIT_NOT_STARTED: &str = "Failed to start git process";

/// What a git command cancelled with [`cancellable`] fails with.
pub(crate) const GIT_CANCELLED: &str = "Cancelled before it finished";

/// Whether an error, as the operation that ran the git command words it ("Pull failed: Git
/// error: …"), is the one a [`cancellable`] command stopped with.
pub fn is_cancelled(error: &str) -> bool {
    error.trim_end().ends_with(GIT_CANCELLED)
}

/// Said, before [`GIT_CANCELLED`], by a cancelled command that writes the index or the files
/// (a checkout, a reset, a pull, a stash...): it may have left them half updated
/// (docs/reviews/GIT_SEMANTICS_AUDIT.md, 46). The lock files it left are already removed.
const STOPPED_WHILE_WRITING: &str = "git was stopped while it was updating the files";

/// Before the line of [`written_before_cancel`] in a cancelled command's error, and after it.
const HAD_WRITTEN: (&str, &str) = ("It had written: \u{201c}", "\u{201d}. ");

/// What a command stopped with *Cancel* had written that says where the user's changes are (a
/// hook that puts them in a patch or a stash names it only there), else a commit's last line,
/// which is its hook's; `None` when it wrote neither. The Git Console has everything.
pub fn written_before_cancel(error: &str) -> Option<&str> {
    if !is_cancelled(error) {
        return None;
    }
    let (_, rest) = error.split_once(HAD_WRITTEN.0)?;
    rest.split_once(HAD_WRITTEN.1).map(|(line, _)| line)
}

/// The line [`written_before_cancel`] gives of `written`, what `args` wrote before it was stopped.
fn line_that_matters<'a>(args: &[&str], written: &'a str) -> Option<&'a str> {
    let lines = || {
        written
            .lines()
            // A progress line writes over itself.
            .map(|line| line.rsplit('\r').find(|part| !part.trim().is_empty()))
            .map(|line| line.unwrap_or_default().trim())
            .filter(|line| !line.is_empty())
    };
    let runs_hooks = matches!(
        git_subcommand(args),
        Some("commit" | "merge" | "pull" | "rebase" | "cherry-pick" | "revert" | "am" | "push")
    );
    // Not a branch the server has (`* [new branch] patch-1 -> origin/patch-1`).
    let says_where = |line: &&str| {
        let line = line.to_ascii_lowercase();
        !line.contains(" -> ")
            && (line.contains("stash") || (line.contains("patch") && line.contains(['/', '\\'])))
    };
    runs_hooks
        .then(|| lines().rfind(says_where))
        .flatten()
        .or_else(|| {
            (git_subcommand(args) == Some("commit"))
                .then(|| lines().next_back())
                .flatten()
        })
}

/// Whether a cancelled command was stopped while it was updating the files: the state read
/// after it is worth a look ([`STOPPED_WHILE_WRITING`]).
pub fn stopped_while_writing(error: &str) -> bool {
    is_cancelled(error) && error.contains(STOPPED_WHILE_WRITING)
}

thread_local! {
    // The flag the git commands this thread runs stop at, inside `cancellable`.
    static CANCEL: std::cell::RefCell<Option<std::sync::Arc<AtomicBool>>> =
        const { std::cell::RefCell::new(None) };
}

/// The pauses between two looks at a git process that can be cancelled: 1 ms, then twice as
/// long each time up to 20 ms. Most git commands end in a few milliseconds: a fixed 20 ms made
/// each of them take at least that long, five of them 70 ms for a conflict's side kept in the
/// queue against 10 ms without a cancel flag (`bench_conflict_sides`, Linux). The backoff alone
/// still lost up to 20 ms on each git that takes ~55 ms (Windows, 320 ms against 286), so
/// `wait_for_output` also wakes when git's pipes end (293 ms). A cancel is still seen within 20 ms.
#[derive(Default)]
struct PollPause(u32);

impl PollPause {
    /// The next pause, each twice the last up to 20 ms.
    fn next(&mut self) -> Duration {
        let pause = Duration::from_millis((1u64 << self.0).min(20));
        self.0 = (self.0 + 1).min(5);
        pause
    }

    fn sleep(&mut self) {
        std::thread::sleep(self.next());
    }
}

/// Runs `f` so that every git command it starts on this thread stops, with what it started,
/// once `cancel` is set, and every later one fails at once with [`GIT_CANCELLED`]: a fetch,
/// pull or push can be stopped without each operation taking a flag of its own.
pub fn cancellable<T>(cancel: std::sync::Arc<AtomicBool>, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<std::sync::Arc<AtomicBool>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            CANCEL.with(|current| *current.borrow_mut() = previous);
        }
    }
    let _restore = Restore(CANCEL.with(|current| current.borrow_mut().replace(cancel)));
    f()
}

/// Whether the *Cancel* of what this thread runs was asked: for a long look at the disk, between the git
/// commands that stop by themselves.
pub(crate) fn cancel_asked() -> bool {
    CANCEL.with(|current| {
        (current.borrow().as_ref()).is_some_and(|cancel| cancel.load(Ordering::Relaxed))
    })
}

/// Runs `f` with the git commands of this thread out of the reach of the *Cancel* that may have
/// stopped the one before them: what puts the user's work back after it.
pub(crate) fn not_cancelled<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(Option<std::sync::Arc<AtomicBool>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            CANCEL.with(|current| *current.borrow_mut() = previous);
        }
    }
    let _restore = Restore(CANCEL.with(|current| current.borrow_mut().take()));
    f()
}

/// From here to the end of the [`cancellable`] run on this thread, *Cancel* no longer stops its
/// git commands: what the run did before cannot be left half done. A discard whose files the
/// bin already took runs its restore, or they stay deleted from the working tree with nothing in
/// their place (Windows verification of 2026-12-02: the bin took 1 000 files, *Cancel* came
/// meanwhile, and the `git restore` after it was cancelled).
pub fn past_cancelling() {
    CANCEL.with(|current| *current.borrow_mut() = None);
}

/// [`past_cancelling`] for a run that has done nothing yet: when *Cancel* came while it waited
/// in the queue, it fails with [`GIT_CANCELLED`] and does nothing, as the bar already says it was
/// cancelled; otherwise *Cancel* no longer stops it from here (the release review of 2026-12-07,
/// minor 14: a conflict's side or *Restart* waiting in the queue ran after *Cancel*).
pub fn past_cancelling_unless_cancelled() -> AppResult<()> {
    if current_cancel().is_some_and(|cancel| cancel.load(Ordering::Relaxed)) {
        return Err(AppError::GitError(GIT_CANCELLED.to_string()));
    }
    past_cancelling();
    Ok(())
}

pub(crate) fn current_cancel() -> Option<std::sync::Arc<AtomicBool>> {
    CANCEL.with(|current| current.borrow().clone())
}

/// How a git ended ([`wait_for_output`]).
struct Ended {
    /// `None` when it was cancelled.
    status: Option<std::process::ExitStatus>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Feeds `input` to `child` and collects everything it writes, all at the same time: a git
/// that answers line by line while it reads (`cat-file --batch`) would otherwise wait for its
/// output to be read while CtrlGit waits for its input to be read, both forever. No status when
/// `cancel` was set and the process was stopped, with what it had written; `hooks` says then
/// whether it may be running one ([`stop_process_tree_with_hooks`]).
fn wait_for_output(
    child: &mut std::process::Child,
    input: Option<&[u8]>,
    cancel: Option<&AtomicBool>,
    tree: &ProcessTree,
    stopped_by_force: &std::cell::Cell<bool>,
    hooks: impl Fn() -> bool,
) -> std::io::Result<Ended> {
    fn read_all(mut pipe: impl Read) -> Vec<u8> {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        bytes
    }
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    std::thread::scope(|scope| {
        if let (Some(input), Some(mut stdin)) = (input, stdin) {
            // Dropped once written, so git sees the end of its input.
            scope.spawn(move || {
                let _ = stdin.write_all(input);
            });
        }
        // Each reader says when its pipe ends: git closes them as it exits, so the wait below
        // wakes then instead of at its next pause (up to 20 ms late for each git command).
        let (ended, pipe_ended) = std::sync::mpsc::channel::<()>();
        let mut open = usize::from(stdout.is_some()) + usize::from(stderr.is_some());
        let read = |pipe: Box<dyn Read + Send>, ended: std::sync::mpsc::Sender<()>| {
            scope.spawn(move || {
                let bytes = read_all(pipe);
                let _ = ended.send(());
                bytes
            })
        };
        let stdout = stdout.map(|pipe| read(Box::new(pipe), ended.clone()));
        let stderr = stderr.map(|pipe| read(Box::new(pipe), ended.clone()));
        drop(ended);
        let status = match cancel {
            None => child.wait().map(Some),
            Some(cancel) => {
                let mut pause = PollPause::default();
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        let hooks = cfg!(unix) && hooks();
                        stopped_by_force.set(stop_process_tree_with_hooks(child, tree, hooks));
                        break Ok(None);
                    }
                    match child.try_wait() {
                        Ok(Some(status)) => break Ok(Some(status)),
                        Ok(None) if open == 0 => pause.sleep(),
                        Ok(None) => {
                            if pipe_ended.recv_timeout(pause.next()).is_ok() {
                                open -= 1;
                                // From here only the exit is awaited: look again soon.
                                pause = PollPause::default();
                            }
                        }
                        Err(e) => break Err(e),
                    }
                }
            }
        };
        let stdout = stdout.map(|reader| reader.join().unwrap_or_default());
        let stderr = stderr.map(|reader| reader.join().unwrap_or_default());
        Ok(Ended {
            status: status?,
            stdout: stdout.unwrap_or_default(),
            stderr: stderr.unwrap_or_default(),
        })
    })
}

/// Runs git. With `prompts`, git and ssh may ask the user through CtrlGit's dialog
/// (`askpass.rs`); without, they may ask nothing.
fn git_exec_raw<S: AsRef<str>>(
    repo_path: &Path,
    args: &[S],
    stdin_data: Option<&[u8]>,
    envs: &[(&str, &str)],
    prompts: bool,
) -> AppResult<(Vec<u8>, Vec<u8>)> {
    let start_time = Instant::now();
    let git_bin = find_git()?;
    let str_args: Vec<&str> = args.iter().map(|s| s.as_ref()).collect();
    if let Some(at) = subcommand_at(&str_args) {
        crate::trust_nested::before(repo_path, &str_args, at)?;
        crate::ops::commands_ahead::before(repo_path, &str_args, at)?;
        let edited = envs.iter().any(|(name, _)| *name == "GIT_SEQUENCE_EDITOR");
        crate::over_repositories::before(repo_path, &str_args, at, stdin_data, edited)?;
        crate::ops::sparse_untracked::before(repo_path, &str_args, at, stdin_data, edited)?;
    }
    let mut cmd = git_command(&git_bin, repo_path, &str_args, envs, prompts)?;

    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    let cancel = current_cancel();
    if cancel
        .as_ref()
        .is_some_and(|cancel| cancel.load(Ordering::Relaxed))
    {
        log_git_command(repo_path, &str_args, 0, false, None, "", GIT_CANCELLED);
        return Err(AppError::GitError(GIT_CANCELLED.to_string()));
    }
    // A command that can be cancelled is stopped with everything it started (ssh, git-lfs): in
    // a process group of its own. Without prompts git already runs in a session of its own.
    #[cfg(unix)]
    if cancel.is_some() && prompts {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    // A command that can be cancelled and writes the index: the locks it may leave if it is.
    let locks_before = cancel
        .as_ref()
        .and_then(|_| super::left_locks::before(repo_path, &str_args));

    let mut child = cmd.spawn().map_err(|e| {
        let duration_ms = start_time.elapsed().as_millis() as u64;
        log_git_command(
            repo_path,
            &str_args,
            duration_ms,
            false,
            None,
            "",
            &format!("{GIT_NOT_STARTED}: {e}"),
        );
        AppError::GitError(format!("{GIT_NOT_STARTED}: {e}"))
    })?;

    // Only a command that can be cancelled is ever stopped.
    let tree = if cancel.is_some() {
        ProcessTree::of(&child, StopScope::Everything)
    } else {
        ProcessTree::default()
    };
    let stopped_by_force = std::cell::Cell::new(false);
    let output = wait_for_output(
        &mut child,
        stdin_data,
        cancel.as_deref(),
        &tree,
        &stopped_by_force,
        || may_be_in_a_hook(repo_path, &str_args),
    );
    let output = match output {
        Ok(Ended {
            status: Some(status),
            stdout,
            stderr,
        }) => std::process::Output {
            status,
            stdout,
            stderr,
        },
        Ok(Ended {
            status: None,
            stdout,
            stderr,
        }) => {
            let duration_ms = start_time.elapsed().as_millis() as u64;
            // Stopped by CtrlGit: the locks its git could not remove are removed now rather
            // than offered 30 s later, never one another program holds (`left_locks`).
            let mut error = match &locks_before {
                Some(before) => {
                    super::left_locks::remove_left(before, stopped_by_force.get());
                    format!("{STOPPED_WHILE_WRITING}. ")
                }
                None => String::new(),
            };
            // What it wrote is kept: a hook stopped midway may have said there, and nowhere else,
            // where it put the user's changes.
            let stdout = String::from_utf8_lossy(&stdout);
            let mut stderr = String::from_utf8_lossy(&stderr).into_owned();
            let line = line_that_matters(&str_args, &stderr)
                .or_else(|| line_that_matters(&str_args, &stdout));
            if let Some(line) = line {
                error.push_str(&format!("{}{line}{}", HAD_WRITTEN.0, HAD_WRITTEN.1));
            }
            error.push_str(GIT_CANCELLED);
            if !stderr.is_empty() && !stderr.ends_with('\n') {
                stderr.push('\n');
            }
            stderr.push_str(&error);
            log_git_command(
                repo_path,
                &str_args,
                duration_ms,
                false,
                None,
                &stdout,
                &stderr,
            );
            return Err(AppError::GitError(error));
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as u64;
            log_git_command(
                repo_path,
                &str_args,
                duration_ms,
                false,
                None,
                "",
                &format!("Failed reading git output: {}", e),
            );
            return Err(AppError::GitError(format!(
                "Failed reading git output: {}",
                e
            )));
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let duration_ms = start_time.elapsed().as_millis() as u64;

    // `git diff` exits 1 when it shows a difference, `git merge-tree` when the merge it
    // computed has conflicts (it wrote the tree, but also when it can't read a branch: then it
    // wrote nothing): both answered.
    let success = output.status.success()
        || (str_args.first() == Some(&"diff")
            && output.status.code() == Some(1)
            && !stdout.is_empty())
        || (str_args.first() == Some(&"merge-tree")
            && output.status.code() == Some(1)
            && !stdout.is_empty());

    log_git_command(
        repo_path,
        &str_args,
        duration_ms,
        success,
        output.status.code(),
        &stdout,
        &stderr,
    );

    if success {
        drop(stdout);
        Ok((output.stdout, output.stderr))
    } else {
        let err_msg = if str_args.first() == Some(&"push")
            && !stdout.trim().is_empty()
            && !stderr.trim().is_empty()
        {
            // A pre-push hook writes to stdout: Git LFS lists there the files someone else
            // locked, which is why the push was stopped.
            format!("{}\n{}", stdout.trim(), stderr.trim())
        } else if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else if !stdout.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            format!(
                "git {} exited with status {}",
                // The command, not a `-c` before it (counter-review of the 0.34 phase 9b).
                git_subcommand(&str_args)
                    .or(str_args.first().copied())
                    .unwrap_or(""),
                output.status.code().unwrap_or(-1)
            )
        };
        Err(AppError::GitError(err_msg))
    }
}

/// git's messages in English whatever the user's language: the errors CtrlGit recognises by
/// their text (`not fully merged`, `File exists`, a rejected push, `is now empty`) are
/// recognised in every locale, and match the English of the UI. Only the language of the
/// messages changes: every other category (the character set of file names, of what hooks
/// print) stays the user's. A `LC_ALL`, which overrides every category, moves to `LANG`, the
/// lowest level, so `LC_MESSAGES` can override it.
pub(crate) fn english_messages(cmd: &mut Command) {
    english_messages_from(
        cmd,
        std::env::var_os("LC_ALL"),
        std::env::vars_os().map(|(name, _)| name),
    );
}

fn english_messages_from(
    cmd: &mut Command,
    lc_all: Option<std::ffi::OsString>,
    names: impl Iterator<Item = std::ffi::OsString>,
) {
    if let Some(all) = lc_all.filter(|all| !all.is_empty()) {
        // Under LC_ALL every category had its value: the other LC_* no longer apply either.
        for name in names.filter(|name| name.to_str().is_some_and(|name| name.starts_with("LC_"))) {
            cmd.env_remove(name);
        }
        cmd.env("LANG", all);
    }
    cmd.env("LC_MESSAGES", "C");
    // GNU gettext reads LANGUAGE before LC_MESSAGES unless the messages are "C"; gone either way.
    cmd.env_remove("LANGUAGE");
}

thread_local! {
    // Set inside `without_hooks`: the git commands this thread runs skip every hook.
    static WITHOUT_HOOKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` so that every git command it starts on this thread runs without the repository's
/// hooks (`-c core.hooksPath=` [`no_hooks_dir`]): *Retry without hooks*, when a hook such as
/// `pre-rebase` refused an operation the user then chose to run without them, this once.
pub fn without_hooks<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            WITHOUT_HOOKS.with(|current| current.set(self.0));
        }
    }
    let _restore = Restore(WITHOUT_HOOKS.with(|current| current.replace(true)));
    f()
}

fn hooks_skipped_on_this_thread() -> bool {
    WITHOUT_HOOKS.with(std::cell::Cell::get)
}

thread_local! {
    // Set inside `without_pre_rebase`: a rebase this thread starts skips `pre-rebase` alone.
    static WITHOUT_PRE_REBASE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` so that every rebase it starts on this thread runs with `--no-verify`, which skips
/// the `pre-rebase` hook and nothing else: *Retry without pre-rebase*, after that hook refused
/// a rebase, a drop or an interactive rebase (code review of 2026-11-25, B4). The hooks of the
/// commits replayed (`prepare-commit-msg`, `post-rewrite`, Git LFS's `post-checkout`) still run,
/// as with `git rebase --no-verify`. A `git pull --rebase --no-verify` still runs `pre-rebase`
/// (checked with git 2.56): a pull is retried with [`without_hooks`].
pub fn without_pre_rebase<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            WITHOUT_PRE_REBASE.with(|current| current.set(self.0));
        }
    }
    let _restore = Restore(WITHOUT_PRE_REBASE.with(|current| current.replace(true)));
    f()
}

fn pre_rebase_skipped_on_this_thread() -> bool {
    WITHOUT_PRE_REBASE.with(std::cell::Cell::get)
}

thread_local! {
    // Set inside `only_as_on_demand`.
    static ONLY_AS_ON_DEMAND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` so that every `git push` it starts on this thread runs with
/// `-c push.recurseSubmodules=on-demand`: the push of a submodule whose own setting is `only`,
/// which git's `push --recurse-submodules=on-demand` reads as `on-demand` there
/// (`--recurse-submodules=only-is-on-demand`, `submodule.c`, `push_submodule`; a value older gits
/// refuse), where a plain `git push` would push its submodules and not it. *Push Submodules
/// First* (`ops::push_submodules`).
pub fn only_as_on_demand<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            ONLY_AS_ON_DEMAND.with(|current| current.set(self.0));
        }
    }
    let _restore = Restore(ONLY_AS_ON_DEMAND.with(|current| current.replace(true)));
    f()
}

fn only_as_on_demand_on_this_thread() -> bool {
    ONLY_AS_ON_DEMAND.with(std::cell::Cell::get)
}

/// Whether the `git rebase` of `args` starts a rebase (where `pre-rebase` runs and `--no-verify`
/// is taken), not one that goes on with or ends the rebase in progress.
fn starts_a_rebase(args: &[&str]) -> bool {
    !args.iter().any(|arg| {
        matches!(
            *arg,
            "--continue" | "--abort" | "--skip" | "--quit" | "--edit-todo" | "--show-current-patch"
        )
    })
}

/// The settings (`-c` values) a git runs with to skip every hook of the repository: the hooks
/// folder somewhere no hook is ([`no_hooks_dir`]), and each event off (`hook.<event>.enabled`),
/// which also turns off the hooks set in the settings (`hook.<name>.command`), which a hooks
/// folder alone leaves running (checked with Git 2.55 and 2.56; 2.54 lacks this switch per
/// event: [`config_hooks_off_by_name`], which every git started with this hooks folder gets in
/// its environment). A git without the keys ignores them. `None` when no such folder can be
/// made.
pub fn no_hooks_config() -> Option<Vec<String>> {
    let dir = no_hooks_dir()?;
    let mut settings = vec![format!("core.hooksPath={}", dir.display())];
    settings.extend(
        crate::trust::HOOK_NAMES
            .iter()
            .map(|event| format!("hook.{event}.enabled=false")),
    );
    Some(settings)
}

/// Whether `args` hold the `-c core.hooksPath=` of [`no_hooks_config`]: a command built by hand
/// to run without hooks ([`no_hooks_args`]).
fn has_no_hooks_folder(args: &[&str]) -> bool {
    let Some(Some(dir)) = NO_HOOKS_DIR.get() else {
        return false;
    };
    let setting = format!("core.hooksPath={}", dir.display());
    args.windows(2)
        .any(|pair| pair[0] == "-c" && pair[1] == setting)
}

/// The only git whose `hook.<x>.enabled=false` turns off the hook named `x` and not the event `x`
/// (`config_hooks_off_by_name`). A version branch (rule R9.8): git offers no setting that
/// turns a hook off by its event in 2.54, and no way to ask which names a hook is known by short of
/// reading the settings. It goes once the oldest tested git (`RECOMMENDED_GIT`) is 2.55 or newer.
pub const HOOK_ENABLED_BY_NAME_ONLY_GIT: (u32, u32) = (2, 54);

/// Git 2.54 has the hooks set in the settings (`hook.<name>.command` run on each
/// `hook.<name>.event`) but reads `hook.<x>.enabled=false` as the switch of the hook *named*
/// `x` only; 2.55 made it the switch of the event `x` too (`hook.c`). So with 2.54 such a hook
/// kept running in *Continue without hooks* and the retries without hooks (checked with Git
/// 2.54.0, 2.55.0 and 2.56.0: plan after review 2026-11-25, phase 7). With 2.54 each name the
/// settings read in `repo_path` give gets `hook.<name>.enabled=false`, in the environment
/// (`GIT_CONFIG_KEY_<n>`): a `-c` is split at its first `=`, and a hook's name may hold one
/// (`[hook "a=b"]`, review 2026-11-26, M2). For a `command` that may go into the submodules
/// (any push, which `push.recurseSubmodules` sends into them; `submodule update`; a fetch or
/// pull, which fetches them; any command with `submodule.recurse` on), the names of the
/// submodules checked out under `repo_path` are read too, at every level (not those of a
/// submodule not checked out, whose clone a fetch may still enter): git passes the environment (and the `-c`)
/// on to the git it runs in a submodule, whose own settings may set hooks (M3). One `git config
/// --get-regexp` for the repository, and for such a command one per submodule and one per
/// `.gitmodules`, only for a command run without hooks, kept for the commands of the same
/// repository that follow on this thread within 10 s (a retry runs several); none with any
/// other version (the version is read once per executable).
fn config_hooks_off_by_name(repo_path: &Path, command: Option<&str>) -> Vec<String> {
    /// What was read for a repository: its names, whether `submodule.recurse` is on, and its
    /// submodules' names once a command needed them.
    struct Read {
        path: PathBuf,
        at: Instant,
        names: Vec<String>,
        recurse: bool,
        submodules: Option<Vec<String>>,
    }
    thread_local! {
        static READ: std::cell::RefCell<Option<Read>> = const { std::cell::RefCell::new(None) };
    }
    let root = repo_path.to_string_lossy();
    if !crate::ops::git_version(&root)
        .is_some_and(|(major, minor, _)| (major, minor) == HOOK_ENABLED_BY_NAME_ONLY_GIT)
    {
        return Vec::new();
    }
    let kept = READ.with(|read| {
        read.borrow_mut()
            .take()
            .filter(|read| read.path == repo_path && read.at.elapsed() < Duration::from_secs(10))
    });
    let mut read = kept.unwrap_or_else(|| {
        let (names, recurse) = config_hook_settings_in(repo_path);
        Read {
            path: repo_path.to_path_buf(),
            at: Instant::now(),
            names,
            recurse,
            submodules: None,
        }
    });
    let descends = read.recurse || matches!(command, Some("push" | "submodule" | "fetch" | "pull"));
    if descends && read.submodules.is_none() {
        let mut names = Vec::new();
        submodule_hook_names(repo_path, 1, &mut names);
        read.submodules = Some(names);
    }
    let mut names = read.names.clone();
    if descends {
        names.extend(read.submodules.iter().flatten().cloned());
    }
    names.sort_unstable();
    names.dedup();
    READ.with(|kept| *kept.borrow_mut() = Some(read));
    names
}

/// How deep [`submodule_hook_names`] goes into submodules of submodules.
const SUBMODULE_LEVELS: usize = 8;

/// The names of the hooks the settings read in `repo` set (`hook.<name>.event`), and whether
/// they turn `submodule.recurse` on (read as git reads a boolean). Only `git config`, which
/// never runs a hook and never comes back here.
fn config_hook_settings_in(repo: &Path) -> (Vec<String>, bool) {
    // Exit 1 when none is set.
    let listing = git_exec(
        repo,
        &[
            "config",
            "-z",
            "--get-regexp",
            r"^(hook\..*\.event|submodule\.recurse)$",
        ],
    )
    .unwrap_or_default();
    let mut names = Vec::new();
    let mut recurse = false;
    // `<key>\n<value>\0`, or `<key>\0` for a key set without a value (true): the section and
    // the key in lower case, a hook's name as set.
    for entry in listing.split('\0').filter(|entry| !entry.is_empty()) {
        let (key, value) = match entry.split_once('\n') {
            Some((key, value)) => (key, Some(value)),
            None => (entry, None),
        };
        if key == "submodule.recurse" {
            recurse = value.is_none_or(|value| {
                let value = value.trim().to_ascii_lowercase();
                matches!(value.as_str(), "true" | "yes" | "on")
                    || value.parse::<i64>().is_ok_and(|number| number != 0)
            });
        } else if let Some(name) = key
            .strip_prefix("hook.")
            .and_then(|key| key.strip_suffix(".event"))
        {
            names.push(name.to_string());
        }
    }
    (names, recurse)
}

/// Adds to `names` those of the hooks set in each submodule checked out under `repo` (one with
/// a `.git` in its folder: git starts nothing in the others), and in theirs, down to
/// [`SUBMODULE_LEVELS`].
fn submodule_hook_names(repo: &Path, level: usize, names: &mut Vec<String>) {
    if level > SUBMODULE_LEVELS || !repo.join(".gitmodules").is_file() {
        return;
    }
    let paths = git_exec(
        repo,
        &[
            "config",
            "-z",
            "--file",
            ".gitmodules",
            "--get-regexp",
            r"^submodule\..*\.path$",
        ],
    )
    .unwrap_or_default();
    for path in paths
        .split('\0')
        .filter_map(|entry| entry.split_once('\n'))
        .map(|(_, path)| path)
        .filter(|path| {
            !path.is_empty()
                && Path::new(path)
                    .components()
                    .all(|part| matches!(part, std::path::Component::Normal(_)))
        })
    {
        let submodule = repo.join(path);
        if submodule.join(".git").exists() {
            names.extend(config_hook_settings_in(&submodule).0);
            submodule_hook_names(&submodule, level + 1, names);
        }
    }
}

/// [`no_hooks_config`] as `git` arguments (`-c <setting>` each), for a command built by hand
/// (`repo_path` is not read: the git started with them gets, in its environment, the switches
/// by name of Git 2.54 for the repository it runs in, [`config_hooks_off_by_name`]).
pub fn no_hooks_args(_repo_path: &str) -> crate::error::AppResult<Vec<String>> {
    let settings = no_hooks_config().ok_or_else(|| {
        crate::error::AppError::GitError("Could not create an empty hooks folder.".to_string())
    })?;
    Ok(settings
        .into_iter()
        .flat_map(|setting| ["-c".to_string(), setting])
        .collect())
}

static SKIP_HOOKS_WHEN_REPLAYING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Follows the "Skip hooks when replaying commits" setting (`ctrlgit.git.skipHooksWhenReplaying`,
/// off by default): when on, rebase, cherry-pick and revert run without the repository's hooks.
/// Off, they run every hook git runs, as from a terminal.
pub fn set_skip_hooks_when_replaying(skip: bool) {
    SKIP_HOOKS_WHEN_REPLAYING.store(skip, std::sync::atomic::Ordering::Relaxed);
}

pub fn skip_hooks_when_replaying() -> bool {
    SKIP_HOOKS_WHEN_REPLAYING.load(std::sync::atomic::Ordering::Relaxed)
}

/// The git command of `args`, after the options git itself takes first (`-c <name>=<value>`,
/// `-C <path>`, flags): `rebase` in `-c commit.cleanup=scissors rebase --continue`.
fn git_subcommand<'a>(args: &[&'a str]) -> Option<&'a str> {
    subcommand_at(args).map(|at| args[at])
}

/// Where [`git_subcommand`] is in `args`.
pub(crate) fn subcommand_at(args: &[&str]) -> Option<usize> {
    let mut at = 0;
    while let Some(&arg) = args.get(at) {
        match arg {
            "-c" | "-C" => at += 2,
            _ if arg.starts_with('-') => at += 1,
            _ => return Some(at),
        }
    }
    None
}

/// Commands that recreate commits that already exist, whose hooks the setting above can skip:
/// commit hooks that read the branch name stop a rebase (its HEAD is detached), and ones that
/// compare the message with the branch's issue id (JIRA) stop a commit picked from another
/// branch, on every commit.
fn replays_commits(cmd: &str) -> bool {
    matches!(cmd, "rebase" | "cherry-pick" | "revert")
}

/// Turns git's file system monitor off (`core.fsmonitor=false`) for a git CtrlGit starts, before
/// its command: git then looks at the files themselves, as the in-process status CtrlGit shows
/// does, instead of trusting the monitor's list of changed files. A change the monitor missed
/// (seen on Windows, in a submodule) is otherwise not there for git: `git add` does nothing and
/// says nothing, `git diff` leaves it out of what a discard puts in the bin, and a checkout
/// (`switch`, `bisect`, `submodule update`), `worktree remove` or `submodule deinit` overwrites
/// or deletes it instead of refusing. Every command, `status` and `commit` included: a list of
/// the commands that look at the files missed each new one. The user's setting stays as it is
/// and git in a terminal keeps using the monitor; a `-c` reaches the git processes a command
/// starts (`GIT_CONFIG_PARAMETERS`), so `pull`'s merge and the checkout in a submodule get it too.
/// A command that writes the index writes it without the monitor's token, so the next `git
/// status` in a terminal checks every file once (on 100 000 files 37 → 57 ms, review
/// 2026-11-20, section 6.1). Not `git config`, which never asks the monitor: it would list the
/// `-c` as the setting's value, and *Repository Health* would read the monitor as off.
pub(crate) fn ignore_fsmonitor(cmd: &mut Command) {
    cmd.arg("-c").arg("core.fsmonitor=false");
}

/// Whether `command` moves no submodule: these leave each where it is, whatever `submodule.recurse`
/// says (Git 2.39 to 2.56), but with it on one that git refuses, *Abort* and *Skip* take every
/// submodule back to its last commit, the uncommitted changes in it lost and never said
/// (SOTTOMODULI2-1 of the search for lost work), and git 2.35's rebase does it on its way. So git
/// gets the setting off for them. A pull that brings the first submodule needs it on: not `pull`,
/// which runs in steps with a submodule checked out (`ops::pull_steps`).
fn leaves_the_submodules(command: &str) -> bool {
    matches!(
        command,
        "merge" | "rebase" | "cherry-pick" | "revert" | "am"
    )
}

/// `log.showSignature=false` for a git CtrlGit starts, after [`ignore_fsmonitor`] and for the
/// same commands: with the setting on, `git log` and `git show` print the check of each
/// signature before the format CtrlGit asked for, which read as the commit's message (an *Amend*
/// opened on *Good "git" signature for …*, and the line went into the commit), and *Drop* and a
/// rebase said the branch had changed (review of the 0.34, I10). A signature is read with `%G?`,
/// which the setting does not change. Not `git config`, which would list it as the setting.
pub(crate) fn no_signatures_in_logs(cmd: &mut Command) {
    cmd.arg("-c").arg("log.showSignature=false");
}

/// `-c safe.bareRepository=explicit` for a git that runs in a folder with no `.git` of its own
/// (phase 1 of the restructuring plan; Matteo's choice of 2026-11-30): an untracked folder, a
/// folder given at start that is not a repository's own, a temporary folder (for the git
/// started here; Git Credential Manager's sign-in and the clone start theirs elsewhere, and git
/// refuses a bare repository another user owns there anyway). git looks there,
/// then in each folder above, for a `.git`, and takes a folder that looks like a bare repository
/// (`HEAD`, `objects`, `refs`, `config`) for the repository: a bare repository committed into
/// another one's tree, or left in an archive, would have its settings (filters, the pager, the
/// signature program) run by the git CtrlGit starts there, a repository the trust check never
/// read. With the setting git refuses one it found that way ("cannot use bare repository") and
/// still takes one named with `--git-dir`, the folder of a working tree, a submodule or a linked
/// worktree, and its own folders inside `.git`, and pushes to and fetches from a bare repository
/// named by its path (checked with Git 2.56; Git 2.35 ignores the key). In a folder with a
/// `.git` nothing is added: the `-c` would reach the hooks too (`GIT_CONFIG_PARAMETERS`), and a
/// hook of the user's that runs git in a bare repository by `cd` would fail. Inside
/// [`refusing_bare_repositories`] it is added everywhere. A `.git` counts only when git takes it
/// ([`dot_git_of`], code review 2026-12-01, C1): an empty `.git` folder, a link that leads
/// nowhere or a FIFO is skipped by git, which then takes the folder itself for a bare repository
/// or goes on to the repository above it. For such a `.git` git also stops looking at the folder
/// (`GIT_CEILING_DIRECTORIES` set to the folder's parent): the folder looks like a repository of
/// its own, and the repository above (one the trust check of the folder opened never read) is
/// not the one CtrlGit shows. In a folder with no `.git` at all no git that needs a repository
/// starts ([`refuse_without_a_repository`]). A few probes of the folder per git started (the folder of `-C` when
/// the command names one; five `stat`s and a read of `HEAD` in a working tree), never a process.
/// `git config` (`with_setting` false) gets the limit above the folder but not the `-c`, which it
/// would list as a setting: it runs nothing of a repository's, but what it reads there is what
/// CtrlGit runs (the diff tool's `difftool.<tool>.cmd`), and without the limit it read the
/// settings of the repository above a folder trusted with such a `.git` (screen tests of
/// 2026-12-01, defect 1). Every `git config`, of the user's settings too: which repository one
/// reads is git's parsing of its options, which a security check does not repeat.
fn refuse_hidden_bare_repositories(
    cmd: &mut Command,
    folder: &Path,
    dot_git: DotGit,
    with_setting: bool,
) {
    if with_setting && (bare_repositories_refused_on_this_thread() || dot_git != DotGit::Taken) {
        cmd.arg("-c").arg("safe.bareRepository=explicit");
    }
    // Nor above a folder with none, for what starts there: the settings above are not its own.
    if dot_git != DotGit::Taken {
        stop_looking_above(cmd, folder);
    }
}

/// Adds the parent of `folder` to `GIT_CEILING_DIRECTORIES` (after the user's own entries), so
/// git looks for a repository in `folder` and never above it. The path is made real: git
/// ignores a relative entry. A folder that cannot be resolved gets nothing: git cannot run there.
fn stop_looking_above(cmd: &mut Command, folder: &Path) {
    // Real, as git compares the entries with its working folder (an empty entry of the user's
    // would make git take the entries after it as written), and with no `.` or `..` left for
    // `parent` to take for a folder.
    let Ok(folder) =
        std::fs::canonicalize(folder).map(crate::git::discover::simplify_verbatim_path)
    else {
        return;
    };
    let Some(parent) = folder.parent() else {
        return;
    };
    let mut entries: Vec<PathBuf> = std::env::var_os("GIT_CEILING_DIRECTORIES")
        .map(|set| std::env::split_paths(&set).collect())
        .unwrap_or_default();
    entries.push(parent.to_path_buf());
    if let Ok(joined) = std::env::join_paths(entries) {
        cmd.env("GIT_CEILING_DIRECTORIES", joined);
    }
}

/// What git makes of `<folder>/.git` when it looks for a repository in `folder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DotGit {
    /// Nothing there: git looks at `folder` itself (a bare repository), then above it.
    Absent,
    /// A Git directory, or a regular file: git takes the repository it names, or stops with an
    /// error when it names none; it never looks further.
    Taken,
    /// Something git skips, going on as if it were absent: a folder that is no Git directory (an
    /// empty one, a `HEAD` git does not take), a link that leads nowhere, a FIFO or a device; or
    /// a folder whose `commondir` CtrlGit does not read (over 1 MiB, a FIFO), whose answer is not
    /// known.
    Skipped,
}

/// [`DotGit`] for `folder`, as git's `setup_git_directory_gently_1` decides it
/// (`read_gitfile_gently`, then `is_git_directory`): `stat` of `.git` (links followed); a regular
/// file is taken whatever it holds; a folder is taken when it is a Git directory
/// ([`git_directory`]). One `lstat` where there is none or `.git` is a file, five probes and a read
/// of 255 bytes of `HEAD` in a working tree; nothing is waited on.
pub(crate) fn dot_git_of(folder: &Path) -> DotGit {
    let dot_git = folder.join(".git");
    let meta = match std::fs::symlink_metadata(&dot_git) {
        Err(_) => return DotGit::Absent,
        // Followed, as git's `stat`: one that leads nowhere is skipped.
        Ok(meta) if meta.file_type().is_symlink() => match std::fs::metadata(&dot_git) {
            Ok(meta) => meta,
            Err(_) => return DotGit::Skipped,
        },
        Ok(meta) => meta,
    };
    if meta.is_file() || (meta.is_dir() && git_directory(&dot_git) == Some(true)) {
        DotGit::Taken
    } else {
        DotGit::Skipped
    }
}

/// Whether `gitdir` is a Git directory as git's `is_git_directory` sees one: a `HEAD` that is a
/// `refs/…` link, a `ref: refs/…` or an object id (its first 255 bytes, as git's
/// `validate_headref`), and `objects` and `refs` git may enter in its common directory (the folder
/// its `commondir` names, for a linked worktree's: [`git_may_enter`]). `None` when that can't be told: a `commondir`
/// there that CtrlGit does not read (over 1 MiB, not UTF-8, a FIFO), so the common directory is
/// not known. No file is waited on: a `HEAD` that is a FIFO is no `HEAD`.
pub(crate) fn git_directory(gitdir: &Path) -> Option<bool> {
    git_directory_entering(gitdir, git_may_enter)
}

/// Whether `gitdir` has the shape of a Git directory: [`git_directory`] with `objects` and `refs`
/// folders whether or not git may enter them. What the guard keeps out of a clean as a bare
/// repository: one git does not take for a repository because it may not enter `objects` is
/// still one, and `git clean -fd` would delete what it can of it (counter-review of the merge of
/// review 2026-12-01).
pub(crate) fn git_directory_shape(gitdir: &Path) -> Option<bool> {
    git_directory_entering(gitdir, Path::is_dir)
}

fn git_directory_entering(gitdir: &Path, may_enter: fn(&Path) -> bool) -> Option<bool> {
    let head = gitdir.join("HEAD");
    let head_valid = match std::fs::symlink_metadata(&head) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::read_link(&head)
            .is_ok_and(|target| target.to_string_lossy().starts_with("refs/")),
        Ok(_) => crate::contained::open_regular(&head, true).is_ok_and(|(file, _)| {
            let mut bytes = Vec::with_capacity(255);
            if file.take(255).read_to_end(&mut bytes).is_err() {
                return false;
            }
            let text = String::from_utf8_lossy(&bytes);
            let symbolic = text
                .strip_prefix("ref:")
                // git's `isspace`: space, tab and line breaks only.
                .is_some_and(|name| {
                    name.trim_start_matches([' ', '\t', '\n', '\r'])
                        .starts_with("refs/")
                });
            let hex = text.chars().take_while(char::is_ascii_hexdigit).count();
            symbolic || hex >= 40
        }),
        Err(_) => false,
    };
    if !head_valid {
        return Some(false);
    }
    let commondir = gitdir.join("commondir");
    let common = if commondir.exists() {
        let text = crate::git::gitdir::read_small_text(&commondir)?;
        gitdir.join(text.trim_end_matches(['\n', '\r']))
    } else {
        gitdir.to_path_buf()
    };
    Some(may_enter(&common.join("objects")) && may_enter(&common.join("refs")))
}

/// Whether git's `access(path, X_OK)` passes, as `is_git_directory` asks it of `objects` and
/// `refs`: on Unix the search permission (a folder an archive left without it is skipped by git,
/// counter-review of phase 1 of review 2026-12-01); Git for Windows' `access` ignores `X_OK` and
/// asks only that the path is there.
fn git_may_enter(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: a valid NUL-terminated path; `access` only reads it.
        unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(path).is_ok()
    }
}

/// The folder git works in: `repo_path`, moved by the `-C <path>` options before the command.
fn folder_git_runs_in(repo_path: &Path, args: &[&str]) -> PathBuf {
    let mut folder = repo_path.to_path_buf();
    let end = subcommand_at(args).unwrap_or(args.len());
    let mut at = 0;
    while at < end {
        if args[at] == "-C"
            && let Some(path) = args.get(at + 1)
        {
            folder = folder.join(path);
            at += 2;
        } else if args[at] == "-c" {
            at += 2;
        } else {
            at += 1;
        }
    }
    folder
}

thread_local! {
    // Set inside `refusing_bare_repositories`.
    static REFUSING_BARE_REPOSITORIES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` so that every git command it starts on this thread refuses a bare repository it
/// finds by looking (`-c safe.bareRepository=explicit`), even in a folder that has a `.git`: for
/// a folder that may hold a repository git cannot use, with a bare repository's files in that
/// folder or above it (a nested repository whose `.git` is broken). See
/// [`refuse_hidden_bare_repositories`].
pub fn refusing_bare_repositories<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            REFUSING_BARE_REPOSITORIES.with(|current| current.set(self.0));
        }
    }
    let _restore = Restore(REFUSING_BARE_REPOSITORIES.with(|current| current.replace(true)));
    f()
}

fn bare_repositories_refused_on_this_thread() -> bool {
    REFUSING_BARE_REPOSITORIES.with(std::cell::Cell::get)
}

/// [`ignore_fsmonitor`] for a program that is not git but runs it: `gh pr checkout`, `glab mr
/// checkout`, `az repos pr checkout` (code review 2026-11-25, B8). It has no `-c` to pass on, so
/// the setting goes in the environment every git it starts reads (`GIT_CONFIG_COUNT`,
/// `GIT_CONFIG_KEY_<n>`, `GIT_CONFIG_VALUE_<n>`), after the entries already there (`cmd`'s own,
/// else this process's): the user's and CtrlGit's credential helper stay.
pub(crate) fn ignore_fsmonitor_in_environment(cmd: &mut Command) {
    crate::askpass::add_config_entry(cmd, "core.fsmonitor", "false");
}

/// A `core.hooksPath` where no hook can be found, and where nobody else can put one: every hook
/// found there runs with the user's rights. A fixed folder in the temporary directory (once
/// `/tmp/ctrlgit-no-hooks`) can be created first by another user of the machine, with hooks in
/// it. On Unix it is `/dev/null`, which is not a folder; elsewhere a folder of this process,
/// created new under a name that did not exist (the temporary directory is the user's own there).
/// It is removed when the app closes ([`remove_no_hooks_dir`]); those of processes that ended
/// without removing theirs (a crash, a test suite) are removed when a process makes its own
/// ([`remove_no_hooks_dirs_of_processes_gone`]): each process left one behind (review
/// 2026-11-18, phase 12).
pub fn no_hooks_dir() -> Option<&'static Path> {
    NO_HOOKS_DIR
        .get_or_init(|| {
            if cfg!(unix) {
                return Some(PathBuf::from("/dev/null"));
            }
            let temp = std::env::temp_dir();
            remove_no_hooks_dirs_of_processes_gone(&temp);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos());
            (0..16).find_map(|attempt| {
                let dir = temp.join(format!(
                    "{NO_HOOKS_PREFIX}{}-{nanos}-{attempt}",
                    std::process::id()
                ));
                // `create_dir`, not `create_dir_all`: a folder that already exists is not ours.
                std::fs::create_dir(&dir).ok().map(|()| dir)
            })
        })
        .as_deref()
}

static NO_HOOKS_DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

/// The start of the name of [`no_hooks_dir`], before the process id.
const NO_HOOKS_PREFIX: &str = "ctrlgit-no-hooks-";

/// Removes the folder of [`no_hooks_dir`], if this process made one: when the app closes. Only
/// when empty: what someone put in it stays there to be seen.
pub fn remove_no_hooks_dir() {
    if let Some(Some(dir)) = NO_HOOKS_DIR.get()
        && dir.is_dir()
    {
        let _ = std::fs::remove_dir(dir);
    }
}

/// Removes, in `temp`, the empty folders of [`no_hooks_dir`] whose process has ended. Never one
/// of a process alive, which may be about to give it to git (a folder with no hooks is the
/// defence against hooks someone else put there), nor one with something in it. One listing of
/// the folder, once per process, on the thread starting the git that needs it.
fn remove_no_hooks_dirs_of_processes_gone(temp: &Path) {
    let Ok(entries) = std::fs::read_dir(temp) else {
        return;
    };
    let me = std::process::id();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|name| name.strip_prefix(NO_HOOKS_PREFIX))
            .and_then(|rest| rest.split('-').next())
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        if pid != me && process_is_gone(pid) {
            // `remove_dir`: an empty folder only.
            let _ = std::fs::remove_dir(entry.path());
        }
    }
}

/// Whether no process `id` runs now. One that can't be looked at (another user's) runs.
#[cfg(windows)]
fn process_is_gone(id: u32) -> bool {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: plain integers in, a handle or null out.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
    if process.is_null() {
        // SAFETY: reads this thread's last error, set by the call above.
        return unsafe { GetLastError() } == ERROR_INVALID_PARAMETER;
    }
    let mut code = 0u32;
    // SAFETY: the handle was just opened with the right to query it.
    let read = unsafe { GetExitCodeProcess(process, &mut code) } != 0;
    // SAFETY: opened above, closed only here.
    unsafe { CloseHandle(process) };
    read && code != STILL_ACTIVE as u32
}

#[cfg(not(windows))]
fn process_is_gone(_id: u32) -> bool {
    false
}

fn is_read_only(cmd: &str) -> bool {
    matches!(
        cmd,
        "log"
            | "status"
            | "diff"
            | "diff-tree"
            | "rev-parse"
            | "rev-list"
            | "symbolic-ref"
            | "for-each-ref"
            | "merge-base"
            | "show"
            | "blame"
            | "config"
            | "ls-files"
            | "ls-tree"
            | "worktree"
            | "reflog"
            | "cat-file"
            | "grep"
            | "range-diff"
    )
}

#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
#[cfg(test)]
mod tests {
    use super::*;

    /// The last look at what a command names: an option no command of CtrlGit's gives is a name taken for
    /// one, wherever it stands before `--`. A text looked for, a path, a message are what they are.
    #[test]
    fn app_git_console__an_option_never_given_is_a_name_and_is_refused() {
        let refused = |args: &[&str]| refuse_options_never_given(args).is_err();
        for args in [
            &["log", "-1", "--output=x"][..],
            &["-c", "a.b=c", "diff", "--cached", "--output", "--"],
            &["rev-list", "--count", "--output=x..HEAD"],
            &["reflog", "show", "--output=x", "--"],
            &["fetch", "origin", "--upload-pack=x"],
            &["ls-remote", "--tags", "--upl=x"],
            &["ls-remote", "--tags", "--u=x"],
            &["push", "--receive-pack=x", "main"],
            &["push", "--exec=x"],
            &["stash", "show", "-p", "--output=x"],
        ] {
            assert!(refused(args), "{args:?}");
        }
        for args in [
            &["log", "-S", "--output=x", "--"][..],
            &["log", "--grep=--output=x", "HEAD", "--", "--output=x"],
            &["log", "--end-of-options", "--output=x"],
            &["commit", "-m", "--output=x"],
            &["stash", "push", "-m", "--output=x"],
            &["archive", "--format=zip", "--output=x", "HEAD"],
            &[
                "fetch",
                "--update-head-ok",
                "--recurse-submodules=no",
                "--unshallow",
            ],
            &["push", "--force-with-lease=refs/heads/x:", "origin"],
            &["rebase", "--exec", "make"],
            &["--version"],
        ] {
            assert!(!refused(args), "{args:?}");
        }
    }

    /// Commands that finish at the same time on several threads join the log in the order of
    /// their ids, so its last entry has the highest: what the tests take as a mark to count the
    /// commands run after it. Numbered before the log's lock, a command of another thread could
    /// join after one with a higher id, and `tests/status_choice.rs` counted, on CI, a command
    /// run before its mark (0.34 phase 4b).
    #[test]
    fn app_git_console__entries_are_kept_in_the_order_of_their_ids() {
        // A log of its own: 1 600 entries in the shared one would push out those of the tests
        // that run alongside and look for the command they logged.
        let log = RwLock::new(None);
        let ids = AtomicU64::new(1);
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let (log, ids) = (&log, &ids);
                scope.spawn(move || {
                    for n in 0..200 {
                        let entry = GitCommandLogEntry {
                            id: 0,
                            timestamp_str: String::new(),
                            repo_path: format!("/console-order-{thread}"),
                            command: format!("git status {n}"),
                            duration_ms: 1,
                            success: true,
                            exit_code: Some(0),
                            stdout: String::new(),
                            stderr: String::new(),
                        };
                        join_log(log, ids, entry);
                        let lock = log
                            .read()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        let in_log: Vec<u64> =
                            lock.iter().flatten().map(|entry| entry.id).collect();
                        assert!(in_log.is_sorted_by(|a, b| a < b), "{in_log:?}");
                    }
                });
            }
        });
    }

    #[test]
    fn the_command_is_found_after_the_options_git_takes_first() {
        assert_eq!(git_subcommand(&["rebase", "--continue"]), Some("rebase"));
        assert_eq!(
            git_subcommand(&["-c", "commit.cleanup=scissors", "rebase", "--continue"]),
            Some("rebase")
        );
        assert_eq!(
            git_subcommand(&["-C", "sub", "-c", "a=b", "--no-pager", "log"]),
            Some("log")
        );
        assert_eq!(git_subcommand(&["-c", "a=b"]), None);
    }

    /// Every git CtrlGit starts looks at the files, not at the monitor's list (review
    /// 2026-11-20, D1–D5): the `-c` comes first, before the command and the `-c`s it was given,
    /// which can still set the key again. `git config` alone is left as it is: it would read
    /// the `-c` back as the user's setting.
    #[test]
    fn every_git_ctrlgit_starts_ignores_the_fsmonitor() {
        let repo = scratch_with_a_git_file("fsmonitor");
        std::fs::create_dir_all(repo.0.join("sub")).unwrap();
        let args_of = |args: &[&str]| -> Vec<String> {
            git_command(Path::new("git"), &repo.0, args, &[], false)
                .expect("a repository")
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect()
        };
        for args in [
            &["status", "--porcelain=v1", "-z"][..],
            &["commit", "-m", "message"],
            &["commit", "-a", "-m", "message"],
            &["add", "--", "a.txt"],
            &["diff", "--name-only", "-z", "HEAD"],
            &["restore", "--worktree", "--", "a.txt"],
            &["worktree", "remove", "../wt"],
            &["submodule", "update", "--init"],
            &["submodule", "deinit", "--", "sub"],
            &["bisect", "start", "HEAD", "HEAD~2"],
            &["log", "-1"],
            &["-c", "commit.cleanup=scissors", "rebase", "--continue"],
            &["-c", "protocol.file.allow=always", "submodule", "add"],
            &["fsmonitor--daemon", "status"],
        ] {
            let got = args_of(args);
            assert_eq!(got[..2], ["-c", "core.fsmonitor=false"], "{args:?}");
            assert_eq!(got[got.len() - args.len()..], *args, "{args:?}");
        }
        for args in [
            &["config", "--get", "core.fsmonitor"][..],
            &["config", "-z", "--get-regexp", "^core\\."],
            &["-C", "sub", "config", "--list"],
        ] {
            assert_eq!(args_of(args), *args, "{args:?}");
        }
    }

    /// Every `git config` in a folder whose `.git` git skips stops at that folder
    /// (`GIT_CEILING_DIRECTORIES`), of the user's settings too, and none gets the `-c` it would
    /// list as a setting (screen tests of 2026-12-01, defect 1).
    #[test]
    fn every_git_config_is_limited_to_a_folder_whose_dot_git_git_skips() {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_config_limit_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        for args in [
            &["config", "-z", "--get-regexp", "^diff"][..],
            &["config", "--local", "--get", "core.bare"],
            &["config", "get", "user.name"],
            &["config", "--global", "--list"],
            &["-c", "a.b=c", "config", "--file", "x.cfg", "--list"],
        ] {
            let cmd = git_command(Path::new("git"), &dir, args, &[], false).expect("a repository");
            assert!(
                !cmd.get_args()
                    .any(|arg| arg == "safe.bareRepository=explicit"),
                "{args:?}"
            );
            assert!(
                cmd.get_envs()
                    .any(|(key, value)| key == "GIT_CEILING_DIRECTORIES" && value.is_some()),
                "{args:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_read_runs_without_optional_locks_unless_the_caller_asks_for_them() {
        let repo = scratch_with_a_git_file("locks");
        let locks_of = |envs: &[(&str, &str)]| -> Option<String> {
            git_command(
                Path::new("git"),
                &repo.0,
                &["status", "--porcelain"],
                envs,
                false,
            )
            .expect("a repository")
            .get_envs()
            .find(|(key, _)| *key == "GIT_OPTIONAL_LOCKS")
            .and_then(|(_, value)| value.map(|v| v.to_string_lossy().into_owned()))
        };
        assert_eq!(locks_of(&[]).as_deref(), Some("0"));
        // Refresh Git's View: a status that writes the index.
        assert_eq!(
            locks_of(&[("GIT_OPTIONAL_LOCKS", "1")]).as_deref(),
            Some("1")
        );
    }

    /// A read stopped ends what git started too: on Windows `git.exe` can be a launcher, and the
    /// git it runs went on through the history with the output open.
    #[test]
    fn a_stream_stopped_ends_what_git_started() {
        let repo = scratch_repo("stream_stopped");
        // The `sleep` has the output open after git and its shell have gone.
        let args = ["-c", "alias.hold=!sleep 40 & echo $!; wait", "hold"];
        let stop = AtomicBool::new(false);
        let mut said = String::new();
        let start = Instant::now();
        git_exec_stream(&repo.0, &args, &[], &stop, &mut |bytes| {
            said.push_str(&String::from_utf8_lossy(bytes));
            if said.contains('\n') {
                stop.store(true, Ordering::Relaxed);
            }
        })
        .expect("stopped, not failed");
        assert!(start.elapsed() < Duration::from_secs(20), "waited for it");
        #[cfg(unix)]
        {
            let pid: i32 = said.trim().parse().expect("the pid of sleep");
            let runs = || {
                // SAFETY: signal 0 only asks whether the process is there.
                unsafe { libc::kill(pid, 0) == 0 }
            };
            let until = Instant::now() + Duration::from_secs(5);
            while runs() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!runs(), "sleep goes on");
        }
    }

    /// A folder git takes for a repository's, by a `.git` file it is only asked to look at.
    fn scratch_with_a_git_file(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_exec_{name}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".git"), "gitdir: nowhere\n").unwrap();
        Scratch(dir)
    }

    #[cfg(unix)]
    fn shell(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", script]);
        cmd
    }

    /// A repository of its own in the temporary folder, removed when dropped.
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn scratch_repo(name: &str) -> Scratch {
        crate::held_shell::hold();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_exec_{name}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        git_exec(&dir, &["init", "-q"]).unwrap();
        Scratch(dir)
    }

    /// A command that fails saying nothing is named in the error, not the `-c` before it: the
    /// background fetch's failure read *git -c exited with status 1* (counter-review of the
    /// 0.34 phase 9b).
    #[test]
    fn app_git_console__a_silent_failure_names_the_command_after_its_options() {
        let repo = scratch_repo("silent");
        let args = [
            "-c",
            "core.abbrev=12",
            "rev-parse",
            "--verify",
            "-q",
            "no-such-ref",
        ];
        let error = git_exec(&repo.0, &args).unwrap_err().to_string();
        assert!(
            error.contains("git rev-parse exited with status 1"),
            "{error}"
        );
        let cancel = AtomicBool::new(false);
        let error = git_exec_stream(&repo.0, &args, &[], &cancel, &mut |_| {})
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("git rev-parse exited with status 1"),
            "{error}"
        );
    }

    #[test]
    fn a_command_answering_while_it_reads_gets_all_its_input_and_gives_all_its_output() {
        let repo = scratch_repo("batch");
        let blob = git_exec_stdin(&repo.0, &["hash-object", "-w", "--stdin"], &"x".repeat(300))
            .unwrap()
            .trim()
            .to_string();
        // Each id brings back 350 bytes while git still reads: far more than a pipe holds.
        let input = format!("{blob}\n").repeat(5_000);
        let (tx, rx) = std::sync::mpsc::channel();
        let root = repo.0.clone();
        std::thread::spawn(move || {
            let _ = tx.send(git_exec_stdin_bytes(
                &root,
                &["cat-file", "--batch"],
                &input,
            ));
        });
        let output = rx
            .recv_timeout(Duration::from_secs(60))
            .expect("git and CtrlGit don't wait for each other")
            .unwrap();
        assert_eq!(
            output.len(),
            5_000 * (blob.len() + " blob 300\n".len() + 300 + 1)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_cancellable_command_stops_with_what_it_started_and_the_next_ones_never_start() {
        let repo = scratch_repo("cancel");
        let marker = repo.0.join("marker");
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let set = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            set.store(true, Ordering::Relaxed);
        });
        let script = format!("!(sleep 2; touch '{}') & sleep 30", marker.display());
        let started = Instant::now();
        let (first, second) = cancellable(cancel, || {
            let alias = format!("alias.wait={script}");
            let first = git_exec(&repo.0, &["-c", &alias, "wait"]);
            let second = git_exec(&repo.0, &["status"]);
            (first, second)
        });
        assert!(started.elapsed() < Duration::from_secs(10));
        for result in [first, second] {
            assert!(
                matches!(&result, Err(AppError::GitError(e)) if is_cancelled(e)),
                "{result:?}"
            );
        }
        std::thread::sleep(Duration::from_millis(2300));
        assert!(!marker.exists(), "what git started was stopped too");
        assert!(git_exec(&repo.0, &["status"]).is_ok(), "outside, git runs");
    }

    /// A process whose parent has already ended still holds git's output: the stop reaches it
    /// too, or CtrlGit would wait for it. On Windows `taskkill /T` walks parent ids and finds
    /// nothing to walk from (seen under load: `sh` killed while it started `sleep`).
    #[test]
    fn a_cancelled_command_stops_what_outlived_its_parent() {
        let repo = scratch_repo("cancel_orphan");
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let set = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            set.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let result = cancellable(cancel, || {
            git_exec(
                &repo.0,
                &["-c", "alias.orphan=!(sleep 30 &); sleep 30", "orphan"],
            )
        });
        assert!(
            matches!(&result, Err(AppError::GitError(e)) if is_cancelled(e)),
            "{result:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "waited for the orphan: {:?}",
            started.elapsed()
        );
    }

    /// Runs the script `grandchild` in the background of a git alias, in a repository of its own,
    /// cancels that git once the script has made the file `ready`, and gives back the repository
    /// and how long the cancel took.
    #[cfg(unix)]
    fn cancel_once_ready(name: &str, grandchild: &str) -> (Scratch, Duration) {
        let repo = scratch_repo(name);
        std::fs::write(repo.0.join("grandchild.sh"), grandchild).unwrap();
        let ready = repo.0.join("ready");
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let set = cancel.clone();
        let waiting = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(30);
            while !ready.exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            set.store(true, Ordering::Relaxed);
            Instant::now()
        });
        let alias = "alias.wait=!sh grandchild.sh & sleep 30";
        let result = cancellable(cancel, || git_exec(&repo.0, &["-c", alias, "wait"]));
        let took = waiting.join().unwrap().elapsed();
        assert!(repo.0.join("ready").exists(), "the script never started");
        assert!(
            matches!(&result, Err(AppError::GitError(e)) if is_cancelled(e)),
            "{result:?}"
        );
        eprintln!("{name}: the cancel took {took:?}");
        (repo, took)
    }

    /// `git submodule update` runs a `git checkout` that holds the submodule's `index.lock`: the
    /// stop waited only for the first of the two, and `SIGKILL` came before the second had
    /// removed its lock (roadmap of the 0.35, 2b).
    #[cfg(unix)]
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn sync_cancel__what_git_started_gets_the_time_to_remove_its_lock() {
        let (repo, _) = cancel_once_ready(
            "cancel_slow_grandchild",
            "trap 'sleep 0.4; rm index.lock; exit' TERM\n\
             touch index.lock ready\n\
             while :; do sleep 0.02; done\n",
        );
        assert!(
            !repo.0.join("index.lock").exists(),
            "stopped by force before it could remove its lock"
        );
    }

    /// What ignores `SIGTERM` (a hook, a credential helper) is stopped by force once the two
    /// seconds are over, and the cancel ends then.
    #[cfg(unix)]
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn sync_cancel__what_ignores_sigterm_is_stopped_by_force_after_two_seconds() {
        let (repo, took) = cancel_once_ready(
            "cancel_deaf_grandchild",
            "trap '' TERM\n\
             echo $$ >pid\n\
             touch ready\n\
             while :; do sleep 0.02; done\n",
        );
        assert!(
            took >= Duration::from_millis(1900) && took < Duration::from_secs(10),
            "{took:?}"
        );
        let pid: i32 = std::fs::read_to_string(repo.0.join("pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        // SAFETY: `kill` with signal 0 only asks whether the process is there.
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(Instant::now() < deadline, "{pid} still runs");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The end of what git started is seen as it comes, also of a process whose parent has gone,
    /// which another one collects: a cancel does not take the whole two seconds each time.
    ///
    /// The scripts that end on `SIGTERM` start nothing more once `ready` is there: on macOS a
    /// process being started as the signal goes out may miss it, and is then stopped by force.
    #[cfg(unix)]
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn sync_cancel__the_wait_ends_with_the_last_process_not_with_the_two_seconds() {
        for (script, by_force) in [
            ("sleep 30 & touch ready; wait", false),
            (
                "sleep 30 & sleep 30 & (sh -c 'touch ready; exec sleep 30' &); wait",
                false,
            ),
            (
                "sh -c 'trap \"\" TERM; touch ready; sleep 30' & sleep 30",
                true,
            ),
        ] {
            use std::os::unix::process::CommandExt;
            let folder = scratch_repo("stop_group");
            let mut child = shell(script)
                .current_dir(&folder.0)
                .process_group(0)
                .spawn()
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(30);
            while !folder.0.join("ready").exists() {
                assert!(Instant::now() < deadline, "{script}: never started");
                std::thread::sleep(Duration::from_millis(5));
            }
            let started = Instant::now();
            let tree = ProcessTree::of(&child, StopScope::Everything);
            let forced = stop_process_tree(&mut child, &tree);
            let took = started.elapsed();
            assert_eq!(forced, by_force, "{script}: {took:?}");
            assert!(by_force || took < STOP_GRACE, "{script}: {took:?}");
            eprintln!("{script}: stopped in {took:?}");
        }
    }

    #[test]
    fn the_daemons_git_leaves_running_are_recognised_by_their_command_line() {
        for line in [
            r#""C:\Program Files\Git\mingw64\bin\git.exe" fsmonitor--daemon run --detach --ipc-threads=8"#,
            "git fsmonitor--daemon start",
            r"C:\Git\mingw64\libexec\git-core\git-credential-cache--daemon.exe C:\Users\u\.cache\git\credential\socket",
            "git credential-cache--daemon /tmp/socket",
        ] {
            assert!(runs_a_git_daemon(line), "{line}");
        }
        for line in [
            r#""C:\Program Files\Git\mingw64\bin\git.exe" status --porcelain"#,
            "git fetch origin",
            "sh -c sleep 30",
            "git credential-cache store",
            "",
        ] {
            assert!(!runs_a_git_daemon(line), "{line}");
        }
    }

    /// A cancelled sign-in stops git and Git Credential Manager, never the browser GCM opened.
    #[test]
    fn a_sign_in_stops_git_and_its_helpers_but_not_the_browser() {
        for line in [
            r#""C:\Program Files\Git\mingw64\bin\git.exe" credential fill"#,
            r#""C:\Program Files\Git\mingw64\bin\git-credential-manager.exe" get"#,
            r#""C:\Program Files\Git\usr\bin\sh.exe" -c 'helper.sh' get"#,
            r"C:\Git\mingw64\libexec\git-core\git-remote-https.exe origin",
            "/usr/bin/git credential fill",
            "sleep 1",
        ] {
            assert!(is_git_program(line), "{line}");
        }
        for line in [
            r#""C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" --single-argument https://github.com/login"#,
            "/usr/lib/firefox/firefox https://github.com/login",
            r"C:\Windows\System32\cmd.exe /c start https://github.com",
            "",
        ] {
            assert!(!is_git_program(line), "{line}");
        }
    }

    /// Git leaves its fsmonitor daemon running on purpose (`core.fsmonitor=true`), for the
    /// commands after: a Cancel stops the command and what it started for itself, not the
    /// daemon. On Unix the daemon leaves the process group with `setsid`, since git 2.55; on
    /// Windows it is in the job of the command that started it. The `git status` in the alias
    /// turns the monitor back on: CtrlGit's own git never starts the daemon (`ignore_fsmonitor`),
    /// git in a terminal or a tool CtrlGit starts may.
    #[test]
    fn a_cancelled_command_leaves_the_fsmonitor_daemon_running() {
        if !cfg!(any(windows, target_os = "macos")) {
            return; // Git has no built-in fsmonitor daemon on Linux.
        }
        let repo = scratch_repo("cancel_fsmonitor");
        if cfg!(unix) {
            let version = git_exec(&repo.0, &["--version"]).unwrap();
            if crate::ops::parse_git_version(&version).is_none_or(|v| v < (2, 55, 0)) {
                // Before 2.55 the daemon stays in the group of the command that started it
                // (git's 9266aaff "detach in daemon"), and a Cancel stops it with the rest.
                eprintln!(
                    "skipped: {} has no `setsid` in its fsmonitor daemon",
                    version.trim()
                );
                return;
            }
        }
        git_exec(&repo.0, &["config", "core.fsmonitor", "true"]).unwrap();
        /// Stops the daemon before the repository is removed: it holds the folder open.
        struct StopDaemon(PathBuf);
        impl Drop for StopDaemon {
            fn drop(&mut self) {
                let _ = git_exec(&self.0, &["fsmonitor--daemon", "stop"]);
            }
        }
        let _daemon = StopDaemon(repo.0.clone());
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let set = cancel.clone();
        let root = repo.0.clone();
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(30);
            while Instant::now() < deadline
                && git_exec(&root, &["fsmonitor--daemon", "status"]).is_err()
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            set.store(true, Ordering::Relaxed);
        });
        let result = cancellable(cancel, || {
            git_exec(
                &repo.0,
                &[
                    "-c",
                    "alias.slow=!git -c core.fsmonitor=true status >/dev/null; sleep 30",
                    "slow",
                ],
            )
        });
        assert!(
            matches!(&result, Err(AppError::GitError(e)) if is_cancelled(e)),
            "{result:?}"
        );
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            git_exec(&repo.0, &["fsmonitor--daemon", "status"]).is_ok(),
            "the daemon git started for the commands after is still running"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_stoppable_run_gets_its_input_on_stdin_and_gives_back_all_its_output() {
        let input = "x".repeat(300_000);
        let cancel = AtomicBool::new(false);
        // More than a pipe holds in both directions, which would stop a naive reader.
        let output = run_stoppable(
            shell("cat; echo done >&2"),
            input.as_bytes(),
            Duration::from_secs(20),
            &cancel,
        )
        .expect("a run");
        assert!(output.status.success());
        assert_eq!(output.stdout.len(), input.len());
        assert_eq!(output.stderr, b"done\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_stoppable_run_ends_at_its_timeout_with_what_it_started() {
        let cancel = AtomicBool::new(false);
        let marker = std::env::temp_dir().join(format!(
            "ctrlgit_stop_{}_{:?}",
            std::process::id(),
            Instant::now()
        ));
        let script = format!("(sleep 2; touch '{}') & sleep 30", marker.display());
        let started = Instant::now();
        let stop = run_stoppable(shell(&script), b"", Duration::from_millis(150), &cancel)
            .expect_err("it hangs");
        assert!(matches!(stop, RunStop::TimedOut), "{stop:?}");
        assert!(started.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(2300));
        assert!(!marker.exists(), "what it had started was stopped too");
    }

    #[cfg(unix)]
    #[test]
    fn a_stoppable_run_ends_when_cancelled() {
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let set = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            set.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let stop = run_stoppable(shell("sleep 30"), b"", Duration::from_secs(60), &cancel)
            .expect_err("cancelled");
        assert!(matches!(stop, RunStop::Cancelled), "{stop:?}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_no_answer_is_not_logged_as_a_failure() {
        assert!(is_negative_answer(
            &["config", "--local", "--get", "core.autocrlf"],
            Some(1),
            ""
        ));
        assert!(is_negative_answer(
            &["merge-base", "--is-ancestor", "a", "b"],
            Some(1),
            ""
        ));
        assert!(!is_negative_answer(
            &["config", "--get", "x"],
            Some(1),
            "error: bad config"
        ));
        assert!(!is_negative_answer(&["merge", "topic"], Some(1), ""));
        assert!(!is_negative_answer(
            &["config", "--get", "x"],
            Some(128),
            ""
        ));
        // A dry run of `git rm` that git refuses is its answer, with why on stderr: *Deinitialize*
        // asks it whether `deinit` needs `--force` (Windows verification of 2026-12-02, where it
        // showed as a failed command).
        let refused = "error: the following file has local modifications:\n    lib\n(use --cached to keep the file, or -f to force removal)";
        assert!(is_negative_answer(
            &["rm", "-q", "-n", "--", ":(literal)lib"],
            Some(1),
            refused
        ));
        assert!(!is_negative_answer(
            &["rm", "-q", "--", ":(literal)lib"],
            Some(1),
            refused
        ));
        assert!(!is_negative_answer(
            &["rm", "-q", "-n", "--", "nowhere"],
            Some(128),
            "fatal: pathspec 'nowhere' did not match any files"
        ));
    }

    #[test]
    fn only_warnings_of_commands_that_worked_need_attention() {
        let entry = |success: bool, stderr: &str| GitCommandLogEntry {
            id: 0,
            timestamp_str: String::new(),
            repo_path: String::new(),
            command: "git push".into(),
            duration_ms: 0,
            success,
            exit_code: Some(if success { 0 } else { 1 }),
            stdout: String::new(),
            stderr: stderr.into(),
        };
        let pushed = entry(
            true,
            "To /srv/origin.git\n * [new branch]      main -> main\n",
        );
        assert!(!pushed.has_warning() && !pushed.needs_attention());
        let warned = entry(
            true,
            "warning: in the working copy of 'a.txt', LF will be replaced by CRLF\n",
        );
        assert!(warned.has_warning() && warned.needs_attention());
        let failed = entry(false, "error: failed to push some refs");
        assert!(!failed.has_warning() && failed.needs_attention());
    }

    #[test]
    fn a_stop_on_conflicts_is_not_an_error() {
        let entry =
            |command: &str, exit_code: i32, stdout: &str, stderr: &str| GitCommandLogEntry {
                id: 0,
                timestamp_str: String::new(),
                repo_path: String::new(),
                command: command.into(),
                duration_ms: 0,
                success: false,
                exit_code: Some(exit_code),
                stdout: stdout.into(),
                stderr: stderr.into(),
            };
        let conflict = "Auto-merging notes.txt\nCONFLICT (content): Merge conflict in notes.txt\n";
        let merge = entry(
            "git merge feature/login",
            1,
            conflict,
            "Recorded preimage for 'notes.txt'\n",
        );
        assert!(merge.stopped_on_conflicts() && !merge.needs_attention());
        // Options before the subcommand, and the conflict on stderr as rebase prints it.
        let rebase = entry(
            "git -c core.editor=true rebase main",
            1,
            "",
            &format!("error: could not apply 1234567... msg\n{conflict}"),
        );
        assert!(rebase.stopped_on_conflicts());
        assert!(entry("git stash pop", 1, conflict, "").stopped_on_conflicts());

        // Anything else stays a failure.
        let refused = entry(
            "git merge topic",
            1,
            "",
            "error: Your local changes would be overwritten by merge\n",
        );
        assert!(!refused.stopped_on_conflicts() && refused.needs_attention());
        assert!(!entry("git merge topic", 128, conflict, "").stopped_on_conflicts());
        assert!(!entry("git diff", 1, conflict, "").stopped_on_conflicts());
    }

    #[test]
    fn nul_separated_output_is_logged_one_record_per_line() {
        let marker = "nul-separated-output-test";
        log_git_command(
            Path::new("/tmp"),
            &["diff", "--name-status", "-z", marker],
            1,
            true,
            Some(0),
            "M\0notes.txt\0A\0src/login.rs\0",
            "",
        );
        let logs = get_git_command_log();
        let entry = logs
            .iter()
            .rev()
            .find(|entry| entry.command.contains(marker))
            .expect("logged");
        assert_eq!(entry.stdout, "M\nnotes.txt\nA\nsrc/login.rs\n");
    }

    #[test]
    fn a_password_in_a_url_is_not_shown_in_the_console() {
        for (arg, shown) in [
            (
                "https://me:ghp_secret@github.com/acme/app.git",
                "https://me:***@github.com/acme/app.git",
            ),
            (
                "http://me:p@ss:word@tfs.corp:8080/tfs?x=a@b",
                "http://me:***@tfs.corp:8080/tfs?x=a@b",
            ),
            (
                "https://me@github.com/acme/app",
                "https://me@github.com/acme/app",
            ),
            (
                "ssh://git@host:2222/acme/app",
                "ssh://git@host:2222/acme/app",
            ),
            ("https://host/a:b@c", "https://host/a:b@c"),
            ("git@github.com:acme/app.git", "git@github.com:acme/app.git"),
            ("--progress", "--progress"),
        ] {
            assert_eq!(without_url_password(arg), shown, "{arg}");
        }
        let marker = "url-password-test";
        log_git_command(
            Path::new("/tmp"),
            &["clone", "--", "https://me:tok3n@h.example/r", marker],
            1,
            true,
            Some(0),
            "",
            "",
        );
        let logs = get_git_command_log();
        let entry = logs
            .iter()
            .rev()
            .find(|entry| entry.command.contains(marker))
            .expect("logged");
        assert!(!entry.command.contains("tok3n"), "{}", entry.command);
    }

    /// Review 2026-11-18: `https://ghp_…@github.com/…`, a token given as the user of a URL, was
    /// shown whole in the console.
    #[test]
    fn a_token_given_as_the_user_of_a_url_is_not_shown_in_the_console() {
        let long = "a1B2c3D4e5F6a1B2c3D4e5F6a1B2c3D4e5F6a1B2"; // 40 characters, an old GitHub token
        for (arg, shown) in [
            (
                "https://ghp_16C7e42F292c6912E7710c838347Ae178B4a@github.com/acme/app.git",
                "https://***@github.com/acme/app.git",
            ),
            (
                "https://github_pat_11ABCDEFG0123456789_abcdef@github.com/acme/app",
                "https://***@github.com/acme/app",
            ),
            (
                "https://glpat-xxxxxxxxxxxxxxxxxxxx@gitlab.example/acme/app.git",
                "https://***@gitlab.example/acme/app.git",
            ),
            (
                "https://gho_abc@github.com/a/b",
                "https://***@github.com/a/b",
            ),
            (
                "https://ghu_abc@github.com/a/b",
                "https://***@github.com/a/b",
            ),
            (
                "https://ghs_abc@github.com/a/b",
                "https://***@github.com/a/b",
            ),
            (
                "https://ghr_abc@github.com/a/b",
                "https://***@github.com/a/b",
            ),
            (
                &format!("https://{long}@github.com/acme/app"),
                "https://***@github.com/acme/app",
            ),
            // A token with a password after it: both hidden.
            (
                "https://ghp_abcdef:x-oauth-basic@github.com/a/b",
                "https://***:***@github.com/a/b",
            ),
            // Names that tell who git spoke as stay.
            (
                "https://matteo@github.com/acme/app",
                "https://matteo@github.com/acme/app",
            ),
            (
                "https://x-access-token@github.com/acme/app",
                "https://x-access-token@github.com/acme/app",
            ),
            (
                "https://first.last%40company.example@dev.azure.com/org/p/_git/r",
                "https://first.last%40company.example@dev.azure.com/org/p/_git/r",
            ),
            (
                "ssh://git@host:2222/acme/app",
                "ssh://git@host:2222/acme/app",
            ),
            ("git@github.com:acme/app.git", "git@github.com:acme/app.git"),
            // 31 characters: a name, not taken for a token.
            (
                "https://abcdefghijabcdefghijabcdefghij0@h/r",
                "https://abcdefghijabcdefghijabcdefghij0@h/r",
            ),
        ] {
            assert_eq!(without_url_password(arg), shown, "{arg}");
        }
        let marker = "url-token-user-test";
        log_git_command(
            Path::new("/tmp"),
            &["fetch", "https://ghp_t0kenvalue@h.example/r", marker],
            1,
            true,
            Some(0),
            "",
            "",
        );
        let logs = get_git_command_log();
        let entry = logs
            .iter()
            .rev()
            .find(|entry| entry.command.contains(marker))
            .expect("logged");
        assert!(!entry.command.contains("t0kenvalue"), "{}", entry.command);
    }

    /// Code review 2026-11-21, 4: the console showed the token of a URL in what git printed:
    /// `git remote -v` (read by git when the in-process read is off or fails), `git config`,
    /// a fetch's error. Hidden there as in the command line.
    #[test]
    fn a_token_in_a_url_git_printed_is_not_shown_in_the_console() {
        let token = "ghp_0123456789abcdefghijABCDEFGHIJ012345";
        let stdout = format!(
            "origin\thttps://{token}@github.com/acme/app.git (fetch)\n\
             corp\thttps://me:hunter2@tfs.corp:8080/tfs/r (push)\n\
             mine\thttps://matteo@github.com/acme/app (fetch)\n"
        );
        let stderr =
            format!("fatal: unable to access 'https://{token}@github.com/acme/app.git/': 403\n");
        let marker = "url-token-output-test";
        log_git_command(
            Path::new("/tmp"),
            &["remote", "-v", marker],
            1,
            false,
            Some(128),
            &stdout,
            &stderr,
        );
        let logs = get_git_command_log();
        let entry = logs
            .iter()
            .rev()
            .find(|entry| entry.command.contains(marker))
            .expect("logged");
        assert_eq!(
            entry.stdout,
            "origin\thttps://***@github.com/acme/app.git (fetch)\n\
             corp\thttps://me:***@tfs.corp:8080/tfs/r (push)\n\
             mine\thttps://matteo@github.com/acme/app (fetch)\n"
        );
        assert_eq!(
            entry.stderr,
            "fatal: unable to access 'https://***@github.com/acme/app.git/': 403\n"
        );
        // A URL the console's cut at 8 000 bytes splits: still hidden.
        let long = format!("{} https://{token}@github.com/r\n", "x".repeat(7_990));
        let kept = for_console(&long, 8_000);
        assert!(!kept.contains("ghp_0123"), "{}", &kept[7_980..]);
        assert!(kept.ends_with("bytes]"), "{}", &kept[7_980..]);
        // Nothing to hide: the text itself, not a copy.
        assert!(matches!(
            without_url_secrets("a://b c://d@e"),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    #[test]
    fn test_safe_truncate_str_multibyte_boundary() {
        let mut s = "a".repeat(99_999);
        s.push('€'); // bytes 99999..100002
        s.push_str("extra content after 100k");

        let truncated = safe_truncate_str(&s, 100_000);
        assert_eq!(truncated.len(), 99_999);
        assert!(s.is_char_boundary(truncated.len()));

        log_git_command(Path::new("/tmp"), &["log"], 10, true, Some(0), &s, "");
        let logs = get_git_command_log();
        assert!(!logs.is_empty());
    }

    #[test]
    fn git_messages_are_english_and_the_rest_of_the_locale_stays() {
        let envs = |lc_all: Option<&str>, names: &[&str]| {
            let mut cmd = Command::new("git");
            english_messages_from(
                &mut cmd,
                lc_all.map(Into::into),
                names.iter().map(Into::into),
            );
            let mut envs: Vec<(String, Option<String>)> = cmd
                .get_envs()
                .map(|(name, value)| {
                    (
                        name.to_string_lossy().into_owned(),
                        value.map(|value| value.to_string_lossy().into_owned()),
                    )
                })
                .collect();
            envs.sort();
            envs
        };
        let set = |name: &str, value: &str| (name.to_string(), Some(value.to_string()));
        let removed = |name: &str| (name.to_string(), None);

        // LANG=it_IT.UTF-8 alone: only the messages change.
        assert_eq!(
            envs(None, &["LANG"]),
            vec![removed("LANGUAGE"), set("LC_MESSAGES", "C")]
        );
        // LC_ALL=it_IT.UTF-8 overrode every category: it becomes LANG, which LC_MESSAGES overrides.
        assert_eq!(
            envs(Some("it_IT.UTF-8"), &["LANG", "LC_ALL", "LC_CTYPE"]),
            vec![
                set("LANG", "it_IT.UTF-8"),
                removed("LANGUAGE"),
                removed("LC_ALL"),
                removed("LC_CTYPE"),
                set("LC_MESSAGES", "C"),
            ]
        );
    }
}
