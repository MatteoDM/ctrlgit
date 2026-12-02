//! git and ssh ask their questions through the real `ctrlgit` executable (the askpass client)
//! and CtrlGit's private socket (`ctrlgit_core::askpass`), and the answers reach them. The test
//! plays the window: it starts the server and answers what arrives.

use ctrlgit_core::askpass::{AskpassServer, PromptKind};
use ctrlgit_core::{get_git_command_log, git_exec, git_exec_without_prompts};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The server is one per process: the tests take turns.
static SERIAL: Mutex<()> = Mutex::new(());

/// A test's folder, removed when it goes out of scope, also when the test fails.
struct TempDir(PathBuf);

impl std::ops::Deref for TempDir {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A folder with a short name, process and count: ssh cuts the key's path at 100 bytes in its
/// question (`'%.100s'`), after which the passphrase is no longer known to be for that key, and
/// Windows refuses paths over 260 characters, which the nested submodules' packs reach. With a
/// name of 45 characters (the test's name and the time in nanoseconds) both happened as soon as
/// the temporary folder's own path passed 42 and 113 characters.
fn temp_dir() -> TempDir {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let count = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cgap{}_{count}", std::process::id()));
    // Left by a process of the same number that ended before removing it.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    TempDir(dir)
}

/// Started on the test thread, which answers: the git it runs itself may not ask.
fn start_server() -> AskpassServer {
    AskpassServer::start(Some(PathBuf::from(env!("CARGO_BIN_EXE_ctrlgit"))), || {})
        .expect("start the askpass server")
}

/// Answers the questions that arrive while `run` runs on another thread, with `answer`, and
/// returns what `run` returned and what was asked.
fn answering<T: Send + 'static>(
    server: &AskpassServer,
    run: impl FnOnce() -> T + Send + 'static,
    mut answer: impl FnMut(&PromptKind) -> Option<String>,
) -> (T, Vec<(String, PromptKind)>) {
    let worker = std::thread::spawn(run);
    let mut asked = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(60);
    while !worker.is_finished() {
        assert!(
            Instant::now() < deadline,
            "git did not finish; asked so far: {asked:?}"
        );
        match server.next_request() {
            Some(request) => {
                asked.push((request.prompt.clone(), request.kind.clone()));
                match answer(&request.kind) {
                    Some(text) => request.answer(text),
                    None => request.cancel(),
                }
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    (worker.join().unwrap(), asked)
}

/// An HTTP server that asks for a password on every request and refuses every one, recording
/// the `Authorization` headers git sends.
fn password_protected_remote() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/repo.git", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 0) && line != "\r\n" {
                if let Some(value) = line.strip_prefix("Authorization: ") {
                    record.lock().unwrap().push(value.trim().to_string());
                }
                line.clear();
            }
            let _ = stream.write_all(
                b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"test\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    (url, seen)
}

fn init_repo(dir: &Path) {
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn an_https_remote_asks_the_user_name_and_password_in_ctrlgit() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir();
    init_repo(&dir);
    let (url, seen) = password_protected_remote();
    let server = start_server();

    let root = dir.clone();
    let remote = url.clone();
    let (result, asked) = answering(
        &server,
        // No credential helper of the user's may answer in our place.
        move || git_exec(&root, &["-c", "credential.helper=", "ls-remote", &remote]),
        |kind| match kind {
            PromptKind::Username { .. } => Some("me".into()),
            PromptKind::Password { .. } => Some("s3cret-pw".into()),
            _ => None,
        },
    );

    let host = url.trim_end_matches("/repo.git");
    let kinds: Vec<&PromptKind> = asked.iter().map(|(_, kind)| kind).collect();
    assert_eq!(
        kinds,
        vec![
            &PromptKind::Username {
                url: host.to_string()
            },
            &PromptKind::Password {
                account: host.replace("http://", "http://me@")
            },
        ]
    );
    // git sent what was typed: base64 of "me:s3cret-pw".
    assert!(
        seen.lock()
            .unwrap()
            .contains(&"Basic bWU6czNjcmV0LXB3".to_string()),
        "{:?}",
        seen.lock().unwrap()
    );
    let error = result
        .expect_err("the server refuses every password")
        .to_string();
    assert!(error.contains("Authentication failed"), "{error}");
    // Nothing typed is in the command log.
    for entry in get_git_command_log() {
        for text in [&entry.command, &entry.stdout, &entry.stderr] {
            assert!(
                !text.contains("s3cret-pw") && !text.contains("bWU6czNjcmV0LXB3"),
                "{text}"
            );
        }
    }

    // Cancelled: git stops at once, as when a terminal prompt gets no answer.
    let root = dir.clone();
    let (result, asked) = answering(
        &server,
        move || git_exec(&root, &["-c", "credential.helper=", "ls-remote", &url]),
        |_| None,
    );
    assert_eq!(asked.len(), 1);
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("could not read Username")
    );
    drop(server);
    drop(dir);
}

#[test]
fn the_background_fetch_and_the_answering_thread_never_ask() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir();
    init_repo(&dir);
    let (url, seen) = password_protected_remote();
    let server = start_server();

    let root = dir.clone();
    let remote = url.clone();
    let (result, asked) = answering(
        &server,
        move || {
            git_exec_without_prompts(&root, &["-c", "credential.helper=", "ls-remote", &remote])
        },
        |_| Some("should not be asked".into()),
    );
    assert!(asked.is_empty(), "{asked:?}");
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("could not read Username")
    );

    // The thread that answers would wait for itself.
    let result = git_exec(&dir, &["-c", "credential.helper=", "ls-remote", &url]);
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("could not read Username")
    );
    assert!(server.next_request().is_none());
    assert!(seen.lock().unwrap().is_empty());
    drop(server);
    drop(dir);
}

