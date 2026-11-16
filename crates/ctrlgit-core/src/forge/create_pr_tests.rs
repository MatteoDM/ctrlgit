//! Creating pull requests on every service, against a server on 127.0.0.1
//! ([`crate::test_http`]): no request leaves the machine.

use super::*;
use crate::hosting::{Credential, HostingApi, HostingKind};
use crate::test_http::{Server, answer, header};
use serde_json::Value;

fn info(provider: ForgeProvider, host: &str, project_path: &str) -> ForgeRemoteInfo {
    ForgeRemoteInfo {
        provider,
        host: host.to_string(),
        project_path: project_path.to_string(),
        remote_name: "origin".to_string(),
    }
}

fn request(head: &str, base: &str) -> NewPullRequest {
    NewPullRequest {
        title: "Add login".to_string(),
        body: "Lets people sign in.".to_string(),
        head: head.to_string(),
        base: base.to_string(),
        draft: false,
        head_repo: String::new(),
    }
}

fn draft(mut request: NewPullRequest) -> NewPullRequest {
    request.draft = true;
    request
}

fn from_fork(mut request: NewPullRequest, repo: &str) -> NewPullRequest {
    request.head_repo = repo.to_string();
    request
}

fn token(kind: HostingKind, server: &str, token: &str) -> PullRequestAccess {
    PullRequestAccess::new(
        HostingApi::new(kind, server, Credential::for_token(kind, "", token)),
        false,
    )
}

/// What each request asked: its request line and its JSON body (`Null` for none).
fn asked(server: &Server) -> Vec<(String, Value)> {
    server
        .requests_with_bodies()
        .into_iter()
        .map(|(lines, body)| {
            (
                lines[0].clone(),
                serde_json::from_str(&body).unwrap_or(Value::Null),
            )
        })
        .collect()
}

fn created(number: u64, url: &str, draft: bool, already_open: bool) -> CreatedPullRequest {
    CreatedPullRequest {
        number,
        url: url.to_string(),
        draft,
        already_open,
    }
}

#[test]
fn every_remote_names_its_service_in_the_cloud_or_on_a_server() {
    let kind = |provider, host: &str| hosting_kind(&info(provider, host, "a/b"));
    assert_eq!(
        kind(ForgeProvider::GitHub, "github.com"),
        HostingKind::GitHub
    );
    assert_eq!(
        kind(ForgeProvider::GitHub, "git.corp"),
        HostingKind::GitHubEnterprise
    );
    assert_eq!(
        kind(ForgeProvider::GitLab, "gitlab.com"),
        HostingKind::GitLab
    );
    assert_eq!(
        kind(ForgeProvider::GitLab, "git.corp/gitlab"),
        HostingKind::GitLabSelfManaged
    );
    assert_eq!(
        kind(ForgeProvider::AzureDevOps, "dev.azure.com"),
        HostingKind::AzureDevOps
    );
    assert_eq!(
        kind(ForgeProvider::AzureDevOps, "org.visualstudio.com"),
        HostingKind::AzureDevOps
    );
    assert_eq!(
        kind(ForgeProvider::AzureDevOps, "tfs.corp:8080"),
        HostingKind::AzureDevOpsServer
    );
    assert_eq!(
        kind(ForgeProvider::Bitbucket, "bitbucket.org"),
        HostingKind::Bitbucket
    );
    assert_eq!(
        kind(ForgeProvider::BitbucketDataCenter, "git.corp"),
        HostingKind::BitbucketDataCenter
    );
}

