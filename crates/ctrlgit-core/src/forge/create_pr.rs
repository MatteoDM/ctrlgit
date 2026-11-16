//! Creating a pull request (a merge request on GitLab) through the service's REST API, with the
//! account of *Settings → Cloud & Forge Integrations*, on GitHub and GitHub Enterprise, GitLab
//! and GitLab Self-Managed, Azure DevOps and Azure DevOps Server, Bitbucket Cloud and Bitbucket
//! Data Center. No `gh` or `glab`: one way for every service, with the same errors.
//!
//! Requests are signed as the pull request list and the CI status sign theirs
//! ([`PullRequestAccess::for_remote`]) and go through [`HostingApi`], so the token reaches curl
//! on its standard input, never on its command line. Nothing here runs on the UI thread.
//!
//! What a service refuses is said in words a user can act on ([`CreatePullRequestError`]); a
//! pull request already open for the same branches is not an error: it is returned, as GitHub's
//! and GitLab's pages lead to the existing one.

use crate::forge::{
    ForgeProvider, ForgeRemoteInfo, normalize_forge_endpoint, parse_azure_devops_coords,
    url_encode_component,
};
use crate::hosting::{Credential, HostingApi, HostingKind, text_at};
use serde_json::{Value, json};

/// What a new pull request says and joins.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NewPullRequest {
    pub title: String,
    pub body: String,
    /// The branch with the changes, as the server names it (no remote, no `refs/heads/`).
    pub head: String,
    /// The branch it goes into, on the target repository.
    pub base: String,
    pub draft: bool,
    /// The repository `head` is in when it is not the target one (a fork), as the service
    /// names it: `owner/repo` (GitHub), `group/sub/project` (GitLab), `workspace/repo`
    /// (Bitbucket Cloud), `PROJ/repo` or `~user/repo` (Bitbucket Data Center). Empty for a
    /// branch of the target repository.
    pub head_repo: String,
}

/// A pull request the service has: the one just created, or the one already open for the same
/// branches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedPullRequest {
    /// GitHub's and Bitbucket's number, GitLab's `!iid`, Azure's id.
    pub number: u64,
    /// Its web page.
    pub url: String,
    /// What the service says: a server that does not know drafts (Bitbucket Data Center before
    /// 8.18) makes a ready one.
    pub draft: bool,
    /// It was already open for these branches: nothing was created.
    pub already_open: bool,
}

/// Why a pull request was not created, in a sentence to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreatePullRequestError {
    /// No token for the server, or one it refused: an account must be added or fixed in
    /// *Settings → Cloud & Forge Integrations*.
    NeedsAccount(String),
    /// The token may read but not create pull requests (a scope or a permission it lacks): said
    /// before sending when its scopes tell.
    NoPermission(String),
    /// A branch the server does not have: the head must be published first.
    BranchNotOnServer(String),
    /// Nothing to propose: the same branch on both sides, or no commit the base lacks.
    NothingToPropose(String),
    /// Anything else the service or the network answered.
    Failed(String),
}

impl CreatePullRequestError {
    pub fn message(&self) -> &str {
        match self {
            CreatePullRequestError::NeedsAccount(m)
            | CreatePullRequestError::NoPermission(m)
            | CreatePullRequestError::BranchNotOnServer(m)
            | CreatePullRequestError::NothingToPropose(m)
            | CreatePullRequestError::Failed(m) => m,
        }
    }
}

impl std::fmt::Display for CreatePullRequestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl From<CreatePullRequestError> for String {
    fn from(error: CreatePullRequestError) -> Self {
        error.message().to_string()
    }
}

/// Azure DevOps refuses a description longer than this (in characters).
pub const AZURE_DESCRIPTION_LIMIT: usize = 4000;

/// How the requests to one repository's server are signed.
#[derive(Debug, Clone)]
pub struct PullRequestAccess {
    pub api: HostingApi,
    /// The token is Git Credential Manager's (an OAuth sign-in), whose scopes are fixed by GCM.
    pub credential_manager: bool,
}

impl PullRequestAccess {
    /// What answers for the server of `info`, as the pull request list and the CI status use
    /// it: the account of Settings (its token, or Git Credential Manager's without opening a
    /// window), the provider's environment variable, the password CtrlGit saved for the
    /// server's HTTPS remotes. Reads the settings and the keychain: never on the UI thread.
    pub fn for_remote(info: &ForgeRemoteInfo) -> Self {
        let cfg = crate::config::load_config();
        let credential_manager = cfg
            .integrations
            .credential_manager_account(&info.host)
            .is_some();
        let api = if info.provider.is_bitbucket() {
            crate::forge::bitbucket_api(info)
        } else {
            let kind = hosting_kind(info);
            let token =
                crate::forge::get_saved_forge_token(info.provider, &info.host).unwrap_or_default();
            HostingApi::new(kind, &info.host, Credential::for_token(kind, "", &token))
        };
        Self {
            api,
            credential_manager,
        }
    }

