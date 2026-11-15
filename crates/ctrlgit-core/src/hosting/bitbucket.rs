//! Bitbucket Cloud (REST API 2.0 at `api.bitbucket.org/2.0`) and Bitbucket Data Center
//! (REST API 1.0 at `<server>/rest/api/1.0`).
//!
//! Cloud: the namespaces are the account's workspaces (`/user/workspaces`, or the older
//! `/workspaces?role=member` where that is missing); a workspace's repositories are grouped by
//! project. Its pages carry the URL of the next one (`next`).
//!
//! Data Center: the namespaces are the user's personal repositories (project `~<user>`) and
//! the projects it can read; pages go by `start`, until `isLastPage`.
//!
//! The pull requests of an open repository are listed here too ([`pull_requests`]), for
//! [`crate::forge::list_pull_requests`].

use super::{
    HostingApi, HostingError, HostingKind, HostingUser, Listing, Namespace, NamespaceKind,
    RemoteRepository, listed, read_pages, text_at,
};
use crate::forge::{PullRequestItem, PullRequestState, url_encode_component};

pub(super) fn whoami(api: &HostingApi) -> Result<HostingUser, HostingError> {
    if api.kind == HostingKind::Bitbucket {
        let user = api.get_json("user")?;
        let login = [text_at(&user, &["username"]), text_at(&user, &["nickname"])]
            .into_iter()
            .find(|name| !name.is_empty())
            .unwrap_or_default();
        return Ok(HostingUser {
            login,
            display_name: text_at(&user, &["display_name"]),
            id: text_at(&user, &["uuid"]),
        });
    }
    // Data Center has no "who am I" in its REST API; the application links' servlet answers
    // the signed-in user's name as text, and nothing for an anonymous visitor.
    let login = api
        .get_text(&format!("{}/plugins/servlet/applinks/whoami", api.web_base))?
        .trim()
        .to_string();
    if login.is_empty() {
        return Err(HostingError {
            status: Some(401),
            message: "Bitbucket Data Center: the server did not accept the token (it answered as to an anonymous visitor). Check that it is valid and not expired.".to_string(),
        });
    }
    Ok(HostingUser {
        id: login.clone(),
        login,
        display_name: String::new(),
    })
}

/// Every page of a Cloud listing, following each answer's `next`.
fn cloud_pages(api: &HostingApi, first: &str) -> Result<Listing<serde_json::Value>, HostingError> {
    let mut next = Some(first.to_string());
    read_pages(|_| {
        let Some(url) = next.take() else {
            return Ok((Vec::new(), false));
        };
        let answer = api.get_json(&url)?;
        // The next page's URL comes from the server: followed, with the token, only on the
        // API it came from.
        next = answer
            .get("next")
            .and_then(|n| n.as_str())
            .filter(|n| n.starts_with(&format!("{}/", api.api_base)))
            .map(str::to_string);
        Ok((listed(&answer), next.is_some()))
    })
}

/// Every page of a Data Center listing, from `start` 0 until `isLastPage`.
fn server_pages(api: &HostingApi, path: &str) -> Result<Listing<serde_json::Value>, HostingError> {
    let sep = if path.contains('?') { '&' } else { '?' };
    let mut start = 0u64;
    read_pages(|_| {
        let answer = api.get_json(&format!("{path}{sep}limit=100&start={start}"))?;
        let last = answer
            .get("isLastPage")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        match answer.get("nextPageStart").and_then(|v| v.as_u64()) {
            Some(next) if !last => start = next,
            _ => return Ok((listed(&answer), false)),
        }
        Ok((listed(&answer), true))
    })
}

