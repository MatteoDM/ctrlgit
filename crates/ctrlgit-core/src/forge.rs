//! Bridge to GitHub (`gh`) and GitLab (`glab`) CLIs for Pull Request / Merge Request management
//! without requiring proprietary cloud SaaS SDKs or embedded web tokens.

use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ForgeProvider {
    GitHub,
    GitLab,
    None,
}

impl ForgeProvider {
    pub fn name(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "GitHub",
            ForgeProvider::GitLab => "GitLab",
            ForgeProvider::None => "Git Forge",
        }
    }

    pub fn cli_name(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "gh",
            ForgeProvider::GitLab => "glab",
            ForgeProvider::None => "git",
        }
    }

    pub fn item_name(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "Pull Request",
            ForgeProvider::GitLab => "Merge Request",
            ForgeProvider::None => "Pull Request",
        }
    }

    pub fn item_name_plural(&self) -> &'static str {
        match self {
            ForgeProvider::GitHub => "Pull Requests",
            ForgeProvider::GitLab => "Merge Requests",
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

pub fn is_gh_installed() -> bool {
    which::which("gh").is_ok()
}

pub fn is_glab_installed() -> bool {
    which::which("glab").is_ok()
}

pub fn detect_forge_provider(remotes_v: &str) -> ForgeProvider {
    let lower = remotes_v.to_lowercase();
    if lower.contains("gitlab") {
        ForgeProvider::GitLab
    } else if lower.contains("github") {
        ForgeProvider::GitHub
    } else {
        ForgeProvider::None
    }
}

pub fn detect_forge_from_remotes(remote_details: &[crate::types::RemoteDetail]) -> ForgeProvider {
    for r in remote_details {
        if let Some(url) = &r.fetch_url {
            let lower = url.to_lowercase();
            if lower.contains("gitlab") {
                return ForgeProvider::GitLab;
            } else if lower.contains("github") {
                return ForgeProvider::GitHub;
            }
        }
        if let Some(url) = &r.push_url {
            let lower = url.to_lowercase();
            if lower.contains("gitlab") {
                return ForgeProvider::GitLab;
            } else if lower.contains("github") {
                return ForgeProvider::GitHub;
            }
        }
    }
    ForgeProvider::None
}

pub fn detect_repo_forge(root: &str) -> ForgeProvider {
    let dot_git = std::path::Path::new(root).join(".git");
    let config_path = if dot_git.is_file() {
        if let Ok(content) = std::fs::read_to_string(&dot_git) {
            if let Some(git_dir) = content.trim().strip_prefix("gitdir:") {
                let p = std::path::Path::new(git_dir.trim());
                if p.is_absolute() {
                    p.join("config")
                } else {
                    std::path::Path::new(root).join(p).join("config")
                }
            } else {
                dot_git.join("config")
            }
        } else {
            dot_git.join("config")
        }
    } else {
        dot_git.join("config")
    };

    if let Ok(config_str) = std::fs::read_to_string(&config_path) {
        let p = detect_forge_provider(&config_str);
        if p != ForgeProvider::None {
            return p;
        }
    }

    ForgeProvider::None
}

/// Lists pull requests / merge requests for the repository using the appropriate CLI (`gh` or `glab`).
pub fn list_pull_requests(
    root: &str,
    provider: ForgeProvider,
    state_filter: &str,
) -> Result<Vec<PullRequestItem>, String> {
    match provider {
        ForgeProvider::GitHub => {
            if !is_gh_installed() {
                return Err("GitHub CLI ('gh') is not installed. Install 'gh' or ensure it is in PATH.".to_string());
            }
            let mut cmd = Command::new("gh");
            cmd.current_dir(root);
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
            let output = cmd.output().map_err(|e| format!("Failed to spawn 'gh': {e}"))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(if stderr.is_empty() {
                    "gh pr list exited with failure".to_string()
                } else {
                    stderr
                });
            }
            parse_gh_pr_list(&output.stdout)
        }
        ForgeProvider::GitLab => {
            if !is_glab_installed() {
                return Err("GitLab CLI ('glab') is not installed. Install 'glab' or ensure it is in PATH.".to_string());
            }
            let mut cmd = Command::new("glab");
            cmd.current_dir(root);
            cmd.args(["mr", "list", "-F", "json", "--per-page", "50"]);
            let state_arg = match state_filter.to_lowercase().as_str() {
                "all" => "all",
                "closed" => "closed",
                "merged" => "merged",
                _ => "opened",
            };
            cmd.args(["--state", state_arg]);

            crate::git::exec::hide_console_window(&mut cmd);
            let output = cmd.output().map_err(|e| format!("Failed to spawn 'glab': {e}"))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(if stderr.is_empty() {
                    "glab mr list exited with failure".to_string()
                } else {
                    stderr
                });
            }
            parse_glab_mr_list(&output.stdout)
        }
        ForgeProvider::None => Err("No GitHub or GitLab remote detected for this repository.".to_string()),
    }
}

/// Checks out a pull request / merge request branch locally via `gh pr checkout` or `glab mr checkout`.
pub fn checkout_pull_request(
    root: &str,
    provider: ForgeProvider,
    number_or_id: u64,
) -> Result<String, String> {
    let id_str = number_or_id.to_string();
    let mut cmd = match provider {
        ForgeProvider::GitHub => {
            let mut c = Command::new("gh");
            c.current_dir(root);
            c.args(["pr", "checkout", &id_str]);
            c
        }
        ForgeProvider::GitLab => {
            let mut c = Command::new("glab");
            c.current_dir(root);
            c.args(["mr", "checkout", &id_str]);
            c
        }
        ForgeProvider::None => return Err("No supported forge provider".to_string()),
    };

    crate::git::exec::hide_console_window(&mut cmd);
    let output = cmd.output().map_err(|e| format!("Failed to run checkout command: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "Checkout command failed".to_string()
        } else {
            stderr
        });
    }
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(if stdout.is_empty() {
        format!("Checked out Pull Request #{number_or_id}")
    } else {
        stdout
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_forge_provider() {
        assert_eq!(
            detect_forge_provider("origin https://github.com/owner/repo.git (fetch)"),
            ForgeProvider::GitHub
        );
        assert_eq!(
            detect_forge_provider("origin git@gitlab.com:group/project.git (push)"),
            ForgeProvider::GitLab
        );
        assert_eq!(
            detect_forge_provider("origin https://customgit.internal/repo.git (fetch)"),
            ForgeProvider::None
        );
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
}
