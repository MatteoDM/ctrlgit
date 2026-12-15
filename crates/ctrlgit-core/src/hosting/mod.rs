//! The services that host git repositories — GitHub, GitLab, Bitbucket and Azure DevOps, in the
//! cloud and on a company's own server — through their REST APIs: who an account is, its
//! organizations, groups, workspaces, collections and projects, and the repositories to clone.
//!
//! Every request goes through [`crate::forge::curl_request_stoppable`]: the URL, the token and
//! the body reach curl on its standard input, never on its command line, and the server's
//! certificate is always checked. Nothing here runs on the UI thread.
//!
//! The pull requests of an open repository stay in [`crate::forge`]; this module serves the
//! windows that work before a repository exists (Clone, Init) and the accounts of Settings, and
//! adds SSH keys to the accounts ([`ssh_keys`]) and creates repositories on them
//! ([`create_repo`]).

mod azure;
mod bitbucket;
pub mod create_repo;
pub mod gcm;
mod github;
mod gitlab;
pub mod ssh_keys;
#[cfg(test)]
mod tests;

use crate::config::{AccountAuth, ForgeAccountConfig, forge_host_name};
use crate::forge::{
    curl_request_stoppable, extract_html_title, github_api_base, is_html_response,
    normalize_forge_endpoint, to_base64,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub use azure::{detect_api_version, list_collections};
pub use bitbucket::PULL_REQUEST_LIMIT;
pub(crate) use bitbucket::{cloud_pull_request, server_pull_request};
pub use create_repo::{
    NewRemoteRepository, create_repository, create_repository_on_account, creation_namespaces,
    creation_namespaces_of_account, push_url,
};
pub use ssh_keys::{
    SshKeyUpload, add_ssh_key, add_ssh_key_to_account, ssh_key_note, ssh_keys_page,
};

/// A service that hosts git repositories, as the Clone window lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HostingKind {
    #[serde(rename = "github")]
    GitHub,
    #[serde(rename = "githubEnterprise")]
    GitHubEnterprise,
    #[serde(rename = "gitlab")]
    GitLab,
    #[serde(rename = "gitlabSelfManaged")]
    GitLabSelfManaged,
    #[serde(rename = "bitbucket")]
    Bitbucket,
    #[serde(rename = "bitbucketDataCenter")]
    BitbucketDataCenter,
    #[serde(rename = "azureDevOps")]
    AzureDevOps,
    #[serde(rename = "azureDevOpsServer")]
    AzureDevOpsServer,
}

