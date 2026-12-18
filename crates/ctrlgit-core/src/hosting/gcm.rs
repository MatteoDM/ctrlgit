//! *Sign in with browser*: the token of a cloud account asked to Git Credential Manager (GCM),
//! which has OAuth apps the services already accept, opens the sign-in in the browser and keeps
//! what it gets in the system's credential store.
//!
//! CtrlGit runs `git credential fill` with GCM as its only `credential.helper`, keeps the token
//! in memory for the session — never in its keychain entries nor in `config.json` — and tells
//! GCM how the token did: `git credential approve` after the first request the service accepted,
//! `git credential reject` after a 401, then asks once more — but only for a token of the API:
//! a password saved in GCM, which git still uses, is left there. Covered: GitHub.com, Bitbucket.org
//! and Azure DevOps. Not GitLab.com: GCM's GitLab tokens have only `read_repository` and
//! `write_repository`, and its API needs `read_api`.

use super::{HostingApi, HostingError, HostingKind, HostingUser, whoami};
use crate::config::{AccountAuth, ForgeAccountConfig};
use crate::git::exec::{RunStop, StopScope, english_messages, find_git, hide_console_window};
use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError, RwLock, TryLockError};
use std::time::{Duration, Instant};

/// How long a sign-in in the browser may take: the user may have to find a password, or a
/// second factor on the phone.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// How long a question GCM answers without a window may take (approve, reject, a token it has).
const QUIET_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a token GCM could not give without a window is not asked again by the reads that
/// run on their own (the pull requests of the repository): each ask starts git and GCM.
const QUIET_MISS_PAUSE: Duration = Duration::from_secs(5 * 60);

/// Whether GCM gives `kind` a token its REST API takes.
pub fn supports(kind: HostingKind) -> bool {
    matches!(
        kind,
        HostingKind::GitHub | HostingKind::Bitbucket | HostingKind::AzureDevOps
    )
}

/// Why *Sign in with browser* is not offered for `kind`, when it is not.
pub fn unsupported_reason(kind: HostingKind) -> Option<&'static str> {
    match kind {
        _ if supports(kind) => None,
        HostingKind::GitLab => Some(
            "Git Credential Manager's GitLab tokens can clone and push but cannot read GitLab's API (they lack read_api): use a Personal Access Token.",
        ),
        _ => Some("Self-hosted servers sign in with a token."),
    }
}

/// How CtrlGit reaches Git Credential Manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helper {
    /// The only `credential.helper` of the `git credential` commands CtrlGit runs: `manager`,
    /// Git for Windows' and GCM's own name for it.
    pub helper: String,
    /// The git arguments that print GCM's version, to tell whether it is installed.
    pub version_args: Vec<String>,
    /// Tests only: the cloud services' REST API at this address instead.
    pub api_base: Option<String>,
}

impl Default for Helper {
    fn default() -> Self {
        Self {
            helper: "manager".to_string(),
            version_args: vec!["credential-manager".to_string(), "--version".to_string()],
            api_base: None,
        }
    }
}

/// Why GCM gave no token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GcmError {
    /// GCM is not installed.
    Missing,
    Cancelled,
    TimedOut,
    Failed(String),
}

impl std::fmt::Display for GcmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GcmError::Missing => f.write_str(MISSING),
            GcmError::Cancelled => f.write_str("Sign-in cancelled"),
            GcmError::TimedOut => {
                f.write_str("The sign-in took too long and was stopped. Try again, or use a token.")
            }
            GcmError::Failed(message) => f.write_str(message),
        }
    }
}

const MISSING: &str = "Git Credential Manager is not installed. It comes with Git for Windows; on macOS and Linux see https://aka.ms/gcm. A Personal Access Token works without it.";

impl From<GcmError> for HostingError {
    fn from(error: GcmError) -> Self {
        HostingError::new(error.to_string())
    }
}

/// What `git credential` is asked about: the server, and for Azure DevOps the organization,
/// which GCM needs to find its Microsoft Entra tenant.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Query {
    host: String,
    path: String,
}