// Unix only: not tried with the ssh-keygen of Git for Windows.
#[cfg(unix)]
#[test]
fn ssh_asks_the_passphrase_of_a_key_in_ctrlgit() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    if Command::new("ssh-keygen").arg("-?").output().is_err() {
        eprintln!("ssh-keygen not found: skipped");
        return;
    }
    let dir = temp_dir();
    init_repo(&dir);
    let created = Command::new("ssh-keygen")
        .args([
            "-q",
            "-t",
            "ed25519",
            "-N",
            "correct horse",
            "-C",
            "test",
            "-f",
            "id_test",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let server = start_server();

    // ssh-keygen reads a passphrase as ssh does; run by git, it gets the environment git gets.
    let read_key = |root: PathBuf| {
        move || {
            git_exec(
                &root,
                &["-c", "alias.pubkey=!ssh-keygen -y -f id_test", "pubkey"],
            )
        }
    };
    let (result, asked) = answering(&server, read_key(dir.clone()), |kind| {
        matches!(kind, PromptKind::Passphrase { .. }).then(|| "correct horse".to_string())
    });
    assert!(
        matches!(asked.as_slice(), [(_, PromptKind::Passphrase { .. })]),
        "{asked:?}"
    );
    assert!(result.expect("the key opens").starts_with("ssh-ed25519 "));

    // Without prompts ssh-keygen can't ask, here or on a terminal.
    let root = dir.clone();
    let (result, asked) = answering(
        &server,
        move || {
            git_exec_without_prompts(
                &root,
                &["-c", "alias.pubkey=!ssh-keygen -y -f id_test", "pubkey"],
            )
        },
        |_| Some("correct horse".into()),
    );
    assert!(asked.is_empty(), "{asked:?}");
    assert!(result.is_err());
    drop(server);
    drop(dir);
}

#[test]
fn only_the_holder_of_the_token_is_answered() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let server = start_server();
    let mut stranger = server.endpoint().clone();
    stranger.token = "0".repeat(64);
    let asked = std::thread::spawn(move || {
        ctrlgit_core::askpass::ask(&stranger, "Password for 'https://x': ", None)
    });
    std::thread::sleep(Duration::from_millis(300));
    assert!(server.next_request().is_none());
    assert!(
        asked.join().unwrap().is_err(),
        "the connection is closed without an answer"
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let socket_dir = Path::new(&server.endpoint().address)
            .parent()
            .unwrap()
            .to_path_buf();
        let mode = std::fs::metadata(&socket_dir).unwrap().permissions().mode();
        assert_eq!(
            mode & 0o777,
            0o700,
            "only the user may open the socket's folder"
        );
        drop(server);
        assert!(
            !socket_dir.exists(),
            "the socket and its folder go with the server"
        );
    }
}

/// No configuration of the machine's (a credential helper that would answer, or keep the test's
/// password in the user's keyring): only the repository's and what CtrlGit adds.
fn isolated_config(dir: &Path) -> Vec<(String, String)> {
    let empty = dir.join("empty-gitconfig");
    std::fs::write(&empty, "").unwrap();
    vec![
        (
            "GIT_CONFIG_GLOBAL".to_string(),
            empty.to_string_lossy().into_owned(),
        ),
        ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
    ]
}

fn envs(pairs: &[(String, String)]) -> Vec<(&str, &str)> {
    pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

#[test]
fn a_credential_the_remote_accepted_is_not_asked_again_until_it_is_refused() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (first, second) = (temp_dir(), temp_dir());
    init_repo(&first);
    init_repo(&second);
    let config = isolated_config(&first);
    let server = start_server();
    let fill = |root: PathBuf, config: Vec<(String, String)>| {
        move || {
            ctrlgit_core::git_exec_stdin_env(
                &root,
                &["credential", "fill"],
                "protocol=https\nhost=dev.azure.com\n\n",
                &envs(&config),
            )
        }
    };
    let typed = |kind: &PromptKind| match kind {
        PromptKind::Username { .. } => Some("me".to_string()),
        PromptKind::Password { .. } => Some("pat-1".to_string()),
        _ => None,
    };

    let (filled, asked) = answering(&server, fill(first.clone(), config.clone()), typed);
    let filled = filled.unwrap();
    assert_eq!(
        asked.len(),
        2,
        "user name and password are asked the first time: {asked:?}"
    );
    assert!(
        filled.contains("username=me\n") && filled.contains("password=pat-1\n"),
        "{filled}"
    );
    // The remote accepted it: git hands it to every helper.
    ctrlgit_core::git_exec_stdin_env(&first, &["credential", "approve"], &filled, &envs(&config))
        .unwrap();

    // Another repository of the same host: answered by CtrlGit, nobody asked.
    let (again, asked) = answering(&server, fill(second.clone(), config.clone()), typed);
    assert!(asked.is_empty(), "{asked:?}");
    assert!(again.unwrap().contains("password=pat-1\n"));
    // Also for a git that may not ask (here the thread that answers questions).
    let quiet = ctrlgit_core::git_exec_stdin_env(
        &second,
        &["credential", "fill"],
        "protocol=https\nhost=dev.azure.com\n\n",
        &envs(&config),
    );
    assert!(quiet.unwrap().contains("password=pat-1\n"));
    // Another host is still asked.
    let other_host = {
        let (root, config) = (second.clone(), config.clone());
        move || {
            ctrlgit_core::git_exec_stdin_env(
                &root,
                &["credential", "fill"],
                "protocol=https\nhost=example.com\n\n",
                &envs(&config),
            )
        }
    };
    let (_, asked) = answering(&server, other_host, |_| None);
    assert_eq!(asked.len(), 1, "{asked:?}");

    // The remote refused it: forgotten, and the next command asks again.
    ctrlgit_core::git_exec_stdin_env(&second, &["credential", "reject"], &filled, &envs(&config))
        .unwrap();
    let (_, asked) = answering(&server, fill(first.clone(), config.clone()), typed);
    assert_eq!(asked.len(), 2, "{asked:?}");
    // Never in the command log.
    for entry in get_git_command_log() {
        assert!(
            !entry.command.contains("pat-1") && !entry.stderr.contains("pat-1"),
            "{}",
            entry.command
        );
    }
    drop(server);
    drop(first);
    drop(second);
}