impl HostingKind {
    /// In the order the Clone window lists them.
    pub const ALL: [HostingKind; 8] = [
        HostingKind::GitHub,
        HostingKind::GitHubEnterprise,
        HostingKind::GitLab,
        HostingKind::GitLabSelfManaged,
        HostingKind::Bitbucket,
        HostingKind::BitbucketDataCenter,
        HostingKind::AzureDevOps,
        HostingKind::AzureDevOpsServer,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HostingKind::GitHub => "GitHub.com",
            HostingKind::GitHubEnterprise => "GitHub Enterprise",
            HostingKind::GitLab => "GitLab.com",
            HostingKind::GitLabSelfManaged => "GitLab Self-Managed",
            HostingKind::Bitbucket => "Bitbucket.org",
            HostingKind::BitbucketDataCenter => "Bitbucket Data Center",
            HostingKind::AzureDevOps => "Azure DevOps",
            HostingKind::AzureDevOpsServer => "Azure DevOps Server",
        }
    }

    /// Not yet tried with a real account (criterion 5 of the 1.0): Bitbucket and Azure DevOps, in
    /// the cloud and on a server of their own. The interface says *Preview* where the service is
    /// chosen, with [`HostingKind::preview_note`].
    pub fn is_preview(self) -> bool {
        matches!(
            self,
            HostingKind::Bitbucket
                | HostingKind::BitbucketDataCenter
                | HostingKind::AzureDevOps
                | HostingKind::AzureDevOpsServer
        )
    }

    /// What *Preview* means, for a service where [`HostingKind::is_preview`] holds; empty for
    /// the others. A constant: the interface asks for it every frame.
    pub fn preview_note(self) -> &'static str {
        match self {
            HostingKind::Bitbucket => {
                "Preview: CtrlGit has not been tried with a real Bitbucket.org account yet. Cloning, pull requests and CI status may not work as described."
            }
            HostingKind::BitbucketDataCenter => {
                "Preview: CtrlGit has not been tried with a real Bitbucket Data Center account yet. Cloning, pull requests and CI status may not work as described."
            }
            HostingKind::AzureDevOps => {
                "Preview: CtrlGit has not been tried with a real Azure DevOps account yet. Cloning, pull requests and CI status may not work as described."
            }
            HostingKind::AzureDevOpsServer => {
                "Preview: CtrlGit has not been tried with a real Azure DevOps Server account yet. Cloning, pull requests and CI status may not work as described."
            }
            _ => "",
        }
    }

    /// A service in the cloud, with one built-in account; the others are servers of their own,
    /// with a URL.
    pub fn is_cloud(self) -> bool {
        matches!(
            self,
            HostingKind::GitHub
                | HostingKind::GitLab
                | HostingKind::Bitbucket
                | HostingKind::AzureDevOps
        )
    }

    /// The same product in the cloud and on a server of its own.
    pub fn family(self) -> HostingKind {
        match self {
            HostingKind::GitHub | HostingKind::GitHubEnterprise => HostingKind::GitHub,
            HostingKind::GitLab | HostingKind::GitLabSelfManaged => HostingKind::GitLab,
            HostingKind::Bitbucket | HostingKind::BitbucketDataCenter => HostingKind::Bitbucket,
            HostingKind::AzureDevOps | HostingKind::AzureDevOpsServer => HostingKind::AzureDevOps,
        }
    }

    /// The host of the cloud service; empty for a server of its own.
    pub fn default_host(self) -> &'static str {
        match self {
            HostingKind::GitHub => "github.com",
            HostingKind::GitLab => "gitlab.com",
            HostingKind::Bitbucket => "bitbucket.org",
            HostingKind::AzureDevOps => "dev.azure.com",
            _ => "",
        }
    }

    /// Whether `host` (a setting, with or without a scheme or path) is this cloud service.
    pub fn is_cloud_host(self, host: &str) -> bool {
        let name = forge_host_name(host);
        match self {
            HostingKind::GitHub => name == "github.com",
            HostingKind::GitLab => name == "gitlab.com",
            HostingKind::Bitbucket => name == "bitbucket.org",
            HostingKind::AzureDevOps => {
                name == "dev.azure.com" || name.ends_with(".visualstudio.com")
            }
            _ => false,
        }
    }

    /// The service a self-hosted server most likely runs, from its host name; Azure DevOps
    /// Server when nothing says (`tfs.corp`, the usual case of the settings of older versions).
    pub fn guess_server(host: &str) -> HostingKind {
        let name = forge_host_name(host);
        if name.contains("gitlab") {
            HostingKind::GitLabSelfManaged
        } else if name.contains("github") {
            HostingKind::GitHubEnterprise
        } else if name.contains("bitbucket") || name.contains("stash") {
            HostingKind::BitbucketDataCenter
        } else {
            HostingKind::AzureDevOpsServer
        }
    }

    /// The page where the user creates the token this service needs, and what to tick there.
    pub fn token_help(self, server: &str) -> (String, &'static str) {
        let base = normalize_forge_endpoint(server, self.default_host()).3;
        match self {
            HostingKind::GitHub | HostingKind::GitHubEnterprise => (
                format!(
                    "{base}/settings/tokens/new?scopes=repo,read:org,admin:public_key&description=CtrlGit"
                ),
                "Scopes: repo, read:org, admin:public_key (to add SSH keys).",
            ),
            HostingKind::GitLab | HostingKind::GitLabSelfManaged => (
                format!(
                    "{base}/-/user_settings/personal_access_tokens?name=CtrlGit&scopes=api,read_repository,write_repository"
                ),
                "Scopes: api (or read_api to only browse and clone), read_repository, write_repository.",
            ),
            HostingKind::Bitbucket => (
                "https://id.atlassian.com/manage-profile/security/api-tokens".to_string(),
                "An API token with scopes: read:user, read:workspace, read:repository, write:repository, read:pullrequest, write:pullrequest, read:project, write:ssh-key. The user name is your Atlassian account's email.",
            ),
            HostingKind::BitbucketDataCenter => (
                format!("{base}/plugins/servlet/access-tokens/users/add"),
                "An HTTP access token with Project read and Repository write permissions.",
            ),
            HostingKind::AzureDevOps => (
                "https://dev.azure.com/_usersSettings/tokens".to_string(),
                "Scopes: Code (Read & write); 'All accessible organizations' to list them all.",
            ),
            HostingKind::AzureDevOpsServer => (
                format!("{base}/_usersSettings/tokens"),
                "Scopes: Code (Read & write).",
            ),
        }
    }
}

/// What a request to a service failed with: a sentence to show, and the HTTP status when the
/// server answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingError {
    pub status: Option<u16>,
    pub message: String,
}

impl HostingError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            status: None,
            message: message.into(),
        }
    }

    /// The server refused the token (or answered as to someone not signed in).
    pub fn is_unauthorized(&self) -> bool {
        matches!(self.status, Some(401 | 203))
    }
}

impl std::fmt::Display for HostingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<HostingError> for String {
    fn from(error: HostingError) -> Self {
        error.message
    }
}

/// How requests prove who they are.
#[derive(Clone, PartialEq, Eq)]
pub enum Credential {
    /// `Authorization: Bearer <token>`: personal and OAuth tokens on GitHub, GitLab and
    /// Bitbucket Data Center, OAuth tokens on Bitbucket and Microsoft Entra tokens on Azure.
    Bearer(String),
    /// `Authorization: Basic`: an API token with the account's email on Bitbucket, a Personal
    /// Access Token with an empty user on Azure DevOps.
    Basic { user: String, password: String },
    /// Nothing: public repositories only.
    Anonymous,
}

impl std::fmt::Debug for Credential {
    // Never the token: errors and logs may print a credential.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Credential::Bearer(_) => f.write_str("Bearer(…)"),
            Credential::Basic { user, .. } => write!(f, "Basic({user}, …)"),
            Credential::Anonymous => f.write_str("Anonymous"),
        }
    }
}

impl Credential {
    /// The credential of `token` on the service `kind`, for the account's `user` (Bitbucket's
    /// email). An Azure token that is a JSON Web Token (`eyJ…`, what Git Credential Manager
    /// gives) is a Microsoft Entra token, sent as Bearer; any other is a Personal Access Token.
    pub fn for_token(kind: HostingKind, user: &str, token: &str) -> Self {
        let token = token.trim();
        if token.is_empty() {
            return Credential::Anonymous;
        }
        match kind.family() {
            HostingKind::AzureDevOps if !token.starts_with("eyJ") => Credential::Basic {
                user: String::new(),
                password: token.to_string(),
            },
            HostingKind::Bitbucket if kind == HostingKind::Bitbucket && user.contains('@') => {
                Credential::Basic {
                    user: user.trim().to_string(),
                    password: token.to_string(),
                }
            }
            _ => Credential::Bearer(token.to_string()),
        }
    }

