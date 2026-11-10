//! The REST clients against a server on 127.0.0.1 ([`crate::test_http`]): no request leaves
//! the machine.

use super::*;
use crate::test_http::{Server, answer, header};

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
