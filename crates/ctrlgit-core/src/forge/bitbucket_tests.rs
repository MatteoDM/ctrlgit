//! Bitbucket as a forge: how its remotes and the servers of Settings are recognized, the page
//! that creates a pull request, and its pull requests read from a server on 127.0.0.1
//! ([`crate::test_http`]): no request leaves the machine.

use super::*;
use crate::config::{ForgeAccountConfig, IntegrationsConfig};
use crate::hosting::{Credential, HostingApi, HostingKind};
use crate::test_http::{Server, answer, header};

const BB: ForgeProvider = ForgeProvider::Bitbucket;
const DC: ForgeProvider = ForgeProvider::BitbucketDataCenter;

fn parsed(url: &str, hosts: &ForgeHosts) -> Option<(ForgeProvider, String, String)> {
    parse_forge_url_with(url, hosts)
}

fn some(
    provider: ForgeProvider,
    host: &str,
    path: &str,
) -> Option<(ForgeProvider, String, String)> {
    Some((provider, host.to_string(), path.to_string()))
}

#[test]
fn bitbucket_has_its_names_and_no_ci_status_yet() {
    assert_eq!(
        (BB.name(), BB.cli_name(), BB.item_name()),
        ("Bitbucket", "git", "Pull Request")
    );
    assert_eq!(DC.name(), "Bitbucket Data Center");
    assert!(BB.is_bitbucket() && DC.is_bitbucket() && !ForgeProvider::GitHub.is_bitbucket());
    assert!(!BB.reads_ci_status() && !DC.reads_ci_status());
    assert!(ForgeProvider::GitLab.reads_ci_status());
    assert!(!ForgeProvider::None.reads_ci_status());
    assert_eq!(
        ForgeProvider::from_hosting(HostingKind::GitHubEnterprise),
        ForgeProvider::GitHub
    );
    assert_eq!(
        ForgeProvider::from_hosting(HostingKind::BitbucketDataCenter),
        DC
    );
    assert_eq!(
        ForgeProvider::from_hosting(HostingKind::AzureDevOpsServer),
        ForgeProvider::AzureDevOps
    );
}

#[test]
fn bitbucket_cloud_and_data_center_remotes_are_known_by_name_and_shape() {
    let none = ForgeHosts::default();
    for (url, expected) in [
        (
            "https://ada@bitbucket.org/acme/app.git",
            some(BB, "bitbucket.org", "acme/app"),
        ),
        (
            "git@bitbucket.org:acme/app.git",
            some(BB, "bitbucket.org", "acme/app"),
        ),
        (
            "ssh://git@bitbucket.org/acme/app.git",
            some(BB, "bitbucket.org", "acme/app"),
        ),
        // Bitbucket's SSH over the HTTPS port.
        (
            "ssh://git@altssh.bitbucket.org:443/acme/app.git",
            some(BB, "bitbucket.org", "acme/app"),
        ),
        // Data Center's clone URLs: `/scm/` over HTTP(S), under the server's own path too,
        // and its SSH port.
        (
            "https://git.corp/scm/PROJ/app.git",
            some(DC, "git.corp", "PROJ/app"),
        ),
        (
            "https://ada@git.corp:8443/bitbucket/scm/proj/app.git",
            some(DC, "git.corp:8443/bitbucket", "proj/app"),
        ),
        (
            "http://stash.corp:7990/scm/~ada/tools.git",
            some(DC, "http://stash.corp:7990", "~ada/tools"),
        ),
        (
            "ssh://git@git.corp:7999/PROJ/app.git",
            some(DC, "git.corp", "PROJ/app"),
        ),
        (
            "git@bitbucket.corp:PROJ/app.git",
            some(DC, "bitbucket.corp", "PROJ/app"),
        ),
        // A name says its service before a shape does; a host nothing names stays unknown.
        (
            "https://gitlab.corp/scm/team/app.git",
            some(ForgeProvider::GitLab, "gitlab.corp", "scm/team/app"),
        ),
        ("https://git.corp/team/app.git", None),
        ("git@git.corp:team/app.git", None),
        ("ssh://git@git.corp:22/team/app.git", None),
    ] {
        assert_eq!(parsed(url, &none), expected, "{url}");
    }
}