/// A Git server over HTTP (`git http-backend` as CGI) for the bare repositories under `root`,
/// which answers only `user:password` with Basic authentication.
fn git_http_server(root: PathBuf, user: &'static str, password: &'static str) -> String {
    use base64_basic::encode;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let expected = format!("Basic {}", encode(format!("{user}:{password}").as_bytes()));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let (root, expected) = (root.clone(), expected.clone());
            std::thread::spawn(move || serve_git_http(stream, &root, &expected, user));
        }
    });
    base
}

fn serve_git_http(mut stream: std::net::TcpStream, root: &Path, expected: &str, user: &str) {
    use std::io::Read;
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let (method, target) = (
        parts.next().unwrap_or("").to_string(),
        parts.next().unwrap_or("").to_string(),
    );
    let mut headers = std::collections::HashMap::new();
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|n| n > 0) && line != "\r\n" {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
        line.clear();
    }
    let length = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    if headers.get("authorization").map(String::as_str) != Some(expected) {
        let _ = stream.write_all(
            b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"git\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let header = |name: &str| headers.get(name).cloned().unwrap_or_default();
    let mut cgi = Command::new("git")
        .arg("http-backend")
        .env("GIT_PROJECT_ROOT", root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("REQUEST_METHOD", &method)
        .env("PATH_INFO", path)
        .env("QUERY_STRING", query)
        .env("CONTENT_TYPE", header("content-type"))
        .env("CONTENT_LENGTH", length.to_string())
        .env("HTTP_CONTENT_ENCODING", header("content-encoding"))
        .env("GIT_PROTOCOL", header("git-protocol"))
        .env("REMOTE_USER", user)
        .env("REMOTE_ADDR", "127.0.0.1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    cgi.stdin.take().unwrap().write_all(&body).unwrap();
    let output = cgi.wait_with_output().unwrap().stdout;
    let split = output
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|at| (at, 4));
    let split = split.or_else(|| {
        output
            .windows(2)
            .position(|w| w == b"\n\n")
            .map(|at| (at, 2))
    });
    let (at, gap) = split.expect("CGI headers");
    let mut status = "200 OK".to_string();
    let mut response = Vec::new();
    for header in String::from_utf8_lossy(&output[..at]).lines() {
        match header.strip_prefix("Status:") {
            Some(value) => status = value.trim().to_string(),
            None => response.extend_from_slice(format!("{header}\r\n").as_bytes()),
        }
    }
    let content = &output[at + gap..];
    let mut message = format!("HTTP/1.1 {status}\r\n").into_bytes();
    message.extend_from_slice(&response);
    message.extend_from_slice(
        format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            content.len()
        )
        .as_bytes(),
    );
    message.extend_from_slice(content);
    let _ = stream.write_all(&message);
}

/// Minimal base64, to build the expected `Authorization` header.
mod base64_basic {
    pub fn encode(bytes: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(TABLE[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }
}

/// Runs plain git in `dir` for the fixtures, failing the test when it fails.
fn fixture_git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.com",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// A repository with one file and the given submodules (name, URL, commit), published as the
/// bare `<served>/<name>.git`; returns its commit.
fn publish(
    work: &Path,
    served: &Path,
    name: &str,
    submodules: &[(&str, String, String)],
) -> String {
    let dir = work.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    fixture_git(&dir, &["init", "-q"]);
    std::fs::write(dir.join(format!("{name}.txt")), name).unwrap();
    let mut gitmodules = String::new();
    for (path, url, _) in submodules {
        gitmodules.push_str(&format!(
            "[submodule \"{path}\"]\n\tpath = {path}\n\turl = {url}\n"
        ));
    }
    if !gitmodules.is_empty() {
        std::fs::write(dir.join(".gitmodules"), gitmodules).unwrap();
    }
    fixture_git(&dir, &["add", "."]);
    // After `add .`, which would drop a gitlink whose folder isn't there.
    for (path, _, commit) in submodules {
        fixture_git(
            &dir,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{commit},{path}"),
            ],
        );
    }
    fixture_git(&dir, &["commit", "-q", "-m", name]);
    fixture_git(
        &dir,
        &[
            "clone",
            "-q",
            "--bare",
            ".",
            served.join(format!("{name}.git")).to_str().unwrap(),
        ],
    );
    fixture_git(&dir, &["rev-parse", "HEAD"])
}

#[test]
fn submodules_on_the_same_host_ask_the_password_once() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir();
    let (work, served) = (dir.join("work"), dir.join("served"));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&served).unwrap();
    let base = git_http_server(served.clone(), "me", "pat-1");
    let nested = publish(&work, &served, "nested", &[]);
    let first = publish(
        &work,
        &served,
        "first",
        &[("nested", format!("{base}/nested.git"), nested)],
    );
    let second = publish(&work, &served, "second", &[]);
    publish(
        &work,
        &served,
        "main",
        &[
            ("first", format!("{base}/first.git"), first),
            ("second", format!("{base}/second.git"), second),
        ],
    );
    let config = isolated_config(&dir);
    let server = start_server();
    let typed = |kind: &PromptKind| match kind {
        PromptKind::Username { .. } => Some("me".to_string()),
        PromptKind::Password { .. } => Some("pat-1".to_string()),
        _ => None,
    };

    let clone = {
        let (dir, config, url) = (dir.clone(), config.clone(), format!("{base}/main.git"));
        move || {
            ctrlgit_core::git_exec_env(&dir, &["clone", "-q", &url, "checkout"], &envs(&config))?;
            ctrlgit_core::git_exec_env(
                dir.join("checkout"),
                &["submodule", "update", "--init", "--recursive"],
                &envs(&config),
            )
        }
    };
    let (result, asked) = answering(&server, clone, typed);
    result.expect("clone and submodules");
    let kinds: Vec<&PromptKind> = asked.iter().map(|(_, kind)| kind).collect();
    assert!(
        matches!(
            kinds.as_slice(),
            [PromptKind::Username { .. }, PromptKind::Password { .. }]
        ),
        "asked once for four repositories: {asked:?}"
    );
    let checkout = dir.join("checkout");
    assert!(
        checkout.join("first/nested/nested.txt").is_file(),
        "the nested submodule is checked out"
    );
    assert!(checkout.join("second/second.txt").is_file());

    drop(server);
    drop(dir);
}

