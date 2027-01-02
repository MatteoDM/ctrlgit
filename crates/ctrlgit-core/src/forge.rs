//! Bridge to GitHub (`gh` + REST API), GitLab (`glab` + REST API), Azure DevOps and Bitbucket
//! (Cloud and Data Center, REST API through [`crate::hosting`]) for Pull Request / Merge Request
//! management without requiring proprietary cloud SaaS SDKs.
//!
//! A remote's service is known from its host: the servers of the accounts in *Settings → Cloud &
//! Forge Integrations* first ([`ForgeHosts`], kept by [`known_forge_hosts`] whenever the settings
//! are read or saved, so nothing reads them per frame), then the host's name and the URL's shape.

mod create_pr;
mod proposal;

pub use create_pr::*;
pub use proposal::*;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ForgeProvider {
    GitHub,
    GitLab,
    AzureDevOps,
    /// Bitbucket Cloud (bitbucket.org).
    Bitbucket,
    /// Bitbucket Data Center (and Server), on a company's own machine.
    BitbucketDataCenter,
    None,
}

impl ForgeProvider {
    pub fn name(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "GitHub",
            ForgeProvider::GitLab => "GitLab",
            ForgeProvider::AzureDevOps => "Azure DevOps",
            ForgeProvider::Bitbucket => "Bitbucket",
            ForgeProvider::BitbucketDataCenter => "Bitbucket Data Center",
            ForgeProvider::None => "Git Forge",
        }
    }

    pub fn cli_name(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "gh",
            ForgeProvider::GitLab => "glab",
            ForgeProvider::AzureDevOps => "az",
            // Bitbucket has no CLI CtrlGit uses: its REST API and git.
            ForgeProvider::Bitbucket | ForgeProvider::BitbucketDataCenter => "git",
            ForgeProvider::None => "git",
        }
    }

    pub fn item_name(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "Pull Request",
            ForgeProvider::GitLab => "Merge Request",
            ForgeProvider::AzureDevOps => "Pull Request",
            ForgeProvider::Bitbucket | ForgeProvider::BitbucketDataCenter => "Pull Request",
            ForgeProvider::None => "Pull Request",
        }
    }

    /// The sign before a pull request's number, as the service writes it: `!12` on GitLab
    /// (merge requests) and Azure DevOps (its `!12` mentions and titles), `#12` elsewhere. Every
    /// number CtrlGit shows, and every hint about typing one, takes it from here.
    pub fn number_sign(&self) -> &'static str {
        match self {
            ForgeProvider::GitLab | ForgeProvider::AzureDevOps => "!",
            ForgeProvider::GitHub
            | ForgeProvider::Bitbucket
            | ForgeProvider::BitbucketDataCenter
            | ForgeProvider::None => "#",
        }
    }

    /// Pull request `number` as the service writes it: `!12` or `#12`.
    pub fn numbered(&self, number: u64) -> String {
        format!("{}{number}", self.number_sign())
    }

    /// The service of an account of Settings.
    pub fn from_hosting(kind: crate::hosting::HostingKind) -> Self {
        use crate::hosting::HostingKind as K;
        match kind {
            K::GitHub | K::GitHubEnterprise => ForgeProvider::GitHub,
            K::GitLab | K::GitLabSelfManaged => ForgeProvider::GitLab,
            K::Bitbucket => ForgeProvider::Bitbucket,
            K::BitbucketDataCenter => ForgeProvider::BitbucketDataCenter,
            K::AzureDevOps | K::AzureDevOpsServer => ForgeProvider::AzureDevOps,
        }
    }

    /// Bitbucket, in the cloud or on a server of its own.
    pub fn is_bitbucket(&self) -> bool {
        matches!(
            self,
            ForgeProvider::Bitbucket | ForgeProvider::BitbucketDataCenter
        )
    }

    /// Whether CtrlGit reads the CI status of commits on this service
    /// ([`crate::ci_status::read_ci_status`]).
    pub fn reads_ci_status(&self) -> bool {
        *self != ForgeProvider::None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullRequestState {
    Open,
    Closed,
    Merged,
}

impl PullRequestState {
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "OPEN" | "OPENED" => PullRequestState::Open,
            "MERGED" => PullRequestState::Merged,
            _ => PullRequestState::Closed,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            PullRequestState::Open => "Open",
            PullRequestState::Closed => "Closed",
            PullRequestState::Merged => "Merged",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PullRequestItem {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub head_ref: String,
    pub base_ref: String,
    pub state: PullRequestState,
    pub is_draft: bool,
    pub url: String,
    pub updated_at: String,
    /// The commit at the head of the pull request, whose CI status is shown beside it; empty
    /// when the service did not say. Bitbucket Cloud's list gives its first 12 characters.
    #[serde(default)]
    pub head_sha: String,
    /// The repository the head branch is in when it is not this one (a fork), as its service
    /// names it (`workspace/repo` on Bitbucket); empty for a branch of this repository.
    #[serde(default)]
    pub head_repo: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgeRemoteInfo {
    pub provider: ForgeProvider,
    pub host: String,
    pub project_path: String,
    pub remote_name: String,
}

/// Where CtrlGit looks for the hosting and AI command-line tools (`gh`, `glab`, `az`, `claude`,
/// …) instead of PATH and their usual installation folders, when set: a list of folders written
/// like PATH, or empty for none. The tests that drive the app set it to a folder of their own, so they never start
/// the CLIs installed on the machine (review 2026-11-18, B20: the real `gh` kept writing in the
/// test's home after the test ended).
pub const CLI_PATH_ENV: &str = "CTRLGIT_CLI_PATH";

/// Resolves a CLI binary across PATH and common user installation directories, which a program
/// started from the desktop may not have in its PATH: `~/.local/bin` and mise's shims (also
/// missing from an AppImage's PATH), and on Windows the folders of Claude Code's and Antigravity's
/// installers, npm, Cargo, Scoop and WinGet. Only in the folders of [`CLI_PATH_ENV`] when it is
/// set.
pub fn find_cli_binary(name: &str) -> Option<PathBuf> {
    // A probe per PATH folder and install folder: counted on the window's thread (M3).
    crate::git::exec::disk_read("a CLI looked up on PATH", || find_cli_binary_counted(name))
}

/// [`find_cli_binary`], once counted.
fn find_cli_binary_counted(name: &str) -> Option<PathBuf> {
    if let Some(folders) = std::env::var_os(CLI_PATH_ENV) {
        // Empty: nowhere (`which` would read an empty entry as the current folder).
        if folders.is_empty() {
            return None;
        }
        let cwd = std::env::current_dir().ok()?;
        return which::which_in(name, Some(folders), cwd).ok();
    }
    find_installed_binary(name)
}

/// [`find_cli_binary`] without [`CLI_PATH_ENV`]: for the tools CtrlGit itself needs (`curl`),
/// which the tests run as the app does.
fn find_installed_binary(name: &str) -> Option<PathBuf> {
    if let Ok(p) = which::which(name) {
        return Some(p);
    }
    let var = |key: &str| std::env::var_os(key).map(PathBuf::from);
    // On Windows the installers write to the profile (USERPROFILE), whatever HOME says: CtrlGit
    // sets HOME to git's home, which may be a network share (launch_env::git_home_to_set).
    let home = if cfg!(windows) {
        var("USERPROFILE").or_else(|| var("HOME"))
    } else {
        var("HOME")
    };
    cli_candidates(
        name,
        cfg!(windows),
        home.as_deref(),
        var("APPDATA").as_deref(),
        var("LOCALAPPDATA").as_deref(),
    )
    .into_iter()
    .find(|candidate| candidate.is_file())
}

/// Where [`find_cli_binary`] looks after PATH, in order.
fn cli_candidates(
    name: &str,
    windows: bool,
    home: Option<&Path>,
    appdata: Option<&Path>,
    local_appdata: Option<&Path>,
) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = home {
        dirs.push(home.join(".local").join("bin"));
        if !windows {
            dirs.push(home.join(".local/share/mise/shims"));
        }
        dirs.push(home.join(".gemini").join("antigravity").join("bin"));
        dirs.push(home.join(".cargo").join("bin"));
        if windows {
            dirs.push(home.join("scoop").join("shims"));
        }
    }
    if windows {
        if let Some(appdata) = appdata {
            dirs.push(appdata.join("npm"));
        }
        if let Some(local) = local_appdata {
            dirs.push(local.join("mise").join("shims"));
            dirs.push(local.join("Microsoft").join("WinGet").join("Links"));
        }
    } else {
        dirs.extend(["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"].map(PathBuf::from));
    }
    // A program on Windows has an extension; npm installs a `.cmd` next to a shell script
    // without one, which Windows cannot start.
    let names: Vec<String> = if windows {
        ["exe", "cmd", "bat"]
            .iter()
            .map(|ext| format!("{name}.{ext}"))
            .collect()
    } else {
        vec![name.to_string()]
    };
    dirs.iter()
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .collect()
}

pub fn parse_azure_devops_coords(project_path: &str) -> Option<(String, String, String)> {
    let trimmed = project_path.trim_matches('/');
    if let Some((left, repo)) = trimmed.split_once("/_git/") {
        if let Some((org, project)) = left.rsplit_once('/') {
            return Some((org.to_string(), project.to_string(), repo.to_string()));
        } else {
            return Some((left.to_string(), left.to_string(), repo.to_string()));
        }
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() >= 4 && parts[0] == "v3" {
        return Some((
            parts[1].to_string(),
            parts[2].to_string(),
            parts[3].to_string(),
        ));
    }
    if parts.len() >= 3 {
        return Some((
            parts[0].to_string(),
            parts[1].to_string(),
            parts[2].to_string(),
        ));
    }
    if parts.len() == 2 {
        return Some((
            parts[0].to_string(),
            parts[1].to_string(),
            parts[1].to_string(),
        ));
    }
    None
}

pub fn is_gh_installed() -> bool {
    static GH_INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *GH_INSTALLED.get_or_init(|| find_cli_binary("gh").is_some())
}

/// A server of an account in *Settings → Cloud & Forge Integrations*: a remote on its host is on
/// its service, whatever the host's name says.
#[derive(Debug, Clone, PartialEq, Eq)]
struct KnownServer {
    kind: crate::hosting::HostingKind,
    /// The server's name ([`crate::config::forge_host_name`]): `git.corp`.
    name: String,
    /// Its HTTP(S) port: the one in the account's URL, or its scheme's.
    port: u16,
    /// Where its web pages start, as [`ForgeRemoteInfo::host`] keeps it: `git.corp:8443/bitbucket`,
    /// `http://git.corp` (the scheme only when it is not https).
    base: String,
    /// The path the server is served under (`bitbucket`), without slashes; empty at the root.
    path: String,
}

/// The servers of the accounts of Settings, by host: what [`parse_forge_url_with`] looks at
/// before a host's name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForgeHosts {
    servers: Vec<KnownServer>,
}

/// What [`ForgeHosts`] knows of a host.
enum ServerMatch<'a> {
    /// No account is on that host.
    Unknown,
    /// The account the remote is on.
    One(&'a KnownServer),
    /// Accounts of different services are on that host, and the remote's port doesn't tell
    /// which: the URL's shape and the host's name decide.
    Ambiguous,
}

impl ForgeHosts {
    /// The self-hosted servers of `integrations` that are turned on. The cloud services are
    /// known by their names already.
    pub fn from_integrations(integrations: &crate::config::IntegrationsConfig) -> Self {
        let servers = integrations
            .custom_hosts
            .iter()
            .filter(|account| account.enabled && !account.host.trim().is_empty())
            .filter_map(|account| {
                let kind = account.kind?;
                if kind.is_cloud() {
                    return None;
                }
                // The server's own address, as its API is reached: a page pasted from the
                // browser keeps only the server's path.
                let web_base = crate::hosting::HostingApi::new(
                    kind,
                    &account.host,
                    crate::hosting::Credential::Anonymous,
                )
                .web_base;
                let (scheme, host_port, path, _) = normalize_forge_endpoint(&web_base, "");
                let name = crate::config::forge_host_name(&host_port);
                if name.is_empty() {
                    return None;
                }
                Some(KnownServer {
                    kind,
                    port: url_port(&host_port).unwrap_or(if scheme == "http" { 80 } else { 443 }),
                    base: host_string(&scheme, &host_port, &path),
                    name,
                    path,
                })
            })
            .collect();
        Self { servers }
    }

    /// No server is known.
    pub fn is_empty(&self) -> bool {
        self.servers.is_empty()
    }

    /// The account the server `name` belongs to, reached on `http_port` (an HTTP(S) remote's
    /// port; `None` over SSH, whose port says nothing of the web server's).
    fn server_for(&self, name: &str, http_port: Option<u16>) -> ServerMatch<'_> {
        let found: Vec<&KnownServer> = self.servers.iter().filter(|s| s.name == name).collect();
        let one_service = |servers: &[&KnownServer]| {
            servers.windows(2).all(|pair| {
                ForgeProvider::from_hosting(pair[0].kind)
                    == ForgeProvider::from_hosting(pair[1].kind)
            })
        };
        if found.is_empty() {
            return ServerMatch::Unknown;
        }
        if let Some(port) = http_port {
            let on_port: Vec<&KnownServer> =
                found.iter().copied().filter(|s| s.port == port).collect();
            if !on_port.is_empty() && one_service(&on_port) {
                return ServerMatch::One(on_port[0]);
            }
        }
        if one_service(&found) {
            ServerMatch::One(found[0])
        } else {
            ServerMatch::Ambiguous
        }
    }
}

static KNOWN_FORGE_HOSTS: std::sync::RwLock<Option<std::sync::Arc<ForgeHosts>>> =
    std::sync::RwLock::new(None);

/// The servers of the accounts of Settings as last read or saved ([`remember_forge_hosts`]):
/// an answer from memory, cheap enough for every frame. Empty until the settings are read.
pub fn known_forge_hosts() -> std::sync::Arc<ForgeHosts> {
    KNOWN_FORGE_HOSTS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

/// Keeps the servers of `integrations` for [`known_forge_hosts`]: called whenever the settings
/// are read from or written to their file.
pub fn remember_forge_hosts(integrations: &crate::config::IntegrationsConfig) {
    let hosts = ForgeHosts::from_integrations(integrations);
    let mut known = KNOWN_FORGE_HOSTS.write().unwrap_or_else(|e| e.into_inner());
    if known.as_deref() != Some(&hosts) {
        *known = Some(std::sync::Arc::new(hosts));
    }
}

/// The port `host_port` (`git.corp:8443`, `[::1]:8080`) names, if any.
fn url_port(host_port: &str) -> Option<u16> {
    let host_port = host_port.rsplit_once('@').map_or(host_port, |(_, h)| h);
    if host_port.starts_with('[') {
        return host_port
            .rsplit_once("]:")
            .and_then(|(_, port)| port.parse().ok());
    }
    host_port
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse().ok())
}

/// A server's address as [`ForgeRemoteInfo::host`] keeps it: host, port and path, with the
/// scheme only when it is not https.
fn host_string(scheme: &str, host_port: &str, path: &str) -> String {
    let at = if path.is_empty() {
        host_port.to_string()
    } else {
        format!("{host_port}/{path}")
    };
    if scheme.eq_ignore_ascii_case("http") {
        format!("http://{at}")
    } else {
        at
    }
}

/// Where the web pages of the server `host` (as [`ForgeRemoteInfo::host`] keeps it) start:
/// `https://git.corp/bitbucket`, `http://git.corp:7990`.
pub fn forge_web_base(host: &str) -> String {
    let host = host.trim().trim_end_matches('/');
    if host.starts_with("http://") || host.starts_with("https://") {
        host.to_string()
    } else {
        format!("https://{host}")
    }
}

/// A remote URL taken apart.
struct RemoteUrl {
    /// `https`, `http`, `ssh`, `git`, or `scp` for git's `user@host:path`.
    scheme: &'static str,
    /// The host as [`ForgeRemoteInfo::host`] keeps it: with its port for HTTP(S)
    /// (`git.corp:8443`), without it otherwise.
    host: String,
    /// The port the URL names, if any.
    port: Option<u16>,
    /// The path, without slashes around it nor `.git`.
    path: String,
}

/// `raw_url` (HTTPS, SSH, git:// or `user@host:path`) taken apart; `None` for a local path or a
/// URL without at least two parts in its path.
fn split_remote_url(raw_url: &str) -> Option<RemoteUrl> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let with_scheme = [
        ("https", "https://"),
        ("http", "http://"),
        ("ssh", "ssh://"),
        ("git", "git://"),
    ]
    .into_iter()
    .find_map(|(scheme, prefix)| trimmed.strip_prefix(prefix).map(|rest| (scheme, rest)));
    let (scheme, host, port, path) = if let Some((scheme, rest)) = with_scheme {
        let (host_part, path_part) = rest.split_once('/')?;
        let host_no_user = host_part
            .rsplit_once('@')
            .map(|(_, h)| h)
            .unwrap_or(host_part);
        let host = if matches!(scheme, "https" | "http") {
            // Keep host:port for HTTP/HTTPS so custom ports like :8080 or :8443 are preserved
            host_no_user
        } else {
            host_no_user.split(':').next().unwrap_or(host_no_user)
        };
        (
            scheme,
            host.to_string(),
            url_port(host_no_user),
            path_part.to_string(),
        )
    } else if let Some((left, right)) = trimmed.split_once(':') {
        if left.contains('/') || right.starts_with("//") {
            return None;
        }
        let clean_host = left.rsplit_once('@').map(|(_, h)| h).unwrap_or(left);
        ("scp", clean_host.to_string(), None, right.to_string())
    } else {
        return None;
    };

    let path = path
        .trim_matches('/')
        .strip_suffix(".git")
        .unwrap_or(path.trim_matches('/'))
        .trim_matches('/')
        .to_string();
    if path.is_empty() || !path.contains('/') {
        return None;
    }
    Some(RemoteUrl {
        scheme,
        host,
        port,
        path,
    })
}

/// Parses a Git remote URL (HTTPS, SSH, or git://) into `(ForgeProvider, host, project_path)`,
/// knowing the servers of the accounts of Settings ([`known_forge_hosts`]).
pub fn parse_forge_url(raw_url: &str) -> Option<(ForgeProvider, String, String)> {
    parse_forge_url_with(raw_url, &known_forge_hosts())
}

/// [`parse_forge_url`] with the servers `hosts`. A remote on the host of an account is on that
/// account's service, whatever the host's name says; when accounts of two services share the
/// host, an HTTP(S) remote's port tells them apart. Otherwise the host's name and the URL's
/// shape decide: `bitbucket.org`; `gitlab`, `dev.azure.com` / `visualstudio.com` / `/_git/`,
/// `github` in the name; Bitbucket Data Center's `…/scm/<project>/<repo>` over HTTP(S), its SSH
/// port 7999, or `bitbucket` in the name.
///
/// The host keeps an HTTP(S) remote's port. For a server of Settings and for Bitbucket Data
/// Center it is the server's web address (`git.corp:8443/bitbucket`, with `http://` when it is
/// not https), and the project path is the one its API names (`PROJ/repo`).
pub fn parse_forge_url_with(
    raw_url: &str,
    hosts: &ForgeHosts,
) -> Option<(ForgeProvider, String, String)> {
    let url = split_remote_url(raw_url)?;
    let name = crate::config::forge_host_name(&url.host);
    let http_port = match url.scheme {
        "https" => Some(url.port.unwrap_or(443)),
        "http" => Some(url.port.unwrap_or(80)),
        _ => None,
    };
    if let ServerMatch::One(server) = hosts.server_for(&name, http_port) {
        return Some(on_server(server, &url));
    }
    by_name_and_shape(&url, &name)
}

/// The remote `url` on the server of an account.
fn on_server(server: &KnownServer, url: &RemoteUrl) -> (ForgeProvider, String, String) {
    use crate::hosting::HostingKind as K;
    let provider = ForgeProvider::from_hosting(server.kind);
    // An HTTP(S) URL's path starts with the server's own (`bitbucket/scm/…`).
    let within = |path: &str| -> String {
        if matches!(url.scheme, "https" | "http")
            && !server.path.is_empty()
            && let Some(rest) = path
                .strip_prefix(server.path.as_str())
                .and_then(|rest| rest.strip_prefix('/'))
        {
            return rest.to_string();
        }
        path.to_string()
    };
    match server.kind {
        K::BitbucketDataCenter => (
            provider,
            server.base.clone(),
            data_center_path(&within(&url.path)),
        ),
        K::GitLabSelfManaged | K::GitHubEnterprise => {
            (provider, server.base.clone(), within(&url.path))
        }
        // Azure DevOps Server's paths name the collection and the project, which its requests
        // read from them as they did before. The host is the account's, with its scheme when it
        // is http and its web port: a server on `http://tfs:8081` is asked there, not on https,
        // and an SSH remote's pages are on the web port, not the SSH one.
        _ => {
            let host = if server.path.is_empty() {
                server.base.clone()
            } else {
                server
                    .base
                    .strip_suffix(&format!("/{}", server.path))
                    .unwrap_or(&server.base)
                    .to_string()
            };
            (provider, host, url.path.clone())
        }
    }
}

