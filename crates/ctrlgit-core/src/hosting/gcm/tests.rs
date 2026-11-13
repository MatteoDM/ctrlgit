//! Git Credential Manager played by a shell script given to git as its credential helper, and
//! the services by a server on 127.0.0.1 ([`crate::test_http`]): no GCM, no browser, no request
//! leaving the machine.

use super::*;
use crate::hosting::Credential;
use crate::test_http::{Server, answer, header};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder with the stand-in for GCM: `helper.sh` writes each action git runs it with to
/// `calls`, what git gave it to `inputs`, whether GCM could open a window to `windows`, and
/// answers `get` with `octo` and a token of the service's shape (GitHub's `gho_`, a long one on
/// Bitbucket, Microsoft Entra's `eyJ` on Azure) numbered by the erases before it. A file
/// `nothing` makes it give nothing, a file `password` a saved password, a file `slow` makes it
/// wait as a sign-in in the browser would.
struct FakeGcm(PathBuf);

impl FakeGcm {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_gcm_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("create the helper's folder");
        let dir_text = dir.to_string_lossy().replace('\\', "/");
        let script = [
            "#!/bin/sh".to_string(),
            format!("dir='{dir_text}'"),
            r#"echo "$1" >> "$dir/calls""#.to_string(),
            r#"echo "${GCM_INTERACTIVE-unset}" >> "$dir/windows""#.to_string(),
            r#"input=$(cat)"#.to_string(),
            r#"printf '%s\n--\n' "$input" >> "$dir/inputs""#.to_string(),
            r#"if [ "$1" != get ]; then exit 0; fi"#.to_string(),
            r#"i=0; while [ -f "$dir/slow" ] && [ ! -f "$dir/stop" ] && [ $i -lt 60 ]; do sleep 1; i=$((i+1)); done"#.to_string(),
            r#"if [ -f "$dir/nothing" ]; then exit 0; fi"#.to_string(),
            r#"if [ -f "$dir/password" ]; then printf 'username=me@example.invalid\npassword=hunter2hunter2\n'; exit 0; fi"#.to_string(),
            r#"case "$input" in *host=github.com*) p=gho_ ;; *host=bitbucket.org*) p=bb0123456789012345678901234567890123456789- ;; *) p=eyJ. ;; esac"#.to_string(),
            r#"n=$(grep -c erase "$dir/calls")"#.to_string(),
            r#"printf 'username=octo\npassword=%stoken-%s\n' "$p" "$n""#.to_string(),
        ]
        .join("\n");
        std::fs::write(dir.join("helper.sh"), script + "\n").expect("write the helper");
        Self(dir)
    }

    fn helper(&self, server: Option<&Server>) -> Helper {
        let script = self
            .0
            .join("helper.sh")
            .to_string_lossy()
            .replace('\\', "/");
        Helper {
            helper: format!("!sh '{script}'"),
            // `git --version`: what answers when GCM is there.
            version_args: vec!["--version".to_string()],
            api_base: server.map(|server| server.base.clone()),
        }
    }

    fn manager(&self, server: Option<&Server>) -> CredentialManager {
        CredentialManager::new(self.helper(server))
    }

    fn mark(&self, name: &str) {
        std::fs::write(self.0.join(name), "").expect("mark");
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap_or_default()
    }

    fn calls(&self) -> Vec<String> {
        self.read("calls").lines().map(str::to_string).collect()
    }
}