    fn header(&self) -> Option<String> {
        match self {
            Credential::Bearer(token) => Some(format!("Bearer {token}")),
            Credential::Basic { user, password } => Some(format!(
                "Basic {}",
                to_base64(format!("{user}:{password}").as_bytes())
            )),
            Credential::Anonymous => None,
        }
    }
}

/// One account on one service, ready to send requests: where its API is and how to sign them.
#[derive(Debug, Clone)]
pub struct HostingApi {
    pub kind: HostingKind,
    /// Where the web pages and git's HTTPS URLs start: `https://github.com`,
    /// `https://git.corp/gitlab`, `https://tfs.corp/tfs`.
    pub web_base: String,
    /// Where the REST API starts: `https://api.github.com`, `https://git.corp/api/v3`,
    /// `https://git.corp/gitlab/api/v4`, `https://api.bitbucket.org/2.0`,
    /// `https://git.corp/rest/api/1.0`, `https://dev.azure.com`, `https://tfs.corp/tfs`.
    pub api_base: String,
    /// Azure DevOps: where the user's profile and organizations are read
    /// (`https://app.vssps.visualstudio.com`).
    pub profile_base: String,
    /// Azure DevOps Server: the project collection; Azure DevOps: the organization the account
    /// was set up with, if any.
    pub collection: String,
    /// Azure DevOps (Server): the `api-version` of each request.
    pub api_version: String,
    credential: Credential,
    cancel: Arc<AtomicBool>,
}

/// The user name git sends over HTTPS with the token of an account on `kind`, when git asks
/// for `asked` (the user name in the remote's URL, if any). The token is what the service checks;
/// the name is one it takes with a token:
/// - GitHub and GitHub Enterprise take any name (`x-access-token`, as Actions does);
/// - GitLab takes any name with a token (`oauth2`, as its documentation writes it);
/// - Bitbucket Cloud takes an API token with the account's user name or
///   `x-bitbucket-api-token-auth`, never with the email its REST API wants;
/// - Bitbucket Data Center takes a personal token only with its owner's name: the one in the
///   remote's URL (`https://<user>@server/scm/…`, as the server writes them), or `None` and
///   git asks;
/// - Azure DevOps and Azure DevOps Server take any name with a personal access token.
pub fn git_username(kind: HostingKind, asked: Option<&str>) -> Option<String> {
    if let Some(asked) = asked.map(str::trim).filter(|asked| !asked.is_empty()) {
        return Some(asked.to_string());
    }
    let name = match kind.family() {
        HostingKind::GitHub => "x-access-token",
        HostingKind::GitLab => "oauth2",
        HostingKind::Bitbucket if kind == HostingKind::Bitbucket => "x-bitbucket-api-token-auth",
        HostingKind::Bitbucket => return None,
        _ => "pat",
    };
    Some(name.to_string())
}

/// The REST API version Azure DevOps (cloud) answers.
pub const AZURE_CLOUD_API_VERSION: &str = "7.1";