impl Query {
    fn of(kind: HostingKind, account: &ForgeAccountConfig) -> Result<Self, GcmError> {
        if !supports(kind) {
            return Err(GcmError::Failed(
                unsupported_reason(kind).unwrap_or_default().to_string(),
            ));
        }
        let path = if kind == HostingKind::AzureDevOps {
            let organization = HostingApi::for_account(kind, account, "").collection;
            if organization.is_empty() {
                return Err(GcmError::Failed(
                    "Azure DevOps: enter the organization first: Git Credential Manager signs in through it."
                        .to_string(),
                ));
            }
            organization
        } else {
            String::new()
        };
        Ok(Self {
            host: kind.default_host().to_string(),
            path,
        })
    }

    fn key(&self) -> String {
        format!("{}/{}", self.host, self.path).to_lowercase()
    }

    /// The lines `git credential` reads, with `credential` when it is told about one.
    fn input(&self, credential: Option<&Token>) -> String {
        let mut input = format!("protocol=https\nhost={}\n", self.host);
        if !self.path.is_empty() {
            input.push_str(&format!("path={}\n", self.path));
        }
        if let Some(credential) = credential {
            input.push_str(&format!(
                "username={}\npassword={}\n",
                credential.username, credential.password
            ));
        }
        input.push('\n');
        input
    }
}

/// A credential GCM gave. Never printed: its `Debug` leaves the password out.
#[derive(Clone, PartialEq, Eq)]
struct Token {
    username: String,
    password: String,
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Token({}, …)", self.username)
    }
}

struct Entry {
    token: Token,
    /// GCM was told the service accepted it: once is enough.
    approved: bool,
}

/// Git Credential Manager as CtrlGit uses it, with the tokens of this session.
pub struct CredentialManager {
    helper: RwLock<Helper>,
    /// By [`Query::key`]: the tokens GCM gave in this session.
    session: Mutex<HashMap<String, Entry>>,
    /// By [`Query::key`]: when GCM last had no token to give without a window.
    quiet_misses: Mutex<HashMap<String, Instant>>,
    /// GCM's version, or why it is not there; asked once.
    installed: Mutex<Option<Result<String, GcmError>>>,
    /// Held while GCM is asked for a token ([`Self::asking`]).
    asking: Mutex<()>,
}

static SHARED: LazyLock<CredentialManager> =
    LazyLock::new(|| CredentialManager::new(Helper::default()));

/// The Git Credential Manager of this CtrlGit process.
pub fn shared() -> &'static CredentialManager {
    &SHARED
}

impl CredentialManager {
    pub(crate) fn new(helper: Helper) -> Self {
        Self {
            helper: RwLock::new(helper),
            session: Mutex::new(HashMap::new()),
            quiet_misses: Mutex::new(HashMap::new()),
            installed: Mutex::new(None),
            asking: Mutex::new(()),
        }
    }

    /// Tests only: reach `helper` instead of GCM, from now on.
    #[doc(hidden)]
    pub fn use_helper(&self, helper: Helper) {
        *self.helper.write().unwrap_or_else(PoisonError::into_inner) = helper;
        *self
            .installed
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.quiet_misses
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    fn helper(&self) -> Helper {
        self.helper
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// GCM's version (`2.6.1`), or why it is not there. Asked to git once, then remembered;
    /// `again` asks again (the user may have installed it meanwhile). Starts a process: never
    /// on the UI thread.
    pub fn installed(&self, again: bool) -> Result<String, GcmError> {
        if !again
            && let Some(known) = self
                .installed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        {
            return known;
        }
        let helper = self.helper();
        let args: Vec<&str> = helper.version_args.iter().map(String::as_str).collect();
        let answer = match run_git_as(
            &args,
            "",
            false,
            QUIET_TIMEOUT,
            &AtomicBool::new(false),
            Logged::Question,
        ) {
            Ok(output) if output.status.success() => {
                let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
                Ok(version.split('+').next().unwrap_or(&version).to_string())
            }
            Ok(_) => Err(GcmError::Missing),
            Err(error) => Err(error),
        };
        *self
            .installed
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(answer.clone());
        answer
    }

    /// The token GCM gives for `query`; with `interactive`, after the sign-in in the browser it
    /// may open. Cancelling stops git and GCM, not the browser.
    fn fill(
        &self,
        query: &Query,
        interactive: bool,
        cancel: &AtomicBool,
    ) -> Result<Token, GcmError> {
        let helper = self.helper();
        let timeout = if interactive {
            SIGN_IN_TIMEOUT
        } else {
            QUIET_TIMEOUT
        };
        let output = run_git(
            &credential_args(&helper.helper, "fill"),
            &query.input(None),
            interactive,
            timeout,
            cancel,
        )?;
        let text = String::from_utf8_lossy(&output.stdout);
        let field = |name: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(name))
                .map(|value| value.trim().to_string())
                .unwrap_or_default()
        };
        let token = Token {
            username: field("username="),
            password: field("password="),
        };
        if output.status.success() && !token.password.is_empty() {
            return Ok(token);
        }
        // Nothing to give: GCM missing, or the sign-in closed or refused.
        if self.installed(true) == Err(GcmError::Missing) {
            return Err(GcmError::Missing);
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let said = stderr
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.contains("terminal prompts disabled"))
            .map(|line| {
                line.trim_start_matches("fatal: ")
                    .trim_start_matches("error: ")
            })
            .collect::<Vec<_>>()
            .join(" ");
        Err(GcmError::Failed(format!(
            "Git Credential Manager gave no token for {}{}.{}",
            query.host,
            if query.path.is_empty() {
                String::new()
            } else {
                format!("/{}", query.path)
            },
            if said.is_empty() {
                " The sign-in was closed or refused.".to_string()
            } else {
                format!(" It said: {said}")
            }
        )))
    }

