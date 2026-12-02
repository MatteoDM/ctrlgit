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
//!
//! Git for Windows asks one more question through a program, `GIT_ASK_YESNO`: when a file it must
//! delete, replace or rename is held open by another program (Excel, Visual Studio, an antivirus
//! scanning it), "Should I try again?". Without a program and a terminal it answers no by itself
//! and goes on, leaving a checkout half done. The same executable answers it, with exit code 0
//! for yes ([`PromptKind::Retry`]).
//!
//! The same executable is also the last `credential.helper` of every git CtrlGit starts (started
//! with [`CREDENTIAL_HELPER_ARG`], it runs [`run_as_credential_helper`]): what the user typed and
//! the remote accepted is given back to the next git asking for the same host and account, for
//! as long as CtrlGit is open ([`crate::credential_cache`]). Those exchanges are answered by the
//! server's own threads, never shown, so a git that may not ask can still use them, with a token
//! that allows nothing else ([`CREDENTIAL_TOKEN_ENV`]).

use crate::credential_cache::{CredentialCache, Keychain, SystemKeychain};
use crossbeam_channel::{Receiver, Sender};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::ThreadId;
use std::time::Duration;

/// Where the askpass client finds the CtrlGit that asks: a socket path, or `127.0.0.1:port` on
/// Windows. Its presence is what makes the executable run as the askpass client.
pub(crate) const SOCKET_ENV: &str = "CTRLGIT_ASKPASS_SOCKET";
/// The token the client presents, so that no other program can ask the user in CtrlGit's name.
pub(crate) const TOKEN_ENV: &str = "CTRLGIT_ASKPASS_TOKEN";
/// Where the credential helper finds the CtrlGit whose credentials it reads; given also to the
/// git that may not ask.
pub(crate) const CREDENTIAL_SOCKET_ENV: &str = "CTRLGIT_CREDENTIAL_SOCKET";
/// The token of the credential helper: it reads and stores credentials, and asks nothing.
pub(crate) const CREDENTIAL_TOKEN_ENV: &str = "CTRLGIT_CREDENTIAL_TOKEN";
/// The first argument git passes when it runs CtrlGit as its credential helper, before the
/// action (`get`, `store`, `erase`).
pub(crate) const CREDENTIAL_HELPER_ARG: &str = "--git-credential";

/// Names the git command that asks, the same for every question it and the programs it starts
/// ask: Git for Windows asks [`PromptKind::Retry`] once per file, and "Skip All" answers the rest
/// of that command's.
pub(crate) const COMMAND_ENV: &str = "CTRLGIT_ASKPASS_COMMAND";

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
    HostKey {
        host: String,
        fingerprint: String,
        details: String,
    },
    /// A yes/no question: `SSH_ASKPASS_PROMPT=confirm` (a key added with `ssh-add -c`), or
    /// ssh asking again for `yes` or `no`.
    Confirm,
    /// ssh only tells something and waits for no answer (`SSH_ASKPASS_PROMPT=none`: touch the
    /// security key).
    Notice,
    /// Git for Windows could not delete, replace or rename `path` (as git names it: relative to
    /// the working tree, or absolute for its own files) because another program holds it open,
    /// and asks whether to try again (`GIT_ASK_YESNO`): yes once the program closed it. `folder`
    /// when it is a folder it could not delete; `git_file` when it is a file of git's own (its
    /// index, which an antivirus scanning it holds for a moment).
    Retry {
        path: String,
        folder: bool,
        git_file: bool,
    },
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
pub(crate) fn classify(prompt: &str, hint: Option<&str>) -> PromptKind {
    match hint {
        Some("none") => return PromptKind::Notice,
        Some("confirm") => return PromptKind::Confirm,
        _ => {}
    }
    let text = prompt.trim();
    if let Some((path, folder)) = retry_path(text) {
        return PromptKind::Retry {
            git_file: path.split(['/', '\\']).any(|part| part == ".git"),
            path,
            folder,
        };
    }
    let lower = text.to_lowercase();
    // git: "Username for 'https://host': ", "Password for 'https://user@host': ", the URL
    // percent-encoded ("me%40mail.com@host"): shown as the user typed it.
    if let Some(rest) = text.strip_prefix("Username for ") {
        return PromptKind::Username {
            url: percent_decoded(&quoted(rest).unwrap_or_else(|| unquoted(rest))),
        };
    }
    if let Some(rest) = text.strip_prefix("Password for ") {
        return PromptKind::Password {
            account: percent_decoded(&quoted(rest).unwrap_or_else(|| unquoted(rest))),
        };
    }
    // ssh: "The authenticity of host 'h (1.2.3.4)' can't be established.\nED25519 key fingerprint
    // is SHA256:….\n…\nAre you sure you want to continue connecting (yes/no/[fingerprint])? "
    if lower.contains("continue connecting (yes/no") {
        let host = text
            .lines()
            .find_map(|line| {
                line.strip_prefix("The authenticity of host ")
                    .and_then(quoted)
            })
            .or_else(|| quoted(text))
            .unwrap_or_default();
        let fingerprint = text
            .lines()
            .find_map(|line| {
                line.split_once("key fingerprint is ")
                    .map(|(_, fp)| fp.trim().trim_end_matches('.').to_string())
            })
            .unwrap_or_default();
        let details = text
            .lines()
            .filter(|line| !line.to_lowercase().contains("continue connecting (yes/no"))
            .collect::<Vec<_>>()
            .join("\n");
        return PromptKind::HostKey {
            host,
            fingerprint,
            details,
        };
    }
    // ssh, after an answer it did not understand: "Please type 'yes' or 'no': ".
    if lower.contains("type 'yes'") {
        return PromptKind::Confirm;
    }
    // ssh: "git@host's password: ". Before the passphrase: the user name comes from the remote's
    // URL, and one that says "passphrase" must not make this a key's question.
    if let Some(account) = text.strip_suffix("'s password:") {
        return PromptKind::Password {
            account: account.to_string(),
        };
    }
    // ssh: "Enter passphrase for key '/home/me/.ssh/id_ed25519': ", "Enter PIN for ED25519-SK
    // key …: "; ssh-keygen: "Enter passphrase: ".
    if lower.contains("passphrase") || lower.starts_with("enter pin") {
        return PromptKind::Passphrase {
            key: passphrase_key(text).unwrap_or_default(),
        };
    }
    // Shown in clear only what is clearly not a secret.
    PromptKind::Other {
        secret: !lower.contains("username") && !lower.contains("user name"),
    }
}