/// The path a server of `kind` is served under, from the path of a URL typed or pasted for it:
/// a page of the server copied from the browser (a project, a repository, the API) keeps only
/// what comes before the first part that only the service's own pages have.
/// - GitHub Enterprise Server is always served at the root: no path.
/// - GitLab may be under a path (`/gitlab`): cut at `-` (`/-/tree/…`), `api`, and the names
///   GitLab keeps for its own pages (`dashboard`, `explore`, `users`, `admin`, `help`). A group
///   or project page (`/gitlab/group/project`) can't be told from a server's path: kept, and the
///   server answers with a page, which the error says.
/// - Bitbucket Data Center may be under a path (`/bitbucket`): cut at its pages (`projects`,
///   `users`, `scm`, `dashboard`, `plugins`, `rest`, `repos`, `account`, `admin`, `login`).
/// - Azure DevOps Server (`/tfs`): cut at the first part starting with `_` (`_git`, `_apis`,
///   `_usersSettings`); the collection is cut by [`HostingApi::for_account`], which knows it.
fn server_path(kind: HostingKind, path: &str) -> String {
    let stops: &[&str] = match kind {
        HostingKind::GitHubEnterprise => return String::new(),
        HostingKind::GitLabSelfManaged => {
            &["-", "api", "dashboard", "explore", "users", "admin", "help"]
        }
        HostingKind::BitbucketDataCenter => &[
            "projects",
            "users",
            "scm",
            "dashboard",
            "plugins",
            "rest",
            "repos",
            "account",
            "admin",
            "login",
        ],
        HostingKind::AzureDevOpsServer => &[],
        _ => return path.to_string(),
    };
    path.split('/')
        .take_while(|part| {
            !stops.iter().any(|stop| part.eq_ignore_ascii_case(stop))
                && !(kind == HostingKind::AzureDevOpsServer && part.starts_with('_'))
        })
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// `base` (`https://tfs.corp/tfs/DefaultCollection/Project`) up to the part naming
/// `collection`, which is left out (`https://tfs.corp/tfs`); `base` itself when no part does.
/// A collection named `tfs`, the path older servers are served under, is never cut.
fn without_collection(base: &str, collection: &str) -> String {
    if collection.is_empty() || collection.eq_ignore_ascii_case("tfs") {
        return base.to_string();
    }
    let after_scheme = base.find("://").map_or(0, |at| at + 3);
    let Some(path_start) = base[after_scheme..].find('/').map(|at| after_scheme + at) else {
        return base.to_string();
    };
    let mut end = path_start;
    for part in base[path_start + 1..].split('/') {
        let decoded = part.replace("%20", " ");
        if part.eq_ignore_ascii_case(collection) || decoded.eq_ignore_ascii_case(collection) {
            return base[..end].to_string();
        }
        end += 1 + part.len();
    }
    base.to_string()
}

/// The Azure DevOps organization a URL names: `dev.azure.com/<organization>/…` or
/// `<organization>.visualstudio.com/…` (`host_port` and `path` as
/// [`normalize_forge_endpoint`] splits them); `None` for another address.
fn organization_in_url(host_port: &str, path: &str) -> Option<String> {
    // `https://me@dev.azure.com/org`, as Azure writes its clone URLs.
    let host = host_port.rsplit('@').next().unwrap_or_default();
    if host.eq_ignore_ascii_case("dev.azure.com") {
        return Some(path.split('/').next().unwrap_or_default().to_string());
    }
    // A host name, in any case: written as the service writes it, in lower case.
    host.to_ascii_lowercase()
        .strip_suffix(".visualstudio.com")
        .map(str::to_string)
}

/// The organization of the Organization field of an Azure DevOps account: its name
/// (`contoso`), or its URL pasted from the browser (`https://dev.azure.com/contoso/`,
/// `contoso.visualstudio.com`). Only the name ever goes in a request's path: the whole URL
/// there is refused by Azure with a 400.
pub fn azure_organization(field: &str) -> String {
    let field = field.trim();
    if field.is_empty() {
        return String::new();
    }
    let (_, host_port, path, _) = normalize_forge_endpoint(field, "dev.azure.com");
    organization_in_url(&host_port, &path).unwrap_or(host_port)
}

impl HostingApi {
    /// The API of the service `kind` at `server` (ignored for a cloud service, but for Azure
    /// DevOps' organization in its path: `dev.azure.com/my-org`).
    pub fn new(kind: HostingKind, server: &str, credential: Credential) -> Self {
        let (scheme, host_port, path, _) = normalize_forge_endpoint(server, kind.default_host());
        // A page of the server pasted from the browser: only the server's own path is kept.
        let root = server_path(kind, &path);
        let base = if root.is_empty() {
            format!("{scheme}://{host_port}")
        } else {
            format!("{scheme}://{host_port}/{root}")
        };
        let (web_base, api_base) = match kind {
            HostingKind::GitHub => (
                "https://github.com".to_string(),
                "https://api.github.com".to_string(),
            ),
            HostingKind::GitHubEnterprise => (base.clone(), github_api_base(&scheme, &host_port)),
            HostingKind::GitLab => (
                "https://gitlab.com".to_string(),
                "https://gitlab.com/api/v4".to_string(),
            ),
            HostingKind::GitLabSelfManaged => (base.clone(), format!("{base}/api/v4")),
            HostingKind::Bitbucket => (
                "https://bitbucket.org".to_string(),
                "https://api.bitbucket.org/2.0".to_string(),
            ),
            HostingKind::BitbucketDataCenter => (base.clone(), format!("{base}/rest/api/1.0")),
            HostingKind::AzureDevOps => (
                "https://dev.azure.com".to_string(),
                "https://dev.azure.com".to_string(),
            ),
            HostingKind::AzureDevOpsServer => (base.clone(), base.clone()),
        };
        let collection = match kind {
            HostingKind::AzureDevOps => organization_in_url(&host_port, &path).unwrap_or_default(),
            _ => String::new(),
        };
        let api_version = match kind.family() {
            HostingKind::AzureDevOps => AZURE_CLOUD_API_VERSION.to_string(),
            _ => String::new(),
        };
        Self {
            kind,
            web_base,
            api_base,
            profile_base: "https://app.vssps.visualstudio.com".to_string(),
            collection,
            api_version,
            credential,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The API of a configured account, with `token` (from the keychain or Git Credential
    /// Manager). The built-in accounts are the cloud services; a self-hosted server says its
    /// service in `account.kind`. To send requests with the token of the account's way of
    /// signing in, use [`gcm::CredentialManager::call`].
    pub fn for_account(kind: HostingKind, account: &ForgeAccountConfig, token: &str) -> Self {
        let server = if account.host.trim().is_empty() {
            kind.default_host()
        } else {
            account.host.trim()
        };
        // Git Credential Manager's tokens are OAuth tokens, sent as Bearer: never with the
        // email Bitbucket's API tokens go with.
        let user = match account.auth {
            AccountAuth::Token => account.username.as_str(),
            AccountAuth::CredentialManager => "",
        };
        let mut api = Self::new(kind, server, Credential::for_token(kind, user, token));
        match kind {
            HostingKind::AzureDevOps if api.collection.is_empty() => {
                // The Organization field of Settings (older settings named it in the user name
                // too): a name, or the organization's URL pasted from the browser.
                api.collection = azure_organization(&account.username);
            }
            HostingKind::AzureDevOpsServer => {
                api.collection = account.collection.trim().trim_matches('/').to_string();
                // A server URL pasted with the collection (`…/tfs/DefaultCollection/Project`):
                // the collection is added to it again by every request.
                api.web_base = without_collection(&api.web_base, &api.collection);
                api.api_base = without_collection(&api.api_base, &api.collection);
                if !account.api_version.trim().is_empty() {
                    api.api_version = account.api_version.trim().to_string();
                }
            }
            _ => {}
        }
        api
    }

    /// The same API at other addresses: a test's server on 127.0.0.1.
    pub fn at(mut self, web_base: &str, api_base: &str) -> Self {
        self.web_base = web_base.trim_end_matches('/').to_string();
        self.api_base = api_base.trim_end_matches('/').to_string();
        self.profile_base = self.api_base.clone();
        self
    }

    /// Requests started after `cancel` is set stop at once, and the one running ends.
    pub fn with_cancel(mut self, cancel: Arc<AtomicBool>) -> Self {
        self.cancel = cancel;
        self
    }

    /// Whether the account has a token: without one only public repositories are seen.
    pub fn is_signed_in(&self) -> bool {
        self.credential != Credential::Anonymous
    }

    /// The same API without the account's token: what a public repository answers anyone.
    pub fn without_credential(&self) -> Self {
        Self {
            credential: Credential::Anonymous,
            ..self.clone()
        }
    }

    /// A `GET` of `url` (absolute, or a path after [`Self::api_base`]), read as JSON.
    pub(crate) fn get_json(&self, url: &str) -> Result<serde_json::Value, HostingError> {
        let body = self.request(url, None)?;
        self.json(&body)
    }

    /// A `GET` of `url`, its body as text.
    pub(crate) fn get_text(&self, url: &str) -> Result<String, HostingError> {
        Ok(String::from_utf8_lossy(&self.request(url, None)?).into_owned())
    }

    /// A `GET` of `url` (absolute, or a path after [`Self::api_base`]), signed: the answer, its
    /// HTTP status and the URL that gave it, whatever the status, for a caller that tells a
    /// rate limit or a sign-in page apart itself ([`crate::ci_status`]). Only a request that got
    /// no answer is an error.
    pub(crate) fn get_answer(&self, url: &str) -> Result<(Vec<u8>, u16, String), HostingError> {
        let url = self.url(url);
        self.exchange(&url, None)
    }

    fn url(&self, url: &str) -> String {
        if url.starts_with("http://") || url.starts_with("https://") {
            url.to_string()
        } else {
            format!("{}/{}", self.api_base, url.trim_start_matches('/'))
        }
    }

    /// A `POST` of `body` as JSON to `url` (absolute, or a path after [`Self::api_base`]): the
    /// HTTP status and the answer, whatever the status, for the caller to read (a key already
    /// added is a 400 or a 422 whose body says so). Only a request that got no answer is an
    /// error.
    pub(crate) fn post_json(
        &self,
        url: &str,
        body: &serde_json::Value,
    ) -> Result<(u16, Vec<u8>), HostingError> {
        let url = self.url(url);
        let (bytes, status, _) = self.exchange(&url, Some(&body.to_string()))?;
        Ok((status, bytes))
    }

    /// One request, signed; a refused or failed answer is an error saying what to check.
    fn request(&self, url: &str, body: Option<&str>) -> Result<Vec<u8>, HostingError> {
        let url = self.url(url);
        let answer = self.exchange(&url, body)?;
        self.data(answer)
    }

    /// The body of an answer, or, refused or failed, an error saying what to check.
    fn data(
        &self,
        (bytes, status, effective): (Vec<u8>, u16, String),
    ) -> Result<Vec<u8>, HostingError> {
        if status >= 400 || status == 203 || is_html_response(&bytes) {
            return Err(self.http_error(status, &effective, &bytes));
        }
        Ok(bytes)
    }

    fn json(&self, body: &[u8]) -> Result<serde_json::Value, HostingError> {
        serde_json::from_slice(body).map_err(|e| {
            HostingError::new(format!(
                "{}: the answer could not be read ({e})",
                self.kind.label()
            ))
        })
    }

    /// [`Self::get_json`] of each of `urls`, by one `curl` process that makes several at once
    /// ([`crate::forge::curl_get_many`]): the answers in the order of `urls`.
    pub(crate) fn get_json_many(
        &self,
        urls: &[String],
    ) -> Vec<Result<serde_json::Value, HostingError>> {
        if let [url] = urls {
            // Alone, on curl's output: no folder for the answers.
            return vec![self.get_json(url)];
        }
        let urls: Vec<String> = urls.iter().map(|url| self.url(url)).collect();
        let mut headers = self.headers(false);
        let mut answers = self.send_many(&urls, &headers, true);
        // Older GitLab servers: the refused ones once more with `PRIVATE-TOKEN`, as
        // [`Self::exchange`] does, all in one process.
        if self.kind.family() == HostingKind::GitLab
            && let Credential::Bearer(token) = &self.credential
        {
            let refused: Vec<usize> = (0..answers.len())
                .filter(|&i| matches!(&answers[i], Ok((_, 401, _))))
                .collect();
            if !refused.is_empty() {
                headers.retain(|(name, _)| *name != "Authorization");
                headers.push(("PRIVATE-TOKEN", token.clone()));
                let again: Vec<String> = refused.iter().map(|&i| urls[i].clone()).collect();
                for (i, retry) in refused
                    .into_iter()
                    .zip(self.send_many(&again, &headers, false))
                {
                    if let Ok(retry) = retry
                        && retry.1 < 400
                    {
                        answers[i] = Ok(retry);
                    }
                }
            }
        }
        answers
            .into_iter()
            .map(|answer| self.json(&self.data(answer?)?))
            .collect()
    }

    /// One request to the absolute `url`, signed: the answer, its status and the URL that gave
    /// it, whatever the status.
    fn exchange(
        &self,
        url: &str,
        body: Option<&str>,
    ) -> Result<(Vec<u8>, u16, String), HostingError> {
        let mut headers = self.headers(body.is_some());
        let mut answer = self.send(url, &headers, body, true)?;
        // Older GitLab servers take a personal token only as `PRIVATE-TOKEN`, a header curl
        // would carry to another host on a redirect: that second try follows none.
        if answer.1 == 401
            && self.kind.family() == HostingKind::GitLab
            && let Credential::Bearer(token) = &self.credential
        {
            headers.retain(|(name, _)| *name != "Authorization");
            headers.push(("PRIVATE-TOKEN", token.clone()));
            if let Ok(retry) = self.send(url, &headers, body, false)
                && retry.1 < 400
            {
                answer = retry;
            }
        }
        Ok(answer)
    }

    /// The headers of a request, signed; `json_body` when it sends JSON.
    fn headers(&self, json_body: bool) -> Vec<(&'static str, String)> {
        let mut headers: Vec<(&str, String)> = vec![("User-Agent", "CtrlGit".to_string())];
        headers.push((
            "Accept",
            match self.kind.family() {
                HostingKind::GitHub => "application/vnd.github+json",
                _ => "application/json",
            }
            .to_string(),
        ));
        if self.kind.family() == HostingKind::GitHub {
            headers.push(("X-GitHub-Api-Version", "2022-11-28".to_string()));
        }
        if json_body {
            headers.push(("Content-Type", "application/json".to_string()));
        }
        if let Some(auth) = self.credential.header() {
            headers.push(("Authorization", auth));
        }
        headers
    }

    fn send(
        &self,
        url: &str,
        headers: &[(&str, String)],
        body: Option<&str>,
        follow_redirects: bool,
    ) -> Result<(Vec<u8>, u16, String), HostingError> {
        let headers: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        curl_request_stoppable(url, &headers, body, follow_redirects, 20, &self.cancel)
            .map_err(|e| HostingError::new(format!("{}: {e}", self.kind.label())))
    }

    /// [`Self::send`] of `GET`s of `urls`, by one `curl` process.
    fn send_many(
        &self,
        urls: &[String],
        headers: &[(&str, String)],
        follow_redirects: bool,
    ) -> Vec<Result<(Vec<u8>, u16, String), HostingError>> {
        let headers: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        crate::forge::curl_get_many(urls, &headers, follow_redirects, 20, &self.cancel)
            .into_iter()
            .map(|answer| {
                answer.map_err(|e| HostingError::new(format!("{}: {e}", self.kind.label())))
            })
            .collect()
    }

    /// What to tell the user about an answer that is not the data asked for.
    pub(crate) fn http_error(&self, status: u16, effective_url: &str, body: &[u8]) -> HostingError {
        let service = self.kind.label();
        let detail = server_message(body);
        let message = if status == 401
            && self.kind == HostingKind::Bitbucket
            && matches!(&self.credential, Credential::Bearer(token) if token.starts_with("ATATT"))
        {
            // An API token without the email it goes with: sent as an OAuth token, refused.
            format!(
                "{service}: the server did not accept the token (HTTP 401). A Bitbucket API token goes with your Atlassian account's email: enter it in 'Atlassian Account Email'."
            )
        } else if status == 401 || status == 203 || effective_url.contains("_signin") {
            format!(
                "{service}: the server did not accept the token (HTTP {status}). Check that it is valid, not expired and has the scopes it needs.{}",
                detail
                    .map(|d| format!(" The server said: {}", ended(&d)))
                    .unwrap_or_default()
            )
        } else if status == 403 {
            format!(
                "{service}: access denied (HTTP 403). The token lacks a scope or a permission this needs.{}",
                detail
                    .map(|d| format!(" The server said: {}", ended(&d)))
                    .unwrap_or_default()
            )
        } else if status == 404 {
            format!(
                "{service}: not found (HTTP 404) at {effective_url}. Check the server URL{}.",
                if self.kind.family() == HostingKind::AzureDevOps {
                    ", the organization or collection"
                } else {
                    ""
                }
            )
        } else if is_html_response(body) {
            let title = extract_html_title(body)
                .map(|t| format!(" ('{t}')"))
                .unwrap_or_default();
            format!(
                "{service}: the server answered with a web page{title} (HTTP {status}) instead of data. Check the server URL."
            )
        } else if let Some(detail) = detail {
            format!("{service}: {detail} (HTTP {status})")
        } else {
            format!("{service}: the request failed (HTTP {status})")
        };
        HostingError {
            status: Some(status),
            message,
        }
    }
}

/// The message a service's JSON error carries: GitHub's and Azure's `message`, GitLab's
/// `message` or `error`, Bitbucket's `error.message`, Bitbucket Data Center's
/// `errors[0].message`.
fn server_message(body: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let text = |v: &serde_json::Value| -> Option<String> {
        match v {
            serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            serde_json::Value::Object(o) => o
                .get("message")
                .and_then(|m| m.as_str())
                .map(|m| m.trim().to_string()),
            serde_json::Value::Array(a) => a
                .first()
                .and_then(|e| e.get("message").or(Some(e)))
                .and_then(|m| m.as_str())
                .map(|m| m.trim().to_string()),
            _ => None,
        }
    };
    ["message", "error", "errors", "error_description"]
        .iter()
        .find_map(|key| value.get(key).and_then(text))
}

/// Who an account is, as its service says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostingUser {
    /// The name the service knows the account by (`octocat`, an email on Azure).
    pub login: String,
    /// The name it shows, when there is one.
    pub display_name: String,
    /// The account's id where a later request needs it (Azure's profile id, Bitbucket's UUID).
    pub id: String,
}

impl HostingUser {
    /// "Connected as @octocat (The Octocat)".
    pub fn connected_sentence(&self, kind: HostingKind) -> String {
        let at = if matches!(kind.family(), HostingKind::GitHub | HostingKind::GitLab) {
            "@"
        } else {
            ""
        };
        match (self.login.is_empty(), self.display_name.is_empty()) {
            (false, false) if self.display_name != self.login => format!(
                "Connected to {} as {at}{} ({})",
                kind.label(),
                self.login,
                self.display_name
            ),
            (false, _) => format!("Connected to {} as {at}{}", kind.label(), self.login),
            (true, false) => format!("Connected to {} as {}", kind.label(), self.display_name),
            (true, true) => format!("Connected to {}", kind.label()),
        }
    }
}

/// Who the token of `api` belongs to: the check behind *Test Connection*.
pub fn whoami(api: &HostingApi) -> Result<HostingUser, HostingError> {
    if !api.is_signed_in() {
        return Err(HostingError::new(format!(
            "{}: no token. Sign in or paste a token first.",
            api.kind.label()
        )));
    }
    match api.kind.family() {
        HostingKind::GitHub => github::whoami(api),
        HostingKind::GitLab => gitlab::whoami(api),
        HostingKind::Bitbucket => bitbucket::whoami(api),
        _ => azure::whoami(api),
    }
}

/// The sentence *Test Connection* shows for `account` on `kind` with `token`; for Azure DevOps
/// Server also the API version the server answers, to keep in the account. An account signed
/// in with Git Credential Manager is tested with its token (`token` is not used), which GCM may
/// ask the browser for.
pub fn test_account(
    kind: HostingKind,
    account: &ForgeAccountConfig,
    token: &str,
) -> Result<(String, Option<String>), String> {
    if account.auth == AccountAuth::CredentialManager && gcm::supports(kind) {
        let cancel = Arc::new(AtomicBool::new(false));
        let user = gcm::shared().call(kind, account, true, &cancel, whoami)?;
        return Ok((user.connected_sentence(kind), None));
    }
    if token.trim().is_empty() {
        return Err("Paste a token first".to_string());
    }
    if !kind.is_cloud() && account.host.trim().is_empty() {
        return Err(format!("{}: enter the server's URL first", kind.label()));
    }
    let account = &ForgeAccountConfig {
        auth: AccountAuth::Token,
        ..account.clone()
    };
    let mut api = HostingApi::for_account(kind, account, token);
    if kind == HostingKind::AzureDevOpsServer && api.collection.is_empty() {
        return Err(
            "Azure DevOps Server: enter the project collection (usually DefaultCollection)"
                .to_string(),
        );
    }
    let user = whoami(&api)?;
    let mut version = None;
    if kind == HostingKind::AzureDevOpsServer {
        let found = detect_api_version(&api)?;
        api.api_version = found.clone();
        version = Some(found);
    }
    let mut sentence = user.connected_sentence(kind);
    if let Some(version) = &version {
        sentence.push_str(&format!(" (REST API {version})"));
    }
    Ok((sentence, version))
}

/// How many pages of 100 a listing reads at most: 5 000 organizations, groups or repositories.
/// A listing longer than that is cut, and says so ([`Listing::truncated`]).
pub const MAX_PAGES: usize = 50;

/// What kind of place a [`Namespace`] is, as its service calls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamespaceKind {
    /// Every repository the account can reach, wherever it is (GitHub's and GitLab's "yours").
    Mine,
    /// A GitHub organization.
    Organization,
    /// A GitLab group or subgroup.
    Group,
    /// A Bitbucket Cloud workspace.
    Workspace,
    /// A Bitbucket Data Center project, or a user's personal repositories there.
    Project,
    /// An Azure DevOps organization.
    AzureOrganization,
    /// An Azure DevOps Server project collection.
    Collection,
    /// A project of an Azure DevOps organization or collection, where a repository is created
    /// ([`create_repo::creation_namespaces`]): its id is `<organization>/<project id>`.
    AzureProject,
}

/// A place repositories are listed from: the first column of the Clone window.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Namespace {
    pub kind: NamespaceKind,
    /// What the next request names it by: an organization's login, a group's numeric id, a
    /// workspace's slug, a project's key, an Azure organization or collection.
    pub id: String,
    /// What the user sees: `acme`, `acme / platform / tools`, `Platform (PLAT)`.
    pub name: String,
    /// GitLab: how deep the group is (0 for a top-level group), to indent subgroups.
    pub depth: usize,
}

/// A repository on a service, ready to clone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteRepository {
    pub name: String,
    /// The path that names it on its service: `acme/app`, `group/sub/app`, `PROJ/app`,
    /// `org/project/app`.
    pub full_name: String,
    /// What the list groups it under: the owner, the group, the project.
    pub group: String,
    pub description: String,
    pub https_url: String,
    /// Empty when the server has no SSH (an Azure DevOps Server without it turned on).
    pub ssh_url: String,
    pub web_url: String,
    pub private: bool,
    pub default_branch: String,
    /// When it last changed, as the service writes it (ISO 8601).
    pub updated_at: String,
    /// Archived (GitHub, GitLab) or disabled (Azure): cloned, it can't be pushed to.
    pub archived: bool,
}

