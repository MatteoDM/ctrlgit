//! An SSH public key added to the account of a service, as *Add key to <service>* does it:
//! through the REST API where the service has one and the token may, else the page of the
//! account's SSH keys, for the user to paste the key there.
//!
//! | Service | Request | Page |
//! |---------|---------|------|
//! | GitHub, GitHub Enterprise | `POST /user/keys` (scope `write:public_key`) | `/settings/ssh/new` |
//! | GitLab | `POST /user/keys` (scope `api`) | `/-/user_settings/ssh_keys` |
//! | Bitbucket Cloud | `POST /2.0/users/{uuid}/ssh-keys` | `bitbucket.org/account/settings/ssh-keys/` |
//! | Bitbucket Data Center | `POST /rest/ssh/1.0/keys` | `/plugins/servlet/ssh/account/keys` |
//! | Azure DevOps (Server) | none | `/<organization>/_usersSettings/keys` |
//!
//! A token without the scope (Git Credential Manager's GitHub token has `repo gist workflow`,
//! not `write:public_key`; GitLab's has no `api`) is answered with the page, not an error.

use super::{HostingApi, HostingError, HostingKind, gcm, server_message, whoami};
use crate::config::ForgeAccountConfig;
use crate::forge::url_encode_component;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// [`add_ssh_key`] to `account` on `kind`, with the token of the account's way of signing in
/// (Git Credential Manager may open the browser: the user asked for it). Azure DevOps needs no
/// token for its page. Off the UI thread.
pub fn add_ssh_key_to_account(
    kind: HostingKind,
    account: &ForgeAccountConfig,
    title: &str,
    public_line: &str,
    cancel: &Arc<AtomicBool>,
) -> Result<SshKeyUpload, String> {
    if kind.family() == HostingKind::AzureDevOps {
        let api = HostingApi::for_account(kind, account, "");
        return add_ssh_key(&api, title, public_line).map_err(String::from);
    }
    gcm::shared()
        .call(kind, account, true, cancel, |api| {
            add_ssh_key(api, title, public_line)
        })
        .map_err(String::from)
}

/// What adding a key did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SshKeyUpload {
    /// The service has the key now.
    Added,
    /// The service had it already (on this account, or on another one, which the message
    /// says).
    AlreadyThere(String),
    /// The key could not be added from here: copy it and open `url`, where the user adds it.
    /// `reason` says why, in a sentence.
    OpenPage { url: String, reason: String },
}

/// The page where the account's SSH keys are added by hand.
pub fn ssh_keys_page(api: &HostingApi) -> String {
    let web = api.web_base.trim_end_matches('/');
    match api.kind {
        HostingKind::GitHub | HostingKind::GitHubEnterprise => format!("{web}/settings/ssh/new"),
        HostingKind::GitLab | HostingKind::GitLabSelfManaged => {
            format!("{web}/-/user_settings/ssh_keys")
        }
        HostingKind::Bitbucket => "https://bitbucket.org/account/settings/ssh-keys/".to_string(),
        HostingKind::BitbucketDataCenter => format!("{web}/plugins/servlet/ssh/account/keys"),
        HostingKind::AzureDevOps | HostingKind::AzureDevOpsServer => {
            let collection = api.collection.trim_matches('/');
            if collection.is_empty() {
                format!("{web}/_usersSettings/keys")
            } else {
                format!(
                    "{web}/{}/_usersSettings/keys",
                    url_encode_component(collection)
                )
            }
        }
    }
}

/// What to know about the keys a service takes, when there is something: Azure DevOps has long
/// taken RSA keys only, and may refuse an ed25519 one.
pub fn ssh_key_note(kind: HostingKind) -> Option<&'static str> {
    (kind.family() == HostingKind::AzureDevOps).then_some(
        "Azure DevOps has long accepted RSA keys only. If it refuses this key, add an RSA key you already have (ssh-keygen -t rsa -b 4096 makes one).",
    )
}

/// Adds the public key `public_line` (one `authorized_keys` line) to the account of `api` with
/// `title` (the name the service shows it by). A token the service refuses is an error, for the
/// caller to sign in again; anything else that stops the request from here is
/// [`SshKeyUpload::OpenPage`].
pub fn add_ssh_key(
    api: &HostingApi,
    title: &str,
    public_line: &str,
) -> Result<SshKeyUpload, HostingError> {
    let key = public_line.trim();
    let title = title.trim();
    let page = ssh_keys_page(api);
    let (url, body) = match api.kind {
        HostingKind::GitHub
        | HostingKind::GitHubEnterprise
        | HostingKind::GitLab
        | HostingKind::GitLabSelfManaged => (
            "user/keys".to_string(),
            serde_json::json!({ "title": title, "key": key }),
        ),
        HostingKind::Bitbucket => {
            let user = whoami(api)?;
            if user.id.is_empty() {
                return Ok(SshKeyUpload::OpenPage {
                    url: page,
                    reason: "Bitbucket did not say which account the token belongs to.".to_string(),
                });
            }
            (
                format!("users/{}/ssh-keys", url_encode_component(&user.id)),
                serde_json::json!({ "key": key, "label": title }),
            )
        }
        HostingKind::BitbucketDataCenter => (
            format!("{}/rest/ssh/1.0/keys", api.web_base.trim_end_matches('/')),
            serde_json::json!({ "text": key, "label": title }),
        ),
        HostingKind::AzureDevOps | HostingKind::AzureDevOpsServer => {
            return Ok(SshKeyUpload::OpenPage {
                url: page,
                reason: format!(
                    "{} has no API to add SSH keys: paste the key on its page.",
                    api.kind.label()
                ),
            });
        }
    };
    let (status, answer) = api.post_json(&url, &body)?;
    upload_outcome(api, status, &answer, page)
}

