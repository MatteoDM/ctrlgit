//! Answers the questions git and ssh ask while they run — the user name and password of an HTTPS
//! remote, the passphrase of an SSH key, whether to trust an SSH host met for the first time —
//! with a dialog in the CtrlGit window, as VS Code, GitKraken and Fork do.
//!
//! git and ssh run a program for each question (`GIT_ASKPASS`, `SSH_ASKPASS`), with the question
//! as its only argument, and read the answer from its standard output. That program is the
//! CtrlGit executable itself: started with [`SOCKET_ENV`] set, it runs [`run_as_askpass`]
//! instead of the window, hands the question to the CtrlGit that started git over a private
//! socket, and prints the answer. The socket is a Unix socket in a folder only the user can open
//! (`0700`, created new); on Windows a loopback TCP port. Either way the client must present a
//! random token that only the git processes CtrlGit starts are given.
//!
//! Nothing typed in the dialog is logged — not in the command log, not in the debug log — and
//! answers are overwritten once sent.
//!
//! Only commands the user started may ask. The periodic fetch and the reads that follow it run
//! with prompts forbidden ([`forbid_prompts`]), and so does any git started on the thread that
//! answers the questions, which would otherwise wait for itself.

use crossbeam_channel::{Receiver, Sender};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::ThreadId;
use std::time::Duration;

/// Where the askpass client finds the CtrlGit that asks: a socket path, or `127.0.0.1:port` on
/// Windows. Its presence is what makes the executable run as the askpass client.
pub const SOCKET_ENV: &str = "CTRLGIT_ASKPASS_SOCKET";
/// The token the client presents, so that no other program can ask the user in CtrlGit's name.
pub const TOKEN_ENV: &str = "CTRLGIT_ASKPASS_TOKEN";

/// A question or an answer longer than this is not one.
const MAX_MESSAGE: u64 = 64 * 1024;

/// What git or ssh asks, read from the question it passes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptKind {
    /// git asks for the user name of an HTTPS remote.
    Username { url: String },
    /// git asks for the password of an HTTPS remote, or ssh for the password of an account.
    Password { account: String },
    /// ssh asks for the passphrase (or the PIN) of a key.
    Passphrase { key: String },
    /// ssh meets a host it has never connected to: `yes` adds its key to `known_hosts`.
    HostKey { host: String, fingerprint: String, details: String },
    /// A yes/no question: `SSH_ASKPASS_PROMPT=confirm` (a key added with `ssh-add -c`), or
    /// ssh asking again for `yes` or `no`.
    Confirm,
    /// ssh only tells something and waits for no answer (`SSH_ASKPASS_PROMPT=none`: touch the
    /// security key).
    Notice,
    /// Any other question; `secret` hides what is typed.
    Other { secret: bool },
}

impl PromptKind {
    /// Whether what is typed must be hidden.
    pub fn is_secret(&self) -> bool {
        match self {
            PromptKind::Password { .. } | PromptKind::Passphrase { .. } => true,
            PromptKind::Other { secret } => *secret,
            _ => false,
        }
    }
}