/// A listing, and whether it stopped at [`MAX_PAGES`] before its end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing<T> {
    pub items: Vec<T>,
    pub truncated: bool,
}

/// Reads the pages of a listing: `fetch(page)` gets page `page` (from 0) and says whether
/// another follows. Stops at [`MAX_PAGES`].
pub(crate) fn read_pages<T>(
    mut fetch: impl FnMut(usize) -> Result<(Vec<T>, bool), HostingError>,
) -> Result<Listing<T>, HostingError> {
    let mut items = Vec::new();
    for page in 0..MAX_PAGES {
        let (mut found, more) = fetch(page)?;
        items.append(&mut found);
        if !more {
            return Ok(Listing {
                items,
                truncated: false,
            });
        }
    }
    Ok(Listing {
        items,
        truncated: true,
    })
}

/// How many items a page of a listing asks for (`per_page`, `$top`): a page with fewer is the
/// last.
pub(crate) const PAGE_SIZE: usize = 100;

/// How many pages [`numbered_pages`] asks at once, at most.
pub(crate) const PAGES_AT_ONCE: usize = 8;

/// Reads a listing whose pages are numbered, until a page with fewer than [`PAGE_SIZE`]
/// items: `url(page)` is the address of page `page` (from 0). It asks as many pages at once as
/// it has read, from 1 to [`PAGES_AT_ONCE`] (1, 1, 2, 4, 8, 8…), each group by one `curl`
/// process that makes several requests at once ([`HostingApi::get_json_many`]): the first two
/// alone, as a listing of one or two pages, the most common, costs what it did when every page
/// was asked by itself (a group's answers go through files, ~12 ms a page). A page asked past
/// the end answers an empty list, and is not looked at. Stops at [`MAX_PAGES`].
pub(crate) fn numbered_pages(
    api: &HostingApi,
    url: impl Fn(usize) -> String,
) -> Result<Listing<serde_json::Value>, HostingError> {
    let mut items = Vec::new();
    let mut next = 0;
    while next < MAX_PAGES {
        let at_once = next.clamp(1, PAGES_AT_ONCE);
        let pages = next..(next + at_once).min(MAX_PAGES);
        let urls: Vec<String> = pages.clone().map(&url).collect();
        for answer in api.get_json_many(&urls) {
            let mut found = listed(&answer?);
            let full = found.len() == PAGE_SIZE;
            items.append(&mut found);
            if !full {
                return Ok(Listing {
                    items,
                    truncated: false,
                });
            }
        }
        next = pages.end;
    }
    Ok(Listing {
        items,
        truncated: true,
    })
}