    /// `git credential approve` or `reject` of `token`: GCM keeps it, or forgets it. What it
    /// answers changes nothing here, so it is only logged.
    fn tell(&self, action: &str, query: &Query, token: &Token) {
        let helper = self.helper();
        let _ = run_git(
            &credential_args(&helper.helper, action),
            &query.input(Some(token)),
            false,
            QUIET_TIMEOUT,
            &AtomicBool::new(false),
        );
    }

    /// The API of `account` on `kind` with `token`, where the helper says for tests.
    fn api(&self, kind: HostingKind, account: &ForgeAccountConfig, token: &str) -> HostingApi {
        let api = HostingApi::for_account(kind, account, token);
        match self.helper().api_base {
            Some(base) => api.at(&base, &base),
            None => api,
        }
    }

    /// Runs `request` with the API of `account` on `kind`. A token typed in Settings is used as
    /// it is; with [`AccountAuth::CredentialManager`] the token comes from this session or from
    /// GCM (`interactive`: with the sign-in in the browser, else only one GCM has), GCM is told
    /// after the first request the service accepts, and a token the service refuses is
    /// rejected and asked again, once. A refused credential that is not an API token (a
    /// password saved in GCM, [`is_api_token`]) is only forgotten here: GCM keeps it for git.
    pub fn call<T>(
        &self,
        kind: HostingKind,
        account: &ForgeAccountConfig,
        interactive: bool,
        cancel: &std::sync::Arc<AtomicBool>,
        request: impl Fn(&HostingApi) -> Result<T, HostingError>,
    ) -> Result<T, HostingError> {
        if account.auth == AccountAuth::Token {
            let api =
                HostingApi::for_account(kind, account, &account.token).with_cancel(cancel.clone());
            return request(&api);
        }
        let query = Query::of(kind, account)?;
        let key = query.key();
        for attempt in 0..2 {
            let known = self
                .session
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&key)
                .map(|entry| (entry.token.clone(), entry.approved));
            let (token, approved) = match known {
                Some(known) => known,
                None => {
                    // One question to GCM at a time: two listings started together would
                    // otherwise open two sign-ins in the browser. The one that waited takes the
                    // token the first one got.
                    let _turn = self.asking(cancel)?;
                    let known = self
                        .session
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .get(&key)
                        .map(|entry| (entry.token.clone(), entry.approved));
                    match known {
                        Some(known) => known,
                        None => {
                            let token = self.fill(&query, interactive, cancel)?;
                            self.remember(&key, token.clone());
                            (token, false)
                        }
                    }
                }
            };
            let api = self
                .api(kind, account, &token.password)
                .with_cancel(cancel.clone());
            match request(&api) {
                Ok(answer) => {
                    if !approved {
                        self.tell("approve", &query, &token);
                        if let Some(entry) = self
                            .session
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .get_mut(&key)
                        {
                            entry.approved = true;
                        }
                    }
                    return Ok(answer);
                }
                Err(error) if error.is_unauthorized() => {
                    self.session
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .remove(&key);
                    // A saved password, or a token for git only: git still uses it, so GCM is
                    // not told to erase it, and asking again would give it back.
                    if !is_api_token(kind, &token.password) {
                        return Err(HostingError {
                            status: error.status,
                            message: not_an_api_token(kind, &query),
                        });
                    }
                    self.tell("reject", &query, &token);
                    if attempt == 1 {
                        return Err(error);
                    }
                }
                Err(error) => return Err(error),
            }
        }
        unreachable!("the second attempt returns")
    }

    /// The turn to ask GCM for a token, once the question before is answered; `Cancelled` when
    /// `cancel` is set meanwhile.
    fn asking(&self, cancel: &AtomicBool) -> Result<MutexGuard<'_, ()>, GcmError> {
        loop {
            match self.asking.try_lock() {
                Ok(turn) => return Ok(turn),
                Err(TryLockError::Poisoned(poisoned)) => return Ok(poisoned.into_inner()),
                Err(TryLockError::WouldBlock) => {}
            }
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(GcmError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn remember(&self, key: &str, token: Token) {
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                key.to_string(),
                Entry {
                    token,
                    approved: false,
                },
            );
        self.quiet_misses
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(key);
    }

    /// *Sign in with browser*: a token from GCM, and who it belongs to.
    pub fn sign_in(
        &self,
        kind: HostingKind,
        account: &ForgeAccountConfig,
        cancel: &std::sync::Arc<AtomicBool>,
    ) -> Result<HostingUser, HostingError> {
        let account = ForgeAccountConfig {
            auth: AccountAuth::CredentialManager,
            ..account.clone()
        };
        self.call(kind, &account, true, cancel, whoami)
    }

    /// Whether this session has a token from GCM for `account` on `kind`.
    pub fn has_token(&self, kind: HostingKind, account: &ForgeAccountConfig) -> bool {
        Query::of(kind, account).is_ok_and(|query| {
            self.session
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains_key(&query.key())
        })
    }

    /// The token for what runs without the user asking (the pull requests of the repository
    /// open): the one of this session, or one GCM gives without a window. A miss is not asked
    /// again for a few minutes.
    pub fn quiet_token(&self, kind: HostingKind, account: &ForgeAccountConfig) -> Option<String> {
        let query = Query::of(kind, account).ok()?;
        let key = query.key();
        if let Some(entry) = self
            .session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
        {
            return Some(entry.token.password.clone());
        }
        let missed_lately = self
            .quiet_misses
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .is_some_and(|when| when.elapsed() < QUIET_MISS_PAUSE);
        if missed_lately {
            return None;
        }
        // A sign-in in the browser under way: not waited for, the next read asks again.
        let Ok(_turn) = self.asking.try_lock() else {
            return None;
        };
        match self.fill(&query, false, &AtomicBool::new(false)) {
            Ok(token) => {
                let password = token.password.clone();
                self.remember(&key, token);
                Some(password)
            }
            Err(_) => {
                self.quiet_misses
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(key, Instant::now());
                None
            }
        }
    }

    /// Forgets the token of `account` on `kind` in CtrlGit, when it goes back to a typed one.
    /// GCM keeps it: git uses it to push and pull.
    pub fn forget(&self, kind: HostingKind, account: &ForgeAccountConfig) {
        if let Ok(query) = Query::of(kind, account) {
            self.session
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&query.key());
        }
    }
}