/// Reads what is asked from the question git or ssh passes, and `SSH_ASKPASS_PROMPT`.
pub fn classify(prompt: &str, hint: Option<&str>) -> PromptKind {
    match hint {
        Some("none") => return PromptKind::Notice,
        Some("confirm") => return PromptKind::Confirm,
        _ => {}
    }
    let text = prompt.trim();
    let lower = text.to_lowercase();
    // git: "Username for 'https://host': ", "Password for 'https://user@host': ".
    if let Some(rest) = text.strip_prefix("Username for ") {
        return PromptKind::Username { url: quoted(rest).unwrap_or_else(|| unquoted(rest)) };
    }
    if let Some(rest) = text.strip_prefix("Password for ") {
        return PromptKind::Password { account: quoted(rest).unwrap_or_else(|| unquoted(rest)) };
    }
    // ssh: "The authenticity of host 'h (1.2.3.4)' can't be established.\nED25519 key fingerprint
    // is SHA256:….\n…\nAre you sure you want to continue connecting (yes/no/[fingerprint])? "
    if lower.contains("continue connecting (yes/no") {
        let host = text
            .lines()
            .find_map(|line| line.strip_prefix("The authenticity of host ").and_then(quoted))
            .or_else(|| quoted(text))
            .unwrap_or_default();
        let fingerprint = text
            .lines()
            .find_map(|line| line.split_once("key fingerprint is ").map(|(_, fp)| fp.trim().trim_end_matches('.').to_string()))
            .unwrap_or_default();
        let details = text
            .lines()
            .filter(|line| !line.to_lowercase().contains("continue connecting (yes/no"))
            .collect::<Vec<_>>()
            .join("\n");
        return PromptKind::HostKey { host, fingerprint, details };
    }
    // ssh, after an answer it did not understand: "Please type 'yes' or 'no': ".
    if lower.contains("type 'yes'") {
        return PromptKind::Confirm;
    }
    // ssh: "Enter passphrase for key '/home/me/.ssh/id_ed25519': ", "Enter PIN for ED25519-SK
    // key …: "; ssh-keygen: "Enter passphrase: ".
    if lower.contains("passphrase") || lower.starts_with("enter pin") {
        return PromptKind::Passphrase { key: quoted(text).unwrap_or_default() };
    }
    // ssh: "git@host's password: ".
    if let Some(account) = text.strip_suffix("'s password:") {
        return PromptKind::Password { account: account.to_string() };
    }
    // Shown in clear only what is clearly not a secret.
    PromptKind::Other { secret: !lower.contains("username") && !lower.contains("user name") }
}

/// The text between the first pair of quotes (`'` or `"`) in `text`.
fn quoted(text: &str) -> Option<String> {
    let start = text.find(['\'', '"'])?;
    let quote = text[start..].chars().next()?;
    let rest = &text[start + 1..];
    rest.find(quote).map(|end| rest[..end].to_string())
}

fn unquoted(text: &str) -> String {
    text.trim().trim_end_matches(':').trim().to_string()
}

/// A question waiting for the user. Dropping it unanswered cancels it.
#[derive(Debug)]
pub struct AskpassRequest {
    /// The question exactly as git or ssh asked it.
    pub prompt: String,
    pub kind: PromptKind,
    reply: Sender<Option<String>>,
}

impl AskpassRequest {
    /// Hands `answer` to the program that asked; it is overwritten once sent.
    pub fn answer(self, answer: String) {
        let _ = self.reply.send(Some(answer));
    }

    /// The user declined: git stops with "could not read Username", ssh skips the key.
    pub fn cancel(self) {
        let _ = self.reply.send(None);
    }

    /// Answers a yes/no question. ssh asks a host key question again until it reads `yes` or
    /// `no`, so `no` is written; a `confirm` question is declined by failing, as ssh-askpass does.
    pub fn confirm(self, yes: bool) {
        let typed = matches!(self.kind, PromptKind::HostKey { .. }) || self.prompt.contains("'no'");
        match (yes, typed) {
            (true, _) => self.answer("yes".to_string()),
            (false, true) => self.answer("no".to_string()),
            (false, false) => self.cancel(),
        }
    }

    /// A question used in a test, answered through `reply`.
    pub fn for_test(prompt: &str) -> (Self, Receiver<Option<String>>) {
        let (reply, answers) = crossbeam_channel::bounded(1);
        (Self { prompt: prompt.to_string(), kind: classify(prompt, None), reply }, answers)
    }
}

/// Where the askpass client connects, and the token it presents.
#[derive(Clone)]
pub struct Endpoint {
    pub address: String,
    pub token: String,
}

impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoint").field("address", &self.address).finish_non_exhaustive()
    }
}

/// The running server, as the git processes started from now on are told about it.
struct Active {
    program: Option<PathBuf>,
    endpoint: Endpoint,
    /// The thread that answers the questions: a git it starts must not ask.
    answering: ThreadId,
}

static ACTIVE: RwLock<Option<Active>> = RwLock::new(None);

/// Receives the questions of the git processes CtrlGit starts. Created by the thread that
/// shows them ([`AskpassServer::next_request`]); dropping it stops it and removes its socket.
pub struct AskpassServer {
    requests: Receiver<AskpassRequest>,
    endpoint: Endpoint,
    stop: Arc<AtomicBool>,
    /// The private folder holding the socket.
    #[cfg(unix)]
    dir: PathBuf,
}