/// The servers of Settings used by the tests below.
fn integrations() -> IntegrationsConfig {
    let server = |kind: HostingKind, host: &str| ForgeAccountConfig {
        host: host.to_string(),
        kind: Some(kind),
        ..ForgeAccountConfig::default()
    };
    IntegrationsConfig {
        custom_hosts: vec![
            server(HostingKind::GitHubEnterprise, "https://git.acme.it"),
            server(
                HostingKind::GitLabSelfManaged,
                "https://code.acme.it/gitlab/",
            ),
            // A page of the server pasted from the browser: only the server's path counts.
            server(
                HostingKind::BitbucketDataCenter,
                "https://bb.acme.it:8443/bitbucket/projects/PROJ",
            ),
            // Two services on one machine, told apart by their ports.
            server(HostingKind::GitLabSelfManaged, "https://shared.acme.it"),
            server(
                HostingKind::BitbucketDataCenter,
                "https://shared.acme.it:7990",
            ),
            // A name that says one service, on a server of another.
            server(HostingKind::GitLabSelfManaged, "github.acme.it"),
            ForgeAccountConfig {
                enabled: false,
                ..server(HostingKind::BitbucketDataCenter, "https://off.acme.it")
            },
            ForgeAccountConfig {
                collection: "DefaultCollection".to_string(),
                ..server(HostingKind::AzureDevOpsServer, "https://tfs.acme.it/tfs")
            },
        ],
        ..IntegrationsConfig::default()
    }
}

#[test]
fn a_remote_on_the_server_of_an_account_is_on_that_accounts_service() {
    let hosts = ForgeHosts::from_integrations(&integrations());
    let gh = ForgeProvider::GitHub;
    let gl = ForgeProvider::GitLab;
    for (url, expected) in [
        // GitHub Enterprise, GitLab Self-Managed and Data Center on hosts whose names say
        // nothing: over SSH and HTTPS, with the server's own address and path.
        (
            "git@git.acme.it:team/app.git",
            some(gh, "git.acme.it", "team/app"),
        ),
        (
            "https://git.acme.it/team/app.git",
            some(gh, "git.acme.it", "team/app"),
        ),
        (
            "https://code.acme.it/gitlab/group/sub/app.git",
            some(gl, "code.acme.it/gitlab", "group/sub/app"),
        ),
        (
            "git@code.acme.it:group/sub/app.git",
            some(gl, "code.acme.it/gitlab", "group/sub/app"),
        ),
        (
            "ssh://git@bb.acme.it:7999/PROJ/app.git",
            some(DC, "bb.acme.it:8443/bitbucket", "PROJ/app"),
        ),
        (
            "https://ada@bb.acme.it:8443/bitbucket/scm/PROJ/app.git",
            some(DC, "bb.acme.it:8443/bitbucket", "PROJ/app"),
        ),
        // Two services on one host: the HTTPS port decides.
        (
            "https://shared.acme.it/group/app.git",
            some(gl, "shared.acme.it", "group/app"),
        ),
        (
            "https://shared.acme.it:7990/scm/PROJ/app.git",
            some(DC, "shared.acme.it:7990", "PROJ/app"),
        ),
        // Over SSH the port says nothing of the web server's: the URL's shape decides, and
        // without one no service is guessed.
        (
            "ssh://git@shared.acme.it:7999/PROJ/app.git",
            some(DC, "shared.acme.it", "PROJ/app"),
        ),
        ("git@shared.acme.it:PROJ/app.git", None),
        // The account wins over the name.
        (
            "https://github.acme.it/group/app.git",
            some(gl, "github.acme.it", "group/app"),
        ),
        // An account turned off counts for nothing.
        ("https://off.acme.it/team/app.git", None),
        // Azure DevOps Server keeps its collection and project in the path, as before.
        (
            "https://tfs.acme.it/tfs/DefaultCollection/Proj/_git/app",
            some(
                ForgeProvider::AzureDevOps,
                "tfs.acme.it",
                "tfs/DefaultCollection/Proj/_git/app",
            ),
        ),
    ] {
        assert_eq!(parsed(url, &hosts), expected, "{url}");
    }
    // Without the accounts, the name decides as it always did.
    assert_eq!(
        parsed(
            "https://github.acme.it/group/app.git",
            &ForgeHosts::default()
        ),
        some(gh, "github.acme.it", "group/app")
    );
    assert!(ForgeHosts::default().is_empty());
    assert!(!hosts.is_empty());
}

#[test]
fn the_accounts_are_known_from_the_settings_last_read_or_saved() {
    // A host only this test names: the hosts kept are shared by the whole process.
    let remote = "git@code.remembered.invalid:PROJ/app.git";
    let before = parse_forge_url(remote);
    let mut settings = IntegrationsConfig::default();
    settings.custom_hosts.push(ForgeAccountConfig {
        host: "https://code.remembered.invalid".to_string(),
        kind: Some(HostingKind::BitbucketDataCenter),
        ..ForgeAccountConfig::default()
    });
    remember_forge_hosts(&settings);
    assert_eq!(before, None);
    assert_eq!(
        parse_forge_url(remote),
        some(DC, "code.remembered.invalid", "PROJ/app")
    );
    assert!(!known_forge_hosts().is_empty());

    let hosts = ForgeHosts::from_integrations(&integrations());
    assert_eq!(hosts, ForgeHosts::from_integrations(&integrations()));
    // The cloud services are known by their names: they add no server.
    assert!(ForgeHosts::from_integrations(&IntegrationsConfig::default()).is_empty());
}