#[test]
fn github_enterprise_creates_a_pull_request_and_a_draft() {
    let server = Server::answering_with(|base| {
        vec![
            answer(
                201,
                &format!(r#"{{"number":12,"html_url":"{base}/o/r/pull/12","draft":false}}"#),
            ),
            answer(
                201,
                &format!(r#"{{"number":13,"html_url":"{base}/o/r/pull/13","draft":true}}"#),
            ),
        ]
    });
    let repo = info(ForgeProvider::GitHub, &server.base, "o/r");
    let access = token(HostingKind::GitHubEnterprise, &server.base, "ghp_t");
    let pr = create_pull_request(&access, &repo, &request("feature", "main")).unwrap();
    assert_eq!(
        pr,
        created(12, &format!("{}/o/r/pull/12", server.base), false, false)
    );
    let pr = create_pull_request(&access, &repo, &draft(request("feature", "main"))).unwrap();
    assert!(pr.draft && pr.number == 13);
    let requests = server.requests_with_bodies();
    assert_eq!(
        header(&requests[0].0, "Authorization"),
        Some("Bearer ghp_t")
    );
    assert_eq!(
        header(&requests[0].0, "Content-Type"),
        Some("application/json")
    );
    let sent: Vec<(String, Value)> = requests
        .into_iter()
        .map(|(lines, body)| (lines[0].clone(), serde_json::from_str(&body).unwrap()))
        .collect();
    assert_eq!(
        sent,
        [
            (
                "POST /api/v3/repos/o/r/pulls HTTP/1.1".to_string(),
                serde_json::json!({"title":"Add login","body":"Lets people sign in.","head":"feature","base":"main"})
            ),
            (
                "POST /api/v3/repos/o/r/pulls HTTP/1.1".to_string(),
                serde_json::json!({"title":"Add login","body":"Lets people sign in.","head":"feature","base":"main","draft":true})
            ),
        ]
    );
}

#[test]
fn github_names_a_forks_branch_with_its_owner_and_returns_the_one_already_open() {
    let server = Server::answering(vec![
        answer(
            422,
            r#"{"message":"Validation Failed","errors":[{"resource":"PullRequest","code":"custom","message":"A pull request already exists for ada:feature."}]}"#,
        ),
        answer(
            200,
            r#"[{"number":9,"html_url":"https://github.com/o/r/pull/9","draft":true}]"#,
        ),
    ]);
    let api = HostingApi::new(
        HostingKind::GitHub,
        "github.com",
        Credential::Bearer("t".into()),
    )
    .at(&server.base, &server.base);
    let repo = info(ForgeProvider::GitHub, "github.com", "o/r");
    let pr = create_pull_request(
        &PullRequestAccess::new(api, true),
        &repo,
        &from_fork(request("feature", "main"), "ada/r"),
    )
    .unwrap();
    assert_eq!(pr, created(9, "https://github.com/o/r/pull/9", true, true));
    let sent = asked(&server);
    assert_eq!(sent[0].0, "POST /repos/o/r/pulls HTTP/1.1");
    assert_eq!(sent[0].1["head"], "ada:feature");
    assert_eq!(
        sent[1].0,
        "GET /repos/o/r/pulls?state=open&head=ada%3Afeature&base=main HTTP/1.1"
    );
}

#[test]
fn github_says_which_branch_is_missing_and_what_the_token_lacks() {
    let server = Server::answering(vec![
        answer(
            422,
            r#"{"message":"Validation Failed","errors":[{"resource":"PullRequest","field":"head","code":"invalid"}]}"#,
        ),
        answer(
            422,
            r#"{"message":"Validation Failed","errors":[{"resource":"PullRequest","field":"base","code":"invalid"}]}"#,
        ),
        answer(
            422,
            r#"{"message":"Validation Failed","errors":[{"resource":"PullRequest","code":"custom","message":"No commits between main and feature"}]}"#,
        ),
        answer(401, r#"{"message":"Bad credentials"}"#),
        answer(
            403,
            r#"{"message":"Resource not accessible by personal access token"}"#,
        ),
        answer(404, r#"{"message":"Not Found"}"#),
        answer(200, "<html><title>Sign in</title><body></body></html>"),
        answer(
            422,
            r#"{"message":"Validation Failed","errors":[{"resource":"PullRequest","code":"custom","message":"Draft pull requests are not supported in this repository."}]}"#,
        ),
    ]);
    let repo = info(ForgeProvider::GitHub, &server.base, "o/r");
    let access = token(HostingKind::GitHubEnterprise, &server.base, "t");
    let create = || create_pull_request(&access, &repo, &request("feature", "main"));
    assert_eq!(
        create(),
        Err(CreatePullRequestError::BranchNotOnServer(
            "GitHub Enterprise: the branch 'feature' is not on the server. Publish it first."
                .into()
        ))
    );
    assert!(
        matches!(create(), Err(CreatePullRequestError::BranchNotOnServer(m)) if m.contains("'main'"))
    );
    assert_eq!(
        create(),
        Err(CreatePullRequestError::NothingToPropose(
            "GitHub Enterprise: 'feature' has no commits that 'main' lacks: there is nothing to propose."
                .into()
        ))
    );
    let error = create().unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::NeedsAccount(m) if m.contains("HTTP 401") && m.contains("Settings")),
        "{error:?}"
    );
    let error = create().unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::NoPermission(m) if m.contains("'repo' scope") && m.contains("Pull requests: Read and write")),
        "{error:?}"
    );
    let error = create().unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::Failed(m) if m.contains("HTTP 404") && m.contains("can't see the repository")),
        "{error:?}"
    );
    let error = create().unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::Failed(m) if m.contains("web page")),
        "{error:?}"
    );
    assert_eq!(
        create(),
        Err(CreatePullRequestError::Failed(
            "GitHub Enterprise: Validation Failed; Draft pull requests are not supported in this repository. (HTTP 422)".into()
        ))
    );
}