pub(super) fn namespaces(api: &HostingApi) -> Result<Listing<Namespace>, HostingError> {
    if api.kind == HostingKind::Bitbucket {
        let workspaces = match cloud_pages(api, "user/workspaces?pagelen=100") {
            // Servers without the newer listing.
            Err(error) if matches!(error.status, Some(404 | 410)) => {
                cloud_pages(api, "workspaces?role=member&pagelen=100")?
            }
            other => other?,
        };
        let mut items: Vec<Namespace> = workspaces
            .items
            .iter()
            .filter_map(|entry| {
                // `/user/workspaces` wraps each one in its membership.
                let workspace = entry.get("workspace").unwrap_or(entry);
                let slug = text_at(workspace, &["slug"]);
                (!slug.is_empty()).then(|| Namespace {
                    kind: NamespaceKind::Workspace,
                    name: [text_at(workspace, &["name"]), slug.clone()]
                        .into_iter()
                        .find(|n| !n.is_empty())
                        .unwrap_or_default(),
                    id: slug,
                    depth: 0,
                })
            })
            .collect();
        items.sort_by_key(|ns| ns.name.to_lowercase());
        return Ok(Listing {
            items,
            truncated: workspaces.truncated,
        });
    }

    let projects = server_pages(api, "projects")?;
    let mut items: Vec<Namespace> = projects
        .items
        .iter()
        .filter_map(|project| {
            let key = text_at(project, &["key"]);
            (!key.is_empty()).then(|| Namespace {
                kind: NamespaceKind::Project,
                name: format!("{} ({key})", text_at(project, &["name"])),
                id: key,
                depth: 0,
            })
        })
        .collect();
    items.sort_by_key(|ns| ns.name.to_lowercase());
    // The user's personal repositories, when the server says who the user is.
    if let Ok(user) = whoami(api) {
        items.insert(
            0,
            Namespace {
                kind: NamespaceKind::Project,
                id: format!("~{}", user.login),
                name: format!("Personal ({})", user.login),
                depth: 0,
            },
        );
    }
    Ok(Listing {
        items,
        truncated: projects.truncated,
    })
}

pub(super) fn repositories(
    api: &HostingApi,
    namespace: &Namespace,
) -> Result<Listing<RemoteRepository>, HostingError> {
    let id = url_encode_component(&namespace.id);
    if api.kind == HostingKind::Bitbucket {
        let pages = cloud_pages(api, &format!("repositories/{id}?pagelen=100&sort=slug"))?;
        return Ok(Listing {
            items: pages.items.iter().map(cloud_repository).collect(),
            truncated: pages.truncated,
        });
    }
    let pages = server_pages(api, &format!("projects/{id}/repos"))?;
    Ok(Listing {
        items: pages.items.iter().map(server_repository).collect(),
        truncated: pages.truncated,
    })
}

/// The `href` of the link named `name` in a `links.clone` list.
fn clone_link(repo: &serde_json::Value, names: &[&str]) -> String {
    repo.get("links")
        .and_then(|l| l.get("clone"))
        .and_then(|c| c.as_array())
        .into_iter()
        .flatten()
        .find(|link| names.contains(&text_at(link, &["name"]).as_str()))
        .map(|link| text_at(link, &["href"]))
        .unwrap_or_default()
}

pub(super) fn cloud_repository(repo: &serde_json::Value) -> RemoteRepository {
    let full_name = text_at(repo, &["full_name"]);
    RemoteRepository {
        name: text_at(repo, &["name"]),
        group: [
            text_at(repo, &["project", "name"]),
            text_at(repo, &["workspace", "slug"]),
        ]
        .into_iter()
        .find(|g| !g.is_empty())
        .unwrap_or_default(),
        description: text_at(repo, &["description"]),
        https_url: clone_link(repo, &["https"]),
        ssh_url: clone_link(repo, &["ssh"]),
        web_url: text_at(repo, &["links", "html", "href"]),
        private: repo
            .get("is_private")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        default_branch: text_at(repo, &["mainbranch", "name"]),
        updated_at: text_at(repo, &["updated_on"]),
        archived: false,
        full_name,
    }
}