    /// `api` with what is known of its token: for a test's server.
    pub fn new(api: HostingApi, credential_manager: bool) -> Self {
        Self {
            api,
            credential_manager,
        }
    }
}

/// The service of the server of `info`, in the cloud or on a server of its own.
pub fn hosting_kind(info: &ForgeRemoteInfo) -> HostingKind {
    let name = crate::config::forge_host_name(&info.host);
    match info.provider {
        ForgeProvider::GitHub if name == "github.com" => HostingKind::GitHub,
        ForgeProvider::GitHub => HostingKind::GitHubEnterprise,
        ForgeProvider::GitLab if name == "gitlab.com" => HostingKind::GitLab,
        ForgeProvider::GitLab => HostingKind::GitLabSelfManaged,
        ForgeProvider::AzureDevOps
            if name == "dev.azure.com" || name.ends_with(".visualstudio.com") =>
        {
            HostingKind::AzureDevOps
        }
        ForgeProvider::AzureDevOps => HostingKind::AzureDevOpsServer,
        ForgeProvider::Bitbucket => HostingKind::Bitbucket,
        // Data Center, and nothing (which no caller passes).
        _ => HostingKind::BitbucketDataCenter,
    }
}

/// The server's address as the user knows it: `git.corp/bitbucket`.
fn server_name(api: &HostingApi) -> &str {
    api.web_base
        .split_once("://")
        .map_or(api.web_base.as_str(), |(_, rest)| rest)
}

fn needs_account(api: &HostingApi) -> CreatePullRequestError {
    let item = if api.kind.family() == HostingKind::GitLab {
        "a merge request"
    } else {
        "a pull request"
    };
    CreatePullRequestError::NeedsAccount(format!(
        "{}: creating {item} needs an account. Add one for {} in Settings → Cloud & Forge Integrations.",
        api.kind.label(),
        server_name(api)
    ))
}

/// What the token of each service needs to create a pull request.
fn write_scope(kind: HostingKind) -> &'static str {
    match kind.family() {
        HostingKind::GitHub => {
            "a classic token needs the 'repo' scope ('public_repo' for a public repository), a fine-grained one 'Pull requests: Read and write'"
        }
        HostingKind::GitLab => {
            "the token needs the 'api' scope and at least the Developer role (Reporter for a merge request from a fork)"
        }
        HostingKind::AzureDevOps => "the token needs the 'Code (Read & write)' scope",
        _ if kind == HostingKind::Bitbucket => {
            "an API token needs the 'read:pullrequest:bitbucket' and 'write:pullrequest:bitbucket' scopes"
        }
        _ => "the token needs the Repository read permission",
    }
}

/// What is known before sending to stop a pull request from being created: no token, or a
/// token whose scopes can't create one. On GitLab a personal token's scopes are read from the
/// server (`GET /personal_access_tokens/self`, GitLab 15.5 and later); Git Credential Manager's
/// GitLab token never has `api`. Other services don't tell a token's scopes before it is used:
/// their refusal is explained after.
pub fn known_problem(access: &PullRequestAccess) -> Option<CreatePullRequestError> {
    let api = &access.api;
    if !api.is_signed_in() {
        return Some(needs_account(api));
    }
    if api.kind.family() != HostingKind::GitLab {
        return None;
    }
    if access.credential_manager {
        return Some(CreatePullRequestError::NoPermission(format!(
            "{}: the sign-in of Git Credential Manager can clone and push but not create merge requests: its token has only the 'read_repository' and 'write_repository' scopes. Add a personal access token with the 'api' scope for {} in Settings → Cloud & Forge Integrations.",
            api.kind.label(),
            server_name(api)
        )));
    }
    let (body, status, _) = api.get_answer("personal_access_tokens/self").ok()?;
    if status != 200 {
        // An older server, or an OAuth token: nothing known.
        return None;
    }
    let answer: Value = serde_json::from_slice(&body).ok()?;
    let scopes: Vec<&str> = answer
        .get("scopes")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if scopes.contains(&"api") {
        return None;
    }
    Some(CreatePullRequestError::NoPermission(format!(
        "{}: the token has the scopes {}, and creating a merge request needs 'api'. Create a token with the 'api' scope and put it in the account for {} in Settings → Cloud & Forge Integrations.",
        api.kind.label(),
        if scopes.is_empty() {
            "(none)".to_string()
        } else {
            scopes.join(", ")
        },
        server_name(api)
    )))
}