/// The array a listing's answer holds: the answer itself (GitHub, GitLab) or its `values`
/// (Bitbucket) or `value` (Azure).
pub(crate) fn listed(answer: &serde_json::Value) -> Vec<serde_json::Value> {
    match answer {
        serde_json::Value::Array(items) => items.clone(),
        _ => answer
            .get("values")
            .or_else(|| answer.get("value"))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default(),
    }
}

/// The text at `path` (`["owner", "login"]`) in `value`, or "".
pub(crate) fn text_at(value: &serde_json::Value, path: &[&str]) -> String {
    let mut at = value;
    for key in path {
        match at.get(key) {
            Some(next) => at = next,
            None => return String::new(),
        }
    }
    at.as_str().unwrap_or_default().to_string()
}

/// The places the account's repositories are in: on GitHub its own and each organization, on
/// GitLab its own and each group it is a member of (subgroups after their parent), on
/// Bitbucket its workspaces, on Bitbucket Data Center its projects and personal repositories,
/// on Azure DevOps its organizations (or the one it was set up with), on Azure DevOps Server
/// its collections.
pub fn list_namespaces(api: &HostingApi) -> Result<Listing<Namespace>, HostingError> {
    if !api.is_signed_in() {
        return Err(HostingError::new(format!(
            "{}: sign in or paste a token to list your repositories",
            api.kind.label()
        )));
    }
    match api.kind.family() {
        HostingKind::GitHub => github::namespaces(api),
        HostingKind::GitLab => gitlab::namespaces(api),
        HostingKind::Bitbucket => bitbucket::namespaces(api),
        _ => azure::namespaces(api),
    }
}

