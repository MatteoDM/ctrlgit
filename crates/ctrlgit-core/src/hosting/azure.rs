//! Azure DevOps (`dev.azure.com/<organization>`) and Azure DevOps Server
//! (`<server>[/tfs]/<collection>`): REST API with an `api-version` on every request.
//!
//! The cloud reads the user's profile and organizations at `app.vssps.visualstudio.com`. A
//! server answers the API versions of its release (TFS 2015 2.0, TFS 2017 3.0, TFS 2018 4.x,
//! 2019 5.0, 2020 6.0, 2022 7.x): [`detect_api_version`] finds the newest one it takes.
//!
//! The namespaces are the cloud's organizations (the one the account names, or all of them from
//! the user's profile) and a server's collections; the repositories of one are read in a
//! single request for all its projects (`_apis/git/repositories`), grouped by project, as
//! GitKraken lists them.

use super::{
    HostingApi, HostingError, HostingKind, HostingUser, Listing, Namespace, NamespaceKind,
    RemoteRepository, listed, text_at,
};

/// The versions tried, newest first, when a server refuses one without naming its own.
const SERVER_API_VERSIONS: [&str; 8] = ["7.1", "7.0", "6.0", "5.1", "5.0", "4.1", "3.0", "2.0"];

pub(super) fn text(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

/// `{api_base}/{collection or organization}`.
pub(super) fn collection_base(api: &HostingApi) -> String {
    if api.collection.is_empty() {
        api.api_base.clone()
    } else {
        format!(
            "{}/{}",
            api.api_base,
            crate::forge::url_encode_component(&api.collection)
        )
    }
}

pub(super) fn whoami(api: &HostingApi) -> Result<HostingUser, HostingError> {
    if api.kind == HostingKind::AzureDevOps {
        let profile = api.get_json(&format!(
            "{}/_apis/profile/profiles/me?api-version={}",
            api.profile_base, api.api_version
        ));
        match profile {
            Ok(profile) => {
                return Ok(HostingUser {
                    login: text(&profile, "emailAddress"),
                    display_name: text(&profile, "displayName"),
                    id: text(&profile, "id"),
                });
            }
            // A token made for one organization cannot read the profile: that organization
            // still says who it is.
            Err(error) if api.collection.is_empty() => {
                return Err(HostingError {
                    message: format!(
                        "{} A token made for one organization needs the organization: enter it as dev.azure.com/<organization>.",
                        error.message
                    ),
                    ..error
                });
            }
            Err(_) => {}
        }
    }
    connection_user(api)
}

/// Who the collection (or organization) says the token belongs to, from `connectionData`. A
/// public organization answers a token it doesn't accept as an anonymous visitor, not 401.
fn connection_user(api: &HostingApi) -> Result<HostingUser, HostingError> {
    let data = api.get_json(&format!("{}/_apis/connectionData", collection_base(api)))?;
    let user = data
        .get("authenticatedUser")
        .or_else(|| data.get("authorizedUser"))
        .cloned()
        .unwrap_or_default();
    if text(&user, "descriptor").starts_with("System:PublicAccess") {
        return Err(HostingError {
            status: Some(401),
            message: format!(
                "{}: the token was not accepted (the server answered as to an anonymous visitor). Check that it is valid, not expired, made for this organization or collection, and has the 'Code: Read' scope.",
                api.kind.label()
            ),
        });
    }
    let login = user
        .get("properties")
        .and_then(|p| p.get("Account"))
        .and_then(|a| a.get("$value"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let display_name = ["providerDisplayName", "customDisplayName"]
        .iter()
        .map(|key| text(&user, key))
        .find(|name| !name.is_empty())
        .unwrap_or_default();
    Ok(HostingUser {
        login,
        display_name,
        id: text(&user, "id"),
    })
}

/// The newest REST API version the collection of `api` answers ("6.0"). A server asked for a
/// version newer than its own says which is its latest ("…out of range for this server. The
/// latest REST API version this server supports is 6.0."); one that does not say is asked the
/// older versions in turn.
pub fn detect_api_version(api: &HostingApi) -> Result<String, HostingError> {
    let latest =
        regex::Regex::new(r"(?i)latest REST API version this server supports is ([0-9]+\.[0-9]+)")
            .expect("valid regex");
    let mut last_error = None;
    let mut tried = Vec::new();
    let mut next = Some(SERVER_API_VERSIONS[0].to_string());
    while let Some(version) = next.take() {
        tried.push(version.clone());
        let url = format!(
            "{}/_apis/projects?api-version={version}&$top=1",
            collection_base(api)
        );
        match api.get_json(&url) {
            Ok(_) => return Ok(version),
            Err(error) if error.status == Some(400) => {
                let named = latest
                    .captures(&error.message)
                    .map(|c| c[1].to_string())
                    .filter(|named| !tried.contains(named));
                next = named.or_else(|| {
                    SERVER_API_VERSIONS
                        .iter()
                        .map(|v| v.to_string())
                        .find(|v| !tried.contains(v))
                });
                last_error = Some(error);
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error.unwrap_or_else(|| HostingError {
        status: None,
        message: format!("{}: no REST API version was accepted", api.kind.label()),
    }))
}

/// The project collections of an Azure DevOps Server, by name. Listing them needs a permission
/// on the server that many users lack: then the user types the collection.
pub fn list_collections(api: &HostingApi) -> Result<Vec<String>, HostingError> {
    let answer = api.get_json(&format!(
        "{}/_apis/projectCollections?api-version=1.0",
        api.api_base
    ))?;
    let mut names: Vec<String> = answer
        .get("value")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .map(|c| text(c, "name"))
        .filter(|name| !name.is_empty())
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    Ok(names)
}

pub(super) fn namespaces(api: &HostingApi) -> Result<Listing<Namespace>, HostingError> {
    let (kind, mut names) = if api.kind == HostingKind::AzureDevOps {
        let names = if api.collection.is_empty() {
            organizations(api)?
        } else {
            vec![api.collection.clone()]
        };
        (NamespaceKind::AzureOrganization, names)
    } else {
        // The collection of the account first; the others when the user may list them.
        let mut names: Vec<String> = Some(api.collection.clone())
            .filter(|c| !c.is_empty())
            .into_iter()
            .collect();
        if let Ok(all) = list_collections(api) {
            for name in all {
                if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                    names.push(name);
                }
            }
        }
        (NamespaceKind::Collection, names)
    };
    if kind == NamespaceKind::AzureOrganization {
        names.sort_by_key(|n| n.to_lowercase());
    }
    Ok(Listing {
        items: names
            .into_iter()
            .map(|name| Namespace {
                kind,
                id: name.clone(),
                name,
                depth: 0,
            })
            .collect(),
        truncated: false,
    })
}

/// The organizations of the signed-in user, from its profile: a token made for one
/// organization cannot read them, and the user is told to name it.
fn organizations(api: &HostingApi) -> Result<Vec<String>, HostingError> {
    let profile = api
        .get_json(&format!(
            "{}/_apis/profile/profiles/me?api-version={}",
            api.profile_base, api.api_version
        ))
        .map_err(|error| HostingError {
            message: format!(
                "{} To list your organizations the token needs 'All accessible organizations'; or enter your organization in Settings.",
                error.message
            ),
            ..error
        })?;
    let member = text_at(&profile, &["id"]);
    let accounts = api.get_json(&format!(
        "{}/_apis/accounts?memberId={}&api-version={}",
        api.profile_base,
        crate::forge::url_encode_component(&member),
        api.api_version
    ))?;
    Ok(listed(&accounts)
        .iter()
        .map(|account| text_at(account, &["accountName"]))
        .filter(|name| !name.is_empty())
        .collect())
}

pub(super) fn repositories(
    api: &HostingApi,
    namespace: &Namespace,
) -> Result<Listing<RemoteRepository>, HostingError> {
    let mut api = api.clone();
    api.collection = namespace.id.clone();
    let url = |api: &HostingApi| {
        format!(
            "{}/_apis/git/repositories?api-version={}",
            collection_base(api),
            api.api_version
        )
    };
    let answer = match api.get_json(&url(&api)) {
        // A server older than the version the account knows (none yet, or another collection's
        // server): asked again in the version it takes.
        Err(error) if api.kind == HostingKind::AzureDevOpsServer && error.status == Some(400) => {
            api.api_version = detect_api_version(&api)?;
            api.get_json(&url(&api))?
        }
        other => other?,
    };
    Ok(Listing {
        items: listed(&answer)
            .iter()
            .map(|repo| repository(repo, &namespace.id))
            .collect(),
        truncated: false,
    })
}

pub(super) fn repository(repo: &serde_json::Value, organization: &str) -> RemoteRepository {
    let name = text_at(repo, &["name"]);
    let project = text_at(repo, &["project", "name"]);
    RemoteRepository {
        full_name: format!("{organization}/{project}/{name}"),
        group: project,
        description: String::new(),
        https_url: text_at(repo, &["remoteUrl"]),
        ssh_url: text_at(repo, &["sshUrl"]),
        web_url: text_at(repo, &["webUrl"]),
        // A server's projects say nothing: private, the safer reading.
        private: text_at(repo, &["project", "visibility"]) != "public",
        default_branch: text_at(repo, &["defaultBranch"])
            .trim_start_matches("refs/heads/")
            .to_string(),
        updated_at: text_at(repo, &["project", "lastUpdateTime"]),
        archived: repo
            .get("isDisabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        name,
    }
}