/// The `PROJ/repo` of a Bitbucket Data Center repository's path: `scm/PROJ/repo` over HTTP(S),
/// `PROJ/repo` over SSH; a personal repository's project is `~user`.
fn data_center_path(path: &str) -> String {
    path.strip_prefix("scm/").unwrap_or(path).to_string()
}

/// The service of a remote on a host no account names, from the host's name and the URL's shape.
fn by_name_and_shape(url: &RemoteUrl, name: &str) -> Option<(ForgeProvider, String, String)> {
    let path = &url.path;
    if name == "bitbucket.org" || name == "altssh.bitbucket.org" {
        // `altssh.bitbucket.org:443` is Bitbucket's SSH over the HTTPS port.
        return Some((
            ForgeProvider::Bitbucket,
            "bitbucket.org".to_string(),
            path.clone(),
        ));
    }
    let provider = if name.contains("gitlab") {
        Some(ForgeProvider::GitLab)
    } else if name.contains("dev.azure.com")
        || name.contains("visualstudio.com")
        || path.contains("/_git/")
    {
        Some(ForgeProvider::AzureDevOps)
    } else if name.contains("github") {
        Some(ForgeProvider::GitHub)
    } else {
        None
    };
    if let Some(provider) = provider {
        // An https remote with a port keeps its scheme: `host:8080` alone is read as http
        // ([`normalize_forge_endpoint`]), and a token would go there in clear text.
        let host = if url.scheme == "https" && url.port.is_some() {
            format!("https://{}", url.host)
        } else {
            url.host.clone()
        };
        return Some((provider, host, path.clone()));
    }
    // Bitbucket Data Center: `https://host[/context]/scm/PROJ/repo.git`,
    // `ssh://git@host:7999/PROJ/repo.git`.
    let web = matches!(url.scheme, "https" | "http");
    if web {
        let parts: Vec<&str> = path.split('/').collect();
        if let Some(at) = parts.iter().position(|part| *part == "scm")
            && parts.len() >= at + 3
        {
            let context = parts[..at].join("/");
            return Some((
                ForgeProvider::BitbucketDataCenter,
                host_string(url.scheme, &url.host, &context),
                parts[at + 1..].join("/"),
            ));
        }
    }
    if (url.scheme == "ssh" && url.port == Some(7999)) || name.contains("bitbucket") {
        let host = if web {
            host_string(url.scheme, &url.host, "")
        } else {
            url.host.clone()
        };
        return Some((
            ForgeProvider::BitbucketDataCenter,
            host,
            data_center_path(path),
        ));
    }
    None
}

pub fn detect_forge_provider(remotes_v: &str) -> ForgeProvider {
    for line in remotes_v.lines() {
        for token in line.split_whitespace() {
            if let Some((prov, _, _)) = parse_forge_url(token) {
                return prov;
            }
        }
    }
    let lower = remotes_v.to_lowercase();
    if lower.contains("gitlab") {
        ForgeProvider::GitLab
    } else if lower.contains("dev.azure.com")
        || lower.contains("visualstudio.com")
        || lower.contains("/_git/")
    {
        ForgeProvider::AzureDevOps
    } else if lower.contains("github") {
        ForgeProvider::GitHub
    } else if lower.contains("bitbucket.org") {
        ForgeProvider::Bitbucket
    } else {
        ForgeProvider::None
    }
}

/// The remote of `remote_details` whose pull requests are listed: `origin`, then `upstream`,
/// then the first on a service CtrlGit knows ([`parse_forge_url`]).
pub fn forge_remote_from_remotes(
    remote_details: &[crate::types::RemoteDetail],
) -> Option<ForgeRemoteInfo> {
    let hosts = known_forge_hosts();
    let info_of = |remote: &crate::types::RemoteDetail| {
        // A remote named like an option (`--upload-pack=…`) would be one to every git command
        // given its name: never the remote of a forge.
        if remote.name.starts_with('-') {
            return None;
        }
        [&remote.fetch_url, &remote.push_url]
            .into_iter()
            .flatten()
            .find_map(|url| parse_forge_url_with(url, &hosts))
            .map(|(provider, host, project_path)| ForgeRemoteInfo {
                provider,
                host,
                project_path,
                remote_name: remote.name.clone(),
            })
    };
    for preferred in ["origin", "upstream"] {
        if let Some(info) = remote_details
            .iter()
            .filter(|r| r.name == preferred)
            .find_map(info_of)
        {
            return Some(info);
        }
    }
    remote_details.iter().find_map(info_of)
}

pub fn detect_forge_from_remotes(remote_details: &[crate::types::RemoteDetail]) -> ForgeProvider {
    if let Some(info) = forge_remote_from_remotes(remote_details) {
        return info.provider;
    }
    for r in remote_details {
        for url in [&r.fetch_url, &r.push_url].into_iter().flatten() {
            let lower = url.to_lowercase();
            if lower.contains("gitlab") {
                return ForgeProvider::GitLab;
            } else if lower.contains("dev.azure.com")
                || lower.contains("visualstudio.com")
                || lower.contains("/_git/")
            {
                return ForgeProvider::AzureDevOps;
            } else if lower.contains("github") {
                return ForgeProvider::GitHub;
            }
        }
    }
    ForgeProvider::None
}
pub fn detect_repo_forge_info(root: &str) -> Option<ForgeRemoteInfo> {
    if let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) {
        for cfg in [dirs.common_dir.join("config"), dirs.git_dir.join("config")] {
            if let Ok(config_str) = std::fs::read_to_string(&cfg) {
                let mut current_remote: Option<String> = None;
                let mut candidates: Vec<ForgeRemoteInfo> = Vec::new();
                for line in config_str.lines() {
                    let t = line.trim();
                    if t.starts_with('[') && t.ends_with(']') {
                        let inner = &t[1..t.len() - 1];
                        if let Some(rest) = inner.strip_prefix("remote ") {
                            // A name git would read as an option is never a forge's remote.
                            current_remote = Some(rest.trim().trim_matches('"').to_string())
                                .filter(|name| !name.starts_with('-'));
                        } else {
                            current_remote = None;
                        }
                        continue;
                    }
                    if let Some(ref rem_name) = current_remote
                        && let Some((k, v)) = t.split_once('=')
                        && k.trim().eq_ignore_ascii_case("url")
                    {
                        let url_val = v.trim().trim_matches('"');
                        if let Some((provider, host, project_path)) = parse_forge_url(url_val) {
                            candidates.push(ForgeRemoteInfo {
                                provider,
                                host,
                                project_path,
                                remote_name: rem_name.clone(),
                            });
                        }
                    }
                }
                if let Some(orig) = candidates.iter().find(|c| c.remote_name == "origin") {
                    return Some(orig.clone());
                }
                if let Some(up) = candidates.iter().find(|c| c.remote_name == "upstream") {
                    return Some(up.clone());
                }
                if let Some(first) = candidates.into_iter().next() {
                    return Some(first);
                }
            }
        }
    }
    None
}

pub fn detect_repo_forge(root: &str) -> ForgeProvider {
    if let Some(info) = detect_repo_forge_info(root) {
        return info.provider;
    }
    if let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) {
        for cfg in [dirs.common_dir.join("config"), dirs.git_dir.join("config")] {
            if let Ok(config_str) = std::fs::read_to_string(&cfg) {
                let p = detect_forge_provider(&config_str);
                if p != ForgeProvider::None {
                    return p;
                }
            }
        }
    }
    ForgeProvider::None
}

/// The first of the environment variables `names` that holds a value.
fn env_token(names: &[&str]) -> Option<String> {
    names
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .map(|value| value.trim().to_string())
        .find(|value| !value.is_empty())
}

/// The token to send to the `provider` server `host` (a remote's host, maybe with a port): the
/// account configured for exactly that server in Settings (its token comes from the keychain,
/// [`crate::secrets`], or from memory for this session when the keychain can't be reached), then the environment variable the
/// provider's own CLI reads for that server, then the password CtrlGit saved for it in the
/// system keychain. A token meant for one server is never sent to another: the environment's
/// `GITHUB_TOKEN` goes to github.com only, `GH_ENTERPRISE_TOKEN` to the GitHub server named by
/// `GH_HOST` or listed as GitHub Enterprise in Settings, `GITLAB_TOKEN` to gitlab.com or the
/// server named by `GITLAB_HOST` or listed as GitLab Self-Managed in Settings.
pub fn get_saved_forge_token(provider: ForgeProvider, host: &str) -> Option<String> {
    let name = crate::config::forge_host_name(host);
    if name.is_empty() {
        return None;
    }
    let cfg = crate::config::load_config();
    // An account signed in with Git Credential Manager: its token of this session, or one GCM
    // gives without opening a window (this runs as soon as a repository opens).
    if let Some((kind, account)) = cfg.integrations.credential_manager_account(host) {
        if let Some(tok) = crate::hosting::gcm::shared().quiet_token(kind, account) {
            return Some(tok);
        }
    } else if let Some(tok) = cfg.integrations.token_for_host(host) {
        return Some(tok);
    }

    let configured = |account_host: &str| {
        let configured = crate::config::forge_host_name(account_host);
        !configured.is_empty() && configured == name
    };
    // A server of `kind` in Settings: since the self-hosted servers have their own list, the
    // built-in accounts are the cloud services (older files named a server there).
    let configured_server = |kind: crate::hosting::HostingKind| {
        cfg.integrations
            .servers_of(kind)
            .any(|(_, server)| configured(&server.host))
    };
    // A token of the environment or of a CLI was not given for a server that answers in clear
    // text: none goes to one on plain http (an account of Settings written with `http://` is
    // the user's own choice).
    let plain_http = normalize_forge_endpoint(host, "").0 == "http";
    let from_env = match provider {
        _ if plain_http => None,
        ForgeProvider::GitHub if name == "github.com" => env_token(&["GH_TOKEN", "GITHUB_TOKEN"]),
        // Only to the enterprise server named in Settings or `GH_HOST`: any remote whose host
        // has "github" in it is taken for GitHub, and the pull requests are read as soon as a
        // repository opens, so a downloaded repository could otherwise collect the token.
        ForgeProvider::GitHub
            if configured(&cfg.integrations.github.host)
                || configured_server(crate::hosting::HostingKind::GitHubEnterprise)
                || std::env::var("GH_HOST").is_ok_and(|h| configured(&h)) =>
        {
            env_token(&["GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN"])
        }
        ForgeProvider::GitLab
            if name == "gitlab.com"
                || configured(&cfg.integrations.gitlab.host)
                || configured_server(crate::hosting::HostingKind::GitLabSelfManaged)
                || std::env::var("GITLAB_HOST").is_ok_and(|h| configured(&h)) =>
        {
            env_token(&["GITLAB_TOKEN", "GLAB_TOKEN"])
        }
        ForgeProvider::AzureDevOps
            if name == "dev.azure.com"
                || name.ends_with(".visualstudio.com")
                || configured(&cfg.integrations.azure_devops.host)
                || configured_server(crate::hosting::HostingKind::AzureDevOpsServer) =>
        {
            env_token(&["AZURE_DEVOPS_EXT_PAT", "AZURE_DEVOPS_TOKEN"])
        }
        _ => None,
    };
    if from_env.is_some() {
        return from_env;
    }
    saved_password(host, &crate::credential_cache::SystemKeychain)
}

