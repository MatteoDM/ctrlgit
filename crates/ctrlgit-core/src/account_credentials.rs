//! The tokens of the hosting accounts of Settings → Cloud & Forge Integrations, given to git: a
//! clone, fetch or push over HTTPS to the server of an account with a token uses that token, as
//! GitKraken does, instead of asking a user name and a password (which GitLab.com, Bitbucket and
//! Azure DevOps refuse from git, and GitHub refuses always).
//!
//! It answers through CtrlGit's credential helper ([`crate::credential_cache`]), the last one of
//! every git CtrlGit starts: the user's own helpers (Git Credential Manager, the keychain's)
//! answer first, and a credential typed in CtrlGit's dialog that worked comes before the account's.
//! A token the server refused (git's `erase`) is not given again in this session until it changes
//! in Settings: the next command asks the user. Given back by git after it worked (`store`), it is
//! not saved again as a typed credential: it already lives in the keychain under its account.
//!
//! Only an account whose token was typed in Settings answers: one signed in with Git Credential
//! Manager is GCM's to answer, as a helper of the user's. The server is matched by its exact name
//! ([`IntegrationsConfig::token_account_for_host`]), and the protocol must be the account's
//! (`https`, or `http` for a server set up so): a token never goes to another server, nor in clear
//! text to a server reached over HTTPS.

use crate::config::{IntegrationsConfig, forge_host_name};
use crate::forge::normalize_forge_endpoint;
use std::sync::{Mutex, PoisonError, RwLock};

/// The accounts of the settings in use; `None` until [`set_accounts`] is called.
static ACCOUNTS: RwLock<Option<IntegrationsConfig>> = RwLock::new(None);

/// The tokens a server refused in this session, with the server: `(host name, token)`.
static REFUSED: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Follows the accounts of the settings. Called when they change, not every frame.
pub fn set_accounts(integrations: &IntegrationsConfig) {
    *ACCOUNTS.write().unwrap_or_else(PoisonError::into_inner) = Some(integrations.clone());
}

/// What git asks or tells about: the parts of a credential exchange.
pub(crate) struct Asked<'a> {
    pub protocol: Option<&'a str>,
    pub host: Option<&'a str>,
    pub username: Option<&'a str>,
    pub password: Option<&'a str>,
}

impl<'a> Asked<'a> {
    /// The lines git writes to a helper (`git help credential`); other lines are ignored.
    fn parse(input: &'a str) -> Self {
        let mut asked = Asked {
            protocol: None,
            host: None,
            username: None,
            password: None,
        };
        for (key, value) in input.lines().filter_map(|line| line.split_once('=')) {
            match key {
                "protocol" => asked.protocol = Some(value),
                "host" => asked.host = Some(value),
                "username" => asked.username = Some(value),
                "password" => asked.password = Some(value),
                _ => {}
            }
        }
        asked
    }
}

/// One exchange of git's credential helper protocol (`action` and the lines git wrote), with
/// the accounts around `typed`, the credentials typed in CtrlGit
/// ([`crate::credential_cache::CredentialCache::handle`]): a `get` they don't answer is answered
/// by the account of the server; the account's token, given back after it worked, is not stored
/// among them; refused, it is not given again.
pub(crate) fn around_typed(
    action: &str,
    input: &str,
    typed: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let asked = Asked::parse(input);
    match action {
        "get" => typed().or_else(|| get(&asked)),
        "store" if is_account_token(&asked) => None,
        "erase" => {
            refuse(&asked);
            typed()
        }
        _ => typed(),
    }
}