impl AskpassServer {
    /// Starts listening. `program` is what git and ssh run to ask (this executable, see
    /// [`run_as_askpass`]); without one git is not told about the server. `wake` is called
    /// when a question arrives, from another thread.
    pub fn start(program: Option<PathBuf>, wake: impl Fn() + Send + Sync + 'static) -> std::io::Result<Self> {
        let token = random_hex(32)?;
        #[cfg(unix)]
        let (listener, address, dir) = bind()?;
        #[cfg(not(unix))]
        let (listener, address) = bind()?;
        let endpoint = Endpoint { address, token };
        let (tx, requests) = crossbeam_channel::unbounded();
        let stop = Arc::new(AtomicBool::new(false));
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        {
            let (token, stop) = (endpoint.token.clone(), stop.clone());
            std::thread::Builder::new().name("ctrlgit-askpass".into()).spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let (token, tx, wake) = (token.clone(), tx.clone(), wake.clone());
                    let _ = std::thread::Builder::new()
                        .name("ctrlgit-askpass-question".into())
                        .spawn(move || {
                            if let Err(error) = serve(stream, &token, &tx, &*wake) {
                                // The error only: never the question, never the answer.
                                log::debug!("askpass: question refused: {error}");
                            }
                        });
                }
            })?;
        }
        if let Ok(mut active) = ACTIVE.write() {
            *active = Some(Active {
                program,
                endpoint: endpoint.clone(),
                answering: std::thread::current().id(),
            });
        }
        Ok(Self {
            requests,
            endpoint,
            stop,
            #[cfg(unix)]
            dir,
        })
    }

    /// Makes git and ssh run `program` to ask from now on.
    pub fn set_program(&self, program: Option<PathBuf>) {
        if let Ok(mut active) = ACTIVE.write()
            && let Some(active) = active.as_mut().filter(|active| active.endpoint.address == self.endpoint.address)
        {
            active.program = program;
        }
    }

    /// The next question waiting, if any.
    pub fn next_request(&self) -> Option<AskpassRequest> {
        self.requests.try_recv().ok()
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }
}

impl Drop for AskpassServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut active) = ACTIVE.write()
            && active.as_ref().is_some_and(|active| active.endpoint.address == self.endpoint.address)
        {
            *active = None;
        }
        // Wakes the accept loop so it sees `stop`.
        let _ = connect(&self.endpoint.address);
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&self.endpoint.address);
            let _ = std::fs::remove_dir(&self.dir);
        }
    }
}

/// What the client sends: one JSON line.
#[derive(Serialize, Deserialize)]
struct Question {
    token: String,
    prompt: String,
    hint: Option<String>,
}

/// What the server sends back: one JSON line; `None` when the user cancelled.
#[derive(Serialize, Deserialize)]
struct Answer {
    answer: Option<String>,
}

fn serve(stream: Stream, token: &str, requests: &Sender<AskpassRequest>, wake: &dyn Fn()) -> std::io::Result<()> {
    // The question comes at once; only the user's answer may take its time.
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut line = String::new();
    BufReader::new((&stream).take(MAX_MESSAGE)).read_line(&mut line)?;
    let question: Question = serde_json::from_str(&line).map_err(std::io::Error::other)?;
    if !same_secret(question.token.as_bytes(), token.as_bytes()) {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "wrong token"));
    }
    let (reply, answers) = crossbeam_channel::bounded(1);
    let request = AskpassRequest {
        kind: classify(&question.prompt, question.hint.as_deref()),
        prompt: question.prompt,
        reply,
    };
    let answer = if requests.send(request).is_ok() {
        wake();
        answers.recv().ok().flatten()
    } else {
        None
    };
    // Room for the longest escaped form, so the secret is never copied by a reallocation.
    let answer = Answer { answer };
    let mut message = Vec::with_capacity(answer.answer.as_ref().map_or(0, |answer| answer.len() * 6) + 32);
    let written = serde_json::to_writer(&mut message, &answer)
        .map_err(std::io::Error::other)
        .and_then(|_| {
            message.push(b'\n');
            (&stream).write_all(&message)
        });
    message.fill(0);
    std::hint::black_box(&message);
    if let Some(answer) = answer.answer {
        wipe(answer);
    }
    written
}