/// What Git for Windows asks to try again on (`compat/mingw.c`, `GIT_ASK_YESNO`), and whether it
/// is a folder: "Unlink of file '<path>' failed. Should I try again?", "Deletion of directory
/// '<path>' failed. …", "Rename from '<from>' to '<path>' failed. …" (the file being replaced:
/// `.git/index`, when an antivirus holds it).
fn retry_path(text: &str) -> Option<(String, bool)> {
    let asked = text.strip_suffix("failed. Should I try again?")?.trim_end();
    if let Some(rest) = asked.strip_prefix("Unlink of file '") {
        return Some((rest.strip_suffix('\'')?.to_string(), false));
    }
    if let Some(rest) = asked.strip_prefix("Deletion of directory '") {
        return Some((rest.strip_suffix('\'')?.to_string(), true));
    }
    let (_, to) = asked.strip_prefix("Rename from '")?.rsplit_once("' to '")?;
    Some((to.strip_suffix('\'')?.to_string(), false))
}

/// The key ssh names in its own question for a key's passphrase, which is exactly
/// `Enter passphrase for key '<path>': ` and nothing else. A kept passphrase is answered to that
/// question alone: any other text that mentions a passphrase may come from a server (a
/// keyboard-interactive prompt, which ssh 8.4 and later start with `(user@host) `) or from a
/// remote's URL, and must not be given a key's passphrase.
fn passphrase_key(text: &str) -> Option<String> {
    let key = text
        .strip_prefix("Enter passphrase for key '")?
        .strip_suffix("':")?;
    // ssh names the key with its path expanded; a `~` in it is a server's prompt copying ssh's
    // words (ssh before 8.4 does not mark a server's keyboard-interactive prompts, and Windows
    // 10 ships 8.1), which must not be answered with a kept passphrase.
    (!key.is_empty() && !key.starts_with('~') && !key.contains('\'') && !key.contains('\n'))
        .then(|| key.to_string())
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

/// `text` with its `%XX` sequences decoded; one that is not, or not UTF-8, is left as it is.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes
            .get(i + 1..i + 3)
            .filter(|_| bytes[i] == b'%')
            .and_then(|hex| {
                std::str::from_utf8(hex)
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            });
        match byte {
            Some(byte) => {
                decoded.push(byte);
                i += 3;
            }
            None => {
                decoded.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_string())
}

/// A question waiting for the user. Dropping it unanswered cancels it.
#[derive(Debug)]
pub struct AskpassRequest {
    /// The question exactly as git or ssh asked it.
    pub prompt: String,
    pub kind: PromptKind,
    /// The git command that asks ([`COMMAND_ENV`]), when it said.
    pub command: Option<String>,
    reply: Sender<Option<Reply>>,
    /// Set when the program that asked is gone ([`Self::withdrawn`]).
    withdrawn: Arc<AtomicBool>,
}

/// The user's answer, and for a key's passphrase what they chose to do with it in the dialog
/// (`None`: what the settings say).
type Reply = (String, Option<crate::ssh::passphrase::PassphraseStorage>);

impl AskpassRequest {
    /// Hands `answer` to the program that asked; it is overwritten once sent, or at once when
    /// that program is gone ([`Self::withdrawn`]).
    pub fn answer(self, answer: String) {
        self.reply_with(Some((answer, None)));
    }

    /// Whether the program that asked is gone: it hung up, because the git command it asks for
    /// ended (stopped by *Cancel*, or for any other reason) and took it along. Nobody reads an
    /// answer any more: the question is to be closed (the Windows pass of 26/11/2026, W5: *File
    /// in Use* stayed open over *Checkout Cancelled*). An atomic read, for every frame.
    pub fn withdrawn(&self) -> bool {
        self.withdrawn.load(Ordering::Relaxed)
    }

    /// Sends `reply` to the thread that serves the question; one that went away (the program that
    /// asked hung up) gets nothing, and what was typed is overwritten here.
    fn reply_with(self, reply: Option<Reply>) {
        if let Err(unsent) = self.reply.send(reply)
            && let Some((answer, _)) = unsent.into_inner()
        {
            wipe(answer);
        }
    }

    /// [`Self::answer`] for a key's passphrase, remembered as `storage` says (the choice the
    /// dialog showed, which the settings follow).
    pub fn answer_remembering(
        self,
        answer: String,
        storage: crate::ssh::passphrase::PassphraseStorage,
    ) {
        self.reply_with(Some((answer, Some(storage))));
    }

    /// The user declined: git stops with "could not read Username", ssh skips the key.
    pub fn cancel(self) {
        self.reply_with(None);
    }

    /// Answers a yes/no question. ssh asks a host key question again until it reads `yes` or
    /// `no`, so `no` is written; a `confirm` question is declined by failing, as ssh-askpass does,
    /// and so is [`PromptKind::Retry`]: Git for Windows reads only the exit code, 0 for yes.
    pub fn confirm(self, yes: bool) {
        let typed = matches!(self.kind, PromptKind::HostKey { .. }) || self.prompt.contains("'no'");
        match (yes, typed) {
            (true, _) => self.answer("yes".to_string()),
            (false, true) => self.answer("no".to_string()),
            (false, false) => self.cancel(),
        }
    }

    /// A question used in a test, answered through `reply`.
    #[cfg(test)]
    fn for_test(prompt: &str) -> (Self, Receiver<Option<Reply>>) {
        let (reply, answers) = crossbeam_channel::bounded(1);
        (
            Self {
                prompt: prompt.to_string(),
                kind: classify(prompt, None),
                command: None,
                reply,
                withdrawn: Arc::default(),
            },
            answers,
        )
    }
}

/// Where the askpass client connects, and the token it presents.
#[derive(Clone)]
pub struct Endpoint {
    pub address: String,
    pub token: String,
}

/// The tokens a server accepts: one to ask the user, one only to read and store credentials,
/// one only to be given the kept passphrase of CtrlGit's key ([`crate::ssh::passphrase`]).
#[derive(Clone)]
struct Tokens {
    askpass: String,
    credential: String,
    passphrase: String,
}

impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoint")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

/// The running server, as the git processes started from now on are told about it.
struct Active {
    program: Option<PathBuf>,
    endpoint: Endpoint,
    credential_token: String,
    /// Given to the ssh of a git that may not ask: it is answered the kept passphrase of
    /// CtrlGit's key, and nothing else.
    passphrase_token: String,
    /// The thread that answers the questions: a git it starts must not ask.
    answering: ThreadId,
}

static ACTIVE: RwLock<Option<Active>> = RwLock::new(None);

/// `ctrlgit.git.saveCredentials`: credentials also go to the system's keychain.
static SAVE_CREDENTIALS: AtomicBool = AtomicBool::new(false);

/// Follows `ctrlgit.git.saveCredentials`: credentials the remote accepted are also saved in the
/// system's keychain, and read from it in later sessions.
pub fn set_save_credentials(save: bool) {
    SAVE_CREDENTIALS.store(save, Ordering::Relaxed);
}

/// The keychain the credentials go to, when they are saved.
fn keychain() -> Option<&'static dyn Keychain> {
    SAVE_CREDENTIALS
        .load(Ordering::Relaxed)
        .then_some(&SystemKeychain as &'static dyn Keychain)
}

/// Receives the questions of the git processes CtrlGit starts. Created by the thread that
/// shows them ([`AskpassServer::next_request`]); dropping it stops it and removes its socket.
pub struct AskpassServer {
    requests: Receiver<AskpassRequest>,
    endpoint: Endpoint,
    credentials: Arc<Mutex<CredentialCache>>,
    stop: Arc<AtomicBool>,
    /// The private folder holding the socket.
    #[cfg(unix)]
    dir: PathBuf,
}

impl AskpassServer {
    /// Starts listening. `program` is what git and ssh run to ask (this executable, see
    /// [`run_as_askpass`]); without one git is not told about the server. `wake` is called
    /// when a question arrives, from another thread.
    pub fn start(
        program: Option<PathBuf>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> std::io::Result<Self> {
        let token = random_hex(32)?;
        let credential_token = random_hex(32)?;
        let passphrase_token = random_hex(32)?;
        #[cfg(unix)]
        let (listener, address, dir) = bind()?;
        #[cfg(not(unix))]
        let (listener, address) = bind()?;
        let endpoint = Endpoint { address, token };
        let (tx, requests) = crossbeam_channel::unbounded();
        let stop = Arc::new(AtomicBool::new(false));
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        let credentials = Arc::new(Mutex::new(CredentialCache::default()));
        {
            let tokens = Tokens {
                askpass: endpoint.token.clone(),
                credential: credential_token.clone(),
                passphrase: passphrase_token.clone(),
            };
            let (stop, credentials) = (stop.clone(), credentials.clone());
            std::thread::Builder::new()
                .name("ctrlgit-askpass".into())
                .spawn(move || {
                    for stream in listener.incoming() {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let Ok(stream) = stream else { continue };
                        let (tokens, tx, wake, credentials) = (
                            tokens.clone(),
                            tx.clone(),
                            wake.clone(),
                            credentials.clone(),
                        );
                        let _ = std::thread::Builder::new()
                            .name("ctrlgit-askpass-question".into())
                            .spawn(move || {
                                if let Err(error) =
                                    serve(stream, &tokens, &tx, &*wake, &credentials)
                                {
                                    // The error only: never the question, never the answer.
                                    log::debug!("askpass: question refused: {error}");
                                }
                            });
                    }
                })?;
        }
        {
            let mut active = ACTIVE
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *active = Some(Active {
                program,
                endpoint: endpoint.clone(),
                credential_token,
                passphrase_token,
                answering: std::thread::current().id(),
            });
        }
        Ok(Self {
            requests,
            endpoint,
            credentials,
            stop,
            #[cfg(unix)]
            dir,
        })
    }

    /// Makes git and ssh run `program` to ask from now on.
    pub fn set_program(&self, program: Option<PathBuf>) {
        if let Some(active) = ACTIVE
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_mut()
            .filter(|active| active.endpoint.address == self.endpoint.address)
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

    /// Forgets every credential, of this session and saved in the system's keychain, on a
    /// thread of its own (the keychain may be slow to answer); `done` gets the outcome.
    pub fn forget_credentials(&self, done: impl FnOnce(Result<(), String>) + Send + 'static) {
        let credentials = self.credentials.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-forget-credentials".into())
            .spawn(move || {
                let result = credentials
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .forget_all(&SystemKeychain);
                done(result);
            });
        if let Err(error) = spawned {
            log::warn!("Could not forget the credentials: {error}");
        }
    }
}

impl Drop for AskpassServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let mut active = ACTIVE
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if active
            .as_ref()
            .is_some_and(|active| active.endpoint.address == self.endpoint.address)
        {
            *active = None;
        }
        drop(active);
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
    /// The git command that asks ([`COMMAND_ENV`]).
    #[serde(default)]
    command: Option<String>,
    /// Sent by the credential helper instead of a question.
    #[serde(default)]
    credential: Option<CredentialExchange>,
}

/// One exchange of git's credential helper protocol: the action and the lines git wrote.
#[derive(Serialize, Deserialize)]
struct CredentialExchange {
    action: String,
    input: String,
}

/// What the server sends back: one JSON line; `None` when the user cancelled.
#[derive(Serialize, Deserialize)]
struct Answer {
    answer: Option<String>,
}

fn serve(
    stream: Stream,
    tokens: &Tokens,
    requests: &Sender<AskpassRequest>,
    wake: &dyn Fn(),
    credentials: &Mutex<CredentialCache>,
) -> std::io::Result<()> {
    // The question comes at once; only the user's answer may take its time.
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut line = String::new();
    BufReader::new((&stream).take(MAX_MESSAGE)).read_line(&mut line)?;
    let parsed = serde_json::from_str::<Question>(&line).map_err(std::io::Error::other);
    wipe(line);
    let mut question = parsed?;
    let may_ask = same_secret(question.token.as_bytes(), tokens.askpass.as_bytes());
    // The key whose passphrase the user typed, if that is what was asked, and what they chose to
    // do with it.
    let mut typed_for_key: Option<(String, crate::ssh::passphrase::PassphraseStorage)> = None;
    let answer = if let Some(exchange) = question.credential.take() {
        if !may_ask && !same_secret(question.token.as_bytes(), tokens.credential.as_bytes()) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "wrong token",
            ));
        }
        let answer =
            crate::account_credentials::around_typed(&exchange.action, &exchange.input, || {
                credentials
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .handle(&exchange.action, &exchange.input, keychain())
            });
        wipe(exchange.input);
        answer
    } else {
        let only_passphrase =
            !may_ask && same_secret(question.token.as_bytes(), tokens.passphrase.as_bytes());
        if !may_ask && !only_passphrase {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "wrong token",
            ));
        }
        let kind = classify(&question.prompt, question.hint.as_deref());
        let asked_key = match &kind {
            PromptKind::Passphrase { key } => Some(key.clone()),
            _ => None,
        };
        // The kept passphrase of CtrlGit's key answers ssh's question for that key, without a
        // dialog; the token of a git that may not ask gets that and nothing else.
        if let Some(kept) = asked_key
            .as_deref()
            .and_then(crate::ssh::passphrase::answer_for)
        {
            Some(kept)
        } else if only_passphrase {
            None
        } else {
            let (reply, answers) = crossbeam_channel::bounded(1);
            let withdrawn = Arc::new(AtomicBool::new(false));
            let request = AskpassRequest {
                kind,
                prompt: question.prompt,
                command: question.command.take(),
                reply,
                withdrawn: withdrawn.clone(),
            };
            let hung_up = hang_up_of(&stream);
            if requests.send(request).is_ok() {
                wake();
                let reply = crossbeam_channel::select! {
                    recv(answers) -> reply => reply.ok().flatten(),
                    recv(hung_up) -> _ => {
                        // The program that asked is gone with its git: nobody reads an answer,
                        // and the question is closed in the window. An answer given in the same
                        // moment is overwritten, not left in the channel (counter-review).
                        withdrawn.store(true, Ordering::Relaxed);
                        if let Ok(Some((answer, _))) = answers.try_recv() {
                            wipe(answer);
                        }
                        wake();
                        return Ok(());
                    }
                };
                reply.map(|(answer, chosen)| {
                    typed_for_key = asked_key
                        .map(|key| (key, chosen.unwrap_or_else(crate::ssh::passphrase::storage)));
                    answer
                })
            } else {
                None
            }
        }
    };
    // Room for the longest escaped form, so the secret is never copied by a reallocation.
    let answer = Answer { answer };
    let mut message =
        Vec::with_capacity(answer.answer.as_ref().map_or(0, |answer| answer.len() * 6) + 32);
    let written = serde_json::to_writer(&mut message, &answer)
        .map_err(std::io::Error::other)
        .and_then(|_| {
            message.push(b'\n');
            (&stream).write_all(&message)
        });
    message.fill(0);
    std::hint::black_box(&message);
    if let Some(answer) = answer.answer {
        // ssh has it already; checking it against the key takes a moment.
        if let Some((key, chosen)) = typed_for_key {
            crate::ssh::passphrase::offer(&key, &answer, chosen);
        }
        wipe(answer);
    }
    written
}

