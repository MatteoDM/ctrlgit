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
        vec![answer(
            200,
            &format!(
                r#"[{{"id":7,"status":"failed","ref":"main","source":"push","web_url":"{base}/g/p/-/pipelines/7"}},
                   {{"id":9,"status":"success","ref":"main","source":"push","web_url":"{base}/g/p/-/pipelines/9"}},
                   {{"id":8,"status":"running","ref":"refs/merge-requests/3/head","source":"merge_request_event","web_url":"{base}/g/p/-/pipelines/8"}}]"#
            ),
        )]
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
            (false, false)
        ]
    );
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
fn a_finished_status_is_never_read_again_and_a_pending_one_after_a_growing_pause() {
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
    cache.resume(t0 + Duration::from_secs(60));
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