/// Compares two secrets in a time that doesn't depend on where they differ.
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// Runs as the askpass program when git or ssh started this executable to ask a question:
/// prints the user's answer and returns the exit code. `None` when it was started normally.
pub fn run_as_askpass() -> Option<i32> {
    let address = std::env::var(SOCKET_ENV).ok()?;
    let endpoint = Endpoint { address, token: std::env::var(TOKEN_ENV).unwrap_or_default() };
    let prompt = std::env::args_os().nth(1).map(|prompt| prompt.to_string_lossy().into_owned()).unwrap_or_default();
    let hint = std::env::var("SSH_ASKPASS_PROMPT").ok();
    Some(match ask(&endpoint, &prompt, hint.as_deref()) {
        Ok(Some(answer)) => {
            let mut out = std::io::stdout().lock();
            let written = out.write_all(answer.as_bytes()).and_then(|()| out.write_all(b"\n")).and_then(|()| out.flush());
            wipe(answer);
            i32::from(written.is_err())
        }
        Ok(None) => 1,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "CtrlGit could not ask the question: {error}");
            1
        }
    })
}

/// Asks the CtrlGit at `endpoint`, and waits for the user's answer. `None` when cancelled.
pub fn ask(endpoint: &Endpoint, prompt: &str, hint: Option<&str>) -> std::io::Result<Option<String>> {
    let stream = connect(&endpoint.address)?;
    let question = Question {
        token: endpoint.token.clone(),
        prompt: prompt.to_string(),
        hint: hint.map(str::to_string),
    };
    let mut message = serde_json::to_vec(&question).map_err(std::io::Error::other)?;
    message.push(b'\n');
    (&stream).write_all(&message)?;
    let mut line = String::new();
    BufReader::new((&stream).take(MAX_MESSAGE)).read_line(&mut line)?;
    let parsed = serde_json::from_str::<Answer>(&line).map_err(std::io::Error::other);
    wipe(line);
    Ok(parsed?.answer)
}

/// Overwrites a secret before its memory is freed, so it doesn't linger in the heap (a crash
/// dump, the swap). Best effort: copies made while it grew are out of reach.
pub fn wipe(secret: String) {
    let mut bytes = secret.into_bytes();
    bytes.fill(0);
    std::hint::black_box(&bytes);
}

/// Lets the git started by `cmd` ask its questions in CtrlGit: `GIT_ASKPASS` for git's own
/// (HTTPS user name and password), `SSH_ASKPASS` with `SSH_ASKPASS_REQUIRE=force` for ssh's
/// (passphrases, unknown hosts), even when CtrlGit was started from a terminal. Without a
/// server, or on the thread that answers, git is left as it was / forbidden to ask.
pub fn let_git_ask(cmd: &mut Command) {
    let Ok(active) = ACTIVE.read() else { return };
    let Some(active) = active.as_ref() else { return };
    if active.answering == std::thread::current().id() {
        // Nobody would show the question while this thread waits for git.
        forbid_prompts(cmd);
        return;
    }
    let Some(program) = active.program.as_ref() else { return };
    cmd.env("GIT_ASKPASS", program)
        .env("SSH_ASKPASS", program)
        .env("SSH_ASKPASS_REQUIRE", "force")
        .env(SOCKET_ENV, &active.endpoint.address)
        .env(TOKEN_ENV, &active.endpoint.token);
}

/// Makes sure the git started by `cmd` asks nothing: no askpass program (an empty
/// `GIT_ASKPASS` also hides `core.askPass` and `SSH_ASKPASS` from git), none for ssh, no Git
/// Credential Manager window. On Unix git runs in a session of its own, so ssh cannot open the
/// terminal CtrlGit was started from either. A remote that needs an answer fails instead.
pub fn forbid_prompts(cmd: &mut Command) {
    cmd.env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS_REQUIRE", "never")
        .env("GCM_INTERACTIVE", "never")
        .env_remove(SOCKET_ENV)
        .env_remove(TOKEN_ENV);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: `setsid` is async-signal-safe and touches no memory of this process.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
}

fn random_hex(bytes: usize) -> std::io::Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|error| std::io::Error::other(error.to_string()))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(not(unix))]
type Stream = std::net::TcpStream;

