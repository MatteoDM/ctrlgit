//! The CI status of a commit, read from the hosting service of the repository's remote: GitHub's
//! check runs and commit statuses, GitLab's pipelines, Azure DevOps' commit statuses. The UI
//! shows it as a mark beside the commits of the graph, the branches of the sidebar and the pull
//! requests.
//!
//! [`read_ci_status`] makes the requests (curl, off the UI thread, stoppable), with the token the
//! pull request list uses ([`ci_token`]); [`CiCache`] keeps the answers by commit with when to
//! read them again: a finished status never changes, a pending one is read again after a
//! growing pause, and a rate limit or a private repository without an account stops every
//! request until it is lifted or the user asks again.

use crate::forge::{
    ForgeProvider, ForgeRemoteInfo, curl_request_stoppable, find_cli_binary,
    format_http_or_html_error, get_saved_forge_token, github_api_base, is_html_response,
    is_web_url, normalize_forge_endpoint, parse_azure_devops_coords, url_encode_component,
};
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The state of one check, or of all the checks of a commit together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CiState {
    Success,
    Failure,
    Pending,
    /// Skipped, neutral, or waiting for a person to start it: neither passed nor failed.
    Neutral,
}

impl CiState {
    pub fn label(self) -> &'static str {
        match self {
            CiState::Success => "Passed",
            CiState::Failure => "Failed",
            CiState::Pending => "Running",
            CiState::Neutral => "Skipped",
        }
    }
}

/// One check of a commit: a GitHub check run or commit status, a GitLab pipeline, an Azure
/// DevOps status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiCheck {
    pub name: String,
    pub state: CiState,
    /// What the service says of it (a status's description, a pipeline's ref), maybe empty.
    pub detail: String,
}

/// What the service says of a commit's CI.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CiStatus {
    /// All the checks together; `None` when the service has no check for the commit.
    pub state: Option<CiState>,
    pub checks: Vec<CiCheck>,
    /// The page to open for it: the first failed (or running) check's, else the commit's
    /// checks. Always a web address on the repository's own server.
    pub url: Option<String>,
    /// The service has more checks than were read (the first 100).
    pub truncated: bool,
}

impl CiStatus {
    /// Whether the status can't change any more: there are checks and every one finished.
    pub fn is_final(&self) -> bool {
        self.state.is_some() && self.checks.iter().all(|c| c.state != CiState::Pending)
    }

    /// One line for a tooltip's first row: "2 of 5 checks failed".
    pub fn summary(&self) -> String {
        let total = self.checks.len();
        let count = |state| self.checks.iter().filter(|c| c.state == state).count();
        let plural = if total == 1 { "check" } else { "checks" };
        match self.state {
            None => "No CI checks for this commit".to_string(),
            Some(CiState::Failure) => {
                format!("{} of {total} {plural} failed", count(CiState::Failure))
            }
            Some(CiState::Pending) => {
                format!("{} of {total} {plural} running", count(CiState::Pending))
            }
            Some(CiState::Success) => {
                if total == 1 {
                    "1 check passed".to_string()
                } else {
                    format!("All {total} checks passed or were skipped")
                }
            }
            Some(CiState::Neutral) => format!("{total} {plural} skipped or neutral"),
        }
    }

    fn approx_bytes(&self) -> usize {
        96 + self.url.as_ref().map_or(0, String::len)
            + self
                .checks
                .iter()
                .map(|c| 48 + c.name.len() + c.detail.len())
                .sum::<usize>()
    }
}

/// Why a commit's CI status could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CiError {
    /// The service allows no more requests for now (HTTP 429, or 403 with a rate-limit
    /// message): every request stops for a while.
    RateLimited(String),
    /// The repository is private (it answered as missing without a token) or the token was
    /// refused: an account for the server has to be added or fixed in Settings.
    NeedsAccount(String),
    /// Anything else: the network, the server, an answer that could not be read.
    Failed(String),
}

impl CiError {
    pub fn message(&self) -> &str {
        match self {
            CiError::RateLimited(m) | CiError::NeedsAccount(m) | CiError::Failed(m) => m,
        }
    }
}