/// Creates the pull request `request` on the repository of `info` (its target), signed with
/// `access`. A pull request already open for the same branches is returned with
/// [`CreatedPullRequest::already_open`]. What is known before sending ([`known_problem`], the
/// same branch on both sides, a description Azure DevOps would refuse) is said without sending
/// anything.
pub fn create_pull_request(
    access: &PullRequestAccess,
    info: &ForgeRemoteInfo,
    request: &NewPullRequest,
) -> Result<CreatedPullRequest, CreatePullRequestError> {
    let api = &access.api;
    let service = api.kind.label();
    let head = request.head.trim();
    let base = request.base.trim();
    if head.is_empty() || base.is_empty() {
        return Err(CreatePullRequestError::Failed(format!(
            "{service}: choose the branch to propose and the one it goes into"
        )));
    }
    if request.title.trim().is_empty() {
        return Err(CreatePullRequestError::Failed(format!(
            "{service}: a pull request needs a title"
        )));
    }
    let head_repo = request.head_repo.trim().trim_matches('/');
    let from_fork = !head_repo.is_empty() && !head_repo.eq_ignore_ascii_case(&info.project_path);
    if !from_fork && head == base {
        return Err(CreatePullRequestError::NothingToPropose(format!(
            "{service}: '{head}' can't be proposed into itself: choose another base branch"
        )));
    }
    if let Some(problem) = known_problem(access) {
        return Err(problem);
    }
    let request = NewPullRequest {
        head: head.to_string(),
        base: base.to_string(),
        head_repo: if from_fork {
            head_repo.to_string()
        } else {
            String::new()
        },
        ..request.clone()
    };
    match api.kind.family() {
        HostingKind::GitHub => github(api, &info.project_path, &request),
        HostingKind::GitLab => gitlab(api, &info.project_path, &request),
        HostingKind::AzureDevOps => azure(api, info, &request),
        _ if api.kind == HostingKind::Bitbucket => {
            bitbucket_cloud(api, &info.project_path, &request)
        }
        _ => bitbucket_data_center(api, &info.project_path, &request),
    }
}

/// Every message an error answer carries: its `message` (a text, or GitLab's list) and those of
/// GitHub's `errors`, Bitbucket Cloud's `error.message` and `error.fields`, Data Center's
/// `errors[].message`.
fn messages(body: &[u8]) -> Vec<String> {
    let Ok(answer) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut take = |value: &Value| match value {
        Value::String(text) if !text.trim().is_empty() => out.push(text.trim().to_string()),
        Value::Array(items) => {
            for item in items {
                match item {
                    Value::String(text) => out.push(text.trim().to_string()),
                    Value::Object(_) => {
                        let text = text_at(item, &["message"]);
                        if !text.is_empty() {
                            out.push(text);
                        }
                    }
                    _ => {}
                }
            }
        }
        Value::Object(fields) => {
            for value in fields.values() {
                match value {
                    Value::String(text) => out.push(text.trim().to_string()),
                    Value::Array(items) => out.extend(
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .map(|t| t.trim().to_string()),
                    ),
                    _ => {}
                }
            }
        }
        _ => {}
    };
    for key in ["message", "errors"] {
        if let Some(value) = answer.get(key) {
            take(value);
        }
    }
    match answer.get("error") {
        // Bitbucket Cloud: `{"error": {"message": …, "fields": {"source": […]}}}`.
        Some(error @ Value::Object(_)) => {
            if let Some(message) = error.get("message") {
                take(message);
            }
            if let Some(fields) = error.get("fields") {
                take(fields);
            }
        }
        Some(error) => take(error),
        None => {}
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|m| seen.insert(m.clone()));
    out
}

fn mentions(messages: &[String], words: &[&str]) -> bool {
    messages.iter().any(|m| {
        let m = m.to_lowercase();
        words.iter().all(|w| m.contains(w))
    })
}

/// The answer to a refused creation that no service-specific case explained.
fn refused(api: &HostingApi, status: u16, url: &str, body: &[u8]) -> CreatePullRequestError {
    // The address the error names is one the user can check: whole, not a path of the API.
    let url = if url.contains("://") {
        url.to_string()
    } else {
        format!(
            "{}/{}",
            api.api_base.trim_end_matches('/'),
            url.trim_start_matches('/')
        )
    };
    let error = api.http_error(status, &url, body);
    let message = error.message;
    if error.status.is_some_and(|s| s == 401 || s == 203) {
        return CreatePullRequestError::NeedsAccount(format!(
            "{message} Fix the account for {} in Settings → Cloud & Forge Integrations.",
            server_name(api)
        ));
    }
    if status == 403 {
        return CreatePullRequestError::NoPermission(format!(
            "{message} To create pull requests {}.",
            write_scope(api.kind)
        ));
    }
    if status == 404 && api.kind.family() == HostingKind::GitHub {
        // GitHub answers 404 for a repository the token can't see.
        return CreatePullRequestError::Failed(format!(
            "{message} GitHub also answers so when the token can't see the repository: {}.",
            write_scope(api.kind)
        ));
    }
    CreatePullRequestError::Failed(message)
}