/// A channel that gets a message once the askpass client on `stream` hangs up: the client sends
/// nothing after its question and waits for the answer, so a read returns only when it is gone,
/// whatever ended it: CtrlGit stops a git with everything it started (*Cancel*, a time limit:
/// its process group on Unix, its job on Windows), the client included. Read on a thread of its
/// own, from a copy of the connection, which ends when the client goes after its answer. Never,
/// when the copy can't be made.
fn hang_up_of(stream: &Stream) -> Receiver<()> {
    let Ok(mut watched) = stream.try_clone() else {
        return crossbeam_channel::never();
    };
    // The question is read: from now on only the user's answer takes time, as long as it takes.
    if watched.set_read_timeout(None).is_err() {
        return crossbeam_channel::never();
    }
    let (tx, rx) = crossbeam_channel::bounded(1);
    let spawned = std::thread::Builder::new()
        .name("ctrlgit-askpass-hang-up".into())
        .spawn(move || {
            let mut byte = [0u8; 1];
            while let Err(error) = watched.read(&mut byte) {
                if error.kind() != std::io::ErrorKind::Interrupted {
                    break;
                }
            }
            let _ = tx.send(());
        });
    match spawned {
        Ok(_) => rx,
        Err(_) => crossbeam_channel::never(),
    }
}

