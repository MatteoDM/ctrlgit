//! GitLab.com and GitLab Self-Managed: REST API v4 (`<server>/api/v4`).
//!
//! The namespaces are the account's own projects — every project it is a member of
//! (`/projects?membership=true`) — and each group it is a member of, subgroups included
//! (`/groups?min_access_level=10`), sorted by their full path so that a subgroup follows its
//! parent. Pages of 100 (`per_page`, `page`). Projects are read in their short form
//! (`simple=true`), with the archived ones asked apart (`archived=true`).

use super::{
    HostingApi, HostingError, HostingUser, Listing, Namespace, NamespaceKind, RemoteRepository,
    listed, read_pages, text_at,
};
use crate::forge::url_encode_component;
use std::collections::HashSet;

pub(super) fn whoami(api: &HostingApi) -> Result<HostingUser, HostingError> {
    let user = api.get_json("user")?;
    Ok(HostingUser {
        login: text_at(&user, &["username"]),
        display_name: text_at(&user, &["name"]),
        id: user.get("id").map(|v| v.to_string()).unwrap_or_default(),
    })
}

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
    // 10: Guest, the lowest role; without it gitlab.com lists every public group.
    let groups = read_pages(|n| page(api, "groups?min_access_level=10&all_available=false", n))?;
    // By the parts of the path, not by the path as text: `-` and `.` come before `/`, which put
    // `acme-labs` between `acme` and `acme/tools`, then drawn as a subgroup of `acme-labs`.
    let mut found: Vec<(Vec<String>, Namespace)> = groups
        .items
        .iter()
        .filter_map(|group| {
            let id = group.get("id")?.to_string();
            let path = text_at(group, &["full_path"]);
            let name = [text_at(group, &["full_name"]), path.clone()]
                .into_iter()
                .find(|n| !n.is_empty())?;
            Some((
                path.to_lowercase().split('/').map(str::to_string).collect(),
                Namespace {
                    kind: NamespaceKind::Group,
                    id,
                    depth: path.matches('/').count(),
                    name,
                },
            ))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let mut items = vec![Namespace {
        kind: NamespaceKind::Mine,
        id: String::new(),
        name: "Your projects".to_string(),
        depth: 0,
    }];
    items.extend(found.into_iter().map(|(_, ns)| ns));
    Ok(Listing {
        items,
        truncated: groups.truncated,
    })
}

pub(super) fn repositories(
    api: &HostingApi,
    namespace: &Namespace,
) -> Result<Listing<RemoteRepository>, HostingError> {
    let path = match namespace.kind {
        NamespaceKind::Group => format!(
            "groups/{}/projects?include_subgroups=false&order_by=path&sort=asc",
            url_encode_component(&namespace.id)
        ),
        _ => "projects?membership=true&order_by=path&sort=asc".to_string(),
    };
    // `simple=true`: on gitlab.com 43 projects come in 0.7 s and 43 KB instead of 2.3 s and
    // 229 KB. It has the visibility (the lock) but not `archived`, asked apart below.
    let simple = read_pages(|n| page(api, &format!("{path}&simple=true"), n))?;
    if simple
        .items
        .iter()
        .any(|project| project.get("visibility").is_none())
    {
        // An older server leaves the visibility out of the simple answer: the whole one.
        let pages = read_pages(|n| page(api, &path, n))?;
        return Ok(Listing {
            items: pages.items.iter().map(repository).collect(),
            truncated: pages.truncated,
        });
    }
    let archived = if simple.items.is_empty() {
        HashSet::new()
    } else {
        // Usually a few. Not being able to tell them is no reason to list nothing.
        read_pages(|n| page(api, &format!("{path}&archived=true&simple=true"), n))
            .map(|pages| pages.items.iter().filter_map(project_id).collect())
            .unwrap_or_default()
    };
    Ok(Listing {
        items: simple
            .items
            .iter()
            .map(|project| RemoteRepository {
                archived: project_id(project).is_some_and(|id| archived.contains(&id)),
                ..repository(project)
            })
            .collect(),
        truncated: simple.truncated,
    })
}

fn project_id(project: &serde_json::Value) -> Option<String> {
    project.get("id").map(|id| id.to_string())
}

pub(super) fn repository(project: &serde_json::Value) -> RemoteRepository {
    let full_name = text_at(project, &["path_with_namespace"]);
    let group = [
        text_at(project, &["namespace", "full_path"]),
        full_name
            .rsplit_once('/')
            .map(|(group, _)| group.to_string())
            .unwrap_or_default(),
    ]
    .into_iter()
    .find(|g| !g.is_empty())
    .unwrap_or_default();
    RemoteRepository {
        name: text_at(project, &["name"]),
        full_name,
        group,
        description: text_at(project, &["description"]),
        https_url: text_at(project, &["http_url_to_repo"]),
        ssh_url: text_at(project, &["ssh_url_to_repo"]),
        web_url: text_at(project, &["web_url"]),
        // Missing from older servers' answers: taken for private, the safer reading.
        private: text_at(project, &["visibility"]) != "public",
        default_branch: text_at(project, &["default_branch"]),
        updated_at: text_at(project, &["last_activity_at"]),
        archived: project
            .get("archived")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    }
}