fn not_on_server(service: &str, branch: &str) -> CreatePullRequestError {
    CreatePullRequestError::BranchNotOnServer(format!(
        "{service}: the branch '{branch}' is not on the server. Publish it first."
    ))
}

fn no_commits(service: &str, head: &str, base: &str) -> CreatePullRequestError {
    CreatePullRequestError::NothingToPropose(format!(
        "{service}: '{head}' has no commits that '{base}' lacks: there is nothing to propose."
    ))
}

fn json_answer(api: &HostingApi, body: &[u8]) -> Result<Value, CreatePullRequestError> {
    serde_json::from_slice(body).map_err(|e| {
        CreatePullRequestError::Failed(format!(
            "{}: the answer could not be read ({e})",
            api.kind.label()
        ))
    })
}

fn post(
    api: &HostingApi,
    url: &str,
    body: &Value,
) -> Result<(u16, Vec<u8>), CreatePullRequestError> {
    api.post_json(url, body)
        .map_err(|e| CreatePullRequestError::Failed(e.message))
}

/// A request the service carried out: 2xx with data, not a sign-in page.
fn succeeded(status: u16, body: &[u8]) -> bool {
    (200..300).contains(&status) && status != 203 && !crate::forge::is_html_response(body)
}

/// A `GET` whose failure is said as a creation's failure.
fn get(api: &HostingApi, url: &str) -> Result<Value, CreatePullRequestError> {
    let (body, status, effective) = api
        .get_answer(url)
        .map_err(|e| CreatePullRequestError::Failed(e.message))?;
    if status >= 400 || status == 203 || crate::forge::is_html_response(&body) {
        return Err(refused(api, status, &effective, &body));
    }
    json_answer(api, &body)
}

/// A web page from the service: shown and opened, so only an `http(s)` address.
fn web_url(url: String) -> String {
    if crate::forge::is_web_url(&url) {
        url
    } else {
        String::new()
    }
}

// --- GitHub -------------------------------------------------------------------------------

fn github_created(pr: &Value, already_open: bool) -> Option<CreatedPullRequest> {
    Some(CreatedPullRequest {
        number: pr.get("number")?.as_u64()?,
        url: web_url(text_at(pr, &["html_url"])),
        draft: pr.get("draft").and_then(Value::as_bool).unwrap_or(false),
        already_open,
    })
}

fn github(
    api: &HostingApi,
    project: &str,
    request: &NewPullRequest,
) -> Result<CreatedPullRequest, CreatePullRequestError> {
    let service = api.kind.label();
    let owner = |repo: &str| repo.split('/').next().unwrap_or_default().to_string();
    let head_owner = if request.head_repo.is_empty() {
        owner(project)
    } else {
        owner(&request.head_repo)
    };
    // From a fork the head is `owner:branch`.
    let head = if request.head_repo.is_empty() {
        request.head.clone()
    } else {
        format!("{head_owner}:{}", request.head)
    };
    let mut body = json!({
        "title": request.title.trim(),
        "body": request.body,
        "head": head,
        "base": request.base,
    });
    if request.draft {
        body["draft"] = json!(true);
    }
    let url = format!("repos/{project}/pulls");
    let (status, answer) = post(api, &url, &body)?;
    if succeeded(status, &answer) {
        let pr = json_answer(api, &answer)?;
        return github_created(&pr, false).ok_or_else(|| {
            CreatePullRequestError::Failed(format!("{service}: the answer has no pull request"))
        });
    }
    if status == 422 {
        let said = messages(&answer);
        if mentions(&said, &["already exists"]) {
            let query = format!(
                "repos/{project}/pulls?state=open&head={}&base={}",
                url_encode_component(&format!("{head_owner}:{}", request.head)),
                url_encode_component(&request.base)
            );
            let open = get(api, &query)?;
            if let Some(pr) = open
                .as_array()
                .and_then(|list| list.first())
                .and_then(|pr| github_created(pr, true))
            {
                return Ok(pr);
            }
        }
        if mentions(&said, &["no commits between"]) {
            return Err(no_commits(service, &request.head, &request.base));
        }
        // `{"resource":"PullRequest","field":"head","code":"invalid"}`
        let invalid = |field: &str| {
            serde_json::from_slice::<Value>(&answer)
                .ok()
                .and_then(|a| a.get("errors").and_then(Value::as_array).cloned())
                .unwrap_or_default()
                .iter()
                .any(|e| text_at(e, &["field"]) == field && text_at(e, &["code"]) == "invalid")
        };
        if invalid("head") {
            return Err(not_on_server(service, &request.head));
        }
        if invalid("base") {
            return Err(not_on_server(service, &request.base));
        }
        if !said.is_empty() {
            return Err(CreatePullRequestError::Failed(format!(
                "{service}: {} (HTTP 422)",
                said.join("; ")
            )));
        }
    }
    Err(refused(api, status, &url, &answer))
}

