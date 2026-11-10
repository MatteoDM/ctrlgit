//! GitLab.com and GitLab Self-Managed: REST API v4 (`<server>/api/v4`).

use super::{HostingApi, HostingError, HostingUser};

fn text(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

pub(super) fn whoami(api: &HostingApi) -> Result<HostingUser, HostingError> {
    let user = api.get_json("user")?;
    Ok(HostingUser {
        login: text(&user, "username"),
        display_name: text(&user, "name"),
        id: user.get("id").map(|v| v.to_string()).unwrap_or_default(),
    })
}