#[test]
fn nothing_is_sent_without_a_token_or_with_the_same_branch_on_both_sides() {
    let server = Server::answering(Vec::new());
    let repo = info(ForgeProvider::GitHub, &server.base, "o/r");
    let anonymous = token(HostingKind::GitHubEnterprise, &server.base, "");
    let error = create_pull_request(&anonymous, &repo, &request("feature", "main")).unwrap_err();
    let server_name = server.base.trim_start_matches("http://");
    assert_eq!(
        error,
        CreatePullRequestError::NeedsAccount(format!(
            "GitHub Enterprise: creating a pull request needs an account. Add one for {server_name} in Settings → Cloud & Forge Integrations."
        ))
    );
    let access = token(HostingKind::GitHubEnterprise, &server.base, "t");
    let error = create_pull_request(&access, &repo, &request("main", " main ")).unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::NothingToPropose(m) if m.contains("into itself")),
        "{error:?}"
    );
    let mut untitled = request("feature", "main");
    untitled.title = "  ".into();
    assert!(matches!(
        create_pull_request(&access, &repo, &untitled),
        Err(CreatePullRequestError::Failed(_))
    ));
    assert!(server.requests().is_empty(), "nothing went to the server");
}

#[test]
fn gitlab_under_a_path_checks_the_tokens_scopes_then_creates_a_draft_merge_request() {
    let server = Server::answering_with(|base| {
        vec![
            answer(
                200,
                r#"{"id":4,"name":"CtrlGit","scopes":["api","read_repository"]}"#,
            ),
            answer(
                201,
                &format!(
                    r#"{{"iid":5,"web_url":"{base}/gitlab/g/p/-/merge_requests/5","draft":true}}"#
                ),
            ),
        ]
    });
    let host = format!("{}/gitlab", server.base);
    let repo = info(ForgeProvider::GitLab, &host, "g/p");
    let access = token(HostingKind::GitLabSelfManaged, &host, "glpat");
    let pr = create_pull_request(&access, &repo, &draft(request("feature/x", "main"))).unwrap();
    assert_eq!(
        pr,
        created(
            5,
            &format!("{}/gitlab/g/p/-/merge_requests/5", server.base),
            true,
            false
        )
    );
    let sent = asked(&server);
    assert_eq!(
        sent[0].0,
        "GET /gitlab/api/v4/personal_access_tokens/self HTTP/1.1"
    );
    assert_eq!(
        sent[1],
        (
            "POST /gitlab/api/v4/projects/g%2Fp/merge_requests HTTP/1.1".to_string(),
            serde_json::json!({
                "source_branch": "feature/x",
                "target_branch": "main",
                "title": "Draft: Add login",
                "description": "Lets people sign in."
            })
        )
    );
}

#[test]
fn gitlab_says_before_sending_that_a_token_without_api_cannot_create() {
    let server = Server::answering(vec![answer(
        200,
        r#"{"id":4,"scopes":["read_api","read_repository","write_repository"]}"#,
    )]);
    let repo = info(ForgeProvider::GitLab, &server.base, "g/p");
    let access = token(HostingKind::GitLabSelfManaged, &server.base, "glpat");
    let error = create_pull_request(&access, &repo, &request("feature", "main")).unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::NoPermission(m)
            if m.contains("read_api, read_repository, write_repository") && m.contains("'api'")),
        "{error:?}"
    );
    assert_eq!(server.paths(), ["/api/v4/personal_access_tokens/self"]);

    // Git Credential Manager's token never has `api`: said without asking the server.
    let server = Server::answering(Vec::new());
    let repo = info(ForgeProvider::GitLab, &server.base, "g/p");
    let mut access = token(HostingKind::GitLabSelfManaged, &server.base, "oauth");
    access.credential_manager = true;
    let error = known_problem(&access).unwrap();
    assert!(
        matches!(&error, CreatePullRequestError::NoPermission(m) if m.contains("Git Credential Manager") && m.contains("'api' scope")),
        "{error:?}"
    );
    assert!(create_pull_request(&access, &repo, &request("feature", "main")).is_err());
    assert!(server.requests().is_empty());
}