/// The pull requests of the Bitbucket repository `project_path` (`workspace/repo` on Bitbucket
/// Cloud, `PROJ/repo` on Data Center) in `state_filter` (`open`, `merged`, `closed`, `all`), the
/// most recently updated first, at most [`bitbucket::PULL_REQUEST_LIMIT`].
pub fn bitbucket_pull_requests(
    api: &HostingApi,
    project_path: &str,
    state_filter: &str,
) -> Result<Listing<crate::forge::PullRequestItem>, HostingError> {
    if api.kind.family() != HostingKind::Bitbucket {
        return Err(HostingError::new(format!(
            "{}: not a Bitbucket server",
            api.kind.label()
        )));
    }
    bitbucket::pull_requests(api, project_path, state_filter)
}

/// The repositories of `namespace`, sorted by group then name, ignoring case.
pub fn list_repositories(
    api: &HostingApi,
    namespace: &Namespace,
) -> Result<Listing<RemoteRepository>, HostingError> {
    let mut listing = match api.kind.family() {
        HostingKind::GitHub => github::repositories(api, namespace),
        HostingKind::GitLab => gitlab::repositories(api, namespace),
        HostingKind::Bitbucket => bitbucket::repositories(api, namespace),
        _ => azure::repositories(api, namespace),
    }?;
    listing
        .items
        .sort_by_cached_key(|r| (r.group.to_lowercase(), r.name.to_lowercase()));
    Ok(listing)
}

/// `text` as a sentence of its own: a server's message often ends without a full stop, and the
/// next sentence would run into it ("Bad credentials To create…").
fn ended(text: &str) -> String {
    let text = text.trim_end();
    if text.ends_with(['.', '!', '?']) {
        text.to_string()
    } else {
        format!("{text}.")
    }
}