/// Compares two secrets in a time that doesn't depend on where they differ.
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// Runs as the askpass program when git or ssh started this executable to ask a question:
/// prints the user's answer and returns the exit code. `None` when it was started normally.
pub fn run_as_askpass() -> Option<i32> {
    let address = std::env::var(SOCKET_ENV).ok()?;
    let endpoint = Endpoint {
        address,
        token: std::env::var(TOKEN_ENV).unwrap_or_default(),
    };
    let prompt = std::env::args_os()
        .nth(1)
        .map(|prompt| prompt.to_string_lossy().into_owned())
        .unwrap_or_default();
    let hint = std::env::var("SSH_ASKPASS_PROMPT").ok();
    let command = std::env::var(COMMAND_ENV).ok();
    // Git for Windows reads only the exit code of `GIT_ASK_YESNO`, and what the program prints
    // goes to git's own output, which CtrlGit may be reading: nothing is printed.
    let exit_code_only = matches!(classify(&prompt, hint.as_deref()), PromptKind::Retry { .. });
    Some(
        match ask_in_command(&endpoint, &prompt, hint.as_deref(), command.as_deref()) {
            Ok(Some(answer)) if exit_code_only => {
                wipe(answer);
                0
            }
            Ok(Some(answer)) => {
                let mut out = std::io::stdout().lock();
                let written = out
                    .write_all(answer.as_bytes())
                    .and_then(|()| out.write_all(b"\n"))
                    .and_then(|()| out.flush());
                wipe(answer);
                i32::from(written.is_err())
            }
            Ok(None) => 1,
            Err(error) => {
                let _ = writeln!(
                    std::io::stderr(),
                    "CtrlGit could not ask the question: {error}"
                );
                1
            }
        },
    )
}

