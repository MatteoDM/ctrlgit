//! The CI status of a commit, read from the hosting service of the repository's remote: GitHub's
//! check runs and commit statuses, GitLab's pipelines, Azure DevOps' commit statuses, Bitbucket
//! Cloud's commit statuses (Bitbucket Pipelines among them) and Bitbucket Data Center's build
//! statuses. The UI shows it as a mark beside the commits of the graph, the branches of the
//! sidebar and the pull requests.
//!
//! [`read_ci_status_with`] makes the requests (curl, off the UI thread, stoppable), signed as the
//! pull request list signs them ([`CiAccess::for_remote`]: [`ci_token`], or Bitbucket's
//! [`crate::forge::bitbucket_api`]); [`CiCache`] keeps the answers by commit with when to read
//! them again: a pending one after a growing pause, a failed one (a job may be run again on the
//! same commit) after a longer one and only with a token, a passed one only when the user asks;
//! a rate limit or a private repository without an account stops every request until it is
//! lifted or the user asks again.

use crate::forge::{
    ForgeProvider, ForgeRemoteInfo, curl_request_stoppable, find_cli_binary,
    format_http_or_html_error, get_saved_forge_token, github_api_base, is_html_response,
    is_web_url, normalize_forge_endpoint, parse_azure_devops_coords, url_encode_component,
};
use crate::hosting::{Credential, HostingApi, HostingKind};
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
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

/// What signs the CI requests of one repository, found once for a batch of commits.
#[derive(Debug, Clone)]
pub enum CiAccess {
    /// GitHub, GitLab, Azure DevOps: a token, or none for a public repository.
    Token(Option<String>),
    /// Bitbucket Cloud and Data Center: the server's API, signed with a [`Credential`] (an API
    /// token goes with its account's email on Bitbucket Cloud, which a bare token can't say).
    Bitbucket(HostingApi),
}

impl CiAccess {
    /// How the pull request list signs its requests to the server of `info`: [`ci_token`], or
    /// for Bitbucket [`crate::forge::bitbucket_api`]. It reads the settings and the keychain:
    /// never on the UI thread.
    pub fn for_remote(info: &ForgeRemoteInfo) -> Self {
        if info.provider.is_bitbucket() {
            CiAccess::Bitbucket(crate::forge::bitbucket_api(info))
        } else {
            CiAccess::Token(ci_token(info))
        }
    }

    /// The access `token` alone gives to the server of `info` (on Bitbucket, as an OAuth or
    /// HTTP access token: Bearer).
    pub fn with_token(info: &ForgeRemoteInfo, token: Option<&str>) -> Self {
        if info.provider.is_bitbucket() {
            CiAccess::Bitbucket(bitbucket_token_api(info, token))
        } else {
            let token = token.map(str::trim).filter(|t| !t.is_empty());
            CiAccess::Token(token.map(str::to_string))
        }
    }

    /// Whether requests carry a token: without one only public repositories answer, and some
    /// services allow fewer requests ([`unauthenticated_reads_per_hour`]).
    pub fn is_signed_in(&self) -> bool {
        match self {
            CiAccess::Token(token) => token.as_deref().is_some_and(|t| !t.trim().is_empty()),
            CiAccess::Bitbucket(api) => api.is_signed_in(),
        }
    }

    /// The same access, whose request running stops as soon as `cancel` is set.
    pub fn with_cancel(self, cancel: Arc<AtomicBool>) -> Self {
        match self {
            CiAccess::Bitbucket(api) => CiAccess::Bitbucket(api.with_cancel(cancel)),
            other => other,
        }
    }
}

/// The CI status of commit `sha` of the repository `info` names, from its hosting service,
/// with `token` (or without it, for a public repository; also when the server refuses it).
pub fn read_ci_status(
    info: &ForgeRemoteInfo,
    sha: &str,
    token: Option<&str>,
    cancel: &AtomicBool,
) -> Result<CiStatus, CiError> {
    read_ci_status_with(info, sha, &CiAccess::with_token(info, token), cancel)
}

