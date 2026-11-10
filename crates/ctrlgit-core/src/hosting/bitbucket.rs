//! Bitbucket Cloud (REST API 2.0 at `api.bitbucket.org/2.0`) and Bitbucket Data Center
//! (REST API 1.0 at `<server>/rest/api/1.0`).

use super::{HostingApi, HostingError, HostingKind, HostingUser};

fn text(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

pub(super) fn whoami(api: &HostingApi) -> Result<HostingUser, HostingError> {
    if api.kind == HostingKind::Bitbucket {
        let user = api.get_json("user")?;
        let login = [text(&user, "username"), text(&user, "nickname")]
            .into_iter()
            .find(|name| !name.is_empty())
            .unwrap_or_default();
        return Ok(HostingUser {
            login,
            display_name: text(&user, "display_name"),
            id: text(&user, "uuid"),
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