#[test]
fn the_page_that_creates_a_pull_request_is_the_services_own() {
    assert_eq!(
        create_pull_request_url(BB, "bitbucket.org", "acme/app", "feature/x", "main"),
        "https://bitbucket.org/acme/app/pull-requests/new?source=feature%2Fx&dest=main"
    );
    assert_eq!(
        create_pull_request_url(
            DC,
            "git.corp:8443/bitbucket",
            "PROJ/app",
            "feature/x",
            "main"
        ),
        "https://git.corp:8443/bitbucket/projects/PROJ/repos/app/pull-requests?create&sourceBranch=refs%2Fheads%2Ffeature%2Fx&targetBranch=refs%2Fheads%2Fmain"
    );
    assert_eq!(
        create_pull_request_url(DC, "http://stash.corp:7990", "~ada/tools", "f", "main"),
        "http://stash.corp:7990/users/ada/repos/tools/pull-requests?create&sourceBranch=refs%2Fheads%2Ff&targetBranch=refs%2Fheads%2Fmain"
    );
    // The other services, as the window built them before.
    assert_eq!(
        create_pull_request_url(ForgeProvider::GitHub, "github.com", "o/r", "feat/a", "main"),
        "https://github.com/o/r/compare/main...feat/a?expand=1"
    );
    assert_eq!(
        create_pull_request_url(ForgeProvider::GitLab, "gitlab.com", "g/p", "f", "main"),
        "https://gitlab.com/g/p/-/merge_requests/new?merge_request%5Bsource_branch%5D=f&merge_request%5Btarget_branch%5D=main"
    );
    assert_eq!(
        create_pull_request_url(
            ForgeProvider::AzureDevOps,
            "dev.azure.com",
            "org/proj/_git/repo",
            "f",
            "main"
        ),
        "https://dev.azure.com/org/proj/_git/repo/pullrequestcreate?sourceRef=f&targetRef=main"
    );
}

const CLOUD_FROM_FORK: &str = r#"{"id":7,"title":"Add login","state":"OPEN","draft":true,
    "author":{"display_name":"Ada L","nickname":"ada"},
    "source":{"branch":{"name":"feature/login"},"commit":{"hash":"0123456789ab"},"repository":{"full_name":"ada/app-fork"}},
    "destination":{"branch":{"name":"main"},"repository":{"full_name":"acme/app"}},
    "links":{"html":{"href":"https://bitbucket.org/acme/app/pull-requests/7"}},
    "updated_on":"2026-11-14T10:00:00.000000+00:00"}"#;

const CLOUD_DECLINED: &str = r#"{"id":5,"title":"Old idea","state":"DECLINED",
    "author":{"nickname":"bob"},
    "source":{"branch":{"name":"old"},"repository":{"full_name":"acme/app"}},
    "destination":{"branch":{"name":"main"},"repository":{"full_name":"acme/app"}}}"#;