/// Asks the CtrlGit at `endpoint`, and waits for the user's answer. `None` when cancelled.
pub fn ask(
    endpoint: &Endpoint,
    prompt: &str,
    hint: Option<&str>,
) -> std::io::Result<Option<String>> {
    ask_in_command(endpoint, prompt, hint, None)
}

/// [`ask`] for the git command named `command` ([`COMMAND_ENV`]).
pub fn ask_in_command(
    endpoint: &Endpoint,
    prompt: &str,
    hint: Option<&str>,
    command: Option<&str>,
) -> std::io::Result<Option<String>> {
    exchange(
        endpoint,
        Question {
            token: endpoint.token.clone(),
            prompt: prompt.to_string(),
            hint: hint.map(str::to_string),
            command: command.map(str::to_string),
            credential: None,
        },
    )
}

/// Runs as git's credential helper when git started this executable with
/// [`CREDENTIAL_HELPER_ARG`] (see [`let_git_ask`]): passes the exchange to the CtrlGit that
/// started git and prints its answer. `None` when it was started otherwise. Always succeeds:
/// a helper that knows nothing lets git ask, or try the next way.
pub fn run_as_credential_helper() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != CREDENTIAL_HELPER_ARG {
        return None;
    }
    let action = args
        .next()
        .map(|action| action.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut input = String::new();
    let read = std::io::stdin()
        .lock()
        .take(MAX_MESSAGE)
        .read_to_string(&mut input);
    let endpoint = std::env::var(CREDENTIAL_SOCKET_ENV)
        .ok()
        .map(|address| Endpoint {
            address,
            token: std::env::var(CREDENTIAL_TOKEN_ENV).unwrap_or_default(),
        });
    if let (Ok(_), Some(endpoint)) = (read, endpoint) {
        match credential_exchange(&endpoint, &action, &input) {
            Ok(Some(answer)) => {
                let mut out = std::io::stdout().lock();
                let _ = out.write_all(answer.as_bytes()).and_then(|()| out.flush());
                wipe(answer);
            }
            Ok(None) => {}
            Err(error) => {
                let _ = writeln!(
                    std::io::stderr(),
                    "CtrlGit could not read its credentials: {error}"
                );
            }
        }
    }
    wipe(input);
    Some(0)
}

