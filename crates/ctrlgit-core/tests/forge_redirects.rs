//! A forge token never follows a redirect to another server.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc;

/// One HTTP request: its header lines, after `respond` wrote the answer.
fn serve_once(listener: TcpListener, respond: String, seen: mpsc::Sender<Vec<String>>) {
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a request");
        let mut reader = BufReader::new(stream.try_clone().expect("stream"));
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                break;
            }
            lines.push(line.trim().to_string());
        }
        stream.write_all(respond.as_bytes()).expect("answer");
        let _ = seen.send(lines);
    });
}

#[test]
fn a_gitlab_token_does_not_follow_a_redirect_to_another_server() {
    let first = TcpListener::bind("127.0.0.1:0").expect("first server");
    let second = TcpListener::bind("127.0.0.1:0").expect("second server");
    // Another host for curl: `localhost`, not `127.0.0.1`.
    let elsewhere = format!("http://localhost:{}", second.local_addr().unwrap().port());
    let (first_tx, first_rx) = mpsc::channel();
    let (second_tx, second_rx) = mpsc::channel();
    serve_once(
        first.try_clone().unwrap(),
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {elsewhere}/api/v4/user\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
        first_tx,
    );
    let body = r#"{"username":"someone"}"#;
    serve_once(
        second,
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
        second_tx,
    );

    let host = format!("http://127.0.0.1:{}", first.local_addr().unwrap().port());
    let _ = ctrlgit_core::forge::test_forge_connection(
        ctrlgit_core::forge::ForgeProvider::GitLab,
        &host,
        None,
        "glpat-secret-token",
    );

    let timeout = std::time::Duration::from_secs(10);
    let asked = first_rx.recv_timeout(timeout).expect("the server asked");
    assert!(
        asked.iter().any(|l| l.contains("glpat-secret-token")),
        "the token goes to its server"
    );
    let redirected = second_rx
        .recv_timeout(timeout)
        .expect("the redirect was followed");
    assert!(
        !redirected.iter().any(|l| l.contains("glpat-secret-token")),
        "the token followed the redirect: {redirected:?}"
    );
}