#[test]
fn bitbucket_cloud_lists_pull_requests_page_by_page_in_every_state() {
    let server = Server::answering_with(|base| {
        vec![
            answer(
                200,
                &format!(
                    r#"{{"values":[{CLOUD_FROM_FORK}],"next":"{base}/repositories/acme/app/pullrequests?page=2"}}"#
                ),
            ),
            answer(
                200,
                &format!(
                    r#"{{"values":[{CLOUD_DECLINED}],"next":"https://evil.example/steal?page=3"}}"#
                ),
            ),
        ]
    });
    let api = HostingApi::new(
        HostingKind::Bitbucket,
        "bitbucket.org",
        Credential::Basic {
            user: "ada@example.invalid".to_string(),
            password: "t".to_string(),
        },
    )
    .at(&server.base, &server.base);
    let prs = list_bitbucket_pull_requests(&api, "acme/app", "all").unwrap();
    assert_eq!(
        prs,
        [
            PullRequestItem {
                number: 7,
                title: "Add login".into(),
                author: "Ada L".into(),
                head_ref: "feature/login".into(),
                base_ref: "main".into(),
                state: PullRequestState::Open,
                is_draft: true,
                url: "https://bitbucket.org/acme/app/pull-requests/7".into(),
                updated_at: "2026-11-14T10:00:00.000000+00:00".into(),
                head_sha: "0123456789ab".into(),
                head_repo: "ada/app-fork".into(),
            },
            PullRequestItem {
                number: 5,
                title: "Old idea".into(),
                author: "bob".into(),
                head_ref: "old".into(),
                base_ref: "main".into(),
                state: PullRequestState::Closed,
                is_draft: false,
                url: String::new(),
                updated_at: String::new(),
                head_sha: String::new(),
                head_repo: String::new(),
            },
        ]
    );
    let requests = server.requests();
    let paths: Vec<&str> = requests
        .iter()
        .map(|r| r[0].split_whitespace().nth(1).unwrap())
        .collect();
    // Every state asked for (without one only the open ones come), and the link to another
    // host not followed: the token stays with Bitbucket.
    assert_eq!(
        paths,
        [
            "/repositories/acme/app/pullrequests?pagelen=50&sort=-updated_on&state=OPEN&state=MERGED&state=DECLINED&state=SUPERSEDED",
            "/repositories/acme/app/pullrequests?page=2",
        ]
    );
    assert_eq!(
        header(&requests[0], "Authorization"),
        Some("Basic YWRhQGV4YW1wbGUuaW52YWxpZDp0")
    );
}

