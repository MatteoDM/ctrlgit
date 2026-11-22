//! CI status against a server on 127.0.0.1 ([`crate::test_http`]): no request leaves the
//! machine.

use super::*;
use crate::test_http::{Server, answer, header};

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn repo(provider: ForgeProvider, server: &Server, project_path: &str) -> ForgeRemoteInfo {
    ForgeRemoteInfo {
        provider,
        host: server.base.clone(),
        project_path: project_path.to_string(),
        remote_name: "origin".to_string(),
    }
}

fn read(info: &ForgeRemoteInfo, token: Option<&str>) -> Result<CiStatus, CiError> {
    read_ci_status(info, SHA, token, &AtomicBool::new(false))
}

fn check(name: &str, state: CiState, detail: &str) -> CiCheck {
    CiCheck {
        name: name.to_string(),
        state,
        detail: detail.to_string(),
    }
}

#[test]
fn github_joins_the_check_runs_and_the_statuses_and_opens_the_failed_run() {
    let server = Server::answering_with(|base| {
        vec![
            answer(
                200,
                &format!(
                    r#"{{"total_count":3,"check_runs":[
                    {{"name":"build","status":"completed","conclusion":"success","html_url":"{base}/o/r/runs/1"}},
                    {{"name":"test","status":"completed","conclusion":"timed_out","html_url":"{base}/o/r/runs/2"}},
                    {{"name":"lint","status":"in_progress","conclusion":null,"html_url":"{base}/o/r/runs/3"}}]}}"#
                ),
            ),
            answer(
                200,
                r#"{"state":"success","statuses":[{"context":"ci/jenkins","state":"success","description":"Build #9 passed","target_url":"https://jenkins.example.com/9"}]}"#,
            ),
        ]
    });
    let info = repo(ForgeProvider::GitHub, &server, "o/r");
    let status = read(&info, Some(" tok ")).unwrap();
    assert_eq!(status.state, Some(CiState::Failure));
    assert_eq!(
        status.checks,
        [
            check("build", CiState::Success, "success"),
            check("test", CiState::Failure, "timed out"),
            check("lint", CiState::Pending, "in progress"),
            check("ci/jenkins", CiState::Success, "Build #9 passed"),
        ]
    );
    assert_eq!(
        status.url.as_deref(),
        Some(&*format!("{}/o/r/runs/2", server.base))
    );
    assert_eq!(status.summary(), "1 of 4 checks failed");
    assert!(!status.is_final(), "a check still runs: read again");
    let requests = server.requests();
    let paths: Vec<_> = requests.iter().map(|r| r[0].as_str()).collect();
    assert_eq!(
        paths,
        [
            format!("GET /api/v3/repos/o/r/commits/{SHA}/check-runs?per_page=100 HTTP/1.1"),
            format!("GET /api/v3/repos/o/r/commits/{SHA}/status?per_page=100 HTTP/1.1"),
        ]
    );
    for request in &requests {
        assert_eq!(header(request, "Authorization"), Some("Bearer tok"));
        assert_eq!(header(request, "User-Agent"), Some("CtrlGit"));
    }
}