/// The state of all `checks` together: failed if any failed, else running if any runs, else
/// passed if any passed, else neutral; `None` without checks.
pub fn overall_state(checks: &[CiCheck]) -> Option<CiState> {
    let any = |state| checks.iter().any(|c| c.state == state);
    if checks.is_empty() {
        None
    } else if any(CiState::Failure) {
        Some(CiState::Failure)
    } else if any(CiState::Pending) {
        Some(CiState::Pending)
    } else if any(CiState::Success) {
        Some(CiState::Success)
    } else {
        Some(CiState::Neutral)
    }
}

/// A check with the page the service gave for it.
struct Found {
    check: CiCheck,
    url: Option<String>,
}

/// Whether `url` is a web page on the server `host_port` (`github.com`, `git.corp:8443`): a
/// page the server chose elsewhere (an external CI) or with another scheme is never opened.
pub fn is_server_page(url: &str, host_port: &str) -> bool {
    if !is_web_url(url) {
        return false;
    }
    let rest = url.trim().split_once("://").map_or("", |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let wanted = host_port.trim().to_ascii_lowercase();
    let found = authority.to_ascii_lowercase();
    found == wanted
        // The default ports said or not.
        || found.strip_suffix(":443").is_some_and(|h| h == wanted)
        || wanted.strip_suffix(":443").is_some_and(|h| h == found)
}

/// The status of `found`: its checks, all together, and the page to open (the first failed
/// check's on the server, else the first running one's, else `fallback`).
fn status_of(found: Vec<Found>, host_port: &str, fallback: String, truncated: bool) -> CiStatus {
    let page_of = |state| {
        found
            .iter()
            .filter(|f| f.check.state == state)
            .find_map(|f| f.url.clone().filter(|u| is_server_page(u, host_port)))
    };
    let url = page_of(CiState::Failure)
        .or_else(|| page_of(CiState::Pending))
        .or(Some(fallback).filter(|u| is_web_url(u)));
    let checks: Vec<CiCheck> = found.into_iter().map(|f| f.check).collect();
    CiStatus {
        state: overall_state(&checks),
        checks,
        url,
        truncated,
    }
}

/// What a refused or failed answer means: a rate limit, a repository that needs an account
/// (`had_token` false and it answered as missing or asked to sign in), or a failure.
fn answer_error(
    service: &str,
    host: &str,
    status: u16,
    effective_url: &str,
    body: &[u8],
    had_token: bool,
) -> CiError {
    let text = String::from_utf8_lossy(body).to_lowercase();
    if status == 429 || (status == 403 && text.contains("rate limit")) {
        let hint = if had_token {
            ""
        } else {
            " An account for the server in Settings → Cloud & Forge Integrations raises the limit."
        };
        return CiError::RateLimited(format!(
            "{service} allows no more requests for now (rate limit): CI status pauses for a while.{hint}"
        ));
    }
    let sign_in = status == 203 || (is_html_response(body) && status < 500);
    if matches!(status, 401 | 404) || sign_in {
        return CiError::NeedsAccount(if had_token {
            format!(
                "The {service} account for {host} can't read this repository's CI (HTTP {status}): check its token in Settings → Cloud & Forge Integrations."
            )
        } else {
            format!(
                "This {service} repository is private or needs a sign-in: add an account for {host} in Settings → Cloud & Forge Integrations to see its CI status."
            )
        });
    }
    CiError::Failed(format_http_or_html_error(
        service,
        status,
        effective_url,
        body,
    ))
}

/// A `GET` of a service's REST API that stops when `cancel` is set.
fn get(
    url: &str,
    headers: &[(&str, &str)],
    follow_redirects: bool,
    cancel: &AtomicBool,
) -> Result<(Vec<u8>, u16, String), CiError> {
    curl_request_stoppable(url, headers, None, follow_redirects, 12, cancel)
        .map_err(CiError::Failed)
}

/// Whether `sha` is a full or abbreviated commit id: it goes into a URL.
fn is_commit_id(sha: &str) -> bool {
    (7..=64).contains(&sha.len()) && sha.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The CI status of commit `sha` of the repository `info` names, from its hosting service,
/// with `token` (or without it, for a public repository; also when the server refuses it).
pub fn read_ci_status(
    info: &ForgeRemoteInfo,
    sha: &str,
    token: Option<&str>,
    cancel: &AtomicBool,
) -> Result<CiStatus, CiError> {
    if !is_commit_id(sha) {
        return Err(CiError::Failed(format!("'{sha}' is not a commit id")));
    }
    let token = token.map(str::trim).filter(|t| !t.is_empty());
    match info.provider {
        ForgeProvider::GitHub => read_github(&info.host, &info.project_path, sha, token, cancel),
        ForgeProvider::GitLab => read_gitlab(&info.host, &info.project_path, sha, token, cancel),
        ForgeProvider::AzureDevOps => {
            read_azure(&info.host, &info.project_path, sha, token, cancel)
        }
        // Not read yet: the plan's next phase.
        ForgeProvider::Bitbucket | ForgeProvider::BitbucketDataCenter => {
            Err(CiError::Failed(format!(
                "CtrlGit does not read {}'s CI status yet",
                info.provider.name()
            )))
        }
        ForgeProvider::None => Err(CiError::Failed(
            "No GitHub, GitLab or Azure DevOps remote".to_string(),
        )),
    }
}

#[derive(Deserialize)]
struct GhCheckRuns {
    #[serde(default)]
    total_count: usize,
    #[serde(default)]
    check_runs: Vec<GhCheckRun>,
}

#[derive(Deserialize)]
struct GhCheckRun {
    #[serde(default)]
    name: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    conclusion: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
}

#[derive(Deserialize)]
struct GhCombinedStatus {
    #[serde(default)]
    statuses: Vec<GhStatus>,
}

#[derive(Deserialize)]
struct GhStatus {
    #[serde(default)]
    context: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    target_url: Option<String>,
}

/// The state of a GitHub check run: running until `completed`, then its conclusion.
fn github_run_state(status: &str, conclusion: Option<&str>) -> CiState {
    if !status.eq_ignore_ascii_case("completed") {
        return CiState::Pending;
    }
    match conclusion.unwrap_or("").to_ascii_lowercase().as_str() {
        "success" => CiState::Success,
        "neutral" | "skipped" | "stale" => CiState::Neutral,
        "" => CiState::Pending,
        // failure, cancelled, timed_out, action_required, startup_failure
        _ => CiState::Failure,
    }
}

/// The checks of a GitHub `check-runs` answer, and whether it has more than it listed.
fn parse_github_check_runs(body: &[u8]) -> Result<(Vec<Found>, bool), CiError> {
    let runs: GhCheckRuns = serde_json::from_slice(body)
        .map_err(|e| CiError::Failed(format!("Could not read GitHub's check runs: {e}")))?;
    let truncated = runs.total_count > runs.check_runs.len();
    let found = runs
        .check_runs
        .into_iter()
        .map(|run| {
            let state = github_run_state(&run.status, run.conclusion.as_deref());
            let detail = match run.conclusion.as_deref() {
                Some(c) if !c.is_empty() => c.replace('_', " "),
                _ => run.status.replace('_', " "),
            };
            Found {
                check: CiCheck {
                    name: run.name,
                    state,
                    detail,
                },
                url: run.html_url,
            }
        })
        .collect();
    Ok((found, truncated))
}

/// The checks of a GitHub combined `status` answer (the statuses older integrations set).
fn parse_github_statuses(body: &[u8]) -> Result<Vec<Found>, CiError> {
    let combined: GhCombinedStatus = serde_json::from_slice(body)
        .map_err(|e| CiError::Failed(format!("Could not read GitHub's commit statuses: {e}")))?;
    Ok(combined
        .statuses
        .into_iter()
        .map(|s| {
            let state = match s.state.to_ascii_lowercase().as_str() {
                "success" => CiState::Success,
                "pending" => CiState::Pending,
                _ => CiState::Failure,
            };
            Found {
                check: CiCheck {
                    name: s.context,
                    state,
                    detail: s.description.unwrap_or_default(),
                },
                url: s.target_url,
            }
        })
        .collect())
}

fn read_github(
    host: &str,
    project_path: &str,
    sha: &str,
    token: Option<&str>,
    cancel: &AtomicBool,
) -> Result<CiStatus, CiError> {
    let (scheme, host_port, _, web_base) = normalize_forge_endpoint(host, "github.com");
    let api = github_api_base(&scheme, &host_port);
    let had_token = token.is_some();
    let mut token = token;
    // A token the server refuses is dropped for the rest: a public repository still answers.
    let mut ask = |path: &str| -> Result<(Vec<u8>, u16, String), CiError> {
        let url = format!("{api}/repos/{project_path}/{path}");
        let send = |token: Option<&str>| {
            let auth = token.map(|t| format!("Bearer {t}"));
            let mut headers = vec![
                ("Accept", "application/vnd.github+json"),
                ("User-Agent", "CtrlGit"),
                ("X-GitHub-Api-Version", "2022-11-28"),
            ];
            if let Some(auth) = &auth {
                headers.push(("Authorization", auth));
            }
            get(&url, &headers, true, cancel)
        };
        let answer = send(token)?;
        if token.is_some() && answer.1 == 401 {
            token = None;
            return send(None);
        }
        Ok(answer)
    };
    let error = |answer: &(Vec<u8>, u16, String), had_token: bool| {
        answer_error(
            "GitHub", &host_port, answer.1, &answer.2, &answer.0, had_token,
        )
    };

    let runs = ask(&format!("commits/{sha}/check-runs?per_page=100"))?;
    let mut found = Vec::new();
    let mut truncated = false;
    let mut first_error = None;
    if runs.1 < 300 && !is_html_response(&runs.0) {
        let (checks, more) = parse_github_check_runs(&runs.0)?;
        found = checks;
        truncated = more;
    } else {
        match error(&runs, had_token) {
            // Nothing more to ask: the other request would be refused the same way.
            e @ (CiError::RateLimited(_) | CiError::NeedsAccount(_)) => return Err(e),
            // A fine-grained token without "Checks: Read" may still read the statuses.
            e => first_error = Some(e),
        }
    }
    let has_runs = !found.is_empty();
    let statuses = ask(&format!("commits/{sha}/status?per_page=100"))?;
    if statuses.1 < 300 && !is_html_response(&statuses.0) {
        found.extend(parse_github_statuses(&statuses.0)?);
    } else {
        // Without statuses the check runs are enough; without both, the first reason.
        let e = error(&statuses, had_token);
        if matches!(e, CiError::RateLimited(_)) {
            return Err(e);
        }
        if let Some(first) = first_error {
            return Err(first);
        }
    }
    let commit_page = format!("{web_base}/{project_path}/commit/{sha}");
    let fallback = if has_runs {
        format!("{commit_page}/checks")
    } else {
        commit_page
    };
    Ok(status_of(found, &host_port, fallback, truncated))
}

#[derive(Deserialize)]
struct GlPipeline {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    status: String,
    #[serde(rename = "ref", default)]
    ref_name: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    web_url: Option<String>,
}

/// The state of a GitLab pipeline.
fn gitlab_pipeline_state(status: &str) -> CiState {
    match status.to_ascii_lowercase().as_str() {
        "success" => CiState::Success,
        "failed" | "canceled" | "canceling" => CiState::Failure,
        "skipped" | "manual" => CiState::Neutral,
        // created, waiting_for_resource, preparing, pending, running, scheduled
        _ => CiState::Pending,
    }
}

/// The checks of a GitLab `pipelines?sha=` answer: the latest pipeline of each ref (a retried
/// or newer one replaces the older), newest first.
fn parse_gitlab_pipelines(body: &[u8]) -> Result<Vec<Found>, CiError> {
    let mut pipelines: Vec<GlPipeline> = serde_json::from_slice(body)
        .map_err(|e| CiError::Failed(format!("Could not read GitLab's pipelines: {e}")))?;
    pipelines.sort_by_key(|p| std::cmp::Reverse(p.id));
    let mut seen = std::collections::HashSet::new();
    Ok(pipelines
        .into_iter()
        .filter(|p| seen.insert(p.ref_name.clone()))
        .map(|p| {
            let state = gitlab_pipeline_state(&p.status);
            let detail = if p.source.is_empty() {
                p.status.replace('_', " ")
            } else {
                format!(
                    "{}, {}",
                    p.status.replace('_', " "),
                    p.source.replace('_', " ")
                )
            };
            let name = if p.ref_name.is_empty() {
                format!("Pipeline #{}", p.id)
            } else {
                format!("Pipeline #{} ({})", p.id, p.ref_name)
            };
            Found {
                check: CiCheck {
                    name,
                    state,
                    detail,
                },
                url: p.web_url,
            }
        })
        .collect())
}

fn read_gitlab(
    host: &str,
    project_path: &str,
    sha: &str,
    token: Option<&str>,
    cancel: &AtomicBool,
) -> Result<CiStatus, CiError> {
    let (_, host_port, _, base_url) = normalize_forge_endpoint(host, "gitlab.com");
    let project = url_encode_component(project_path);
    let url = format!(
        "{base_url}/api/v4/projects/{project}/pipelines?sha={sha}&per_page=20&order_by=id&sort=desc"
    );
    let plain = [("Accept", "application/json"), ("User-Agent", "CtrlGit")];
    let mut answer = None;
    if let Some(token) = token {
        // As the pull request list does: Bearer, then PRIVATE-TOKEN for older servers (with no
        // redirect, which would carry it), then nothing for a public project.
        let bearer = format!("Bearer {token}");
        let mut headers = plain.to_vec();
        headers.push(("Authorization", &bearer));
        let first = get(&url, &headers, true, cancel)?;
        if first.1 != 401 {
            answer = Some(first);
        } else {
            let mut headers = plain.to_vec();
            headers.push(("PRIVATE-TOKEN", token));
            let second = get(&url, &headers, false, cancel)?;
            if second.1 < 400 && !is_html_response(&second.0) {
                answer = Some(second);
            }
        }
    }
    let (body, status, effective_url) = match answer {
        Some(answer) => answer,
        None => get(&url, &plain, true, cancel)?,
    };
    if status >= 300 || is_html_response(&body) {
        return Err(answer_error(
            "GitLab",
            &host_port,
            status,
            &effective_url,
            &body,
            token.is_some(),
        ));
    }
    let found = parse_gitlab_pipelines(&body)?;
    let fallback = format!("{base_url}/{project_path}/-/commit/{sha}/pipelines");
    Ok(status_of(found, &host_port, fallback, false))
}

#[derive(Deserialize)]
struct AzStatuses {
    #[serde(default)]
    value: Vec<AzStatus>,
}

#[derive(Deserialize)]
struct AzStatus {
    #[serde(default)]
    state: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    context: Option<AzContext>,
    #[serde(rename = "targetUrl", default)]
    target_url: Option<String>,
}

#[derive(Deserialize)]
struct AzContext {
    #[serde(default)]
    name: String,
    #[serde(default)]
    genre: Option<String>,
}

/// The checks of an Azure DevOps commit `statuses` answer.
fn parse_azure_statuses(body: &[u8]) -> Result<Vec<Found>, CiError> {
    let statuses: AzStatuses = serde_json::from_slice(body)
        .map_err(|e| CiError::Failed(format!("Could not read Azure DevOps' statuses: {e}")))?;
    Ok(statuses
        .value
        .into_iter()
        .map(|s| {
            let state = match s.state.to_ascii_lowercase().as_str() {
                "succeeded" => CiState::Success,
                "pending" => CiState::Pending,
                "failed" | "error" => CiState::Failure,
                _ => CiState::Neutral,
            };
            let name = match s.context {
                Some(AzContext {
                    name,
                    genre: Some(genre),
                }) if !genre.is_empty() => format!("{genre}/{name}"),
                Some(context) => context.name,
                None => "status".to_string(),
            };
            Found {
                check: CiCheck {
                    name,
                    state,
                    detail: s.description.unwrap_or_default(),
                },
                url: s.target_url,
            }
        })
        .collect())
}

fn read_azure(
    host: &str,
    project_path: &str,
    sha: &str,
    token: Option<&str>,
    cancel: &AtomicBool,
) -> Result<CiStatus, CiError> {
    let Some((org, project, repo)) = parse_azure_devops_coords(project_path) else {
        return Err(CiError::Failed(
            "Could not tell the Azure DevOps organization and project from the remote".into(),
        ));
    };
    let (scheme, host_port, path_prefix, _) = normalize_forge_endpoint(host, "dev.azure.com");
    let prefix = if !path_prefix.is_empty() && !org.starts_with(&path_prefix) {
        format!("{path_prefix}/{org}/{project}")
    } else {
        format!("{org}/{project}")
    };
    let base = format!("{scheme}://{host_port}/{prefix}");
    let url = format!(
        "{base}/_apis/git/repositories/{repo}/commits/{sha}/statuses?latestOnly=true&api-version=6.0"
    );
    let auth = token.map(|t| {
        if t.starts_with("eyJ") {
            format!("Bearer {t}")
        } else {
            format!(
                "Basic {}",
                crate::forge::to_base64(format!(":{t}").as_bytes())
            )
        }
    });
    let mut headers = vec![("Accept", "application/json"), ("User-Agent", "CtrlGit")];
    if let Some(auth) = &auth {
        headers.push(("Authorization", auth));
    }
    let (body, status, effective_url) = get(&url, &headers, true, cancel)?;
    if status >= 300 || is_html_response(&body) {
        return Err(answer_error(
            "Azure DevOps",
            &host_port,
            status,
            &effective_url,
            &body,
            token.is_some(),
        ));
    }
    let found = parse_azure_statuses(&body)?;
    let fallback = format!("{base}/_git/{repo}/commit/{sha}");
    Ok(status_of(found, &host_port, fallback, false))
}

/// The GitHub CLI's tokens, by server, read once a session: `None` when it has none.
static GH_CLI_TOKENS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

/// Forgets the GitHub CLI's tokens read so far: the next read asks `gh` again (after the user
/// signed in or out).
pub fn forget_cli_tokens() {
    if let Ok(mut tokens) = GH_CLI_TOKENS.lock() {
        *tokens = None;
    }
}

/// The token of the GitHub CLI for `host`, as `gh auth token --hostname` gives it; one process
/// per server and session.
fn gh_cli_token(host: &str) -> Option<String> {
    let name = crate::config::forge_host_name(host);
    if name.is_empty() {
        return None;
    }
    if let Some(known) = GH_CLI_TOKENS
        .lock()
        .ok()
        .and_then(|t| t.as_ref().and_then(|t| t.get(&name).cloned()))
    {
        return known;
    }
    let token = find_cli_binary("gh").and_then(|gh| {
        let mut cmd = std::process::Command::new(gh);
        crate::git::exec::hide_console_window(&mut cmd);
        cmd.stdin(std::process::Stdio::null())
            .env("GH_PROMPT_DISABLED", "1")
            .args(["auth", "token", "--hostname", &name]);
        let output = cmd.output().ok()?;
        let token = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (output.status.success() && !token.is_empty() && !token.contains(char::is_whitespace))
            .then_some(token)
    });
    if let Ok(mut tokens) = GH_CLI_TOKENS.lock() {
        tokens
            .get_or_insert_with(HashMap::new)
            .insert(name, token.clone());
    }
    token
}

/// The token CI status sends to the server of `info`: the one the pull request list uses
/// ([`get_saved_forge_token`]: the account of Settings, the provider's environment variable, the
/// keychain), else for GitHub the GitHub CLI's for that server. Never one meant for another
/// server.
pub fn ci_token(info: &ForgeRemoteInfo) -> Option<String> {
    get_saved_forge_token(info.provider, &info.host).or_else(|| match info.provider {
        ForgeProvider::GitHub => gh_cli_token(&info.host),
        _ => None,
    })
}

/// What [`CiCache`] keeps at most, in bytes of the statuses' text: a few thousand commits.
pub const CI_CACHE_BYTES: usize = 2 << 20;
/// How many commits are read without a token per hour on GitHub, which allows 60 requests an
/// hour without one (two per commit).
pub const UNAUTHENTICATED_READS_PER_HOUR: usize = 25;
/// How long a rate limit stops every request.
pub const RATE_LIMIT_PAUSE: Duration = Duration::from_secs(15 * 60);
/// How long a repository that needs an account stops every request, unless an account is added
/// or the user asks again before.
pub const NEEDS_ACCOUNT_PAUSE: Duration = Duration::from_secs(30 * 60);

/// The pause before reading a commit again after `tries` reads that left it `state`: `None`
/// for a finished status, which never changes.
pub fn read_again_after(state: Option<&Result<CiStatus, CiError>>, tries: u32) -> Option<Duration> {
    let grow = |first: u64, most: u64| {
        Duration::from_secs(first.saturating_mul(1u64 << tries.min(10)).min(most))
    };
    match state {
        Some(Ok(status)) if status.is_final() => None,
        Some(Ok(status)) if status.state.is_some() => Some(grow(15, 5 * 60)),
        // No check yet: a CI may start on it shortly after a push.
        Some(Ok(_)) => Some(grow(60, 30 * 60)),
        _ => Some(grow(120, 30 * 60)),
    }
}

#[derive(Debug, Clone)]
struct CiEntry {
    status: Option<Arc<CiStatus>>,
    /// When to read it again; `None` never.
    next: Option<Instant>,
    tries: u32,
    read_at: Instant,
    bytes: usize,
}

/// The CI statuses of one repository's commits, by commit id, with when to read each again.
/// Bounded by [`CI_CACHE_BYTES`] (the oldest read go first); its owner clears it when the
/// repository changes ([`CiCache::set_root`]) and when CI status is turned off.
#[derive(Debug, Default)]
pub struct CiCache {
    root: String,
    entries: HashMap<String, CiEntry>,
    bytes: usize,
    paused_until: Option<Instant>,
    problem: Option<CiError>,
    /// Reads per hour allowed, when the service limits them (GitHub without a token).
    budget_per_hour: Option<usize>,
    recent_reads: VecDeque<Instant>,
    /// Bumped on every change of what is known, for the views' copies.
    version: u64,
}

impl CiCache {
    /// Keeps the statuses of repository `root`: forgets them all when it is another one.
    /// Returns whether it changed.
    pub fn set_root(&mut self, root: &str) -> bool {
        if self.root == root {
            return false;
        }
        *self = CiCache {
            root: root.to_string(),
            version: self.version.wrapping_add(1),
            ..CiCache::default()
        };
        true
    }

    pub fn root(&self) -> &str {
        &self.root
    }

    /// Forgets everything, freeing the memory (CI status turned off).
    pub fn clear(&mut self) {
        let version = self.version.wrapping_add(1);
        *self = CiCache {
            version,
            ..CiCache::default()
        };
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn status(&self, sha: &str) -> Option<&Arc<CiStatus>> {
        self.entries.get(sha)?.status.as_ref()
    }

    /// The statuses known, for the views (each is shared, not copied).
    pub fn snapshot(&self) -> HashMap<String, Arc<CiStatus>> {
        self.entries
            .iter()
            .filter_map(|(sha, e)| Some((sha.clone(), e.status.clone()?)))
            .collect()
    }

    /// Why requests stopped (a rate limit, a repository that needs an account), while they are.
    pub fn problem(&self) -> Option<&CiError> {
        self.problem.as_ref()
    }

    pub fn paused(&self, now: Instant) -> bool {
        self.paused_until.is_some_and(|until| now < until)
    }

    /// Limits the reads to `per_hour` an hour (`None`: no limit but the service's).
    pub fn set_budget(&mut self, per_hour: Option<usize>) {
        self.budget_per_hour = per_hour;
    }

    /// Of `wanted`, in their order, the commits to read now: never read, or due again; at most
    /// `limit`, fewer when the hour's budget is nearly spent, none while requests are stopped.
    pub fn due(&mut self, wanted: &[String], now: Instant, limit: usize) -> Vec<String> {
        if self.paused(now) {
            return Vec::new();
        }
        let hour = Duration::from_secs(3600);
        while self
            .recent_reads
            .front()
            .is_some_and(|t| now.duration_since(*t) >= hour)
        {
            self.recent_reads.pop_front();
        }
        let limit = match self.budget_per_hour {
            Some(budget) => limit.min(budget.saturating_sub(self.recent_reads.len())),
            None => limit,
        };
        let mut out: Vec<String> = Vec::new();
        for sha in wanted {
            if out.len() >= limit {
                break;
            }
            let due = match self.entries.get(sha) {
                None => true,
                Some(entry) => entry.next.is_some_and(|next| now >= next),
            };
            if due && !out.contains(sha) {
                out.push(sha.clone());
            }
        }
        out
    }

    /// Keeps what reading `sha` gave. A rate limit or a repository that needs an account stops
    /// every request for a while (the commit is read again after it); a failure keeps the
    /// status known before.
    pub fn record(&mut self, sha: &str, result: Result<CiStatus, CiError>, now: Instant) {
        self.recent_reads.push_back(now);
        self.version = self.version.wrapping_add(1);
        match &result {
            Err(e @ CiError::RateLimited(_)) => {
                self.paused_until = Some(now + RATE_LIMIT_PAUSE);
                self.problem = Some(e.clone());
                return;
            }
            Err(e @ CiError::NeedsAccount(_)) => {
                self.paused_until = Some(now + NEEDS_ACCOUNT_PAUSE);
                self.problem = Some(e.clone());
                return;
            }
            Ok(_) => self.problem = None,
            Err(CiError::Failed(_)) => {}
        }
        let previous = self.entries.remove(sha);
        if let Some(previous) = &previous {
            self.bytes = self.bytes.saturating_sub(previous.bytes);
        }
        let same_state = previous.as_ref().is_some_and(|p| {
            p.status.as_ref().map(|s| s.state) == result.as_ref().ok().map(|s| s.state)
        });
        let tries = match &previous {
            Some(p) if same_state || result.is_err() => p.tries.saturating_add(1),
            _ => 0,
        };
        let next = read_again_after(Some(&result), tries).map(|after| now + after);
        let status = match result {
            Ok(status) => Some(Arc::new(status)),
            Err(_) => previous.and_then(|p| p.status),
        };
        let bytes = sha.len() + status.as_ref().map_or(64, |s| s.approx_bytes());
        self.bytes += bytes;
        self.entries.insert(
            sha.to_string(),
            CiEntry {
                status,
                next,
                tries,
                read_at: now,
                bytes,
            },
        );
        if self.bytes > CI_CACHE_BYTES {
            self.evict();
        }
    }

    /// Drops the commits read longest ago until a quarter of the bound is free.
    fn evict(&mut self) {
        let mut by_age: Vec<(Instant, String)> = self
            .entries
            .iter()
            .map(|(sha, e)| (e.read_at, sha.clone()))
            .collect();
        by_age.sort();
        for (_, sha) in by_age {
            if self.bytes <= CI_CACHE_BYTES / 4 * 3 {
                break;
            }
            if let Some(e) = self.entries.remove(&sha) {
                self.bytes = self.bytes.saturating_sub(e.bytes);
            }
        }
    }

    /// Asked again by the user (or an account was added): lifts a pause and reads again every
    /// commit whose status can still change.
    pub fn resume(&mut self, now: Instant) {
        self.paused_until = None;
        self.problem = None;
        self.recent_reads.clear();
        self.version = self.version.wrapping_add(1);
        for entry in self.entries.values_mut() {
            if entry.next.is_some() {
                entry.next = Some(now);
                entry.tries = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests;
