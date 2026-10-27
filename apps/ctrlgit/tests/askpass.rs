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

fn temp_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("cg_askpass_{name}_{}_{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Started on the test thread, which answers: the git it runs itself may not ask.
fn start_server() -> AskpassServer {
    AskpassServer::start(Some(PathBuf::from(env!("CARGO_BIN_EXE_ctrlgit"))), || {}).expect("start the askpass server")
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
        assert!(Instant::now() < deadline, "git did not finish; asked so far: {asked:?}");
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
    let status = Command::new("git").args(["init", "-q"]).current_dir(dir).status().unwrap();
    assert!(status.success());
}

#[test]
fn an_https_remote_asks_the_user_name_and_password_in_ctrlgit() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("https");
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
            &PromptKind::Username { url: host.to_string() },
            &PromptKind::Password { account: host.replace("http://", "http://me@") },
        ]
    );
    // git sent what was typed: base64 of "me:s3cret-pw".
    assert!(seen.lock().unwrap().contains(&"Basic bWU6czNjcmV0LXB3".to_string()), "{:?}", seen.lock().unwrap());
    let error = result.expect_err("the server refuses every password").to_string();
    assert!(error.contains("Authentication failed"), "{error}");
    // Nothing typed is in the command log.
    for entry in get_git_command_log() {
        for text in [&entry.command, &entry.stdout, &entry.stderr] {
            assert!(!text.contains("s3cret-pw") && !text.contains("bWU6czNjcmV0LXB3"), "{text}");
        }
    }

    // Cancelled: git stops at once, as when a terminal prompt gets no answer.
    let root = dir.clone();
    let (result, asked) = answering(&server, move || git_exec(&root, &["-c", "credential.helper=", "ls-remote", &url]), |_| None);
    assert_eq!(asked.len(), 1);
    assert!(result.unwrap_err().to_string().contains("could not read Username"));
    drop(server);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_background_fetch_and_the_answering_thread_never_ask() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("background");
    init_repo(&dir);
    let (url, seen) = password_protected_remote();
    let server = start_server();

    let root = dir.clone();
    let remote = url.clone();
    let (result, asked) = answering(
        &server,
        move || git_exec_without_prompts(&root, &["-c", "credential.helper=", "ls-remote", &remote]),
        |_| Some("should not be asked".into()),
    );
    assert!(asked.is_empty(), "{asked:?}");
    assert!(result.unwrap_err().to_string().contains("could not read Username"));

    // The thread that answers would wait for itself.
    let result = git_exec(&dir, &["-c", "credential.helper=", "ls-remote", &url]);
    assert!(result.unwrap_err().to_string().contains("could not read Username"));
    assert!(server.next_request().is_none());
    assert!(seen.lock().unwrap().is_empty());
    drop(server);
    let _ = std::fs::remove_dir_all(dir);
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
    let dir = temp_dir("ssh");
    init_repo(&dir);
    let created = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "correct horse", "-C", "test", "-f", "id_test"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(created.status.success(), "{}", String::from_utf8_lossy(&created.stderr));
    let server = start_server();

    // ssh-keygen reads a passphrase as ssh does; run by git, it gets the environment git gets.
    let read_key = |root: PathBuf| move || git_exec(&root, &["-c", "alias.pubkey=!ssh-keygen -y -f id_test", "pubkey"]);
    let (result, asked) = answering(&server, read_key(dir.clone()), |kind| {
        matches!(kind, PromptKind::Passphrase { .. }).then(|| "correct horse".to_string())
    });
    assert!(matches!(asked.as_slice(), [(_, PromptKind::Passphrase { .. })]), "{asked:?}");
    assert!(result.expect("the key opens").starts_with("ssh-ed25519 "));

    // Without prompts ssh-keygen can't ask, here or on a terminal.
    let root = dir.clone();
    let (result, asked) = answering(
        &server,
        move || git_exec_without_prompts(&root, &["-c", "alias.pubkey=!ssh-keygen -y -f id_test", "pubkey"]),
        |_| Some("correct horse".into()),
    );
    assert!(asked.is_empty(), "{asked:?}");
    assert!(result.is_err());
    drop(server);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_the_holder_of_the_token_is_answered() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let server = start_server();
    let mut stranger = server.endpoint().clone();
    stranger.token = "0".repeat(64);
    let asked = std::thread::spawn(move || ctrlgit_core::askpass::ask(&stranger, "Password for 'https://x': ", None));
    std::thread::sleep(Duration::from_millis(300));
    assert!(server.next_request().is_none());
    assert!(asked.join().unwrap().is_err(), "the connection is closed without an answer");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let socket_dir = Path::new(&server.endpoint().address).parent().unwrap().to_path_buf();
        let mode = std::fs::metadata(&socket_dir).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "only the user may open the socket's folder");
        drop(server);
        assert!(!socket_dir.exists(), "the socket and its folder go with the server");
    }
}