/// A socket in a folder created new with mode `0700` under `XDG_RUNTIME_DIR` (already private)
/// or the temporary directory: no other user can connect, or put a socket of theirs in its place.
#[cfg(unix)]
fn bind() -> std::io::Result<(std::os::unix::net::UnixListener, String, PathBuf)> {
    use std::os::unix::fs::DirBuilderExt;
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute() && dir.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let mut last_error = None;
    // Short: a socket path stops at 104 bytes on macOS, whose temporary directory is long.
    for _ in 0..16 {
        let dir = base.join(format!("ctrlgit-{}", random_hex(6)?));
        // `create`, not `create_all`: a folder that already exists is not ours.
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {
                let socket = dir.join("s");
                return match std::os::unix::net::UnixListener::bind(&socket) {
                    Ok(listener) => Ok((listener, socket.to_string_lossy().into_owned(), dir)),
                    Err(error) => {
                        let _ = std::fs::remove_dir(&dir);
                        Err(error)
                    }
                };
            }
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| std::io::Error::other("no folder for the askpass socket")))
}

/// A loopback port: Rust's standard library has no Unix sockets on Windows. Any local program
/// can connect, but none is answered without the token.
#[cfg(not(unix))]
fn bind() -> std::io::Result<(std::net::TcpListener, String)> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let address = listener.local_addr()?.to_string();
    Ok((listener, address))
}

fn connect(address: &str) -> std::io::Result<Stream> {
    Stream::connect(address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_are_read_from_what_git_and_ssh_ask() {
        assert_eq!(
            classify("Username for 'https://github.com': ", None),
            PromptKind::Username { url: "https://github.com".into() }
        );
        assert_eq!(
            classify("Password for 'https://me@github.com': ", None),
            PromptKind::Password { account: "https://me@github.com".into() }
        );
        assert_eq!(
            classify("Enter passphrase for key '/home/me/.ssh/id_ed25519': ", None),
            PromptKind::Passphrase { key: "/home/me/.ssh/id_ed25519".into() }
        );
        assert_eq!(classify("Enter passphrase: ", None), PromptKind::Passphrase { key: String::new() });
        assert_eq!(classify("git@example.com's password: ", None), PromptKind::Password { account: "git@example.com".into() });
        let host_key = "The authenticity of host 'github.com (140.82.121.4)' can't be established.\n\
            ED25519 key fingerprint is SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU.\n\
            This key is not known by any other names.\n\
            Are you sure you want to continue connecting (yes/no/[fingerprint])? ";
        assert_eq!(
            classify(host_key, None),
            PromptKind::HostKey {
                host: "github.com (140.82.121.4)".into(),
                fingerprint: "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU".into(),
                details: "The authenticity of host 'github.com (140.82.121.4)' can't be established.\n\
                    ED25519 key fingerprint is SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU.\n\
                    This key is not known by any other names."
                    .into(),
            }
        );
        assert_eq!(classify("Please type 'yes', 'no' or the fingerprint: ", None), PromptKind::Confirm);
        assert_eq!(classify("Allow use of key id_ed25519?", Some("confirm")), PromptKind::Confirm);
        assert_eq!(classify("Confirm user presence for key ED25519-SK", Some("none")), PromptKind::Notice);
        assert_eq!(classify("Verification code: ", None), PromptKind::Other { secret: true });
        assert!(!classify("Username: ", None).is_secret());
    }

    #[test]
    fn a_declined_ssh_question_is_answered_no_and_a_declined_confirmation_fails() {
        let host_key = "The authenticity of host 'h' can't be established.\nAre you sure you want to continue connecting (yes/no)? ";
        let (request, answers) = AskpassRequest::for_test(host_key);
        request.confirm(false);
        assert_eq!(answers.recv().unwrap(), Some("no".to_string()));
        let (request, answers) = AskpassRequest::for_test("Please type 'yes' or 'no': ");
        request.confirm(false);
        assert_eq!(answers.recv().unwrap(), Some("no".to_string()));
        let (reply, answers) = crossbeam_channel::bounded(1);
        let request = AskpassRequest { prompt: "Allow use of key?".into(), kind: PromptKind::Confirm, reply };
        request.confirm(false);
        assert_eq!(answers.recv().unwrap(), None);
    }

    #[test]
    fn tokens_are_compared_whole() {
        assert!(same_secret(b"abc", b"abc"));
        assert!(!same_secret(b"abc", b"abd"));
        assert!(!same_secret(b"abc", b"ab"));
    }
}
