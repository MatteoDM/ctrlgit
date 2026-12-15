//! The REST clients against a server on 127.0.0.1 ([`crate::test_http`]): no request leaves
//! the machine.

use super::*;
use crate::forge::curl_processes_started;
use crate::test_http::{Server, answer, header, kept_answer, path_of};

fn bearer(token: &str) -> Credential {
    Credential::Bearer(token.to_string())
}

/// The API of a cloud service, sent to `server` instead.
fn cloud(kind: HostingKind, server: &Server, credential: Credential) -> HostingApi {
    HostingApi::new(kind, kind.default_host(), credential).at(&server.base, &server.base)
}

#[test]
fn every_service_has_its_api_where_the_service_puts_it() {
    let anon = || Credential::Anonymous;
    let api = |kind, server: &str| HostingApi::new(kind, server, anon());
    let bases = |api: HostingApi| (api.web_base, api.api_base);

    assert_eq!(
        bases(api(HostingKind::GitHub, "")),
        ("https://github.com".into(), "https://api.github.com".into())
    );
    assert_eq!(
        bases(api(HostingKind::GitHubEnterprise, "github.corp.com")),
        (
            "https://github.corp.com".into(),
            "https://github.corp.com/api/v3".into()
        )
    );
    assert_eq!(
        bases(api(
            HostingKind::GitLabSelfManaged,
            "https://git.corp/gitlab/"
        )),
        (
            "https://git.corp/gitlab".into(),
            "https://git.corp/gitlab/api/v4".into()
        )
    );
    assert_eq!(
        bases(api(HostingKind::Bitbucket, "bitbucket.org")).1,
        "https://api.bitbucket.org/2.0"
    );
    assert_eq!(
        bases(api(
            HostingKind::BitbucketDataCenter,
            "http://stash.corp:7990"
        )),
        (
            "http://stash.corp:7990".into(),
            "http://stash.corp:7990/rest/api/1.0".into()
        )
    );
    let server = api(HostingKind::AzureDevOpsServer, "http://tfs.corp:8080/tfs");
    assert_eq!(server.api_base, "http://tfs.corp:8080/tfs");
    assert_eq!(server.api_version, AZURE_CLOUD_API_VERSION);

    // The organization of Azure DevOps is in its URL.
    assert_eq!(
        api(HostingKind::AzureDevOps, "dev.azure.com/contoso").collection,
        "contoso"
    );
    assert_eq!(
        api(HostingKind::AzureDevOps, "https://Contoso.visualstudio.com").collection,
        "contoso"
    );
    assert_eq!(
        api(HostingKind::AzureDevOps, "dev.azure.com").collection,
        ""
    );
}

#[test]
fn an_account_gives_its_server_collection_and_api_version() {
    let server = ForgeAccountConfig {
        host: "https://tfs.corp/tfs".into(),
        kind: Some(HostingKind::AzureDevOpsServer),
        collection: "/Projects/".into(),
        api_version: "5.0".into(),
        ..ForgeAccountConfig::default()
    };
    let api = HostingApi::for_account(HostingKind::AzureDevOpsServer, &server, "pat");
    assert_eq!(api.collection, "Projects");
    assert_eq!(api.api_version, "5.0");

    // Older settings named the cloud's organization in the user name.
    let cloud = ForgeAccountConfig {
        host: "dev.azure.com".into(),
        username: "contoso".into(),
        ..ForgeAccountConfig::default()
    };
    let api = HostingApi::for_account(HostingKind::AzureDevOps, &cloud, "pat");
    assert_eq!(api.collection, "contoso");
}

#[test]
fn an_azure_organization_can_be_given_by_its_url() {
    // Pasted from the browser's address bar: before, the whole URL went into the request's
    // path and Azure answered 400 ("A potentially dangerous Request.Path value").
    for typed in [
        "contoso",
        " contoso/ ",
        "https://dev.azure.com/contoso/",
        "https://dev.azure.com/contoso",
        "dev.azure.com/contoso/Project%20One/_git/repo",
        "HTTPS://DEV.AZURE.COM/contoso/",
        "https://contoso.visualstudio.com/",
        "contoso.visualstudio.com/DefaultCollection",
        "https://me@dev.azure.com/contoso/",
    ] {
        let account = ForgeAccountConfig {
            username: typed.into(),
            ..crate::config::default_azure_devops_account()
        };
        let api = HostingApi::for_account(HostingKind::AzureDevOps, &account, "pat");
        assert_eq!(api.collection, "contoso", "{typed:?}");
    }

    // Only the service's address: no organization, as an empty field.
    let account = ForgeAccountConfig {
        username: "https://dev.azure.com/".into(),
        ..crate::config::default_azure_devops_account()
    };
    let api = HostingApi::for_account(HostingKind::AzureDevOps, &account, "pat");
    assert_eq!(api.collection, "");
}

#[test]
fn a_server_page_pasted_from_the_browser_gives_the_servers_api() {
    let bases = |kind, server: &str| {
        let api = HostingApi::new(kind, server, Credential::Anonymous);
        (api.web_base, api.api_base)
    };
    let pair = |web: &str, api: &str| (web.to_string(), api.to_string());
    use HostingKind as K;

    // GitHub Enterprise Server is served at the root; GitHub Enterprise Cloud with data
    // residency has its API on a host of its own.
    for pasted in [
        "https://github.corp.example/my-org/app",
        "github.corp.example/my-org/app/pulls",
        "https://github.corp.example/api/v3",
    ] {
        assert_eq!(
            bases(K::GitHubEnterprise, pasted),
            pair(
                "https://github.corp.example",
                "https://github.corp.example/api/v3"
            ),
            "{pasted}"
        );
    }
    assert_eq!(
        bases(K::GitHubEnterprise, "https://octocorp.ghe.com/team/app"),
        pair("https://octocorp.ghe.com", "https://api.octocorp.ghe.com")
    );

    // GitLab under a path keeps it; GitLab's own pages are cut.
    for pasted in [
        "https://git.corp.example/gitlab",
        "https://git.corp.example/gitlab/-/user_settings/personal_access_tokens",
        "https://git.corp.example/gitlab/dashboard/projects",
        "https://git.corp.example/gitlab/api/v4",
    ] {
        assert_eq!(
            bases(K::GitLabSelfManaged, pasted),
            pair(
                "https://git.corp.example/gitlab",
                "https://git.corp.example/gitlab/api/v4"
            ),
            "{pasted}"
        );
    }
    assert_eq!(
        bases(
            K::GitLabSelfManaged,
            "https://git.corp.example/team/app/-/tree/main"
        )
        .1,
        "https://git.corp.example/team/app/api/v4",
        "a project page can't be told from a server's path: the server's answer says so"
    );

    // Bitbucket Data Center.
    for pasted in [
        "https://stash.corp.example/bitbucket",
        "https://stash.corp.example/bitbucket/projects/APP/repos/app/browse",
        "https://stash.corp.example/bitbucket/scm/app/app.git",
        "https://stash.corp.example/bitbucket/rest/api/1.0",
    ] {
        assert_eq!(
            bases(K::BitbucketDataCenter, pasted),
            pair(
                "https://stash.corp.example/bitbucket",
                "https://stash.corp.example/bitbucket/rest/api/1.0"
            ),
            "{pasted}"
        );
    }

    // Azure DevOps Server: the pages after the collection, and the collection itself.
    for (pasted, collection) in [
        ("https://tfs.corp.example/tfs", "DefaultCollection"),
        (
            "https://tfs.corp.example/tfs/DefaultCollection/App/_git/app",
            "DefaultCollection",
        ),
        (
            "https://tfs.corp.example/tfs/Default%20Collection/_usersSettings/tokens",
            "Default Collection",
        ),
        // A collection named as the path older servers are under is never cut.
        ("https://tfs.corp.example/tfs", "tfs"),
    ] {
        let account = ForgeAccountConfig {
            host: pasted.into(),
            kind: Some(K::AzureDevOpsServer),
            collection: collection.into(),
            ..ForgeAccountConfig::default()
        };
        let api = HostingApi::for_account(K::AzureDevOpsServer, &account, "pat");
        assert_eq!(api.api_base, "https://tfs.corp.example/tfs", "{pasted}");
        assert_eq!(api.collection, collection);
    }
}