/// One exchange of git's credential helper protocol with the CtrlGit at `endpoint`: what `get`
/// finds, as lines for git; `None` otherwise.
pub(crate) fn credential_exchange(
    endpoint: &Endpoint,
    action: &str,
    input: &str,
) -> std::io::Result<Option<String>> {
    let credential = CredentialExchange {
        action: action.to_string(),
        input: input.to_string(),
    };
    exchange(
        endpoint,
        Question {
            token: endpoint.token.clone(),
            prompt: String::new(),
            hint: None,
            command: None,
            credential: Some(credential),
        },
    )
}

fn exchange(endpoint: &Endpoint, mut question: Question) -> std::io::Result<Option<String>> {
    let stream = connect(&endpoint.address)?;
    let mut message = serde_json::to_vec(&question).map_err(std::io::Error::other)?;
    if let Some(credential) = question.credential.take() {
        wipe(credential.input);
    }
    message.push(b'\n');
    let written = (&stream).write_all(&message);
    message.fill(0);
    std::hint::black_box(&message);
    written?;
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
/// (passphrases, unknown hosts), even when CtrlGit was started from a terminal, and
/// `GIT_ASK_YESNO` for Git for Windows' "Should I try again?" about a file in use (other gits
/// never read it). Without a server, or on the thread that answers, git is left as it was /
/// forbidden to ask.
pub(crate) fn let_git_ask(cmd: &mut Command) {
    let guard = ACTIVE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(active) = guard.as_ref() else { return };
    if active.answering == std::thread::current().id() {
        // Nobody would show the question while this thread waits for git.
        drop(guard);
        let _ = forbid_prompts(cmd);
        return;
    }
    let Some(program) = active.program.as_ref() else {
        return;
    };
    cmd.env("GIT_ASKPASS", program)
        .env("GIT_ASK_YESNO", program)
        .env(SOCKET_ENV, &active.endpoint.address)
        .env(TOKEN_ENV, &active.endpoint.token)
        .env(COMMAND_ENV, next_command());
    let_ssh_ask(cmd, program);
    use_session_credentials(cmd, active);
}

/// A name for the next git command that may ask, unique in this process.
fn next_command() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed).to_string()
}

/// Makes ssh ask `program` (CtrlGit) its questions, even with a terminal at hand
/// (`SSH_ASKPASS_REQUIRE=force`, OpenSSH 8.4 and later). Windows' own ssh before 8.4 (8.1 is the
/// one Windows 10 installs, run by the local agent mode) knows only the old rule: askpass only
/// when `DISPLAY` is set, which Windows never sets. Without it ssh asks nobody, and a host not
/// yet known fails ("Host key verification failed") instead of being asked about.
fn let_ssh_ask(cmd: &mut Command, program: &std::path::Path) {
    cmd.env("SSH_ASKPASS", program)
        .env("SSH_ASKPASS_REQUIRE", "force");
    #[cfg(windows)]
    if std::env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) {
        cmd.env("DISPLAY", ":0");
    }
}

/// Makes CtrlGit the last credential helper of the git started by `cmd` (and of the git it
/// starts in turn: a submodule's clone inherits the environment), after the user's own helpers.
/// `GIT_CONFIG_COUNT` adds to the configuration without touching the command line, and after
/// any entries it already holds.
fn use_session_credentials(cmd: &mut Command, active: &Active) {
    let Some(program) = active.program.as_ref() else {
        return;
    };
    add_config_entry(
        cmd,
        "credential.helper",
        &credential_helper_command(program),
    );
    cmd.env(CREDENTIAL_SOCKET_ENV, &active.endpoint.address)
        .env(CREDENTIAL_TOKEN_ENV, &active.credential_token);
}

/// Adds `key = value` to the configuration of the git `cmd` starts, and of the git it starts in
/// turn, in `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_<n>`/`GIT_CONFIG_VALUE_<n>`, after the entries
/// already there: `cmd`'s own, else this process's (the user's environment). The one place
/// that writes them (`tests/git_config_environment.rs`): a setting for one git call goes on its
/// command line (`-c`); this is for what git reaches only through the environment (a helper
/// for submodule clones, a program that runs git: `gh pr checkout`).
pub(crate) fn add_config_entry(cmd: &mut Command, key: &str, value: &str) {
    let set_here = cmd
        .get_envs()
        .find(|(name, _)| *name == "GIT_CONFIG_COUNT")
        .map(|(_, count)| count.map(std::ffi::OsStr::to_os_string));
    let count = match set_here {
        Some(count) => count,
        None => std::env::var_os("GIT_CONFIG_COUNT"),
    };
    let index = count
        .and_then(|count| count.to_str().and_then(|count| count.parse::<usize>().ok()))
        .unwrap_or(0);
    cmd.env("GIT_CONFIG_COUNT", (index + 1).to_string())
        .env(format!("GIT_CONFIG_KEY_{index}"), key)
        .env(format!("GIT_CONFIG_VALUE_{index}"), value);
}