/// Whether `secret`, which GCM gave for `kind`, has the shape of a token the service's API
/// takes: an OAuth or personal token (GitHub's `gho_`, `ghu_`, `ghp_`, `github_pat_`; a
/// Microsoft Entra token `eyJ…` or a personal token of 52 letters and digits or more on Azure
/// DevOps; on Bitbucket a long token that is neither an app password `ATBB…` nor an API token
/// `ATATT…`, which go with the user name in Basic authentication). Anything else — a password
/// saved in GCM, which a refusal then tells nothing about — is never rejected: git still uses it.
fn is_api_token(kind: HostingKind, secret: &str) -> bool {
    let secret = secret.trim();
    match kind {
        HostingKind::GitHub => ["gho_", "ghu_", "ghp_", "github_pat_"]
            .iter()
            .any(|prefix| secret.starts_with(prefix)),
        HostingKind::AzureDevOps => {
            secret.starts_with("eyJ")
                || (secret.len() >= 52 && secret.chars().all(|c| c.is_ascii_alphanumeric()))
        }
        HostingKind::Bitbucket => {
            secret.len() >= 40 && !secret.starts_with("ATBB") && !secret.starts_with("ATATT")
        }
        _ => false,
    }
}

/// What to say when GCM gave a credential the service's API refused and that is not a token
/// of the API ([`is_api_token`]).
fn not_an_api_token(kind: HostingKind, query: &Query) -> String {
    format!(
        "{}: Git Credential Manager gave a saved password or a credential for git only, which the API does not take (HTTP 401). It stays in Git Credential Manager for git. Use a Personal Access Token here, or remove the saved credential for {} from Git Credential Manager (on Windows: Credential Manager, git:https://{}) and sign in again.",
        kind.label(),
        query.host,
        query.host
    )
}

