//! GitHub.com and GitHub Enterprise Server: REST API v3 (`api.github.com`, `<server>/api/v3`).
//!
//! The namespaces are the account itself — every repository it reaches, its organizations'
//! included (`/user/repos` with all affiliations, so a token without `read:org` still finds
//! them) — and each organization (`/user/orgs`). Pages of 100 (`per_page`, `page`).

use super::{
    HostingApi, HostingError, HostingUser, Listing, Namespace, NamespaceKind, RemoteRepository,
    listed, read_pages, text_at,
};
use crate::forge::url_encode_component;

pub(super) fn whoami(api: &HostingApi) -> Result<HostingUser, HostingError> {
    let user = api.get_json("user")?;
    Ok(HostingUser {
        login: text_at(&user, &["login"]),
        display_name: text_at(&user, &["name"]),
        id: user.get("id").map(|v| v.to_string()).unwrap_or_default(),
    })
}

/// One page of `path` (which has its own query), and whether another may follow.
fn page(
    api: &HostingApi,
    path: &str,
    page: usize,
) -> Result<(Vec<serde_json::Value>, bool), HostingError> {
    let sep = if path.contains('?') { '&' } else { '?' };
    let items = listed(&api.get_json(&format!("{path}{sep}per_page=100&page={}", page + 1))?);
    let more = items.len() == 100;
    Ok((items, more))
}

pub(super) fn namespaces(api: &HostingApi) -> Result<Listing<Namespace>, HostingError> {
    let orgs = read_pages(|n| page(api, "user/orgs", n))?;
    let mut items = vec![Namespace {
        kind: NamespaceKind::Mine,
        id: String::new(),
        name: "Your repositories".to_string(),
        depth: 0,
    }];
    let mut found: Vec<Namespace> = orgs
        .items
        .iter()
        .map(|org| text_at(org, &["login"]))
        .filter(|login| !login.is_empty())
        .map(|login| Namespace {
            kind: NamespaceKind::Organization,
            name: login.clone(),
            id: login,
            depth: 0,
        })
        .collect();
    found.sort_by_key(|ns| ns.name.to_lowercase());
    items.extend(found);
    Ok(Listing {
        items,
        truncated: orgs.truncated,
    })
}

pub(super) fn repositories(
    api: &HostingApi,
    namespace: &Namespace,
) -> Result<Listing<RemoteRepository>, HostingError> {
    let path = match namespace.kind {
        NamespaceKind::Organization => format!(
            "orgs/{}/repos?type=all",
            url_encode_component(&namespace.id)
        ),
        _ => "user/repos?affiliation=owner,collaborator,organization_member".to_string(),
    };
    let pages = read_pages(|n| page(api, &path, n))?;
    Ok(Listing {
        items: pages.items.iter().map(repository).collect(),
        truncated: pages.truncated,
    })
}

pub(super) fn repository(repo: &serde_json::Value) -> RemoteRepository {
    let flag = |key: &str| repo.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    RemoteRepository {
        name: text_at(repo, &["name"]),
        full_name: text_at(repo, &["full_name"]),
        group: text_at(repo, &["owner", "login"]),
        description: text_at(repo, &["description"]),
        https_url: text_at(repo, &["clone_url"]),
        ssh_url: text_at(repo, &["ssh_url"]),
        web_url: text_at(repo, &["html_url"]),
        private: flag("private"),
        default_branch: text_at(repo, &["default_branch"]),
        updated_at: [
            text_at(repo, &["pushed_at"]),
            text_at(repo, &["updated_at"]),
        ]
        .into_iter()
        .find(|t| !t.is_empty())
        .unwrap_or_default(),
        archived: flag("archived"),
    }
}