pub(super) fn server_repository(repo: &serde_json::Value) -> RemoteRepository {
    let key = text_at(repo, &["project", "key"]);
    let slug = text_at(repo, &["slug"]);
    RemoteRepository {
        name: text_at(repo, &["name"]),
        full_name: format!("{key}/{slug}"),
        group: [text_at(repo, &["project", "name"]), key]
            .into_iter()
            .find(|g| !g.is_empty())
            .unwrap_or_default(),
        description: text_at(repo, &["description"]),
        https_url: clone_link(repo, &["http", "https"]),
        ssh_url: clone_link(repo, &["ssh"]),
        web_url: repo
            .get("links")
            .and_then(|l| l.get("self"))
            .and_then(|s| s.as_array())
            .and_then(|s| s.first())
            .map(|link| text_at(link, &["href"]))
            .unwrap_or_default(),
        private: !repo
            .get("public")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        default_branch: String::new(),
        updated_at: String::new(),
        archived: repo
            .get("archived")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    }
}
/// How many pull requests a list reads at most: two pages of 50, the most recently updated
/// first. A longer list is cut and says so ([`Listing::truncated`]).
pub const PULL_REQUEST_LIMIT: usize = 100;

/// The pull requests of `project_path` (`workspace/repo` on Cloud, `PROJ/repo` or `~user/repo`
/// on Data Center) in `state_filter` (`open`, `merged`, `closed`, anything else for all).
pub(super) fn pull_requests(
    api: &HostingApi,
    project_path: &str,
    state_filter: &str,
) -> Result<Listing<PullRequestItem>, HostingError> {
    let Some((owner, repo)) = project_path.trim_matches('/').rsplit_once('/') else {
        return Err(HostingError::new(format!(
            "{}: '{project_path}' does not name a repository",
            api.kind.label()
        )));
    };
    let (owner, repo) = (url_encode_component(owner), url_encode_component(repo));
    let filter = state_filter.to_ascii_lowercase();
    let mut items = Vec::new();
    let mut truncated = false;
    if api.kind == HostingKind::Bitbucket {
        // Without a state the list has only the open ones.
        let states: &[&str] = match filter.as_str() {
            "open" => &["OPEN"],
            "merged" => &["MERGED"],
            "closed" => &["DECLINED", "SUPERSEDED"],
            _ => &["OPEN", "MERGED", "DECLINED", "SUPERSEDED"],
        };
        let query: String = states.iter().map(|s| format!("&state={s}")).collect();
        let mut next = Some(format!(
            "repositories/{owner}/{repo}/pullrequests?pagelen=50&sort=-updated_on{query}"
        ));
        while let Some(url) = next.take() {
            let answer = api.get_json(&url)?;
            items.extend(listed(&answer).iter().filter_map(cloud_pull_request));
            // Followed, with the token, only on the API it came from.
            next = answer
                .get("next")
                .and_then(|n| n.as_str())
                .filter(|n| n.starts_with(&format!("{}/", api.api_base)))
                .map(str::to_string);
            if items.len() >= PULL_REQUEST_LIMIT {
                truncated = next.is_some() || items.len() > PULL_REQUEST_LIMIT;
                break;
            }
        }
    } else {
        let state = match filter.as_str() {
            "open" => "OPEN",
            "merged" => "MERGED",
            "closed" => "DECLINED",
            _ => "ALL",
        };
        let path =
            format!("projects/{owner}/repos/{repo}/pull-requests?state={state}&order=NEWEST");
        let mut start = 0u64;
        loop {
            let answer = api.get_json(&format!("{path}&limit=50&start={start}"))?;
            items.extend(listed(&answer).iter().filter_map(server_pull_request));
            let last = answer
                .get("isLastPage")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let next = answer.get("nextPageStart").and_then(|v| v.as_u64());
            if items.len() >= PULL_REQUEST_LIMIT {
                truncated = !last || items.len() > PULL_REQUEST_LIMIT;
                break;
            }
            match next {
                Some(next) if !last && next > start => start = next,
                _ => break,
            }
        }
    }
    items.truncate(PULL_REQUEST_LIMIT);
    Ok(Listing { items, truncated })
}