/// What the answer `status`, `answer` to the request adding a key means.
fn upload_outcome(
    api: &HostingApi,
    status: u16,
    answer: &[u8],
    page: String,
) -> Result<SshKeyUpload, HostingError> {
    let service = api.kind.label();
    let said = String::from_utf8_lossy(answer).to_ascii_lowercase();
    match status {
        200..=299 if !super::is_html_response(answer) => Ok(SshKeyUpload::Added),
        400 | 409 | 422 if said.contains("already") || said.contains("taken") => {
            Ok(SshKeyUpload::AlreadyThere(if said.contains("someone") {
                // Bitbucket: on another account, which a key can't be on twice.
                format!(
                    "{service} already has this key on another account: a key can belong to one account only."
                )
            } else {
                format!("{service} already has this key.")
            }))
        }
        401 | 203 => Err(api.http_error(status, "", answer)),
        403 | 404 => Ok(SshKeyUpload::OpenPage {
            url: page,
            reason: format!(
                "{service} did not let this token add keys (HTTP {status}){}: paste the key on its page.",
                match api.kind.family() {
                    HostingKind::GitHub => ", which needs the write:public_key scope",
                    HostingKind::GitLab => ", which needs the api scope",
                    _ => "",
                }
            ),
        }),
        _ => Err(match server_message(answer) {
            Some(detail) => HostingError {
                status: Some(status),
                message: format!("{service}: the key was not added: {detail} (HTTP {status})"),
            },
            None => api.http_error(status, "", answer),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosting::Credential;
    use crate::test_http::{Server, answer, header};

    const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl me@example.com";

    fn api(kind: HostingKind, server: &Server) -> HostingApi {
        HostingApi::new(
            kind,
            kind.default_host(),
            Credential::Bearer("t0ken".into()),
        )
        .at(&server.base, &server.base)
    }

    #[test]
    fn github_and_gitlab_get_the_key_with_its_title() {
        for kind in [HostingKind::GitHub, HostingKind::GitLab] {
            let server = Server::answering(vec![answer(201, r#"{"id": 1}"#)]);
            let added = add_ssh_key(&api(kind, &server), " CtrlGit laptop ", KEY).unwrap();
            assert_eq!(added, SshKeyUpload::Added);
            let requests = server.requests_with_bodies();
            let (lines, body) = &requests[0];
            assert!(lines[0].starts_with("POST /user/keys "), "{}", lines[0]);
            assert_eq!(header(lines, "Authorization"), Some("Bearer t0ken"));
            assert_eq!(header(lines, "Content-Type"), Some("application/json"));
            let body: serde_json::Value = serde_json::from_str(body).unwrap();
            assert_eq!(body["title"], "CtrlGit laptop");
            assert_eq!(body["key"], KEY);
        }
    }

    #[test]
    fn bitbucket_adds_the_key_to_the_account_the_token_belongs_to() {
        let server = Server::answering(vec![
            answer(200, r#"{"username": "me", "uuid": "{1234-abcd}"}"#),
            answer(201, r#"{"uuid": "{key}"}"#),
        ]);
        let added = add_ssh_key(&api(HostingKind::Bitbucket, &server), "laptop", KEY).unwrap();
        assert_eq!(added, SshKeyUpload::Added);
        let requests = server.requests_with_bodies();
        assert!(requests[0].0[0].starts_with("GET /user "));
        assert!(
            requests[1].0[0].starts_with("POST /users/%7B1234-abcd%7D/ssh-keys "),
            "{}",
            requests[1].0[0]
        );
        let body: serde_json::Value = serde_json::from_str(&requests[1].1).unwrap();
        assert_eq!(body["key"], KEY);
        assert_eq!(body["label"], "laptop");
    }

    #[test]
    fn bitbucket_data_center_gets_the_key_on_its_ssh_api() {
        let server = Server::answering(vec![answer(201, r#"{"id": 7}"#)]);
        let api = HostingApi::new(
            HostingKind::BitbucketDataCenter,
            "https://stash.corp",
            Credential::Bearer("t0ken".into()),
        )
        .at(&server.base, &format!("{}/rest/api/1.0", server.base));
        assert_eq!(
            add_ssh_key(&api, "laptop", KEY).unwrap(),
            SshKeyUpload::Added
        );
        let requests = server.requests_with_bodies();
        assert!(requests[0].0[0].starts_with("POST /rest/ssh/1.0/keys "));
        let body: serde_json::Value = serde_json::from_str(&requests[0].1).unwrap();
        assert_eq!(body["text"], KEY);
    }

    #[test]
    fn a_key_already_there_is_said_plainly() {
        let answers = [
            (
                HostingKind::GitHub,
                422,
                r#"{"message":"Validation Failed","errors":[{"message":"key is already in use"}]}"#,
            ),
            (
                HostingKind::GitLab,
                400,
                r#"{"message":{"key":["has already been taken"],"fingerprint_sha256":["has already been taken"]}}"#,
            ),
            (
                HostingKind::BitbucketDataCenter,
                409,
                r#"{"errors":[{"message":"This SSH key is already added to your account."}]}"#,
            ),
        ];
        for (kind, status, body) in answers {
            let server = Server::answering(vec![answer(status, body)]);
            let outcome = add_ssh_key(&api(kind, &server), "laptop", KEY).unwrap();
            assert!(
                matches!(&outcome, SshKeyUpload::AlreadyThere(said) if said.contains("already has this key")),
                "{kind:?}: {outcome:?}"
            );
        }
        let server = Server::answering(vec![
            answer(200, r#"{"uuid": "{u}"}"#),
            answer(
                400,
                r#"{"type":"error","error":{"message":"Someone has already added that SSH key to a user account."}}"#,
            ),
        ]);
        let outcome = add_ssh_key(&api(HostingKind::Bitbucket, &server), "laptop", KEY).unwrap();
        assert!(
            matches!(&outcome, SshKeyUpload::AlreadyThere(said) if said.contains("another account")),
            "{outcome:?}"
        );
    }

    #[test]
    fn a_token_without_the_scope_opens_the_page_and_a_refused_one_is_an_error() {
        let server = Server::answering(vec![answer(
            403,
            r#"{"message":"Resource not accessible by integration"}"#,
        )]);
        let outcome = add_ssh_key(&api(HostingKind::GitHub, &server), "laptop", KEY).unwrap();
        assert_eq!(
            outcome,
            SshKeyUpload::OpenPage {
                url: format!("{}/settings/ssh/new", server.base),
                reason: "GitHub.com did not let this token add keys (HTTP 403), which needs the write:public_key scope: paste the key on its page.".to_string(),
            }
        );

        let server = Server::answering(vec![answer(401, r#"{"message":"Bad credentials"}"#)]);
        let error = add_ssh_key(&api(HostingKind::GitLab, &server), "laptop", KEY).unwrap_err();
        assert!(error.is_unauthorized(), "{error:?}");

        let server = Server::answering(vec![answer(500, r#"{"message":"boom"}"#)]);
        let error = add_ssh_key(&api(HostingKind::GitHub, &server), "laptop", KEY).unwrap_err();
        assert_eq!(
            error.message,
            "GitHub.com: the key was not added: boom (HTTP 500)"
        );
    }

    #[test]
    fn azure_devops_has_its_page_and_no_request() {
        let api = HostingApi::new(
            HostingKind::AzureDevOps,
            "dev.azure.com/contoso",
            Credential::Bearer("t".into()),
        );
        assert_eq!(
            add_ssh_key(&api, "laptop", KEY).unwrap(),
            SshKeyUpload::OpenPage {
                url: "https://dev.azure.com/contoso/_usersSettings/keys".to_string(),
                reason: "Azure DevOps has no API to add SSH keys: paste the key on its page."
                    .to_string(),
            }
        );
        let mut server = HostingApi::new(
            HostingKind::AzureDevOpsServer,
            "https://tfs.corp/tfs",
            Credential::Anonymous,
        );
        server.collection = "DefaultCollection".to_string();
        assert_eq!(
            ssh_keys_page(&server),
            "https://tfs.corp/tfs/DefaultCollection/_usersSettings/keys"
        );
        assert!(ssh_key_note(HostingKind::AzureDevOpsServer).is_some());
        assert!(ssh_key_note(HostingKind::GitHub).is_none());
    }

    #[test]
    fn every_service_has_a_page_for_its_keys() {
        let page = |kind: HostingKind, server: &str| {
            ssh_keys_page(&HostingApi::new(kind, server, Credential::Anonymous))
        };
        assert_eq!(
            page(HostingKind::GitHub, ""),
            "https://github.com/settings/ssh/new"
        );
        assert_eq!(
            page(HostingKind::GitHubEnterprise, "github.corp"),
            "https://github.corp/settings/ssh/new"
        );
        assert_eq!(
            page(HostingKind::GitLabSelfManaged, "https://git.corp/gitlab"),
            "https://git.corp/gitlab/-/user_settings/ssh_keys"
        );
        assert_eq!(
            page(HostingKind::Bitbucket, ""),
            "https://bitbucket.org/account/settings/ssh-keys/"
        );
        assert_eq!(
            page(
                HostingKind::BitbucketDataCenter,
                "https://stash.corp/bitbucket"
            ),
            "https://stash.corp/bitbucket/plugins/servlet/ssh/account/keys"
        );
    }
}
