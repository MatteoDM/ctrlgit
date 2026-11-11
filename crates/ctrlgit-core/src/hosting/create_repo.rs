//! A new, empty repository on a service, as the *Init* tab's "create on <service>" does it,
//! before the local repository is pushed to it:
//!
//! | Service | Where | Request |
//! |---------|-------|---------|
//! | GitHub, GitHub Enterprise | the account, an organization | `POST /user/repos`, `POST /orgs/{org}/repos` |
//! | GitLab | the account, a group (Developer and above) | `POST /projects` (`namespace_id`) |
//! | Bitbucket Cloud | a workspace (its default project) | `POST /2.0/repositories/{workspace}/{slug}` |
//! | Bitbucket Data Center | a project, the personal one | `POST /rest/api/1.0/projects/{key}/repos` |
//! | Azure DevOps (Server) | a project of an organization or collection | `POST {org}/{project}/_apis/git/repositories` |
//!
//! Nothing is put in the new repository (no README, no license: GitHub's `auto_init` stays
//! off), so the first push of the local branch is its whole history. On Azure DevOps the
//! project decides who sees the repository: there is no private or public of its own.

use super::{
    HostingApi, HostingError, HostingKind, Listing, Namespace, NamespaceKind, RemoteRepository,
    azure, bitbucket, gcm, github, gitlab, list_namespaces, listed, read_pages, server_message,
};
use crate::config::ForgeAccountConfig;
use crate::forge::url_encode_component;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The repository to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRemoteRepository {
    pub name: String,
    pub description: String,
    pub private: bool,
}

/// The places of the account where it may create a repository: on GitHub itself and its
/// organizations; on GitLab itself and the groups where it is at least Developer; on Bitbucket
/// its workspaces; on Bitbucket Data Center its projects and personal repositories; on Azure
/// DevOps the projects of each organization or collection ([`NamespaceKind::AzureProject`]).
pub fn creation_namespaces(api: &HostingApi) -> Result<Listing<Namespace>, HostingError> {
    match api.kind.family() {
        HostingKind::GitLab => {
            let mut listing = list_namespaces(api)?;
            // 30: Developer, who may create projects where the group lets them (Maintainer
            // always can). Asked apart: the listing of Clone has every group, Guest included.
            let allowed = read_pages(|page| {
                let items = listed(&api.get_json(&format!(
                    "groups?min_access_level=30&all_available=false&per_page=100&page={}",
                    page + 1
                ))?);
                let more = items.len() == 100;
                Ok((items, more))
            })?;
            let ids: Vec<String> = allowed
                .items
                .iter()
                .filter_map(|g| g.get("id").map(|id| id.to_string()))
                .collect();
            listing
                .items
                .retain(|ns| ns.kind == NamespaceKind::Mine || ids.contains(&ns.id));
            Ok(listing)
        }
        HostingKind::AzureDevOps => {
            let places = list_namespaces(api)?;
            let mut items = Vec::new();
            let mut truncated = places.truncated;
            for place in &places.items {
                let projects = azure_projects(api, &place.id)?;
                truncated |= projects.truncated;
                items.extend(projects.items);
            }
            Ok(Listing { items, truncated })
        }
        _ => {
            let mut listing = list_namespaces(api)?;
            for ns in &mut listing.items {
                if ns.kind == NamespaceKind::Mine {
                    ns.name = "Your account".to_string();
                }
            }
            Ok(listing)
        }
    }
}

/// The projects of the Azure organization or collection `place`: their id is `place/projectId`
/// (neither an organization nor a collection has a `/` in its name).
fn azure_projects(api: &HostingApi, place: &str) -> Result<Listing<Namespace>, HostingError> {
    let mut api = api.clone();
    api.collection = place.to_string();
    let read = |api: &HostingApi| {
        read_pages(|page| {
            let items = listed(&api.get_json(&format!(
                "{}/_apis/projects?api-version={}&$top=100&$skip={}",
                azure::collection_base(api),
                api.api_version,
                page * 100
            ))?);
            let more = items.len() == 100;
            Ok((items, more))
        })
    };
    let projects = match read(&api) {
        // A server older than the version the account knows: asked in the one it takes.
        Err(error) if api.kind == HostingKind::AzureDevOpsServer && error.status == Some(400) => {
            api.api_version = super::detect_api_version(&api)?;
            read(&api)?
        }
        other => other?,
    };
    let mut items: Vec<Namespace> = projects
        .items
        .iter()
        .filter_map(|project| {
            let id = azure::text(project, "id");
            let name = azure::text(project, "name");
            (!id.is_empty() && !name.is_empty()).then(|| Namespace {
                kind: NamespaceKind::AzureProject,
                id: format!("{place}/{id}"),
                name: format!("{place} / {name}"),
                depth: 0,
            })
        })
        .collect();
    items.sort_by_key(|ns| ns.name.to_lowercase());
    Ok(Listing {
        items,
        truncated: projects.truncated,
    })
}