#[test]
fn a_clone_from_an_accounts_server_uses_its_token_and_asks_once_it_is_refused() {
    use ctrlgit_core::config::{ForgeAccountConfig, IntegrationsConfig};
    use ctrlgit_core::hosting::HostingKind;
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir();
    let (work, served) = (dir.join("work"), dir.join("served"));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&served).unwrap();
    // A GitLab server: a token goes with any user name, `oauth2` as GitLab writes it.
    let base = git_http_server(served.clone(), "oauth2", "glpat-test-token");
    publish(&work, &served, "app", &[]);
    let config = isolated_config(&dir);
    let server = start_server();
    let account = |token: &str| {
        let mut integrations = IntegrationsConfig::default();
        integrations.custom_hosts.push(ForgeAccountConfig {
            host: base.clone(),
            kind: Some(HostingKind::GitLabSelfManaged),
            token: token.to_string(),
            ..ForgeAccountConfig::default()
        });
        integrations
    };
    let clone = |target: &str| {
        let (dir, config, url) = (dir.clone(), config.clone(), format!("{base}/app.git"));
        let target = target.to_string();
        move || ctrlgit_core::git_exec_env(&dir, &["clone", "-q", &url, &target], &envs(&config))
    };

    // The account's token answers: nobody is asked.
    ctrlgit_core::account_credentials::set_accounts(&account("glpat-test-token"));
    let (result, asked) = answering(&server, clone("first"), |_| None);
    result.expect("cloned with the account's token");
    assert!(asked.is_empty(), "{asked:?}");
    assert!(dir.join("first/app.txt").is_file());

    // A token the server refuses: the clone fails, and the next one asks the user.
    ctrlgit_core::account_credentials::set_accounts(&account("glpat-expired"));
    let (result, asked) = answering(&server, clone("second"), |_| None);
    assert!(result.is_err());
    assert!(asked.is_empty(), "{asked:?}");
    let typed = |kind: &PromptKind| match kind {
        PromptKind::Username { .. } => Some("oauth2".to_string()),
        PromptKind::Password { .. } => Some("glpat-test-token".to_string()),
        _ => None,
    };
    let (result, asked) = answering(&server, clone("third"), typed);
    result.expect("cloned with what was typed");
    assert_eq!(asked.len(), 2, "{asked:?}");
    // Never in the command log.
    for entry in get_git_command_log() {
        assert!(
            !entry.command.contains("glpat-") && !entry.stderr.contains("glpat-"),
            "{}",
            entry.command
        );
    }

    ctrlgit_core::account_credentials::set_accounts(&IntegrationsConfig::default());
    drop(server);
    drop(dir);
}

/// The real keychain under a service of this test process's own, set once for all its tests:
/// what they save, read and forget is never the credentials of the machine's user.
fn use_the_test_keychain_service() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let service = format!("CtrlGit-test-{}", std::process::id());
        assert!(ctrlgit_core::credential_cache::use_keychain_service_for_tests(service));
    });
}