/// The account's user name and token for what git asks, if an account answers for its server.
fn credential_for(asked: &Asked) -> Option<(String, String)> {
    let (protocol, host) = (asked.protocol?, asked.host?);
    let accounts = ACCOUNTS.read().unwrap_or_else(PoisonError::into_inner);
    // The first account of that server reached with this protocol and port: a token never goes
    // in clear text to a server reached over HTTPS, nor to another service on the same machine
    // (a Bitbucket Data Center on `git.corp:7990` beside a GitLab on `git.corp`).
    let (kind, account) = accounts
        .as_ref()?
        .token_accounts_for_host(host)
        .into_iter()
        .find(|(kind, account)| {
            let configured = if account.host.trim().is_empty() {
                kind.default_host()
            } else {
                account.host.trim()
            };
            let (scheme, host_port, ..) = normalize_forge_endpoint(configured, kind.default_host());
            protocol.eq_ignore_ascii_case(&scheme)
                && port_of(&host_port, &scheme) == port_of(host, protocol)
        })?;
    let username = crate::hosting::git_username(kind, asked.username)?;
    Some((username, account.token.trim().to_string()))
}

/// The port of `host_port` (`git.corp:7990`, `[::1]:8443`, `me@git.corp`), or the one `scheme`
/// uses by default (443 for `https`, 80 for `http`) when it names none.
fn port_of(host_port: &str, scheme: &str) -> Option<u16> {
    let host_port = host_port
        .rsplit_once('@')
        .map_or(host_port, |(_, rest)| rest);
    let written = match host_port.strip_prefix('[') {
        Some(bracketed) => bracketed.split_once("]:").map(|(_, port)| port),
        None => host_port.rsplit_once(':').map(|(_, port)| port),
    };
    match written {
        Some(port) => port.parse().ok(),
        None if scheme.eq_ignore_ascii_case("https") => Some(443),
        None if scheme.eq_ignore_ascii_case("http") => Some(80),
        None => None,
    }
}

/// The answer to git's `get`: `username=…\npassword=…\n`, or `None` when no account answers or
/// its token was refused.
pub(crate) fn get(asked: &Asked) -> Option<String> {
    let (username, token) = credential_for(asked)?;
    let name = forge_host_name(asked.host?);
    let refused = REFUSED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|(host, refused)| *host == name && *refused == token);
    if refused {
        crate::askpass::wipe(token);
        return None;
    }
    let answer = format!("username={username}\npassword={token}\n");
    crate::askpass::wipe(token);
    Some(answer)
}

/// Whether git tells about the token of the account of its server (`store`, `erase`).
pub(crate) fn is_account_token(asked: &Asked) -> bool {
    let Some(password) = asked.password else {
        return false;
    };
    credential_for(asked).is_some_and(|(_, token)| {
        let same = token == password;
        crate::askpass::wipe(token);
        same
    })
}

/// git's `erase`: a server refused the account's token, which is not given again in this
/// session (until the token changes).
pub(crate) fn refuse(asked: &Asked) {
    if !is_account_token(asked) {
        return;
    }
    let (Some(host), Some(password)) = (asked.host, asked.password) else {
        return;
    };
    let entry = (forge_host_name(host), password.to_string());
    let mut refused = REFUSED.lock().unwrap_or_else(PoisonError::into_inner);
    if !refused.contains(&entry) {
        refused.push(entry);
    }
}