/// The `credential.helper` value that runs `program` as the helper: a shell snippet (`!`),
/// since git runs helpers through the shell (Git for Windows' own on Windows), with the path
/// single-quoted and, on Windows, written with forward slashes.
fn credential_helper_command(program: &std::path::Path) -> String {
    let path = program.to_string_lossy();
    #[cfg(windows)]
    let path = path.replace('\\', "/");
    format!("!'{}' {CREDENTIAL_HELPER_ARG}", path.replace('\'', r"'\''"))
}

/// What a git command gets instead of CtrlGit's answers when it starts a program that is not
/// git: the external diff tool `git difftool` runs, and whatever that program starts (an editor
/// opening a terminal or an extension keeps its environment for as long as it runs). No
/// askpass program, no session credentials, no kept SSH passphrase; `GIT_CONFIG_COUNT` back to
/// the user's own, which leaves out the credential helper CtrlGit added after it.
pub(crate) fn withheld_secrets() -> Vec<(&'static str, String)> {
    let count = std::env::var("GIT_CONFIG_COUNT").unwrap_or_else(|_| "0".to_string());
    vec![
        ("GIT_ASKPASS", String::new()),
        ("SSH_ASKPASS", String::new()),
        ("SSH_ASKPASS_REQUIRE", "never".to_string()),
        (SOCKET_ENV, String::new()),
        (TOKEN_ENV, String::new()),
        (CREDENTIAL_SOCKET_ENV, String::new()),
        (CREDENTIAL_TOKEN_ENV, String::new()),
        ("GIT_CONFIG_COUNT", count),
    ]
}

