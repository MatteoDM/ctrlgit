//! Bridge to GitHub (`gh` + REST API) and GitLab (`glab` + REST API) for Pull Request / Merge Request
//! management without requiring proprietary cloud SaaS SDKs.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ForgeProvider {
    GitHub,
    GitLab,
    AzureDevOps,
    None,
}

impl ForgeProvider {
    pub fn name(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "GitHub",
            ForgeProvider::GitLab => "GitLab",
            ForgeProvider::AzureDevOps => "Azure DevOps",
            ForgeProvider::None => "Git Forge",
        }
    }

    pub fn cli_name(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "gh",
            ForgeProvider::GitLab => "glab",
            ForgeProvider::AzureDevOps => "az",
            ForgeProvider::None => "git",
        }
    }

    pub fn item_name(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "Pull Request",
            ForgeProvider::GitLab => "Merge Request",
            ForgeProvider::AzureDevOps => "Pull Request",
            ForgeProvider::None => "Pull Request",
        }
    }

    pub fn item_name_plural(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "Pull Requests",
            ForgeProvider::GitLab => "Merge Requests",
            ForgeProvider::AzureDevOps => "Pull Requests",
            ForgeProvider::None => "Pull Requests",
        }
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgeRemoteInfo {
    pub provider: ForgeProvider,
    pub host: String,
    pub project_path: String,
    pub remote_name: String,
}