/// The CI status of commit `sha` of the repository `info` names, from its hosting service,
/// signed with `access` (dropped for the rest when the server refuses it: a public repository
/// still answers). Stops between requests when `cancel` is set.
pub fn read_ci_status_with(
    info: &ForgeRemoteInfo,
    sha: &str,
    access: &CiAccess,
    cancel: &AtomicBool,
) -> Result<CiStatus, CiError> {
    if !is_commit_id(sha) {
        return Err(CiError::Failed(format!("'{sha}' is not a commit id")));
    }
    let token = match access {
        CiAccess::Token(token) => token.as_deref().map(str::trim).filter(|t| !t.is_empty()),
        CiAccess::Bitbucket(_) => None,
    };
    match info.provider {
        ForgeProvider::GitHub => read_github(&info.host, &info.project_path, sha, token, cancel),
        ForgeProvider::GitLab => read_gitlab(&info.host, &info.project_path, sha, token, cancel),
        ForgeProvider::AzureDevOps => {
            read_azure(&info.host, &info.project_path, sha, token, cancel)
        }
        ForgeProvider::Bitbucket | ForgeProvider::BitbucketDataCenter => match access {
            CiAccess::Bitbucket(api) => read_bitbucket(api, &info.project_path, sha, cancel),
            CiAccess::Token(token) => read_bitbucket(
                &bitbucket_token_api(info, token.as_deref()),
                &info.project_path,
                sha,
                cancel,
            ),
        },
        ForgeProvider::None => Err(CiError::Failed(
            "No GitHub, GitLab, Bitbucket or Azure DevOps remote".to_string(),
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

/// The pipelines of a GitLab `pipelines?sha=` answer that count: the latest of each ref (a
/// retried or newer one replaces the older), newest first.
fn latest_gitlab_pipelines(body: &[u8]) -> Result<Vec<GlPipeline>, CiError> {
    let mut pipelines: Vec<GlPipeline> = serde_json::from_slice(body)
        .map_err(|e| CiError::Failed(format!("Could not read GitLab's pipelines: {e}")))?;
    pipelines.sort_by_key(|p| std::cmp::Reverse(p.id));
    let mut seen = std::collections::HashSet::new();
    pipelines.retain(|p| seen.insert(p.ref_name.clone()));
    Ok(pipelines)
}

/// The checks of `pipelines`, as [`latest_gitlab_pipelines`] gives them.
fn gitlab_pipeline_checks(pipelines: Vec<GlPipeline>) -> Vec<Found> {
    pipelines
        .into_iter()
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
        .collect()
}

#[derive(Deserialize)]
struct GlBridge {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    web_url: Option<String>,
    #[serde(default)]
    downstream_pipeline: Option<GlDownstream>,
}

#[derive(Deserialize)]
struct GlDownstream {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    status: String,
    #[serde(default)]
    web_url: Option<String>,
}

/// How many of a commit's pipelines have their trigger jobs read: the newest, one request each.
const GITLAB_PARENTS_READ: usize = 3;

/// The checks of a GitLab `pipelines/{id}/bridges` answer: the pipeline each trigger job of
/// pipeline `parent` started (a child or another project's), which runs on its own: the
/// parent may have passed while it still runs or after it failed. A trigger job run again
/// counts by its latest run only. One that has not started a pipeline counts as itself, and
/// as skipped once the parent has `parent_finished` (stopped at a manual job before it).
fn parse_gitlab_bridges(body: &[u8], parent: u64, parent_finished: bool) -> Option<Vec<Found>> {
    let mut bridges: Vec<GlBridge> = serde_json::from_slice(body).ok()?;
    bridges.sort_by_key(|b| std::cmp::Reverse(b.id));
    let mut seen = std::collections::HashSet::new();
    bridges.retain(|b| seen.insert(b.name.clone()));
    // Oldest first, as listed when the ids say nothing.
    bridges.sort_by_key(|b| b.id);
    Some(
        bridges
            .into_iter()
            .map(|bridge| {
                let (status, url, name, state) = match bridge.downstream_pipeline {
                    Some(down) => {
                        let state = gitlab_pipeline_state(&down.status);
                        let name = format!("Pipeline #{} ({})", down.id, bridge.name);
                        (down.status, down.web_url.or(bridge.web_url), name, state)
                    }
                    None => {
                        // Waiting behind a manual job of a finished parent: never started.
                        let state = match gitlab_pipeline_state(&bridge.status) {
                            CiState::Pending if parent_finished => CiState::Neutral,
                            state => state,
                        };
                        (bridge.status, bridge.web_url, bridge.name, state)
                    }
                };
                Found {
                    check: CiCheck {
                        name,
                        state,
                        detail: format!("{}, started by #{parent}", status.replace('_', " ")),
                    },
                    url,
                }
            })
            .collect(),
    )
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
    let bearer = token.map(|token| format!("Bearer {token}"));
    // The headers that answered, kept for the trigger jobs' requests.
    let mut signed: Vec<(&str, &str)> = plain.to_vec();
    let mut follow = true;
    let mut answer = None;
    if let (Some(token), Some(bearer)) = (token, &bearer) {
        // As the pull request list does: Bearer, then PRIVATE-TOKEN for older servers (with no
        // redirect, which would carry it), then nothing for a public project.
        let mut headers = plain.to_vec();
        headers.push(("Authorization", bearer));
        let first = get(&url, &headers, true, cancel)?;
        if first.1 != 401 {
            answer = Some(first);
            signed = headers;
        } else {
            let mut headers = plain.to_vec();
            headers.push(("PRIVATE-TOKEN", token));
            let second = get(&url, &headers, false, cancel)?;
            if second.1 < 400 && !is_html_response(&second.0) {
                answer = Some(second);
                signed = headers;
                follow = false;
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
    let pipelines = latest_gitlab_pipelines(&body)?;
    let parents: Vec<(u64, bool)> = pipelines
        .iter()
        .filter(|p| p.id > 0)
        .map(|p| (p.id, gitlab_pipeline_state(&p.status) != CiState::Pending))
        .take(GITLAB_PARENTS_READ)
        .collect();
    let mut found = gitlab_pipeline_checks(pipelines);
    // The pipelines their trigger jobs started: not listed by `pipelines?sha=`. A server that
    // can't list them (older than 13.12, a token without the right: 4xx) leaves the others; a
    // rate limit stops as for the pipelines, and a server or network failure fails the read,
    // so that a passed parent is not kept as the commit's last word.
    for (parent, parent_finished) in parents {
        let url =
            format!("{base_url}/api/v4/projects/{project}/pipelines/{parent}/bridges?per_page=100");
        let (body, status, effective_url) = get(&url, &signed, follow, cancel)?;
        if status < 300 && !is_html_response(&body) {
            found.extend(parse_gitlab_bridges(&body, parent, parent_finished).unwrap_or_default());
            continue;
        }
        let error = answer_error(
            "GitLab",
            &host_port,
            status,
            &effective_url,
            &body,
            token.is_some(),
        );
        if matches!(error, CiError::RateLimited(_)) || status >= 500 {
            return Err(error);
        }
    }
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

/// How many checks of a commit are read at most; a commit with more says so
/// ([`CiStatus::truncated`]).
const CHECK_LIMIT: usize = 100;
/// How many pages one commit's checks are read from at most, whatever size the server gives
/// its pages.
const MAX_CHECK_PAGES: usize = 10;

/// The service of Settings a Bitbucket remote is on.
fn bitbucket_kind(provider: ForgeProvider) -> HostingKind {
    if provider == ForgeProvider::Bitbucket {
        HostingKind::Bitbucket
    } else {
        HostingKind::BitbucketDataCenter
    }
}

/// The API of the Bitbucket server of `info`, with `token` alone (Bearer) or nothing.
fn bitbucket_token_api(info: &ForgeRemoteInfo, token: Option<&str>) -> HostingApi {
    let kind = bitbucket_kind(info.provider);
    let token = token.map(str::trim).unwrap_or_default();
    HostingApi::new(kind, &info.host, Credential::for_token(kind, "", token))
}

/// The state of a Bitbucket build status: Cloud's `SUCCESSFUL`, `FAILED`, `INPROGRESS`,
/// `STOPPED`; Data Center's `SUCCESSFUL`, `FAILED`, `INPROGRESS`, and since 8.0 `CANCELLED` and
/// `UNKNOWN`.
fn bitbucket_state(state: &str) -> CiState {
    match state.to_ascii_uppercase().as_str() {
        "SUCCESSFUL" => CiState::Success,
        "FAILED" => CiState::Failure,
        "INPROGRESS" => CiState::Pending,
        // Stopped by a person (Pipelines' Stop, a cancelled Jenkins build): not passed, as
        // GitHub's and GitLab's cancelled runs are read, though Bitbucket draws it grey.
        "STOPPED" | "CANCELLED" => CiState::Failure,
        // UNKNOWN, and anything a later version adds: neither passed nor failed.
        _ => CiState::Neutral,
    }
}

/// One build status of a Bitbucket answer (Cloud's and Data Center's have the same fields).
fn bitbucket_check(value: &serde_json::Value) -> Found {
    use crate::hosting::text_at;
    let state_text = text_at(value, &["state"]);
    let state = bitbucket_state(&state_text);
    let name = [text_at(value, &["name"]), text_at(value, &["key"])]
        .into_iter()
        .find(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "build".to_string());
    let description = text_at(value, &["description"]).trim().to_string();
    // The state's own word where the mark alone does not say it: "stopped", "unknown".
    let detail = if !description.is_empty() {
        description
    } else if matches!(
        state_text.to_ascii_uppercase().as_str(),
        "SUCCESSFUL" | "FAILED" | "INPROGRESS"
    ) {
        String::new()
    } else {
        state_text.to_ascii_lowercase()
    };
    let url = text_at(value, &["url"]);
    Found {
        check: CiCheck {
            name,
            state,
            detail,
        },
        url: (!url.is_empty()).then_some(url),
    }
}

/// `host[:port]` of a web address (`https://git.corp:8443/bitbucket` → `git.corp:8443`).
fn host_port_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_string()
}

/// The checks of a commit on Bitbucket, through `api` (signed as the pull request list signs
/// its requests): Cloud's `commit/{sha}/statuses`, following each page's `next` on the same API;
/// Data Center's `rest/build-status/1.0/commits/{sha}` by `start` until `isLastPage`, or, on a
/// server without it, the repository's `commits/{sha}/builds`. At most [`CHECK_LIMIT`].
fn read_bitbucket(
    api: &HostingApi,
    project_path: &str,
    sha: &str,
    cancel: &AtomicBool,
) -> Result<CiStatus, CiError> {
    let cloud = api.kind == HostingKind::Bitbucket;
    let service = if cloud {
        "Bitbucket"
    } else {
        "Bitbucket Data Center"
    };
    let Some((owner, repo)) = project_path.trim_matches('/').rsplit_once('/') else {
        return Err(CiError::Failed(format!(
            "{service}: '{project_path}' does not name a repository"
        )));
    };
    let (owner_q, repo_q) = (url_encode_component(owner), url_encode_component(repo));
    let host_port = host_port_of(&api.web_base);
    let had_token = api.is_signed_in();
    let mut signed = api.clone();
    // A token the server refuses is dropped for the rest: a public repository still answers.
    let mut ask = |url: &str| -> Result<(Vec<u8>, u16, String), CiError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(CiError::Failed("Stopped".to_string()));
        }
        let send = |api: &HostingApi| api.get_answer(url).map_err(|e| CiError::Failed(e.message));
        let answer = send(&signed)?;
        if signed.is_signed_in() && answer.1 == 401 {
            signed = signed.without_credential();
            return send(&signed);
        }
        Ok(answer)
    };
    let refused = |answer: &(Vec<u8>, u16, String)| {
        answer.1 >= 300 || answer.1 == 203 || is_html_response(&answer.0)
    };

    // Data Center pages go by `start`, on the path asked first.
    let legacy = format!("{}/rest/build-status/1.0/commits/{sha}", api.web_base);
    let builds = format!(
        "{}/rest/api/latest/projects/{owner_q}/repos/{repo_q}/commits/{sha}/builds",
        api.web_base
    );
    let mut server_path = legacy.clone();
    let mut url = if cloud {
        format!("repositories/{owner_q}/{repo_q}/commit/{sha}/statuses?pagelen=100")
    } else {
        format!("{legacy}?limit=100&start=0")
    };
    let mut found = Vec::new();
    let mut truncated = false;
    let mut start = 0u64;
    for page in 0..MAX_CHECK_PAGES {
        let answer = ask(&url)?;
        if refused(&answer) {
            // A server without the older build-status resource: the repository's builds.
            if !cloud
                && page == 0
                && server_path == legacy
                && matches!(answer.1, 404 | 405 | 410)
                && !is_html_response(&answer.0)
            {
                server_path = builds.clone();
                url = format!("{builds}?limit=100&start=0");
                continue;
            }
            return Err(answer_error(
                service, &host_port, answer.1, &answer.2, &answer.0, had_token,
            ));
        }
        let value: serde_json::Value = serde_json::from_slice(&answer.0).map_err(|e| {
            CiError::Failed(format!("Could not read {service}'s build statuses: {e}"))
        })?;
        found.extend(crate::hosting::listed(&value).iter().map(bitbucket_check));
        let next = if cloud {
            // Followed, with the token, only on the API it came from.
            value
                .get("next")
                .and_then(|n| n.as_str())
                .filter(|n| n.starts_with(&format!("{}/", api.api_base)))
                .map(str::to_string)
        } else {
            let last = value
                .get("isLastPage")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            match value.get("nextPageStart").and_then(|v| v.as_u64()) {
                Some(next) if !last && next > start => {
                    start = next;
                    Some(format!("{server_path}?limit=100&start={next}"))
                }
                _ => None,
            }
        };
        match next {
            Some(_) if found.len() >= CHECK_LIMIT || page + 1 == MAX_CHECK_PAGES => {
                truncated = true;
                break;
            }
            Some(next) => url = next,
            None => break,
        }
    }
    if found.len() > CHECK_LIMIT {
        found.truncate(CHECK_LIMIT);
        truncated = true;
    }
    let web = &api.web_base;
    let fallback = if cloud {
        format!("{web}/{owner}/{repo}/commits/{sha}")
    } else {
        let place = match owner.strip_prefix('~') {
            Some(user) => format!("users/{}", url_encode_component(user)),
            None => format!("projects/{owner_q}"),
        };
        format!("{web}/{place}/repos/{repo_q}/commits/{sha}")
    };
    Ok(status_of(found, &host_port, fallback, truncated))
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
pub(crate) fn gh_cli_token(host: &str) -> Option<String> {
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
        // Only the tokens gh keeps for this server: gh answers `--hostname` with
        // GH_ENTERPRISE_TOKEN for any host that is not github.com (and GH_TOKEN for a
        // `*.localhost`), so a remote named `github.example.invalid` would get it. The
        // environment's tokens reach a server through `get_saved_forge_token`, by its rules.
        for variable in [
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "GH_ENTERPRISE_TOKEN",
            "GITHUB_ENTERPRISE_TOKEN",
            "GH_HOST",
        ] {
            cmd.env_remove(variable);
        }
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
        // Not over plain http: the CLI's token is for the server's https address.
        ForgeProvider::GitHub if normalize_forge_endpoint(&info.host, "").0 == "https" => {
            gh_cli_token(&info.host)
        }
        _ => None,
    })
}

/// What [`CiCache`] keeps at most, in bytes of the statuses' text: a few thousand commits.
pub const CI_CACHE_BYTES: usize = 2 << 20;
/// How many commits are read without a token per hour on GitHub, which allows 60 requests an
/// hour without one (two per commit).
pub const UNAUTHENTICATED_READS_PER_HOUR: usize = 25;
/// How many commits are read without a token per hour on Bitbucket Cloud, which allows 60
/// requests an hour from an address without one (one per commit, and room for the pull request
/// list).
pub const BITBUCKET_UNAUTHENTICATED_READS_PER_HOUR: usize = 50;

/// How many commits an hour CI status reads on `provider` without a token, when the service
/// limits requests without one: GitHub, Bitbucket Cloud. `None`: no limit but the service's,
/// which a rate-limit answer says.
pub fn unauthenticated_reads_per_hour(provider: ForgeProvider) -> Option<usize> {
    match provider {
        ForgeProvider::GitHub => Some(UNAUTHENTICATED_READS_PER_HOUR),
        ForgeProvider::Bitbucket => Some(BITBUCKET_UNAUTHENTICATED_READS_PER_HOUR),
        _ => None,
    }
}
/// A commit seen running and then finished is read once more after this pause: a CI in stages
/// may add its checks after the first ones ended (a GitHub workflow started by another one's
/// end, an Azure pipeline started by another, a second CI that reports later).
pub const SETTLE_PAUSE: Duration = Duration::from_secs(3 * 60);
/// A commit a tag was just pushed on is read again after this pause: the tag's own CI (a
/// release workflow) runs on the same commit.
pub const PUSHED_PAUSE: Duration = Duration::from_secs(60);
/// How many times a read asked for (Refresh, a tag pushed, a commit just finished) is tried
/// again when the network fails it, after 4, 8 and 16 minutes, before it is given up.
const ASKED_READ_TRIES: u32 = 3;
/// How long a rate limit stops every request.
pub const RATE_LIMIT_PAUSE: Duration = Duration::from_secs(15 * 60);
/// How long a repository that needs an account stops every request, unless an account is added
/// or the user asks again before.
pub const NEEDS_ACCOUNT_PAUSE: Duration = Duration::from_secs(30 * 60);

/// The pause before reading a commit again after `tries` reads that left it `state`: `None`
/// for a finished status that passed or was skipped, which is read again only when the user
/// asks ([`CiCache::resume`]). A finished status that failed is read again after a pause that
/// grows from 5 minutes to an hour, for a failed job run again on the same commit, but only
/// with a token ([`CiCache::set_signed_in`]): without one the hour's few requests go to the
/// commits not known yet.
pub fn read_again_after(state: Option<&Result<CiStatus, CiError>>, tries: u32) -> Option<Duration> {
    match state {
        Some(Ok(status)) => pause_after(Some(status), false, tries),
        _ => pause_after(None, true, tries),
    }
}

/// [`read_again_after`] for a commit known as `status` (`None`: not known) after a read that
/// `failed` or not. A failed read of a finished status keeps that status's own pace: a passed
/// commit read again on request is not read again by itself because the network failed.
fn pause_after(status: Option<&CiStatus>, failed: bool, tries: u32) -> Option<Duration> {
    let grow = |first: u64, most: u64| {
        Duration::from_secs(first.saturating_mul(1u64 << tries.min(10)).min(most))
    };
    match status {
        Some(status) if status.is_final() => {
            (status.state == Some(CiState::Failure)).then(|| grow(5 * 60, 60 * 60))
        }
        _ if failed => Some(grow(120, 30 * 60)),
        Some(status) if status.state.is_some() => Some(grow(15, 5 * 60)),
        // No check yet: a CI may start on it shortly after a push.
        _ => Some(grow(60, 30 * 60)),
    }
}

#[derive(Debug, Clone)]
struct CiEntry {
    status: Option<Arc<CiStatus>>,
    /// When to read it again; `None` never, unless the user asks.
    next: Option<Instant>,
    tries: u32,
    read_at: Instant,
    bytes: usize,
    /// Read once more at `next` even if finished: the user asked ([`CiCache::resume`]), a tag
    /// was pushed on it ([`CiCache::pushed`]), or it has just finished and more checks may
    /// follow ([`SETTLE_PAUSE`]).
    asked: bool,
}

impl CiEntry {
    /// Whether it is read again at `next` without the user asking: a finished failure only
    /// with a token.
    fn reads_alone(&self, signed_in: bool) -> bool {
        self.asked
            || signed_in
            || !self
                .status
                .as_ref()
                .is_some_and(|s| s.is_final() && s.state == Some(CiState::Failure))
    }
}

/// The statuses of a repository left, kept for the way back to its tab.
#[derive(Debug)]
struct Kept {
    root: String,
    entries: HashMap<String, CiEntry>,
    bytes: usize,
    signed_in: bool,
}

/// The CI statuses of one repository's commits, by commit id, with when to read each again.
/// Bounded by [`CI_CACHE_BYTES`] (the oldest read go first). When the repository changes
/// ([`CiCache::set_root`]) the statuses of the one left are kept aside for the way back, for the
/// last [`OTHER_REPOSITORIES_KEPT`]; its owner clears it when CI status is turned off.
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
    /// The last reads of this repository carried a token: its failed commits are read again
    /// by themselves.
    signed_in: bool,
    /// The statuses of the repositories left last (most recent first), back when their tab is:
    /// switching tabs does not read every commit in view again.
    others: VecDeque<Kept>,
}

/// How many repositories left keep their statuses ([`CiCache::set_root`]).
const OTHER_REPOSITORIES_KEPT: usize = 3;

impl CiCache {
    /// Keeps the statuses of repository `root`: forgets them all when it is another one.
    /// Returns whether it changed.
    ///
    /// What the service and the network decide stays: the pause after a rate limit and the
    /// hour's budget without a token are the address's, not the repository's, so a tab switch
    /// does not start them again (and hit the limit again). The statuses of the last
    /// repositories left are kept too, and come back with their tab.
    pub fn set_root(&mut self, root: &str) -> bool {
        if self.root == root {
            return false;
        }
        let mut others = std::mem::take(&mut self.others);
        if !self.root.is_empty() {
            others.retain(|kept| kept.root != self.root);
            others.push_front(Kept {
                root: std::mem::take(&mut self.root),
                entries: std::mem::take(&mut self.entries),
                bytes: self.bytes,
                signed_in: self.signed_in,
            });
            others.truncate(OTHER_REPOSITORIES_KEPT);
        }
        let (entries, bytes, signed_in) = match others
            .iter()
            .position(|kept| kept.root == root)
            .and_then(|at| others.remove(at))
        {
            Some(kept) => (kept.entries, kept.bytes, kept.signed_in),
            None => (HashMap::new(), 0, false),
        };
        // A rate limit is the address's: it holds for the next repository too. Another pause
        // (no account for that server) is that service's, not the next one's.
        let rate_limited = matches!(self.problem, Some(CiError::RateLimited(_)));
        *self = CiCache {
            root: root.to_string(),
            entries,
            bytes,
            paused_until: self.paused_until.filter(|_| rate_limited),
            problem: if rate_limited {
                self.problem.take()
            } else {
                None
            },
            budget_per_hour: self.budget_per_hour,
            recent_reads: std::mem::take(&mut self.recent_reads),
            version: self.version.wrapping_add(1),
            signed_in,
            others,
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

    /// Whether the last reads carried a token: only then is a failed commit read again by
    /// itself ([`read_again_after`]).
    pub fn set_signed_in(&mut self, signed_in: bool) {
        self.signed_in = signed_in;
    }

    /// When `sha`, if it is among the commits wanted, is to be read: now when it is not known,
    /// `None` when not until the user asks.
    fn read_at(&self, sha: &str, now: Instant) -> Option<Instant> {
        match self.entries.get(sha) {
            None => Some(now),
            Some(entry) => entry.next.filter(|_| entry.reads_alone(self.signed_in)),
        }
    }

    /// Of `wanted`, in their order, the commits to read now: never read, or due again; at most
    /// `limit`, fewer when the hour's budget is nearly spent, none while requests are stopped.
    pub fn due<'a>(
        &mut self,
        wanted: impl IntoIterator<Item = &'a String>,
        now: Instant,
        limit: usize,
    ) -> Vec<String> {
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
            let due = self.read_at(sha, now).is_some_and(|at| now >= at);
            if due && !out.contains(sha) {
                out.push(sha.clone());
            }
        }
        out
    }

    /// The first moment [`CiCache::due`] gives one of `wanted`, after a pause and within the
    /// hour's budget; `None` when none of them is read again until the user asks. The app
    /// comes back then, without asking every few seconds.
    pub fn next_read<'a>(
        &self,
        wanted: impl IntoIterator<Item = &'a String>,
        now: Instant,
    ) -> Option<Instant> {
        let mut first = wanted
            .into_iter()
            .filter_map(|sha| self.read_at(sha, now))
            .min()?;
        if let Some(until) = self.paused_until.filter(|until| now < *until) {
            first = first.max(until);
        }
        if let Some(budget) = self.budget_per_hour {
            let reads = self.recent_reads.len();
            if reads >= budget {
                // Which read has to leave the hour for one more.
                let freed = self.recent_reads.get(reads - budget)?;
                first = first.max(*freed + Duration::from_secs(3600));
            }
        }
        Some(first)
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
        // A read the user asked for starts the pace again: a failed commit asked for is read
        // again by itself after the first pause, not a longer one.
        // A read asked for that fails counts its tries, so its pause grows as any failed read's.
        let tries = match &previous {
            Some(p) if p.asked && result.is_err() => p.tries.saturating_add(1),
            Some(p) if !p.asked && (same_state || result.is_err()) => p.tries.saturating_add(1),
            _ => 0,
        };
        let failed = result.is_err();
        // Seen running (or without checks yet) and now finished: once more after a pause.
        let just_finished = result.as_ref().is_ok_and(CiStatus::is_final)
            && previous
                .as_ref()
                .and_then(|p| p.status.as_ref())
                .is_some_and(|s| !s.is_final());
        let was_asked = previous.as_ref().is_some_and(|p| p.asked);
        // Asked for while this read ran (a tag pushed a moment ago): still to come.
        let asked_later = previous
            .as_ref()
            .filter(|p| p.asked)
            .and_then(|p| p.next)
            .filter(|at| *at > now);
        let status = match result {
            Ok(status) => Some(Arc::new(status)),
            Err(_) => previous.and_then(|p| p.status),
        };
        let (next, asked) = if just_finished {
            (Some(now + SETTLE_PAUSE), true)
        } else if was_asked && failed && tries <= ASKED_READ_TRIES {
            // A read asked for that the network failed is tried again, as a failed read is,
            // a few times: then the commit keeps its own pace (none for a passed one).
            (
                pause_after(None, true, tries).map(|after| now + after),
                true,
            )
        } else {
            let after = pause_after(status.as_deref(), failed, tries);
            (after.map(|after| now + after), false)
        };
        let (next, asked) = match asked_later {
            Some(at) => (Some(next.map_or(at, |next| next.min(at))), true),
            None => (next, asked),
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
                asked,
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

    /// Asked again by the user (or an account was added or changed): lifts a pause, reads
    /// again every commit whose status can still change and every commit of `in_view` (the
    /// ones the views draw now), finished too: a failed job run again on the same commit, a
    /// check added after the others ended. A finished commit out of view keeps its pace.
    ///
    /// The reads of the last hour still count, but the next batch runs whatever the budget, to
    /// learn whether a token signs it now: the budget it brings back applies after it.
    pub fn resume<'a>(&mut self, in_view: impl IntoIterator<Item = &'a String>, now: Instant) {
        self.paused_until = None;
        self.problem = None;
        self.budget_per_hour = None;
        self.version = self.version.wrapping_add(1);
        for entry in self.entries.values_mut() {
            let can_change = entry.status.as_ref().is_none_or(|s| !s.is_final());
            if entry.next.is_some() && can_change {
                entry.next = Some(now);
                entry.tries = 0;
            }
        }
        self.ask_again(in_view, now);
    }

    /// A tag was pushed on each of `shas`: its CI (a release workflow) runs on that commit, so a
    /// finished one is read again after [`PUSHED_PAUSE`], then followed while it runs, when on
    /// screen. A commit not read yet is read when drawn, as always.
    pub fn pushed<'a>(&mut self, shas: impl IntoIterator<Item = &'a String>, now: Instant) {
        for sha in shas {
            if let Some(entry) = self.entries.get_mut(sha) {
                // Not now: the tag's CI may not have started yet. Sooner only when the commit
                // is already due by itself in less than that (a running one).
                let at = now + PUSHED_PAUSE;
                let sooner = entry
                    .next
                    .filter(|next| *next > now && *next < at)
                    .filter(|_| entry.reads_alone(self.signed_in));
                entry.next = Some(sooner.unwrap_or(at));
                entry.tries = 0;
                entry.asked = true;
                self.version = self.version.wrapping_add(1);
            }
        }
    }

    /// Reads again the commits of `in_view` now, finished ones too (asked by the user), and
    /// starts their pace again from the first pause.
    pub fn ask_again<'a>(&mut self, in_view: impl IntoIterator<Item = &'a String>, now: Instant) {
        for sha in in_view {
            if let Some(entry) = self.entries.get_mut(sha) {
                entry.next = Some(now);
                entry.tries = 0;
                entry.asked = true;
            }
        }
    }
}

#[cfg(test)]
mod tests;