impl Drop for FakeGcm {
    fn drop(&mut self) {
        self.mark("stop");
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn github_user(login: &str) -> String {
    answer(200, &format!(r#"{{"login":"{login}","name":null,"id":1}}"#))
}

fn signed_in() -> ForgeAccountConfig {
    ForgeAccountConfig {
        auth: AccountAuth::CredentialManager,
        ..crate::config::default_github_account()
    }
}

fn no_cancel() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

#[test]
fn the_token_comes_from_gcm_and_is_approved_once_after_the_service_accepts_it() {
    let gcm = FakeGcm::new();
    let server = Server::answering(vec![github_user("octocat"), github_user("octocat")]);
    let manager = gcm.manager(Some(&server));
    let account = crate::config::default_github_account();

    let user = manager
        .sign_in(HostingKind::GitHub, &account, &no_cancel())
        .unwrap();
    assert_eq!(
        user.connected_sentence(HostingKind::GitHub),
        "Connected to GitHub.com as @octocat"
    );
    assert!(manager.has_token(HostingKind::GitHub, &account));
    // A later request uses the token of the session: GCM is neither asked nor told again.
    let again = manager
        .call(
            HostingKind::GitHub,
            &signed_in(),
            false,
            &no_cancel(),
            whoami,
        )
        .unwrap();
    assert_eq!(again.login, "octocat");

    assert_eq!(gcm.calls(), ["get", "store"]);
    let inputs = gcm.read("inputs");
    assert!(
        inputs.starts_with("protocol=https\nhost=github.com\n--\n"),
        "{inputs}"
    );
    assert!(
        inputs.contains("protocol=https\nhost=github.com\nusername=octo\npassword=gho_token-0\n"),
        "{inputs}"
    );
    // The sign-in may open GCM's window; nothing else was let to.
    assert_eq!(gcm.read("windows"), "unset\nnever\n");
    for request in server.requests() {
        assert_eq!(
            header(&request, "authorization"),
            Some("Bearer gho_token-0")
        );
    }
    // The token stays in memory: the account still has none.
    assert!(account.token.is_empty());
}

/// Two listings started together (the namespaces and the Init tab's, say) open one sign-in, not
/// two: the second waits and takes the token the first got.
#[test]
fn requests_started_together_ask_gcm_once() {
    let gcm = FakeGcm::new();
    gcm.mark("slow");
    let server = Server::answering(vec![github_user("octocat"), github_user("octocat")]);
    let manager = Arc::new(gcm.manager(Some(&server)));
    let threads: Vec<_> = (0..2)
        .map(|_| {
            let manager = Arc::clone(&manager);
            std::thread::spawn(move || {
                manager
                    .call(
                        HostingKind::GitHub,
                        &signed_in(),
                        true,
                        &no_cancel(),
                        whoami,
                    )
                    .map(|user| user.login)
            })
        })
        .collect();
    // Both are waiting for the sign-in: it ends.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    gcm.mark("stop");
    for thread in threads {
        assert_eq!(thread.join().expect("no panic").as_deref(), Ok("octocat"));
    }
    // Asked once; told once or twice that it worked (`store`), which changes nothing.
    let calls = gcm.calls();
    assert_eq!(
        calls.iter().filter(|call| *call == "get").count(),
        1,
        "{calls:?}"
    );
}

/// The turn of a request waiting for another's sign-in ends with its cancel.
#[test]
fn a_request_waiting_for_a_sign_in_can_be_cancelled() {
    let gcm = FakeGcm::new();
    gcm.mark("slow");
    let server = Server::answering(vec![github_user("octocat")]);
    let manager = Arc::new(gcm.manager(Some(&server)));
    let first = {
        let manager = Arc::clone(&manager);
        std::thread::spawn(move || {
            manager.call(
                HostingKind::GitHub,
                &signed_in(),
                true,
                &no_cancel(),
                whoami,
            )
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(500));
    let cancel = Arc::new(AtomicBool::new(true));
    let second = manager.call(HostingKind::GitHub, &signed_in(), true, &cancel, whoami);
    assert_eq!(
        second.expect_err("cancelled").message,
        GcmError::Cancelled.to_string()
    );
    gcm.mark("stop");
    assert!(first.join().expect("no panic").is_ok());
}

#[test]
fn a_refused_token_is_rejected_and_asked_for_again_once() {
    let gcm = FakeGcm::new();
    let unauthorized = || answer(401, r#"{"message":"Bad credentials"}"#);
    let server = Server::answering(vec![unauthorized(), github_user("octocat")]);
    let manager = gcm.manager(Some(&server));

    let user = manager
        .sign_in(HostingKind::GitHub, &signed_in(), &no_cancel())
        .unwrap();
    assert_eq!(user.login, "octocat");
    assert_eq!(gcm.calls(), ["get", "erase", "get", "store"]);
    assert!(
        gcm.read("inputs")
            .contains("host=github.com\nusername=octo\npassword=gho_token-0\n"),
        "the reject names the token refused"
    );
    let tokens: Vec<_> = server
        .requests()
        .iter()
        .map(|request| header(request, "authorization").unwrap().to_string())
        .collect();
    assert_eq!(tokens, ["Bearer gho_token-0", "Bearer gho_token-1"]);

    // Refused twice: the error, after one more try only, and nothing kept.
    let gcm = FakeGcm::new();
    let server = Server::answering(vec![unauthorized(), unauthorized()]);
    let manager = gcm.manager(Some(&server));
    let error = manager
        .sign_in(HostingKind::GitHub, &signed_in(), &no_cancel())
        .unwrap_err();
    assert!(error.is_unauthorized(), "{error:?}");
    assert_eq!(gcm.calls(), ["get", "erase", "get", "erase"]);
    assert!(!manager.has_token(HostingKind::GitHub, &signed_in()));
}

#[test]
fn azure_devops_is_asked_through_its_organization_with_the_entra_token_as_bearer() {
    let gcm = FakeGcm::new();
    let server = Server::answering(vec![answer(
        200,
        r#"{"emailAddress":"ada@corp.example","displayName":"Ada","id":"p1"}"#,
    )]);
    let manager = gcm.manager(Some(&server));
    let mut account = crate::config::default_azure_devops_account();

    // Without an organization GCM cannot find the tenant: said before git runs.
    let error = manager
        .sign_in(HostingKind::AzureDevOps, &account, &no_cancel())
        .unwrap_err();
    assert!(error.message.contains("enter the organization"), "{error}");
    assert!(gcm.calls().is_empty());

    account.username = "my-org".to_string();
    let user = manager
        .sign_in(HostingKind::AzureDevOps, &account, &no_cancel())
        .unwrap();
    assert_eq!(user.login, "ada@corp.example");
    assert!(
        gcm.read("inputs")
            .starts_with("protocol=https\nhost=dev.azure.com\npath=my-org\n--\n"),
        "{}",
        gcm.read("inputs")
    );
    let requests = server.requests();
    assert_eq!(
        header(&requests[0], "authorization"),
        Some("Bearer eyJ.token-0")
    );
}

#[test]
fn bitbucket_sends_the_oauth_token_as_bearer_even_with_an_email_set() {
    let gcm = FakeGcm::new();
    let manager = gcm.manager(None);
    let account = ForgeAccountConfig {
        username: "me@example.invalid".to_string(),
        auth: AccountAuth::CredentialManager,
        ..crate::config::default_bitbucket_account()
    };
    let credential = manager
        .call(
            HostingKind::Bitbucket,
            &account,
            true,
            &no_cancel(),
            |api| Ok(api.credential.clone()),
        )
        .unwrap();
    assert_eq!(
        credential,
        Credential::Bearer("bb0123456789012345678901234567890123456789-token-0".to_string())
    );
    assert!(
        gcm.read("inputs")
            .starts_with("protocol=https\nhost=bitbucket.org\n--\n")
    );
}

#[test]
fn without_gcm_the_sign_in_says_so_and_a_typed_token_still_works() {
    let gcm = FakeGcm::new();
    gcm.mark("nothing");
    let manager = CredentialManager::new(Helper {
        version_args: vec![
            "credential-ctrlgit-test-missing".to_string(),
            "--version".to_string(),
        ],
        ..gcm.helper(None)
    });
    assert_eq!(manager.installed(false), Err(GcmError::Missing));
    let error = manager
        .sign_in(HostingKind::GitHub, &signed_in(), &no_cancel())
        .unwrap_err();
    assert_eq!(error.message, MISSING);

    // GCM there but with nothing to give: the sign-in was closed.
    let there = gcm.manager(None);
    assert!(there.installed(false).unwrap().starts_with("git version"));
    let error = there
        .sign_in(HostingKind::GitHub, &signed_in(), &no_cancel())
        .unwrap_err();
    assert!(
        error
            .message
            .starts_with("Git Credential Manager gave no token for github.com."),
        "{error}"
    );
    assert!(!error.message.contains("terminal prompts"), "{error}");

    // A token typed in Settings goes as it is, without GCM.
    let server = Server::answering(vec![github_user("typed")]);
    let typed = ForgeAccountConfig {
        token: "ghp_typed".to_string(),
        ..crate::config::default_github_account()
    };
    let calls_before = gcm.calls().len();
    let credential = manager
        .call(HostingKind::GitHub, &typed, true, &no_cancel(), |api| {
            Ok(api.clone().at(&server.base, &server.base))
        })
        .and_then(|api| whoami(&api))
        .unwrap();
    assert_eq!(credential.login, "typed");
    assert_eq!(gcm.calls().len(), calls_before);
}

#[test]
fn a_sign_in_waiting_for_the_browser_can_be_cancelled() {
    let gcm = FakeGcm::new();
    gcm.mark("slow");
    let manager = gcm.manager(None);
    let cancel = no_cancel();
    let stopper = {
        let cancel = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            cancel.store(true, Ordering::Relaxed);
        })
    };
    let started = Instant::now();
    let error = manager
        .sign_in(HostingKind::GitHub, &signed_in(), &cancel)
        .unwrap_err();
    stopper.join().unwrap();
    assert_eq!(error.message, "Sign-in cancelled");
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(!manager.has_token(HostingKind::GitHub, &signed_in()));
}

#[test]
fn reads_that_run_on_their_own_never_open_a_window_and_wait_after_a_miss() {
    let gcm = FakeGcm::new();
    gcm.mark("nothing");
    let manager = gcm.manager(None);
    assert_eq!(manager.quiet_token(HostingKind::GitHub, &signed_in()), None);
    assert_eq!(manager.quiet_token(HostingKind::GitHub, &signed_in()), None);
    assert_eq!(gcm.calls(), ["get"], "a miss is not asked again at once");
    assert_eq!(gcm.read("windows"), "never\n");

    // A token GCM has is used, and kept for the session.
    let gcm = FakeGcm::new();
    let manager = gcm.manager(None);
    assert_eq!(
        manager
            .quiet_token(HostingKind::GitHub, &signed_in())
            .as_deref(),
        Some("gho_token-0")
    );
    assert!(manager.has_token(HostingKind::GitHub, &signed_in()));
    manager.forget(HostingKind::GitHub, &signed_in());
    assert!(!manager.has_token(HostingKind::GitHub, &signed_in()));
    assert_eq!(
        gcm.calls(),
        ["get"],
        "forgetting leaves GCM's own token alone"
    );
}

#[test]
fn gitlab_and_self_hosted_servers_are_not_offered_the_browser() {
    assert!(supports(HostingKind::GitHub));
    assert!(supports(HostingKind::Bitbucket));
    assert!(supports(HostingKind::AzureDevOps));
    assert!(
        unsupported_reason(HostingKind::GitLab)
            .unwrap()
            .contains("read_api")
    );
    for kind in [
        HostingKind::GitHubEnterprise,
        HostingKind::GitLabSelfManaged,
        HostingKind::BitbucketDataCenter,
        HostingKind::AzureDevOpsServer,
    ] {
        assert!(!supports(kind), "{kind:?}");
    }
    let gcm = FakeGcm::new();
    let error = gcm
        .manager(None)
        .sign_in(
            HostingKind::GitLab,
            &crate::config::default_gitlab_account(),
            &no_cancel(),
        )
        .unwrap_err();
    assert!(error.message.contains("Personal Access Token"), "{error}");
    assert!(gcm.calls().is_empty());
}

#[test]
fn an_account_signed_in_with_gcm_answers_for_its_hosts_and_hides_the_old_token() {
    let mut integrations = crate::config::IntegrationsConfig::default();
    integrations.github.token = "ghp_typed_before".to_string();
    integrations.github.auth = AccountAuth::CredentialManager;
    integrations.azure_devops.auth = AccountAuth::CredentialManager;
    assert_eq!(integrations.token_for_host("github.com"), None);
    let kind = |integrations: &crate::config::IntegrationsConfig, host: &str| {
        integrations
            .credential_manager_account(host)
            .map(|(kind, _)| kind)
    };
    assert_eq!(
        kind(&integrations, "https://github.com"),
        Some(HostingKind::GitHub)
    );
    assert_eq!(
        kind(&integrations, "myorg.visualstudio.com"),
        Some(HostingKind::AzureDevOps)
    );
    assert_eq!(
        kind(&integrations, "ssh.dev.azure.com"),
        Some(HostingKind::AzureDevOps)
    );
    assert_eq!(kind(&integrations, "github.com.attacker.example"), None);
    assert_eq!(
        kind(&integrations, "bitbucket.org"),
        None,
        "its account uses a token"
    );
    integrations.github.enabled = false;
    assert_eq!(kind(&integrations, "github.com"), None);

    // Back to the typed token: it answers again.
    integrations.github.enabled = true;
    integrations.github.auth = AccountAuth::Token;
    assert_eq!(
        integrations.token_for_host("github.com").as_deref(),
        Some("ghp_typed_before")
    );
}

/// A password saved in GCM (what GCM gave for gitlab.com on a real machine: the account's email
/// and its password) is refused by the API but still used by git: never erased from GCM, and
/// not asked for again, since GCM would give it back.
#[test]
fn a_saved_password_the_api_refuses_stays_in_gcm_for_git() {
    let gcm = FakeGcm::new();
    gcm.mark("password");
    let server = Server::answering(vec![answer(401, r#"{"message":"Bad credentials"}"#)]);
    let manager = gcm.manager(Some(&server));

    let error = manager
        .sign_in(HostingKind::GitHub, &signed_in(), &no_cancel())
        .unwrap_err();
    assert!(error.is_unauthorized(), "{error:?}");
    assert!(
        error.message.contains("saved password") && error.message.contains("Personal Access Token"),
        "{error}"
    );
    assert_eq!(gcm.calls(), ["get"], "no erase, no second ask");
    assert!(!manager.has_token(HostingKind::GitHub, &signed_in()));
}

#[test]
fn only_tokens_of_the_api_are_rejected() {
    for (kind, secret) in [
        (
            HostingKind::GitHub,
            "gho_16C7e42F292c6912E7710c838347Ae178B4a",
        ),
        (
            HostingKind::GitHub,
            "ghp_16C7e42F292c6912E7710c838347Ae178B4a",
        ),
        (
            HostingKind::GitHub,
            "github_pat_11ABCDEFG0123456789_abcdefghijklmnop",
        ),
        (
            HostingKind::AzureDevOps,
            "eyJ0eXAiOiJKV1QiLCJhbGciOiJSUzI1NiJ9.e30.sig",
        ),
        (
            HostingKind::AzureDevOps,
            "abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnop",
        ),
        (
            HostingKind::Bitbucket,
            "kJ3dO1mZpQ8vX7yT2wR5nL0sH6gF4cB9aE1uI3oP7qW8zX2vC5bN0m==",
        ),
    ] {
        assert!(is_api_token(kind, secret), "{kind:?} {secret}");
    }
    for (kind, secret) in [
        (HostingKind::GitHub, "correct-horse-battery"),
        (HostingKind::AzureDevOps, "my password"),
        (HostingKind::Bitbucket, "hunter2hunter2"),
        (
            HostingKind::Bitbucket,
            "ATBB0123456789012345678901234567890123456789",
        ),
        (
            HostingKind::Bitbucket,
            "ATATT3xFfGF0abcdefghijklmnopqrstuvwxyz0123456789",
        ),
        (HostingKind::GitLab, "glpat-0123456789abcdefghij"),
    ] {
        assert!(!is_api_token(kind, secret), "{kind:?} {secret}");
    }
}