#[cfg(test)]
pub(crate) fn reset_for_tests() {
    *ACCOUNTS.write().unwrap_or_else(PoisonError::into_inner) = None;
    REFUSED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AccountAuth, ForgeAccountConfig};
    use crate::hosting::HostingKind;

    /// The tests share the accounts of the process: they take turns.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn asked<'a>(protocol: &'a str, host: &'a str, username: Option<&'a str>) -> Asked<'a> {
        Asked {
            protocol: Some(protocol),
            host: Some(host),
            username,
            password: None,
        }
    }

    fn integrations() -> IntegrationsConfig {
        let mut config = IntegrationsConfig::default();
        config.github.token = "ghp_github".into();
        config.gitlab.token = "glpat-gitlab".into();
        config.bitbucket.token = "ATATT-bitbucket".into();
        config.bitbucket.username = "me@example.invalid".into();
        config.azure_devops.token = "azure-pat".into();
        config.azure_devops.username = "contoso".into();
        for (host, kind, token) in [
            (
                "https://github.corp.example",
                HostingKind::GitHubEnterprise,
                "ghe-token",
            ),
            (
                "https://gitlab.corp.example/gitlab",
                HostingKind::GitLabSelfManaged,
                "glpat-corp",
            ),
            (
                "https://stash.corp.example",
                HostingKind::BitbucketDataCenter,
                "bbdc-token",
            ),
            (
                "http://tfs.corp.example:8080/tfs",
                HostingKind::AzureDevOpsServer,
                "tfs-pat",
            ),
        ] {
            config.custom_hosts.push(ForgeAccountConfig {
                host: host.into(),
                kind: Some(kind),
                token: token.into(),
                ..ForgeAccountConfig::default()
            });
        }
        config
    }

    #[test]
    fn each_service_gets_its_token_with_a_user_name_it_takes() {
        let _turn = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        reset_for_tests();
        set_accounts(&integrations());
        let get = |protocol, host, username| get(&asked(protocol, host, username));

        assert_eq!(
            get("https", "github.com", None).as_deref(),
            Some("username=x-access-token\npassword=ghp_github\n")
        );
        assert_eq!(
            get("https", "gitlab.com", None).as_deref(),
            Some("username=oauth2\npassword=glpat-gitlab\n")
        );
        // Bitbucket's git never takes the email the REST API goes with.
        assert_eq!(
            get("https", "bitbucket.org", None).as_deref(),
            Some("username=x-bitbucket-api-token-auth\npassword=ATATT-bitbucket\n")
        );
        assert_eq!(
            get("https", "bitbucket.org", Some("ada")).as_deref(),
            Some("username=ada\npassword=ATATT-bitbucket\n")
        );
        assert_eq!(
            get("https", "dev.azure.com", Some("contoso")).as_deref(),
            Some("username=contoso\npassword=azure-pat\n")
        );
        assert_eq!(
            get("https", "contoso.visualstudio.com", None).as_deref(),
            Some("username=pat\npassword=azure-pat\n")
        );
        assert_eq!(
            get("https", "github.corp.example", None).as_deref(),
            Some("username=x-access-token\npassword=ghe-token\n")
        );
        assert_eq!(
            get("https", "gitlab.corp.example", None).as_deref(),
            Some("username=oauth2\npassword=glpat-corp\n")
        );
        // A personal token of Bitbucket Data Center goes only with its owner's name.
        assert_eq!(get("https", "stash.corp.example", None), None);
        assert_eq!(
            get("https", "stash.corp.example", Some("ada")).as_deref(),
            Some("username=ada\npassword=bbdc-token\n")
        );
        // A server set up over http is answered over http, with its port.
        assert_eq!(
            get("http", "tfs.corp.example:8080", None).as_deref(),
            Some("username=pat\npassword=tfs-pat\n")
        );
        reset_for_tests();
    }

    #[test]
    fn a_token_goes_only_to_its_own_server_and_protocol() {
        let _turn = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        reset_for_tests();
        // Nothing set yet: nobody answers.
        assert_eq!(get(&asked("https", "github.com", None)), None);
        set_accounts(&integrations());
        for (protocol, host) in [
            ("https", "github.com.attacker.example"),
            ("https", "attacker-github.com"),
            ("https", "gitlab.attacker.io"),
            ("https", "example.com"),
            // Never in clear text to a server reached over HTTPS.
            ("http", "github.com"),
            ("http", "gitlab.corp.example"),
        ] {
            assert_eq!(
                get(&asked(protocol, host, None)),
                None,
                "{protocol}://{host}"
            );
        }
        assert_eq!(
            get(&Asked {
                protocol: None,
                host: None,
                username: None,
                password: None,
            }),
            None
        );

        // Disabled, signed in with Git Credential Manager, or without a token: not answered.
        let mut config = integrations();
        config.github.enabled = false;
        config.gitlab.auth = AccountAuth::CredentialManager;
        config.bitbucket.token = "  ".into();
        set_accounts(&config);
        for host in ["github.com", "gitlab.com", "bitbucket.org"] {
            assert_eq!(get(&asked("https", host, None)), None, "{host}");
        }
        reset_for_tests();
    }

    #[test]
    fn two_services_on_one_machine_each_get_their_own_token() {
        let _turn = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        reset_for_tests();
        let mut config = IntegrationsConfig::default();
        for (host, kind, token) in [
            (
                "https://git.corp.example",
                HostingKind::GitLabSelfManaged,
                "glpat-corp",
            ),
            (
                "https://git.corp.example:7990",
                HostingKind::BitbucketDataCenter,
                "bbdc-token",
            ),
        ] {
            config.custom_hosts.push(ForgeAccountConfig {
                host: host.into(),
                kind: Some(kind),
                token: token.into(),
                ..ForgeAccountConfig::default()
            });
        }
        set_accounts(&config);
        let get = |host, username| get(&asked("https", host, username));
        assert_eq!(
            get("git.corp.example", None).as_deref(),
            Some("username=oauth2\npassword=glpat-corp\n")
        );
        assert_eq!(
            get("git.corp.example:7990", Some("ada")).as_deref(),
            Some("username=ada\npassword=bbdc-token\n")
        );
        // The default port written out is the same server; another port is none of them.
        assert_eq!(
            get("git.corp.example:443", None).as_deref(),
            Some("username=oauth2\npassword=glpat-corp\n")
        );
        assert_eq!(get("git.corp.example:8443", Some("ada")), None);
        reset_for_tests();
    }

    #[test]
    fn a_typed_credential_comes_first_and_the_token_is_not_stored_as_typed() {
        let _turn = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        reset_for_tests();
        set_accounts(&integrations());
        let ask = "protocol=https\nhost=gitlab.com\n";
        let typed_was_asked = std::cell::Cell::new(0);
        let typed = |answer: Option<&str>| {
            typed_was_asked.set(typed_was_asked.get() + 1);
            answer.map(str::to_string)
        };

        // What the user typed and the server accepted answers before the account.
        assert_eq!(
            around_typed("get", ask, || typed(Some("username=me\npassword=typed\n"))).as_deref(),
            Some("username=me\npassword=typed\n")
        );
        // Nothing typed: the account answers.
        assert_eq!(
            around_typed("get", ask, || typed(None)).as_deref(),
            Some("username=oauth2\npassword=glpat-gitlab\n")
        );
        assert_eq!(typed_was_asked.get(), 2);

        // git gives the token back after it worked: not saved again as a typed credential.
        let worked = "protocol=https\nhost=gitlab.com\nusername=oauth2\npassword=glpat-gitlab\n";
        around_typed("store", worked, || typed(None));
        assert_eq!(typed_was_asked.get(), 2);
        // A typed one is.
        around_typed(
            "store",
            "protocol=https\nhost=gitlab.com\nusername=me\npassword=typed\n",
            || typed(None),
        );
        assert_eq!(typed_was_asked.get(), 3);

        // Refused: the typed credentials forget it too, and the account no longer answers.
        around_typed("erase", worked, || typed(None));
        assert_eq!(typed_was_asked.get(), 4);
        assert_eq!(around_typed("get", ask, || typed(None)), None);
        reset_for_tests();
    }

    #[test]
    fn a_refused_token_is_not_given_again_until_it_changes() {
        let _turn = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        reset_for_tests();
        let mut config = integrations();
        set_accounts(&config);
        let told = |password| Asked {
            protocol: Some("https"),
            host: Some("gitlab.com"),
            username: Some("oauth2"),
            password: Some(password),
        };
        assert!(is_account_token(&told("glpat-gitlab")));
        assert!(!is_account_token(&told("typed-password")));

        // Another password refused: the account's token still answers.
        refuse(&told("typed-password"));
        assert!(get(&asked("https", "gitlab.com", None)).is_some());

        refuse(&told("glpat-gitlab"));
        assert_eq!(get(&asked("https", "gitlab.com", None)), None);
        // The other accounts still answer.
        assert!(get(&asked("https", "github.com", None)).is_some());

        // A new token typed in Settings answers again.
        config.gitlab.token = "glpat-new".into();
        set_accounts(&config);
        assert_eq!(
            get(&asked("https", "gitlab.com", None)).as_deref(),
            Some("username=oauth2\npassword=glpat-new\n")
        );
        reset_for_tests();
    }
}