#[test]
fn a_state_filter_asks_bitbucket_for_those_pull_requests_only() {
    for (filter, query) in [
        ("open", "&state=OPEN"),
        ("merged", "&state=MERGED"),
        ("closed", "&state=DECLINED&state=SUPERSEDED"),
    ] {
        let server = Server::answering(vec![answer(200, r#"{"values":[]}"#)]);
        let api = HostingApi::new(HostingKind::Bitbucket, "", Credential::Bearer("t".into()))
            .at(&server.base, &server.base);
        assert!(
            list_bitbucket_pull_requests(&api, "acme/app", filter)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            server.paths(),
            [format!(
                "/repositories/acme/app/pullrequests?pagelen=50&sort=-updated_on{query}"
            )]
        );
    }
}

#[test]
fn a_bitbucket_list_stops_at_its_limit() {
    let page = |from: u64, base: &str| {
        let values: Vec<String> = (from..from + 50)
            .map(|id| format!(r#"{{"id":{id},"title":"PR {id}","state":"OPEN"}}"#))
            .collect();
        format!(
            r#"{{"values":[{}],"next":"{base}/repositories/acme/app/pullrequests?page=x"}}"#,
            values.join(",")
        )
    };
    let server = Server::answering_with(|base| {
        vec![
            answer(200, &page(1, base)),
            answer(200, &page(51, base)),
            answer(200, &page(101, base)),
        ]
    });
    let api = HostingApi::new(HostingKind::Bitbucket, "", Credential::Bearer("t".into()))
        .at(&server.base, &server.base);
    let listing = crate::hosting::bitbucket_pull_requests(&api, "acme/app", "open").unwrap();
    assert_eq!(listing.items.len(), crate::hosting::PULL_REQUEST_LIMIT);
    assert!(listing.truncated);
    assert_eq!(server.paths().len(), 2, "the third page is not read");
}

#[test]
fn bitbucket_data_center_lists_pull_requests_from_start_until_the_last_page() {
    let sha = "a".repeat(40);
    let merged = format!(
        r#"{{"id":12,"title":"Fix the build","state":"MERGED","draft":false,
        "author":{{"user":{{"name":"ada","displayName":"Ada L"}}}},
        "fromRef":{{"id":"refs/heads/fix","displayId":"fix","latestCommit":"{sha}",
                   "repository":{{"slug":"app","project":{{"key":"~ADA"}}}}}},
        "toRef":{{"id":"refs/heads/main","displayId":"main",
                 "repository":{{"slug":"app","project":{{"key":"PROJ"}}}}}},
        "updatedDate":1794700000000,
        "links":{{"self":[{{"href":"https://git.corp/projects/PROJ/repos/app/pull-requests/12"}}]}}}}"#
    );
    let open = r#"{"id":13,"title":"Next","state":"OPEN","draft":true,
        "author":{"user":{"name":"bob"}},
        "fromRef":{"id":"refs/heads/feature/next"},"toRef":{"id":"refs/heads/main"}}"#;
    let server = Server::answering(vec![
        answer(
            200,
            &format!(r#"{{"values":[{merged}],"isLastPage":false,"nextPageStart":1}}"#),
        ),
        answer(200, &format!(r#"{{"values":[{open}],"isLastPage":true}}"#)),
    ]);
    let api = HostingApi::new(
        HostingKind::BitbucketDataCenter,
        "https://git.corp",
        Credential::Bearer("t".into()),
    )
    .at(&server.base, &server.base);
    let prs = list_bitbucket_pull_requests(&api, "PROJ/app", "all").unwrap();
    assert_eq!(
        prs[0],
        PullRequestItem {
            number: 12,
            title: "Fix the build".into(),
            author: "Ada L".into(),
            head_ref: "fix".into(),
            base_ref: "main".into(),
            state: PullRequestState::Merged,
            is_draft: false,
            url: "https://git.corp/projects/PROJ/repos/app/pull-requests/12".into(),
            updated_at: "2026-11-14T23:46:40Z".into(),
            head_sha: sha.clone(),
            head_repo: "~ADA/app".into(),
        }
    );
    assert_eq!(
        (
            prs[1].head_ref.as_str(),
            prs[1].author.as_str(),
            prs[1].is_draft,
            prs[1].state,
            prs[1].head_repo.as_str()
        ),
        ("feature/next", "bob", true, PullRequestState::Open, "")
    );
    let requests = server.requests();
    assert_eq!(header(&requests[0], "Authorization"), Some("Bearer t"));
    let paths: Vec<&str> = requests
        .iter()
        .map(|r| r[0].split_whitespace().nth(1).unwrap())
        .collect();
    assert_eq!(
        paths,
        [
            "/projects/PROJ/repos/app/pull-requests?state=ALL&order=NEWEST&limit=50&start=0",
            "/projects/PROJ/repos/app/pull-requests?state=ALL&order=NEWEST&limit=50&start=1",
        ]
    );
}

#[test]
fn a_refused_token_is_tried_without_it_and_errors_say_what_to_check() {
    let dc = |server: &Server, credential: Credential| {
        HostingApi::new(
            HostingKind::BitbucketDataCenter,
            "https://git.corp",
            credential,
        )
        .at(&server.base, &server.base)
    };
    let bearer = || Credential::Bearer("t".into());

    // A public repository answers without the token the server refused.
    let server = Server::answering(vec![
        answer(401, r#"{"errors":[{"message":"Authentication failed"}]}"#),
        answer(200, r#"{"values":[],"isLastPage":true}"#),
    ]);
    assert!(
        list_bitbucket_pull_requests(&dc(&server, bearer()), "PROJ/app", "open")
            .unwrap()
            .is_empty()
    );
    let requests = server.requests();
    assert_eq!(header(&requests[0], "Authorization"), Some("Bearer t"));
    assert_eq!(header(&requests[1], "Authorization"), None);

    // A private one: the token's refusal is what is said.
    let server = Server::answering(vec![
        answer(401, r#"{"errors":[{"message":"Authentication failed"}]}"#),
        answer(
            404,
            r#"{"errors":[{"message":"Repository PROJ/app does not exist."}]}"#,
        ),
    ]);
    let error =
        list_bitbucket_pull_requests(&dc(&server, bearer()), "PROJ/app", "open").unwrap_err();
    assert!(
        error.contains("did not accept the token (HTTP 401)")
            && error.contains("Authentication failed"),
        "{error}"
    );

    // Without an account: what to add, and where.
    let server = Server::answering(vec![answer(
        404,
        r#"{"errors":[{"message":"Repository PROJ/app does not exist."}]}"#,
    )]);
    let error =
        list_bitbucket_pull_requests(&dc(&server, Credential::Anonymous), "PROJ/app", "open")
            .unwrap_err();
    assert!(
        error.contains("without an account the server answered HTTP 404")
            && error.contains("Add an account for 127.0.0.1")
            && error.contains("Settings → Cloud & Forge Integrations"),
        "{error}"
    );

    // A token without the permission, and a login page instead of data.
    let server = Server::answering(vec![
        answer(403, r#"{"errors":[{"message":"You are not permitted to access this resource"}]}"#),
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 53\r\nConnection: close\r\n\r\n<html><head><title>Log in</title></head><body></body>".to_string(),
    ]);
    let error =
        list_bitbucket_pull_requests(&dc(&server, bearer()), "PROJ/app", "open").unwrap_err();
    assert!(
        error.contains("access denied (HTTP 403)") && error.contains("not permitted"),
        "{error}"
    );
    let error =
        list_bitbucket_pull_requests(&dc(&server, bearer()), "PROJ/app", "open").unwrap_err();
    assert!(error.contains("web page ('Log in')"), "{error}");

    // A project path that names no repository is said before any request.
    let error = list_bitbucket_pull_requests(&dc(&server, bearer()), "app", "open").unwrap_err();
    assert!(error.contains("does not name a repository"), "{error}");
}
