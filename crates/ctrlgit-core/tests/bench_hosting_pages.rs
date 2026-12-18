//! What a long listing of a hosting service costs: the repositories of a GitLab group of
//! `CTRLGIT_BENCH_PROJECTS` projects (default 5 000, 50 pages of 100) from a server on
//! 127.0.0.1 that takes `CTRLGIT_BENCH_LATENCY_MS` (default 0) to answer each page, as a real
//! server does. It prints the time, the requests and the connections the server saw, and the
//! `curl` processes CtrlGit started.
//!
//! ```text
//! CTRLGIT_BENCH_LATENCY_MS=200 cargo test --release -p ctrlgit-core --test bench_hosting_pages -- --ignored --nocapture
//! ```

mod common;

use ctrlgit_core::hosting::{
    Credential, HostingApi, HostingKind, Namespace, NamespaceKind, list_repositories,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Seen {
    requests: AtomicUsize,
    connections: AtomicUsize,
}

/// A GitLab API on 127.0.0.1: `projects` projects in a group, `per_page` 100, the archived
/// ones none; each answer after `latency`, on as many connections at once as curl opens, each
/// kept alive.
fn gitlab_server(projects: usize, latency: Duration) -> (String, Arc<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Seen::default());
    let counts = seen.clone();
    let project_base = base.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            counts.connections.fetch_add(1, Ordering::SeqCst);
            let counts = counts.clone();
            let base = project_base.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().expect("stream"));
                loop {
                    let mut request_line = String::new();
                    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
                        return;
                    }
                    let mut length = 0usize;
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        if line.trim().is_empty() {
                            break;
                        }
                        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                            length = v.trim().parse().unwrap_or(0);
                        }
                    }
                    let mut body = vec![0; length];
                    let _ = reader.read_exact(&mut body);
                    counts.requests.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(latency);
                    let path = request_line.split_whitespace().nth(1).unwrap_or_default();
                    let answer = page_of(path, projects, &base);
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{answer}",
                        answer.len()
                    );
                    if stream.write_all(reply.as_bytes()).is_err() {
                        return;
                    }
                }
            });
        }
    });
    (base, seen)
}

fn page_of(path: &str, projects: usize, base: &str) -> String {
    if path.contains("archived=true") {
        return "[]".to_string();
    }
    let page: usize = path
        .split(['?', '&'])
        .find_map(|p| p.strip_prefix("page="))
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    let items: Vec<String> = ((page - 1) * 100..(page * 100).min(projects))
        .map(|i| {
            format!(
                r#"{{"id":{i},"name":"p{i}","path_with_namespace":"acme/p{i}","namespace":{{"full_path":"acme"}},"description":"","http_url_to_repo":"{base}/acme/p{i}.git","ssh_url_to_repo":"git@x:acme/p{i}.git","web_url":"{base}/acme/p{i}","visibility":"private","default_branch":"main","last_activity_at":"2026-01-01T00:00:00Z"}}"#
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn env_number(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[test]
#[ignore]
fn bench_hosting_pages() {
    let projects = env_number("CTRLGIT_BENCH_PROJECTS", 5_000);
    let latency = Duration::from_millis(env_number("CTRLGIT_BENCH_LATENCY_MS", 0) as u64);
    let runs = env_number("CTRLGIT_BENCH_RUNS", 3);
    let group = Namespace {
        kind: NamespaceKind::Group,
        id: "7".into(),
        name: "acme".into(),
        depth: 0,
    };
    println!(
        "GitLab group of {projects} projects, {} ms a page on the server, {runs} runs",
        latency.as_millis()
    );
    let start = Instant::now();
    for _ in 0..20 {
        assert!(ctrlgit_core::forge::find_cli_binary("curl").is_some());
    }
    println!(
        "looking curl up on PATH: {:.2} ms",
        start.elapsed().as_secs_f64() * 1000.0 / 20.0
    );
    // Eight pages: each by a curl of its own, then all by one.
    let (base, _) = gitlab_server(projects, latency);
    let urls: Vec<String> = (1..=8)
        .map(|page| format!("{base}/api/v4/groups/7/projects?per_page=100&page={page}"))
        .collect();
    let never = std::sync::atomic::AtomicBool::new(false);
    for _ in 0..runs {
        let start = Instant::now();
        for url in &urls {
            ctrlgit_core::forge::curl_request(url, &[], None, true, 20).expect("a page");
        }
        let alone = start.elapsed();
        let start = Instant::now();
        let answers = ctrlgit_core::forge::curl_get_many(&urls, &[], true, 20, &never);
        println!(
            "8 pages: {:.1} ms one curl each, {:.1} ms one curl for all",
            alone.as_secs_f64() * 1000.0,
            start.elapsed().as_secs_f64() * 1000.0
        );
        assert!(answers.iter().all(|a| a.as_ref().is_ok_and(|a| a.1 == 200)));
    }
    for run in 1..=runs {
        let (base, seen) = gitlab_server(projects, latency);
        let api = HostingApi::new(
            HostingKind::GitLabSelfManaged,
            &base,
            Credential::Bearer("glpat-bench".into()),
        )
        .at(&base, &format!("{base}/api/v4"));
        let processes = ctrlgit_core::forge::curl_processes_started();
        let start = Instant::now();
        let listing = list_repositories(&api, &group).expect("a listing");
        let took = start.elapsed();
        assert_eq!(listing.items.len(), projects.min(5_000));
        println!(
            "run {run}: {:>7.1} ms, {} requests, {} connections, {} curl processes",
            took.as_secs_f64() * 1000.0,
            seen.requests.load(Ordering::SeqCst),
            seen.connections.load(Ordering::SeqCst),
            ctrlgit_core::forge::curl_processes_started() - processes,
        );
    }
}