/// Against the real keychain (ignored as above): an SSH passphrase's entry, named by the key's
/// fingerprint (`/`, `+`, `:` in it), is written, read back and deleted as any other.
/// `cargo test -p ctrlgit --test askpass -- --ignored a_passphrase_entry`
#[test]
#[ignore]
fn a_passphrase_entry_is_written_read_and_deleted_in_the_system_keychain() {
    use ctrlgit_core::credential_cache::{Keychain, SystemKeychain};
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use_the_test_keychain_service();
    let entry = "ssh-passphrase:SHA256:rR/EGkX+uafcSgNLZo7apVdov3K3vPOamgOk10gAJWs";
    struct DeleteIt(&'static str);
    impl Drop for DeleteIt {
        fn drop(&mut self) {
            let _ = SystemKeychain.delete(self.0);
        }
    }
    let _delete = DeleteIt(entry);
    SystemKeychain
        .write(entry, "correct horse battery")
        .expect("written");
    assert_eq!(
        SystemKeychain.read(entry).expect("read").as_deref(),
        Some("correct horse battery")
    );
    SystemKeychain.delete(entry).expect("deleted");
    assert_eq!(SystemKeychain.read(entry).expect("read"), None);
}

/// Against the real keychain of the machine (a Secret Service on Linux, the Keychain on macOS,
/// the Credential Manager on Windows): ignored where there is none, as on CI.
/// `cargo test -p ctrlgit --test askpass -- --ignored saved_in_the_system_keychain`
/// Under a keychain service of its own: it ends by forgetting every saved credential, which
/// under CtrlGit's own service would be those of the machine's user.
#[test]
#[ignore]
fn a_credential_saved_in_the_system_keychain_is_not_asked_after_a_restart() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use_the_test_keychain_service();
    let service = format!("CtrlGit-test-{}", std::process::id());
    // A test stopped halfway would leave its entries under a service no later run uses (the
    // process id is in its name): they go when it ends, whatever happened. The service is the
    // test's own, so this forgets nothing of the user's.
    struct ForgetTheTestEntries;
    impl Drop for ForgetTheTestEntries {
        fn drop(&mut self) {
            let _ = ctrlgit_core::credential_cache::CredentialCache::default()
                .forget_all(&ctrlgit_core::credential_cache::SystemKeychain);
        }
    }
    let _forget = ForgetTheTestEntries;
    let dir = temp_dir();
    init_repo(&dir);
    let config = isolated_config(&dir);
    // A host of its own, so the test touches no real entry.
    let host = format!("ctrlgit-test-{}.invalid", std::process::id());
    let request = format!("protocol=https\nhost={host}\n\n");
    let fill = |root: PathBuf, config: Vec<(String, String)>, request: String| {
        move || {
            ctrlgit_core::git_exec_stdin_env(
                &root,
                &["credential", "fill"],
                &request,
                &envs(&config),
            )
        }
    };
    ctrlgit_core::askpass::set_save_credentials(true);

    let server = start_server();
    let (filled, asked) = answering(
        &server,
        fill(dir.clone(), config.clone(), request.clone()),
        |kind| match kind {
            PromptKind::Username { .. } => Some("me".into()),
            PromptKind::Password { .. } => Some("keychain-pat".into()),
            _ => None,
        },
    );
    assert_eq!(asked.len(), 2);
    let filled = filled.unwrap();
    ctrlgit_core::git_exec_stdin_env(&dir, &["credential", "approve"], &filled, &envs(&config))
        .unwrap();
    drop(server);

    // CtrlGit restarted: its memory is empty, the keychain answers.
    let server = start_server();
    let (again, asked) = answering(
        &server,
        fill(dir.clone(), config.clone(), request.clone()),
        |_| None,
    );
    assert!(asked.is_empty(), "{asked:?}");
    assert!(again.unwrap().contains("password=keychain-pat\n"));

    // Forgotten: asked again, in this session and the next.
    let (tx, rx) = std::sync::mpsc::channel();
    server.forget_credentials(move |result| tx.send(result).unwrap());
    rx.recv_timeout(Duration::from_secs(30))
        .unwrap()
        .expect("forget");
    drop(server);
    let server = start_server();
    let (_, asked) = answering(&server, fill(dir.clone(), config.clone(), request), |_| {
        None
    });
    assert_eq!(asked.len(), 1, "{asked:?}");
    ctrlgit_core::askpass::set_save_credentials(false);
    drop(server);
    drop(dir);
    // Nothing of the test is left in the keychain: not even the list of saved entries.
    use ctrlgit_core::credential_cache::{Keychain, SystemKeychain};
    assert_eq!(
        SystemKeychain.read("git:saved"),
        Ok(None),
        "left in {service}"
    );
}

/// Puts the SSH settings and the remembered passphrases back as they were, whatever the test did.
struct SshReset;
impl Drop for SshReset {
    fn drop(&mut self) {
        use ctrlgit_core::ssh::passphrase::{self, PassphraseStorage};
        passphrase::set_storage(PassphraseStorage::Ask);
        passphrase::forget_session();
        ctrlgit_core::ssh::set_ssh("system", "", "ask");
    }
}

/// The SSH settings with CtrlGit's `key`, or `None` for the System mode, and the passphrase
/// choice, applied as the window applies them every frame.
fn apply_ssh(key: Option<&Path>, storage: ctrlgit_core::ssh::passphrase::PassphraseStorage) {
    match key {
        Some(key) => ctrlgit_core::ssh::set_ssh("ctrlgitKey", &key.to_string_lossy(), "yes"),
        None => ctrlgit_core::ssh::set_ssh("system", "", "yes"),
    }
    ctrlgit_core::ssh::passphrase::set_storage(storage);
}

/// A git alias asking as ssh does: `$SSH_ASKPASS` with ssh's question for the key at `path`.
fn asking_for_key(path: &str) -> String {
    format!("alias.askkey=!\"$SSH_ASKPASS\" \"Enter passphrase for key '{path}': \"")
}

/// Where a test's key goes, in `dir`: a path ssh names whole in its question, or the test says
/// why it can't pass instead of waiting for a passphrase never known to be for that key.
fn key_path(dir: &Path) -> PathBuf {
    let key = dir.join("id_ed25519");
    assert!(
        slashed(&key).len() <= 100,
        "ssh cuts the key's path at 100 bytes in its question: run with a shorter TMP ({})",
        key.display()
    );
    key
}