/// Makes sure the git started by `cmd` asks nothing: no askpass program (an empty
/// `GIT_ASKPASS` also hides `core.askPass` and `SSH_ASKPASS` from git), none for ssh, no Git
/// Credential Manager window, no `GIT_ASK_YESNO` (Git for Windows without a terminal then
/// answers no by itself to "Should I try again?"). On Unix git runs in a session of its own, so ssh cannot open the
/// terminal CtrlGit was started from either. A remote that needs an answer fails instead.
///
/// One exception, which asks the user nothing either: with the passphrase of CtrlGit's key kept
/// ([`crate::ssh::passphrase`]), ssh gets CtrlGit as its askpass with a token answered that
/// passphrase and nothing else; `GIT_ASKPASS` stays empty, so git itself still can't ask.
/// Returns whether it did, so ssh is not put in batch mode, which would not ask askpass.
pub(crate) fn forbid_prompts(cmd: &mut Command) -> bool {
    cmd.env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS_REQUIRE", "never")
        .env("GCM_INTERACTIVE", "never")
        .env_remove("GIT_ASK_YESNO")
        .env_remove(COMMAND_ENV)
        .env_remove(SOCKET_ENV)
        .env_remove(TOKEN_ENV);
    let mut kept_passphrase = false;
    // The credentials of this session ask nothing: a background fetch uses them too.
    if let Some(active) = ACTIVE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
    {
        use_session_credentials(cmd, active);
        if let Some(program) = active.program.as_ref()
            && crate::ssh::passphrase::ready()
        {
            cmd.env(SOCKET_ENV, &active.endpoint.address)
                .env(TOKEN_ENV, &active.passphrase_token);
            let_ssh_ask(cmd, program);
            kept_passphrase = true;
        }
    }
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
    kept_passphrase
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
    fn ssh_is_told_to_ask_ctrlgit_in_the_ways_every_version_reads() {
        let mut cmd = Command::new("git");
        let_ssh_ask(&mut cmd, std::path::Path::new("ctrlgit"));
        let env = |name: &str| {
            cmd.get_envs()
                .find(|(key, _)| *key == name)
                .and_then(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()))
        };
        assert_eq!(env("SSH_ASKPASS").as_deref(), Some("ctrlgit"));
        assert_eq!(env("SSH_ASKPASS_REQUIRE").as_deref(), Some("force"));
        // Windows 10's own ssh (8.1) asks askpass only with a DISPLAY.
        #[cfg(windows)]
        if std::env::var_os("DISPLAY").is_none() {
            assert_eq!(env("DISPLAY").as_deref(), Some(":0"));
        }
    }

    #[test]
    fn questions_are_read_from_what_git_and_ssh_ask() {
        assert_eq!(
            classify("Username for 'https://github.com': ", None),
            PromptKind::Username {
                url: "https://github.com".into()
            }
        );
        assert_eq!(
            classify("Password for 'https://me@github.com': ", None),
            PromptKind::Password {
                account: "https://me@github.com".into()
            }
        );
        assert_eq!(
            classify(
                "Password for 'https://matteo%40example.com@github.com': ",
                None
            ),
            PromptKind::Password {
                account: "https://matteo@example.com@github.com".into()
            }
        );
        assert_eq!(
            classify("Username for 'https://h/a%2Gb%': ", None),
            PromptKind::Username {
                url: "https://h/a%2Gb%".into()
            }
        );
        assert_eq!(
            classify(
                "Enter passphrase for key '/home/me/.ssh/id_ed25519': ",
                None
            ),
            PromptKind::Passphrase {
                key: "/home/me/.ssh/id_ed25519".into()
            }
        );
        assert_eq!(
            classify("Enter passphrase: ", None),
            PromptKind::Passphrase { key: String::new() }
        );
        assert_eq!(
            classify("git@example.com's password: ", None),
            PromptKind::Password {
                account: "git@example.com".into()
            }
        );
    }

    #[test]
    fn only_ssh_s_own_question_names_a_key_whose_passphrase_may_be_given() {
        // A user name taken from a remote's URL (a submodule's, a pasted one): a password for the
        // server, never a key's question.
        assert_eq!(
            classify(
                "Enter passphrase for key '~/.ssh/id_ed25519'@evil.example's password: ",
                None
            ),
            PromptKind::Password {
                account: "Enter passphrase for key '~/.ssh/id_ed25519'@evil.example".into()
            }
        );
        // A server's keyboard-interactive prompt, as ssh 8.4 and later show it, or one that only
        // mentions a key: shown, with no key a kept passphrase could answer.
        for prompt in [
            "(git@evil.example) Enter passphrase for key '~/.ssh/id_ed25519': ",
            "Your passphrase for key '~/.ssh/id_ed25519', please: ",
            "Enter passphrase for key '~/.ssh/id_ed25519': and more: ",
            "Enter passphrase for key '': ",
            // ssh before 8.4 shows a server's prompt bare: ssh itself names the key expanded.
            "Enter passphrase for key '~/.ssh/id_ed25519': ",
        ] {
            assert_eq!(
                classify(prompt, None),
                PromptKind::Passphrase { key: String::new() },
                "{prompt}"
            );
        }
        assert_eq!(
            classify(
                "Enter passphrase for key 'C:/Users/me/.ssh/ctrlgit_ed25519': ",
                None
            ),
            PromptKind::Passphrase {
                key: "C:/Users/me/.ssh/ctrlgit_ed25519".into()
            }
        );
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
        assert_eq!(
            classify("Please type 'yes', 'no' or the fingerprint: ", None),
            PromptKind::Confirm
        );
        assert_eq!(
            classify("Allow use of key id_ed25519?", Some("confirm")),
            PromptKind::Confirm
        );
        assert_eq!(
            classify("Confirm user presence for key ED25519-SK", Some("none")),
            PromptKind::Notice
        );
        assert_eq!(
            classify("Verification code: ", None),
            PromptKind::Other { secret: true }
        );
        assert!(!classify("Username: ", None).is_secret());
    }

    #[test]
    fn a_declined_ssh_question_is_answered_no_and_a_declined_confirmation_fails() {
        let host_key = "The authenticity of host 'h' can't be established.\nAre you sure you want to continue connecting (yes/no)? ";
        let (request, answers) = AskpassRequest::for_test(host_key);
        request.confirm(false);
        assert_eq!(answers.recv().unwrap(), Some(("no".to_string(), None)));
        let (request, answers) = AskpassRequest::for_test("Please type 'yes' or 'no': ");
        request.confirm(false);
        assert_eq!(answers.recv().unwrap(), Some(("no".to_string(), None)));
        let (reply, answers) = crossbeam_channel::bounded(1);
        let request = AskpassRequest {
            prompt: "Allow use of key?".into(),
            kind: PromptKind::Confirm,
            command: None,
            reply,
            withdrawn: Arc::default(),
        };
        request.confirm(false);
        assert_eq!(answers.recv().unwrap(), None);
    }

    /// Git for Windows' questions about a file another program holds open, as 2.56 asks them
    /// through `GIT_ASK_YESNO` (review 2026-11-20, phase 5): the file to retry on, a folder, or
    /// git's own index (named absolute, as an antivirus scanning it holds it).
    #[test]
    fn git_for_windows_asking_to_retry_on_a_file_in_use_is_recognised() {
        assert_eq!(
            classify(
                "Unlink of file 'dir/b.txt' failed. Should I try again?",
                None
            ),
            PromptKind::Retry {
                path: "dir/b.txt".into(),
                folder: false,
                git_file: false,
            }
        );
        assert_eq!(
            classify(
                "Deletion of directory 'build/out' failed. Should I try again?",
                None
            ),
            PromptKind::Retry {
                path: "build/out".into(),
                folder: true,
                git_file: false,
            }
        );
        assert_eq!(
            classify(
                "Rename from 'C:/Users/me/repo/.git/index.lock' to 'C:/Users/me/repo/.git/index' failed. Should I try again?",
                None
            ),
            PromptKind::Retry {
                path: "C:/Users/me/repo/.git/index".into(),
                folder: false,
                git_file: true,
            }
        );
        // A quote in a name: the path ends at the last one.
        assert_eq!(
            classify(
                "Unlink of file 'it's here.txt' failed. Should I try again?",
                None
            ),
            PromptKind::Retry {
                path: "it's here.txt".into(),
                folder: false,
                git_file: false,
            }
        );
        // Anything else is not one: no retry is answered for a question that only looks alike.
        for prompt in [
            "Unlink of file 'a.txt' failed.",
            "Should I try again?",
            "Password for 'https://h': failed. Should I try again?",
        ] {
            assert!(
                !matches!(classify(prompt, None), PromptKind::Retry { .. }),
                "{prompt}"
            );
        }
    }

    /// Git for Windows reads only the exit code of `GIT_ASK_YESNO`: Retry is an answer (the
    /// client exits with 0), Skip none (it exits with 1).
    #[test]
    fn a_retry_is_answered_yes_and_a_skip_fails() {
        let question = "Unlink of file 'dir/b.txt' failed. Should I try again?";
        let (request, answers) = AskpassRequest::for_test(question);
        request.confirm(true);
        assert_eq!(answers.recv().unwrap(), Some(("yes".to_string(), None)));
        let (request, answers) = AskpassRequest::for_test(question);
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