/// Resolves a CLI binary across PATH and common user installation directories
/// (such as `~/.local/bin` and `~/.local/share/mise/shims`, which may be absent from GUI AppImage PATH).
pub fn find_cli_binary(name: &str) -> Option<PathBuf> {
    if let Ok(p) = which::which(name) {
        return Some(p);
    }
    if let Ok(home) = std::env::var("HOME") {
        let home_path = Path::new(&home);
        let candidates = [
            home_path.join(".local/bin").join(name),
            home_path.join(".local/share/mise/shims").join(name),
            home_path.join(".gemini/antigravity/bin").join(name),
            home_path.join(".cargo/bin").join(name),
            PathBuf::from("/usr/local/bin").join(name),
            PathBuf::from("/opt/homebrew/bin").join(name),
            PathBuf::from("/usr/bin").join(name),
        ];
        for c in candidates {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

pub fn parse_azure_devops_coords(project_path: &str) -> Option<(String, String, String)> {
    let trimmed = project_path.trim_matches('/');
    if let Some((left, repo)) = trimmed.split_once("/_git/") {
        let (org, project) = left.split_once('/')?;
        return Some((org.to_string(), project.to_string(), repo.to_string()));
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() >= 4 && parts[0] == "v3" {
        return Some((parts[1].to_string(), parts[2].to_string(), parts[3].to_string()));
    }
    if parts.len() >= 3 {
        return Some((parts[0].to_string(), parts[1].to_string(), parts[2].to_string()));
    }
    if parts.len() == 2 {
        return Some((parts[0].to_string(), parts[1].to_string(), parts[1].to_string()));
    }
    None
}

pub fn is_gh_installed() -> bool {
    static GH_INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *GH_INSTALLED.get_or_init(|| find_cli_binary("gh").is_some())
}

pub fn is_glab_installed() -> bool {
    static GLAB_INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *GLAB_INSTALLED.get_or_init(|| find_cli_binary("glab").is_some())
}

/// Parses a Git remote URL (HTTPS, SSH, or git://) into `(ForgeProvider, host, project_path)`.
pub fn parse_forge_url(raw_url: &str) -> Option<(ForgeProvider, String, String)> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (host, path) = if let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .or_else(|| trimmed.strip_prefix("ssh://"))
        .or_else(|| trimmed.strip_prefix("git://"))
    {
        let (host_part, path_part) = rest.split_once('/')?;
        let clean_host = host_part
            .rsplit_once('@')
            .map(|(_, h)| h)
            .unwrap_or(host_part)
            .split(':')
            .next()
            .unwrap_or(host_part);
        (clean_host.to_string(), path_part.to_string())
    } else if let Some((left, right)) = trimmed.split_once(':') {
        if left.contains('/') || right.starts_with("//") {
            return None;
        }
        let clean_host = left.rsplit_once('@').map(|(_, h)| h).unwrap_or(left);
        (clean_host.to_string(), right.to_string())
    } else {
        return None;
    };

    let clean_path = path
        .trim_matches('/')
        .strip_suffix(".git")
        .unwrap_or(path.trim_matches('/'))
        .trim_matches('/')
        .to_string();

    if clean_path.is_empty() || !clean_path.contains('/') {
        return None;
    }

    let host_lower = host.to_lowercase();
    let provider = if host_lower.contains("gitlab") {
        ForgeProvider::GitLab
    } else if host_lower.contains("dev.azure.com") || host_lower.contains("visualstudio.com") || clean_path.contains("/_git/") {
        ForgeProvider::AzureDevOps
    } else if host_lower.contains("github") {
        ForgeProvider::GitHub
    } else {
        return None;
    };

    Some((provider, host, clean_path))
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
    } else if lower.contains("dev.azure.com") || lower.contains("visualstudio.com") || lower.contains("/_git/") {
        ForgeProvider::AzureDevOps
    } else if lower.contains("github") {
        ForgeProvider::GitHub
    } else {
        ForgeProvider::None
    }
}

pub fn detect_forge_from_remotes(remote_details: &[crate::types::RemoteDetail]) -> ForgeProvider {
    // Prefer `origin` or `upstream` first if present
    for preferred in ["origin", "upstream"] {
        for r in remote_details.iter().filter(|r| r.name == preferred) {
            for url in [&r.fetch_url, &r.push_url].into_iter().flatten() {
                if let Some((prov, _, _)) = parse_forge_url(url) {
                    return prov;
                }
            }
        }
    }
    for r in remote_details {
        for url in [&r.fetch_url, &r.push_url].into_iter().flatten() {
            if let Some((prov, _, _)) = parse_forge_url(url) {
                return prov;
            }
            let lower = url.to_lowercase();
            if lower.contains("gitlab") {
                return ForgeProvider::GitLab;
            } else if lower.contains("dev.azure.com") || lower.contains("visualstudio.com") || lower.contains("/_git/") {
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
                            current_remote = Some(rest.trim().trim_matches('"').to_string());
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

/// Retrieves a saved token/password for `host` from CtrlGit's SystemKeychain or active session CredentialCache.
pub fn get_saved_forge_token(host: &str) -> Option<String> {
    // 1. Check configured integrations in AppConfig
    let cfg = crate::config::load_config();
    if let Some(tok) = cfg.integrations.token_for_host(host) {
        return Some(tok);
    }

    // 2. Check environment variables
    let host_lower = host.to_lowercase();
    if host_lower.contains("github") {
        if let Ok(tok) = std::env::var("GITHUB_TOKEN").or_else(|_| std::env::var("GH_TOKEN")) {
            let t = tok.trim();
            if !t.is_empty() { return Some(t.to_string()); }
        }
    } else if host_lower.contains("gitlab") {
        if let Ok(tok) = std::env::var("GITLAB_TOKEN").or_else(|_| std::env::var("GLAB_TOKEN")) {
            let t = tok.trim();
            if !t.is_empty() { return Some(t.to_string()); }
        }
    } else if host_lower.contains("dev.azure.com") || host_lower.contains("visualstudio.com") {
        if let Ok(tok) = std::env::var("AZURE_DEVOPS_TOKEN")
            .or_else(|_| std::env::var("AZURE_DEVOPS_EXT_PAT"))
            .or_else(|_| std::env::var("AZ_TOKEN"))
        {
            let t = tok.trim();
            if !t.is_empty() { return Some(t.to_string()); }
        }
    }

    // 3. Fallback to SystemKeychain / session CredentialCache
    let query = format!("protocol=https\nhost={host}\n\n");
    let mut cache = crate::credential_cache::CredentialCache::default();
    if let Some(ans) = cache.handle("get", &query, Some(&crate::credential_cache::SystemKeychain)) {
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

fn fetch_github_prs_via_rest(
    host: &str,
    project_path: &str,
    state_filter: &str,
) -> Result<Vec<PullRequestItem>, String> {
    let rest_state = match state_filter.to_lowercase().as_str() {
        "all" => "all",
        "closed" | "merged" => "closed",
        _ => "open",
    };
    let api_base = if host.eq_ignore_ascii_case("github.com") {
        "https://api.github.com".to_string()
    } else {
        format!("https://{host}/api/v3")
    };
    let url = format!("{api_base}/repos/{project_path}/pulls?state={rest_state}&per_page=50");

    let env_token = std::env::var("GITHUB_TOKEN")
        .ok()
        .or_else(|| std::env::var("GH_TOKEN").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| get_saved_forge_token(host));

    let run_curl = |token: Option<&str>| -> Result<Vec<u8>, String> {
        let curl_bin = find_cli_binary("curl").unwrap_or_else(|| PathBuf::from("curl"));
        let mut cmd = Command::new(curl_bin);
        crate::git::exec::hide_console_window(&mut cmd);
        cmd.stdin(Stdio::null());
        cmd.args([
            "-sS",
            "-L",
            "--max-time",
            "15",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: CtrlGit",
        ]);
        if let Some(t) = token {
            cmd.args(["-H", &format!("Authorization: Bearer {t}")]);
        }
        cmd.arg(&url);
        let output = cmd.output().map_err(|e| format!("Failed to execute curl: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(format!("HTTP request failed: {stderr}"));
        }
        Ok(output.stdout)
    };

    let body = if let Some(ref tok) = env_token {
        let res = run_curl(Some(tok))?;
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&res)
            && v.get("message").and_then(|m| m.as_str()).is_some()
        {
            // Token might be expired/invalid; retry unauthenticated for public repos
            run_curl(None)?
        } else {
            res
        }
    } else {
        run_curl(None)?
    };

    parse_github_rest_pr_list(&body, state_filter)
}

fn fetch_gitlab_mrs_via_rest(
    host: &str,
    project_path: &str,
    state_filter: &str,
) -> Result<Vec<PullRequestItem>, String> {
    let glab_state = match state_filter.to_lowercase().as_str() {
        "all" => "all",
        "closed" => "closed",
        "merged" => "merged",
        _ => "opened",
    };
    let encoded_proj = url_encode_project_path(project_path);
    let url = format!(
        "https://{host}/api/v4/projects/{encoded_proj}/merge_requests?state={glab_state}&per_page=50"
    );

    let env_token = std::env::var("GITLAB_TOKEN")
        .ok()
        .or_else(|| std::env::var("GLAB_TOKEN").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| get_saved_forge_token(host));

    let run_curl = |token: Option<&str>| -> Result<Vec<u8>, String> {
        let curl_bin = find_cli_binary("curl").unwrap_or_else(|| PathBuf::from("curl"));
        let mut cmd = Command::new(curl_bin);
        crate::git::exec::hide_console_window(&mut cmd);
        cmd.stdin(Stdio::null());
        cmd.args(["-sS", "-L", "--max-time", "15", "-H", "User-Agent: CtrlGit"]);
        if let Some(t) = token {
            cmd.args(["-H", &format!("PRIVATE-TOKEN: {t}")]);
        }
        cmd.arg(&url);
        let output = cmd.output().map_err(|e| format!("Failed to execute curl: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(format!("GitLab API request failed: {stderr}"));
        }
        Ok(output.stdout)
    };

    let body = if let Some(ref tok) = env_token {
        let res = run_curl(Some(tok))?;
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&res)
            && (v.get("message").is_some() || v.get("error").is_some())
        {
            // Token might be invalid or expired; retry unauthenticated for public repositories
            run_curl(None)?
        } else {
            res
        }
    } else {
        run_curl(None)?
    };

    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body)
        && let Some(msg) = v.get("message").or_else(|| v.get("error")).and_then(|m| m.as_str())
    {
        return Err(format!("GitLab ({host}): {msg}"));
    }

    parse_glab_mr_list(&body)
}

pub fn test_forge_connection(
    provider: ForgeProvider,
    host: &str,
    token: &str,
) -> Result<String, String> {
    let clean_token = token.trim();
    if clean_token.is_empty() {
        return Err("Personal Access Token cannot be empty".to_string());
    }
    let clean_host = host.trim();
    let curl_bin = find_cli_binary("curl").unwrap_or_else(|| PathBuf::from("curl"));

    match provider {
        ForgeProvider::GitHub => {
            let api_base = if clean_host.eq_ignore_ascii_case("github.com") || clean_host.is_empty() {
                "https://api.github.com".to_string()
            } else {
                format!("https://{clean_host}/api/v3")
            };
            let url = format!("{api_base}/user");
            let mut cmd = Command::new(&curl_bin);
            crate::git::exec::hide_console_window(&mut cmd);
            cmd.stdin(Stdio::null());
            cmd.args([
                "-sS", "-L", "--max-time", "10",
                "-H", "Accept: application/vnd.github+json",
                "-H", "User-Agent: CtrlGit",
                "-H", &format!("Authorization: Bearer {clean_token}"),
                &url,
            ]);
            let output = cmd.output().map_err(|e| format!("Failed to run curl: {e}"))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(if stderr.is_empty() { "HTTP request failed".into() } else { stderr });
            }
            let val: serde_json::Value = serde_json::from_slice(&output.stdout)
                .map_err(|e| format!("Invalid JSON response: {e}"))?;
            if let Some(msg) = val.get("message").and_then(|m| m.as_str()) {
                return Err(format!("GitHub error: {msg}"));
            }
            let login = val.get("login").and_then(|l| l.as_str()).unwrap_or("authenticated user");
            let name = val.get("name").and_then(|n| n.as_str());
            if let Some(display_name) = name {
                Ok(format!("Connected as @{login} ({display_name})"))
            } else {
                Ok(format!("Connected as @{login}"))
            }
        }
        ForgeProvider::GitLab => {
            let target_host = if clean_host.is_empty() { "gitlab.com" } else { clean_host };
            let url = format!("https://{target_host}/api/v4/user");
            let mut cmd = Command::new(&curl_bin);
            crate::git::exec::hide_console_window(&mut cmd);
            cmd.stdin(Stdio::null());
            cmd.args([
                "-sS", "-L", "--max-time", "10",
                "-H", "User-Agent: CtrlGit",
                "-H", &format!("PRIVATE-TOKEN: {clean_token}"),
                &url,
            ]);
            let output = cmd.output().map_err(|e| format!("Failed to run curl: {e}"))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(if stderr.is_empty() { "HTTP request failed".into() } else { stderr });
            }
            let val: serde_json::Value = serde_json::from_slice(&output.stdout)
                .map_err(|e| format!("Invalid JSON response: {e}"))?;
            if let Some(msg) = val.get("message").or_else(|| val.get("error")).and_then(|m| m.as_str()) {
                return Err(format!("GitLab error: {msg}"));
            }
            let username = val.get("username").and_then(|u| u.as_str()).unwrap_or("authenticated user");
            let name = val.get("name").and_then(|n| n.as_str());
            if let Some(display_name) = name {
                Ok(format!("Connected as @{username} ({display_name})"))
            } else {
                Ok(format!("Connected as @{username}"))
            }
        }
        ForgeProvider::AzureDevOps => {
            let target_host = if clean_host.is_empty() { "dev.azure.com" } else { clean_host };
            let url = format!("https://{target_host}/_apis/connectionData");
            let mut cmd = Command::new(&curl_bin);
            crate::git::exec::hide_console_window(&mut cmd);
            cmd.stdin(Stdio::null());
            cmd.args([
                "-sS", "-L", "--max-time", "10",
                "-H", "User-Agent: CtrlGit",
                "-u", &format!(":{clean_token}"),
                &url,
            ]);
            let output = cmd.output().map_err(|e| format!("Failed to run curl: {e}"))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(if stderr.is_empty() { "HTTP request failed".into() } else { stderr });
            }
            let val: serde_json::Value = serde_json::from_slice(&output.stdout)
                .map_err(|e| format!("Invalid JSON response: {e}"))?;
            if let Some(msg) = val.get("message").and_then(|m| m.as_str()) {
                return Err(format!("Azure DevOps error: {msg}"));
            }
            if let Some(user) = val.get("authenticatedUser") {
                let name = user.get("providerDisplayName")
                    .or_else(|| user.get("customDisplayName"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("authenticated user");
                Ok(format!("Connected to Azure DevOps as {name}"))
            } else {
                Ok("Connected to Azure DevOps".to_string())
            }
        }
        ForgeProvider::None => Err("No forge provider selected".to_string()),
    }
}

fn fetch_azure_devops_prs_via_rest(
    host: &str,
    project_path: &str,
    state_filter: &str,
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
        return Err("Could not determine organization and project for Azure DevOps URL".to_string());
    }
    let target_host = if host.is_empty() { "dev.azure.com" } else { host };
    let url = format!(
        "https://{target_host}/{org}/{project}/_apis/git/repositories/{repo}/pullrequests?searchCriteria.status={az_state}&api-version=7.0"
    );
    let token = get_saved_forge_token(target_host);
    let curl_bin = find_cli_binary("curl").unwrap_or_else(|| PathBuf::from("curl"));
    let mut cmd = Command::new(curl_bin);
    crate::git::exec::hide_console_window(&mut cmd);
    cmd.stdin(Stdio::null());
    cmd.args(["-sS", "-L", "--max-time", "15", "-H", "User-Agent: CtrlGit"]);
    if let Some(ref t) = token {
        cmd.args(["-u", &format!(":{t}")]);
    }
    cmd.arg(&url);
    let output = cmd.output().map_err(|e| format!("Failed to execute curl: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!("Azure DevOps API request failed: {stderr}"));
    }
    parse_azure_devops_pr_list(&output.stdout, target_host, &org, &project, &repo)
}

/// Lists pull requests / merge requests for the repository using `gh`/`glab` CLI with automatic
/// fallback to the GitHub REST API v3 / GitLab REST API v4 via `curl`.
pub fn list_pull_requests(
    root: &str,
    provider: ForgeProvider,
    state_filter: &str,
) -> Result<Vec<PullRequestItem>, String> {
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
                    "number,title,headRefName,baseRefName,author,state,url,updatedAt,isDraft",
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
                match fetch_github_prs_via_rest(&info.host, &info.project_path, state_filter) {
                    Ok(items) => return Ok(items),
                    Err(rest_err) => {
                        if let Some(gh_e) = cli_err {
                            let first_line = gh_e.lines().next().unwrap_or(&gh_e);
                            return Err(format!("{first_line} ({rest_err})"));
                        }
                        return Err(rest_err);
                    }
                }
            }

            Err(cli_err.unwrap_or_else(|| {
                "GitHub CLI ('gh') is not installed and no GitHub remote URL could be parsed.".to_string()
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
                match fetch_gitlab_mrs_via_rest(&info.host, &info.project_path, state_filter) {
                    Ok(items) => return Ok(items),
                    Err(rest_err) => {
                        if let Some(gl_e) = cli_err {
                            let first_line = gl_e.lines().next().unwrap_or(&gl_e);
                            return Err(format!("{first_line} ({rest_err})"));
                        }
                        return Err(rest_err);
                    }
                }
            }

            Err(cli_err.unwrap_or_else(|| {
                "GitLab CLI ('glab') is not installed and no GitLab remote URL could be parsed.".to_string()
            }))
        }
        ForgeProvider::AzureDevOps => {
            if let Some(info) = remote_info.filter(|i| i.provider == ForgeProvider::AzureDevOps) {
                return fetch_azure_devops_prs_via_rest(&info.host, &info.project_path, state_filter);
            }
            Err("No Azure DevOps remote repository information found".to_string())
        }
        ForgeProvider::None => Err("No supported remote detected for this repository.".to_string()),
    }
}

/// Checks out a pull request / merge request branch locally via `gh`/`glab` CLI,
/// falling back to native `git fetch <remote> pull/<id>/head` or `merge-requests/<id>/head`.
pub fn checkout_pull_request(
    root: &str,
    provider: ForgeProvider,
    number_or_id: u64,
) -> Result<String, String> {
    let id_str = number_or_id.to_string();
    let cli_bin = match provider {
        ForgeProvider::GitHub => find_cli_binary("gh"),
        ForgeProvider::GitLab => find_cli_binary("glab"),
        ForgeProvider::AzureDevOps => find_cli_binary("az"),
        ForgeProvider::None => return Err("No supported forge provider".to_string()),
    };

    if let Some(bin) = cli_bin {
        let mut cmd = Command::new(bin);
        cmd.current_dir(root);
        cmd.stdin(Stdio::null());
        cmd.env("GH_PROMPT_DISABLED", "1");
        cmd.env("GIT_TERMINAL_PROMPT", "0");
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
            ForgeProvider::None => unreachable!(),
        }
        crate::git::exec::hide_console_window(&mut cmd);
        if let Ok(output) = cmd.output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Ok(if !stdout.is_empty() {
                stdout
            } else if !stderr.is_empty() {
                stderr
            } else {
                format!("Checked out {} #{number_or_id}", provider.item_name())
            });
        }
    }

    // Native Git refspec fallback (`refs/pull/<id>/head` for GitHub, `refs/merge-requests/<id>/head` for GitLab)
    let remote_name = detect_repo_forge_info(root)
        .map(|i| i.remote_name)
        .unwrap_or_else(|| "origin".to_string());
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
        ForgeProvider::None => return Err("No supported forge provider".to_string()),
    };

    crate::git::exec::git_exec(root, &["fetch", &remote_name, &refspec])
        .map_err(|e| format!("Failed to fetch {refspec} from '{remote_name}': {e}"))?;
    crate::git::exec::git_exec(root, &["checkout", "-B", &local_branch, "FETCH_HEAD"])
        .map_err(|e| format!("Failed to checkout branch '{local_branch}': {e}"))?;

    Ok(format!("Checked out '{local_branch}' from {remote_name}"))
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
            Some(PullRequestItem {
                number: item.number,
                title: item.title,
                author,
                head_ref: item.head.map(|h| h.ref_name).unwrap_or_default(),
                base_ref: item.base.map(|b| b.ref_name).unwrap_or_default(),
                state,
                is_draft: item.draft,
                url: item.html_url,
                updated_at: item.updated_at,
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
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(json_bytes)
        && let Some(msg) = v.get("message").and_then(|m| m.as_str())
    {
        return Err(format!("Azure DevOps API: {msg}"));
    }
    let resp: AzPrResponse = serde_json::from_slice(json_bytes)
        .map_err(|e| format!("Failed to parse Azure DevOps PR response: {e}"))?;
    Ok(resp.value.into_iter().map(|item| {
        let author = item.created_by
            .and_then(|u| u.display_name.or(u.unique_name))
            .unwrap_or_else(|| "unknown".to_string());
        let head_ref = item.source_ref_name.strip_prefix("refs/heads/").unwrap_or(&item.source_ref_name).to_string();
        let base_ref = item.target_ref_name.strip_prefix("refs/heads/").unwrap_or(&item.target_ref_name).to_string();
        let state = match item.status.to_ascii_lowercase().as_str() {
            "active" => PullRequestState::Open,
            "completed" => PullRequestState::Merged,
            _ => PullRequestState::Closed,
        };
        let web_url = format!("https://{host}/{org}/{project}/_git/{repo}/pullrequest/{}", item.pull_request_id);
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
        }
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn test_azure_devops_parsing() {
        let (prov, host, path) = parse_forge_url("https://dev.azure.com/myorg/myproject/_git/myrepo").unwrap();
        assert_eq!(prov, ForgeProvider::AzureDevOps);
        assert_eq!(host, "dev.azure.com");
        assert_eq!(path, "myorg/myproject/_git/myrepo");

        let coords = parse_azure_devops_coords(&path).unwrap();
        assert_eq!(coords, ("myorg".to_string(), "myproject".to_string(), "myrepo".to_string()));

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

        let items = parse_azure_devops_pr_list(json, "dev.azure.com", "myorg", "myproject", "myrepo").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].number, 305);
        assert_eq!(items[0].title, "Feature Auth Service");
        assert_eq!(items[0].author, "Jane Engineer");
        assert_eq!(items[0].head_ref, "feature/auth");
        assert_eq!(items[0].base_ref, "main");
        assert_eq!(items[0].state, PullRequestState::Open);
        assert_eq!(items[0].url, "https://dev.azure.com/myorg/myproject/_git/myrepo/pullrequest/305");
    }
}