/// The first of `texts` that is not empty, or `unknown`.
fn first_name(texts: [String; 2]) -> String {
    texts
        .into_iter()
        .find(|t| !t.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

/// A pull request of Bitbucket Cloud's list.
pub(crate) fn cloud_pull_request(pr: &serde_json::Value) -> Option<PullRequestItem> {
    let number = pr.get("id")?.as_u64()?;
    let source_repo = text_at(pr, &["source", "repository", "full_name"]);
    let target_repo = text_at(pr, &["destination", "repository", "full_name"]);
    let from_fork = !source_repo.is_empty()
        && !target_repo.is_empty()
        && !source_repo.eq_ignore_ascii_case(&target_repo);
    Some(PullRequestItem {
        number,
        title: text_at(pr, &["title"]),
        author: first_name([
            text_at(pr, &["author", "display_name"]),
            text_at(pr, &["author", "nickname"]),
        ]),
        head_ref: text_at(pr, &["source", "branch", "name"]),
        base_ref: text_at(pr, &["destination", "branch", "name"]),
        state: match text_at(pr, &["state"]).to_ascii_uppercase().as_str() {
            "OPEN" => PullRequestState::Open,
            "MERGED" => PullRequestState::Merged,
            // DECLINED, SUPERSEDED
            _ => PullRequestState::Closed,
        },
        is_draft: pr.get("draft").and_then(|d| d.as_bool()).unwrap_or(false),
        url: text_at(pr, &["links", "html", "href"]),
        updated_at: text_at(pr, &["updated_on"]),
        head_sha: text_at(pr, &["source", "commit", "hash"]),
        head_repo: if from_fork {
            source_repo
        } else {
            String::new()
        },
    })
}

/// A pull request of Bitbucket Data Center's list.
pub(crate) fn server_pull_request(pr: &serde_json::Value) -> Option<PullRequestItem> {
    let number = pr.get("id")?.as_u64()?;
    let repo_of = |side: &str| {
        let key = text_at(pr, &[side, "repository", "project", "key"]);
        let slug = text_at(pr, &[side, "repository", "slug"]);
        (!key.is_empty() && !slug.is_empty()).then(|| format!("{key}/{slug}"))
    };
    let from_fork = matches!(
        (repo_of("fromRef"), repo_of("toRef")),
        (Some(from), Some(to)) if !from.eq_ignore_ascii_case(&to)
    );
    let branch = |side: &str| {
        let shown = text_at(pr, &[side, "displayId"]);
        if shown.is_empty() {
            let id = text_at(pr, &[side, "id"]);
            id.strip_prefix("refs/heads/").unwrap_or(&id).to_string()
        } else {
            shown
        }
    };
    // Milliseconds since 1970, written as the other services write a time.
    let updated_at = pr
        .get("updatedDate")
        .and_then(|d| d.as_i64())
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default();
    Some(PullRequestItem {
        number,
        title: text_at(pr, &["title"]),
        author: first_name([
            text_at(pr, &["author", "user", "displayName"]),
            text_at(pr, &["author", "user", "name"]),
        ]),
        head_ref: branch("fromRef"),
        base_ref: branch("toRef"),
        state: match text_at(pr, &["state"]).to_ascii_uppercase().as_str() {
            "OPEN" => PullRequestState::Open,
            "MERGED" => PullRequestState::Merged,
            _ => PullRequestState::Closed,
        },
        is_draft: pr.get("draft").and_then(|d| d.as_bool()).unwrap_or(false),
        url: pr
            .get("links")
            .and_then(|l| l.get("self"))
            .and_then(|s| s.as_array())
            .and_then(|s| s.first())
            .map(|link| text_at(link, &["href"]))
            .unwrap_or_default(),
        updated_at,
        head_sha: text_at(pr, &["fromRef", "latestCommit"]),
        head_repo: if from_fork {
            repo_of("fromRef").unwrap_or_default()
        } else {
            String::new()
        },
    })
}