// --- GitLab -------------------------------------------------------------------------------

/// GitLab's drafts are a title that starts with `Draft:` (or `[Draft]`, `(Draft)`).
fn gitlab_title(title: &str, draft: bool) -> String {
    let title = title.trim();
    let lower = title.to_ascii_lowercase();
    let marked = ["draft:", "[draft]", "(draft)"]
        .iter()
        .any(|m| lower.starts_with(m));
    if draft && !marked {
        format!("Draft: {title}")
    } else {
        title.to_string()
    }
}

fn gitlab_created(mr: &Value, already_open: bool) -> Option<CreatedPullRequest> {
    Some(CreatedPullRequest {
        number: mr.get("iid")?.as_u64()?,
        url: web_url(text_at(mr, &["web_url"])),
        draft: mr
            .get("draft")
            .or_else(|| mr.get("work_in_progress"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        already_open,
    })
}

fn gitlab(
    api: &HostingApi,
    project: &str,
    request: &NewPullRequest,
) -> Result<CreatedPullRequest, CreatePullRequestError> {
    let service = api.kind.label();
    let target = url_encode_component(project);
    let mut body = json!({
        "source_branch": request.head,
        "target_branch": request.base,
        "title": gitlab_title(&request.title, request.draft),
        "description": request.body,
    });
    // From a fork the merge request is created on the fork, naming the target project by id.
    let source = if request.head_repo.is_empty() {
        target.clone()
    } else {
        let target_project = get(api, &format!("projects/{target}"))?;
        let id = target_project
            .get("id")
            .and_then(Value::as_u64)
            .ok_or_else(|| {
                CreatePullRequestError::Failed(format!(
                    "{service}: the project {project} has no id"
                ))
            })?;
        body["target_project_id"] = json!(id);
        url_encode_component(&request.head_repo)
    };
    let url = format!("projects/{source}/merge_requests");
    let (status, answer) = post(api, &url, &body)?;
    if succeeded(status, &answer) {
        let mr = json_answer(api, &answer)?;
        return gitlab_created(&mr, false).ok_or_else(|| {
            CreatePullRequestError::Failed(format!("{service}: the answer has no merge request"))
        });
    }
    let said = messages(&answer);
    if status == 409 || mentions(&said, &["already exists"]) {
        // "Another open merge request already exists for this source branch: !12"
        let iid = said.iter().find_map(|m| {
            let at = m.rfind('!')?;
            let digits: String = m[at + 1..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse::<u64>().ok()
        });
        // The `!12` is the merge request's number in the target project, where it lives even
        // when it comes from a fork.
        let found = match iid {
            Some(iid) => get(api, &format!("projects/{target}/merge_requests/{iid}"))
                .ok()
                .and_then(|mr| gitlab_created(&mr, true)),
            None => None,
        };
        let found = match found {
            Some(found) => Some(found),
            None => {
                // Other forks have branches of the same name (`patch-1`): only the one from
                // this source project is this merge request.
                let source_id = if request.head_repo.is_empty() {
                    None
                } else {
                    get(api, &format!("projects/{source}"))?
                        .get("id")
                        .and_then(Value::as_u64)
                };
                get(
                    api,
                    &format!(
                        "projects/{target}/merge_requests?state=opened&source_branch={}&target_branch={}",
                        url_encode_component(&request.head),
                        url_encode_component(&request.base)
                    ),
                )?
                .as_array()
                .and_then(|list| {
                    list.iter().find(|mr| {
                        let from = mr.get("source_project_id").and_then(Value::as_u64);
                        match source_id {
                            Some(id) => from == Some(id),
                            None => from == mr.get("target_project_id").and_then(Value::as_u64),
                        }
                    })
                })
                .and_then(|mr| gitlab_created(mr, true))
            }
        };
        if let Some(found) = found {
            return Ok(found);
        }
    }
    if matches!(status, 400 | 404 | 422) {
        if mentions(&said, &["source branch", "not exist"])
            || mentions(&said, &["source_branch", "not exist"])
        {
            return Err(not_on_server(service, &request.head));
        }
        if mentions(&said, &["target branch", "not exist"])
            || mentions(&said, &["target_branch", "not exist"])
        {
            return Err(not_on_server(service, &request.base));
        }
        if mentions(&said, &["same project/branch"]) {
            return Err(CreatePullRequestError::NothingToPropose(format!(
                "{service}: '{}' can't be proposed into itself: choose another target branch",
                request.head
            )));
        }
        if status != 404 && !said.is_empty() {
            return Err(CreatePullRequestError::Failed(format!(
                "{service}: {} (HTTP {status})",
                said.join("; ")
            )));
        }
    }
    Err(refused(api, status, &url, &answer))
}

// --- Azure DevOps -------------------------------------------------------------------------

/// `scheme://host:port` of `url`, without its path.
fn origin(url: &str) -> &str {
    let after_scheme = url.find("://").map_or(0, |at| at + 3);
    match url[after_scheme..].find('/') {
        Some(at) => &url[..after_scheme + at],
        None => url,
    }
}

fn azure(
    api: &HostingApi,
    info: &ForgeRemoteInfo,
    request: &NewPullRequest,
) -> Result<CreatedPullRequest, CreatePullRequestError> {
    let service = api.kind.label();
    if !request.head_repo.is_empty() {
        return Err(CreatePullRequestError::Failed(format!(
            "{service}: CtrlGit does not create pull requests from a fork yet. Use Open on Web to create it on the service's page."
        )));
    }
    let length = request.body.chars().count();
    if length > AZURE_DESCRIPTION_LIMIT {
        return Err(CreatePullRequestError::Failed(format!(
            "{service}: the description has {length} characters, and Azure DevOps takes at most {AZURE_DESCRIPTION_LIMIT}. Shorten it."
        )));
    }
    let Some((org, project, repo)) = parse_azure_devops_coords(&info.project_path) else {
        return Err(CreatePullRequestError::Failed(format!(
            "{service}: could not tell the organization and project from the remote"
        )));
    };
    // As the pull request list and the CI status build it: the server, the path the remote's
    // host has (rarely any: Azure's remotes carry the collection in their path), the
    // organization or collection, the project.
    let (_, _, path_prefix, _) = normalize_forge_endpoint(&info.host, "dev.azure.com");
    let prefix = if !path_prefix.is_empty() && !org.starts_with(&path_prefix) {
        format!("{path_prefix}/{org}/{project}")
    } else {
        format!("{org}/{project}")
    };
    let base_url = format!("{}/{prefix}", origin(&api.api_base));
    let repo_path = url_encode_component(&repo);
    let source_ref = format!("refs/heads/{}", request.head);
    let target_ref = format!("refs/heads/{}", request.base);
    let body = json!({
        "sourceRefName": source_ref,
        "targetRefName": target_ref,
        "title": request.title.trim(),
        "description": request.body,
        "isDraft": request.draft,
    });
    let page = |id: u64| format!("{base_url}/_git/{repo}/pullrequest/{id}");
    let created = |pr: &Value, already_open: bool| -> Option<CreatedPullRequest> {
        let id = pr.get("pullRequestId")?.as_u64()?;
        Some(CreatedPullRequest {
            number: id,
            url: page(id),
            draft: pr.get("isDraft").and_then(Value::as_bool).unwrap_or(false),
            already_open,
        })
    };
    let url = format!("{base_url}/_apis/git/repositories/{repo_path}/pullrequests?api-version=6.0");
    let (status, answer) = post(api, &url, &body)?;
    if succeeded(status, &answer) {
        let pr = json_answer(api, &answer)?;
        return created(&pr, false).ok_or_else(|| {
            CreatePullRequestError::Failed(format!("{service}: the answer has no pull request"))
        });
    }
    let said = messages(&answer);
    // TF401179: An active pull request for the source and target branch already exists.
    if status == 409 || mentions(&said, &["tf401179"]) {
        let query = format!(
            "{base_url}/_apis/git/repositories/{repo_path}/pullrequests?searchCriteria.sourceRefName={}&searchCriteria.targetRefName={}&searchCriteria.status=active&api-version=6.0",
            url_encode_component(&source_ref),
            url_encode_component(&target_ref)
        );
        let open = get(api, &query)?;
        if let Some(found) = crate::hosting::listed(&open)
            .first()
            .and_then(|pr| created(pr, true))
        {
            return Ok(found);
        }
    }
    // TF401398: … the source and/or the target branch no longer exists …
    if mentions(&said, &["tf401398"]) || mentions(&said, &["branch", "not exist"]) {
        return Err(CreatePullRequestError::BranchNotOnServer(format!(
            "{service}: the branch '{}' or '{}' is not on the server. Publish it first.",
            request.head, request.base
        )));
    }
    if matches!(status, 400 | 409) && !said.is_empty() {
        return Err(CreatePullRequestError::Failed(format!(
            "{service}: {} (HTTP {status})",
            said.join("; ")
        )));
    }
    Err(refused(api, status, &url, &answer))
}

// --- Bitbucket Cloud ----------------------------------------------------------------------

fn bitbucket_created(pr: &Value, already_open: bool) -> Option<CreatedPullRequest> {
    let item = crate::hosting::cloud_pull_request(pr)?;
    Some(CreatedPullRequest {
        number: item.number,
        url: web_url(item.url),
        draft: item.is_draft,
        already_open,
    })
}

fn bitbucket_cloud(
    api: &HostingApi,
    project: &str,
    request: &NewPullRequest,
) -> Result<CreatedPullRequest, CreatePullRequestError> {
    let service = api.kind.label();
    let Some((workspace, repo)) = project.rsplit_once('/') else {
        return Err(CreatePullRequestError::Failed(format!(
            "{service}: '{project}' does not name a repository"
        )));
    };
    let path = format!(
        "repositories/{}/{}/pullrequests",
        url_encode_component(workspace),
        url_encode_component(repo)
    );
    let source_repo = if request.head_repo.is_empty() {
        project
    } else {
        request.head_repo.as_str()
    };
    // Bitbucket Cloud does not document what it answers for a second pull request of the same
    // branches: the open one is looked for first.
    let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let query = format!(
        "source.branch.name=\"{}\" AND destination.branch.name=\"{}\"",
        quote(&request.head),
        quote(&request.base)
    );
    let lookup = format!(
        "{path}?state=OPEN&pagelen=50&q={}",
        url_encode_component(&query)
    );
    match api.get_answer(&lookup) {
        Ok((body, 200, _)) if !crate::forge::is_html_response(&body) => {
            if let Ok(answer) = serde_json::from_slice::<Value>(&body)
                && let Some(found) = crate::hosting::listed(&answer)
                    .iter()
                    .filter(|pr| {
                        text_at(pr, &["source", "repository", "full_name"])
                            .eq_ignore_ascii_case(source_repo)
                            || text_at(pr, &["source", "repository", "full_name"]).is_empty()
                    })
                    .find_map(|pr| bitbucket_created(pr, true))
            {
                return Ok(found);
            }
        }
        Ok((body, status, effective)) if status == 401 || status == 203 => {
            return Err(refused(api, status, &effective, &body));
        }
        // Not allowed to list (a token without `read:pullrequest`): the creation says why.
        _ => {}
    }
    let mut source = json!({ "branch": { "name": request.head } });
    if !request.head_repo.is_empty() {
        source["repository"] = json!({ "full_name": request.head_repo });
    }
    let mut body = json!({
        "title": request.title.trim(),
        "description": request.body,
        "source": source,
        "destination": { "branch": { "name": request.base } },
    });
    if request.draft {
        body["draft"] = json!(true);
    }
    let (status, answer) = post(api, &path, &body)?;
    if succeeded(status, &answer) {
        let pr = json_answer(api, &answer)?;
        return bitbucket_created(&pr, false).ok_or_else(|| {
            CreatePullRequestError::Failed(format!("{service}: the answer has no pull request"))
        });
    }
    let said = messages(&answer);
    if status == 400 {
        if mentions(&said, &["no changes"]) {
            return Err(no_commits(service, &request.head, &request.base));
        }
        if mentions(&said, &["must be different"]) {
            return Err(CreatePullRequestError::NothingToPropose(format!(
                "{service}: '{}' can't be proposed into itself: choose another destination branch",
                request.head
            )));
        }
        if mentions(&said, &["branch", "not found"]) || mentions(&said, &["branch", "not exist"]) {
            let destination = mentions(&said, &["destination"]);
            return Err(not_on_server(
                service,
                if destination {
                    &request.base
                } else {
                    &request.head
                },
            ));
        }
        if !said.is_empty() {
            return Err(CreatePullRequestError::Failed(format!(
                "{service}: {} (HTTP 400)",
                said.join("; ")
            )));
        }
    }
    Err(refused(api, status, &path, &answer))
}

// --- Bitbucket Data Center ----------------------------------------------------------------

fn data_center_created(pr: &Value, already_open: bool) -> Option<CreatedPullRequest> {
    let item = crate::hosting::server_pull_request(pr)?;
    Some(CreatedPullRequest {
        number: item.number,
        url: web_url(item.url),
        draft: item.is_draft,
        already_open,
    })
}

/// A Data Center repository as a pull request's side names it.
fn data_center_repository(path: &str) -> Option<Value> {
    let (key, slug) = path.trim_matches('/').rsplit_once('/')?;
    Some(json!({ "slug": slug, "project": { "key": key } }))
}

fn bitbucket_data_center(
    api: &HostingApi,
    project: &str,
    request: &NewPullRequest,
) -> Result<CreatedPullRequest, CreatePullRequestError> {
    let service = api.kind.label();
    let (Some((key, slug)), Some(target)) = (
        project.trim_matches('/').rsplit_once('/'),
        data_center_repository(project),
    ) else {
        return Err(CreatePullRequestError::Failed(format!(
            "{service}: '{project}' does not name a repository"
        )));
    };
    let source = if request.head_repo.is_empty() {
        target.clone()
    } else {
        data_center_repository(&request.head_repo).ok_or_else(|| {
            CreatePullRequestError::Failed(format!(
                "{service}: '{}' does not name a repository",
                request.head_repo
            ))
        })?
    };
    let from_ref = format!("refs/heads/{}", request.head);
    let to_ref = format!("refs/heads/{}", request.base);
    let mut body = json!({
        "title": request.title.trim(),
        "description": request.body,
        "fromRef": { "id": from_ref, "repository": source },
        "toRef": { "id": to_ref, "repository": target },
    });
    if request.draft {
        // Data Center 8.18 and later.
        body["draft"] = json!(true);
    }
    let path = format!(
        "projects/{}/repos/{}/pull-requests",
        url_encode_component(key),
        url_encode_component(slug)
    );
    let (status, answer) = post(api, &path, &body)?;
    if succeeded(status, &answer) {
        let pr = json_answer(api, &answer)?;
        return data_center_created(&pr, false).ok_or_else(|| {
            CreatePullRequestError::Failed(format!("{service}: the answer has no pull request"))
        });
    }
    let errors: Vec<Value> = serde_json::from_slice::<Value>(&answer)
        .ok()
        .and_then(|a| a.get("errors").and_then(Value::as_array).cloned())
        .unwrap_or_default();
    let exception = |name: &str| {
        errors
            .iter()
            .any(|e| text_at(e, &["exceptionName"]).contains(name))
    };
    if exception("DuplicatePullRequestException") {
        if let Some(found) = errors
            .iter()
            .filter_map(|e| e.get("existingPullRequest"))
            .find_map(|pr| data_center_created(pr, true))
        {
            return Ok(found);
        }
        let open = get(
            api,
            &format!(
                "{path}?state=OPEN&direction=INCOMING&at={}&limit=50",
                url_encode_component(&to_ref)
            ),
        )?;
        let source_path = if request.head_repo.is_empty() {
            project
        } else {
            request.head_repo.as_str()
        };
        if let Some(found) = crate::hosting::listed(&open)
            .iter()
            .filter(|pr| text_at(pr, &["fromRef", "id"]) == from_ref)
            .filter(|pr| {
                let key = text_at(pr, &["fromRef", "repository", "project", "key"]);
                let slug = text_at(pr, &["fromRef", "repository", "slug"]);
                key.is_empty() || format!("{key}/{slug}").eq_ignore_ascii_case(source_path)
            })
            .find_map(|pr| data_center_created(pr, true))
        {
            return Ok(found);
        }
    }
    if exception("EmptyPullRequestException") {
        return Err(no_commits(service, &request.head, &request.base));
    }
    if exception("InvalidPullRequestTargetException") {
        return Err(CreatePullRequestError::NothingToPropose(format!(
            "{service}: '{}' can't be proposed into itself: choose another target branch",
            request.head
        )));
    }
    let said = messages(&answer);
    if exception("NoSuchBranchException")
        || exception("NoSuchRefException")
        || mentions(&said, &["branch", "does not exist"])
        || mentions(&said, &["ref", "does not exist"])
    {
        let base_named = said
            .iter()
            .any(|m| m.contains(&format!("'{}'", request.base)) || m.contains(&to_ref));
        return Err(not_on_server(
            service,
            if base_named {
                &request.base
            } else {
                &request.head
            },
        ));
    }
    if matches!(status, 400 | 409) && !said.is_empty() {
        return Err(CreatePullRequestError::Failed(format!(
            "{service}: {} (HTTP {status})",
            said.join("; ")
        )));
    }
    Err(refused(api, status, &path, &answer))
}

#[cfg(test)]
#[path = "create_pr_tests.rs"]
mod tests;