/// `path` with forward slashes, as CtrlGit gives it to ssh on Windows.
fn slashed(path: &Path) -> String {
    path.to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

/// Waits for a passphrase typed in the dialog to be checked against its key and remembered: that
/// happens after the answer went to ssh.
fn wait_until_kept(count: usize) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while ctrlgit_core::ssh::passphrase::kept_count() < count {
        assert!(
            Instant::now() < deadline,
            "the passphrase was not remembered"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// With *Remember until CtrlGit closes*, the passphrase of a key — the user's own key in the
/// System mode as much as CtrlGit's key — is remembered once typed and checked, answers ssh's
/// question for that key without a dialog, in a background fetch too (which still can't ask
/// anything else), and is forgotten with *Ask every time*.
#[test]
fn a_kept_passphrase_answers_ssh_for_its_key_only_and_the_background_fetch_too() {
    use ctrlgit_core::ssh::passphrase::{self, PassphraseStorage};
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _reset = SshReset;
    let dir = temp_dir();
    init_repo(&dir);
    // The user's own key: the System mode, ssh finds it by itself.
    let own = key_path(&dir);
    ctrlgit_core::ssh::keys::generate_ed25519(&own, "test", "correct horse").expect("a key");
    apply_ssh(None, PassphraseStorage::Session);
    let server = start_server();
    let ours = asking_for_key(&slashed(&own));
    let in_ctrlgit = |alias: String, typed: &'static str| {
        let root = dir.clone();
        answering(
            &server,
            move || git_exec(&root, &["-c", &alias, "askkey"]),
            move |_| Some(typed.to_string()),
        )
    };
    let unattended = |alias: String| {
        let root = dir.clone();
        answering(
            &server,
            move || git_exec_without_prompts(&root, &["-c", &alias, "askkey"]),
            |_| Some("typed".into()),
        )
    };

    // A wrong passphrase goes to ssh but is not remembered: the next question shows the dialog.
    let (result, asked) = in_ctrlgit(ours.clone(), "wrong horse");
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(result.expect("answered").trim(), "wrong horse");
    let (result, asked) = in_ctrlgit(ours.clone(), "correct horse");
    assert_eq!(asked.len(), 1, "the wrong one was remembered: {asked:?}");
    assert_eq!(result.expect("answered").trim(), "correct horse");
    wait_until_kept(1);

    // Remembered: no dialog, for a command of the user's and for the background fetch.
    let (result, asked) = in_ctrlgit(ours.clone(), "typed again");
    assert!(asked.is_empty(), "{asked:?}");
    assert_eq!(result.expect("answered").trim(), "correct horse");
    let (result, asked) = unattended(ours.clone());
    assert!(asked.is_empty(), "{asked:?}");
    assert_eq!(
        result.expect("answered in the background").trim(),
        "correct horse"
    );
    // Git for Windows' ssh names the same file as /d/…: the same key.
    #[cfg(windows)]
    {
        let text = slashed(&own);
        let msys = format!("/{}{}", text[..1].to_lowercase(), &text[2..]);
        let (result, asked) = unattended(asking_for_key(&msys));
        assert!(asked.is_empty(), "{asked:?}");
        assert_eq!(result.expect("the same key").trim(), "correct horse");
    }

    // CtrlGit's key too, alongside: each key its own passphrase.
    let ctrlgit = dir.join("ctrlgit_ed25519");
    ctrlgit_core::ssh::keys::generate_ed25519(&ctrlgit, "test", "battery staple").expect("a key");
    apply_ssh(Some(&ctrlgit), PassphraseStorage::Session);
    let (_, asked) = in_ctrlgit(asking_for_key(&slashed(&ctrlgit)), "battery staple");
    assert_eq!(asked.len(), 1, "{asked:?}");
    wait_until_kept(2);
    let (result, _) = unattended(asking_for_key(&slashed(&ctrlgit)));
    assert_eq!(result.expect("answered").trim(), "battery staple");
    let (result, _) = unattended(ours.clone());
    assert_eq!(result.expect("answered").trim(), "correct horse");
    // ssh of the background fetch is not in batch mode, which would not ask askpass.
    let ssh_command = git_exec_without_prompts(
        &dir,
        &["-c", "alias.seen=!printf '%s' \"$GIT_SSH_COMMAND\"", "seen"],
    )
    .unwrap();
    assert!(
        ssh_command.contains("IdentitiesOnly=yes") && !ssh_command.contains("BatchMode"),
        "{ssh_command}"
    );

    // A key nothing is remembered for, or anything else, is refused in the background and
    // never shown.
    let (result, asked) = unattended(asking_for_key(&slashed(&dir.join("id_other"))));
    assert!(asked.is_empty(), "{asked:?}");
    assert!(result.is_err(), "another key got an answer: {result:?}");
    let username = "alias.askkey=!\"$SSH_ASKPASS\" \"Username for 'https://example.invalid': \"";
    let (result, asked) = unattended(username.to_string());
    assert!(asked.is_empty(), "{asked:?}");
    assert!(result.is_err(), "a user name was answered: {result:?}");

    // Ask every time: forgotten, and the background fetch is back to batch mode.
    passphrase::set_storage(PassphraseStorage::Ask);
    assert_eq!(passphrase::kept_count(), 0);
    let (result, asked) = unattended(ours);
    assert!(asked.is_empty(), "{asked:?}");
    assert!(
        result.is_err(),
        "answered after being forgotten: {result:?}"
    );
    let ssh_command = git_exec_without_prompts(
        &dir,
        &["-c", "alias.seen=!printf '%s' \"$GIT_SSH_COMMAND\"", "seen"],
    )
    .unwrap();
    assert!(ssh_command.contains("BatchMode=yes"), "{ssh_command}");
    drop(server);
    drop(dir);
}

/// A keychain in memory: tests never reach the system's.
#[derive(Clone, Default)]
struct MemoryKeychain(Arc<Mutex<std::collections::BTreeMap<String, String>>>);

impl ctrlgit_core::credential_cache::Keychain for MemoryKeychain {
    fn read(&self, account: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(account).cloned())
    }
    fn write(&self, account: &str, secret: &str) -> Result<(), String> {
        self.0
            .lock()
            .unwrap()
            .insert(account.to_string(), secret.to_string());
        Ok(())
    }
    fn delete(&self, account: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(account);
        Ok(())
    }
}

/// With *Remember in the system keychain*, a passphrase is saved there only once it opened the
/// key, and read back after a restart — the first time ssh asks for that key — only if it still
/// opens it: a saved one that no longer does is deleted, and the user is asked again. Moving
/// into the keychain saves what memory holds, checked again; out of it deletes the saved
/// copies; *Forget* deletes them too. The choice made in the dialog counts at once.
#[test]
fn a_passphrase_in_the_keychain_is_checked_before_it_is_saved_and_when_it_is_read_back() {
    use ctrlgit_core::ssh::passphrase::{self, PassphraseStorage};
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _reset = SshReset;
    let keychain = MemoryKeychain::default();
    ctrlgit_core::secrets::use_keychain(Box::new(keychain.clone()));
    let dir = temp_dir();
    init_repo(&dir);
    let key = key_path(&dir);
    ctrlgit_core::ssh::keys::generate_ed25519(&key, "test", "correct horse").expect("a key");
    let entry = format!(
        "ssh-passphrase:{}",
        ctrlgit_core::ssh::keys::read_public_key(&key)
            .expect("the key")
            .fingerprint
    );
    let ask = asking_for_key(&slashed(&key));
    let server = start_server();
    let settle = || {
        passphrase::settle(Duration::from_secs(30));
        ctrlgit_core::secrets::flush(Duration::from_secs(10));
    };
    let saved = || keychain.0.lock().unwrap().get(&entry).cloned();
    let in_ctrlgit = |typed: &'static str, remember: Option<PassphraseStorage>| {
        let (root, alias) = (dir.clone(), ask.clone());
        let worker = std::thread::spawn(move || git_exec(&root, &["-c", &alias, "askkey"]));
        let mut asked = 0;
        let deadline = Instant::now() + Duration::from_secs(60);
        while !worker.is_finished() {
            assert!(Instant::now() < deadline, "git did not finish");
            match server.next_request() {
                // As the dialog does: with the choice it shows, or as the settings say.
                Some(request) => {
                    asked += 1;
                    match remember {
                        Some(remember) => request.answer_remembering(typed.into(), remember),
                        None => request.answer(typed.into()),
                    }
                }
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        (worker.join().unwrap(), asked)
    };
    let unattended = || {
        let (root, alias) = (dir.clone(), ask.clone());
        answering(
            &server,
            move || git_exec_without_prompts(&root, &["-c", &alias, "askkey"]),
            |_| Some("typed".into()),
        )
    };

    apply_ssh(None, PassphraseStorage::Keychain);
    settle();
    assert_eq!(passphrase::kept_count(), 0, "nothing saved yet");

    // A wrong passphrase reaches neither the memory nor the keychain.
    let (_, asked) = in_ctrlgit("wrong horse", None);
    assert_eq!(asked, 1);
    settle();
    assert_eq!(passphrase::kept_count(), 0);
    assert_eq!(saved(), None);

    // The right one, checked against the key (after the answer went to ssh), is kept and saved.
    let (_, asked) = in_ctrlgit("correct horse", None);
    assert_eq!(asked, 1);
    wait_until_kept(1);
    settle();
    assert_eq!(saved().as_deref(), Some("correct horse"));

    // As after a restart: memory empty; the background fetch reads it back from the keychain,
    // checks it opens the key, and uses it without any dialog.
    passphrase::forget_session();
    let (result, asked) = unattended();
    assert!(asked.is_empty(), "{asked:?}");
    assert_eq!(result.expect("answered").trim(), "correct horse");
    assert_eq!(passphrase::kept_count(), 1, "kept once read back");

    // A saved passphrase that no longer opens the key (the file was replaced, say) is not used
    // and is deleted: the user is asked again.
    ctrlgit_core::secrets::set_secret(&entry, Some("stale horse"));
    settle();
    passphrase::forget_session();
    let (result, asked) = unattended();
    assert!(asked.is_empty() && result.is_err(), "{asked:?} {result:?}");
    settle();
    assert_eq!(saved(), None, "a stale passphrase stayed in the keychain");
    assert_eq!(passphrase::kept_count(), 0, "a stale passphrase was used");

    // Until CtrlGit closes: typed again, kept in memory only. Back to the keychain: checked
    // again and saved. Out of it: deleted there, kept in memory.
    apply_ssh(None, PassphraseStorage::Session);
    let (_, asked) = in_ctrlgit("correct horse", None);
    assert_eq!(asked, 1);
    wait_until_kept(1);
    settle();
    assert_eq!(saved(), None, "saved while only the session was chosen");
    apply_ssh(None, PassphraseStorage::Keychain);
    settle();
    assert_eq!(saved().as_deref(), Some("correct horse"));
    apply_ssh(None, PassphraseStorage::Session);
    settle();
    assert_eq!(
        saved(),
        None,
        "left in the keychain after choosing the session"
    );
    assert_eq!(passphrase::kept_count(), 1);

    // Forget: gone from memory and from the keychain.
    apply_ssh(None, PassphraseStorage::Keychain);
    settle();
    assert_eq!(saved().as_deref(), Some("correct horse"));
    passphrase::forget();
    settle();
    assert_eq!(passphrase::kept_count(), 0);
    assert_eq!(saved(), None);

    // Chosen in the dialog while the settings say Ask: remembered at once, and saved once the
    // settings follow the choice, as the window makes them.
    apply_ssh(None, PassphraseStorage::Ask);
    let (_, asked) = in_ctrlgit("correct horse", Some(PassphraseStorage::Keychain));
    assert_eq!(asked, 1);
    wait_until_kept(1);
    passphrase::set_storage(PassphraseStorage::Keychain);
    settle();
    assert_eq!(saved().as_deref(), Some("correct horse"));
    passphrase::forget();
    settle();
    drop(server);
    drop(dir);
}

/// Git for Windows asks "Should I try again?" about a file another program holds open through
/// the program in `GIT_ASK_YESNO`, and reads only its exit code, 0 for yes (review 2026-11-20,
/// phase 5). The git CtrlGit starts gets CtrlGit there, with a name for the command; a git that
/// may not ask gets neither, and answers no by itself. An alias asks as Git for Windows does, so
/// this runs on every system (other gits never read the variable).
#[test]
fn a_retry_on_a_file_in_use_is_asked_in_ctrlgit_and_answered_by_the_exit_code() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir();
    init_repo(&dir);
    let server = start_server();
    const RETRY: &str = "alias.retry=!\"$GIT_ASK_YESNO\" \"Unlink of file 'dir/b.txt' failed. Should I try again?\" && echo retried || echo skipped";
    for (answer, expected) in [(Some("yes"), "retried"), (None, "skipped")] {
        let root = dir.clone();
        let (result, asked) = answering(
            &server,
            move || git_exec(&root, &["-c", RETRY, "retry"]),
            |_| answer.map(str::to_string),
        );
        assert_eq!(result.unwrap().trim(), expected);
        assert!(
            matches!(&asked[..], [(_, PromptKind::Retry { path, folder: false, git_file: false })] if path == "dir/b.txt"),
            "{asked:?}"
        );
    }

    // Each command has its own name, which Skip All goes by.
    const COMMAND: &str = "alias.command=!printf '%s' \"$CTRLGIT_ASKPASS_COMMAND\"";
    let first = git_exec(&dir, &["-c", COMMAND, "command"]);
    let second = git_exec(&dir, &["-c", COMMAND, "command"]);
    // On the answering thread git may not ask: started from another one, as the window does.
    let (first, second) = (first.unwrap_or_default(), second.unwrap_or_default());
    let root = dir.clone();
    let (named, _) = answering(
        &server,
        move || {
            (
                git_exec(&root, &["-c", COMMAND, "command"]).unwrap(),
                git_exec(&root, &["-c", COMMAND, "command"]).unwrap(),
            )
        },
        |_| None,
    );
    assert!(
        first.is_empty() && second.is_empty(),
        "the answering thread's git got a command name: {first:?} {second:?}"
    );
    assert!(
        !named.0.is_empty() && named.0 != named.1,
        "two commands, two names: {named:?}"
    );

    let root = dir.clone();
    let (unattended, asked) = answering(
        &server,
        move || {
            git_exec_without_prompts(
                &root,
                &[
                    "-c",
                    "alias.seen=!printf '%s' \"${GIT_ASK_YESNO-unset}\"",
                    "seen",
                ],
            )
        },
        |_| Some("yes".into()),
    );
    assert_eq!(unattended.unwrap(), "unset", "a git that may not ask");
    assert!(asked.is_empty(), "{asked:?}");
    drop(server);
    drop(dir);
}

/// With Git for Windows and a file really open (read sharing only, as Excel opens it): the
/// checkout asks through CtrlGit; the user closes the file and retries, and the branch is checked
/// out whole. Skipped, the checkout is what it was before: git goes on, and CtrlGit says which
/// file it could not update (`tests/file_in_use.rs` in ctrlgit-core).
#[cfg(windows)]
#[test]
fn a_checkout_with_a_file_in_use_is_finished_once_the_file_is_closed_and_retried() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir();
    fixture_git(&dir, &["init", "-q"]);
    fixture_git(&dir, &["config", "core.autocrlf", "false"]);
    std::fs::create_dir_all(dir.join("dir")).unwrap();
    std::fs::write(dir.join("dir/b.txt"), "main\n").unwrap();
    fixture_git(&dir, &["add", "-A"]);
    fixture_git(&dir, &["commit", "-qm", "main"]);
    fixture_git(&dir, &["checkout", "-qb", "other"]);
    std::fs::write(dir.join("dir/b.txt"), "other\n").unwrap();
    fixture_git(&dir, &["commit", "-qam", "other"]);
    fixture_git(&dir, &["checkout", "-q", "main"]);
    let root = ctrlgit_core::git::discover::canonical_path(&dir)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let open = || {
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(dir.join("dir/b.txt"))
            .expect("open the file without sharing its deletion")
    };
    let server = start_server();

    // Retry once the file is closed: the whole branch.
    let mut in_use = Some(open());
    let checkout_root = root.clone();
    let (result, asked) = answering(
        &server,
        move || ctrlgit_core::ops::checkout(&checkout_root, "other"),
        |kind| {
            assert!(
                matches!(kind, PromptKind::Retry { path, .. } if path == "dir/b.txt"),
                "{kind:?}"
            );
            drop(in_use.take());
            Some("yes".into())
        },
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(
        std::fs::read_to_string(dir.join("dir/b.txt")).unwrap(),
        "other\n"
    );
    assert_eq!(fixture_git(&dir, &["status", "--porcelain"]), "");

    // Skipped: half done, and said so.
    fixture_git(&dir, &["checkout", "-q", "main"]);
    let in_use = open();
    let checkout_root = root.clone();
    let (result, asked) = answering(
        &server,
        move || ctrlgit_core::ops::checkout(&checkout_root, "other"),
        |_| None,
    );
    drop(in_use);
    assert_eq!(asked.len(), 1, "{asked:?}");
    let error = result
        .expect_err("a checkout git left half done")
        .to_string();
    assert!(
        error.contains("'dir/b.txt' could not be updated"),
        "{error}"
    );
    assert_eq!(
        fixture_git(&dir, &["rev-parse", "--abbrev-ref", "HEAD"]),
        "other"
    );
    drop(server);
    drop(dir);
}

/// Waits for the next question, while `git` runs.
fn next_question(server: &AskpassServer) -> ctrlgit_core::askpass::AskpassRequest {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(request) = server.next_request() {
            return request;
        }
        assert!(Instant::now() < deadline, "git asked nothing");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Waits until `request` is withdrawn: the askpass client that asked it is gone.
fn withdrawn_in_time(request: &ctrlgit_core::askpass::AskpassRequest) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !request.withdrawn() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// The Windows pass of 26/11/2026, W5: a question stayed open once the git that asked it was
/// stopped by *Cancel*, waiting for an answer nobody would read. The askpass client goes with
/// its git, and the question is withdrawn; an answer given after that reaches nobody.
#[test]
fn a_question_is_withdrawn_when_its_git_is_cancelled() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir();
    init_repo(&dir);
    let (url, _) = password_protected_remote();
    let server = start_server();
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let (root, stop) = (dir.clone(), cancel.clone());
    let git = std::thread::spawn(move || {
        ctrlgit_core::git::exec::cancellable(stop, || {
            git_exec(&root, &["-c", "credential.helper=", "ls-remote", &url])
        })
    });
    let request = next_question(&server);
    assert!(matches!(request.kind, PromptKind::Username { .. }));
    assert!(!request.withdrawn());
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let result = git.join().unwrap();
    assert!(
        result
            .as_ref()
            .is_err_and(|e| ctrlgit_core::git::exec::is_cancelled(&e.to_string())),
        "{result:?}"
    );
    assert!(withdrawn_in_time(&request), "the question is still open");
    request.answer("too late".to_string());
    drop(server);
    drop(dir);
}