#[test]
fn github_opens_the_commits_checks_when_no_failed_check_is_on_the_server() {
    let server = Server::answering(vec![
        answer(
            200,
            r#"{"total_count":1,"check_runs":[{"name":"build","status":"completed","conclusion":"failure","html_url":"https://ci.example.com/1"}]}"#,
        ),
        answer(200, r#"{"state":"pending","statuses":[]}"#),
        answer(200, r#"{"total_count":0,"check_runs":[]}"#),
        answer(200, r#"{"state":"pending","statuses":[]}"#),
    ]);
    let info = repo(ForgeProvider::GitHub, &server, "o/r");
    let status = read(&info, None).unwrap();
    assert_eq!(status.state, Some(CiState::Failure));
    assert_eq!(
        status.url.as_deref(),
        Some(&*format!("{}/o/r/commit/{SHA}/checks", server.base)),
        "a page another server chose is not opened"
    );
    // An empty combined status says "pending": without statuses it is no check at all.
    let none = read(&info, None).unwrap();
    assert_eq!(none.state, None);
    assert!(none.checks.is_empty());
    assert_eq!(none.summary(), "No CI checks for this commit");
    for request in server.requests() {
        assert_eq!(header(&request, "Authorization"), None);
    }
}

#[test]
fn github_without_a_token_says_a_private_repository_needs_an_account() {
    let server = Server::answering(vec![answer(404, r#"{"message":"Not Found"}"#)]);
    let info = repo(ForgeProvider::GitHub, &server, "o/private");
    let error = read(&info, None).unwrap_err();
    assert!(matches!(error, CiError::NeedsAccount(_)), "{error:?}");
    assert!(
        error
            .message()
            .contains("Settings → Cloud & Forge Integrations"),
        "{error:?}"
    );
    assert_eq!(server.requests().len(), 1, "no second request");
}

#[test]
fn github_stops_at_a_rate_limit_and_says_an_account_raises_it() {
    let server = Server::answering(vec![
        answer(
            403,
            r#"{"message":"API rate limit exceeded for 1.2.3.4. (But here's the good news: Authenticated requests get a higher rate limit.)"}"#,
        ),
        answer(
            429,
            r#"{"message":"You have exceeded a secondary rate limit."}"#,
        ),
    ]);
    let info = repo(ForgeProvider::GitHub, &server, "o/r");
    let error = read(&info, None).unwrap_err();
    assert!(matches!(error, CiError::RateLimited(_)), "{error:?}");
    assert!(error.message().contains("raises the limit"), "{error:?}");
    let error = read(&info, Some("tok")).unwrap_err();
    assert!(matches!(error, CiError::RateLimited(_)), "{error:?}");
    assert!(!error.message().contains("raises the limit"), "{error:?}");
    assert_eq!(
        server.requests().len(),
        2,
        "one request each, then it stops"
    );
}

#[test]
fn github_drops_a_refused_token_and_reads_a_public_repository_without_it() {
    let server = Server::answering(vec![
        answer(401, r#"{"message":"Bad credentials"}"#),
        answer(
            200,
            r#"{"total_count":1,"check_runs":[{"name":"ci","status":"completed","conclusion":"success"}]}"#,
        ),
        answer(200, r#"{"state":"pending","statuses":[]}"#),
    ]);
    let info = repo(ForgeProvider::GitHub, &server, "o/r");
    let status = read(&info, Some("old")).unwrap();
    assert_eq!(status.state, Some(CiState::Success));
    assert!(status.is_final());
    let tokens: Vec<_> = server
        .requests()
        .iter()
        .map(|r| header(r, "Authorization").map(str::to_string))
        .collect();
    assert_eq!(tokens, [Some("Bearer old".to_string()), None, None]);
}

#[test]
fn github_reads_the_statuses_when_the_token_may_not_read_check_runs() {
    let server = Server::answering(vec![
        answer(
            403,
            r#"{"message":"Resource not accessible by personal access token"}"#,
        ),
        answer(
            200,
            r#"{"state":"pending","statuses":[{"context":"deploy","state":"pending","description":null,"target_url":null}]}"#,
        ),
        answer(403, r#"{"message":"Resource not accessible"}"#),
        answer(500, r#"{"message":"boom"}"#),
    ]);
    let info = repo(ForgeProvider::GitHub, &server, "o/r");
    let status = read(&info, Some("fine-grained")).unwrap();
    assert_eq!(status.state, Some(CiState::Pending));
    assert_eq!(status.checks, [check("deploy", CiState::Pending, "")]);
    assert_eq!(
        status.url.as_deref(),
        Some(&*format!("{}/o/r/commit/{SHA}", server.base))
    );
    // Both refused: the first reason.
    let error = read(&info, Some("fine-grained")).unwrap_err();
    assert!(matches!(error, CiError::Failed(_)), "{error:?}");
    assert!(error.message().contains("403"), "{error:?}");
}

#[test]
fn gitlab_shows_the_latest_pipeline_of_each_ref() {
    let server = Server::answering_with(|base| {
        vec![
            answer(
                200,
                &format!(
                    r#"[{{"id":7,"status":"failed","ref":"main","source":"push","web_url":"{base}/g/p/-/pipelines/7"}},
                   {{"id":9,"status":"success","ref":"main","source":"push","web_url":"{base}/g/p/-/pipelines/9"}},
                   {{"id":8,"status":"running","ref":"refs/merge-requests/3/head","source":"merge_request_event","web_url":"{base}/g/p/-/pipelines/8"}}]"#
                ),
            ),
            // No trigger job in either.
            answer(200, "[]"),
            answer(200, "[]"),
        ]
    });
    let info = repo(ForgeProvider::GitLab, &server, "g/p");
    let status = read(&info, Some("glpat")).unwrap();
    assert_eq!(
        status.state,
        Some(CiState::Pending),
        "the failed run was retried"
    );
    assert_eq!(
        status.checks,
        [
            check("Pipeline #9 (main)", CiState::Success, "success, push"),
            check(
                "Pipeline #8 (refs/merge-requests/3/head)",
                CiState::Pending,
                "running, merge request event"
            ),
        ]
    );
    assert_eq!(
        status.url.as_deref(),
        Some(&*format!("{}/g/p/-/pipelines/8", server.base))
    );
    let request = &server.requests()[0];
    assert_eq!(
        request[0],
        format!(
            "GET /api/v4/projects/g%2Fp/pipelines?sha={SHA}&per_page=20&order_by=id&sort=desc HTTP/1.1"
        )
    );
    assert_eq!(header(request, "Authorization"), Some("Bearer glpat"));
}

#[test]
fn gitlab_tries_a_private_token_then_nothing_and_says_what_is_missing() {
    let server = Server::answering(vec![
        // Refused as Bearer and as PRIVATE-TOKEN: a public project still answers.
        answer(401, "{}"),
        answer(401, "{}"),
        answer(
            200,
            r#"[{"id":1,"status":"manual","ref":"main","source":"push","web_url":"https://elsewhere.example/1"}]"#,
        ),
        // Its trigger jobs, asked as the pipelines were: without the token.
        answer(200, "[]"),
        // No token and missing: private.
        answer(404, r#"{"message":"404 Project Not Found"}"#),
        answer(429, "Retry later"),
    ]);
    let info = repo(ForgeProvider::GitLab, &server, "g/p");
    let status = read(&info, Some("old")).unwrap();
    assert_eq!(status.state, Some(CiState::Neutral));
    assert!(status.is_final());
    assert_eq!(
        status.url.as_deref(),
        Some(&*format!("{}/g/p/-/commit/{SHA}/pipelines", server.base)),
        "the pipeline page another server named is not opened"
    );
    let error = read(&info, None).unwrap_err();
    assert!(matches!(error, CiError::NeedsAccount(_)), "{error:?}");
    let error = read(&info, None).unwrap_err();
    assert!(matches!(error, CiError::RateLimited(_)), "{error:?}");
    let sent: Vec<_> = server
        .requests()
        .iter()
        .map(|r| {
            (
                header(r, "Authorization").is_some(),
                header(r, "PRIVATE-TOKEN").is_some(),
            )
        })
        .collect();
    assert_eq!(
        sent,
        [
            (true, false),
            (false, true),
            (false, false),
            (false, false),
            (false, false),
            (false, false)
        ]
    );
}

/// A GitLab pipeline's trigger jobs start pipelines of their own (a child pipeline, another
/// project's), which `pipelines?sha=` does not list and which run on their own: the parent may
/// pass while one still runs, or fails. They are read from the parent's trigger jobs, as the
/// pipelines were signed; a server that can't list them leaves the parent alone.
#[test]
fn gitlab_reads_the_pipelines_a_trigger_job_started() {
    let server = Server::answering_with(|base| {
        let pipelines = format!(
            r#"[{{"id":9,"status":"success","ref":"main","source":"push","web_url":"{base}/g/p/-/pipelines/9"}}]"#
        );
        let bridges = |child: &str| {
            format!(
                r#"[{{"name":"deploy","status":"success","web_url":"{base}/g/p/-/jobs/50","downstream_pipeline":{{"id":12,"status":"{child}","web_url":"{base}/g/p/-/pipelines/12"}}}},
                   {{"name":"docs","status":"manual","web_url":"{base}/g/p/-/jobs/51","downstream_pipeline":null}}]"#
            )
        };
        vec![
            answer(200, &pipelines),
            answer(200, &bridges("running")),
            answer(200, &pipelines),
            answer(200, &bridges("failed")),
            answer(200, &pipelines),
            answer(404, r#"{"message":"404 Not Found"}"#),
        ]
    });
    let info = repo(ForgeProvider::GitLab, &server, "g/p");

    let status = read(&info, Some("glpat")).unwrap();
    assert_eq!(
        status.checks,
        [
            check("Pipeline #9 (main)", CiState::Success, "success, push"),
            check(
                "Pipeline #12 (deploy)",
                CiState::Pending,
                "running, started by #9"
            ),
            check("docs", CiState::Neutral, "manual, started by #9"),
        ]
    );
    assert_eq!(status.state, Some(CiState::Pending), "the child still runs");
    assert_eq!(
        status.url.as_deref(),
        Some(&*format!("{}/g/p/-/pipelines/12", server.base))
    );
    let requests = server.requests();
    assert_eq!(
        requests[1][0],
        "GET /api/v4/projects/g%2Fp/pipelines/9/bridges?per_page=100 HTTP/1.1"
    );
    assert_eq!(header(&requests[1], "Authorization"), Some("Bearer glpat"));

    let status = read(&info, Some("glpat")).unwrap();
    assert_eq!(
        status.state,
        Some(CiState::Failure),
        "the parent passed, its child failed"
    );

    let status = read(&info, Some("glpat")).unwrap();
    assert_eq!(status.state, Some(CiState::Success), "no trigger jobs read");
    assert_eq!(status.checks.len(), 1);
}

/// The trigger jobs' edge cases: a trigger job run again counts by its latest run; a pipeline
/// stopped at a manual job before its trigger job is finished, not running; the trigger jobs
/// are asked with the PRIVATE-TOKEN that answered, without following a redirect; a rate limit
/// on them stops as one on the pipelines does, a server failure fails the read.
#[test]
fn gitlab_trigger_jobs_run_again_held_by_a_manual_job_or_refused() {
    let server = Server::answering_with(|base| {
        let pipeline = |status: &str| {
            format!(
                r#"[{{"id":9,"status":"{status}","ref":"main","source":"push","web_url":"{base}/g/p/-/pipelines/9"}}]"#
            )
        };
        vec![
            // Retried: the old child failed, the new one passed.
            answer(200, &pipeline("success")),
            answer(
                200,
                r#"[{"id":60,"name":"deploy","status":"success","downstream_pipeline":{"id":14,"status":"success"}},
                    {"id":50,"name":"deploy","status":"success","downstream_pipeline":{"id":12,"status":"failed"}}]"#,
            ),
            // Held at a manual job: the trigger job after it never started its pipeline.
            answer(200, &pipeline("manual")),
            answer(
                200,
                r#"[{"id":70,"name":"deploy","status":"created","downstream_pipeline":null}]"#,
            ),
            // Bearer refused, PRIVATE-TOKEN answers: the trigger jobs are asked with it.
            answer(401, "{}"),
            answer(200, &pipeline("success")),
            answer(200, "[]"),
            // A rate limit on the trigger jobs; a server failure.
            answer(200, &pipeline("success")),
            answer(429, "Retry later"),
            answer(200, &pipeline("success")),
            answer(502, "Bad gateway"),
        ]
    });
    let info = repo(ForgeProvider::GitLab, &server, "g/p");

    let status = read(&info, Some("glpat")).unwrap();
    assert_eq!(status.state, Some(CiState::Success), "{:?}", status.checks);
    assert_eq!(status.checks[1].name, "Pipeline #14 (deploy)");
    assert_eq!(status.checks.len(), 2);

    let status = read(&info, Some("glpat")).unwrap();
    assert_eq!(
        status.state,
        Some(CiState::Neutral),
        "held, not running: {:?}",
        status.checks
    );
    assert!(status.is_final());

    read(&info, Some("old")).unwrap();
    let requests = server.requests();
    let bridges = requests.last().unwrap();
    assert!(bridges[0].contains("/pipelines/9/bridges"), "{bridges:?}");
    assert_eq!(header(bridges, "PRIVATE-TOKEN"), Some("old"));
    assert_eq!(header(bridges, "Authorization"), None);

    let error = read(&info, Some("glpat")).unwrap_err();
    assert!(matches!(error, CiError::RateLimited(_)), "{error:?}");
    let error = read(&info, Some("glpat")).unwrap_err();
    assert!(matches!(error, CiError::Failed(_)), "{error:?}");
}

#[test]
fn azure_devops_reads_the_commit_statuses() {
    let server = Server::answering(vec![
        answer(
            200,
            r#"{"count":2,"value":[
                {"state":"succeeded","description":"Build 12 succeeded","context":{"name":"build","genre":"continuous-integration"},"targetUrl":"https://ci.example/12"},
                {"state":"error","description":"Policy","context":{"name":"policy"}}]}"#,
        ),
        answer(401, ""),
    ]);
    let info = repo(ForgeProvider::AzureDevOps, &server, "org/proj/_git/repo");
    let status = read(&info, Some("pat")).unwrap();
    assert_eq!(status.state, Some(CiState::Failure));
    assert_eq!(
        status.checks,
        [
            check(
                "continuous-integration/build",
                CiState::Success,
                "Build 12 succeeded"
            ),
            check("policy", CiState::Failure, "Policy"),
        ]
    );
    assert_eq!(
        status.url.as_deref(),
        Some(&*format!("{}/org/proj/_git/repo/commit/{SHA}", server.base))
    );
    let error = read(&info, None).unwrap_err();
    assert!(matches!(error, CiError::NeedsAccount(_)), "{error:?}");
    let requests = server.requests();
    assert_eq!(
        requests[0][0],
        format!(
            "GET /org/proj/_apis/git/repositories/repo/commits/{SHA}/statuses?latestOnly=true&api-version=6.0 HTTP/1.1"
        )
    );
    assert_eq!(
        header(&requests[0], "Authorization"),
        Some("Basic OnBhdA==")
    );
}

/// Bitbucket's API at the test's server: Cloud's 2.0 API and web pages, Data Center's server.
fn bitbucket(kind: HostingKind, server: &Server, credential: Credential) -> CiAccess {
    CiAccess::Bitbucket(HostingApi::new(kind, "", credential).at(&server.base, &server.base))
}

fn read_with(
    provider: ForgeProvider,
    project_path: &str,
    access: &CiAccess,
) -> Result<CiStatus, CiError> {
    let info = ForgeRemoteInfo {
        provider,
        host: "unused.invalid".to_string(),
        project_path: project_path.to_string(),
        remote_name: "origin".to_string(),
    };
    read_ci_status_with(&info, SHA, access, &AtomicBool::new(false))
}

fn api_token() -> Credential {
    Credential::Basic {
        user: "ada@example.invalid".to_string(),
        password: "t".to_string(),
    }
}

#[test]
fn bitbucket_cloud_reads_the_commit_statuses_page_by_page_and_opens_the_failed_pipeline() {
    let server = Server::answering_with(|base| {
        vec![
            answer(
                200,
                &format!(
                    r#"{{"pagelen":2,"values":[
                    {{"type":"build","key":"pipelines-1","name":"Pipeline #12 for main","state":"SUCCESSFUL","url":"{base}/acme/app/pipelines/results/12","description":"Successful in 41s"}},
                    {{"type":"build","key":"tests","name":"","state":"FAILED","url":"{base}/acme/app/pipelines/results/13"}}],
                    "next":"{base}/repositories/acme/app/commit/{SHA}/statuses?pagelen=2&page=2"}}"#
                ),
            ),
            answer(
                200,
                r#"{"values":[
                    {"key":"deploy","name":"Deploy","state":"INPROGRESS","url":"https://ci.example/9"},
                    {"key":"lint","name":"Lint","state":"STOPPED"}],
                    "next":"https://evil.example/steal?page=3"}"#,
            ),
        ]
    });
    let access = bitbucket(HostingKind::Bitbucket, &server, api_token());
    let status = read_with(ForgeProvider::Bitbucket, "acme/app", &access).unwrap();
    assert_eq!(status.state, Some(CiState::Failure));
    assert_eq!(
        status.checks,
        [
            check(
                "Pipeline #12 for main",
                CiState::Success,
                "Successful in 41s"
            ),
            check("tests", CiState::Failure, ""),
            check("Deploy", CiState::Pending, ""),
            check("Lint", CiState::Failure, "stopped"),
        ]
    );
    assert_eq!(
        status.url.as_deref(),
        Some(&*format!("{}/acme/app/pipelines/results/13", server.base))
    );
    assert!(!status.truncated);
    assert!(!status.is_final(), "the deploy still runs");
    let requests = server.requests();
    let paths: Vec<_> = requests.iter().map(|r| r[0].as_str()).collect();
    // The link to another host is not followed: the token stays with Bitbucket.
    assert_eq!(
        paths,
        [
            format!("GET /repositories/acme/app/commit/{SHA}/statuses?pagelen=100 HTTP/1.1"),
            format!("GET /repositories/acme/app/commit/{SHA}/statuses?pagelen=2&page=2 HTTP/1.1"),
        ]
    );
    for request in &requests {
        // An API token goes with its account's email.
        assert_eq!(
            header(request, "Authorization"),
            Some("Basic YWRhQGV4YW1wbGUuaW52YWxpZDp0")
        );
        assert_eq!(header(request, "User-Agent"), Some("CtrlGit"));
    }
}

#[test]
fn bitbucket_cloud_without_statuses_has_no_mark_and_opens_the_commit() {
    let server = Server::answering(vec![
        answer(200, r#"{"pagelen":100,"values":[],"page":1,"size":0}"#),
        answer(
            200,
            r#"{"values":[{"key":"k","state":"SUCCESSFUL","url":"https://jenkins.example/1"}]}"#,
        ),
    ]);
    let access = bitbucket(
        HostingKind::Bitbucket,
        &server,
        Credential::Bearer("oauth".into()),
    );
    let none = read_with(ForgeProvider::Bitbucket, "acme/app", &access).unwrap();
    assert_eq!(none.state, None);
    assert!(none.checks.is_empty());
    assert_eq!(none.summary(), "No CI checks for this commit");
    let passed = read_with(ForgeProvider::Bitbucket, "acme/app", &access).unwrap();
    assert_eq!(passed.state, Some(CiState::Success));
    assert!(passed.is_final());
    assert_eq!(
        passed.url.as_deref(),
        Some(&*format!("{}/acme/app/commits/{SHA}", server.base)),
        "a page another server chose is not opened"
    );
    for request in server.requests() {
        assert_eq!(header(&request, "Authorization"), Some("Bearer oauth"));
    }
}

#[test]
fn bitbucket_answers_that_are_not_statuses_say_what_to_do() {
    let server = Server::answering(vec![
        // A refused token is dropped, and the repository is private: an account is needed.
        answer(401, r#"{"type":"error","error":{"message":"Unauthorized"}}"#),
        answer(404, r#"{"type":"error","error":{"message":"Repository not found"}}"#),
        // Without a token, missing: private.
        answer(404, r#"{"type":"error","error":{"message":"Repository not found"}}"#),
        // Bitbucket Cloud's rate limit.
        answer(429, r#"{"type":"error","error":{"message":"Rate limit for this resource has been exceeded"}}"#),
        // A token without the permission.
        answer(403, r#"{"type":"error","error":{"message":"Your credentials lack one or more required privilege scopes."}}"#),
        // A sign-in page instead of data.
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 53\r\nConnection: close\r\n\r\n<html><head><title>Log in</title></head><body></body>".to_string(),
        // Something that is not JSON.
        answer(200, "{not json"),
    ]);
    let signed = bitbucket(HostingKind::Bitbucket, &server, api_token());
    let anonymous = bitbucket(HostingKind::Bitbucket, &server, Credential::Anonymous);
    let read = |access: &CiAccess| read_with(ForgeProvider::Bitbucket, "acme/app", access);

    let error = read(&signed).unwrap_err();
    assert!(matches!(error, CiError::NeedsAccount(_)), "{error:?}");
    assert!(
        error.message().contains("account for 127.0.0.1")
            && error.message().contains("check its token"),
        "{error:?}"
    );
    let error = read(&anonymous).unwrap_err();
    assert!(matches!(error, CiError::NeedsAccount(_)), "{error:?}");
    assert!(
        error
            .message()
            .contains("This Bitbucket repository is private or needs a sign-in"),
        "{error:?}"
    );
    let error = read(&anonymous).unwrap_err();
    assert!(matches!(error, CiError::RateLimited(_)), "{error:?}");
    assert!(error.message().contains("raises the limit"), "{error:?}");
    let error = read(&signed).unwrap_err();
    assert!(matches!(error, CiError::Failed(_)), "{error:?}");
    assert!(error.message().contains("403"), "{error:?}");
    let error = read(&signed).unwrap_err();
    assert!(matches!(error, CiError::NeedsAccount(_)), "{error:?}");
    let error = read(&signed).unwrap_err();
    assert!(
        matches!(&error, CiError::Failed(m) if m.contains("Could not read Bitbucket's build statuses")),
        "{error:?}"
    );
    let tokens: Vec<_> = server
        .requests()
        .iter()
        .map(|r| header(r, "Authorization").is_some())
        .collect();
    assert_eq!(tokens, [true, false, false, false, true, true, true]);

    // A project path that names no repository is said before any request.
    let error = read_with(ForgeProvider::Bitbucket, "app", &signed).unwrap_err();
    assert!(
        error.message().contains("does not name a repository"),
        "{error:?}"
    );
}

#[test]
fn bitbucket_data_center_reads_the_build_statuses_from_start_until_the_last_page() {
    let server = Server::answering_with(|base| {
        vec![
            answer(
                200,
                r#"{"size":2,"limit":2,"isLastPage":false,"start":0,"nextPageStart":2,"values":[
                    {"state":"SUCCESSFUL","key":"PLAN-1","name":"PLAN-1-42","url":"https://bamboo.corp/browse/PLAN-1-42","description":"Changes by Ada","dateAdded":1794700000000},
                    {"state":"FAILED","key":"jenkins-app","name":"app #7","url":"https://jenkins.corp/job/app/7/"}]}"#,
            ),
            answer(
                200,
                &format!(
                    r#"{{"size":2,"isLastPage":true,"start":2,"values":[
                    {{"state":"CANCELLED","key":"nightly","name":"Nightly"}},
                    {{"state":"UNKNOWN","key":"scan","name":"Scan","url":"{base}/plugins/servlet/scan/1"}}]}}"#
                ),
            ),
        ]
    });
    let access = bitbucket(
        HostingKind::BitbucketDataCenter,
        &server,
        Credential::Bearer("http-token".into()),
    );
    let status = read_with(ForgeProvider::BitbucketDataCenter, "PROJ/app", &access).unwrap();
    assert_eq!(status.state, Some(CiState::Failure));
    assert_eq!(
        status.checks,
        [
            check("PLAN-1-42", CiState::Success, "Changes by Ada"),
            check("app #7", CiState::Failure, ""),
            check("Nightly", CiState::Failure, "cancelled"),
            check("Scan", CiState::Neutral, "unknown"),
        ]
    );
    assert!(status.is_final());
    // The builds ran on another server: the commit's page on Bitbucket lists them.
    assert_eq!(
        status.url.as_deref(),
        Some(&*format!(
            "{}/projects/PROJ/repos/app/commits/{SHA}",
            server.base
        ))
    );
    let requests = server.requests();
    let paths: Vec<_> = requests.iter().map(|r| r[0].as_str()).collect();
    assert_eq!(
        paths,
        [
            format!("GET /rest/build-status/1.0/commits/{SHA}?limit=100&start=0 HTTP/1.1"),
            format!("GET /rest/build-status/1.0/commits/{SHA}?limit=100&start=2 HTTP/1.1"),
        ]
    );
    for request in &requests {
        assert_eq!(header(request, "Authorization"), Some("Bearer http-token"));
    }
}

#[test]
fn bitbucket_data_center_without_the_older_resource_reads_the_repositorys_builds() {
    let server = Server::answering(vec![
        answer(404, r#"{"errors":[{"message":"Not found"}]}"#),
        answer(
            200,
            r#"{"isLastPage":true,"values":[{"state":"INPROGRESS","key":"ci","name":"CI"}]}"#,
        ),
        // A personal repository's page, and a missing commit: no statuses.
        answer(200, r#"{"isLastPage":true,"values":[]}"#),
    ]);
    let access = bitbucket(
        HostingKind::BitbucketDataCenter,
        &server,
        Credential::Bearer("t".into()),
    );
    let status = read_with(ForgeProvider::BitbucketDataCenter, "PROJ/app", &access).unwrap();
    assert_eq!(status.checks, [check("CI", CiState::Pending, "")]);
    let none = read_with(ForgeProvider::BitbucketDataCenter, "~ada/tools", &access).unwrap();
    assert_eq!(none.state, None);
    assert_eq!(
        none.url.as_deref(),
        Some(&*format!(
            "{}/users/ada/repos/tools/commits/{SHA}",
            server.base
        ))
    );
    assert_eq!(
        server.paths(),
        [
            format!("/rest/build-status/1.0/commits/{SHA}?limit=100&start=0"),
            format!(
                "/rest/api/latest/projects/PROJ/repos/app/commits/{SHA}/builds?limit=100&start=0"
            ),
            format!("/rest/build-status/1.0/commits/{SHA}?limit=100&start=0"),
        ]
    );
}

#[test]
fn bitbucket_data_center_under_a_path_and_reached_over_ssh_is_asked_on_its_server() {
    use crate::config::{ForgeAccountConfig, IntegrationsConfig};
    let server = Server::answering(vec![answer(
        200,
        r#"{"isLastPage":true,"values":[{"state":"SUCCESSFUL","key":"ci","name":"CI"}]}"#,
    )]);
    // The account of Settings names the server with its path; the remote is its SSH address.
    let settings = IntegrationsConfig {
        custom_hosts: vec![ForgeAccountConfig {
            host: format!("{}/bitbucket/projects/PROJ", server.base),
            kind: Some(HostingKind::BitbucketDataCenter),
            ..ForgeAccountConfig::default()
        }],
        ..IntegrationsConfig::default()
    };
    let hosts = crate::forge::ForgeHosts::from_integrations(&settings);
    let (provider, host, project_path) =
        crate::forge::parse_forge_url_with("ssh://git@127.0.0.1:7999/PROJ/app.git", &hosts)
            .expect("the account's server");
    assert_eq!(provider, ForgeProvider::BitbucketDataCenter);
    let info = ForgeRemoteInfo {
        provider,
        host,
        project_path,
        remote_name: "origin".to_string(),
    };
    let status = read(&info, Some("t")).unwrap();
    assert_eq!(status.state, Some(CiState::Success));
    assert_eq!(
        status.url.as_deref(),
        Some(&*format!(
            "{}/bitbucket/projects/PROJ/repos/app/commits/{SHA}",
            server.base
        ))
    );
    let requests = server.requests();
    assert_eq!(
        requests[0][0],
        format!("GET /bitbucket/rest/build-status/1.0/commits/{SHA}?limit=100&start=0 HTTP/1.1")
    );
    assert_eq!(header(&requests[0], "Authorization"), Some("Bearer t"));
}

#[test]
fn a_bitbucket_commit_with_very_many_builds_says_more_are_on_the_server() {
    let page = |from: usize, last: bool| {
        let values: Vec<String> = (from..from + 60)
            .map(|i| format!(r#"{{"state":"SUCCESSFUL","key":"b{i}"}}"#))
            .collect();
        format!(
            r#"{{"isLastPage":{last},"nextPageStart":{},"values":[{}]}}"#,
            from + 60,
            values.join(",")
        )
    };
    let server = Server::answering(vec![
        answer(200, &page(0, false)),
        answer(200, &page(60, false)),
        answer(200, &page(120, true)),
    ]);
    let access = bitbucket(
        HostingKind::BitbucketDataCenter,
        &server,
        Credential::Bearer("t".into()),
    );
    let status = read_with(ForgeProvider::BitbucketDataCenter, "PROJ/app", &access).unwrap();
    assert_eq!(status.checks.len(), CHECK_LIMIT);
    assert!(status.truncated);
    assert_eq!(server.paths().len(), 2, "the third page is not read");
}

#[test]
fn bitbucket_states_become_passed_failed_running_or_neutral() {
    use CiState::*;
    for (state, expected) in [
        ("SUCCESSFUL", Success),
        ("successful", Success),
        ("FAILED", Failure),
        ("INPROGRESS", Pending),
        // Stopped by a person: not passed, as GitHub's and GitLab's cancelled runs.
        ("STOPPED", Failure),
        ("CANCELLED", Failure),
        ("UNKNOWN", Neutral),
        ("SOMETHING_NEW", Neutral),
    ] {
        assert_eq!(bitbucket_state(state), expected, "{state}");
    }
}

#[test]
fn reads_without_a_token_keep_within_what_the_service_allows() {
    assert_eq!(
        unauthenticated_reads_per_hour(ForgeProvider::GitHub),
        Some(UNAUTHENTICATED_READS_PER_HOUR)
    );
    assert_eq!(
        unauthenticated_reads_per_hour(ForgeProvider::Bitbucket),
        Some(BITBUCKET_UNAUTHENTICATED_READS_PER_HOUR)
    );
    for provider in [
        ForgeProvider::GitLab,
        ForgeProvider::AzureDevOps,
        ForgeProvider::BitbucketDataCenter,
    ] {
        assert_eq!(unauthenticated_reads_per_hour(provider), None);
    }
    // The access of a remote says whether it has a token.
    let info = ForgeRemoteInfo {
        provider: ForgeProvider::Bitbucket,
        host: "bitbucket.org".to_string(),
        project_path: "acme/app".to_string(),
        remote_name: "origin".to_string(),
    };
    assert!(!CiAccess::with_token(&info, None).is_signed_in());
    assert!(!CiAccess::with_token(&info, Some("  ")).is_signed_in());
    assert!(CiAccess::with_token(&info, Some("t")).is_signed_in());
    let github = ForgeRemoteInfo {
        provider: ForgeProvider::GitHub,
        ..info
    };
    assert!(matches!(
        CiAccess::with_token(&github, Some(" t ")),
        CiAccess::Token(Some(t)) if t == "t"
    ));
}

#[test]
fn only_a_commit_id_goes_into_a_request() {
    let info = ForgeRemoteInfo {
        provider: ForgeProvider::GitHub,
        host: "http://127.0.0.1:9".to_string(),
        project_path: "o/r".to_string(),
        remote_name: "origin".to_string(),
    };
    for sha in ["", "HEAD", "../x", "abc", "0123456789abcdef?x=1"] {
        let error = read_ci_status(&info, sha, None, &AtomicBool::new(false)).unwrap_err();
        assert!(
            error.message().contains("is not a commit id"),
            "{sha}: {error:?}"
        );
    }
}

#[test]
fn a_page_is_opened_only_on_the_repositorys_server() {
    assert!(is_server_page(
        "https://github.com/o/r/runs/1",
        "github.com"
    ));
    assert!(is_server_page("https://GitHub.com/o/r", "github.com"));
    assert!(is_server_page("https://github.com:443/o/r", "github.com"));
    assert!(is_server_page("http://git.corp:8443/x", "git.corp:8443"));
    assert!(!is_server_page(
        "https://github.com.evil.io/o/r",
        "github.com"
    ));
    assert!(!is_server_page(
        "https://evil.io/@github.com/x",
        "github.com"
    ));
    assert!(!is_server_page("file:///etc/passwd", "github.com"));
    assert!(!is_server_page("https://git.corp/x", "git.corp:8443"));
    assert!(!is_server_page(
        "javascript:alert(1)//github.com",
        "github.com"
    ));
}

#[test]
fn the_checks_together_fail_then_run_then_pass() {
    use CiState::*;
    let of = |states: &[CiState]| {
        overall_state(
            &states
                .iter()
                .map(|s| check("c", *s, ""))
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(of(&[]), None);
    assert_eq!(of(&[Success, Pending, Failure]), Some(Failure));
    assert_eq!(of(&[Success, Pending, Neutral]), Some(Pending));
    assert_eq!(of(&[Neutral, Success]), Some(Success));
    assert_eq!(of(&[Neutral]), Some(Neutral));
}

fn status(state: Option<CiState>) -> CiStatus {
    CiStatus {
        state,
        checks: state.map(|s| check("ci", s, "")).into_iter().collect(),
        url: None,
        truncated: false,
    }
}

fn shas(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_passed_status_is_not_read_again_by_itself_and_a_pending_one_after_a_growing_pause() {
    let mut cache = CiCache::default();
    cache.set_root("/repo");
    let t0 = Instant::now();
    let wanted = shas(&["a", "b", "c", "d"]);
    assert_eq!(
        cache.due(&wanted, t0, 3),
        shas(&["a", "b", "c"]),
        "at most the limit"
    );
    cache.record("a", Ok(status(Some(CiState::Success))), t0);
    cache.record("b", Ok(status(Some(CiState::Pending))), t0);
    cache.record("c", Ok(status(None)), t0);
    cache.record("d", Err(CiError::Failed("offline".into())), t0);
    assert_eq!(cache.due(&wanted, t0, 10), Vec::<String>::new());
    let s = |n| t0 + Duration::from_secs(n);
    assert_eq!(cache.due(&wanted, s(15), 10), shas(&["b"]));
    cache.record("b", Ok(status(Some(CiState::Pending))), s(15));
    assert_eq!(
        cache.due(&wanted, s(29), 10),
        Vec::<String>::new(),
        "the pause grew"
    );
    assert_eq!(cache.due(&wanted, s(45), 10), shas(&["b"]));
    assert_eq!(cache.due(&wanted, s(60), 10), shas(&["b", "c"]));
    assert_eq!(cache.due(&wanted, s(120), 10), shas(&["b", "c", "d"]));
    // A failure keeps what was known.
    cache.record("b", Err(CiError::Failed("offline".into())), s(120));
    assert_eq!(cache.status("b").unwrap().state, Some(CiState::Pending));
    assert_eq!(
        cache.due(&wanted, s(100_000), 10),
        shas(&["b", "c", "d"]),
        "never a"
    );
    assert_eq!(cache.snapshot().len(), 3);
    assert!(cache.set_root("/other"));
    assert!(cache.is_empty());
    assert!(!cache.set_root("/other"));
    // Back to the first tab: its statuses are still known, nothing to read again (review
    // 2026-11-16, M6).
    assert!(cache.set_root("/repo"));
    assert_eq!(cache.status("b").unwrap().state, Some(CiState::Pending));
}

/// A rate limit holds across a tab switch: the address is limited, not the repository.
#[test]
fn a_rate_limit_outlasts_a_switch_of_repository() {
    let mut cache = CiCache::default();
    cache.set_root("/one");
    let t0 = Instant::now();
    cache.record("a", Err(CiError::RateLimited("limit".into())), t0);
    assert!(cache.paused(t0));
    cache.set_root("/two");
    assert!(cache.paused(t0), "the pause started again from nothing");
    assert_eq!(cache.due(&shas(&["x"]), t0, 10), Vec::<String>::new());
}

#[test]
fn a_rate_limit_stops_every_request_until_it_passes_or_the_user_asks_again() {
    let mut cache = CiCache::default();
    let t0 = Instant::now();
    let wanted = shas(&["a", "b"]);
    cache.record("a", Ok(status(Some(CiState::Pending))), t0);
    cache.record("b", Err(CiError::RateLimited("limit".into())), t0);
    assert!(matches!(cache.problem(), Some(CiError::RateLimited(_))));
    assert!(cache.paused(t0));
    assert!(
        cache
            .due(&wanted, t0 + Duration::from_secs(600), 10)
            .is_empty()
    );
    assert_eq!(
        cache.due(&wanted, t0 + RATE_LIMIT_PAUSE, 10),
        shas(&["a", "b"])
    );
    cache.record("b", Err(CiError::NeedsAccount("private".into())), t0);
    assert!(
        cache
            .due(&wanted, t0 + Duration::from_secs(60), 10)
            .is_empty()
    );
    cache.resume(&wanted, t0 + Duration::from_secs(60));
    assert!(cache.problem().is_none());
    assert_eq!(
        cache.due(&wanted, t0 + Duration::from_secs(60), 10),
        shas(&["a", "b"])
    );
    cache.record("b", Ok(status(Some(CiState::Success))), t0);
    assert!(cache.problem().is_none(), "an answer clears the problem");
}

#[test]
fn without_a_token_the_reads_keep_within_the_hours_budget() {
    let mut cache = CiCache::default();
    cache.set_budget(Some(3));
    let t0 = Instant::now();
    let wanted: Vec<String> = (0..10).map(|i| format!("{i:07}")).collect();
    let first = cache.due(&wanted, t0, 10);
    assert_eq!(first.len(), 3);
    for sha in &first {
        cache.record(sha, Ok(status(Some(CiState::Success))), t0);
    }
    assert!(
        cache
            .due(&wanted, t0 + Duration::from_secs(1800), 10)
            .is_empty()
    );
    assert_eq!(
        cache.due(&wanted, t0 + Duration::from_secs(3600), 10).len(),
        3
    );
    cache.set_budget(None);
    assert_eq!(cache.due(&wanted, t0, 10).len(), 7);
}

/// A failed job run again on the same commit (GitHub's Re-run jobs, GitLab's Retry) turns its ✗
/// into ✓ without a new commit: with a token a failed commit is read again by itself, after 5
/// minutes, then 10, 20, 40 and every hour; without one never (the hour's 60 requests go to
/// the commits not known yet). A passed or skipped commit is never read again by itself.
#[test]
fn a_failed_status_is_read_again_by_itself_only_with_a_token_after_a_growing_pause() {
    let mut cache = CiCache::default();
    cache.set_root("/repo");
    let t0 = Instant::now();
    let s = |n: u64| t0 + Duration::from_secs(n);
    let wanted = shas(&["failed", "passed", "skipped"]);
    cache.record("failed", Ok(status(Some(CiState::Failure))), t0);
    cache.record("passed", Ok(status(Some(CiState::Success))), t0);
    cache.record("skipped", Ok(status(Some(CiState::Neutral))), t0);

    // Without a token: never, and nothing to come back for.
    assert!(cache.due(&wanted, s(100_000), 10).is_empty());
    assert_eq!(cache.next_read(&wanted, t0), None);

    cache.set_signed_in(true);
    assert_eq!(cache.next_read(&wanted, t0), Some(s(300)));
    assert!(cache.due(&wanted, s(299), 10).is_empty());
    let mut at = 300;
    for pause in [600, 1200, 2400, 3600, 3600] {
        assert_eq!(
            cache.due(&wanted, s(at), 10),
            shas(&["failed"]),
            "at {at} s"
        );
        cache.record("failed", Ok(status(Some(CiState::Failure))), s(at));
        assert!(
            cache.due(&wanted, s(at + pause - 1), 10).is_empty(),
            "the pause after {at} s is {pause} s"
        );
        assert_eq!(cache.next_read(&wanted, s(at)), Some(s(at + pause)));
        at += pause;
    }

    // A read that fails keeps a failed commit's pace; a passed one is never read again.
    cache.record("failed", Err(CiError::Failed("offline".into())), s(at));
    assert_eq!(
        cache.status("failed").unwrap().state,
        Some(CiState::Failure)
    );
    assert!(cache.due(&wanted, s(at + 3599), 10).is_empty());
    at += 3600;
    assert_eq!(cache.due(&wanted, s(at), 10), shas(&["failed"]));
    // Run again: running, then passed.
    cache.record("failed", Ok(status(Some(CiState::Pending))), s(at));
    assert_eq!(
        cache.due(&wanted, s(at + 15), 10),
        shas(&["failed"]),
        "running: read again after 15 s"
    );
    cache.record("failed", Ok(status(Some(CiState::Success))), s(at + 15));
    // Seen finishing: once more 3 minutes later, then a passed commit is left alone.
    assert_eq!(cache.due(&wanted, s(at + 195), 10), shas(&["failed"]));
    cache.record("failed", Ok(status(Some(CiState::Success))), s(at + 195));
    assert!(cache.due(&wanted, s(at + 1_000_000), 10).is_empty());
    assert_eq!(cache.next_read(&wanted, s(at)), None);

    // A token taken away: a failed commit stops being read by itself.
    cache.record("other", Ok(status(Some(CiState::Failure))), t0);
    cache.set_signed_in(false);
    assert!(cache.due(&shas(&["other"]), s(100_000), 10).is_empty());
}

/// A CI in stages may add checks after the first ones ended (a GitHub workflow started by
/// another's end, an Azure pipeline started by another, a second CI reporting late): a commit
/// seen running and then finished is read once more 3 minutes later, with or without a token;
/// one never seen running is not.
#[test]
fn a_commit_seen_finishing_is_read_once_more_after_three_minutes() {
    let mut cache = CiCache::default();
    cache.set_root("/repo");
    let t0 = Instant::now();
    let s = |n: u64| t0 + Duration::from_secs(n);
    let wanted = shas(&["staged", "old"]);
    cache.record("staged", Ok(status(Some(CiState::Pending))), t0);
    cache.record("old", Ok(status(Some(CiState::Success))), t0);
    cache.record("staged", Ok(status(Some(CiState::Success))), s(15));
    assert_eq!(cache.next_read(&wanted, s(15)), Some(s(195)));
    assert!(cache.due(&wanted, s(194), 10).is_empty());
    assert_eq!(cache.due(&wanted, s(195), 10), shas(&["staged"]));

    // The next stage started: followed, and read once more after it ends.
    cache.record("staged", Ok(status(Some(CiState::Pending))), s(195));
    cache.record("staged", Ok(status(Some(CiState::Success))), s(210));
    assert_eq!(cache.due(&wanted, s(390), 10), shas(&["staged"]));
    // Nothing more came: passed, not read again by itself.
    cache.record("staged", Ok(status(Some(CiState::Success))), s(390));
    assert_eq!(cache.next_read(&wanted, s(390)), None);
    assert!(cache.due(&wanted, s(100_000), 10).is_empty());

    // Commits without checks yet that turn up finished count too (a fast CI).
    cache.record("quick", Ok(status(None)), t0);
    cache.record("quick", Ok(status(Some(CiState::Success))), s(60));
    assert_eq!(cache.due(&shas(&["quick"]), s(240), 10), shas(&["quick"]));
}

/// A tag pushed on a commit already passed starts its own CI (a release workflow) on that
/// commit: it is read again a minute later, with or without a token, then followed while it
/// runs.
#[test]
fn a_commit_a_tag_was_pushed_on_is_read_again_and_followed() {
    let mut cache = CiCache::default();
    cache.set_root("/repo");
    let t0 = Instant::now();
    let s = |n: u64| t0 + Duration::from_secs(n);
    let wanted = shas(&["tagged", "other"]);
    cache.record("tagged", Ok(status(Some(CiState::Success))), t0);
    cache.record("other", Ok(status(Some(CiState::Success))), t0);
    cache.pushed(&shas(&["tagged", "never-read"]), s(100));
    assert_eq!(cache.next_read(&wanted, s(100)), Some(s(160)));
    assert!(cache.due(&wanted, s(159), 10).is_empty());
    assert_eq!(cache.due(&wanted, s(160), 10), shas(&["tagged"]));
    cache.record("tagged", Ok(status(Some(CiState::Pending))), s(160));
    assert_eq!(
        cache.due(&wanted, s(175), 10),
        shas(&["tagged"]),
        "followed"
    );
    cache.record("tagged", Ok(status(Some(CiState::Failure))), s(175));
    assert_eq!(
        cache.status("tagged").unwrap().state,
        Some(CiState::Failure)
    );

    // A failed commit without a token, long past its own pause: still a minute, not at once
    // (the tag's CI may not have started).
    cache.record("old-failure", Ok(status(Some(CiState::Failure))), t0);
    let old = shas(&["old-failure"]);
    cache.pushed(&old, s(10_000));
    assert!(cache.due(&old, s(10_059), 10).is_empty());
    assert_eq!(cache.due(&old, s(10_060), 10), old);

    // A read running when the tag was pushed answers before the minute: the read asked for
    // still comes.
    cache.record("racing", Ok(status(Some(CiState::Success))), t0);
    let racing = shas(&["racing"]);
    cache.pushed(&racing, s(20_000));
    cache.record("racing", Ok(status(Some(CiState::Success))), s(20_002));
    assert_eq!(cache.due(&racing, s(20_060), 10), racing);
    cache.record("racing", Ok(status(Some(CiState::Success))), s(20_060));
    assert!(
        cache.due(&racing, s(100_000), 10).is_empty(),
        "then left alone"
    );

    // A read asked for that the network failed is tried again.
    cache.record("offline", Ok(status(Some(CiState::Success))), t0);
    let offline = shas(&["offline"]);
    cache.pushed(&offline, s(30_000));
    cache.record("offline", Err(CiError::Failed("offline".into())), s(30_060));
    assert!(cache.due(&offline, s(30_299), 10).is_empty());
    assert_eq!(cache.due(&offline, s(30_300), 10), offline);
    // Still offline: after 8 and 16 minutes, then given up (a passed commit has no pace).
    let mut at = 30_300;
    for pause in [480, 960] {
        cache.record("offline", Err(CiError::Failed("offline".into())), s(at));
        assert!(cache.due(&offline, s(at + pause - 1), 10).is_empty());
        at += pause;
        assert_eq!(cache.due(&offline, s(at), 10), offline, "after {pause} s");
    }
    cache.record("offline", Err(CiError::Failed("offline".into())), s(at));
    assert_eq!(cache.next_read(&offline, s(at)), None, "given up");
    assert_eq!(
        cache.status("offline").unwrap().state,
        Some(CiState::Success)
    );
}

/// Refresh CI Status reads again the finished commits the views draw, passed and failed, with or
/// without a token, and no other finished commit; once read they keep their own pace again.
#[test]
fn asked_again_the_finished_commits_in_view_are_read_again_and_only_those() {
    let mut cache = CiCache::default();
    cache.set_root("/repo");
    let t0 = Instant::now();
    let s = |n: u64| t0 + Duration::from_secs(n);
    for (sha, state) in [
        ("passed", CiState::Success),
        ("failed", CiState::Failure),
        ("skipped", CiState::Neutral),
        ("away", CiState::Success),
        ("away-failed", CiState::Failure),
    ] {
        cache.record(sha, Ok(status(Some(state))), t0);
    }
    let in_view = shas(&["passed", "failed", "skipped"]);
    let all = shas(&["passed", "failed", "skipped", "away", "away-failed"]);
    assert!(cache.due(&all, s(60), 10).is_empty());

    cache.resume(&in_view, s(60));
    assert_eq!(cache.next_read(&all, s(60)), Some(s(60)));
    assert_eq!(
        cache.due(&all, s(60), 10),
        in_view,
        "without a token too; never the commits out of view"
    );
    cache.record("passed", Ok(status(Some(CiState::Success))), s(61));
    cache.record("failed", Ok(status(Some(CiState::Success))), s(61));
    cache.record("skipped", Ok(status(Some(CiState::Neutral))), s(61));
    assert!(cache.due(&all, s(100_000), 10).is_empty(), "read once");
    assert_eq!(
        cache.status("failed").unwrap().state,
        Some(CiState::Success)
    );

    // A failed commit asked for, still failed: with a token, read again after the first pause.
    cache.set_signed_in(true);
    cache.record("away-failed", Ok(status(Some(CiState::Failure))), s(70));
    cache.ask_again(&shas(&["away-failed"]), s(80));
    cache.record("away-failed", Ok(status(Some(CiState::Failure))), s(80));
    assert_eq!(
        cache.next_read(&shas(&["away-failed"]), s(80)),
        Some(s(380)),
        "5 minutes, not 10"
    );
    cache.set_signed_in(false);

    // A read asked for that fails keeps the passed mark and is tried again, as a failed read
    // is; once it answers, the commit is left alone.
    cache.resume(&in_view, s(100));
    cache.record("passed", Err(CiError::Failed("offline".into())), s(100));
    assert_eq!(
        cache.status("passed").unwrap().state,
        Some(CiState::Success)
    );
    assert!(
        cache
            .due(&all, s(339), 10)
            .iter()
            .all(|sha| sha != "passed")
    );
    assert!(cache.due(&all, s(340), 10).contains(&"passed".to_string()));
    cache.record("passed", Ok(status(Some(CiState::Success))), s(340));
    assert!(
        !cache
            .due(&all, s(100_000), 10)
            .contains(&"passed".to_string())
    );
}

/// Asked again, the reads of the last hour still count: the next batch runs (it says whether a
/// token signs the reads now), and the hour's budget it brings back applies after it.
#[test]
fn asked_again_the_hours_reads_without_a_token_still_count() {
    let mut cache = CiCache::default();
    cache.set_budget(Some(3));
    let t0 = Instant::now();
    let s = |n: u64| t0 + Duration::from_secs(n);
    let wanted: Vec<String> = (0..10).map(|i| format!("{i:07}")).collect();
    for sha in cache.due(&wanted, t0, 10) {
        cache.record(&sha, Ok(status(Some(CiState::Success))), t0);
    }
    assert_eq!(
        cache.next_read(&wanted, t0),
        Some(s(3600)),
        "the first read leaves the hour"
    );
    cache.resume(&wanted[..3], s(60));
    let batch = cache.due(&wanted, s(60), 8);
    assert_eq!(batch.len(), 8, "the batch after a refresh runs");
    for sha in &batch {
        cache.record(sha, Ok(status(Some(CiState::Success))), s(60));
    }
    cache.set_budget(Some(3));
    assert!(cache.due(&wanted, s(3599), 10).is_empty());
    assert_eq!(cache.next_read(&wanted, s(60)), Some(s(3660)));
}

/// While a rate limit stops the reads, the next read is when it ends.
#[test]
fn the_next_read_waits_for_a_pause() {
    let mut cache = CiCache::default();
    let t0 = Instant::now();
    let wanted = shas(&["a", "b"]);
    assert_eq!(cache.next_read(&wanted, t0), Some(t0), "not known: now");
    cache.record("a", Ok(status(Some(CiState::Pending))), t0);
    cache.record("b", Ok(status(Some(CiState::Success))), t0);
    assert_eq!(
        cache.next_read(&wanted, t0),
        Some(t0 + Duration::from_secs(15))
    );
    cache.record("a", Err(CiError::RateLimited("limit".into())), t0);
    assert_eq!(cache.next_read(&wanted, t0), Some(t0 + RATE_LIMIT_PAUSE));
}

/// Whether a token signs the reads is the repository's, and comes back with its tab: a tab
/// whose commits are all known still reads its failed ones by itself.
#[test]
fn signed_in_comes_back_with_the_repositorys_tab() {
    let mut cache = CiCache::default();
    let t0 = Instant::now();
    cache.set_root("/signed");
    cache.set_signed_in(true);
    cache.record("f", Ok(status(Some(CiState::Failure))), t0);
    cache.set_root("/public");
    cache.record("g", Ok(status(Some(CiState::Failure))), t0);
    let later = t0 + Duration::from_secs(3600);
    assert!(
        cache.due(&shas(&["g"]), later, 10).is_empty(),
        "not the other tab's token"
    );
    cache.set_root("/signed");
    assert_eq!(cache.due(&shas(&["f"]), later, 10), shas(&["f"]));
}

#[test]
fn the_cache_keeps_within_its_bound_dropping_the_oldest() {
    let mut cache = CiCache::default();
    let t0 = Instant::now();
    let big = CiStatus {
        state: Some(CiState::Success),
        checks: vec![check(&"x".repeat(4000), CiState::Success, "")],
        url: None,
        truncated: false,
    };
    for i in 0..2000u64 {
        cache.record(
            &format!("{i:040}"),
            Ok(big.clone()),
            t0 + Duration::from_millis(i),
        );
    }
    assert!(cache.bytes() <= CI_CACHE_BYTES, "{}", cache.bytes());
    assert!(
        cache.status(&format!("{:040}", 1999)).is_some(),
        "the newest stay"
    );
    assert!(
        cache.status(&format!("{:040}", 0)).is_none(),
        "the oldest go"
    );
    cache.clear();
    assert_eq!((cache.len(), cache.bytes()), (0, 0));
}

#[test]
fn pull_requests_carry_their_head_commit() {
    let gh = crate::forge::parse_gh_pr_list(
        br#"[{"number":1,"title":"t","headRefName":"f","baseRefName":"main","state":"OPEN","url":"u","updatedAt":"d","headRefOid":"abc1234"}]"#,
    )
    .unwrap();
    assert_eq!(gh[0].head_sha, "abc1234");
    let rest = crate::forge::parse_github_rest_pr_list(
        br#"[{"number":1,"title":"t","head":{"ref":"f","sha":"def5678"},"base":{"ref":"main","sha":"0"},"state":"open"}]"#,
        "open",
    )
    .unwrap();
    assert_eq!(
        (rest[0].head_ref.as_str(), rest[0].head_sha.as_str()),
        ("f", "def5678")
    );
    let gl = crate::forge::parse_glab_mr_list(
        br#"[{"iid":2,"title":"t","state":"opened","sha":"0a1b2c3"},{"iid":3,"title":"u","state":"opened","sha":null}]"#,
    )
    .unwrap();
    assert_eq!(gl[0].head_sha, "0a1b2c3");
    assert_eq!(gl[1].head_sha, "");
    let az = crate::forge::parse_azure_devops_pr_list(
        br#"{"value":[{"pullRequestId":4,"title":"t","status":"active","lastMergeSourceCommit":{"commitId":"feedbee"}}]}"#,
        "dev.azure.com",
        "org",
        "proj",
        "repo",
    )
    .unwrap();
    assert_eq!(az[0].head_sha, "feedbee");
}