/// The password CtrlGit's credential helper saved in `keychain` for the HTTPS remotes of the
/// server `host`; git names the server with its port, when there is one.
fn saved_password(host: &str, keychain: &dyn crate::credential_cache::Keychain) -> Option<String> {
    let lower = host.trim().to_lowercase();
    let authority = lower
        .split_once("://")
        .map_or(lower.as_str(), |(_, rest)| rest);
    let authority = authority.split('/').next().unwrap_or(authority);
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let query = format!("protocol=https\nhost={host_port}\n\n");
    let mut cache = crate::credential_cache::CredentialCache::default();
    if let Some(ans) = cache.handle("get", &query, Some(keychain)) {
        for line in ans.lines() {
            if let Some(pw) = line.strip_prefix("password=") {
                let trimmed = pw.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

/// The `Authorization` of an Azure DevOps request: a Microsoft Entra token (a JSON Web Token,
/// `eyJ…`, what Git Credential Manager gives) as Bearer, a Personal Access Token as the password
/// of Basic authentication with an empty user.
fn azure_authorization(token: &str) -> String {
    let token = token.trim();
    if token.starts_with("eyJ") {
        format!("Bearer {token}")
    } else {
        format!("Basic {}", to_base64(format!(":{token}").as_bytes()))
    }
}

/// `value` percent-encoded for a URL's path segment or query value: everything but
/// `A-Z a-z 0-9 - _ . ~`.
pub fn url_encode_component(value: &str) -> String {
    url_encode_project_path(value)
}

fn url_encode_project_path(project_path: &str) -> String {
    let mut out = String::with_capacity(project_path.len() + 8);
    for b in project_path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

/// Where the REST API of the GitHub at `host_port` starts: `api.github.com` for GitHub.com,
/// `api.<name>.ghe.com` for GitHub Enterprise Cloud with data residency (`<name>.ghe.com`),
/// `<server>/api/v3` for GitHub Enterprise Server — always at the server's root, which is the
/// only place GitHub Enterprise Server is served from.
pub fn github_api_base(scheme: &str, host_port: &str) -> String {
    let host = host_port.to_ascii_lowercase();
    if host == "github.com" || host == "www.github.com" {
        "https://api.github.com".to_string()
    } else if host.ends_with(".ghe.com") && !host.starts_with("api.") {
        format!("https://api.{host}")
    } else {
        format!("{scheme}://{host_port}/api/v3")
    }
}

/// The hosts of the cloud services, served on https only: their tokens never go anywhere else.
fn is_cloud_service_host(name: &str) -> bool {
    matches!(
        name,
        "github.com"
            | "www.github.com"
            | "api.github.com"
            | "gitlab.com"
            | "www.gitlab.com"
            | "bitbucket.org"
            | "api.bitbucket.org"
            | "dev.azure.com"
            | "ssh.dev.azure.com"
    ) || name.ends_with(".ghe.com")
        || name.ends_with(".visualstudio.com")
}

/// Normalizes a user-provided or remote host/URL into:
/// - `scheme`: `"https"` or `"http"` (preserves `"http"` if explicitly provided or on port 8080)
/// - `host_port`: host and port, e.g. `"tfs.corp.local:8080"` or `"dev.azure.com"`
/// - `path`: subpath without leading/trailing slashes, e.g. `"tfs"`, `"tfs/DefaultCollection"`, `"myorg"`
/// - `base_url`: full base URL, e.g. `"http://tfs.corp.local:8080/tfs"`
pub fn normalize_forge_endpoint(
    raw_host: &str,
    default_domain: &str,
) -> (String, String, String, String) {
    let raw = raw_host.trim();
    if raw.is_empty() {
        return (
            "https".to_string(),
            default_domain.to_string(),
            String::new(),
            format!("https://{default_domain}"),
        );
    }

    let (scheme, rest) = if let Some(s) = raw
        .strip_prefix("http://")
        .or_else(|| raw.strip_prefix("HTTP://"))
    {
        ("http", s)
    } else if let Some(s) = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("HTTPS://"))
    {
        ("https", s)
    } else if raw.contains(":8080") || raw.contains(":80/") || raw.ends_with(":80") {
        ("http", raw)
    } else {
        ("https", raw)
    };

    let trimmed_rest = rest.trim_matches('/');
    let (host_port, path) = if let Some((h, p)) = trimmed_rest.split_once('/') {
        (h.trim(), p.trim_matches('/'))
    } else {
        (trimmed_rest.trim(), "")
    };

    let final_host = if host_port.is_empty() {
        default_domain
    } else {
        host_port
    };
    // The cloud services answer only on https, at their own port: a remote written
    // `http://github.com:80/…` or `…:8080/…` must not send an account's token in clear text,
    // or to a port another program may hold.
    let cloud = crate::config::forge_host_name(final_host);
    let (scheme, final_host) = if is_cloud_service_host(&cloud) {
        ("https", cloud.as_str())
    } else {
        (scheme, final_host)
    };
    let base_url = if path.is_empty() {
        format!("{scheme}://{final_host}")
    } else {
        format!("{scheme}://{final_host}/{path}")
    };

    (
        scheme.to_string(),
        final_host.to_string(),
        path.to_string(),
        base_url,
    )
}

pub fn to_base64(input: &[u8]) -> String {
    const CHARSET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
        out.push(CHARSET[(b0 >> 2) as usize] as char);
        out.push(CHARSET[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(CHARSET[(((b1 & 0xF) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(CHARSET[(b2 & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn split_curl_stdout(stdout: &[u8]) -> (&[u8], u16, String) {
    let mut end = stdout.len();
    while end > 0
        && (stdout[end - 1] == b'\n' || stdout[end - 1] == b'\r' || stdout[end - 1] == b' ')
    {
        end -= 1;
    }
    let trimmed = &stdout[..end];

    if let Some(pos2) = trimmed.iter().rposition(|&b| b == b'\n') {
        let eff_url = String::from_utf8_lossy(&trimmed[pos2 + 1..])
            .trim()
            .to_string();
        let remaining = &trimmed[..pos2];
        if let Some(pos1) = remaining.iter().rposition(|&b| b == b'\n') {
            let status_code = std::str::from_utf8(&remaining[pos1 + 1..])
                .unwrap_or("")
                .trim()
                .parse::<u16>()
                .unwrap_or(0);
            let body = &remaining[..pos1];
            return (body, status_code, eff_url);
        }
    }
    (stdout, 0, String::new())
}

pub fn is_html_response(body: &[u8]) -> bool {
    let head = if body.len() > 512 { &body[..512] } else { body };
    let head_str = String::from_utf8_lossy(head).to_lowercase();
    let trimmed = head_str.trim_start();
    trimmed.starts_with("<!doctype")
        || trimmed.starts_with("<html")
        || trimmed.starts_with("<?xml")
        || head_str.contains("<html")
        || head_str.contains("<head")
        || head_str.contains("<body")
}

pub fn extract_html_title(body: &[u8]) -> Option<String> {
    let s = String::from_utf8_lossy(body);
    // ASCII only: the same bytes at the same places, so its positions cut `s`. A full lowercase
    // changes the length of some letters (`İ` → `i̇`), and a page in Turkish made this panic.
    let lower = s.to_ascii_lowercase();
    if let Some(start) = lower.find("<title")
        && let Some(tag_end) = lower[start..].find('>')
    {
        let content_start = start + tag_end + 1;
        if let Some(end) = lower[content_start..].find("</title>") {
            let title = s[content_start..content_start + end].trim();
            if !title.is_empty() {
                return Some(title.to_string());
            }
        }
    }
    None
}

/// Who Azure DevOps' `connectionData` says the token belongs to. A public organization answers
/// a token it doesn't accept as an anonymous visitor (`System:PublicAccess`), not with 401.
fn azure_connection_user(val: &serde_json::Value) -> Result<String, String> {
    let user = val
        .get("authenticatedUser")
        .or_else(|| val.get("authorizedUser"));
    let anonymous = user
        .and_then(|u| u.get("descriptor"))
        .and_then(|d| d.as_str())
        .is_some_and(|d| d.starts_with("System:PublicAccess"));
    if anonymous {
        return Err("Azure DevOps: the Personal Access Token was not accepted (the organization answered as to an anonymous visitor). Check that it is valid, not expired, made for this organization, and has the 'Code: Read' scope.".to_string());
    }
    let name = user
        .and_then(|u| {
            u.get("providerDisplayName")
                .or_else(|| u.get("customDisplayName"))
                .or_else(|| u.get("uniqueName"))
        })
        .and_then(|n| n.as_str());
    Ok(match name {
        Some(name) => format!("Connected to Azure DevOps as {name}"),
        None => "Connected to Azure DevOps successfully".to_string(),
    })
}

pub fn format_http_or_html_error(
    provider_name: &str,
    status_code: u16,
    effective_url: &str,
    body: &[u8],
) -> String {
    let title = extract_html_title(body);
    let is_signin = effective_url.contains("_signin")
        || effective_url.contains("login")
        || title.as_deref().is_some_and(|t| {
            t.to_lowercase().contains("sign in") || t.to_lowercase().contains("login")
        });

    if is_signin || status_code == 203 || status_code == 401 {
        let scopes = match provider_name {
            "GitHub" => {
                "'repo' for a classic token, or 'Pull requests: Read' for a fine-grained one"
            }
            "GitLab" => "'read_api' (or 'api')",
            _ => "'Code: Read'",
        };
        let answer = if is_signin {
            " and returned a login page"
        } else {
            ""
        };
        format!(
            "{provider_name}: Authentication failed (HTTP {status_code}). The server rejected the Personal Access Token{answer}. Check that it is valid, not expired, and has the scope it needs: {scopes}."
        )
    } else if status_code == 404 {
        format!(
            "{provider_name}: Endpoint not found (HTTP 404) at '{effective_url}'. Please verify the server domain, collection, or organization name."
        )
    } else if status_code == 403 {
        format!(
            "{provider_name}: Access forbidden (HTTP 403). The token does not have permission to access this organization or repository."
        )
    } else if let Some(t) = title {
        format!(
            "{provider_name}: Server returned an HTML page ('{t}') [HTTP {status_code}]. Check URL, collection, and token."
        )
    } else if is_html_response(body) {
        format!(
            "{provider_name}: Server returned an HTML response [HTTP {status_code}] instead of JSON. Check server URL and credentials."
        )
    } else {
        let msg = String::from_utf8_lossy(body).trim().to_string();
        if !msg.is_empty() {
            format!("{provider_name} error (HTTP {status_code}): {msg}")
        } else {
            format!("{provider_name} request failed with HTTP {status_code}")
        }
    }
}

/// `value` quoted for a curl config file, where `\\`, `\"`, `\t`, `\n`, `\r` and `\v` are the
/// escapes read inside double quotes.
fn curl_config_quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{0b}' => out.push_str("\\v"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The curl config file of one request: what [`curl_request`] writes to curl's standard input.
fn curl_config(
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    follow_redirects: bool,
    timeout_secs: u32,
) -> String {
    let mut config = String::from("silent\nshow-error\n");
    config.push_str(&curl_transfer(
        url,
        headers,
        body,
        follow_redirects,
        timeout_secs,
        "\n%{http_code}\n%{url_effective}",
    ));
    config
}

/// The options of one transfer in a curl config file, which `next` ends: what curl forgets
/// before the next one.
fn curl_transfer(
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    follow_redirects: bool,
    timeout_secs: u32,
    write_out: &str,
) -> String {
    let mut config = String::new();
    if follow_redirects {
        config.push_str("location\n");
        // A redirect never takes a request that started on https (and its token) to http.
        if url
            .get(..8)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
        {
            config.push_str("proto-redir = \"=https\"\n");
        }
    }
    config.push_str(&format!("max-time = \"{timeout_secs}\"\n"));
    config.push_str(&format!("write-out = {}\n", curl_config_quote(write_out)));
    config.push_str(&format!("url = {}\n", curl_config_quote(url)));
    for (name, value) in headers {
        config.push_str(&format!(
            "header = {}\n",
            curl_config_quote(&format!("{name}: {value}"))
        ));
    }
    if let Some(body) = body {
        config.push_str(&format!("data-binary = {}\n", curl_config_quote(body)));
    }
    config
}

/// One HTTP request with curl: a `GET`, or a `POST` of `body`. The URL (an API key may be in
/// its query), the headers (tokens) and the body reach curl on its standard input
/// (`--config -`), never on its command line, which any user of the machine can read (`ps`,
/// the task manager). The server's certificate is always checked: a token is never sent to a
/// server curl does not trust. Returns the body, the HTTP status and the URL that answered.
pub fn curl_request(
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    follow_redirects: bool,
    timeout_secs: u32,
) -> Result<(Vec<u8>, u16, String), String> {
    curl_request_stoppable(
        url,
        headers,
        body,
        follow_redirects,
        timeout_secs,
        &std::sync::atomic::AtomicBool::new(false),
    )
}

thread_local! {
    /// How many `curl` processes the requests to a service's API have started on this thread:
    /// what the tests and the benchmarks count, apart from the other tests running at once.
    static CURL_PROCESSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The `curl` processes the requests to a service's API have started on the calling thread.
pub fn curl_processes_started() -> usize {
    CURL_PROCESSES.with(|count| count.get())
}

/// [`curl_request`], which ends as soon as `cancel` is set.
pub fn curl_request_stoppable(
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    follow_redirects: bool,
    timeout_secs: u32,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(Vec<u8>, u16, String), String> {
    let config = curl_config(url, headers, body, follow_redirects, timeout_secs);
    // curl stops at `timeout_secs`, with its own message: this is only for one that hangs.
    let patience = std::time::Duration::from_secs(u64::from(timeout_secs) + 10);
    let output = run_curl_config(&config, None, patience, cancel)?;
    if !output.status.success() {
        return Err(curl_failure(&String::from_utf8_lossy(&output.stderr)));
    }

    let (body, status, eff_url) = split_curl_stdout(&output.stdout);
    Ok((body.to_vec(), status, eff_url))
}

/// The `curl` CtrlGit runs, looked up once: on PATH and in the usual folders
/// ([`find_installed_binary`]), each a file probe the antivirus of a corporate machine slows
/// down. Not kept while it is not found, so a curl installed later is found.
fn curl_binary() -> PathBuf {
    static FOUND: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    if let Some(found) = FOUND.get() {
        return found.clone();
    }
    match find_installed_binary("curl") {
        Some(found) => FOUND.get_or_init(|| found).clone(),
        None => PathBuf::from("curl"),
    }
}

/// Runs curl with `config` on its standard input, in `folder` when given.
fn run_curl_config(
    config: &str,
    folder: Option<&Path>,
    patience: std::time::Duration,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<std::process::Output, String> {
    use crate::git::exec::{RunStop, run_stoppable};
    let mut cmd = Command::new(curl_binary());
    crate::git::exec::hide_console_window(&mut cmd);
    // `-q` first: not `~/.curlrc`, whose `insecure` would turn off the certificate check.
    cmd.args(["-q", "--config", "-"]);
    if let Some(folder) = folder {
        cmd.current_dir(folder);
    }
    CURL_PROCESSES.with(|count| count.set(count.get() + 1));
    run_stoppable(cmd, config.as_bytes(), patience, cancel).map_err(|stop| match stop {
        RunStop::Failed(error) => format!("Failed to run curl: {error}"),
        RunStop::TimedOut => "The request timed out".to_string(),
        RunStop::Cancelled => "The request was cancelled".to_string(),
    })
}

/// What to say of a transfer curl could not make, from its message.
fn curl_failure(message: &str) -> String {
    let message = message.trim();
    if message.to_lowercase().contains("certificate") {
        return format!(
            "{message}. The server's certificate is not trusted: add your organization's \
             certificate authority to the system's trusted certificates (or point \
             CURL_CA_BUNDLE to it)."
        );
    }
    if message.is_empty() {
        "HTTP request failed".into()
    } else {
        message.to_string()
    }
}

/// How many transfers of [`curl_get_many`] run at once: a few, to spare the server (GitHub
/// refuses more than 100 at once from one account, and asks integrations not to crowd it).
pub const CURL_PARALLEL_MAX: usize = 4;

/// `GET`s of `urls` with the same `headers`, by one `curl` process, [`CURL_PARALLEL_MAX`] at a
/// time on as many connections, each kept alive for the next: the answer of each, in the order
/// of `urls`, as [`curl_request_stoppable`] gives it. A curl older than 7.66 (2019) does not
/// know `parallel`, which a config file only warns about: it makes them one after the other,
/// still in one process.
///
/// Each answer goes to a file of a private temporary folder (transfers made at once would mix
/// on curl's output), read and deleted before this returns: about 12 ms a page on Windows with
/// its antivirus, which a server answering a page in more than 20 ms gives back many times
/// over. The URLs and headers reach curl on its standard input, as in [`curl_request`].
pub fn curl_get_many(
    urls: &[String],
    headers: &[(&str, &str)],
    follow_redirects: bool,
    timeout_secs: u32,
    cancel: &std::sync::atomic::AtomicBool,
) -> Vec<Result<(Vec<u8>, u16, String), String>> {
    if urls.is_empty() {
        return Vec::new();
    }
    let folder = match crate::mergetool::private_temp_dir("ctrlgit-api") {
        Ok(folder) => TempFolder(folder),
        Err(error) => {
            let message = format!("Could not make a temporary folder for the answers: {error}");
            return urls.iter().map(|_| Err(message.clone())).collect();
        }
    };
    // One line per transfer: `<file> <status> <url> <curl's error>`, in the order they end.
    // The file is the transfer's number; a URL curl was given has no space.
    let write_out = "%{filename_effective} %{http_code} %{url_effective} %{errormsg}\n";
    // `parallel-immediate`: the connections at once, instead of waiting for the first answer to
    // see whether the server multiplexes (HTTP/2), which the curl of Windows doesn't ask for:
    // pages 2-5 of a group on gitlab.com in 1.2-1.4 s instead of 1.9-2.4 s (3.7-4.6 s in turn).
    let mut config = format!(
        "silent\nshow-error\nparallel\nparallel-max = {CURL_PARALLEL_MAX}\nparallel-immediate\n"
    );
    for (index, url) in urls.iter().enumerate() {
        if index > 0 {
            config.push_str("next\n");
        }
        config.push_str(&curl_transfer(
            url,
            headers,
            None,
            follow_redirects,
            timeout_secs,
            write_out,
        ));
        config.push_str(&format!("output = \"{index}\"\n"));
    }
    // Each transfer may take `timeout_secs`, then curl stops it with its own message: this is
    // only for one that hangs, so as long as a curl that makes them in turn may take.
    let patience = std::time::Duration::from_secs(u64::from(timeout_secs) * urls.len() as u64 + 10);
    let output = match run_curl_config(&config, Some(&folder.0), patience, cancel) {
        Ok(output) => output,
        Err(error) => return urls.iter().map(|_| Err(error.clone())).collect(),
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut answers: Vec<Result<(Vec<u8>, u16, String), String>> =
        urls.iter().map(|_| Err(curl_failure(&stderr))).collect();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let mut parts = line.splitn(4, ' ');
        let (Some(file), Some(status), Some(url)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Some(index) = file.parse::<usize>().ok().filter(|i| *i < urls.len()) else {
            continue;
        };
        let status: u16 = status.parse().unwrap_or(0);
        let error = parts.next().unwrap_or_default().trim();
        answers[index] = if !error.is_empty() {
            // Stopped, perhaps after part of the answer (`max-time`).
            Err(curl_failure(error))
        } else if status == 0 {
            // No answer, from a curl older than 7.75, which doesn't know `errormsg`: all it
            // said.
            Err(curl_failure(&stderr))
        } else {
            // curl makes the file at the first byte: an empty answer leaves none.
            let body = std::fs::read(folder.0.join(index.to_string())).unwrap_or_default();
            Ok((body, status, url.to_string()))
        };
    }
    answers
}

/// A folder deleted with what it holds when dropped.
struct TempFolder(PathBuf);

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Whether the text typed in a filter of pull requests (the sidebar's, the *Pull Requests*
/// window's), trimmed and lowercased, finds `pr`: in its title, author or branches, or as its
/// number. A number with a sign (`!12` or `#12`, either one whatever the service writes, since
/// hands type `#` by habit) is that number only, the one a click on a pull request asks for, or
/// the text of a title that names it ("Revert #12"); bare digits are found in the number too,
/// as in the other fields.
pub fn pull_request_matches(pr: &PullRequestItem, filter_lower: &str) -> bool {
    if filter_lower.is_empty() {
        return true;
    }
    let number = pr.number.to_string();
    let numbered = filter_lower
        .strip_prefix('!')
        .or_else(|| filter_lower.strip_prefix('#'))
        .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));
    let number_found = match numbered {
        Some(digits) => digits.trim_start_matches('0') == number,
        None => number.contains(filter_lower),
    };
    number_found
        || pr.title.to_lowercase().contains(filter_lower)
        || pr.author.to_lowercase().contains(filter_lower)
        || pr.head_ref.to_lowercase().contains(filter_lower)
        || pr.base_ref.to_lowercase().contains(filter_lower)
}

/// Whether `url`, which came from a forge server (a pull request's page), is a web page to open
/// in the browser: `https://` or `http://` only. Anything else (`file:`, `smb:`, a protocol an
/// application registered) would make the system open whatever the server chose.
pub fn is_web_url(url: &str) -> bool {
    let url = url.trim();
    ["https://", "http://"].iter().any(|scheme| {
        url.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
            && url.len() > scheme.len()
    })
}

/// The web page where the service of `provider` at `host` creates a pull request from `head`
/// into `base` (branch names, without a remote) in `project` ([`parse_forge_url`]'s host and
/// project path).
/// - GitHub: `/compare/<base>...<head>?expand=1`;
/// - GitLab: `/-/merge_requests/new` with the source and target branches;
/// - Azure DevOps: `/_git/<repo>/pullrequestcreate`;
/// - Bitbucket Cloud: `/pull-requests/new?source=<head>&dest=<base>`;
/// - Bitbucket Data Center: `/projects/<P>/repos/<r>/pull-requests?create` with the source and
///   target branches, the page its own push hint opens (`/users/<u>/repos/<r>/…` for a personal
///   repository, `~u`).
pub fn create_pull_request_url(
    provider: ForgeProvider,
    host: &str,
    project: &str,
    head: &str,
    base: &str,
) -> String {
    let q = url_encode_component;
    let path = |s: &str| {
        s.split('/')
            .map(url_encode_component)
            .collect::<Vec<_>>()
            .join("/")
    };
    let web = forge_web_base(host);
    match provider {
        ForgeProvider::GitHub => {
            // `owner:branch` names a fork's branch (git forbids `:` in a branch's name).
            let head = match head.split_once(':') {
                Some((owner, branch)) => format!("{}:{}", q(owner), path(branch)),
                None => path(head),
            };
            format!("{web}/{project}/compare/{}...{head}?expand=1", path(base))
        }
        ForgeProvider::GitLab => format!(
            "{web}/{project}/-/merge_requests/new?merge_request%5Bsource_branch%5D={}&merge_request%5Btarget_branch%5D={}",
            q(head),
            q(base)
        ),
        ForgeProvider::AzureDevOps => {
            let (org, proj, repo_name) = parse_azure_devops_coords(project).unwrap_or((
                String::new(),
                String::new(),
                project.to_string(),
            ));
            if !org.is_empty() && !proj.is_empty() {
                format!(
                    "{web}/{org}/{proj}/_git/{repo_name}/pullrequestcreate?sourceRef={}&targetRef={}",
                    q(head),
                    q(base)
                )
            } else {
                format!(
                    "{web}/{project}/pullrequestcreate?sourceRef={}&targetRef={}",
                    q(head),
                    q(base)
                )
            }
        }
        ForgeProvider::Bitbucket => format!(
            "{web}/{project}/pull-requests/new?source={}&dest={}",
            q(head),
            q(base)
        ),
        ForgeProvider::BitbucketDataCenter => {
            let (owner, repo) = project.rsplit_once('/').unwrap_or(("", project));
            let place = match owner.strip_prefix('~') {
                Some(user) => format!("users/{}", q(user)),
                None => format!("projects/{}", q(owner)),
            };
            format!(
                "{web}/{place}/repos/{}/pull-requests?create&sourceBranch={}&targetBranch={}",
                q(repo),
                q(&format!("refs/heads/{head}")),
                q(&format!("refs/heads/{base}"))
            )
        }
        ForgeProvider::None => format!("{web}/{project}"),
    }
}

/// A `GET` of a forge's REST API, following redirects.
pub fn run_forge_curl(
    url: &str,
    headers: &[(&str, &str)],
) -> Result<(Vec<u8>, u16, String), String> {
    curl_request(url, headers, None, true, 12)
}

/// A `GET` of GitLab's REST API with `token`: as `Authorization: Bearer`, which GitLab takes for
/// personal, project and OAuth tokens alike and curl never carries to another host on a
/// redirect; on a 401, once more as `PRIVATE-TOKEN` (older servers), which curl would carry,
/// so that request follows no redirect.
fn gitlab_request(
    url: &str,
    headers: &[(&str, &str)],
    token: &str,
) -> Result<(Vec<u8>, u16, String), String> {
    let bearer = format!("Bearer {token}");
    let mut with_token = headers.to_vec();
    with_token.push(("Authorization", &bearer));
    let res = run_forge_curl(url, &with_token)?;
    if res.1 != 401 {
        return Ok(res);
    }
    let mut with_token = headers.to_vec();
    with_token.push(("PRIVATE-TOKEN", token));
    match curl_request(url, &with_token, None, false, 12) {
        Ok(retry) if retry.1 < 400 && !is_html_response(&retry.0) => Ok(retry),
        _ => Ok(res),
    }
}

/// Why a service's REST API gave no list: its HTTP status (0 when no answer came) and the
/// sentence to show.
#[derive(Debug)]
struct RestFailure {
    status: u16,
    message: String,
}

impl From<String> for RestFailure {
    fn from(message: String) -> Self {
        Self { status: 0, message }
    }
}

/// What the PULL REQUESTS section says when the CLI (`cli`, its error, if it ran) and then the
/// REST API both failed. The CLI's sign-in matters only when CtrlGit has no token for the server
/// and the server refused to answer without one (401, 403, or 404, which GitHub and GitLab answer
/// for a private repository asked about without a token: roadmap cleanup of 2026-12-05, R784):
/// then its error comes first, with its `gh auth login`. Otherwise the server's own answer alone,
/// since signing in to the CLI would change nothing (review 2026-11-18, M29: "gh auth login"
/// with a token, or on a 500).
fn list_failure(cli: Option<String>, has_token: bool, rest: RestFailure) -> String {
    match cli {
        Some(cli) if !has_token && matches!(rest.status, 401 | 403 | 404) => {
            let first_line = cli.lines().next().unwrap_or(&cli);
            format!("{first_line} ({})", rest.message)
        }
        _ => rest.message,
    }
}

/// The pull requests of `project_path` on the GitHub server `host`, from its REST API, with
/// `token` if there is one: without it if the server refuses it (a public repository).
fn fetch_github_prs_via_rest(
    host: &str,
    project_path: &str,
    state_filter: &str,
    token: Option<String>,
) -> Result<Vec<PullRequestItem>, RestFailure> {
    let rest_state = match state_filter.to_lowercase().as_str() {
        "all" => "all",
        "closed" | "merged" => "closed",
        _ => "open",
    };
    let (scheme, host_port, _, _) = normalize_forge_endpoint(host, "github.com");
    let api_base = github_api_base(&scheme, &host_port);
    let url = format!("{api_base}/repos/{project_path}/pulls?state={rest_state}&per_page=50");

    let run_curl_gh = |token: Option<&str>| -> Result<(Vec<u8>, u16, String), String> {
        let mut headers = vec![
            ("Accept", "application/vnd.github+json"),
            ("User-Agent", "CtrlGit"),
        ];
        let tok_str;
        if let Some(t) = token {
            tok_str = format!("Bearer {t}");
            headers.push(("Authorization", &tok_str));
        }

        run_forge_curl(&url, &headers)
    };

    let (body, status, eff_url) = if let Some(ref tok) = token {
        let res = run_curl_gh(Some(tok))?;
        if res.1 == 401 || (is_html_response(&res.0) && res.1 >= 400) {
            run_curl_gh(None)?
        } else {
            res
        }
    } else {
        run_curl_gh(None)?
    };

    if is_html_response(&body) || status >= 400 {
        return Err(RestFailure {
            status,
            message: format_http_or_html_error("GitHub", status, &eff_url, &body),
        });
    }

    Ok(parse_github_rest_pr_list(&body, state_filter)?)
}

/// The merge requests of `project_path` on the GitLab server `host`, from its REST API, with
/// `token` if there is one: without it if the server refuses it (a public project).
fn fetch_gitlab_mrs_via_rest(
    host: &str,
    project_path: &str,
    state_filter: &str,
    token: Option<String>,
) -> Result<Vec<PullRequestItem>, RestFailure> {
    let glab_state = match state_filter.to_lowercase().as_str() {
        "all" => "all",
        "closed" => "closed",
        "merged" => "merged",
        _ => "opened",
    };
    let encoded_proj = url_encode_project_path(project_path);
    let (_, _, _, base_url) = normalize_forge_endpoint(host, "gitlab.com");
    let url = format!(
        "{base_url}/api/v4/projects/{encoded_proj}/merge_requests?state={glab_state}&per_page=50"
    );

    let run_curl_gl = |token: Option<&str>| -> Result<(Vec<u8>, u16, String), String> {
        let headers = [("Accept", "application/json"), ("User-Agent", "CtrlGit")];
        match token {
            Some(token) => gitlab_request(&url, &headers, token),
            None => run_forge_curl(&url, &headers),
        }
    };

    let (body, status, eff_url) = if let Some(ref tok) = token {
        let res = run_curl_gl(Some(tok))?;
        if res.1 == 401 || (is_html_response(&res.0) && res.1 >= 400) {
            run_curl_gl(None)?
        } else {
            res
        }
    } else {
        run_curl_gl(None)?
    };

    if is_html_response(&body) || status >= 400 {
        return Err(RestFailure {
            status,
            message: format_http_or_html_error("GitLab", status, &eff_url, &body),
        });
    }

    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body)
        && let Some(msg) = v
            .get("message")
            .or_else(|| v.get("error"))
            .and_then(|m| m.as_str())
    {
        return Err(format!("GitLab ({host}): {msg}").into());
    }

    Ok(parse_glab_mr_list(&body)?)
}

pub fn test_forge_connection(
    provider: ForgeProvider,
    host: &str,
    username: Option<&str>,
    token: &str,
) -> Result<String, String> {
    let clean_token = token.trim();
    if clean_token.is_empty() {
        return Err("Personal Access Token cannot be empty".to_string());
    }
    let clean_user = username.unwrap_or("").trim();

    match provider {
        ForgeProvider::GitHub => {
            let (scheme, host_port, _, _) = normalize_forge_endpoint(host, "github.com");
            let url = format!("{}/user", github_api_base(&scheme, &host_port));
            let bearer_str = format!("Bearer {clean_token}");
            let headers = [
                ("Accept", "application/vnd.github+json"),
                ("User-Agent", "CtrlGit"),
                ("Authorization", bearer_str.as_str()),
            ];

            let (body, status, eff_url) = run_forge_curl(&url, &headers)?;

            if is_html_response(&body) || status >= 400 {
                return Err(format_http_or_html_error("GitHub", status, &eff_url, &body));
            }

            let val: serde_json::Value = serde_json::from_slice(&body)
                .map_err(|e| format!("Failed to parse GitHub response: {e}"))?;
            if let Some(msg) = val.get("message").and_then(|m| m.as_str()) {
                return Err(format!("GitHub error: {msg}"));
            }
            let login = val
                .get("login")
                .and_then(|l| l.as_str())
                .unwrap_or("authenticated user");
            let name = val.get("name").and_then(|n| n.as_str());
            if let Some(display_name) = name {
                Ok(format!("Connected as @{login} ({display_name})"))
            } else {
                Ok(format!("Connected as @{login}"))
            }
        }
        ForgeProvider::GitLab => {
            let (_, _, _, base_url) = normalize_forge_endpoint(host, "gitlab.com");
            let url = format!("{base_url}/api/v4/user");
            let headers = [("Accept", "application/json"), ("User-Agent", "CtrlGit")];
            let (body, status, eff_url) = gitlab_request(&url, &headers, clean_token)?;
            if is_html_response(&body) || status >= 400 {
                return Err(format_http_or_html_error("GitLab", status, &eff_url, &body));
            }

            let val: serde_json::Value = serde_json::from_slice(&body)
                .map_err(|e| format!("Failed to parse GitLab response: {e}"))?;
            if let Some(msg) = val
                .get("message")
                .or_else(|| val.get("error"))
                .and_then(|m| m.as_str())
            {
                return Err(format!("GitLab error: {msg}"));
            }
            let username = val
                .get("username")
                .and_then(|u| u.as_str())
                .unwrap_or("authenticated user");
            let name = val.get("name").and_then(|n| n.as_str());
            if let Some(display_name) = name {
                Ok(format!("Connected as @{username} ({display_name})"))
            } else {
                Ok(format!("Connected as @{username}"))
            }
        }
        ForgeProvider::AzureDevOps => {
            let (_, host_port, path, base_url) = normalize_forge_endpoint(host, "dev.azure.com");
            let b64_auth = azure_authorization(clean_token);

            // Build candidate URLs
            let mut candidates: Vec<String> = Vec::new();
            if host_port.eq_ignore_ascii_case("dev.azure.com") {
                if !path.is_empty() {
                    candidates.push(format!("{base_url}/_apis/connectionData"));
                } else if !clean_user.is_empty() {
                    candidates.push(format!(
                        "https://dev.azure.com/{clean_user}/_apis/connectionData"
                    ));
                } else {
                    return Err(
                        "Azure DevOps (dev.azure.com) requires your organization name. Enter it in 'Host / Server Domain' (e.g. dev.azure.com/your-org) or in 'Account Username / Organization'.".to_string()
                    );
                }
            } else {
                // Azure DevOps Server (on-premises) or visualstudio.com
                if !path.is_empty() {
                    candidates.push(format!("{base_url}/_apis/connectionData"));
                    if !clean_user.is_empty() && !path.ends_with(clean_user) {
                        candidates.push(format!("{base_url}/{clean_user}/_apis/connectionData"));
                    }
                    if path.eq_ignore_ascii_case("tfs") {
                        candidates
                            .push(format!("{base_url}/DefaultCollection/_apis/connectionData"));
                    }
                } else {
                    if !clean_user.is_empty() {
                        candidates.push(format!("{base_url}/{clean_user}/_apis/connectionData"));
                    }
                    candidates.push(format!("{base_url}/_apis/connectionData"));
                    candidates.push(format!("{base_url}/tfs/_apis/connectionData"));
                    candidates.push(format!(
                        "{base_url}/tfs/DefaultCollection/_apis/connectionData"
                    ));
                    candidates.push(format!("{base_url}/DefaultCollection/_apis/connectionData"));
                }
            }

            let headers = [
                ("Accept", "application/json"),
                ("User-Agent", "CtrlGit"),
                ("Authorization", b64_auth.as_str()),
            ];

            let mut last_err = None;

            for candidate_url in &candidates {
                let res = match run_forge_curl(candidate_url, &headers) {
                    Ok(r) => r,
                    Err(e) => {
                        last_err = Some(e);
                        continue;
                    }
                };

                let (body, status, eff_url) = res;
                if is_html_response(&body) || status >= 400 {
                    last_err = Some(format_http_or_html_error(
                        "Azure DevOps",
                        status,
                        &eff_url,
                        &body,
                    ));
                    // If authentication failure, don't keep probing other endpoints
                    if status == 401 || status == 203 || eff_url.contains("_signin") {
                        break;
                    }
                    continue;
                }

                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&body) {
                    if let Some(msg) = val.get("message").and_then(|m| m.as_str()) {
                        last_err = Some(format!("Azure DevOps error: {msg}"));
                        continue;
                    }
                    return azure_connection_user(&val);
                } else {
                    last_err = Some("Azure DevOps returned an unparseable response".to_string());
                }
            }

            Err(last_err.unwrap_or_else(|| {
                "Could not connect to Azure DevOps server. Please check the URL and token."
                    .to_string()
            }))
        }
        ForgeProvider::Bitbucket | ForgeProvider::BitbucketDataCenter => {
            let kind = if provider == ForgeProvider::Bitbucket {
                crate::hosting::HostingKind::Bitbucket
            } else {
                crate::hosting::HostingKind::BitbucketDataCenter
            };
            let account = crate::config::ForgeAccountConfig {
                host: host.to_string(),
                username: clean_user.to_string(),
                kind: Some(kind),
                ..Default::default()
            };
            crate::hosting::test_account(kind, &account, clean_token).map(|(sentence, _)| sentence)
        }
        ForgeProvider::None => Err("No forge provider selected".to_string()),
    }
}

/// The API of the Bitbucket server of `info`, signed with what answers for that server: the
/// account of Settings (its token, or Git Credential Manager's without opening a window), else
/// the password CtrlGit saved for its HTTPS remotes; nothing for a public repository.
pub fn bitbucket_api(info: &ForgeRemoteInfo) -> crate::hosting::HostingApi {
    use crate::hosting::{Credential, HostingApi, HostingKind};
    let kind = if info.provider == ForgeProvider::Bitbucket {
        HostingKind::Bitbucket
    } else {
        HostingKind::BitbucketDataCenter
    };
    let cfg = crate::config::load_config();
    let integrations = &cfg.integrations;
    if let Some((found, account)) = integrations.credential_manager_account(&info.host)
        && found == kind
    {
        let token = crate::hosting::gcm::shared()
            .quiet_token(kind, account)
            .unwrap_or_default();
        return HostingApi::new(kind, &info.host, Credential::for_token(kind, "", &token));
    }
    if let Some((_, account)) = integrations
        .token_accounts_for_host(&info.host)
        .into_iter()
        .find(|(found, _)| *found == kind)
    {
        let mut api = HostingApi::for_account(kind, account, &account.token);
        if kind == HostingKind::BitbucketDataCenter {
            // The remote's server, as recognized: the account may name another of its pages.
            let at = HostingApi::new(kind, &info.host, Credential::Anonymous);
            api = api.at(&at.web_base, &at.api_base);
        }
        return api;
    }
    let token = get_saved_forge_token(info.provider, &info.host).unwrap_or_default();
    HostingApi::new(kind, &info.host, Credential::for_token(kind, "", &token))
}

/// The pull requests of the Bitbucket repository `project_path` through `api`, in
/// `state_filter`. A token the server refuses is tried once more without it (a public
/// repository); a failure without a token says that an account is needed.
pub fn list_bitbucket_pull_requests(
    api: &crate::hosting::HostingApi,
    project_path: &str,
    state_filter: &str,
) -> Result<Vec<PullRequestItem>, String> {
    let listed = crate::hosting::bitbucket_pull_requests(api, project_path, state_filter);
    match listed {
        Ok(listing) => Ok(listing.items),
        Err(error) if api.is_signed_in() && error.is_unauthorized() => {
            crate::hosting::bitbucket_pull_requests(
                &api.without_credential(),
                project_path,
                state_filter,
            )
            .map(|listing| listing.items)
            .map_err(|_| error.message)
        }
        Err(error) if !api.is_signed_in() && matches!(error.status, Some(401 | 403 | 404)) => {
            let server = api
                .web_base
                .split_once("://")
                .map_or(api.web_base.as_str(), |(_, rest)| rest);
            // No token went: "the token was refused" would mislead.
            Err(format!(
                "{}: without an account the server answered HTTP {} (a private repository, or one that does not exist). Add an account for {server} in Settings → Cloud & Forge Integrations to list its pull requests.",
                api.kind.label(),
                error.status.unwrap_or_default()
            ))
        }
        Err(error) => Err(error.message),
    }
}

/// The full id of each pull request's head commit that the repository at `root` has, where the
/// service gave it abbreviated (Bitbucket Cloud's list gives 12 characters): the CI marks of the
/// pull requests and of the graph then share one status per commit. Read in process (no git
/// process); an id the repository does not have, or that names more than one object, stays as
/// it came.
pub fn complete_head_commits(root: &str, items: &mut [PullRequestItem]) {
    for item in items.iter_mut() {
        let short = item.head_sha.trim().to_ascii_lowercase();
        if !(7..40).contains(&short.len()) || !short.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        if let Ok(full) = crate::git::inproc::resolve_commit(root, &short)
            && full.starts_with(&short)
        {
            item.head_sha = full;
        }
    }
}

/// The pull requests of `project_path` (`org/project/_git/repo`) on the Azure DevOps server
/// `host`, from its REST API, with `token` if there is one.
fn fetch_azure_devops_prs_via_rest(
    host: &str,
    project_path: &str,
    state_filter: &str,
    token: Option<String>,
) -> Result<Vec<PullRequestItem>, String> {
    let az_state = match state_filter.to_lowercase().as_str() {
        "all" => "all",
        "merged" => "completed",
        "closed" => "abandoned",
        _ => "active",
    };
    let (org, project, repo) = parse_azure_devops_coords(project_path)
        .unwrap_or_else(|| ("".to_string(), "".to_string(), project_path.to_string()));
    if org.is_empty() || project.is_empty() {
        return Err(
            "Could not determine organization and project for Azure DevOps URL".to_string(),
        );
    }

    let (scheme, host_port, path_prefix, _) = normalize_forge_endpoint(host, "dev.azure.com");
    let full_prefix = if !path_prefix.is_empty() && !org.starts_with(&path_prefix) {
        format!("{path_prefix}/{org}/{project}")
    } else {
        format!("{org}/{project}")
    };

    let url = format!(
        "{scheme}://{host_port}/{full_prefix}/_apis/git/repositories/{repo}/pullrequests?searchCriteria.status={az_state}&api-version=6.0"
    );

    let mut headers = vec![("Accept", "application/json"), ("User-Agent", "CtrlGit")];
    let b64_token;
    if let Some(ref t) = token {
        b64_token = azure_authorization(t);
        headers.push(("Authorization", &b64_token));
    }

    let (body, status, eff_url) = run_forge_curl(&url, &headers)?;

    if is_html_response(&body) || status >= 400 {
        return Err(format_http_or_html_error(
            "Azure DevOps",
            status,
            &eff_url,
            &body,
        ));
    }

    parse_azure_devops_pr_list(
        &body,
        &format!("{scheme}://{host_port}"),
        &org,
        &project,
        &repo,
    )
}

/// Lists pull requests / merge requests for the repository using `gh`/`glab` CLI with automatic
/// fallback to the GitHub REST API v3 / GitLab REST API v4 via `curl`.
pub fn list_pull_requests(
    root: &str,
    provider: ForgeProvider,
    state_filter: &str,
) -> Result<Vec<PullRequestItem>, String> {
    // The service's CLI would list those of the repository above.
    if matches!(provider, ForgeProvider::GitHub | ForgeProvider::GitLab) {
        crate::git::exec::refuse_unless_git_takes_it(Path::new(root)).map_err(|e| e.to_string())?;
    }
    let remote_info = detect_repo_forge_info(root);

    match provider {
        ForgeProvider::GitHub => {
            let mut cli_err: Option<String> = None;
            if let Some(gh_bin) = find_cli_binary("gh") {
                let mut cmd = Command::new(gh_bin);
                cmd.current_dir(root);
                cmd.stdin(Stdio::null());
                cmd.env("GH_PROMPT_DISABLED", "1");
                cmd.env("GIT_TERMINAL_PROMPT", "0");
                cmd.args([
                    "pr",
                    "list",
                    "--json",
                    "number,title,headRefName,baseRefName,author,state,url,updatedAt,isDraft,headRefOid",
                    "--limit",
                    "50",
                ]);
                let state_arg = match state_filter.to_lowercase().as_str() {
                    "all" => "all",
                    "closed" => "closed",
                    "merged" => "merged",
                    _ => "open",
                };
                cmd.args(["--state", state_arg]);

                crate::git::exec::hide_console_window(&mut cmd);
                match cmd.output() {
                    Ok(output) if output.status.success() => {
                        if let Ok(items) = parse_gh_pr_list(&output.stdout) {
                            return Ok(items);
                        }
                    }
                    Ok(output) => {
                        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                        cli_err = Some(if stderr.is_empty() {
                            "gh pr list exited with failure".to_string()
                        } else {
                            stderr
                        });
                    }
                    Err(e) => {
                        cli_err = Some(format!("Failed to spawn 'gh': {e}"));
                    }
                }
            }

            if let Some(info) = remote_info.filter(|i| i.provider == ForgeProvider::GitHub) {
                let token = get_saved_forge_token(ForgeProvider::GitHub, &info.host);
                let has_token = token.is_some();
                return fetch_github_prs_via_rest(
                    &info.host,
                    &info.project_path,
                    state_filter,
                    token,
                )
                .map_err(|rest| list_failure(cli_err, has_token, rest));
            }

            Err(cli_err.unwrap_or_else(|| {
                "GitHub CLI ('gh') is not installed and no GitHub remote URL could be parsed."
                    .to_string()
            }))
        }
        ForgeProvider::GitLab => {
            let mut cli_err: Option<String> = None;
            if let Some(glab_bin) = find_cli_binary("glab") {
                let mut cmd = Command::new(glab_bin);
                cmd.current_dir(root);
                cmd.stdin(Stdio::null());
                cmd.env("GIT_TERMINAL_PROMPT", "0");
                cmd.args(["mr", "list", "-F", "json", "--per-page", "50"]);
                let state_arg = match state_filter.to_lowercase().as_str() {
                    "all" => "all",
                    "closed" => "closed",
                    "merged" => "merged",
                    _ => "opened",
                };
                cmd.args(["--state", state_arg]);

                crate::git::exec::hide_console_window(&mut cmd);
                match cmd.output() {
                    Ok(output) if output.status.success() => {
                        if let Ok(items) = parse_glab_mr_list(&output.stdout) {
                            return Ok(items);
                        }
                    }
                    Ok(output) => {
                        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                        cli_err = Some(if stderr.is_empty() {
                            "glab mr list exited with failure".to_string()
                        } else {
                            stderr
                        });
                    }
                    Err(e) => {
                        cli_err = Some(format!("Failed to spawn 'glab': {e}"));
                    }
                }
            }

            if let Some(info) = remote_info.filter(|i| i.provider == ForgeProvider::GitLab) {
                let token = get_saved_forge_token(ForgeProvider::GitLab, &info.host);
                let has_token = token.is_some();
                return fetch_gitlab_mrs_via_rest(
                    &info.host,
                    &info.project_path,
                    state_filter,
                    token,
                )
                .map_err(|rest| list_failure(cli_err, has_token, rest));
            }

            Err(cli_err.unwrap_or_else(|| {
                "GitLab CLI ('glab') is not installed and no GitLab remote URL could be parsed."
                    .to_string()
            }))
        }
        ForgeProvider::AzureDevOps => {
            if let Some(info) = remote_info.filter(|i| i.provider == ForgeProvider::AzureDevOps) {
                let token = get_saved_forge_token(ForgeProvider::AzureDevOps, &info.host);
                return fetch_azure_devops_prs_via_rest(
                    &info.host,
                    &info.project_path,
                    state_filter,
                    token,
                );
            }
            Err("No Azure DevOps remote repository information found".to_string())
        }
        ForgeProvider::Bitbucket | ForgeProvider::BitbucketDataCenter => {
            if let Some(info) = remote_info.filter(|i| i.provider == provider) {
                let mut items = list_bitbucket_pull_requests(
                    &bitbucket_api(&info),
                    &info.project_path,
                    state_filter,
                )?;
                complete_head_commits(root, &mut items);
                return Ok(items);
            }
            Err(format!("No {} remote found", provider.name()))
        }
        ForgeProvider::None => Err("No supported remote detected for this repository.".to_string()),
    }
}

/// Checks out a pull request / merge request branch locally via `gh`/`glab`/`az` CLI,
/// falling back to native `git fetch <remote> pull/<id>/head` or `merge-requests/<id>/head`.
/// Azure DevOps has no ref for a pull request's own commits: its `source_branch` is checked out
/// instead, tracking the remote one, as `az repos pr checkout` does. Bitbucket goes through git
/// alone ([`checkout_pull_request_with_git`]); `source_repo` is the fork a Bitbucket Cloud pull
/// request comes from ([`PullRequestItem::head_repo`]).
///
/// The submodules are fetched after, as with every fetch (`ops::with_submodules`). With a nested
/// repository that runs commands of its own the CLI is not used: what it runs cannot be looked at
/// first ([`crate::trust_nested`]).
///
/// Not over a repository the checkout would delete, where the pull request has a file, refused
/// before the CLI checks anything out as every checkout of CtrlGit's is ([`look_before_the_cli`]).
/// Nor while a merge, a rebase or another operation is stopped, refused before anything is fetched.
pub fn checkout_pull_request(
    root: &str,
    provider: ForgeProvider,
    number_or_id: u64,
    source_branch: Option<&str>,
    source_repo: Option<&str>,
) -> Result<String, String> {
    crate::ops::refuse_checkout_during_operation(root).map_err(|e| e.to_string())?;
    let (done, left) = crate::ops::with_submodules(root, false, || {
        check_out_pull_request(root, provider, number_or_id, source_branch, source_repo)
            .map_err(crate::error::AppError::PartlyDone)
    });
    done.map(|done| left.after(done)).map_err(|e| match e {
        crate::error::AppError::GitError(error) => error,
        e => e.to_string(),
    })
}

/// [`checkout_pull_request`], of the repository alone.
fn check_out_pull_request(
    root: &str,
    provider: ForgeProvider,
    number_or_id: u64,
    source_branch: Option<&str>,
    source_repo: Option<&str>,
) -> Result<String, String> {
    let id_str = number_or_id.to_string();
    let cli_bin = match provider {
        ForgeProvider::GitHub => find_cli_binary("gh"),
        ForgeProvider::GitLab => find_cli_binary("glab"),
        ForgeProvider::AzureDevOps => find_cli_binary("az"),
        ForgeProvider::Bitbucket | ForgeProvider::BitbucketDataCenter => None,
        ForgeProvider::None => return Err("No supported forge provider".to_string()),
    };

    // The service's CLI runs a git of its own.
    crate::git::exec::refuse_unless_git_takes_it(Path::new(root)).map_err(|e| e.to_string())?;
    let cli_bin = cli_bin.filter(|_| !crate::trust_nested::has_nested(Path::new(root)));
    let cli_bin = match cli_bin {
        Some(bin) => match look_before_the_cli(root, provider, number_or_id, &bin) {
            Look::Runs => Some(bin),
            Look::Refused(why) => return Err(why),
            Look::NotKnown { repository, why } => {
                leave_it_to_git(root, provider, number_or_id, repository.as_deref(), &why)?;
                None
            }
        },
        None => None,
    };
    if let Some(bin) = cli_bin {
        let mut cmd = service_cli(root, &bin);
        match provider {
            ForgeProvider::GitHub => {
                cmd.args(["pr", "checkout", &id_str]);
            }
            ForgeProvider::GitLab => {
                cmd.args(["mr", "checkout", &id_str]);
            }
            ForgeProvider::AzureDevOps => {
                cmd.args(["repos", "pr", "checkout", "--id", &id_str]);
            }
            ForgeProvider::Bitbucket | ForgeProvider::BitbucketDataCenter | ForgeProvider::None => {
                unreachable!()
            }
        }
        // The CLI runs git, whose messages say which files it could not update, and which
        // checks the files out without trusting the file system monitor, as every git of
        // CtrlGit's does.
        crate::git::exec::english_messages(&mut cmd);
        crate::git::exec::ignore_fsmonitor_in_environment(&mut cmd);
        if !crate::trust_nested::is_free(Path::new(root)) {
            crate::askpass::add_config_entry(&mut cmd, "fetch.recurseSubmodules", "false");
        }
        if let Ok(output) = cmd.output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            // Checked out with files git could not replace: said, not done again with git.
            let left = crate::ops::files_git_could_not_update(&stderr);
            if !left.is_empty() {
                let done = format!(
                    "Switched to {} {}{number_or_id}",
                    provider.item_name(),
                    provider.number_sign()
                );
                let submodules = crate::ops::submodules_git_could_not_update(&stderr);
                return Err(crate::ops::not_updated(
                    &done,
                    &left,
                    &submodules,
                    "pull request's",
                    None,
                )
                .to_string());
            }
            if let Some(left) = crate::ops::by_a_checkout(root, &stderr) {
                let done = format!(
                    "Checked out {} {}{number_or_id}",
                    provider.item_name(),
                    provider.number_sign()
                );
                return Ok(crate::ops::and_left(&done, Some(&left)));
            }
            return Ok(if !stdout.is_empty() {
                stdout
            } else if !stderr.is_empty() {
                stderr
            } else {
                format!(
                    "Checked out {} {}{number_or_id}",
                    provider.item_name(),
                    provider.number_sign()
                )
            });
        }
    }

    checkout_pull_request_with_git(root, provider, number_or_id, source_branch, source_repo)
}

/// The service's CLI at `bin`, to run in `root` without questions.
fn service_cli(root: &str, bin: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.current_dir(root);
    cmd.stdin(Stdio::null());
    cmd.env("GH_PROMPT_DISABLED", "1");
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    crate::git::exec::hide_console_window(&mut cmd);
    cmd
}

/// What [`look_before_the_cli`] says of a checkout by the service's CLI.
enum Look {
    /// It deletes no repository.
    Runs,
    /// It would delete one.
    Refused(String),
    /// What it would check out cannot be known, or is not here to look at. `repository`: the
    /// address of the one the pull request is for, when the CLI says it.
    NotKnown {
        repository: Option<String>,
        why: String,
    },
}

/// Lets git check pull request `number` out in place of the CLI, which looks once it has fetched;
/// refuses when git would take it from another repository than `repository`, where that number is
/// another pull request or none.
fn leave_it_to_git(
    root: &str,
    provider: ForgeProvider,
    number: u64,
    repository: Option<&str>,
    why: &str,
) -> Result<(), String> {
    let Some(repository) = repository else {
        return Ok(());
    };
    let hosts = known_forge_hosts();
    let project = |url: &str| parse_forge_url_with(url, &hosts).map(|(_, h, p)| lower(&h, &p));
    let of_git = detect_repo_forge_info(root).map(|info| lower(&info.host, &info.project_path));
    let same = match (project(repository), of_git) {
        (Some(repository), Some(of_git)) => repository == of_git,
        // An address of no service CtrlGit knows: the one remote there is.
        _ => {
            let url = crate::git::exec::git_exec(root, &["remote", "get-url", "origin"]);
            url.is_ok_and(|url| url.trim() == repository)
        }
    };
    if same {
        return Ok(());
    }
    Err(format!(
        "Nothing was checked out: {} {} is of '{repository}', which no remote here is, and its \
         commit may delete the Git repositories in this one, but could not be looked at first: \
         {why}. Add that repository as a remote, or deinitialize the submodules, then try again.",
        provider.item_name(),
        provider.numbered(number)
    ))
}

fn lower(host: &str, project: &str) -> (String, String) {
    (host.to_ascii_lowercase(), project.to_ascii_lowercase())
}

/// Whether the service's CLI at `bin` may check pull request `number` out. Refused when that would
/// delete a repository, as git, which the CLI runs, deletes a submodule's folder with the work in
/// it where the commit has a file (review of the 0.34, I5). Only with a repository in a submodule's
/// folder (read in process); in any other repository it runs, with no other process.
///
/// The CLI is asked which commit it is ([`service_pull_request`]): it alone knows which of the
/// remotes it takes, or a repository none of them is. The commit is fetched when it is not here,
/// and the CLI's own fetch then has it. Looked at too: the tip of the branch, once the pull request
/// is closed, as `gh` checks that out, which may have moved on, and always for `az`, whose answer
/// may be of an older one; and the local branch of that name, which they check out before they bring
/// it up to date. A commit pushed between this look and the CLI's fetch is not seen.
fn look_before_the_cli(root: &str, provider: ForgeProvider, number: u64, bin: &Path) -> Look {
    if !crate::ops::has_repositories(root) {
        return Look::Runs;
    }
    let git = |args: &[&str]| crate::git::exec::git_exec(root, args);
    let Some(request) = service_pull_request(root, provider, number, bin) else {
        return Look::NotKnown {
            repository: None,
            why: String::new(),
        };
    };
    let not_known = |why: &str| Look::NotKnown {
        repository: Some(request.repository.clone()),
        why: why.trim().to_string(),
    };
    let hosts = known_forge_hosts();
    let listed = crate::git::parse::parse_remotes_v(&git(&["remote", "-v"]).unwrap_or_default());
    let urls = |remote: &crate::types::RemoteDetail| -> Vec<String> {
        let urls = [&remote.fetch_url, &remote.push_url];
        urls.into_iter().flatten().cloned().collect()
    };
    // The remote whose repository `is_it` takes, by its host and its project's path there.
    let remote_of = |is_it: &dyn Fn(&str, &str) -> bool| {
        listed
            .iter()
            .filter(|remote| !remote.name.starts_with('-'))
            .find(|remote| {
                urls(remote)
                    .iter()
                    .filter_map(|url| parse_forge_url_with(url, &hosts))
                    .any(|(of, host, project)| of == provider && is_it(&host, &project))
            })
            .map(|remote| remote.name.clone())
    };
    let project = parse_forge_url_with(&request.repository, &hosts);
    let mut bases: Vec<String> = Vec::new();
    if let Some((_, host, project)) = &project {
        let is_it = |h: &str, p: &str| lower(h, p) == lower(host, project);
        bases.extend(remote_of(&is_it));
        // As the remotes of that server are reached: a private repository may be by SSH alone.
        let over_ssh = |url: &String| {
            let start = format!("git@{host}:");
            url.to_ascii_lowercase()
                .starts_with(&start.to_ascii_lowercase())
        };
        if bases.is_empty() && listed.iter().flat_map(urls).any(|url| over_ssh(&url)) {
            bases.push(format!("git@{host}:{project}.git"));
        }
    }
    if bases.is_empty() || project.is_none() || bases[0].starts_with("git@") {
        bases.push(request.repository.clone());
    }
    bases.retain(|base| !base.is_empty() && !base.starts_with('-'));
    // Where the branch is that the CLI follows: in a fork, only when a remote is that fork.
    let heads = match &request.fork {
        None => bases.clone(),
        Some(owner) => remote_of(&|_, project| {
            project
                .split_once('/')
                .is_some_and(|(of, _)| of.eq_ignore_ascii_case(owner))
        })
        .into_iter()
        .collect(),
    };
    let branch = Some(request.branch.as_str()).filter(|branch| is_plain_branch_name(branch));
    if branch.is_none() && !heads.is_empty() {
        return not_known("its branch has a name git does not take");
    }

    let has = |id: &str| git(&["cat-file", "-e", &format!("{id}^{{commit}}")]).is_ok();
    // Fetches `reference` from the first of `from` that gives it, unless `id` is here.
    let bring = |id: &str, from: &[String], reference: &str| -> Result<(), String> {
        let mut why = "its commit is no longer there".to_string();
        for from in from {
            if has(id) {
                break;
            }
            if let Err(error) = git(&["fetch", "--no-tags", from, reference]) {
                why = error.to_string();
            }
        }
        if has(id) { Ok(()) } else { Err(why) }
    };
    let reference = match provider {
        ForgeProvider::GitHub => format!("refs/pull/{number}/head"),
        ForgeProvider::GitLab => format!("refs/merge-requests/{number}/head"),
        _ => format!("refs/heads/{}", request.branch),
    };
    let mut commits = vec![request.commit.clone()];
    if let Err(why) = bring(&request.commit, &bases, &reference) {
        return not_known(&why);
    }
    let follows_the_branch = match provider {
        ForgeProvider::GitHub => !request.open,
        ForgeProvider::AzureDevOps => true,
        _ => false,
    };
    if let (true, false, Some(branch)) = (follows_the_branch, heads.is_empty(), branch) {
        let reference = format!("refs/heads/{branch}");
        let mut answer = Err("it was not asked".to_string());
        for head in &heads {
            answer = git(&["ls-remote", head, &reference]).map_err(|error| error.to_string());
            if answer.is_ok() {
                break;
            }
        }
        let answer = match answer {
            Ok(answer) => answer,
            Err(why) => return not_known(&why),
        };
        let tip = answer
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .find(|(_, name)| *name == reference)
            .map(|(id, _)| id.to_string());
        if let Some(tip) = tip {
            if let Err(why) = bring(&tip, &heads, &reference) {
                return not_known(&why);
            }
            commits.push(tip);
        }
    }

    let shown = format!("{} {}", provider.item_name(), provider.numbered(number));
    let mut seen = Vec::new();
    let mut look = || -> crate::error::AppResult<()> {
        let current = crate::git::gitdir::read_head_branch(Path::new(root));
        let local = branch
            .filter(|branch| !heads.is_empty() && current.as_deref() != Some(*branch))
            .map(|branch| (branch, format!("refs/heads/{branch}")))
            .filter(|(_, full)| crate::ops::reference_exists(root, full));
        if let Some((branch, full)) = &local {
            crate::ops::refuse_repositories_deleted(root, "HEAD", full, &format!("'{branch}'"))?;
            seen.push(crate::ops::refuse_what_a_recursive_move_deletes(
                root, full,
            )?);
            for commit in &commits {
                let after = format!("'{branch}' as {shown} has it");
                crate::ops::refuse_repositories_deleted(root, full, commit, &after)?;
            }
        }
        for commit in &commits {
            crate::ops::refuse_repositories_deleted(root, "HEAD", commit, &format!("'{shown}'"))?;
            seen.push(crate::ops::refuse_what_a_recursive_move_deletes(
                root, commit,
            )?);
        }
        Ok(())
    };
    if let Err(refused) = look() {
        return Look::Refused(refused.to_string());
    }
    if seen.contains(&crate::ops::Seen::NotInside) {
        // With `submodule.recurse` on the CLI's fetch would bring it, and its checkout move it.
        return not_known("a submodule moves to a commit that is not here yet");
    }
    Look::Runs
}

/// What the service's CLI says of a pull request it is about to check out.
struct ServicePullRequest {
    /// Its last commit, a full id.
    commit: String,
    /// Its branch, without `refs/heads/`.
    branch: String,
    /// The address of the repository it is for.
    repository: String,
    /// Whose fork the branch is in, when it is in one (empty when not known).
    fork: Option<String>,
    open: bool,
}

/// Pull request `number` as the service's CLI at `bin` sees it from `root`: `gh pr view`, `glab mr
/// view` or `az repos pr show`. `None` when it fails (no network, not signed in: its checkout would
/// too) or does not say the commit.
fn service_pull_request(
    root: &str,
    provider: ForgeProvider,
    number: u64,
    bin: &Path,
) -> Option<ServicePullRequest> {
    let number = number.to_string();
    let mut cmd = service_cli(root, bin);
    match provider {
        ForgeProvider::GitHub => cmd.args([
            "pr",
            "view",
            &number,
            "--json",
            "headRefOid,headRefName,isCrossRepository,headRepositoryOwner,state,url",
        ]),
        ForgeProvider::GitLab => cmd.args(["mr", "view", &number, "-F", "json"]),
        ForgeProvider::AzureDevOps => {
            cmd.args(["repos", "pr", "show", "--id", &number, "--output", "json"])
        }
        _ => return None,
    };
    let output = cmd.output().ok().filter(|output| output.status.success())?;
    let said: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    read_service_pull_request(provider, &said)
}

fn read_service_pull_request(
    provider: ForgeProvider,
    said: &serde_json::Value,
) -> Option<ServicePullRequest> {
    let text = |path: &str| said.pointer(path).and_then(serde_json::Value::as_str);
    let request = match provider {
        ForgeProvider::GitHub => ServicePullRequest {
            commit: text("/headRefOid")?.to_string(),
            branch: text("/headRefName")?.to_string(),
            repository: text("/url")?.rsplit_once("/pull/")?.0.to_string(),
            fork: said
                .get("isCrossRepository")?
                .as_bool()?
                .then(|| text("/headRepositoryOwner/login").unwrap_or("").to_string()),
            open: text("/state")? == "OPEN",
        },
        ForgeProvider::GitLab => ServicePullRequest {
            commit: text("/sha")?.to_string(),
            branch: text("/source_branch")?.to_string(),
            repository: text("/web_url")?
                .rsplit_once("/-/merge_requests/")?
                .0
                .to_string(),
            fork: (said.get("source_project_id")? != said.get("target_project_id")?)
                .then(String::new),
            open: text("/state")? == "opened",
        },
        ForgeProvider::AzureDevOps => ServicePullRequest {
            commit: text("/lastMergeSourceCommit/commitId")?.to_string(),
            branch: text("/sourceRefName")?
                .trim_start_matches("refs/heads/")
                .to_string(),
            repository: text("/repository/remoteUrl")
                .or_else(|| text("/repository/webUrl"))?
                .to_string(),
            fork: said
                .get("forkSource")
                .is_some_and(|fork| !fork.is_null())
                .then(String::new),
            open: text("/status")? == "active",
        },
        _ => return None,
    };
    let id = &request.commit;
    (matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(request)
}

/// Whether `branch`, a name a server gave, can go in a refspec as it is: a valid branch name
/// that cannot be read as an option or split the refspec.
fn is_plain_branch_name(branch: &str) -> bool {
    !branch.is_empty()
        && !branch.starts_with('-')
        && !branch.starts_with('/')
        && !branch.ends_with('/')
        && !branch.ends_with(".lock")
        && !branch.contains("..")
        && !branch.contains("//")
        && !branch.contains("@{")
        && !branch
            .chars()
            .any(|c| c.is_control() || " ~^:?*[\\".contains(c))
}

/// Whether `full_name` is a Bitbucket Cloud repository's `workspace/repo`, nothing else.
fn is_cloud_full_name(full_name: &str) -> bool {
    let mut parts = full_name.split('/');
    let plain = |part: Option<&str>| {
        part.is_some_and(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && !p.starts_with('-')
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
    };
    plain(parts.next()) && plain(parts.next()) && parts.next().is_none()
}

/// The URL of the Bitbucket Cloud repository `full_name` to fetch from, over SSH when the
/// repository's own remote is SSH (`git@bitbucket.org:…`), else over HTTPS.
fn bitbucket_cloud_clone_url(root: &str, remote_name: &str, full_name: &str) -> String {
    let remote_url = crate::git::exec::git_exec(
        root,
        &["config", "--get", &format!("remote.{remote_name}.url")],
    )
    .unwrap_or_default();
    let remote_url = remote_url.trim();
    let ssh = remote_url.starts_with("ssh://")
        || (!remote_url.contains("://") && remote_url.contains('@') && remote_url.contains(':'));
    if ssh {
        format!("git@bitbucket.org:{full_name}.git")
    } else {
        format!("https://bitbucket.org/{full_name}.git")
    }
}

/// What [`checkout_pull_request`] does when the provider's CLI is missing or fails: git alone.
/// GitHub's `refs/pull/<id>/head` goes to `pr-<id>`, GitLab's `refs/merge-requests/<id>/head`
/// to `mr-<id>`, Bitbucket Data Center's `refs/pull-requests/<id>/from` to `pr-<id>`, moved
/// forward like `git fetch` moves a branch. Azure DevOps and Bitbucket Cloud have no ref for a
/// pull request: its `source_branch` is checked out tracking the remote one; from a Bitbucket
/// Cloud fork (`source_repo`, `workspace/repo`) it is fetched from the fork to `pr-<id>`.
pub fn checkout_pull_request_with_git(
    root: &str,
    provider: ForgeProvider,
    number_or_id: u64,
    source_branch: Option<&str>,
    source_repo: Option<&str>,
) -> Result<String, String> {
    let remote_name = detect_repo_forge_info(root)
        .map(|i| i.remote_name)
        .unwrap_or_else(|| "origin".to_string());
    crate::ops::not_an_option(&remote_name, "remote").map_err(|e| e.to_string())?;
    let request = format!(
        "{} {}",
        provider.item_name(),
        provider.numbered(number_or_id)
    );
    let source_branch = source_branch
        .map(|b| b.trim_start_matches("refs/heads/"))
        .filter(|b| !b.is_empty());
    if provider == ForgeProvider::Bitbucket {
        let Some(branch) = source_branch.filter(|b| is_plain_branch_name(b)) else {
            return Err(
                "The pull request's source branch is not known: refresh the pull requests and try again"
                    .to_string(),
            );
        };
        if let Some(fork) = source_repo.map(str::trim).filter(|r| !r.is_empty()) {
            if !is_cloud_full_name(fork) {
                return Err(format!(
                    "'{fork}' does not name a Bitbucket repository, so the pull request was not fetched from it"
                ));
            }
            let url = bitbucket_cloud_clone_url(root, &remote_name, fork);
            return fetch_into_branch(
                root,
                &url,
                &format!("refs/heads/{branch}"),
                &format!("pr-{number_or_id}"),
                fork,
                &request,
            );
        }
    }
    if matches!(
        provider,
        ForgeProvider::AzureDevOps | ForgeProvider::Bitbucket
    ) && let Some(branch) = source_branch
    {
        if !is_plain_branch_name(branch) {
            return Err(format!("'{branch}' is not a branch name git can fetch"));
        }
        let tracking = format!("{remote_name}/{branch}");
        let refspec = format!("+refs/heads/{branch}:refs/remotes/{tracking}");
        if crate::git::exec::git_exec(root, &["fetch", &remote_name, &refspec]).is_err() {
            let when = if provider == ForgeProvider::Bitbucket {
                "it may have been deleted when the pull request was merged or declined"
            } else {
                "it is deleted once a pull request is completed"
            };
            return Err(format!(
                "The pull request's branch '{branch}' is no longer on '{remote_name}' ({when}), so there is nothing to check out"
            ));
        }
        return crate::ops::checkout(root, &tracking).map_err(|e| match e {
            crate::error::AppError::PartlyDone(left) => left,
            e => format!("Failed to checkout '{branch}': {e}"),
        });
    }
    let (refspec, local_branch) = match provider {
        ForgeProvider::GitHub => (
            format!("refs/pull/{number_or_id}/head"),
            format!("pr-{number_or_id}"),
        ),
        ForgeProvider::GitLab => (
            format!("refs/merge-requests/{number_or_id}/head"),
            format!("mr-{number_or_id}"),
        ),
        ForgeProvider::AzureDevOps => (
            format!("refs/pull/{number_or_id}/merge"),
            format!("pr-{number_or_id}"),
        ),
        // Data Center keeps each pull request's commits, from a fork too, in the target
        // repository.
        ForgeProvider::BitbucketDataCenter => (
            format!("refs/pull-requests/{number_or_id}/from"),
            format!("pr-{number_or_id}"),
        ),
        ForgeProvider::Bitbucket => {
            return Err(
                "The pull request's source branch is not known: refresh the pull requests and try again"
                    .to_string(),
            );
        }
        ForgeProvider::None => return Err("No supported forge provider".to_string()),
    };
    fetch_into_branch(
        root,
        &remote_name,
        &refspec,
        &local_branch,
        &remote_name,
        &request,
    )
}

/// Fetches `refspec` from `remote` (a remote's name or a URL, called `shown` in messages) into
/// the branch `local_branch` and checks it out. The branch is created, or moved forward, like
/// `git fetch` moves a branch: never reset over commits made on it here (what `checkout -B`
/// would do). `request`: the pull request, as a refusal names it.
fn fetch_into_branch(
    root: &str,
    remote: &str,
    refspec: &str,
    local_branch: &str,
    shown: &str,
    request: &str,
) -> Result<String, String> {
    // The remote is a name from the repository's config or a URL: never an option to git.
    crate::ops::not_an_option(remote, "remote").map_err(|e| e.to_string())?;
    crate::ops::not_an_option(refspec, "refspec").map_err(|e| e.to_string())?;
    let current = crate::git::gitdir::read_head_branch(Path::new(root));
    if current.as_deref() == Some(local_branch) {
        crate::git::exec::git_exec(root, &["fetch", remote, refspec])
            .map_err(|e| format!("Failed to fetch {refspec} from '{shown}': {e}"))?;
        crate::ops::refuse_repositories_a_fast_forward_deletes(root, "FETCH_HEAD", request)
            .and_then(|()| crate::ops::refuse_a_fast_forward_over_untracked(root, "FETCH_HEAD"))
            .map_err(|e| format!("'{local_branch}' was not updated: {e}"))?;
        let words = ("Updated", "updated");
        crate::ops::with_the_changes_back(root, words, "FETCH_HEAD", || {
            crate::git::exec::git_exec(root, &["merge", "--ff-only", "FETCH_HEAD"])
        })
        .map_err(|e| {
            if e.to_string().contains("Not possible to fast-forward") {
                format!("'{local_branch}' has commits the pull request does not have, so it was not updated: {e}")
            } else {
                format!("'{local_branch}' was not updated: {e}")
            }
        })?;
        return Ok(format!("Updated '{local_branch}' from {shown}"));
    }
    let into_branch = format!("{refspec}:refs/heads/{local_branch}");
    crate::git::exec::git_exec(root, &["fetch", remote, &into_branch]).map_err(|e| {
        if e.to_string().contains("non-fast-forward") || e.to_string().contains("rejected") {
            format!("'{local_branch}' already exists with commits the pull request does not have; rename or delete it first.")
        } else {
            format!("Failed to fetch {refspec} from '{shown}': {e}")
        }
    })?;
    crate::ops::checkout(root, local_branch).map_err(|e| match e {
        crate::error::AppError::PartlyDone(left) => left,
        e => format!("Failed to checkout branch '{local_branch}': {e}"),
    })?;

    Ok(format!("Checked out '{local_branch}' from {shown}"))
}

// JSON deserialization helpers
#[derive(Deserialize)]
struct GhPrJson {
    number: u64,
    title: String,
    #[serde(default)]
    author: Option<GhAuthorJson>,
    #[serde(rename = "headRefName", default)]
    head_ref_name: String,
    #[serde(rename = "baseRefName", default)]
    base_ref_name: String,
    #[serde(rename = "isDraft", default)]
    is_draft: bool,
    #[serde(default)]
    state: String,
    #[serde(default)]
    url: String,
    #[serde(rename = "updatedAt", default)]
    updated_at: String,
    #[serde(rename = "headRefOid", default)]
    head_ref_oid: String,
}

#[derive(Deserialize)]
struct GhAuthorJson {
    #[serde(default)]
    login: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

pub fn parse_gh_pr_list(json_bytes: &[u8]) -> Result<Vec<PullRequestItem>, String> {
    let raw: Vec<GhPrJson> = serde_json::from_slice(json_bytes)
        .map_err(|e| format!("Failed to parse GitHub PR JSON: {e}"))?;
    Ok(raw
        .into_iter()
        .map(|item| {
            let author = item
                .author
                .and_then(|a| a.login.or(a.name))
                .unwrap_or_else(|| "unknown".to_string());
            PullRequestItem {
                number: item.number,
                title: item.title,
                author,
                head_ref: item.head_ref_name,
                base_ref: item.base_ref_name,
                state: PullRequestState::from_str(&item.state),
                is_draft: item.is_draft,
                url: item.url,
                updated_at: item.updated_at,
                head_sha: item.head_ref_oid,
                head_repo: String::new(),
            }
        })
        .collect())
}

#[derive(Deserialize)]
struct GhRestPrJson {
    number: u64,
    title: String,
    #[serde(default)]
    user: Option<GhAuthorJson>,
    #[serde(default)]
    head: Option<GhRestRefJson>,
    #[serde(default)]
    base: Option<GhRestRefJson>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    state: String,
    #[serde(default)]
    merged_at: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    updated_at: String,
}

#[derive(Deserialize)]
struct GhRestRefJson {
    #[serde(rename = "ref", default)]
    ref_name: String,
    #[serde(default)]
    sha: String,
}

pub fn parse_github_rest_pr_list(
    json_bytes: &[u8],
    state_filter: &str,
) -> Result<Vec<PullRequestItem>, String> {
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(json_bytes)
        && let Some(msg) = v.get("message").and_then(|m| m.as_str())
    {
        return Err(format!("GitHub API: {msg}"));
    }
    let raw: Vec<GhRestPrJson> = serde_json::from_slice(json_bytes)
        .map_err(|e| format!("Failed to parse GitHub REST PR JSON: {e}"))?;
    let filter_lower = state_filter.to_lowercase();
    Ok(raw
        .into_iter()
        .filter_map(|item| {
            let state = if item.merged_at.is_some() {
                PullRequestState::Merged
            } else {
                PullRequestState::from_str(&item.state)
            };
            if filter_lower == "merged" && state != PullRequestState::Merged {
                return None;
            }
            if filter_lower == "closed" && state != PullRequestState::Closed {
                return None;
            }
            let author = item
                .user
                .and_then(|u| u.login.or(u.name))
                .unwrap_or_else(|| "unknown".to_string());
            let (head_ref, head_sha) = item.head.map(|h| (h.ref_name, h.sha)).unwrap_or_default();
            Some(PullRequestItem {
                number: item.number,
                title: item.title,
                author,
                head_ref,
                base_ref: item.base.map(|b| b.ref_name).unwrap_or_default(),
                state,
                is_draft: item.draft,
                url: item.html_url,
                updated_at: item.updated_at,
                head_sha,
                head_repo: String::new(),
            })
        })
        .collect())
}

#[derive(Deserialize)]
struct GlabMrJson {
    iid: u64,
    title: String,
    #[serde(default)]
    author: Option<GlabAuthorJson>,
    #[serde(rename = "source_branch", default)]
    source_branch: String,
    #[serde(rename = "target_branch", default)]
    target_branch: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    state: String,
    #[serde(rename = "web_url", default)]
    web_url: String,
    #[serde(rename = "updated_at", default)]
    updated_at: String,
    #[serde(default)]
    sha: Option<String>,
}

#[derive(Deserialize)]
struct GlabAuthorJson {
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

pub fn parse_glab_mr_list(json_bytes: &[u8]) -> Result<Vec<PullRequestItem>, String> {
    let raw: Vec<GlabMrJson> = serde_json::from_slice(json_bytes)
        .map_err(|e| format!("Failed to parse GitLab MR JSON: {e}"))?;
    Ok(raw
        .into_iter()
        .map(|item| {
            let author = item
                .author
                .and_then(|a| a.username.or(a.name))
                .unwrap_or_else(|| "unknown".to_string());
            PullRequestItem {
                number: item.iid,
                title: item.title,
                author,
                head_ref: item.source_branch,
                base_ref: item.target_branch,
                state: PullRequestState::from_str(&item.state),
                is_draft: item.draft,
                url: item.web_url,
                updated_at: item.updated_at,
                head_sha: item.sha.unwrap_or_default(),
                head_repo: String::new(),
            }
        })
        .collect())
}

#[derive(Deserialize)]
struct AzPrResponse {
    #[serde(default)]
    value: Vec<AzPrItemJson>,
}

#[derive(Deserialize)]
struct AzPrItemJson {
    #[serde(rename = "pullRequestId")]
    pull_request_id: u64,
    title: String,
    #[serde(default)]
    status: String,
    #[serde(rename = "createdBy", default)]
    created_by: Option<AzUserJson>,
    #[serde(rename = "sourceRefName", default)]
    source_ref_name: String,
    #[serde(rename = "targetRefName", default)]
    target_ref_name: String,
    #[serde(rename = "isDraft", default)]
    is_draft: bool,
    #[serde(rename = "creationDate", default)]
    creation_date: String,
    #[serde(rename = "lastMergeSourceCommit", default)]
    last_merge_source_commit: Option<AzCommitRefJson>,
}

#[derive(Deserialize)]
struct AzCommitRefJson {
    #[serde(rename = "commitId", default)]
    commit_id: String,
}

#[derive(Deserialize)]
struct AzUserJson {
    #[serde(rename = "displayName", default)]
    display_name: Option<String>,
    #[serde(rename = "uniqueName", default)]
    unique_name: Option<String>,
}

pub fn parse_azure_devops_pr_list(
    json_bytes: &[u8],
    host: &str,
    org: &str,
    project: &str,
    repo: &str,
) -> Result<Vec<PullRequestItem>, String> {
    if is_html_response(json_bytes) {
        return Err("Server returned an HTML page instead of JSON".to_string());
    }
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(json_bytes)
        && let Some(msg) = v.get("message").and_then(|m| m.as_str())
    {
        return Err(format!("Azure DevOps API: {msg}"));
    }
    let resp: AzPrResponse = serde_json::from_slice(json_bytes)
        .map_err(|e| format!("Failed to parse Azure DevOps PR response: {e}"))?;
    Ok(resp
        .value
        .into_iter()
        .map(|item| {
            let author = item
                .created_by
                .and_then(|u| u.display_name.or(u.unique_name))
                .unwrap_or_else(|| "unknown".to_string());
            let head_ref = item
                .source_ref_name
                .strip_prefix("refs/heads/")
                .unwrap_or(&item.source_ref_name)
                .to_string();
            let base_ref = item
                .target_ref_name
                .strip_prefix("refs/heads/")
                .unwrap_or(&item.target_ref_name)
                .to_string();
            let state = match item.status.to_ascii_lowercase().as_str() {
                "active" => PullRequestState::Open,
                "completed" => PullRequestState::Merged,
                _ => PullRequestState::Closed,
            };
            let web_url = if host.starts_with("http://") || host.starts_with("https://") {
                format!(
                    "{host}/{org}/{project}/_git/{repo}/pullrequest/{}",
                    item.pull_request_id
                )
            } else {
                format!(
                    "https://{host}/{org}/{project}/_git/{repo}/pullrequest/{}",
                    item.pull_request_id
                )
            };
            PullRequestItem {
                number: item.pull_request_id,
                title: item.title,
                author,
                head_ref,
                base_ref,
                state,
                is_draft: item.is_draft,
                url: web_url,
                updated_at: item.creation_date,
                head_sha: item
                    .last_merge_source_commit
                    .map(|c| c.commit_id)
                    .unwrap_or_default(),
                head_repo: String::new(),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {

    #[test]
    fn on_windows_clis_are_looked_for_under_userprofile_with_their_extension() {
        let home = Path::new(r"C:\Users\me");
        let found = cli_candidates(
            "claude",
            true,
            Some(home),
            Some(Path::new(r"C:\Users\me\AppData\Roaming")),
            Some(Path::new(r"C:\Users\me\AppData\Local")),
        );
        let local_bin = home.join(".local").join("bin");
        assert_eq!(
            found[0],
            local_bin.join("claude.exe"),
            "Claude Code's installer"
        );
        assert!(
            found.contains(
                &Path::new(r"C:\Users\me\AppData\Roaming")
                    .join("npm")
                    .join("claude.cmd")
            )
        );
        assert!(
            found.iter().all(|path| path.extension().is_some()),
            "{found:?}"
        );
        assert!(
            !found.iter().any(|path| path.starts_with("/usr")),
            "{found:?}"
        );

        let unix = cli_candidates("claude", false, Some(Path::new("/home/me")), None, None);
        assert_eq!(unix[0], Path::new("/home/me/.local/bin/claude"));
        assert!(unix.contains(&PathBuf::from("/usr/local/bin/claude")));
    }

    use super::*;

    #[test]
    fn only_web_addresses_from_a_server_are_opened() {
        for url in [
            "https://gitlab.com/a/b/-/merge_requests/1",
            "HTTP://host/pr/2",
            " https://x ",
        ] {
            assert!(is_web_url(url), "{url}");
        }
        for url in [
            "file:///home/me/evil.desktop",
            "smb://attacker/share/x.exe",
            "ms-msdt:/id PCWDiagnostic",
            "javascript:alert(1)",
            "https://",
            "",
        ] {
            assert!(!is_web_url(url), "{url}");
        }
    }

    #[test]
    fn a_redirect_from_https_stays_on_https() {
        assert!(
            curl_config("https://h/x", &[], None, true, 5).contains("proto-redir = \"=https\"\n")
        );
        assert!(!curl_config("http://h/x", &[], None, true, 5).contains("proto-redir"));
        assert!(!curl_config("https://h/x", &[], None, false, 5).contains("proto-redir"));
    }

    #[test]
    fn a_request_reaches_curl_as_a_config_with_its_secrets_quoted() {
        let config = curl_config(
            "https://api.example.com/x?key=s\"e cret",
            &[("Authorization", "Bearer tok\\en")],
            Some("{\"a\":\"line\\nnext\"}"),
            true,
            12,
        );
        assert!(config.contains("location\n"), "{config}");
        assert!(config.contains("max-time = \"12\"\n"), "{config}");
        assert!(
            config.contains("url = \"https://api.example.com/x?key=s\\\"e cret\"\n"),
            "{config}"
        );
        assert!(
            config.contains("header = \"Authorization: Bearer tok\\\\en\"\n"),
            "{config}"
        );
        assert!(
            config.contains("data-binary = \"{\\\"a\\\":\\\"line\\\\nnext\\\"}\"\n"),
            "{config}"
        );
        assert!(
            config.contains("write-out = \"\\n%{http_code}\\n%{url_effective}\"\n"),
            "{config}"
        );
        assert!(!curl_config("u", &[], None, false, 5).contains("location"));
    }

    #[test]
    fn test_detect_forge_provider_and_parse_url() {
        assert_eq!(
            detect_forge_provider("origin https://github.com/owner/repo.git (fetch)"),
            ForgeProvider::GitHub
        );
        assert_eq!(
            detect_forge_provider("origin git@gitlab.com:group/project.git (push)"),
            ForgeProvider::GitLab
        );
        assert_eq!(
            detect_forge_provider("origin https://gitlab.gnome.org/GNOME/gimp.git (fetch)"),
            ForgeProvider::GitLab
        );
        assert_eq!(
            detect_forge_provider("origin https://customgit.internal/repo.git (fetch)"),
            ForgeProvider::None
        );

        let parsed = parse_forge_url("https://gitlab.gnome.org/GNOME/gimp.git").unwrap();
        assert_eq!(parsed.0, ForgeProvider::GitLab);
        assert_eq!(parsed.1, "gitlab.gnome.org");
        assert_eq!(parsed.2, "GNOME/gimp");

        let parsed_ssh = parse_forge_url("git@github.com:morluto/rea.git").unwrap();
        assert_eq!(parsed_ssh.0, ForgeProvider::GitHub);
        assert_eq!(parsed_ssh.1, "github.com");
        assert_eq!(parsed_ssh.2, "morluto/rea");
    }

    #[test]
    fn test_parse_gh_pr_list() {
        let json = br#"[
            {
                "number": 101,
                "title": "Add async diff calculation",
                "author": { "login": "octocat" },
                "headRefName": "feat/async-diff",
                "baseRefName": "main",
                "isDraft": false,
                "state": "OPEN",
                "url": "https://github.com/owner/repo/pull/101",
                "updatedAt": "2026-10-30T10:00:00Z"
            },
            {
                "number": 102,
                "title": "WIP: New Theme",
                "author": null,
                "headRefName": "wip/theme",
                "baseRefName": "main",
                "isDraft": true,
                "state": "OPEN",
                "url": "https://github.com/owner/repo/pull/102",
                "updatedAt": "2026-10-31T12:00:00Z"
            }
        ]"#;

        let items = parse_gh_pr_list(json).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].number, 101);
        assert_eq!(items[0].title, "Add async diff calculation");
        assert_eq!(items[0].author, "octocat");
        assert_eq!(items[0].head_ref, "feat/async-diff");
        assert_eq!(items[0].base_ref, "main");
        assert_eq!(items[0].state, PullRequestState::Open);
        assert!(!items[0].is_draft);
        assert_eq!(items[0].url, "https://github.com/owner/repo/pull/101");

        assert_eq!(items[1].number, 102);
        assert_eq!(items[1].author, "unknown");
        assert!(items[1].is_draft);
    }

    #[test]
    fn test_parse_github_rest_pr_list() {
        let json = br#"[
            {
                "number": 8604,
                "title": "docs(mcp): list every tool",
                "user": { "login": "Plast" },
                "head": { "ref": "docs/mcp" },
                "base": { "ref": "main" },
                "draft": false,
                "state": "open",
                "merged_at": null,
                "html_url": "https://github.com/morluto/rea/pull/8604",
                "updated_at": "2026-11-01T10:00:00Z"
            }
        ]"#;
        let items = parse_github_rest_pr_list(json, "all").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].number, 8604);
        assert_eq!(items[0].author, "Plast");
        assert_eq!(items[0].head_ref, "docs/mcp");
        assert_eq!(items[0].base_ref, "main");
        assert_eq!(items[0].state, PullRequestState::Open);
    }

    #[test]
    fn a_number_is_written_and_found_as_the_service_writes_it() {
        assert_eq!(ForgeProvider::GitLab.numbered(3095), "!3095");
        assert_eq!(ForgeProvider::AzureDevOps.numbered(12), "!12");
        assert_eq!(ForgeProvider::GitHub.numbered(12), "#12");
        assert_eq!(ForgeProvider::Bitbucket.numbered(12), "#12");
        let pr = PullRequestItem {
            number: 3095,
            title: "Fix the brushes".to_string(),
            author: "ada".to_string(),
            head_ref: "brushes".to_string(),
            base_ref: "main".to_string(),
            state: PullRequestState::Open,
            is_draft: false,
            url: String::new(),
            updated_at: String::new(),
            head_sha: String::new(),
            head_repo: String::new(),
        };
        for found in [
            "", "!3095", "#3095", "3095", "309", "!03095", "brush", "ada",
        ] {
            assert!(pull_request_matches(&pr, found), "{found}");
        }
        // With a sign, that number only.
        for missed in ["!309", "#30950", "!", "#x", "3096"] {
            assert!(!pull_request_matches(&pr, missed), "{missed}");
        }
        // Or a title that names it, as before the sign was the service's.
        let revert = PullRequestItem {
            title: "Revert #12".to_string(),
            ..pr.clone()
        };
        assert!(pull_request_matches(&revert, "#12"));
        assert!(!pull_request_matches(&revert, "!12"));
    }

    #[test]
    fn test_parse_glab_mr_list() {
        let json = br#"[
            {
                "iid": 42,
                "title": "Refactor pipeline cache",
                "author": { "username": "fox", "name": "GitLab Fox" },
                "source_branch": "refactor/cache",
                "target_branch": "master",
                "draft": false,
                "state": "opened",
                "web_url": "https://gitlab.com/group/proj/-/merge_requests/42",
                "updated_at": "2026-10-29T15:30:00Z"
            }
        ]"#;

        let items = parse_glab_mr_list(json).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].number, 42);
        assert_eq!(items[0].title, "Refactor pipeline cache");
        assert_eq!(items[0].author, "fox");
        assert_eq!(items[0].head_ref, "refactor/cache");
        assert_eq!(items[0].base_ref, "master");
        assert_eq!(items[0].state, PullRequestState::Open);
        assert!(!items[0].is_draft);
    }

    #[test]
    fn an_azure_token_answered_as_anonymous_is_not_accepted() {
        let anonymous = serde_json::json!({"authenticatedUser": {"descriptor": "System:PublicAccess;aaaa", "providerDisplayName": "Anonymous"}});
        assert!(
            super::azure_connection_user(&anonymous)
                .unwrap_err()
                .contains("was not accepted")
        );
        let user = serde_json::json!({"authenticatedUser": {"descriptor": "Microsoft.IdentityModel.Claims.ClaimsIdentity;x", "providerDisplayName": "Ada"}});
        assert_eq!(
            super::azure_connection_user(&user).unwrap(),
            "Connected to Azure DevOps as Ada"
        );
    }

    #[test]
    fn test_azure_devops_parsing() {
        let (prov, host, path) =
            parse_forge_url("https://dev.azure.com/myorg/myproject/_git/myrepo").unwrap();
        assert_eq!(prov, ForgeProvider::AzureDevOps);
        assert_eq!(host, "dev.azure.com");
        assert_eq!(path, "myorg/myproject/_git/myrepo");

        let coords = parse_azure_devops_coords(&path).unwrap();
        assert_eq!(
            coords,
            (
                "myorg".to_string(),
                "myproject".to_string(),
                "myrepo".to_string()
            )
        );

        let json = br#"{
            "value": [
                {
                    "pullRequestId": 305,
                    "title": "Feature Auth Service",
                    "status": "active",
                    "createdBy": {
                        "displayName": "Jane Engineer",
                        "uniqueName": "jane@corp.invalid"
                    },
                    "sourceRefName": "refs/heads/feature/auth",
                    "targetRefName": "refs/heads/main",
                    "isDraft": false,
                    "creationDate": "2026-10-31T08:00:00Z"
                }
            ]
        }"#;

        let items =
            parse_azure_devops_pr_list(json, "dev.azure.com", "myorg", "myproject", "myrepo")
                .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].number, 305);
        assert_eq!(items[0].title, "Feature Auth Service");
        assert_eq!(items[0].author, "Jane Engineer");
        assert_eq!(items[0].head_ref, "feature/auth");
        assert_eq!(items[0].base_ref, "main");
        assert_eq!(items[0].state, PullRequestState::Open);
        assert_eq!(
            items[0].url,
            "https://dev.azure.com/myorg/myproject/_git/myrepo/pullrequest/305"
        );
    }

    #[test]
    fn test_normalize_forge_endpoint_and_base64() {
        let (s1, h1, p1, b1) = normalize_forge_endpoint(
            "http://tfs.corp.local:8080/tfs/DefaultCollection",
            "dev.azure.com",
        );
        assert_eq!(s1, "http");
        assert_eq!(h1, "tfs.corp.local:8080");
        assert_eq!(p1, "tfs/DefaultCollection");
        assert_eq!(b1, "http://tfs.corp.local:8080/tfs/DefaultCollection");

        let (s2, h2, p2, b2) =
            normalize_forge_endpoint("https://dev.azure.com/myorg/", "dev.azure.com");
        assert_eq!(s2, "https");
        assert_eq!(h2, "dev.azure.com");
        assert_eq!(p2, "myorg");
        assert_eq!(b2, "https://dev.azure.com/myorg");

        let (s3, h3, p3, b3) =
            normalize_forge_endpoint("http://gitlab.local:3000/subpath", "gitlab.com");
        assert_eq!(s3, "http");
        assert_eq!(h3, "gitlab.local:3000");
        assert_eq!(p3, "subpath");
        assert_eq!(b3, "http://gitlab.local:3000/subpath");

        // Base64 encoding
        assert_eq!(to_base64(b":my_token"), "Om15X3Rva2Vu");
        assert_eq!(to_base64(b"user:pass"), "dXNlcjpwYXNz");
    }

    #[test]
    fn test_html_response_detection_and_error_formatting() {
        let html_body = b"<!DOCTYPE html><html><head><title>Sign in to your account</title></head><body>Login</body></html>";
        assert!(is_html_response(html_body));

        let err = format_http_or_html_error(
            "Azure DevOps",
            203,
            "https://dev.azure.com/_signin",
            html_body,
        );
        assert!(err.contains("Authentication failed"));
        assert!(err.contains("Personal Access Token"));

        let not_found_html = b"<html><head><title>404 - Page not found</title></head></html>";
        let err_404 = format_http_or_html_error(
            "Azure DevOps",
            404,
            "https://dev.azure.com/fake/_apis",
            not_found_html,
        );
        assert!(err_404.contains("Endpoint not found (HTTP 404)"));

        let stdout = b"{\"user\":\"test\"}\n200\nhttps://api.github.com/user\n";
        let (body, status, url) = split_curl_stdout(stdout);
        assert_eq!(status, 200);
        assert_eq!(url, "https://api.github.com/user");
        assert_eq!(body, b"{\"user\":\"test\"}");
    }

    #[test]
    fn test_azure_devops_server_on_premise_urls() {
        // Test preserving custom port in HTTP URL
        let (prov, host, path) = parse_forge_url(
            "http://tfs.corp.local:8080/tfs/DefaultCollection/MyProject/_git/MyRepo",
        )
        .unwrap();
        assert_eq!(prov, ForgeProvider::AzureDevOps);
        assert_eq!(host, "tfs.corp.local:8080");
        assert_eq!(path, "tfs/DefaultCollection/MyProject/_git/MyRepo");

        let coords = parse_azure_devops_coords(&path).unwrap();
        assert_eq!(
            coords,
            (
                "tfs/DefaultCollection".to_string(),
                "MyProject".to_string(),
                "MyRepo".to_string()
            )
        );

        // Single-level collection format
        let coords_single = parse_azure_devops_coords("DefaultCollection/_git/MyRepo").unwrap();
        assert_eq!(
            coords_single,
            (
                "DefaultCollection".to_string(),
                "DefaultCollection".to_string(),
                "MyRepo".to_string()
            )
        );
    }
}

/// The parts of this module that read and decide, without a server.
#[cfg(test)]
mod pure_tests {
    use super::*;
    use crate::types::RemoteDetail;

    /// Review 2026-11-18, phase 10: a keychain that never answers (on Linux, a new D-Bus
    /// session without a Secret Service) left *Create Pull Request* on "Reading the commits and
    /// the account…" and PULL REQUESTS without an answer, waiting for the saved password.
    #[test]
    fn a_keychain_that_does_not_answer_leaves_the_token_out_in_bounded_time() {
        struct Silent;
        impl crate::credential_cache::Keychain for Silent {
            fn read(&self, _: &str) -> Result<Option<String>, String> {
                std::thread::sleep(std::time::Duration::from_secs(60));
                Ok(Some("late".into()))
            }
            fn write(&self, _: &str, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn delete(&self, _: &str) -> Result<(), String> {
                Ok(())
            }
        }
        // What `SystemKeychain` is, with a shorter limit than its 5 s.
        let keychain = crate::credential_cache::BoundedKeychain::new(
            &Silent,
            std::time::Duration::from_millis(300),
        );
        let (tx, rx) = crossbeam_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send(saved_password("github.com", &keychain));
        });
        let answer = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the saved password is given up on when the keychain does not answer");
        assert_eq!(answer, None);
    }

    #[test]
    fn each_provider_has_its_names() {
        let names: Vec<_> = [
            ForgeProvider::GitHub,
            ForgeProvider::GitLab,
            ForgeProvider::AzureDevOps,
            ForgeProvider::None,
        ]
        .iter()
        .map(|p| (p.name(), p.cli_name(), p.item_name()))
        .collect();
        assert_eq!(
            names,
            [
                ("GitHub", "gh", "Pull Request"),
                ("GitLab", "glab", "Merge Request"),
                ("Azure DevOps", "az", "Pull Request"),
                ("Git Forge", "git", "Pull Request"),
            ]
        );
    }

    #[test]
    fn a_state_is_read_whatever_its_case_and_anything_else_is_closed() {
        for (text, state) in [
            ("OPEN", PullRequestState::Open),
            ("opened", PullRequestState::Open),
            ("Merged", PullRequestState::Merged),
            ("closed", PullRequestState::Closed),
            ("locked", PullRequestState::Closed),
            ("", PullRequestState::Closed),
        ] {
            assert_eq!(PullRequestState::from_str(text), state, "{text}");
        }
        assert_eq!(PullRequestState::Open.label(), "Open");
        assert_eq!(PullRequestState::Closed.label(), "Closed");
        assert_eq!(PullRequestState::Merged.label(), "Merged");
    }

    #[test]
    fn remote_urls_of_every_form_give_their_provider_host_and_project() {
        let gh = ForgeProvider::GitHub;
        let gl = ForgeProvider::GitLab;
        let az = ForgeProvider::AzureDevOps;
        for (url, provider, host, path) in [
            ("https://github.com/o/r.git", gh, "github.com", "o/r"),
            ("https://user:pw@github.com/o/r/", gh, "github.com", "o/r"),
            (
                "http://github.corp:8080/o/r.git",
                gh,
                "github.corp:8080",
                "o/r",
            ),
            ("ssh://git@github.com:22/o/r.git", gh, "github.com", "o/r"),
            ("git://gitlab.com/g/sub/p.git", gl, "gitlab.com", "g/sub/p"),
            (
                "git@gitlab.example.org:g/p.git",
                gl,
                "gitlab.example.org",
                "g/p",
            ),
            ("  https://gitlab.com/g/p  ", gl, "gitlab.com", "g/p"),
            (
                "git@ssh.dev.azure.com:v3/org/proj/repo",
                az,
                "ssh.dev.azure.com",
                "v3/org/proj/repo",
            ),
            (
                "https://org.visualstudio.com/proj/_git/repo",
                az,
                "org.visualstudio.com",
                "proj/_git/repo",
            ),
            (
                "https://tfs.corp/coll/proj/_git/repo",
                az,
                "tfs.corp",
                "coll/proj/_git/repo",
            ),
        ] {
            assert_eq!(
                parse_forge_url(url),
                Some((provider, host.to_string(), path.to_string())),
                "{url}"
            );
        }
        for url in [
            "",
            "   ",
            "https://github.com",
            "https://github.com/onlyowner",
            "https://bitbucket.org/onlyworkspace",
            "https://git.example.org/team/app.git",
            "/home/me/repo",
            "C:/repos/github/r",
            "host://x",
            "file:///srv/github/o/r.git",
        ] {
            assert_eq!(parse_forge_url(url), None, "{url}");
        }
    }

    #[test]
    fn a_provider_is_found_by_url_and_then_by_name_alone() {
        assert_eq!(
            detect_forge_provider("upstream\thttps://dev.azure.com/o/p/_git/r (fetch)"),
            ForgeProvider::AzureDevOps
        );
        // No URL parses: the names are enough.
        assert_eq!(
            detect_forge_provider("[remote \"x\"]\n\turl = gitlab"),
            ForgeProvider::GitLab
        );
        assert_eq!(
            detect_forge_provider("url = something.visualstudio.com"),
            ForgeProvider::AzureDevOps
        );
        assert_eq!(
            detect_forge_provider("url = mygithub"),
            ForgeProvider::GitHub
        );
        assert_eq!(detect_forge_provider(""), ForgeProvider::None);
    }

    fn remote(name: &str, fetch: Option<&str>, push: Option<&str>) -> RemoteDetail {
        RemoteDetail {
            name: name.to_string(),
            fetch_url: fetch.map(str::to_string),
            push_url: push.map(str::to_string),
        }
    }

    #[test]
    fn origin_then_upstream_name_the_provider_before_the_other_remotes() {
        let remotes = [
            remote("fork", Some("https://gitlab.com/me/r.git"), None),
            remote("upstream", Some("https://github.com/them/r.git"), None),
            remote("origin", None, Some("git@dev.azure.com:v3/o/p/r")),
        ];
        assert_eq!(
            detect_forge_from_remotes(&remotes),
            ForgeProvider::AzureDevOps,
            "origin's push URL"
        );
        assert_eq!(
            detect_forge_from_remotes(&remotes[..2]),
            ForgeProvider::GitHub,
            "upstream before the others"
        );
        assert_eq!(
            detect_forge_from_remotes(&remotes[..1]),
            ForgeProvider::GitLab
        );
        // Names alone, when no URL parses.
        for (url, provider) in [
            ("gitlab", ForgeProvider::GitLab),
            ("x/_git/y", ForgeProvider::AzureDevOps),
            ("github", ForgeProvider::GitHub),
            ("/srv/repo.git", ForgeProvider::None),
        ] {
            assert_eq!(
                detect_forge_from_remotes(&[remote("other", Some(url), None)]),
                provider,
                "{url}"
            );
        }
        assert_eq!(detect_forge_from_remotes(&[]), ForgeProvider::None);
    }

    /// A repository with only a `.git` folder and the config given, removed when dropped.
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    impl Scratch {
        fn root(&self) -> String {
            self.0.to_string_lossy().into_owned()
        }
    }
    fn repo_with_config(name: &str, remotes: &str) -> Scratch {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_forge_{name}_{}_{nanos}",
            std::process::id()
        ));
        let git = dir.join(".git");
        std::fs::create_dir_all(git.join("refs")).unwrap();
        std::fs::create_dir_all(git.join("objects")).unwrap();
        std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(
            git.join("config"),
            format!("[core]\n\tbare = false\n{remotes}"),
        )
        .unwrap();
        Scratch(dir)
    }

    #[test]
    fn the_repository_forge_comes_from_origin_then_upstream_then_the_first_remote() {
        let all = repo_with_config(
            "all",
            "[remote \"fork\"]\n\turl = https://gitlab.com/me/r.git\n\
             [remote \"upstream\"]\n\turl = https://github.com/them/r.git\n\
             [remote \"origin\"]\n\tURL = \"git@github.com:me/r.git\"\n\
             [branch \"main\"]\n\turl = https://gitlab.com/not/a-remote.git\n",
        );
        assert_eq!(
            detect_repo_forge_info(&all.root()),
            Some(ForgeRemoteInfo {
                provider: ForgeProvider::GitHub,
                host: "github.com".to_string(),
                project_path: "me/r".to_string(),
                remote_name: "origin".to_string(),
            })
        );
        let upstream = repo_with_config(
            "upstream",
            "[remote \"fork\"]\n\turl = https://gitlab.com/me/r.git\n\
             [remote \"upstream\"]\n\turl = https://dev.azure.com/o/p/_git/r\n",
        );
        let info = detect_repo_forge_info(&upstream.root()).expect("a forge");
        assert_eq!(
            (info.provider, info.remote_name.as_str()),
            (ForgeProvider::AzureDevOps, "upstream")
        );
        let first = repo_with_config(
            "first",
            "[remote \"fork\"]\n\turl = https://gitlab.com/me/r.git\n",
        );
        assert_eq!(
            detect_repo_forge_info(&first.root()).map(|i| i.remote_name),
            Some("fork".to_string())
        );
        assert_eq!(detect_repo_forge(&first.root()), ForgeProvider::GitLab);

        // No URL parses: the config's text names the provider.
        let named = repo_with_config("named", "[remote \"origin\"]\n\turl = gitlab:\n");
        assert_eq!(detect_repo_forge_info(&named.root()), None);
        assert_eq!(detect_repo_forge(&named.root()), ForgeProvider::GitLab);
        let none = repo_with_config("none", "[remote \"origin\"]\n\turl = /srv/r.git\n");
        assert_eq!(detect_repo_forge(&none.root()), ForgeProvider::None);
        let missing = std::env::temp_dir().join("ctrlgit_forge_no_such_repository");
        assert_eq!(
            detect_repo_forge(&missing.to_string_lossy()),
            ForgeProvider::None
        );
    }

    #[test]
    fn azure_coordinates_come_from_every_form_of_its_paths() {
        let three = |a: &str, b: &str, c: &str| Some((a.to_string(), b.to_string(), c.to_string()));
        assert_eq!(
            parse_azure_devops_coords("v3/org/proj/repo"),
            three("org", "proj", "repo")
        );
        assert_eq!(
            parse_azure_devops_coords("/org/proj/repo/"),
            three("org", "proj", "repo")
        );
        assert_eq!(
            parse_azure_devops_coords("proj/repo"),
            three("proj", "repo", "repo")
        );
        assert_eq!(parse_azure_devops_coords("repo"), None);
        assert_eq!(parse_azure_devops_coords(""), None);
    }

    #[test]
    fn a_path_segment_is_percent_encoded_but_for_the_unreserved_characters() {
        assert_eq!(url_encode_component("aZ09-_.~"), "aZ09-_.~");
        assert_eq!(
            url_encode_component("group/sub proj?&é"),
            "group%2Fsub%20proj%3F%26%C3%A9"
        );
        assert_eq!(url_encode_component(""), "");
    }

    #[test]
    fn an_endpoint_without_a_scheme_is_https_unless_it_names_an_http_port() {
        let n = |raw: &str| normalize_forge_endpoint(raw, "gitlab.com");
        let four = |a: &str, b: &str, c: &str, d: &str| {
            (a.to_string(), b.to_string(), c.to_string(), d.to_string())
        };
        assert_eq!(n(""), four("https", "gitlab.com", "", "https://gitlab.com"));
        assert_eq!(
            n("  "),
            four("https", "gitlab.com", "", "https://gitlab.com")
        );
        assert_eq!(
            n("gitlab.corp"),
            four("https", "gitlab.corp", "", "https://gitlab.corp")
        );
        assert_eq!(
            n("tfs.corp:8080/tfs"),
            four("http", "tfs.corp:8080", "tfs", "http://tfs.corp:8080/tfs")
        );
        assert_eq!(
            n("tfs.corp:80"),
            four("http", "tfs.corp:80", "", "http://tfs.corp:80")
        );
        assert_eq!(
            n("HTTPS://Host.corp/a/b/"),
            four("https", "Host.corp", "a/b", "https://Host.corp/a/b")
        );
        assert_eq!(n("HTTP://h"), four("http", "h", "", "http://h"));
        assert_eq!(
            n("https:///"),
            four("https", "gitlab.com", "", "https://gitlab.com")
        );
    }

    #[test]
    fn base64_pads_the_last_group() {
        for (input, encoded) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (&[0xff, 0xfe, 0x00][..], "//4A"),
        ] {
            assert_eq!(to_base64(input), encoded, "{input:?}");
        }
    }

    #[test]
    fn curl_output_is_split_into_body_status_and_url() {
        let (body, status, url) = split_curl_stdout(b"a\nb\r\n404\r\nhttps://h/x\r\n \n");
        assert_eq!(
            (body, status, url.as_str()),
            (&b"a\nb\r"[..], 404, "https://h/x")
        );
        // An empty body.
        let (body, status, url) = split_curl_stdout(b"\n200\nhttps://h\n");
        assert_eq!((body, status, url.as_str()), (&b""[..], 200, "https://h"));
        // Not what curl writes: given back whole, without a status.
        for odd in [&b"just a body"[..], b"one\nline", b""] {
            assert_eq!(split_curl_stdout(odd), (odd, 0, String::new()));
        }
        let (_, status, _) = split_curl_stdout(b"x\nnot-a-number\nu\n");
        assert_eq!(status, 0);
    }

    #[test]
    fn html_is_told_from_json_and_its_title_read() {
        for html in [
            &b"  <!DOCTYPE html><p>x"[..],
            b"<HTML>",
            b"<?xml version=\"1.0\"?><x/>",
            b"garbage<head></head>",
            b"text then <body>",
        ] {
            assert!(is_html_response(html), "{}", String::from_utf8_lossy(html));
        }
        assert!(!is_html_response(br#"{"html": "no tag"}"#));
        assert!(!is_html_response(b""));
        // Only the first 512 bytes are looked at.
        let late = [vec![b' '; 600], b"<html>".to_vec()].concat();
        assert!(!is_html_response(&late));

        assert_eq!(
            extract_html_title(b"<html><TITLE lang=\"en\"> Sign In </TITLE></html>").as_deref(),
            Some("Sign In")
        );
        assert_eq!(extract_html_title(b"<title>  </title>"), None);
        // Letters whose lowercase is longer than they are, before and in the title.
        assert_eq!(
            extract_html_title("<html><head><meta name=\"İİİ\"><title>GİRİŞ</title>".as_bytes())
                .as_deref(),
            Some("GİRİŞ")
        );
        assert_eq!(extract_html_title(b"<title>never closed"), None);
        assert_eq!(extract_html_title(b"<p>no title</p>"), None);
    }

    #[test]
    fn azure_names_the_user_from_the_first_name_it_has() {
        let said = |v: serde_json::Value| azure_connection_user(&v).unwrap();
        assert_eq!(
            said(serde_json::json!({"authorizedUser": {"customDisplayName": "Bo"}})),
            "Connected to Azure DevOps as Bo"
        );
        assert_eq!(
            said(serde_json::json!({"authenticatedUser": {"uniqueName": "bo@corp"}})),
            "Connected to Azure DevOps as bo@corp"
        );
        assert_eq!(
            said(serde_json::json!({"authenticatedUser": {"id": "1"}})),
            "Connected to Azure DevOps successfully"
        );
        assert_eq!(
            said(serde_json::json!({})),
            "Connected to Azure DevOps successfully"
        );
    }

    #[test]
    fn every_http_failure_is_put_in_words() {
        let e = |provider: &str, status: u16, url: &str, body: &str| {
            format_http_or_html_error(provider, status, url, body.as_bytes())
        };
        let github = e("GitHub", 401, "https://api.github.com/user", "");
        assert!(
            github.contains("Authentication failed (HTTP 401)"),
            "{github}"
        );
        assert!(github.contains("'repo' for a classic token"), "{github}");
        assert!(!github.contains("login page"), "{github}");
        let gitlab = e("GitLab", 200, "https://gl/users/sign_in?login=1", "<html>");
        assert!(gitlab.contains("'read_api' (or 'api')"), "{gitlab}");
        assert!(gitlab.contains("returned a login page"), "{gitlab}");
        let titled = e(
            "GitLab",
            200,
            "https://gl/x",
            "<title>Login - GitLab</title>",
        );
        assert!(titled.contains("returned a login page"), "{titled}");
        assert!(e("Azure DevOps", 203, "u", "").contains("'Code: Read'"));

        assert!(e("GitLab", 403, "u", "").contains("Access forbidden (HTTP 403)"));
        assert!(
            e("GitLab", 404, "https://gl/api/v4/x", "")
                .contains("Endpoint not found (HTTP 404) at 'https://gl/api/v4/x'")
        );
        assert_eq!(
            e(
                "GitHub",
                502,
                "u",
                "<html><title>Bad Gateway</title></html>"
            ),
            "GitHub: Server returned an HTML page ('Bad Gateway') [HTTP 502]. Check URL, collection, and token."
        );
        assert!(
            e("GitHub", 500, "u", "<html><body>oops</body></html>")
                .contains("an HTML response [HTTP 500] instead of JSON")
        );
        assert_eq!(
            e("GitHub", 422, "u", " {\"message\":\"Validation Failed\"} "),
            "GitHub error (HTTP 422): {\"message\":\"Validation Failed\"}"
        );
        assert_eq!(
            e("GitHub", 500, "u", "  "),
            "GitHub request failed with HTTP 500"
        );
    }

    #[test]
    fn every_escape_curl_reads_in_quotes_is_written() {
        assert_eq!(
            curl_config_quote("a\tb\nc\rd\u{0b}e\\f\"g é"),
            "\"a\\tb\\nc\\rd\\ve\\\\f\\\"g é\""
        );
        assert_eq!(curl_config_quote(""), "\"\"");
        assert!(curl_config("HTTPS://h", &[], None, true, 1).contains("proto-redir"));
        assert!(!curl_config("https:", &[], None, true, 1).contains("proto-redir"));
    }

    #[test]
    fn a_list_that_cannot_be_read_is_an_error_and_missing_fields_have_defaults() {
        assert!(
            parse_gh_pr_list(b"{}")
                .unwrap_err()
                .contains("GitHub PR JSON")
        );
        assert!(
            parse_glab_mr_list(b"[{]")
                .unwrap_err()
                .contains("GitLab MR JSON")
        );
        assert!(
            parse_github_rest_pr_list(b"not json", "all")
                .unwrap_err()
                .contains("GitHub REST PR JSON")
        );
        assert_eq!(
            parse_github_rest_pr_list(br#"{"message":"Not Found"}"#, "open").unwrap_err(),
            "GitHub API: Not Found"
        );

        let gh = parse_gh_pr_list(br#"[{"number":1,"title":"t","author":{"name":"Only Name"}}]"#)
            .unwrap();
        assert_eq!(
            gh,
            [PullRequestItem {
                number: 1,
                title: "t".to_string(),
                author: "Only Name".to_string(),
                head_ref: String::new(),
                base_ref: String::new(),
                state: PullRequestState::Closed,
                is_draft: false,
                url: String::new(),
                updated_at: String::new(),
                head_sha: String::new(),
                head_repo: String::new(),
            }]
        );
        let gl = parse_glab_mr_list(
            br#"[{"iid":2,"title":"t","author":{"name":"N"},"state":"merged","draft":true},
                 {"iid":3,"title":"u","author":null,"state":"closed"}]"#,
        )
        .unwrap();
        assert_eq!(
            gl.iter()
                .map(|i| (i.author.as_str(), i.state, i.is_draft))
                .collect::<Vec<_>>(),
            [
                ("N", PullRequestState::Merged, true),
                ("unknown", PullRequestState::Closed, false)
            ]
        );
    }

    #[test]
    fn the_github_rest_list_keeps_what_the_filter_asks_for() {
        let json = br#"[
            {"number": 1, "title": "open", "state": "open"},
            {"number": 2, "title": "merged", "state": "closed", "merged_at": "2026-11-01T00:00:00Z",
             "user": {"name": "No Login"}},
            {"number": 3, "title": "closed", "state": "closed", "draft": true}
        ]"#;
        let numbers = |filter: &str| {
            parse_github_rest_pr_list(json, filter)
                .unwrap()
                .iter()
                .map(|i| (i.number, i.state))
                .collect::<Vec<_>>()
        };
        use PullRequestState::*;
        assert_eq!(numbers("all"), [(1, Open), (2, Merged), (3, Closed)]);
        assert_eq!(
            numbers("open"),
            [(1, Open), (2, Merged), (3, Closed)],
            "the server filters"
        );
        assert_eq!(numbers("MERGED"), [(2, Merged)]);
        assert_eq!(numbers("closed"), [(3, Closed)]);
        let all = parse_github_rest_pr_list(json, "all").unwrap();
        assert_eq!(all[1].author, "No Login");
        assert_eq!(all[0].author, "unknown");
        assert!(all[2].is_draft);
    }

    #[test]
    fn azure_lists_give_states_authors_and_page_addresses() {
        let json = br#"{"value": [
            {"pullRequestId": 1, "title": "a", "status": "completed",
             "createdBy": {"uniqueName": "u@corp"}, "sourceRefName": "topic",
             "targetRefName": "refs/heads/main"},
            {"pullRequestId": 2, "title": "b", "status": "abandoned", "isDraft": true}
        ]}"#;
        let items =
            parse_azure_devops_pr_list(json, "http://tfs:8080/tfs", "Coll", "P", "R").unwrap();
        assert_eq!(items[0].state, PullRequestState::Merged);
        assert_eq!(items[0].author, "u@corp");
        assert_eq!(items[0].head_ref, "topic", "no refs/heads/ to remove");
        assert_eq!(items[0].base_ref, "main");
        assert_eq!(
            items[0].url,
            "http://tfs:8080/tfs/Coll/P/_git/R/pullrequest/1"
        );
        assert_eq!(items[1].state, PullRequestState::Closed);
        assert_eq!(items[1].author, "unknown");
        assert!(items[1].is_draft);

        assert_eq!(
            parse_azure_devops_pr_list(b"<html>", "h", "o", "p", "r").unwrap_err(),
            "Server returned an HTML page instead of JSON"
        );
        assert_eq!(
            parse_azure_devops_pr_list(br#"{"message":"TF401019"}"#, "h", "o", "p", "r")
                .unwrap_err(),
            "Azure DevOps API: TF401019"
        );
        assert!(
            parse_azure_devops_pr_list(b"[1]", "h", "o", "p", "r")
                .unwrap_err()
                .contains("Failed to parse Azure DevOps PR response")
        );
        assert!(
            parse_azure_devops_pr_list(b"{}", "h", "o", "p", "r")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn what_is_refused_before_any_request_says_why() {
        assert_eq!(
            test_forge_connection(ForgeProvider::GitHub, "github.com", None, "  ").unwrap_err(),
            "Personal Access Token cannot be empty"
        );
        assert_eq!(
            test_forge_connection(ForgeProvider::None, "x", None, "t").unwrap_err(),
            "No forge provider selected"
        );
        assert!(
            test_forge_connection(ForgeProvider::AzureDevOps, "dev.azure.com", Some(" "), "t")
                .unwrap_err()
                .contains("requires your organization name")
        );
        assert_eq!(
            fetch_azure_devops_prs_via_rest("dev.azure.com", "onlyrepo", "open", None).unwrap_err(),
            "Could not determine organization and project for Azure DevOps URL"
        );
        let none = std::env::temp_dir().to_string_lossy().into_owned();
        assert_eq!(
            list_pull_requests(&none, ForgeProvider::None, "open").unwrap_err(),
            "No supported remote detected for this repository."
        );
        assert_eq!(
            list_pull_requests(&none, ForgeProvider::AzureDevOps, "open").unwrap_err(),
            "No Azure DevOps remote repository information found"
        );
        assert_eq!(
            checkout_pull_request(&none, ForgeProvider::None, 1, None, None).unwrap_err(),
            "No supported forge provider"
        );
    }

    #[test]
    fn cli_candidates_without_a_home_are_the_system_folders() {
        assert_eq!(
            cli_candidates("gh", false, None, None, None),
            [
                PathBuf::from("/usr/local/bin/gh"),
                PathBuf::from("/opt/homebrew/bin/gh"),
                PathBuf::from("/usr/bin/gh"),
            ]
        );
        assert!(cli_candidates("gh", true, None, None, None).is_empty());
        assert_eq!(find_cli_binary("ctrlgit-no-such-cli-anywhere"), None);
    }
}

/// The requests to a forge's REST API, against a server on this computer that answers what the
/// test says: no request leaves the machine.
#[cfg(test)]
mod bitbucket_tests;

#[cfg(test)]
mod rest_tests {
    use super::*;
    use crate::test_http::{Server, answer, header};

    #[test]
    fn a_github_connection_names_the_user_or_says_why_not() {
        let server = Server::answering(vec![
            answer(200, r#"{"login":"ada","name":"Ada L"}"#),
            answer(200, r#"{"login":"bob","name":null}"#),
            answer(200, r#"{"message":"Bad credentials"}"#),
            answer(401, r#"{"message":"Bad credentials"}"#),
            answer(200, "not json"),
        ]);
        let connect = || test_forge_connection(ForgeProvider::GitHub, &server.base, None, " tok ");
        assert_eq!(connect().unwrap(), "Connected as @ada (Ada L)");
        assert_eq!(connect().unwrap(), "Connected as @bob");
        assert_eq!(connect().unwrap_err(), "GitHub error: Bad credentials");
        let refused = connect().unwrap_err();
        assert!(
            refused.contains("Authentication failed (HTTP 401)"),
            "{refused}"
        );
        assert!(
            connect()
                .unwrap_err()
                .starts_with("Failed to parse GitHub response")
        );
        let requests = server.requests();
        assert_eq!(requests.len(), 5);
        for request in &requests {
            assert_eq!(request[0], "GET /api/v3/user HTTP/1.1");
            assert_eq!(header(request, "Authorization"), Some("Bearer tok"));
            assert_eq!(header(request, "User-Agent"), Some("CtrlGit"));
        }
    }

    #[test]
    fn a_gitlab_token_refused_as_bearer_is_tried_as_a_private_token() {
        let server = Server::answering(vec![
            answer(401, r#"{"message":"401 Unauthorized"}"#),
            answer(200, r#"{"username":"fox","name":"GitLab Fox"}"#),
            answer(200, r#"{"username":"fox"}"#),
            answer(200, r#"{"error":"insufficient_scope"}"#),
            answer(401, "{}"),
            answer(401, "{}"),
        ]);
        let connect = || test_forge_connection(ForgeProvider::GitLab, &server.base, None, "glpat");
        assert_eq!(connect().unwrap(), "Connected as @fox (GitLab Fox)");
        assert_eq!(connect().unwrap(), "Connected as @fox");
        assert_eq!(connect().unwrap_err(), "GitLab error: insufficient_scope");
        let refused = connect().unwrap_err();
        assert!(
            refused.contains("Authentication failed (HTTP 401)"),
            "{refused}"
        );
        let requests = server.requests();
        let tokens: Vec<_> = requests
            .iter()
            .map(|r| {
                (
                    r[0].as_str(),
                    header(r, "Authorization"),
                    header(r, "PRIVATE-TOKEN"),
                )
            })
            .collect();
        let bearer = ("GET /api/v4/user HTTP/1.1", Some("Bearer glpat"), None);
        let private = ("GET /api/v4/user HTTP/1.1", None, Some("glpat"));
        assert_eq!(
            tokens,
            [bearer, private, bearer, bearer, bearer, private],
            "PRIVATE-TOKEN only after a 401"
        );
    }

    #[test]
    fn an_azure_server_is_probed_where_its_collections_usually_are() {
        let user =
            r#"{"authenticatedUser":{"descriptor":"Microsoft;x","providerDisplayName":"Jo"}}"#;
        let server = Server::answering(vec![
            answer(404, ""),
            answer(200, user),
            // Without a path: the user's collection first, then the usual ones, all missing.
            answer(404, ""),
            answer(404, ""),
            answer(404, ""),
            answer(404, ""),
            answer(404, ""),
            // A refused token stops the probing at once.
            answer(401, ""),
            // A message, then twice something that is not JSON.
            answer(200, r#"{"message":"TF400813"}"#),
            answer(200, "not json"),
            answer(200, "not json"),
        ]);
        let tfs = format!("{}/tfs", server.base);
        assert_eq!(
            test_forge_connection(ForgeProvider::AzureDevOps, &tfs, None, "pat").unwrap(),
            "Connected to Azure DevOps as Jo"
        );
        assert_eq!(
            server.paths(),
            [
                "/tfs/_apis/connectionData",
                "/tfs/DefaultCollection/_apis/connectionData"
            ]
        );

        let error = test_forge_connection(
            ForgeProvider::AzureDevOps,
            &server.base,
            Some("Coll"),
            "pat",
        )
        .unwrap_err();
        assert!(error.contains("Endpoint not found (HTTP 404)"), "{error}");
        assert_eq!(
            server.paths(),
            [
                "/Coll/_apis/connectionData",
                "/_apis/connectionData",
                "/tfs/_apis/connectionData",
                "/tfs/DefaultCollection/_apis/connectionData",
                "/DefaultCollection/_apis/connectionData",
            ]
        );

        let error = test_forge_connection(ForgeProvider::AzureDevOps, &tfs, Some("Other"), "pat")
            .unwrap_err();
        assert!(
            error.contains("Authentication failed (HTTP 401)"),
            "{error}"
        );
        assert_eq!(server.paths(), ["/tfs/_apis/connectionData"]);

        let error = test_forge_connection(ForgeProvider::AzureDevOps, &tfs, Some("Coll"), "pat")
            .unwrap_err();
        assert_eq!(error, "Azure DevOps returned an unparseable response");
        let requests = server.requests();
        assert_eq!(
            requests.iter().map(|r| r[0].as_str()).collect::<Vec<_>>(),
            [
                "GET /tfs/_apis/connectionData HTTP/1.1",
                "GET /tfs/Coll/_apis/connectionData HTTP/1.1",
                "GET /tfs/DefaultCollection/_apis/connectionData HTTP/1.1",
            ]
        );
        // `:pat` in Basic authentication: Azure takes the token as the password.
        assert_eq!(
            header(&requests[0], "Authorization"),
            Some("Basic OnBhdA==")
        );
    }

    #[test]
    fn github_pull_requests_are_read_with_the_token_and_without_it_if_refused() {
        let list = r#"[
            {"number": 5, "title": "merged", "state": "closed", "merged_at": "2026-11-01T00:00:00Z",
             "html_url": "https://h/o/r/pull/5"},
            {"number": 6, "title": "closed", "state": "closed"}
        ]"#;
        let server = Server::answering(vec![
            answer(200, list),
            answer(401, r#"{"message":"Bad credentials"}"#),
            answer(200, list),
            answer(404, r#"{"message":"Not Found"}"#),
        ]);
        let numbers =
            |items: Vec<PullRequestItem>| items.iter().map(|i| i.number).collect::<Vec<_>>();
        let merged =
            fetch_github_prs_via_rest(&server.base, "o/r", "merged", Some("tok".to_string()))
                .unwrap();
        assert_eq!(numbers(merged), [5]);
        let closed =
            fetch_github_prs_via_rest(&server.base, "o/r", "closed", Some("old".to_string()))
                .unwrap();
        assert_eq!(numbers(closed), [6]);
        let error = fetch_github_prs_via_rest(&server.base, "o/r", "open", None)
            .unwrap_err()
            .message;
        assert!(error.contains("Endpoint not found (HTTP 404)"), "{error}");

        let closed_path = "GET /api/v3/repos/o/r/pulls?state=closed&per_page=50 HTTP/1.1";
        let requests = server.requests();
        assert_eq!(
            requests
                .iter()
                .map(|r| (r[0].as_str(), header(r, "Authorization")))
                .collect::<Vec<_>>(),
            [
                (closed_path, Some("Bearer tok")),
                (closed_path, Some("Bearer old")),
                (closed_path, None),
                (
                    "GET /api/v3/repos/o/r/pulls?state=open&per_page=50 HTTP/1.1",
                    None
                ),
            ]
        );
    }

    #[test]
    fn gitlab_merge_requests_are_read_from_the_encoded_project() {
        let list = r#"[{"iid": 9, "title": "t", "state": "merged"}]"#;
        let server = Server::answering(vec![
            answer(200, list),
            answer(200, r#"{"message":"404 Project Not Found"}"#),
            answer(500, "<html><title>Oops</title></html>"),
        ]);
        let items =
            fetch_gitlab_mrs_via_rest(&server.base, "group/sub proj", "merged", None).unwrap();
        assert_eq!(items[0].number, 9);
        assert_eq!(
            fetch_gitlab_mrs_via_rest(&server.base, "g/p", "closed", None)
                .unwrap_err()
                .message,
            format!("GitLab ({}): 404 Project Not Found", server.base)
        );
        let error = fetch_gitlab_mrs_via_rest(&server.base, "g/p", "all", None)
            .unwrap_err()
            .message;
        assert!(error.contains("('Oops') [HTTP 500]"), "{error}");
        assert_eq!(
            server.paths(),
            [
                "/api/v4/projects/group%2Fsub%20proj/merge_requests?state=merged&per_page=50",
                "/api/v4/projects/g%2Fp/merge_requests?state=closed&per_page=50",
                "/api/v4/projects/g%2Fp/merge_requests?state=all&per_page=50",
            ]
        );
    }

    /// Review 2026-11-18, M29: the CLI's sign-in is offered only when it would help: no token
    /// in CtrlGit and a server that refused to answer without one.
    #[test]
    fn a_pull_request_list_error_names_the_cli_only_when_signing_in_to_it_would_help() {
        let gh = || Some("To get started with GitHub CLI, please run:  gh auth login".to_string());
        let refused = |status| RestFailure {
            status,
            message: format!("GitHub: Authentication failed (HTTP {status})"),
        };
        assert_eq!(
            list_failure(gh(), false, refused(401)),
            "To get started with GitHub CLI, please run:  gh auth login (GitHub: Authentication failed (HTTP 401))"
        );
        assert!(list_failure(gh(), false, refused(403)).contains("gh auth login"));
        assert_eq!(
            list_failure(gh(), true, refused(401)),
            "GitHub: Authentication failed (HTTP 401)",
            "a token CtrlGit has was refused: the account of Settings is the remedy"
        );
        assert_eq!(
            list_failure(gh(), false, refused(500)),
            "GitHub: Authentication failed (HTTP 500)",
            "a server error: signing in changes nothing"
        );
        assert_eq!(
            list_failure(None, false, refused(401)),
            "GitHub: Authentication failed (HTTP 401)"
        );
    }

    /// Roadmap cleanup of 2026-12-05 (R784): GitHub and GitLab answer 404, not 401, to a request
    /// without a token for a private repository. With no token in CtrlGit and the CLI not signed
    /// in, the list says to sign in to the CLI, as for a 401; with a token, the server's answer
    /// alone (signing in to the CLI changes nothing).
    #[test]
    fn a_404_without_a_token_names_the_cli_sign_in() {
        // `404 Not Found`, as GitHub and GitLab answer a request without a token for a private
        // repository: one answer per request below.
        let not_found = || answer(404, r#"{"message":"Not Found"}"#);
        let fake = Server::answering(vec![not_found(), not_found(), not_found()]);
        let server = fake.base.as_str();
        let gh = || Some("To get started with GitHub CLI, please run:  gh auth login".to_string());
        let glab = || Some("glab: not logged in. Run glab auth login".to_string());

        let rest = fetch_github_prs_via_rest(server, "acme/private", "open", None)
            .expect_err("the server answers 404");
        assert_eq!(rest.status, 404, "{}", rest.message);
        let said = list_failure(gh(), false, rest);
        assert!(said.starts_with("To get started with GitHub CLI"), "{said}");
        assert!(said.contains("HTTP 404"), "{said}");

        let rest = fetch_gitlab_mrs_via_rest(server, "acme/private", "open", None)
            .expect_err("the server answers 404");
        assert_eq!(rest.status, 404, "{}", rest.message);
        let said = list_failure(glab(), false, rest);
        assert!(said.contains("glab auth login"), "{said}");

        let rest = fetch_github_prs_via_rest(server, "acme/private", "open", Some("t".into()))
            .expect_err("the server answers 404");
        let said = list_failure(gh(), true, rest);
        assert!(!said.contains("gh auth"), "a token was sent: {said}");
    }

    #[test]
    fn azure_pull_requests_are_read_from_the_collection_of_the_remote() {
        let list = r#"{"value": [{"pullRequestId": 4, "title": "t", "status": "active"}]}"#;
        let server = Server::answering(vec![answer(200, list), answer(401, "")]);
        let tfs = format!("{}/tfs", server.base);
        let items = fetch_azure_devops_prs_via_rest(
            &tfs,
            "tfs/DefaultCollection/Proj/_git/Repo",
            "merged",
            Some("pat".to_string()),
        )
        .unwrap();
        assert_eq!(
            items[0].url,
            format!(
                "{}/tfs/DefaultCollection/Proj/_git/Repo/pullrequest/4",
                server.base
            )
        );
        let error =
            fetch_azure_devops_prs_via_rest(&server.base, "Coll/Proj/_git/Repo", "closed", None)
                .unwrap_err();
        assert!(
            error.contains("Authentication failed (HTTP 401)"),
            "{error}"
        );
        let requests = server.requests();
        assert_eq!(
            requests.iter().map(|r| r[0].as_str()).collect::<Vec<_>>(),
            [
                "GET /tfs/DefaultCollection/Proj/_apis/git/repositories/Repo/pullrequests?searchCriteria.status=completed&api-version=6.0 HTTP/1.1",
                "GET /Coll/Proj/_apis/git/repositories/Repo/pullrequests?searchCriteria.status=abandoned&api-version=6.0 HTTP/1.1",
            ]
        );
        assert_eq!(
            header(&requests[0], "Authorization"),
            Some("Basic OnBhdA==")
        );
        assert_eq!(header(&requests[1], "Authorization"), None);
    }

    /// Git Credential Manager gives Azure DevOps a Microsoft Entra token, which goes as Bearer;
    /// a Personal Access Token goes as the password of Basic authentication.
    #[test]
    fn azure_takes_an_entra_token_as_bearer_and_a_pat_as_basic() {
        assert_eq!(azure_authorization(" eyJ0eXAi.x.y "), "Bearer eyJ0eXAi.x.y");
        assert_eq!(azure_authorization("pat"), "Basic OnBhdA==");
    }
}