/// The slug Bitbucket Cloud names a repository by in its URL: lower case, letters, digits,
/// `-`, `_` and `.`, anything else a `-`.
pub fn bitbucket_slug(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// Creates `repo` in `namespace` (one of [`creation_namespaces`]) on the service of `api`, empty.
/// Returns the repository with the URLs to push to.
pub fn create_repository(
    api: &HostingApi,
    namespace: &Namespace,
    repo: &NewRemoteRepository,
) -> Result<RemoteRepository, HostingError> {
    let name = repo.name.trim();
    if name.is_empty() {
        return Err(HostingError::new("Enter the repository's name"));
    }
    let description = repo.description.trim();
    let id = url_encode_component(&namespace.id);
    let (url, body): (String, serde_json::Value) = match api.kind {
        HostingKind::GitHub | HostingKind::GitHubEnterprise => (
            match namespace.kind {
                NamespaceKind::Organization => format!("orgs/{id}/repos"),
                _ => "user/repos".to_string(),
            },
            serde_json::json!({
                "name": name,
                "description": description,
                "private": repo.private,
                "auto_init": false,
            }),
        ),
        HostingKind::GitLab | HostingKind::GitLabSelfManaged => {
            let mut body = serde_json::json!({
                "name": name,
                "description": description,
                "visibility": if repo.private { "private" } else { "public" },
            });
            if namespace.kind == NamespaceKind::Group {
                body["namespace_id"] = serde_json::Value::String(namespace.id.clone());
            }
            ("projects".to_string(), body)
        }
        HostingKind::Bitbucket => (
            format!(
                "repositories/{id}/{}",
                url_encode_component(&bitbucket_slug(name))
            ),
            serde_json::json!({
                "scm": "git",
                "name": name,
                "description": description,
                "is_private": repo.private,
            }),
        ),
        HostingKind::BitbucketDataCenter => {
            let mut body = serde_json::json!({ "name": name, "scmId": "git" });
            if !description.is_empty() {
                body["description"] = serde_json::Value::String(description.to_string());
            }
            // Public needs a permission of the project: asked only when wanted.
            if !repo.private {
                body["public"] = serde_json::Value::Bool(true);
            }
            (format!("projects/{id}/repos"), body)
        }
        HostingKind::AzureDevOps | HostingKind::AzureDevOpsServer => {
            let Some((place, project)) = namespace.id.split_once('/') else {
                return Err(HostingError::new(format!(
                    "{}: choose a project to create the repository in",
                    api.kind.label()
                )));
            };
            let mut at = api.clone();
            at.collection = place.to_string();
            (
                format!(
                    "{}/{}/_apis/git/repositories?api-version={}",
                    azure::collection_base(&at),
                    url_encode_component(project),
                    at.api_version
                ),
                serde_json::json!({ "name": name, "project": { "id": project } }),
            )
        }
    };
    let (status, answer) = api.post_json(&url, &body)?;
    if (200..300).contains(&status) && !super::is_html_response(&answer) {
        let value: serde_json::Value = serde_json::from_slice(&answer).map_err(|e| {
            HostingError::new(format!(
                "{}: the repository was created, but the answer could not be read ({e})",
                api.kind.label()
            ))
        })?;
        return Ok(match api.kind {
            HostingKind::GitHub | HostingKind::GitHubEnterprise => github::repository(&value),
            HostingKind::GitLab | HostingKind::GitLabSelfManaged => gitlab::repository(&value),
            HostingKind::Bitbucket => bitbucket::cloud_repository(&value),
            HostingKind::BitbucketDataCenter => bitbucket::server_repository(&value),
            _ => azure::repository(&value, namespace.id.split('/').next().unwrap_or_default()),
        });
    }
    Err(creation_error(api, namespace, name, status, &answer))
}

/// What to tell the user about a refused creation.
fn creation_error(
    api: &HostingApi,
    namespace: &Namespace,
    name: &str,
    status: u16,
    answer: &[u8],
) -> HostingError {
    let service = api.kind.label();
    let said = String::from_utf8_lossy(answer).to_ascii_lowercase();
    let exists = said.contains("already exist")
        || said.contains("has already been taken")
        || (status == 409 && api.kind.family() != HostingKind::AzureDevOps)
        || said.contains("already in use");
    if exists && matches!(status, 400 | 409 | 422) {
        return HostingError {
            status: Some(status),
            message: format!(
                "{service}: there is already a repository named '{name}' in {}. Choose another name.",
                namespace.name
            ),
        };
    }
    match (status, server_message(answer)) {
        (401 | 203, _) => api.http_error(status, "", answer),
        (403, detail) => HostingError {
            status: Some(status),
            message: format!(
                "{service}: this account may not create repositories in {} (HTTP 403){}{}",
                namespace.name,
                match api.kind.family() {
                    HostingKind::GitHub =>
                        ". The token needs the repo scope, and the organization may allow only its owners",
                    HostingKind::GitLab => ". The token needs the api scope",
                    _ => "",
                },
                detail
                    .map(|d| format!(". The server said: {d}"))
                    .unwrap_or_default()
            ),
        },
        (_, Some(detail)) if !super::is_html_response(answer) => HostingError {
            status: Some(status),
            message: format!("{service}: the repository was not created: {detail} (HTTP {status})"),
        },
        _ => api.http_error(status, "", answer),
    }
}

/// [`creation_namespaces`] for `account` on `kind`, with the token of its way of signing in.
/// Off the UI thread.
pub fn creation_namespaces_of_account(
    kind: HostingKind,
    account: &ForgeAccountConfig,
    interactive: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<Listing<Namespace>, String> {
    gcm::shared()
        .call(kind, account, interactive, cancel, creation_namespaces)
        .map_err(String::from)
}

/// [`create_repository`] for `account` on `kind` (Git Credential Manager may open the browser:
/// the user asked for it). Off the UI thread.
pub fn create_repository_on_account(
    kind: HostingKind,
    account: &ForgeAccountConfig,
    namespace: &Namespace,
    repo: &NewRemoteRepository,
    cancel: &Arc<AtomicBool>,
) -> Result<RemoteRepository, String> {
    gcm::shared()
        .call(kind, account, true, cancel, |api| {
            create_repository(api, namespace, repo)
        })
        .map_err(String::from)
}

/// Which of a repository's two addresses to push to: SSH when asked and it has one.
pub fn push_url(repo: &RemoteRepository, ssh: bool) -> &str {
    if ssh && !repo.ssh_url.trim().is_empty() {
        repo.ssh_url.trim()
    } else {
        repo.https_url.trim()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosting::{Credential, text_at as text};
    use crate::test_http::{Server, answer};

    fn api(kind: HostingKind, server: &Server) -> HostingApi {
        HostingApi::new(
            kind,
            if kind.is_cloud() {
                kind.default_host()
            } else {
                "https://server.invalid"
            },
            Credential::Bearer("t0ken".into()),
        )
        .at(&server.base, &server.base)
    }

    fn ns(kind: NamespaceKind, id: &str, name: &str) -> Namespace {
        Namespace {
            kind,
            id: id.into(),
            name: name.into(),
            depth: 0,
        }
    }

    fn new_repo(private: bool) -> NewRemoteRepository {
        NewRemoteRepository {
            name: " My Tool ".into(),
            description: "A tool".into(),
            private,
        }
    }

    /// The `index`-th of the requests answered since the last call.
    fn body(server: &Server, index: usize) -> (String, serde_json::Value) {
        let requests = server.requests_with_bodies();
        let (lines, body) = &requests[index];
        (
            lines[0].clone(),
            serde_json::from_str(body).unwrap_or(serde_json::Value::Null),
        )
    }

    #[test]
    fn github_creates_on_the_account_or_in_an_organization() {
        let made = r#"{"name":"My-Tool","full_name":"acme/My-Tool","owner":{"login":"acme"},"clone_url":"https://github.com/acme/My-Tool.git","ssh_url":"git@github.com:acme/My-Tool.git","private":true}"#;
        let server = Server::answering(vec![answer(201, made), answer(201, made)]);
        let api = api(HostingKind::GitHub, &server);
        let repo = create_repository(
            &api,
            &ns(NamespaceKind::Organization, "acme", "acme"),
            &new_repo(true),
        )
        .unwrap();
        assert_eq!(repo.https_url, "https://github.com/acme/My-Tool.git");
        assert_eq!(push_url(&repo, true), "git@github.com:acme/My-Tool.git");
        let (line, sent) = body(&server, 0);
        assert!(line.starts_with("POST /orgs/acme/repos "), "{line}");
        assert_eq!(sent["name"], "My Tool");
        assert_eq!(sent["private"], true);
        assert_eq!(sent["auto_init"], false);
        assert_eq!(sent["description"], "A tool");

        create_repository(
            &api,
            &ns(NamespaceKind::Mine, "", "Your account"),
            &new_repo(false),
        )
        .unwrap();
        let (line, sent) = body(&server, 0);
        assert!(line.starts_with("POST /user/repos "), "{line}");
        assert_eq!(sent["private"], false);
    }

    #[test]
    fn gitlab_names_the_group_and_the_visibility() {
        let made = r#"{"name":"My Tool","path_with_namespace":"platform/my-tool","http_url_to_repo":"https://gitlab.com/platform/my-tool.git","ssh_url_to_repo":"git@gitlab.com:platform/my-tool.git","visibility":"public"}"#;
        let server = Server::answering(vec![answer(201, made), answer(201, made)]);
        let api = api(HostingKind::GitLab, &server);
        let repo = create_repository(
            &api,
            &ns(NamespaceKind::Group, "42", "Platform"),
            &new_repo(false),
        )
        .unwrap();
        assert!(!repo.private);
        let (line, sent) = body(&server, 0);
        assert!(line.starts_with("POST /projects "), "{line}");
        assert_eq!(sent["namespace_id"], "42");
        assert_eq!(sent["visibility"], "public");
        create_repository(
            &api,
            &ns(NamespaceKind::Mine, "", "Your account"),
            &new_repo(true),
        )
        .unwrap();
        let (_, sent) = body(&server, 0);
        assert!(sent.get("namespace_id").is_none());
        assert_eq!(sent["visibility"], "private");
    }

    #[test]
    fn bitbucket_creates_by_slug_and_the_server_in_its_project() {
        let made = r#"{"name":"My Tool","full_name":"team/my-tool","is_private":true,"links":{"clone":[{"name":"https","href":"https://bitbucket.org/team/my-tool.git"},{"name":"ssh","href":"git@bitbucket.org:team/my-tool.git"}]}}"#;
        let server = Server::answering(vec![answer(200, made)]);
        let repo = create_repository(
            &api(HostingKind::Bitbucket, &server),
            &ns(NamespaceKind::Workspace, "team", "Team"),
            &new_repo(true),
        )
        .unwrap();
        assert_eq!(repo.ssh_url, "git@bitbucket.org:team/my-tool.git");
        let (line, sent) = body(&server, 0);
        assert!(
            line.starts_with("POST /repositories/team/my-tool "),
            "{line}"
        );
        assert_eq!(sent["scm"], "git");
        assert_eq!(sent["is_private"], true);
        assert_eq!(bitbucket_slug(" Él Tool/2 "), "-l-tool-2");

        let made = r#"{"name":"My Tool","slug":"my-tool","project":{"key":"PLAT"},"links":{"clone":[{"name":"http","href":"https://stash.corp/scm/plat/my-tool.git"}]}}"#;
        let server = Server::answering(vec![answer(201, made), answer(201, made)]);
        let api = api(HostingKind::BitbucketDataCenter, &server);
        let repo = create_repository(
            &api,
            &ns(NamespaceKind::Project, "PLAT", "Platform (PLAT)"),
            &new_repo(true),
        )
        .unwrap();
        assert_eq!(repo.https_url, "https://stash.corp/scm/plat/my-tool.git");
        let (line, sent) = body(&server, 0);
        assert!(line.starts_with("POST /projects/PLAT/repos "), "{line}");
        assert!(sent.get("public").is_none(), "private: the default");
        create_repository(
            &api,
            &ns(NamespaceKind::Project, "~me", "Personal (me)"),
            &new_repo(false),
        )
        .unwrap();
        let (line, sent) = body(&server, 0);
        assert!(line.starts_with("POST /projects/~me/repos "), "{line}");
        assert_eq!(sent["public"], true);
    }

    #[test]
    fn azure_creates_in_a_project_listed_per_organization() {
        let server = Server::answering(vec![
            answer(
                200,
                r#"{"count":2,"value":[{"id":"p-2","name":"Web"},{"id":"p-1","name":"Api"}]}"#,
            ),
            answer(
                201,
                r#"{"name":"My Tool","project":{"name":"Api"},"remoteUrl":"https://dev.azure.com/contoso/Api/_git/My%20Tool","sshUrl":"git@ssh.dev.azure.com:v3/contoso/Api/My%20Tool"}"#,
            ),
        ]);
        let mut api = api(HostingKind::AzureDevOps, &server);
        api.collection = "contoso".into();
        let places = creation_namespaces(&api).unwrap();
        let names: Vec<&str> = places.items.iter().map(|ns| ns.name.as_str()).collect();
        assert_eq!(names, ["contoso / Api", "contoso / Web"]);
        assert_eq!(places.items[0].id, "contoso/p-1");
        assert_eq!(places.items[0].kind, NamespaceKind::AzureProject);

        let repo = create_repository(&api, &places.items[0], &new_repo(true)).unwrap();
        assert_eq!(repo.full_name, "contoso/Api/My Tool");
        let (line, sent) = body(&server, 1);
        assert!(
            line.starts_with("POST /contoso/p-1/_apis/git/repositories?api-version=7.1 "),
            "{line}"
        );
        assert_eq!(text(&sent, &["project", "id"]), "p-1");
        assert_eq!(sent["name"], "My Tool");
    }

    #[test]
    fn gitlab_offers_only_the_groups_where_projects_can_be_made() {
        let server = Server::answering(vec![
            answer(
                200,
                r#"[{"id":7,"full_path":"platform","full_name":"Platform"},{"id":9,"full_path":"readonly","full_name":"Read Only"}]"#,
            ),
            answer(200, r#"[{"id":7,"full_path":"platform"}]"#),
        ]);
        let places = creation_namespaces(&api(HostingKind::GitLab, &server)).unwrap();
        let names: Vec<&str> = places.items.iter().map(|ns| ns.name.as_str()).collect();
        assert_eq!(names, ["Your projects", "Platform"]);
        let requests = server.requests_with_bodies();
        assert!(requests[1].0[0].contains("min_access_level=30"));
    }

    #[test]
    fn a_name_taken_or_a_refusal_says_what_to_do() {
        let cases = [
            (
                HostingKind::GitHub,
                422,
                r#"{"message":"Repository creation failed.","errors":[{"resource":"Repository","code":"custom","field":"name","message":"name already exists on this account"}]}"#,
            ),
            (
                HostingKind::GitLab,
                400,
                r#"{"message":{"name":["has already been taken"],"path":["has already been taken"]}}"#,
            ),
            (
                HostingKind::Bitbucket,
                400,
                r#"{"type":"error","error":{"message":"Repository with this Slug and Owner already exists."}}"#,
            ),
            (
                HostingKind::BitbucketDataCenter,
                409,
                r#"{"errors":[{"message":"This repository URL is already taken by 'My Tool'"}]}"#,
            ),
        ];
        for (kind, status, said) in cases {
            let server = Server::answering(vec![answer(status, said)]);
            let error = create_repository(
                &api(kind, &server),
                &ns(NamespaceKind::Workspace, "team", "team"),
                &new_repo(true),
            )
            .unwrap_err();
            assert!(
                error
                    .message
                    .contains("there is already a repository named 'My Tool' in team"),
                "{kind:?}: {}",
                error.message
            );
        }

        let server = Server::answering(vec![answer(
            403,
            r#"{"message":"You need admin access to the organization"}"#,
        )]);
        let error = create_repository(
            &api(HostingKind::GitHub, &server),
            &ns(NamespaceKind::Organization, "acme", "acme"),
            &new_repo(true),
        )
        .unwrap_err();
        assert!(
            error.message.starts_with(
                "GitHub.com: this account may not create repositories in acme (HTTP 403)"
            ),
            "{}",
            error.message
        );
        assert!(error.message.contains("You need admin access"));

        let server = Server::answering(vec![answer(401, r#"{"message":"Bad credentials"}"#)]);
        let error = create_repository(
            &api(HostingKind::GitHub, &server),
            &ns(NamespaceKind::Mine, "", "Your account"),
            &new_repo(true),
        )
        .unwrap_err();
        assert!(error.is_unauthorized());

        let server = Server::answering(Vec::new());
        let error = create_repository(
            &api(HostingKind::GitHub, &server),
            &ns(NamespaceKind::Mine, "", "Your account"),
            &NewRemoteRepository {
                name: "  ".into(),
                description: String::new(),
                private: true,
            },
        )
        .unwrap_err();
        assert_eq!(error.message, "Enter the repository's name");
        assert!(server.requests_with_bodies().is_empty());
    }
}