#[test]
fn gitlab_from_a_fork_creates_on_the_fork_naming_the_target_project() {
    let server = Server::answering(vec![
        // An older server without the token endpoint: nothing known, the creation goes on.
        answer(404, r#"{"message":"404 Not Found"}"#),
        answer(200, r#"{"id":77,"path_with_namespace":"g/p"}"#),
        answer(
            201,
            r#"{"iid":3,"web_url":"https://gitlab.com/g/p/-/merge_requests/3","work_in_progress":false}"#,
        ),
    ]);
    let api = HostingApi::new(
        HostingKind::GitLab,
        "gitlab.com",
        Credential::Bearer("t".into()),
    )
    .at(&server.base, &format!("{}/api/v4", server.base));
    let repo = info(ForgeProvider::GitLab, "gitlab.com", "g/p");
    let pr = create_pull_request(
        &PullRequestAccess::new(api, false),
        &repo,
        &from_fork(request("feature", "main"), "ada/p"),
    )
    .unwrap();
    assert_eq!(
        pr,
        created(3, "https://gitlab.com/g/p/-/merge_requests/3", false, false)
    );
    let sent = asked(&server);
    assert_eq!(sent[1].0, "GET /api/v4/projects/g%2Fp HTTP/1.1");
    assert_eq!(
        sent[2].0,
        "POST /api/v4/projects/ada%2Fp/merge_requests HTTP/1.1"
    );
    assert_eq!(sent[2].1["target_project_id"], 77);
}

/// From a fork, the merge request already open is looked up in the target project, where its
/// `!12` is numbered, and in a list only the one from this fork counts (review 2026-11-16, M3).
#[test]
fn gitlab_from_a_fork_finds_its_own_merge_request_already_open() {
    let server = Server::answering(vec![
        answer(404, r#"{"message":"404 Not Found"}"#),
        answer(200, r#"{"id":77,"path_with_namespace":"g/p"}"#),
        answer(
            409,
            r#"{"message":["Another open merge request already exists for this source branch: !12"]}"#,
        ),
        answer(
            200,
            r#"{"iid":12,"web_url":"https://gitlab.com/g/p/-/merge_requests/12","draft":false}"#,
        ),
        // Without a number: the list, with another fork's merge request first.
        answer(404, r#"{"message":"404 Not Found"}"#),
        answer(200, r#"{"id":77,"path_with_namespace":"g/p"}"#),
        answer(409, r#"{"message":["Merge request already exists"]}"#),
        answer(200, r#"{"id":5,"path_with_namespace":"ada/p"}"#),
        answer(
            200,
            r#"[{"iid":3,"source_project_id":9,"target_project_id":77,"web_url":"https://gitlab.com/g/p/-/merge_requests/3"},{"iid":4,"source_project_id":5,"target_project_id":77,"web_url":"https://gitlab.com/g/p/-/merge_requests/4"}]"#,
        ),
    ]);
    let api = HostingApi::new(
        HostingKind::GitLab,
        "gitlab.com",
        Credential::Bearer("t".into()),
    )
    .at(&server.base, &format!("{}/api/v4", server.base));
    let access = PullRequestAccess::new(api, false);
    let repo = info(ForgeProvider::GitLab, "gitlab.com", "g/p");
    let fork = from_fork(request("patch-1", "main"), "ada/p");
    let pr = create_pull_request(&access, &repo, &fork).unwrap();
    assert_eq!(
        pr,
        created(
            12,
            "https://gitlab.com/g/p/-/merge_requests/12",
            false,
            true
        )
    );
    let paths = server.paths();
    assert_eq!(paths[3], "/api/v4/projects/g%2Fp/merge_requests/12");
    let pr = create_pull_request(&access, &repo, &fork).unwrap();
    assert_eq!(
        pr,
        created(4, "https://gitlab.com/g/p/-/merge_requests/4", false, true),
        "another fork's merge request of the same branch name"
    );
}

#[test]
fn gitlab_returns_the_merge_request_already_open_and_names_a_missing_branch() {
    let server = Server::answering(vec![
        answer(200, r#"{"scopes":["api"]}"#),
        answer(
            409,
            r#"{"message":["Another open merge request already exists for this source branch: !12"]}"#,
        ),
        answer(
            200,
            r#"{"iid":12,"web_url":"https://git.corp/g/p/-/merge_requests/12","draft":false}"#,
        ),
        answer(200, r#"{"scopes":["api"]}"#),
        answer(
            400,
            r#"{"message":["Source branch \"feature\" does not exist"]}"#,
        ),
        answer(200, r#"{"scopes":["api"]}"#),
        answer(
            422,
            r#"{"message":["You can't use same project/branch for source and target"]}"#,
        ),
    ]);
    let repo = info(ForgeProvider::GitLab, &server.base, "g/p");
    let access = token(HostingKind::GitLabSelfManaged, &server.base, "t");
    let pr = create_pull_request(&access, &repo, &request("feature", "main")).unwrap();
    assert_eq!(
        pr,
        created(12, "https://git.corp/g/p/-/merge_requests/12", false, true)
    );
    assert_eq!(
        create_pull_request(&access, &repo, &request("feature", "main")),
        Err(CreatePullRequestError::BranchNotOnServer(
            "GitLab Self-Managed: the branch 'feature' is not on the server. Publish it first."
                .into()
        ))
    );
    assert!(matches!(
        create_pull_request(&access, &repo, &request("feature", "main")),
        Err(CreatePullRequestError::NothingToPropose(_))
    ));
    let paths = server.paths();
    assert_eq!(paths[2], "/api/v4/projects/g%2Fp/merge_requests/12");
}

#[test]
fn azure_devops_server_creates_a_draft_and_returns_the_one_already_open() {
    let server = Server::answering(vec![
        answer(
            201,
            r#"{"pullRequestId":41,"isDraft":true,"url":"https://api.example/41"}"#,
        ),
        answer(
            409,
            r#"{"message":"TF401179: An active pull request for the source and target branch already exists.","typeKey":"GitPullRequestExistsException"}"#,
        ),
        answer(
            200,
            r#"{"value":[{"pullRequestId":40,"isDraft":false}],"count":1}"#,
        ),
        answer(
            400,
            r#"{"message":"TF401398: The pull request cannot be activated because the source and/or the target branch no longer exists, or the requested refs are not branches"}"#,
        ),
        answer(203, "<html><title>Sign In</title></html>"),
    ]);
    let repo = info(
        ForgeProvider::AzureDevOps,
        &server.base,
        "tfs/Coll/Proj/_git/Repo",
    );
    let access = token(HostingKind::AzureDevOpsServer, &server.base, "pat");
    let web = format!("{}/tfs/Coll/Proj/_git/Repo/pullrequest", server.base);
    let pr = create_pull_request(&access, &repo, &draft(request("feature", "main"))).unwrap();
    assert_eq!(pr, created(41, &format!("{web}/41"), true, false));
    let pr = create_pull_request(&access, &repo, &request("feature", "main")).unwrap();
    assert_eq!(pr, created(40, &format!("{web}/40"), false, true));
    let error = create_pull_request(&access, &repo, &request("feature", "main")).unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::BranchNotOnServer(m) if m.contains("'feature' or 'main'")),
        "{error:?}"
    );
    assert!(matches!(
        create_pull_request(&access, &repo, &request("feature", "main")),
        Err(CreatePullRequestError::NeedsAccount(_))
    ));
    let mut long = request("feature", "main");
    long.body = "x".repeat(AZURE_DESCRIPTION_LIMIT + 1);
    let error = create_pull_request(&access, &repo, &long).unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::Failed(m) if m.contains("4001 characters")),
        "{error:?}"
    );
    let requests = server.requests_with_bodies();
    assert_eq!(requests.len(), 5, "the long description was not sent");
    assert_eq!(
        header(&requests[0].0, "Authorization"),
        Some("Basic OnBhdA==")
    );
    let sent: Vec<(String, Value)> = requests
        .into_iter()
        .map(|(lines, body)| {
            (
                lines[0].clone(),
                serde_json::from_str(&body).unwrap_or(Value::Null),
            )
        })
        .collect();
    assert_eq!(
        sent[0],
        (
            "POST /tfs/Coll/Proj/_apis/git/repositories/Repo/pullrequests?api-version=6.0 HTTP/1.1"
                .to_string(),
            serde_json::json!({
                "sourceRefName": "refs/heads/feature",
                "targetRefName": "refs/heads/main",
                "title": "Add login",
                "description": "Lets people sign in.",
                "isDraft": true
            })
        )
    );
    assert_eq!(
        sent[2].0,
        "GET /tfs/Coll/Proj/_apis/git/repositories/Repo/pullrequests?searchCriteria.sourceRefName=refs%2Fheads%2Ffeature&searchCriteria.targetRefName=refs%2Fheads%2Fmain&searchCriteria.status=active&api-version=6.0 HTTP/1.1"
    );
}

#[test]
fn azure_devops_in_the_cloud_creates_in_the_organizations_project_and_not_from_a_fork() {
    let server = Server::answering(vec![answer(201, r#"{"pullRequestId":7,"isDraft":false}"#)]);
    let api = HostingApi::new(
        HostingKind::AzureDevOps,
        "dev.azure.com/org",
        Credential::Bearer("eyJ.token".into()),
    )
    .at(&server.base, &server.base);
    let access = PullRequestAccess::new(api, true);
    let repo = info(
        ForgeProvider::AzureDevOps,
        "dev.azure.com",
        "org/proj/_git/repo",
    );
    let pr = create_pull_request(&access, &repo, &request("feature", "main")).unwrap();
    assert_eq!(
        pr,
        created(
            7,
            &format!("{}/org/proj/_git/repo/pullrequest/7", server.base),
            false,
            false
        )
    );
    let error = create_pull_request(
        &access,
        &repo,
        &from_fork(request("feature", "main"), "org/proj/_git/fork"),
    )
    .unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::Failed(m) if m.contains("from a fork")),
        "{error:?}"
    );
    let requests = server.requests();
    assert_eq!(
        requests[0][0],
        "POST /org/proj/_apis/git/repositories/repo/pullrequests?api-version=6.0 HTTP/1.1"
    );
    assert_eq!(
        header(&requests[0], "Authorization"),
        Some("Bearer eyJ.token")
    );
    assert_eq!(requests.len(), 1);
}

const CLOUD_PR: &str = r#"{"id":21,"title":"Add login","state":"OPEN","draft":true,
    "source":{"branch":{"name":"feature"},"repository":{"full_name":"ada/app-fork"},"commit":{"hash":"0123456789ab"}},
    "destination":{"branch":{"name":"main"},"repository":{"full_name":"acme/app"}},
    "links":{"html":{"href":"https://bitbucket.org/acme/app/pull-requests/21"}}}"#;

fn bitbucket_cloud(server: &Server) -> PullRequestAccess {
    PullRequestAccess::new(
        HostingApi::new(
            HostingKind::Bitbucket,
            "bitbucket.org",
            Credential::Basic {
                user: "ada@example.invalid".into(),
                password: "ATATT-t".into(),
            },
        )
        .at(&server.base, &server.base),
        false,
    )
}

#[test]
fn bitbucket_cloud_looks_for_the_open_one_then_creates_a_draft_from_a_fork() {
    let server = Server::answering(vec![
        answer(200, r#"{"values":[],"pagelen":50}"#),
        answer(201, CLOUD_PR),
        // The same branches again: the open one is found and nothing is created.
        answer(200, &format!(r#"{{"values":[{CLOUD_PR}]}}"#)),
    ]);
    let access = bitbucket_cloud(&server);
    let repo = info(ForgeProvider::Bitbucket, "bitbucket.org", "acme/app");
    let wanted = draft(from_fork(request("feature", "main"), "ada/app-fork"));
    let pr = create_pull_request(&access, &repo, &wanted).unwrap();
    let page = "https://bitbucket.org/acme/app/pull-requests/21";
    assert_eq!(pr, created(21, page, true, false));
    let pr = create_pull_request(&access, &repo, &wanted).unwrap();
    assert_eq!(pr, created(21, page, true, true));
    let requests = server.requests_with_bodies();
    assert_eq!(
        header(&requests[0].0, "Authorization"),
        Some("Basic YWRhQGV4YW1wbGUuaW52YWxpZDpBVEFUVC10")
    );
    let sent: Vec<(String, Value)> = requests
        .into_iter()
        .map(|(lines, body)| {
            (
                lines[0].clone(),
                serde_json::from_str(&body).unwrap_or(Value::Null),
            )
        })
        .collect();
    assert_eq!(
        sent[0].0,
        "GET /repositories/acme/app/pullrequests?state=OPEN&pagelen=50&q=source.branch.name%3D%22feature%22%20AND%20destination.branch.name%3D%22main%22 HTTP/1.1"
    );
    assert_eq!(
        sent[1],
        (
            "POST /repositories/acme/app/pullrequests HTTP/1.1".to_string(),
            serde_json::json!({
                "title": "Add login",
                "description": "Lets people sign in.",
                "source": {"branch": {"name": "feature"}, "repository": {"full_name": "ada/app-fork"}},
                "destination": {"branch": {"name": "main"}},
                "draft": true
            })
        )
    );
    assert_eq!(sent.len(), 3);
}

#[test]
fn bitbucket_cloud_says_what_it_refused() {
    let server = Server::answering(vec![
        answer(200, r#"{"values":[]}"#),
        answer(
            400,
            r#"{"type":"error","error":{"message":"There are no changes to be pulled"}}"#,
        ),
        answer(200, r#"{"values":[]}"#),
        answer(
            400,
            r#"{"type":"error","error":{"message":"Bad request","fields":{"source":["Branch not found: feature"]}}}"#,
        ),
        // A token that may not list pull requests: the creation tells what it lacks.
        answer(403, r#"{"type":"error","error":{"message":"Forbidden"}}"#),
        answer(
            403,
            r#"{"type":"error","error":{"message":"Your credentials lack one or more required privilege scopes."}}"#,
        ),
        answer(
            401,
            r#"{"type":"error","error":{"message":"Unauthorized"}}"#,
        ),
    ]);
    let access = bitbucket_cloud(&server);
    let repo = info(ForgeProvider::Bitbucket, "bitbucket.org", "acme/app");
    let create = || create_pull_request(&access, &repo, &request("feature", "main"));
    assert!(matches!(
        create(),
        Err(CreatePullRequestError::NothingToPropose(m)) if m.contains("no commits")
    ));
    assert_eq!(
        create(),
        Err(CreatePullRequestError::BranchNotOnServer(
            "Bitbucket.org: the branch 'feature' is not on the server. Publish it first.".into()
        ))
    );
    let error = create().unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::NoPermission(m) if m.contains("write:pullrequest:bitbucket") && m.contains("privilege scopes")),
        "{error:?}"
    );
    let error = create().unwrap_err();
    assert!(
        matches!(&error, CreatePullRequestError::NeedsAccount(m) if m.contains("HTTP 401")),
        "{error:?}"
    );
    assert_eq!(server.requests().len(), 7);
}

const DC_PR: &str = r#"{"id":8,"title":"Add login","state":"OPEN","draft":false,
    "fromRef":{"id":"refs/heads/feature","displayId":"feature","repository":{"slug":"app","project":{"key":"PROJ"}}},
    "toRef":{"id":"refs/heads/main","displayId":"main","repository":{"slug":"app","project":{"key":"PROJ"}}},
    "links":{"self":[{"href":"https://git.corp/bitbucket/projects/PROJ/repos/app/pull-requests/8"}]}}"#;

#[test]
fn bitbucket_data_center_under_a_path_creates_and_returns_the_duplicate() {
    let server = Server::answering(vec![
        answer(201, DC_PR),
        // The duplicate named in the error.
        answer(
            409,
            &format!(
                r#"{{"errors":[{{"context":null,"message":"Only one pull request may be open for a given source and target branch","exceptionName":"com.atlassian.bitbucket.pull.DuplicatePullRequestException","existingPullRequest":{DC_PR}}}]}}"#
            ),
        ),
        // A version that names no duplicate: the open pull requests into the target are read.
        answer(
            409,
            r#"{"errors":[{"message":"Only one pull request may be open for a given source and target branch","exceptionName":"com.atlassian.bitbucket.pull.DuplicatePullRequestException"}]}"#,
        ),
        answer(
            200,
            &format!(r#"{{"values":[{DC_PR}],"isLastPage":true,"start":0}}"#),
        ),
    ]);
    let host = format!("{}/bitbucket", server.base);
    let repo = info(ForgeProvider::BitbucketDataCenter, &host, "PROJ/app");
    let access = token(HostingKind::BitbucketDataCenter, &host, "BBDC-t");
    let page = "https://git.corp/bitbucket/projects/PROJ/repos/app/pull-requests/8";
    let pr = create_pull_request(&access, &repo, &draft(request("feature", "main"))).unwrap();
    assert_eq!(
        pr,
        created(8, page, false, false),
        "an older server made it ready"
    );
    let pr = create_pull_request(&access, &repo, &request("feature", "main")).unwrap();
    assert_eq!(pr, created(8, page, false, true));
    let pr = create_pull_request(&access, &repo, &request("feature", "main")).unwrap();
    assert_eq!(pr, created(8, page, false, true));
    let requests = server.requests_with_bodies();
    assert_eq!(
        header(&requests[0].0, "Authorization"),
        Some("Bearer BBDC-t")
    );
    let sent: Vec<(String, Value)> = requests
        .into_iter()
        .map(|(lines, body)| {
            (
                lines[0].clone(),
                serde_json::from_str(&body).unwrap_or(Value::Null),
            )
        })
        .collect();
    let repository = serde_json::json!({"slug": "app", "project": {"key": "PROJ"}});
    assert_eq!(
        sent[0],
        (
            "POST /bitbucket/rest/api/1.0/projects/PROJ/repos/app/pull-requests HTTP/1.1"
                .to_string(),
            serde_json::json!({
                "title": "Add login",
                "description": "Lets people sign in.",
                "fromRef": {"id": "refs/heads/feature", "repository": repository},
                "toRef": {"id": "refs/heads/main", "repository": repository},
                "draft": true
            })
        )
    );
    assert_eq!(
        sent[3].0,
        "GET /bitbucket/rest/api/1.0/projects/PROJ/repos/app/pull-requests?state=OPEN&direction=INCOMING&at=refs%2Fheads%2Fmain&limit=50 HTTP/1.1"
    );
}

#[test]
fn bitbucket_data_center_says_what_it_refused_and_takes_a_personal_fork() {
    let server = Server::answering(vec![
        answer(
            409,
            r#"{"errors":[{"message":"There are no changes","exceptionName":"com.atlassian.bitbucket.pull.EmptyPullRequestException"}]}"#,
        ),
        answer(
            404,
            r#"{"errors":[{"message":"Repository \"app\" of project \"PROJ\" has no branch \"refs/heads/feature\"","exceptionName":"com.atlassian.bitbucket.repository.NoSuchBranchException"}]}"#,
        ),
        answer(
            401,
            r#"{"errors":[{"message":"Authentication failed. Please check your credentials and try again.","exceptionName":"com.atlassian.bitbucket.auth.IncorrectPasswordAuthenticationException"}]}"#,
        ),
        answer(201, DC_PR),
    ]);
    let repo = info(ForgeProvider::BitbucketDataCenter, &server.base, "PROJ/app");
    let access = token(HostingKind::BitbucketDataCenter, &server.base, "t");
    let create = |request: NewPullRequest| create_pull_request(&access, &repo, &request);
    assert!(matches!(
        create(request("feature", "main")),
        Err(CreatePullRequestError::NothingToPropose(_))
    ));
    assert_eq!(
        create(request("feature", "main")),
        Err(CreatePullRequestError::BranchNotOnServer(
            "Bitbucket Data Center: the branch 'feature' is not on the server. Publish it first."
                .into()
        ))
    );
    assert!(matches!(
        create(request("feature", "main")),
        Err(CreatePullRequestError::NeedsAccount(_))
    ));
    create(from_fork(request("feature", "main"), "~ada/app")).unwrap();
    let sent = asked(&server);
    assert_eq!(
        sent[3].1["fromRef"]["repository"],
        serde_json::json!({"slug": "app", "project": {"key": "~ada"}})
    );
}

#[test]
fn error_answers_are_read_for_every_message_they_carry() {
    let read = |body: &str| messages(body.as_bytes());
    assert_eq!(
        read(r#"{"message":"Validation Failed","errors":[{"message":"A"},{"code":"x"}]}"#),
        ["Validation Failed", "A"]
    );
    assert_eq!(read(r#"{"message":["one","two"]}"#), ["one", "two"]);
    assert_eq!(
        read(r#"{"error":{"message":"Bad","fields":{"source":["Branch not found"]}}}"#),
        ["Bad", "Branch not found"]
    );
    assert_eq!(
        read(r#"{"error":"insufficient_scope"}"#),
        ["insufficient_scope"]
    );
    assert!(read("<html></html>").is_empty());
    assert_eq!(gitlab_title("Add login", true), "Draft: Add login");
    assert_eq!(gitlab_title("[Draft] Add login", true), "[Draft] Add login");
    assert_eq!(gitlab_title("Add login", false), "Add login");
    assert_eq!(origin("https://dev.azure.com/org"), "https://dev.azure.com");
    assert_eq!(origin("http://127.0.0.1:9"), "http://127.0.0.1:9");
}