#[test]
fn a_bitbucket_api_token_without_its_email_is_said() {
    let server = Server::answering(vec![answer(401, "")]);
    let account = ForgeAccountConfig {
        token: "ATATT3xFfGF0-test".into(),
        ..crate::config::default_bitbucket_account()
    };
    let api = HostingApi::for_account(HostingKind::Bitbucket, &account, &account.token)
        .at(&server.base, &server.base);
    let error = whoami(&api).unwrap_err();
    assert!(error.is_unauthorized(), "{error:?}");
    assert!(error.message.contains("Atlassian Account Email"), "{error}");
}

#[test]
fn an_azure_organization_given_by_its_url_reaches_the_api_by_its_name() {
    let server = Server::answering(vec![
        // The profile refuses a token made for one organization…
        answer(401, r#"{"message":"TF400813: not authorized"}"#),
        // …and the organization says who it is.
        answer(
            200,
            r#"{"authenticatedUser":{"id":"u-1","providerDisplayName":"Ada","properties":{"Account":{"$value":"ada@corp.example"}}}}"#,
        ),
    ]);
    let account = ForgeAccountConfig {
        username: "https://dev.azure.com/contoso/".into(),
        ..crate::config::default_azure_devops_account()
    };
    let api = HostingApi::for_account(HostingKind::AzureDevOps, &account, "pat")
        .at(&server.base, &server.base);
    let user = whoami(&api).unwrap();
    assert_eq!(user.login, "ada@corp.example");
    assert_eq!(
        server.paths(),
        [
            "/_apis/profile/profiles/me?api-version=7.1",
            "/contoso/_apis/connectionData",
        ]
    );
}

#[test]
fn each_service_gets_the_kind_of_credential_it_takes() {
    assert_eq!(
        Credential::for_token(HostingKind::GitHub, "", " ghp_x "),
        bearer("ghp_x")
    );
    assert_eq!(
        Credential::for_token(HostingKind::AzureDevOps, "me", "pat"),
        Credential::Basic {
            user: String::new(),
            password: "pat".into()
        }
    );
    // What Git Credential Manager gives for Azure is a Microsoft Entra token.
    assert_eq!(
        Credential::for_token(HostingKind::AzureDevOpsServer, "", "eyJ0eXAi.x.y"),
        bearer("eyJ0eXAi.x.y")
    );
    // A Bitbucket API token goes with the account's email; an access token alone.
    assert_eq!(
        Credential::for_token(HostingKind::Bitbucket, "ada@example.com", "tok"),
        Credential::Basic {
            user: "ada@example.com".into(),
            password: "tok".into()
        }
    );
    assert_eq!(
        Credential::for_token(HostingKind::Bitbucket, "", "tok"),
        bearer("tok")
    );
    assert_eq!(
        Credential::for_token(HostingKind::BitbucketDataCenter, "ada@example.com", "tok"),
        bearer("tok")
    );
    assert_eq!(
        Credential::for_token(HostingKind::GitLab, "", "  "),
        Credential::Anonymous
    );

    // A credential printed in an error or a log never shows its secret.
    let printed = format!(
        "{:?} {:?}",
        bearer("secret-1"),
        Credential::for_token(HostingKind::Bitbucket, "a@b.c", "secret-2")
    );
    assert!(!printed.contains("secret"), "{printed}");
}

#[test]
fn github_and_github_enterprise_name_the_user_with_a_bearer_token() {
    let server = Server::answering(vec![
        answer(200, r#"{"login":"octocat","name":"The Octocat","id":7}"#),
        answer(200, r#"{"login":"ada","name":null,"id":8}"#),
    ]);
    let user = whoami(&cloud(HostingKind::GitHub, &server, bearer("tok"))).unwrap();
    assert_eq!(
        user,
        HostingUser {
            login: "octocat".into(),
            display_name: "The Octocat".into(),
            id: "7".into()
        }
    );
    assert_eq!(
        user.connected_sentence(HostingKind::GitHub),
        "Connected to GitHub.com as @octocat (The Octocat)"
    );
    let enterprise = HostingApi::new(HostingKind::GitHubEnterprise, &server.base, bearer("tok"));
    let user = whoami(&enterprise).unwrap();
    assert_eq!(
        user.connected_sentence(HostingKind::GitHubEnterprise),
        "Connected to GitHub Enterprise as @ada"
    );

    let requests = server.requests();
    assert_eq!(requests[0][0], "GET /user HTTP/1.1");
    assert_eq!(requests[1][0], "GET /api/v3/user HTTP/1.1");
    for request in &requests {
        assert_eq!(header(request, "authorization"), Some("Bearer tok"));
        assert_eq!(header(request, "x-github-api-version"), Some("2022-11-28"));
        assert_eq!(header(request, "user-agent"), Some("CtrlGit"));
    }
}

#[test]
fn an_older_gitlab_gets_the_token_as_private_token_after_a_401() {
    let server = Server::answering(vec![
        answer(401, r#"{"message":"401 Unauthorized"}"#),
        answer(200, r#"{"username":"ada","name":"Ada","id":3}"#),
    ]);
    let api = HostingApi::new(
        HostingKind::GitLabSelfManaged,
        &server.base,
        bearer("glpat"),
    );
    assert_eq!(whoami(&api).unwrap().login, "ada");
    let requests = server.requests();
    assert_eq!(requests[0][0], "GET /api/v4/user HTTP/1.1");
    assert_eq!(header(&requests[0], "authorization"), Some("Bearer glpat"));
    assert_eq!(header(&requests[1], "private-token"), Some("glpat"));
    assert_eq!(header(&requests[1], "authorization"), None);
}

#[test]
fn bitbucket_cloud_and_data_center_say_who_the_token_is() {
    let server = Server::answering(vec![
        answer(
            200,
            r#"{"username":"ada","display_name":"Ada L","uuid":"{u-1}"}"#,
        ),
        answer(200, "ada.l\n"),
        answer(200, ""),
    ]);
    let api = cloud(
        HostingKind::Bitbucket,
        &server,
        Credential::for_token(HostingKind::Bitbucket, "ada@example.com", "tok"),
    );
    let user = whoami(&api).unwrap();
    assert_eq!((user.login.as_str(), user.id.as_str()), ("ada", "{u-1}"));
    let request = &server.requests()[0];
    assert_eq!(request[0], "GET /user HTTP/1.1");
    assert_eq!(
        header(request, "authorization"),
        Some(format!("Basic {}", to_base64(b"ada@example.com:tok")).as_str())
    );

    let data_center = HostingApi::new(
        HostingKind::BitbucketDataCenter,
        &server.base,
        bearer("tok"),
    );
    assert_eq!(whoami(&data_center).unwrap().login, "ada.l");
    // An anonymous visitor gets no name: the token was not taken.
    let refused = whoami(&data_center).unwrap_err();
    assert!(refused.is_unauthorized(), "{refused:?}");
    assert_eq!(
        server.paths(),
        [
            "/plugins/servlet/applinks/whoami",
            "/plugins/servlet/applinks/whoami"
        ]
    );
}

#[test]
fn azure_reads_the_profile_or_the_organization_a_token_was_made_for() {
    let server = Server::answering(vec![
        answer(
            200,
            r#"{"id":"p-1","displayName":"Ada L","emailAddress":"ada@contoso.com"}"#,
        ),
        // A token for one organization cannot read the profile...
        answer(401, ""),
        // ...but the organization says who it is.
        answer(
            200,
            r#"{"authenticatedUser":{"id":"u-1","providerDisplayName":"Ada L","properties":{"Account":{"$type":"System.String","$value":"ada@contoso.com"}}}}"#,
        ),
        // A public organization answers a token it doesn't take as to an anonymous visitor.
        answer(401, ""),
        answer(
            200,
            r#"{"authenticatedUser":{"descriptor":"System:PublicAccess;aaa"}}"#,
        ),
    ]);
    let api = |org: &str| {
        let mut api = cloud(HostingKind::AzureDevOps, &server, bearer("eyJ.x.y"));
        api.collection = org.to_string();
        api
    };
    let user = whoami(&api("")).unwrap();
    assert_eq!(
        user.connected_sentence(HostingKind::AzureDevOps),
        "Connected to Azure DevOps as ada@contoso.com (Ada L)"
    );
    assert_eq!(whoami(&api("contoso")).unwrap().display_name, "Ada L");
    let anonymous = whoami(&api("public")).unwrap_err();
    assert!(anonymous.is_unauthorized(), "{anonymous:?}");
    assert!(anonymous.message.contains("anonymous visitor"));
    assert_eq!(
        server.paths(),
        [
            "/_apis/profile/profiles/me?api-version=7.1",
            "/_apis/profile/profiles/me?api-version=7.1",
            "/contoso/_apis/connectionData",
            "/_apis/profile/profiles/me?api-version=7.1",
            "/public/_apis/connectionData",
        ]
    );

    // Without an organization, a refused profile says where to put it.
    let server = Server::answering(vec![answer(401, "")]);
    let error = whoami(&cloud(HostingKind::AzureDevOps, &server, bearer("pat"))).unwrap_err();
    assert!(
        error.message.contains("dev.azure.com/<organization>"),
        "{error}"
    );
}

#[test]
fn an_azure_server_is_asked_in_its_collection_with_a_basic_pat() {
    let server = Server::answering(vec![answer(
        200,
        r#"{"authenticatedUser":{"providerDisplayName":"CORP\\ada"}}"#,
    )]);
    let mut api = HostingApi::new(
        HostingKind::AzureDevOpsServer,
        &format!("{}/tfs", server.base),
        Credential::for_token(HostingKind::AzureDevOpsServer, "", "pat"),
    );
    api.collection = "Default Collection".into();
    assert_eq!(whoami(&api).unwrap().display_name, "CORP\\ada");
    let request = &server.requests()[0];
    assert_eq!(
        request[0],
        "GET /tfs/Default%20Collection/_apis/connectionData HTTP/1.1"
    );
    assert_eq!(
        header(request, "authorization"),
        Some(format!("Basic {}", to_base64(b":pat")).as_str())
    );
}

#[test]
fn the_api_version_of_an_azure_server_is_the_one_it_names_or_the_first_it_takes() {
    let out_of_range = r#"{"$id":"1","message":"The requested REST API version of 7.1 is out of range for this server. The latest REST API version this server supports is 5.0.","typeName":"Microsoft.VisualStudio.Services.WebApi.VssVersionOutOfRangeException"}"#;
    let server = Server::answering(vec![
        answer(400, out_of_range),
        answer(200, r#"{"count":0,"value":[]}"#),
        // A server that refuses without naming its version is asked the older ones.
        answer(400, r#"{"message":"bad version"}"#),
        answer(400, r#"{"message":"bad version"}"#),
        answer(200, r#"{"count":0,"value":[]}"#),
        // A wrong collection is said at once, not tried with every version.
        answer(404, ""),
    ]);
    let mut api = HostingApi::new(HostingKind::AzureDevOpsServer, &server.base, bearer("t"));
    api.collection = "DefaultCollection".into();
    assert_eq!(detect_api_version(&api).unwrap(), "5.0");
    assert_eq!(
        server.paths(),
        [
            "/DefaultCollection/_apis/projects?api-version=7.1&$top=1",
            "/DefaultCollection/_apis/projects?api-version=5.0&$top=1",
        ]
    );
    assert_eq!(detect_api_version(&api).unwrap(), "6.0");
    let missing = detect_api_version(&api).unwrap_err();
    assert_eq!(missing.status, Some(404));
    assert!(missing.message.contains("collection"), "{missing}");
}

#[test]
fn the_collections_of_an_azure_server_are_listed_by_name() {
    let server = Server::answering(vec![
        answer(
            200,
            r#"{"count":2,"value":[{"id":"2","name":"Projects"},{"id":"1","name":"DefaultCollection"}]}"#,
        ),
        answer(
            403,
            r#"{"message":"TF50309: You need the View instance-level information permission"}"#,
        ),
    ]);
    let api = HostingApi::new(HostingKind::AzureDevOpsServer, &server.base, bearer("t"));
    assert_eq!(
        list_collections(&api).unwrap(),
        ["DefaultCollection", "Projects"]
    );
    let refused = list_collections(&api).unwrap_err();
    assert!(refused.message.contains("TF50309"), "{refused}");
    assert_eq!(
        server.paths(),
        [
            "/_apis/projectCollections?api-version=1.0",
            "/_apis/projectCollections?api-version=1.0"
        ]
    );
}

#[test]
fn a_refused_or_strange_answer_says_what_to_check() {
    let server = Server::answering(vec![
        answer(401, r#"{"message":"Bad credentials"}"#),
        answer(
            403,
            r#"{"error":{"message":"Your credentials lack one or more required privilege scopes."}}"#,
        ),
        answer(404, ""),
        answer(200, "<html><title>Sign in</title><body></body></html>"),
        answer(200, "not json"),
    ]);
    let api = HostingApi::new(HostingKind::GitHubEnterprise, &server.base, bearer("t"));
    let refused = whoami(&api).unwrap_err();
    assert!(refused.is_unauthorized());
    assert!(
        refused
            .message
            .contains("did not accept the token (HTTP 401)")
    );
    assert!(refused.message.contains("Bad credentials"), "{refused}");

    let api = cloud(HostingKind::Bitbucket, &server, bearer("t"));
    let forbidden = whoami(&api).unwrap_err();
    assert!(forbidden.message.contains("HTTP 403"), "{forbidden}");
    assert!(
        forbidden
            .message
            .contains("lack one or more required privilege scopes")
    );

    let api = HostingApi::new(
        HostingKind::GitLabSelfManaged,
        &server.base,
        Credential::Anonymous,
    );
    // Without a token nothing is asked.
    assert!(whoami(&api).unwrap_err().message.contains("no token"));
    let api = HostingApi::new(HostingKind::GitLabSelfManaged, &server.base, bearer("t"));
    let missing = whoami(&api).unwrap_err();
    assert!(
        missing.message.contains("not found (HTTP 404)"),
        "{missing}"
    );
    let page = whoami(&api).unwrap_err();
    assert!(page.message.contains("web page ('Sign in')"), "{page}");
    let garbled = whoami(&api).unwrap_err();
    assert!(garbled.message.contains("could not be read"), "{garbled}");
}

#[test]
fn testing_an_azure_server_account_finds_its_api_version() {
    let server = Server::answering(vec![
        answer(
            200,
            r#"{"authenticatedUser":{"providerDisplayName":"Ada"}}"#,
        ),
        answer(
            400,
            r#"{"message":"The latest REST API version this server supports is 6.0."}"#,
        ),
        answer(200, r#"{"value":[]}"#),
    ]);
    let account = ForgeAccountConfig {
        host: server.base.clone(),
        kind: Some(HostingKind::AzureDevOpsServer),
        collection: "DefaultCollection".into(),
        ..ForgeAccountConfig::default()
    };
    let (sentence, version) =
        test_account(HostingKind::AzureDevOpsServer, &account, "pat").unwrap();
    assert_eq!(
        sentence,
        "Connected to Azure DevOps Server as Ada (REST API 6.0)"
    );
    assert_eq!(version.as_deref(), Some("6.0"));

    // What is missing is said before anything is sent.
    let no_collection = ForgeAccountConfig {
        collection: String::new(),
        ..account.clone()
    };
    assert!(
        test_account(HostingKind::AzureDevOpsServer, &no_collection, "pat")
            .unwrap_err()
            .contains("collection")
    );
    assert!(
        test_account(HostingKind::AzureDevOpsServer, &account, " ")
            .unwrap_err()
            .contains("token")
    );
    let no_url = ForgeAccountConfig {
        host: String::new(),
        ..account
    };
    assert!(
        test_account(HostingKind::AzureDevOpsServer, &no_url, "pat")
            .unwrap_err()
            .contains("URL")
    );
}

#[test]
fn a_server_is_guessed_from_its_host_name() {
    assert_eq!(
        HostingKind::guess_server("https://gitlab.corp.local"),
        HostingKind::GitLabSelfManaged
    );
    assert_eq!(
        HostingKind::guess_server("github.corp.com"),
        HostingKind::GitHubEnterprise
    );
    assert_eq!(
        HostingKind::guess_server("stash.corp:7990"),
        HostingKind::BitbucketDataCenter
    );
    assert_eq!(
        HostingKind::guess_server("http://tfs.corp:8080/tfs"),
        HostingKind::AzureDevOpsServer
    );
    assert!(HostingKind::AzureDevOps.is_cloud_host("https://dev.azure.com/contoso"));
    assert!(HostingKind::AzureDevOps.is_cloud_host("contoso.visualstudio.com"));
    assert!(!HostingKind::GitHub.is_cloud_host("github.com.attacker.net"));
    for kind in HostingKind::ALL {
        assert_eq!(kind.is_cloud(), !kind.default_host().is_empty());
        assert_eq!(kind.family().family(), kind.family());
    }
}

/// `count` JSON objects made by `make(i)`, as a JSON array.
fn array(count: usize, make: impl Fn(usize) -> String) -> String {
    format!("[{}]", (0..count).map(make).collect::<Vec<_>>().join(","))
}

fn names(listing: &Listing<Namespace>) -> Vec<(NamespaceKind, String, String, usize)> {
    listing
        .items
        .iter()
        .map(|ns| (ns.kind, ns.id.clone(), ns.name.clone(), ns.depth))
        .collect()
}

#[test]
fn a_listing_stops_after_its_last_page_or_at_the_page_limit() {
    let mut asked = 0;
    let listing = read_pages(|page| {
        asked += 1;
        Ok((vec![page], page < 2))
    })
    .unwrap();
    assert_eq!(
        (listing.items, listing.truncated, asked),
        (vec![0, 1, 2], false, 3)
    );

    let endless = read_pages(|page| Ok((vec![page], true))).unwrap();
    assert_eq!(endless.items.len(), MAX_PAGES);
    assert!(endless.truncated);

    // Without a token nothing is asked.
    let api = HostingApi::new(HostingKind::GitHub, "", Credential::Anonymous);
    assert!(
        list_namespaces(&api)
            .unwrap_err()
            .message
            .contains("sign in or paste a token")
    );
}

#[test]
fn github_lists_the_account_and_every_organization_page_by_page() {
    let server = Server::routing(|request| {
        let path = path_of(request);
        if path.ends_with("&page=1") {
            kept_answer(200, &array(100, |i| format!(r#"{{"login":"org-{i:03}"}}"#)))
        } else if path.ends_with("&page=2") {
            kept_answer(200, r#"[{"login":"Acme"}]"#)
        } else {
            kept_answer(200, "[]")
        }
    });
    let api = cloud(HostingKind::GitHub, &server, bearer("t"));
    let listing = list_namespaces(&api).unwrap();
    assert!(!listing.truncated);
    assert_eq!(listing.items.len(), 102);
    assert_eq!(
        names(&listing)[..3],
        [
            (
                NamespaceKind::Mine,
                String::new(),
                "Your repositories".into(),
                0
            ),
            (NamespaceKind::Organization, "Acme".into(), "Acme".into(), 0),
            (
                NamespaceKind::Organization,
                "org-000".into(),
                "org-000".into(),
                0
            ),
        ]
    );
    assert_eq!(
        server.paths(),
        [
            "/user/orgs?per_page=100&page=1",
            "/user/orgs?per_page=100&page=2"
        ]
    );
}

/// The page a request asks for (`page=` from 1, or Azure's `$skip` in pages).
fn page_number(path: &str) -> usize {
    let query = path.split_once('?').map(|(_, q)| q).unwrap_or_default();
    query
        .split('&')
        .find_map(|pair| {
            pair.strip_prefix("page=")
                .and_then(|n| n.parse().ok())
                .or_else(|| {
                    pair.strip_prefix("$skip=")
                        .and_then(|n| n.parse::<usize>().ok())
                        .map(|skip| skip / 100 + 1)
                })
        })
        .unwrap_or(1)
}

/// A server whose listings have `pages` full pages of 100, then `last` items, then nothing.
fn paged_server(pages: usize, last: usize) -> Server {
    Server::routing(move |request| {
        let page = page_number(&path_of(request));
        let count = match page {
            n if n <= pages => 100,
            n if n == pages + 1 => last,
            _ => 0,
        };
        kept_answer(
            200,
            &array(count, |i| {
                let n = (page - 1) * 100 + i;
                format!(
                    r#"{{"id":{n},"login":"org-{n:04}","name":"r{n}","path_with_namespace":"g/r{n}","visibility":"private"}}"#
                )
            }),
        )
    })
}

#[test]
fn a_long_listing_asks_its_pages_a_few_at_a_time_in_one_curl_process_each() {
    // 5 full pages and a sixth of 42: pages 1 and 2 alone, then 3-4, then 5-8, of which the
    // 7th and 8th, past the end, are not looked at.
    let server = paged_server(5, 42);
    let api = cloud(HostingKind::GitHub, &server, bearer("t"));
    let started = curl_processes_started();
    let orgs = list_namespaces(&api).unwrap();
    assert_eq!(curl_processes_started() - started, 4);
    assert!(!orgs.truncated);
    // The account itself, then every organization, each once, in order.
    assert_eq!(orgs.items.len(), 1 + 542);
    let mut logins: Vec<&str> = orgs.items[1..].iter().map(|ns| ns.id.as_str()).collect();
    logins.dedup();
    assert_eq!(logins.len(), 542);
    assert_eq!(logins[0], "org-0000");
    assert_eq!(logins[541], "org-0541");
    let mut pages: Vec<usize> = server.paths().iter().map(|p| page_number(p)).collect();
    pages.sort();
    assert_eq!(pages, (1..=8).collect::<Vec<_>>());
    // Each request signed, as one alone is.
    let server = paged_server(3, 0);
    let api = cloud(HostingKind::GitHub, &server, bearer("secret-t"));
    list_namespaces(&api).unwrap();
    for request in server.requests() {
        assert_eq!(header(&request, "Authorization"), Some("Bearer secret-t"));
        assert_eq!(header(&request, "X-GitHub-Api-Version"), Some("2022-11-28"));
    }

    // A listing that never ends stops at its limit, in 10 processes instead of 50.
    let server = paged_server(1000, 0);
    let api = cloud(HostingKind::GitLabSelfManaged, &server, bearer("t"));
    let group = Namespace {
        kind: NamespaceKind::Group,
        id: "7".into(),
        name: "g".into(),
        depth: 0,
    };
    let started = curl_processes_started();
    let listing = list_repositories(&api, &group).unwrap();
    // The archived ones, asked apart, are the same endless listing: 10 more.
    assert_eq!(curl_processes_started() - started, 20);
    assert!(listing.truncated);
    assert_eq!(listing.items.len(), MAX_PAGES * 100);
    let simple: Vec<String> = server
        .paths()
        .into_iter()
        .filter(|p| !p.contains("archived=true"))
        .collect();
    assert_eq!(simple.len(), MAX_PAGES);
}

#[test]
fn a_page_that_fails_fails_the_listing_but_not_one_past_its_end() {
    // Page 3 of 5 refused: the listing says why.
    let server = Server::routing(|request| {
        let page = page_number(&path_of(request));
        if page == 3 {
            kept_answer(500, r#"{"message":"the database is down"}"#)
        } else {
            kept_answer(
                200,
                &array(100, |i| format!(r#"{{"login":"o{page}-{i}"}}"#)),
            )
        }
    });
    let api = cloud(HostingKind::GitHub, &server, bearer("t"));
    let error = list_namespaces(&api).unwrap_err();
    assert_eq!(error.status, Some(500));
    assert!(
        error.message.contains("the database is down"),
        "{}",
        error.message
    );

    // A page asked past the end, with page 3, that fails is not looked at.
    let server = Server::routing(|request| match page_number(&path_of(request)) {
        page @ (1 | 2) => kept_answer(
            200,
            &array(100, |i| format!(r#"{{"login":"o{page}-{i}"}}"#)),
        ),
        3 => kept_answer(200, r#"[{"login":"last"}]"#),
        _ => kept_answer(500, r#"{"message":"no such page"}"#),
    });
    let api = cloud(HostingKind::GitHub, &server, bearer("t"));
    assert_eq!(list_namespaces(&api).unwrap().items.len(), 1 + 201);
    assert_eq!(server.paths().len(), 4);

    // A server that went away: what curl said of each page.
    let gone = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    let api = HostingApi::new(HostingKind::GitHub, "", bearer("t")).at(&gone, &gone);
    let answers = api.get_json_many(&["a".to_string(), "b".to_string()]);
    assert_eq!(answers.len(), 2);
    for answer in answers {
        let message = answer.unwrap_err().message;
        // "GitHub.com: Failed to connect to 127.0.0.1 port 5911…"
        assert!(message.starts_with("GitHub.com: "), "{message}");
        assert!(message.contains("127.0.0.1"), "{message}");
    }
}

#[test]
fn an_older_gitlab_gets_the_token_of_each_page_it_refused_once_more() {
    // A server that takes the token only as `PRIVATE-TOKEN`.
    let server = Server::routing(|request| {
        if header(request, "PRIVATE-TOKEN") != Some("glpat-old") {
            return kept_answer(401, r#"{"message":"401 Unauthorized"}"#);
        }
        let page = page_number(&path_of(request));
        let count = if page <= 2 { 100 } else { 7 };
        // Page 4, past the end, is asked with page 3.
        kept_answer(
            200,
            &array(count, |i| {
                format!(
                    r#"{{"id":{page}{i:03},"full_path":"g{page}-{i}","full_name":"G {page} {i}"}}"#
                )
            }),
        )
    });
    let api = cloud(HostingKind::GitLab, &server, bearer("glpat-old"));
    let started = curl_processes_started();
    let groups = list_namespaces(&api).unwrap();
    assert_eq!(groups.items.len(), 1 + 207);
    // Pages 1 and 2 alone, each with its second try; pages 3-4 together, then their second
    // try together.
    assert_eq!(curl_processes_started() - started, 6);
    // The second try follows no redirect: the header would go with it.
    assert!(
        server
            .requests()
            .iter()
            .filter(|r| header(r, "PRIVATE-TOKEN").is_some())
            .all(|r| header(r, "Authorization").is_none())
    );
}

#[test]
fn github_repositories_carry_both_urls_and_are_grouped_by_owner() {
    let repo = |owner: &str, name: &str, private: bool, archived: bool| {
        format!(
            r#"{{"name":"{name}","full_name":"{owner}/{name}","owner":{{"login":"{owner}"}},"description":null,
            "clone_url":"https://github.com/{owner}/{name}.git","ssh_url":"git@github.com:{owner}/{name}.git",
            "html_url":"https://github.com/{owner}/{name}","private":{private},"archived":{archived},
            "default_branch":"main","pushed_at":"2026-11-01T10:00:00Z"}}"#
        )
    };
    let server = Server::answering(vec![
        answer(
            200,
            &format!(
                "[{},{},{}]",
                repo("zed", "b", false, false),
                repo("Acme", "zeta", true, false),
                repo("acme", "Alpha", false, true)
            ),
        ),
        answer(200, &format!("[{}]", repo("my org", "x", true, false))),
    ]);
    let api = cloud(HostingKind::GitHub, &server, bearer("t"));
    let mine = Namespace {
        kind: NamespaceKind::Mine,
        id: String::new(),
        name: "Your repositories".into(),
        depth: 0,
    };
    let listing = list_repositories(&api, &mine).unwrap();
    let order: Vec<_> = listing.items.iter().map(|r| r.full_name.as_str()).collect();
    assert_eq!(order, ["acme/Alpha", "Acme/zeta", "zed/b"]);
    let alpha = &listing.items[0];
    assert_eq!(alpha.https_url, "https://github.com/acme/Alpha.git");
    assert_eq!(alpha.ssh_url, "git@github.com:acme/Alpha.git");
    assert_eq!(alpha.description, "");
    assert!(alpha.archived && !alpha.private);
    assert_eq!(alpha.updated_at, "2026-11-01T10:00:00Z");
    assert!(listing.items[1].private);

    let org = Namespace {
        kind: NamespaceKind::Organization,
        id: "my org".into(),
        name: "my org".into(),
        depth: 0,
    };
    assert_eq!(list_repositories(&api, &org).unwrap().items[0].name, "x");
    assert_eq!(
        server.paths(),
        [
            "/user/repos?affiliation=owner,collaborator,organization_member&per_page=100&page=1",
            "/orgs/my%20org/repos?type=all&per_page=100&page=1",
        ]
    );
}

#[test]
fn gitlab_lists_the_groups_a_member_belongs_to_with_subgroups_under_their_parent() {
    // An older server: its short answer has no visibility, so the whole one is read.
    let projects = r#"[{"name":"api","path_with_namespace":"acme/platform/api","namespace":{"full_path":"acme/platform"},
                "http_url_to_repo":"https://gitlab.com/acme/platform/api.git","ssh_url_to_repo":"git@gitlab.com:acme/platform/api.git",
                "web_url":"https://gitlab.com/acme/platform/api","visibility":"public","default_branch":"main",
                "last_activity_at":"2026-11-02T08:00:00Z","archived":false,"description":"The API"},
               {"name":"old","path_with_namespace":"acme/platform/old","archived":true}]"#;
    let server = Server::answering(vec![
        answer(
            200,
            r#"[{"id":12,"full_path":"acme/platform","full_name":"Acme / Platform"},
                {"id":3,"full_path":"zeta","full_name":"Zeta"},
                {"id":7,"full_path":"acme","full_name":"Acme"},
                {"id":13,"full_path":"acme/platform/tools","full_name":"Acme / Platform / Tools"},
                {"id":20,"full_path":"acme-labs","full_name":"Acme Labs"}]"#,
        ),
        answer(200, projects),
        answer(200, projects),
    ]);
    let api = HostingApi::new(HostingKind::GitLabSelfManaged, &server.base, bearer("t"));
    let listing = list_namespaces(&api).unwrap();
    assert_eq!(
        names(&listing),
        [
            (
                NamespaceKind::Mine,
                String::new(),
                "Your projects".into(),
                0
            ),
            (NamespaceKind::Group, "7".into(), "Acme".into(), 0),
            (
                NamespaceKind::Group,
                "12".into(),
                "Acme / Platform".into(),
                1
            ),
            (
                NamespaceKind::Group,
                "13".into(),
                "Acme / Platform / Tools".into(),
                2
            ),
            // After `acme` and its subgroups, though `-` sorts before `/` as text.
            (NamespaceKind::Group, "20".into(), "Acme Labs".into(), 0),
            (NamespaceKind::Group, "3".into(), "Zeta".into(), 0),
        ]
    );
    let platform = listing.items[2].clone();
    let repos = list_repositories(&api, &platform).unwrap().items;
    assert_eq!(repos[0].group, "acme/platform");
    assert_eq!(repos[0].ssh_url, "git@gitlab.com:acme/platform/api.git");
    assert!(!repos[0].private);
    // An answer without the visibility (an older server) is taken for private.
    assert_eq!(repos[1].group, "acme/platform");
    assert!(repos[1].private && repos[1].archived);
    assert_eq!(
        server.paths(),
        [
            "/api/v4/groups?min_access_level=10&all_available=false&per_page=100&page=1",
            "/api/v4/groups/12/projects?include_subgroups=false&order_by=path&sort=asc&simple=true&per_page=100&page=1",
            "/api/v4/groups/12/projects?include_subgroups=false&order_by=path&sort=asc&per_page=100&page=1",
        ]
    );
}

#[test]
fn gitlab_reads_the_short_answer_and_asks_the_archived_projects_apart() {
    // Measured on gitlab.com: the short answer is a fifth of the bytes and a third of the
    // time. It has the visibility but not `archived`.
    let server = Server::answering(vec![
        answer(
            200,
            r#"[{"id":41,"name":"api","path_with_namespace":"me/api","namespace":{"full_path":"me"},
                "http_url_to_repo":"https://gitlab.com/me/api.git","ssh_url_to_repo":"git@gitlab.com:me/api.git",
                "visibility":"private","default_branch":"main"},
               {"id":42,"name":"old","path_with_namespace":"me/old","namespace":{"full_path":"me"},
                "visibility":"public"},
               {"id":43,"name":"site","path_with_namespace":"me/site","namespace":{"full_path":"me"},
                "visibility":"public"}]"#,
        ),
        answer(
            200,
            r#"[{"id":42,"name":"old","path_with_namespace":"me/old"}]"#,
        ),
    ]);
    let api = HostingApi::new(HostingKind::GitLabSelfManaged, &server.base, bearer("t"));
    let mine = Namespace {
        kind: NamespaceKind::Mine,
        id: String::new(),
        name: "Your projects".into(),
        depth: 0,
    };
    let repos = list_repositories(&api, &mine).unwrap().items;
    let seen: Vec<(&str, bool, bool)> = repos
        .iter()
        .map(|r| (r.full_name.as_str(), r.private, r.archived))
        .collect();
    assert_eq!(
        seen,
        [
            ("me/api", true, false),
            ("me/old", false, true),
            ("me/site", false, false)
        ]
    );
    assert_eq!(repos[0].ssh_url, "git@gitlab.com:me/api.git");
    assert_eq!(
        server.paths(),
        [
            "/api/v4/projects?membership=true&order_by=path&sort=asc&simple=true&per_page=100&page=1",
            "/api/v4/projects?membership=true&order_by=path&sort=asc&archived=true&simple=true&per_page=100&page=1",
        ]
    );
}

#[test]
fn bitbucket_cloud_follows_next_pages_only_on_its_own_api() {
    let server = Server::answering_with(|base| {
        vec![
            answer(
                200,
                &format!(
                    r#"{{"values":[{{"workspace":{{"slug":"zeta","name":"Zeta"}}}}],"next":"{base}/user/workspaces?pagelen=100&page=2"}}"#
                ),
            ),
            answer(
                200,
                r#"{"values":[{"workspace":{"slug":"acme","name":"Acme Corp"}}],"next":"https://evil.example/steal?page=3"}"#,
            ),
            answer(
                200,
                r#"{"values":[{"name":"App","full_name":"acme/app","is_private":true,
                    "project":{"key":"PLAT","name":"Platform"},"mainbranch":{"name":"main"},"updated_on":"2026-10-01",
                    "links":{"html":{"href":"https://bitbucket.org/acme/app"},
                             "clone":[{"name":"https","href":"https://ada@bitbucket.org/acme/app.git"},
                                      {"name":"ssh","href":"git@bitbucket.org:acme/app.git"}]}}]}"#,
            ),
        ]
    });
    let api = cloud(HostingKind::Bitbucket, &server, bearer("t"));
    let listing = list_namespaces(&api).unwrap();
    assert_eq!(
        names(&listing),
        [
            (
                NamespaceKind::Workspace,
                "acme".into(),
                "Acme Corp".into(),
                0
            ),
            (NamespaceKind::Workspace, "zeta".into(), "Zeta".into(), 0),
        ]
    );
    let repos = list_repositories(&api, &listing.items[0]).unwrap().items;
    assert_eq!(
        repos[0],
        RemoteRepository {
            name: "App".into(),
            full_name: "acme/app".into(),
            group: "Platform".into(),
            description: String::new(),
            https_url: "https://ada@bitbucket.org/acme/app.git".into(),
            ssh_url: "git@bitbucket.org:acme/app.git".into(),
            web_url: "https://bitbucket.org/acme/app".into(),
            private: true,
            default_branch: "main".into(),
            updated_at: "2026-10-01".into(),
            archived: false,
        }
    );
    // The link to another host was not followed: the token stays with Bitbucket.
    assert_eq!(
        server.paths(),
        [
            "/user/workspaces?pagelen=100",
            "/user/workspaces?pagelen=100&page=2",
            "/repositories/acme?pagelen=100&sort=slug",
        ]
    );
}

#[test]
fn bitbucket_cloud_falls_back_to_the_older_workspace_listing() {
    let server = Server::answering(vec![
        answer(404, r#"{"error":{"message":"Resource not found"}}"#),
        answer(200, r#"{"values":[{"slug":"acme","name":"Acme"}]}"#),
    ]);
    let api = cloud(HostingKind::Bitbucket, &server, bearer("t"));
    assert_eq!(list_namespaces(&api).unwrap().items[0].id, "acme");
    assert_eq!(
        server.paths(),
        [
            "/user/workspaces?pagelen=100",
            "/workspaces?role=member&pagelen=100"
        ]
    );
}

#[test]
fn bitbucket_data_center_lists_personal_repositories_and_projects_page_by_page() {
    let server = Server::answering(vec![
        answer(
            200,
            r#"{"values":[{"key":"PLAT","name":"Platform"}],"isLastPage":false,"nextPageStart":100}"#,
        ),
        answer(
            200,
            r#"{"values":[{"key":"API","name":"Api"}],"isLastPage":true}"#,
        ),
        answer(200, "ada.l"),
        answer(
            200,
            r#"{"values":[{"slug":"svc","name":"Service","project":{"key":"PLAT","name":"Platform"},"public":false,
                "links":{"clone":[{"name":"http","href":"https://git.corp/scm/plat/svc.git"},
                                  {"name":"ssh","href":"ssh://git@git.corp:7999/plat/svc.git"}],
                         "self":[{"href":"https://git.corp/projects/PLAT/repos/svc/browse"}]}}],"isLastPage":true}"#,
        ),
    ]);
    let api = HostingApi::new(HostingKind::BitbucketDataCenter, &server.base, bearer("t"));
    let listing = list_namespaces(&api).unwrap();
    assert_eq!(
        names(&listing),
        [
            (
                NamespaceKind::Project,
                "~ada.l".into(),
                "Personal (ada.l)".into(),
                0
            ),
            (NamespaceKind::Project, "API".into(), "Api (API)".into(), 0),
            (
                NamespaceKind::Project,
                "PLAT".into(),
                "Platform (PLAT)".into(),
                0
            ),
        ]
    );
    let repo = &list_repositories(&api, &listing.items[2]).unwrap().items[0];
    assert_eq!(repo.full_name, "PLAT/svc");
    assert_eq!(repo.https_url, "https://git.corp/scm/plat/svc.git");
    assert_eq!(repo.ssh_url, "ssh://git@git.corp:7999/plat/svc.git");
    assert_eq!(
        repo.web_url,
        "https://git.corp/projects/PLAT/repos/svc/browse"
    );
    assert!(repo.private);
    assert_eq!(
        server.paths(),
        [
            "/rest/api/1.0/projects?limit=100&start=0",
            "/rest/api/1.0/projects?limit=100&start=100",
            "/plugins/servlet/applinks/whoami",
            "/rest/api/1.0/projects/PLAT/repos?limit=100&start=0",
        ]
    );
}

#[test]
fn azure_lists_the_organizations_of_the_profile_and_their_repositories_by_project() {
    let server = Server::answering(vec![
        answer(200, r#"{"id":"member-1","displayName":"Ada"}"#),
        answer(
            200,
            r#"{"count":2,"value":[{"accountName":"zeta"},{"accountName":"Contoso"}]}"#,
        ),
        answer(
            200,
            r#"{"count":2,"value":[
                {"name":"Web","project":{"name":"Shop","visibility":"public"},"defaultBranch":"refs/heads/develop",
                 "remoteUrl":"https://Contoso@dev.azure.com/Contoso/Shop/_git/Web","sshUrl":"git@ssh.dev.azure.com:v3/Contoso/Shop/Web",
                 "webUrl":"https://dev.azure.com/Contoso/Shop/_git/Web","isDisabled":false},
                {"name":"Legacy","project":{"name":"Archive"},"isDisabled":true,"remoteUrl":"https://dev.azure.com/Contoso/Archive/_git/Legacy"}]}"#,
        ),
    ]);
    let api = cloud(HostingKind::AzureDevOps, &server, bearer("eyJ.x"));
    let listing = list_namespaces(&api).unwrap();
    assert_eq!(
        names(&listing),
        [
            (
                NamespaceKind::AzureOrganization,
                "Contoso".into(),
                "Contoso".into(),
                0
            ),
            (
                NamespaceKind::AzureOrganization,
                "zeta".into(),
                "zeta".into(),
                0
            ),
        ]
    );
    let repos = list_repositories(&api, &listing.items[0]).unwrap().items;
    let summary: Vec<_> = repos
        .iter()
        .map(|r| {
            (
                r.group.as_str(),
                r.full_name.as_str(),
                r.default_branch.as_str(),
                r.private,
                r.archived,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("Archive", "Contoso/Archive/Legacy", "", true, true),
            ("Shop", "Contoso/Shop/Web", "develop", false, false),
        ]
    );
    assert_eq!(
        repos[1].ssh_url,
        "git@ssh.dev.azure.com:v3/Contoso/Shop/Web"
    );
    assert_eq!(
        server.paths(),
        [
            "/_apis/profile/profiles/me?api-version=7.1",
            "/_apis/accounts?memberId=member-1&api-version=7.1",
            "/Contoso/_apis/git/repositories?api-version=7.1",
        ]
    );

    // An account set up with its organization asks nothing to list it.
    let mut named = cloud(HostingKind::AzureDevOps, &server, bearer("pat"));
    named.collection = "Contoso".into();
    assert_eq!(list_namespaces(&named).unwrap().items[0].id, "Contoso");
    assert!(server.paths().is_empty());

    // A token for one organization cannot list them, and says what to do.
    let server = Server::answering(vec![answer(401, "")]);
    let error =
        list_namespaces(&cloud(HostingKind::AzureDevOps, &server, bearer("pat"))).unwrap_err();
    assert!(
        error.message.contains("All accessible organizations"),
        "{error}"
    );
}

#[test]
fn an_azure_server_lists_its_collections_and_finds_the_version_its_repositories_need() {
    let server = Server::answering(vec![
        answer(
            200,
            r#"{"value":[{"name":"Archive"},{"name":"defaultcollection"}]}"#,
        ),
        // The account has no version yet: 7.1 is too new for this server...
        answer(
            400,
            r#"{"message":"The requested REST API version of 7.1 is out of range for this server. The latest REST API version this server supports is 5.0."}"#,
        ),
        answer(
            400,
            r#"{"message":"The latest REST API version this server supports is 5.0."}"#,
        ),
        answer(200, r#"{"value":[]}"#),
        answer(
            200,
            r#"{"value":[{"name":"Tools","project":{"name":"Infra"},"remoteUrl":"http://tfs.corp:8080/tfs/DefaultCollection/Infra/_git/Tools"}]}"#,
        ),
    ]);
    let mut api = HostingApi::new(
        HostingKind::AzureDevOpsServer,
        &format!("{}/tfs", server.base),
        bearer("t"),
    );
    api.collection = "DefaultCollection".into();
    let listing = list_namespaces(&api).unwrap();
    assert_eq!(
        names(&listing),
        [
            (
                NamespaceKind::Collection,
                "DefaultCollection".into(),
                "DefaultCollection".into(),
                0
            ),
            (
                NamespaceKind::Collection,
                "Archive".into(),
                "Archive".into(),
                0
            ),
        ]
    );
    let repos = list_repositories(&api, &listing.items[0]).unwrap().items;
    assert_eq!(repos[0].full_name, "DefaultCollection/Infra/Tools");
    // No SSH on this server: the repository is cloned over HTTPS only.
    assert_eq!(repos[0].ssh_url, "");
    assert_eq!(
        server.paths(),
        [
            "/tfs/_apis/projectCollections?api-version=1.0",
            "/tfs/DefaultCollection/_apis/git/repositories?api-version=7.1",
            "/tfs/DefaultCollection/_apis/projects?api-version=7.1&$top=1",
            "/tfs/DefaultCollection/_apis/projects?api-version=5.0&$top=1",
            "/tfs/DefaultCollection/_apis/git/repositories?api-version=5.0",
        ]
    );
}

#[test]
fn several_requests_in_one_curl_process_give_each_answer_in_the_order_asked() {
    let server = Server::routing(|request| match path_of(request).as_str() {
        "/empty" => kept_answer(204, ""),
        "/missing" => kept_answer(404, r#"{"message":"Not Found"}"#),
        path => kept_answer(200, &format!(r#"{{"path":"{path}"}}"#)),
    });
    let urls: Vec<String> = ["/a", "/missing", "/b", "/empty", "/c", "/d"]
        .iter()
        .map(|path| format!("{}{path}", server.base))
        .collect();
    let never = std::sync::atomic::AtomicBool::new(false);
    let started = curl_processes_started();
    let answers = crate::forge::curl_get_many(&urls, &[("X-Test", "yes")], true, 10, &never);
    assert_eq!(curl_processes_started() - started, 1);
    let seen: Vec<(String, u16, String)> = answers
        .into_iter()
        .map(|answer| {
            let (body, status, url) = answer.unwrap();
            (String::from_utf8(body).unwrap(), status, url)
        })
        .collect();
    let expected: Vec<(String, u16, String)> = urls
        .iter()
        .map(|url| {
            let path = url.trim_start_matches(&server.base);
            match path {
                "/empty" => (String::new(), 204, url.clone()),
                "/missing" => (r#"{"message":"Not Found"}"#.to_string(), 404, url.clone()),
                _ => (format!(r#"{{"path":"{path}"}}"#), 200, url.clone()),
            }
        })
        .collect();
    assert_eq!(seen, expected);
    let requests = server.requests();
    assert_eq!(requests.len(), urls.len());
    assert!(requests.iter().all(|r| header(r, "X-Test") == Some("yes")));
}

#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn account_connect__only_bitbucket_and_azure_devops_are_preview() {
    let preview: Vec<HostingKind> = HostingKind::ALL
        .into_iter()
        .filter(|kind| kind.is_preview())
        .collect();
    assert_eq!(
        preview,
        [
            HostingKind::Bitbucket,
            HostingKind::BitbucketDataCenter,
            HostingKind::AzureDevOps,
            HostingKind::AzureDevOpsServer,
        ],
        "GitHub and GitLab were tried with real accounts (0.33 phase 7)"
    );
    for kind in HostingKind::ALL {
        let note = kind.preview_note();
        if kind.is_preview() {
            assert!(note.starts_with("Preview: "), "{note}");
            assert!(
                note.contains(&format!("a real {} account", kind.label())),
                "{note}"
            );
        } else {
            assert!(note.is_empty(), "{kind:?}: {note}");
        }
    }
}