/// `git credential <action>` with GCM as the only helper: `-c credential.helper=` empties the
/// list of the user's helpers (a store, CtrlGit's own) before it, and `useHttpPath` keeps the
/// Azure DevOps organization in what GCM is asked.
fn credential_args(helper: &str, action: &str) -> Vec<String> {
    vec![
        "-c".to_string(),
        "credential.helper=".to_string(),
        "-c".to_string(),
        format!("credential.helper={helper}"),
        "-c".to_string(),
        "credential.useHttpPath=true".to_string(),
        "credential".to_string(),
        action.to_string(),
    ]
}

/// Runs git with `input` on its standard input, outside any repository. With `interactive` GCM
/// may open its window and the browser; without, it answers with what it has or nothing. git
/// itself never asks on a terminal or through CtrlGit's dialog. The console logs the command
/// and git's errors, never its output, which holds the token.
fn run_git(
    args: &[impl AsRef<str>],
    input: &str,
    interactive: bool,
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<std::process::Output, GcmError> {
    run_git_as(args, input, interactive, timeout, cancel, Logged::Command)
}

/// How the console shows what [`run_git_as`] ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Logged {
    /// A failure is an error, counted by the console's *Errors & Warnings*.
    Command,
    /// A question whose "no" is a failure exit (`git credential-manager --version` without GCM
    /// installed): an exit is its answer, not an error. Not starting, or a timeout, still is.
    Question,
}

/// [`run_git`], logged in the console as `logged` says.
fn run_git_as(
    args: &[impl AsRef<str>],
    input: &str,
    interactive: bool,
    timeout: Duration,
    cancel: &AtomicBool,
    logged: Logged,
) -> Result<std::process::Output, GcmError> {
    let args: Vec<&str> = args.iter().map(AsRef::as_ref).collect();
    let git = find_git().map_err(|error| GcmError::Failed(error.to_string()))?;
    let dir = std::env::temp_dir();
    let _ = writeln!(
        std::io::stdout(),
        "[git] {} $ git {}",
        dir.display(),
        args.join(" ")
    );
    let mut cmd = Command::new(&git);
    crate::git::exec::started_git(&args);
    hide_console_window(&mut cmd);
    cmd.current_dir(&dir)
        .args(&args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "")
        .env_remove("SSH_ASKPASS")
        // Not CtrlGit's credential helper, which `GIT_CONFIG_COUNT` would add.
        .env_remove("GIT_CONFIG_COUNT");
    if interactive {
        cmd.env_remove("GCM_INTERACTIVE");
    } else {
        cmd.env("GCM_INTERACTIVE", "never");
    }
    english_messages(&mut cmd);
    let started = Instant::now();
    let result = crate::git::exec::run_stoppable_in(
        cmd,
        input.as_bytes(),
        timeout,
        cancel,
        StopScope::GitOnly,
    );
    let elapsed = started.elapsed().as_millis() as u64;
    let log = |success: bool, code: Option<i32>, stderr: &str| {
        crate::git::exec::log_git_command(
            Path::new(&dir),
            &args,
            elapsed,
            success,
            code,
            "",
            stderr,
        );
    };
    match result {
        Ok(output) => {
            log(
                output.status.success() || logged == Logged::Question,
                output.status.code(),
                &String::from_utf8_lossy(&output.stderr),
            );
            Ok(output)
        }
        Err(RunStop::Cancelled) => {
            log(false, None, "cancelled");
            Err(GcmError::Cancelled)
        }
        Err(RunStop::TimedOut) => {
            log(false, None, "timed out");
            Err(GcmError::TimedOut)
        }
        Err(RunStop::Failed(error)) => {
            log(false, None, &error.to_string());
            Err(GcmError::Failed(format!("Failed to run git: {error}")))
        }
    }
}

#[cfg(test)]
mod tests;
