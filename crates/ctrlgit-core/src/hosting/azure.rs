//! Azure DevOps (`dev.azure.com/<organization>`) and Azure DevOps Server
//! (`<server>[/tfs]/<collection>`): REST API with an `api-version` on every request.
//!
//! The cloud reads the user's profile and organizations at `app.vssps.visualstudio.com`. A
//! server answers the API versions of its release (TFS 2015 2.0, TFS 2017 3.0, TFS 2018 4.x,
//! 2019 5.0, 2020 6.0, 2022 7.x): [`detect_api_version`] finds the newest one it takes.

use super::{HostingApi, HostingError, HostingKind, HostingUser};

/// The versions tried, newest first, when a server refuses one without naming its own.
const SERVER_API_VERSIONS: [&str; 8] = ["7.1", "7.0", "6.0", "5.1", "5.0", "4.1", "3.0", "2.0"];

fn text(value: &serde_json::Value, key: &str) -> String {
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
