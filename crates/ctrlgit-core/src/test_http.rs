//! A web server on 127.0.0.1 for the tests of the REST clients (`forge`, `hosting`): it answers
//! each request with the next of a list of raw HTTP answers and records what it was asked, so
//! no request leaves the machine.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

/// A server on 127.0.0.1 that answers its requests, one per connection, with `answers` in
/// order, then stops.
pub(crate) struct Server {
    pub(crate) base: String,
    asked: mpsc::Receiver<(Vec<String>, String)>,
}

impl Server {
    pub(crate) fn answering(answers: Vec<String>) -> Self {
        Self::answering_with(|_| answers)
    }

    /// [`Self::answering`], with answers that name the server's own address (`base`, such as
    /// `http://127.0.0.1:50123`): the link to a next page.
    pub(crate) fn answering_with(make: impl FnOnce(&str) -> Vec<String>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let base = format!("http://{}", listener.local_addr().unwrap());
        let answers = make(&base);
        let (tx, asked) = mpsc::channel();
        std::thread::spawn(move || {
            for answer in answers {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(stream.try_clone().expect("stream"));
                let mut lines = Vec::new();
                let mut length = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                        break;
                    }
                    let line = line.trim().to_string();
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                    lines.push(line);
                }
                let mut body = vec![0; length];
                let _ = reader.read_exact(&mut body);
                let _ = stream.write_all(answer.as_bytes());
                let _ = tx.send((lines, String::from_utf8_lossy(&body).into_owned()));
            }
        });
        Self { base, asked }
    }

    /// The request line and headers of each request answered since the last call.
    pub(crate) fn requests(&self) -> Vec<Vec<String>> {
        self.asked.try_iter().map(|(lines, _)| lines).collect()
    }

    /// The request line, headers and body of each request answered since the last call.
    pub(crate) fn requests_with_bodies(&self) -> Vec<(Vec<String>, String)> {
        self.asked.try_iter().collect()
    }

    /// The path of each request answered since the last call.
    pub(crate) fn paths(&self) -> Vec<String> {
        self.requests()
            .iter()
            .map(|lines| {
                lines[0]
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .to_string()
            })
            .collect()
    }
}

pub(crate) fn answer(status: u16, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

pub(crate) fn header<'a>(request: &'a [String], name: &str) -> Option<&'a str> {
    request.iter().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}
