//! Bitbucket Cloud (REST API 2.0 at `api.bitbucket.org/2.0`) and Bitbucket Data Center
//! (REST API 1.0 at `<server>/rest/api/1.0`).
//!
//! Cloud: the namespaces are the account's workspaces (`/user/workspaces`, or the older
//! `/workspaces?role=member` where that is missing); a workspace's repositories are grouped by
//! project. Its pages carry the URL of the next one (`next`).
//!
//! Data Center: the namespaces are the user's personal repositories (project `~<user>`) and
//! the projects it can read; pages go by `start`, until `isLastPage`.

use super::{
    HostingApi, HostingError, HostingKind, HostingUser, Listing, Namespace, NamespaceKind,
    RemoteRepository, listed, read_pages, text_at,
};
use crate::forge::url_encode_component;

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
