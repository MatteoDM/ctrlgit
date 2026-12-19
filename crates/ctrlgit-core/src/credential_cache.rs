//! The credentials git used with success: CtrlGit is the last `credential.helper` of the git it
//! starts (see [`crate::askpass`]), so a user name and password (or token) typed once for a host
//! is given back to every later git asking for the same host and account — the other submodules
//! of a `submodule update --recursive`, another repository of the same organization — instead
//! of asking again. Helpers configured by the user come first and keep answering what they
//! know; when a remote refuses a credential git erases it here, and the next command asks.
//!
//! They are kept in memory while CtrlGit is open and, with `ctrlgit.git.saveCredentials`, in the
//! system's keychain ([`SystemKeychain`]: the Secret Service on Linux, the Keychain on macOS, the
//! Credential Manager on Windows), so they outlive CtrlGit.
//! A keychain that can't be reached leaves the memory only, for the rest of the session.
//!
//! The protocol is git's (`git help credential`): `get` with the URL's parts, `store` after a
//! credential worked, `erase` after it was refused. Nothing is written to CtrlGit's files,
//! nothing is logged, and passwords in memory are overwritten when forgotten.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The parts of a git credential exchange CtrlGit reads; any other line is ignored.
#[derive(Default)]
struct Fields {
    protocol: Option<String>,
    host: Option<String>,
    path: Option<String>,
    username: Option<String>,
    password: Option<String>,
}

impl Fields {
    fn parse(text: &str) -> Self {
        let mut fields = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let slot = match key {
                "protocol" => &mut fields.protocol,
                "host" => &mut fields.host,
                "path" => &mut fields.path,
                "username" => &mut fields.username,
                "password" => &mut fields.password,
                _ => continue,
            };
            *slot = Some(value.to_string());
        }
        fields
    }
}

impl Drop for Fields {
    fn drop(&mut self) {
        if let Some(password) = self.password.take() {
            crate::askpass::wipe(password);
        }
    }
}

/// A credential that worked.
struct Credential {
    protocol: String,
    host: String,
    path: Option<String>,
    username: String,
    password: String,
    /// In the keychain as it is here: storing it again writes nothing.
    saved: bool,
}

impl Drop for Credential {
    fn drop(&mut self) {
        crate::askpass::wipe(std::mem::take(&mut self.password));
    }
}

impl Credential {
    /// What git's `credential_match` checks: every part the request names is the same here.
    fn matches(&self, want: &Fields) -> bool {
        want.protocol
            .as_deref()
            .is_some_and(|protocol| protocol == self.protocol)
            && want.host.as_deref().is_some_and(|host| host == self.host)
            && want
                .path
                .as_deref()
                .is_none_or(|path| Some(path) == self.path.as_deref())
            && want
                .username
                .as_deref()
                .is_none_or(|username| username == self.username)
    }
}

/// Where credentials outlive CtrlGit: [`SystemKeychain`], or a stand-in in tests. `Ok(None)`
/// when nothing is saved under `account`; `Err` when the keychain can't be reached.
pub trait Keychain {
    fn read(&self, account: &str) -> Result<Option<String>, String>;
    fn write(&self, account: &str, secret: &str) -> Result<(), String>;
    fn delete(&self, account: &str) -> Result<(), String>;
}

/// The name CtrlGit's entries have in the system's keychain.
pub const KEYCHAIN_SERVICE: &str = "CtrlGit";

static TEST_SERVICE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Makes [`SystemKeychain`] keep this process's entries under `service` instead of
/// [`KEYCHAIN_SERVICE`], for the whole process and once (`false` if a service was already
/// set). For a test against the real keychain: what it saves, reads and forgets
/// ([`CredentialCache::forget_all`] forgets every saved credential) is then its own, never the
/// credentials of the user of the machine. The app never calls it.
#[doc(hidden)]
pub fn use_keychain_service_for_tests(service: String) -> bool {
    TEST_SERVICE.set(service).is_ok()
}

/// The service of this process's entries: [`KEYCHAIN_SERVICE`], or one of their own for the
/// settings of another folder ([`keychain_service_for`]).
fn keychain_service() -> &'static str {
    static SERVICE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    if let Some(service) = TEST_SERVICE.get() {
        return service;
    }
    SERVICE.get_or_init(|| {
        keychain_service_for(std::env::var_os(crate::config::CONFIG_DIR_ENV).as_deref())
    })
}

/// The keychain service of the settings in `config_dir` (`CTRLGIT_CONFIG_DIR`): with a folder
/// of their own, `CtrlGit (<absolute folder>)`, so that a CtrlGit started on scratch settings
/// (a test, a manual run) reads and writes its own tokens, passwords and git credentials, never
/// those of the user's settings; [`KEYCHAIN_SERVICE`] without one (decision of 18/12/2026,
/// phase 3b of the 0.34 plan). The git credential helper, started by git with the app's
/// environment, takes the same.
pub fn keychain_service_for(config_dir: Option<&std::ffi::OsStr>) -> String {
    match config_dir.filter(|dir| !dir.is_empty()) {
        Some(dir) => {
            let dir = std::path::absolute(dir).unwrap_or_else(|_| std::path::PathBuf::from(dir));
            format!("{KEYCHAIN_SERVICE} ({})", dir.display())
        }
        None => KEYCHAIN_SERVICE.to_string(),
    }
}
/// The entry listing the others (no secret in it), so that they can all be forgotten.
const SAVED_LIST: &str = "git:saved";

/// How long a call to the system's keychain is waited for.
pub const KEYCHAIN_TIMEOUT: Duration = Duration::from_secs(5);

/// What a call to a keychain given up on answers.
pub const KEYCHAIN_DID_NOT_ANSWER: &str = "the keychain did not answer";

/// What a keychain that is there and did not let CtrlGit in answers, before its own words: it is
/// locked, or its request to unlock it was dismissed. It may still hold what was asked.
pub const KEYCHAIN_NO_ACCESS: &str = "Couldn't access platform storage";

/// The words of a keychain's error, [`KEYCHAIN_NO_ACCESS`] first when its kind says so: the
/// words of the store under it change with the desktop.
pub(crate) fn keychain_error(error: keyring::Error) -> String {
    match error {
        keyring::Error::NoStorageAccess(why) => format!("{KEYCHAIN_NO_ACCESS}: {why}"),
        error => error.to_string(),
    }
}

/// The system's keychain: the Secret Service (GNOME Keyring, KWallet) on Linux, the Keychain on
/// macOS, the Credential Manager on Windows. A call that has no answer in [`KEYCHAIN_TIMEOUT`]
/// makes it given up on for the rest of the session ([`BoundedKeychain`]): on Linux a new D-Bus
/// session without a Secret Service never answers, and the pull requests waited for their token
/// forever (review 2026-11-18, phase 10).
pub struct SystemKeychain;

static SYSTEM_KEYCHAIN: BoundedKeychain = BoundedKeychain::new(&KeyringKeychain, KEYCHAIN_TIMEOUT);

/// Whether the system's keychain has answered every call so far; once `false`, CtrlGit goes on
/// without it until it closes (the status bar and Settings say so). An atomic load: for a frame.
pub fn system_keychain_answers() -> bool {
    !SYSTEM_KEYCHAIN.given_up()
}

/// Gives the system's keychain up, as a call with no answer in time does: for a test of what
/// the app says then, in a process of its own. The app never calls it.
#[doc(hidden)]
pub fn give_up_system_keychain_for_tests() {
    SYSTEM_KEYCHAIN.given_up.store(true, Ordering::Relaxed);
}

impl Keychain for SystemKeychain {
    fn read(&self, account: &str) -> Result<Option<String>, String> {
        SYSTEM_KEYCHAIN.read(account)
    }

    fn write(&self, account: &str, secret: &str) -> Result<(), String> {
        SYSTEM_KEYCHAIN.write(account, secret)
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        SYSTEM_KEYCHAIN.delete(account)
    }
}

/// A keychain whose calls are waited for at most a time: each runs on a thread of its own, and
/// one with no answer by then fails with [`KEYCHAIN_DID_NOT_ANSWER`], as does every later call
/// at once (no thread more waits on a keychain that does not answer). What the late call does
/// in the end is dropped. A failed call already leaves the memory only, for the session
/// ([`CredentialCache`], [`crate::secrets`]).
pub struct BoundedKeychain {
    inner: &'static (dyn Keychain + Sync),
    limit: Duration,
    given_up: AtomicBool,
}

impl BoundedKeychain {
    pub const fn new(inner: &'static (dyn Keychain + Sync), limit: Duration) -> Self {
        Self {
            inner,
            limit,
            given_up: AtomicBool::new(false),
        }
    }

    /// Whether a call went without an answer for the time limit.
    pub fn given_up(&self) -> bool {
        self.given_up.load(Ordering::Relaxed)
    }

    fn call<T: Send + 'static>(
        &self,
        what: impl FnOnce(&dyn Keychain) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        if self.given_up() {
            return Err(KEYCHAIN_DID_NOT_ANSWER.into());
        }
        let inner = self.inner;
        let (tx, rx) = crossbeam_channel::bounded(1);
        std::thread::Builder::new()
            .name("ctrlgit-keychain".into())
            .spawn(move || {
                let _ = tx.send(what(inner));
            })
            .map_err(|error| error.to_string())?;
        match rx.recv_timeout(self.limit) {
            Ok(answer) => answer,
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                if !self.given_up.swap(true, Ordering::Relaxed) {
                    log::warn!(
                        "The system keychain did not answer in {} s: CtrlGit goes on without it until it closes",
                        self.limit.as_secs_f32()
                    );
                }
                Err(KEYCHAIN_DID_NOT_ANSWER.into())
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                Err("the keychain call stopped without an answer".into())
            }
        }
    }
}

impl Keychain for BoundedKeychain {
    fn read(&self, account: &str) -> Result<Option<String>, String> {
        let account = account.to_string();
        self.call(move |keychain| keychain.read(&account))
    }

    fn write(&self, account: &str, secret: &str) -> Result<(), String> {
        let account = account.to_string();
        let secret = secret.to_string();
        self.call(move |keychain| {
            let written = keychain.write(&account, &secret);
            crate::askpass::wipe(secret);
            written
        })
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        let account = account.to_string();
        self.call(move |keychain| keychain.delete(&account))
    }
}

/// The system's keychain through the `keyring` crate, with no time limit.
struct KeyringKeychain;

impl Keychain for KeyringKeychain {
    fn read(&self, account: &str) -> Result<Option<String>, String> {
        match keyring::Entry::new(keychain_service(), account)
            .and_then(|entry| entry.get_password())
        {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(keychain_error(error)),
        }
    }

    fn write(&self, account: &str, secret: &str) -> Result<(), String> {
        keyring::Entry::new(keychain_service(), account)
            .and_then(|entry| entry.set_password(secret))
            .map_err(keychain_error)
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        match keyring::Entry::new(keychain_service(), account)
            .and_then(|entry| entry.delete_credential())
        {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(keychain_error(error)),
        }
    }
}

/// The keychain entry naming the user last saved for a URL (no secret in it): git asks with
/// no user name unless the URL has one.
fn user_account(protocol: &str, host: &str, path: Option<&str>) -> String {
    match path {
        Some(path) => format!("git:{protocol}://{host}/{path}"),
        None => format!("git:{protocol}://{host}"),
    }
}

/// The keychain entry holding the password of `username` for a URL.
fn password_account(protocol: &str, host: &str, path: Option<&str>, username: &str) -> String {
    format!("{} {username}", user_account(protocol, host, path))
}

/// The credentials of this CtrlGit session.
#[derive(Default)]
pub struct CredentialCache {
    entries: Vec<Credential>,
    /// The keychain failed once: the memory only, for the rest of the session.
    keychain_failed: bool,
}

impl CredentialCache {
    /// Answers one exchange of git's credential helper protocol: `action` is `get`, `store` or
    /// `erase`, `input` the lines git wrote; `keychain`, when credentials are saved. Only a
    /// `get` that finds a credential has an answer.
    pub fn handle(
        &mut self,
        action: &str,
        input: &str,
        keychain: Option<&dyn Keychain>,
    ) -> Option<String> {
        let fields = Fields::parse(input);
        let keychain = keychain.filter(|_| !self.keychain_failed);
        match action {
            "get" => self.get(&fields, keychain),
            "store" => {
                self.store(&fields, keychain);
                None
            }
            "erase" => {
                self.erase(&fields, keychain);
                None
            }
            _ => None,
        }
    }

    /// Forgets every credential: those of the session and those saved in `keychain`.
    pub fn forget_all(&mut self, keychain: &dyn Keychain) -> Result<(), String> {
        self.entries.clear();
        let saved = keychain.read(SAVED_LIST)?.unwrap_or_default();
        for account in saved.lines().filter(|line| !line.is_empty()) {
            keychain.delete(account)?;
        }
        keychain.delete(SAVED_LIST)
    }

    /// What the keychain answered; a failure is logged once (never with a secret) and leaves
    /// the memory only.
    fn reached<T>(&mut self, result: Result<T, String>) -> Option<T> {
        result
            .map_err(|error| {
                log::warn!("The system keychain can't be used, credentials are kept for this session only: {error}");
                self.keychain_failed = true;
            })
            .ok()
    }

    fn get(&mut self, want: &Fields, keychain: Option<&dyn Keychain>) -> Option<String> {
        if let Some(found) = self.entries.iter().rev().find(|entry| entry.matches(want)) {
            return Some(format!(
                "username={}\npassword={}\n",
                found.username, found.password
            ));
        }
        let (keychain, Some(protocol), Some(host)) = (keychain?, &want.protocol, &want.host) else {
            return None;
        };
        let path = want.path.as_deref();
        let username = match &want.username {
            Some(username) => username.clone(),
            None => self.reached(keychain.read(&user_account(protocol, host, path)))??,
        };
        let password =
            self.reached(keychain.read(&password_account(protocol, host, path, &username)))??;
        let answer = format!("username={username}\npassword={password}\n");
        self.entries.push(Credential {
            protocol: protocol.clone(),
            host: host.clone(),
            path: want.path.clone(),
            username,
            password,
            saved: true,
        });
        Some(answer)
    }

    fn store(&mut self, given: &Fields, keychain: Option<&dyn Keychain>) {
        let (Some(protocol), Some(host), Some(username), Some(password)) = (
            &given.protocol,
            &given.host,
            &given.username,
            &given.password,
        ) else {
            return;
        };
        let same_account = |entry: &Credential| {
            entry.protocol == *protocol
                && entry.host == *host
                && entry.path == given.path
                && entry.username == *username
        };
        let mut saved = self
            .entries
            .iter()
            .any(|entry| same_account(entry) && entry.saved && entry.password == *password);
        self.entries.retain(|entry| !same_account(entry));
        if let Some(keychain) = keychain.filter(|_| !saved) {
            let path = given.path.as_deref();
            let (user_entry, password_entry) = (
                user_account(protocol, host, path),
                password_account(protocol, host, path, username),
            );
            let written = keychain
                .write(&password_entry, password)
                .and_then(|()| keychain.write(&user_entry, username))
                .and_then(|()| {
                    let mut list = keychain.read(SAVED_LIST)?.unwrap_or_default();
                    let before = list.len();
                    for account in [&password_entry, &user_entry] {
                        if !list.lines().any(|line| line == account) {
                            list.push_str(account);
                            list.push('\n');
                        }
                    }
                    if list.len() == before {
                        Ok(())
                    } else {
                        keychain.write(SAVED_LIST, &list)
                    }
                });
            saved = self.reached(written).is_some();
        }
        self.entries.push(Credential {
            protocol: protocol.clone(),
            host: host.clone(),
            path: given.path.clone(),
            username: username.clone(),
            password: password.clone(),
            saved,
        });
    }

    /// Forgets what matches. Since git 2.41 a refused credential comes with its password: only
    /// that one goes, not one stored since by another command.
    fn erase(&mut self, refused: &Fields, keychain: Option<&dyn Keychain>) {
        let is_refused = |password: &str| {
            refused
                .password
                .as_deref()
                .is_none_or(|refused| refused == password)
        };
        self.entries
            .retain(|entry| !(entry.matches(refused) && is_refused(&entry.password)));
        let (Some(keychain), Some(protocol), Some(host)) =
            (keychain, &refused.protocol, &refused.host)
        else {
            return;
        };
        let path = refused.path.as_deref();
        let user_entry = user_account(protocol, host, path);
        let last_user = self.reached(keychain.read(&user_entry)).flatten();
        let Some(username) = refused.username.clone().or_else(|| last_user.clone()) else {
            return;
        };
        let password_entry = password_account(protocol, host, path, &username);
        let Some(Some(saved)) = self.reached(keychain.read(&password_entry)) else {
            return;
        };
        if is_refused(&saved) {
            let mut deleted = keychain.delete(&password_entry);
            if last_user.as_deref() == Some(username.as_str()) {
                deleted = deleted.and_then(|()| keychain.delete(&user_entry));
            }
            self.reached(deleted);
        }
        crate::askpass::wipe(saved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    impl CredentialCache {
        fn handle_mem(&mut self, action: &str, input: &str) -> Option<String> {
            self.handle(action, input, None)
        }
    }

    /// A keychain in memory; `broken` fails every call, as a locked or missing Secret Service.
    #[derive(Default)]
    struct FakeKeychain {
        entries: RefCell<BTreeMap<String, String>>,
        broken: bool,
    }

    impl Keychain for FakeKeychain {
        fn read(&self, account: &str) -> Result<Option<String>, String> {
            if self.broken {
                return Err("locked".into());
            }
            Ok(self.entries.borrow().get(account).cloned())
        }
        fn write(&self, account: &str, secret: &str) -> Result<(), String> {
            if self.broken {
                return Err("locked".into());
            }
            self.entries
                .borrow_mut()
                .insert(account.to_string(), secret.to_string());
            Ok(())
        }
        fn delete(&self, account: &str) -> Result<(), String> {
            if self.broken {
                return Err("locked".into());
            }
            self.entries.borrow_mut().remove(account);
            Ok(())
        }
    }

    const STORED: &str = "protocol=https\nhost=dev.azure.com\nusername=me\npassword=pat-1\n";

    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn settings_read__a_config_folder_of_its_own_has_a_keychain_service_of_its_own() {
        use std::ffi::OsStr;
        assert_eq!(keychain_service_for(None), KEYCHAIN_SERVICE);
        assert_eq!(keychain_service_for(Some(OsStr::new(""))), KEYCHAIN_SERVICE);
        let folder = std::env::temp_dir().join("ctrlgit-scratch-settings");
        assert_eq!(
            keychain_service_for(Some(folder.as_os_str())),
            format!("CtrlGit ({})", folder.display())
        );
        // A relative folder is named as the absolute one CtrlGit reads.
        let relative = keychain_service_for(Some(OsStr::new("scratch")));
        let absolute = std::path::absolute("scratch").expect("absolute");
        assert_eq!(relative, format!("CtrlGit ({})", absolute.display()));
    }

    #[test]
    fn a_saved_credential_answers_after_a_restart_until_it_is_refused() {
        let keychain = FakeKeychain::default();
        CredentialCache::default().handle("store", STORED, Some(&keychain));
        assert_eq!(
            keychain
                .entries
                .borrow()
                .get("git:https://dev.azure.com me")
                .map(String::as_str),
            Some("pat-1")
        );

        // A new session: read from the keychain, with or without the user name in the URL.
        let mut restarted = CredentialCache::default();
        let answer = Some("username=me\npassword=pat-1\n".to_string());
        assert_eq!(restarted.handle("get", AZURE, Some(&keychain)), answer);
        assert_eq!(
            CredentialCache::default().handle(
                "get",
                "protocol=https\nhost=dev.azure.com\nusername=me\n",
                Some(&keychain)
            ),
            answer
        );
        assert_eq!(
            CredentialCache::default().handle(
                "get",
                "protocol=https\nhost=dev.azure.com\nusername=you\n",
                Some(&keychain)
            ),
            None
        );
        // Stored again after it worked: nothing is written (a keychain write per command).
        keychain.entries.borrow_mut().insert(
            "git:https://dev.azure.com me".into(),
            "changed-elsewhere".into(),
        );
        restarted.handle("store", STORED, Some(&keychain));
        assert_eq!(
            keychain.entries.borrow()["git:https://dev.azure.com me"],
            "changed-elsewhere"
        );
        keychain
            .entries
            .borrow_mut()
            .insert("git:https://dev.azure.com me".into(), "pat-1".into());

        // Saving off: the keychain is neither read nor written.
        assert_eq!(CredentialCache::default().handle("get", AZURE, None), None);

        // Refused: gone from the keychain too.
        CredentialCache::default().handle("erase", STORED, Some(&keychain));
        assert_eq!(
            CredentialCache::default().handle("get", AZURE, Some(&keychain)),
            None
        );
        assert!(
            !keychain
                .entries
                .borrow()
                .contains_key("git:https://dev.azure.com me")
        );
        assert!(
            !keychain
                .entries
                .borrow()
                .contains_key("git:https://dev.azure.com")
        );
    }

    #[test]
    fn a_refused_old_password_leaves_the_new_one_saved() {
        let keychain = FakeKeychain::default();
        CredentialCache::default().handle(
            "store",
            "protocol=https\nhost=h\nusername=me\npassword=new\n",
            Some(&keychain),
        );
        CredentialCache::default().handle(
            "erase",
            "protocol=https\nhost=h\nusername=me\npassword=old\n",
            Some(&keychain),
        );
        assert!(
            CredentialCache::default()
                .handle("get", "protocol=https\nhost=h\n", Some(&keychain))
                .is_some()
        );
    }

    #[test]
    fn forgetting_removes_every_saved_entry() {
        let keychain = FakeKeychain::default();
        let mut cache = CredentialCache::default();
        cache.handle("store", STORED, Some(&keychain));
        cache.handle(
            "store",
            "protocol=https\nhost=gitlab.corp\npath=a/b.git\nusername=x\npassword=y\n",
            Some(&keychain),
        );
        assert_eq!(
            keychain.entries.borrow().len(),
            5,
            "two passwords, two users, the list"
        );
        cache.forget_all(&keychain).unwrap();
        assert!(keychain.entries.borrow().is_empty());
        assert_eq!(cache.handle("get", AZURE, Some(&keychain)), None);
    }

    /// A keychain whose `read` of "slow" never answers in a test; counts the calls it got.
    struct Stuck {
        calls: std::sync::atomic::AtomicUsize,
    }

    impl Keychain for Stuck {
        fn read(&self, account: &str) -> Result<Option<String>, String> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            if account == "slow" {
                std::thread::sleep(Duration::from_secs(60));
            }
            Ok(Some(format!("secret of {account}")))
        }
        fn write(&self, _: &str, _: &str) -> Result<(), String> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    }

    /// Review 2026-11-18, phase 10: a keychain that never answers is given up on after the
    /// limit, and for the rest of the session, without a thread more waiting on it.
    #[test]
    fn a_keychain_that_does_not_answer_is_given_up_on_for_the_session() {
        static STUCK: Stuck = Stuck {
            calls: std::sync::atomic::AtomicUsize::new(0),
        };
        let keychain = BoundedKeychain::new(&STUCK, Duration::from_millis(300));
        assert_eq!(
            keychain.read("fast"),
            Ok(Some("secret of fast".to_string()))
        );
        assert!(!keychain.given_up());

        let started = std::time::Instant::now();
        assert_eq!(keychain.read("slow"), Err(KEYCHAIN_DID_NOT_ANSWER.into()));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        assert!(keychain.given_up());

        // Every later call fails at once, and reaches the keychain no more.
        let started = std::time::Instant::now();
        assert_eq!(keychain.read("fast"), Err(KEYCHAIN_DID_NOT_ANSWER.into()));
        assert_eq!(
            keychain.write("fast", "s"),
            Err(KEYCHAIN_DID_NOT_ANSWER.into())
        );
        assert_eq!(keychain.delete("fast"), Err(KEYCHAIN_DID_NOT_ANSWER.into()));
        assert!(started.elapsed() < Duration::from_millis(100));
        assert_eq!(STUCK.calls.load(Ordering::Relaxed), 2);

        // A git credential exchange goes on with the memory only.
        let mut cache = CredentialCache::default();
        cache.handle("store", STORED, Some(&keychain));
        assert!(cache.keychain_failed);
        assert_eq!(
            cache.handle("get", AZURE, Some(&keychain)),
            Some("username=me\npassword=pat-1\n".to_string())
        );
    }

    #[test]
    fn an_unreachable_keychain_leaves_the_session_memory() {
        let keychain = FakeKeychain {
            broken: true,
            ..Default::default()
        };
        let mut cache = CredentialCache::default();
        cache.handle("store", STORED, Some(&keychain));
        assert!(cache.keychain_failed);
        assert_eq!(
            cache.handle("get", AZURE, Some(&keychain)),
            Some("username=me\npassword=pat-1\n".to_string())
        );
    }

    const AZURE: &str = "protocol=https\nhost=dev.azure.com\n";

    #[test]
    fn a_stored_credential_answers_the_same_host_until_it_is_refused() {
        let mut cache = CredentialCache::default();
        assert_eq!(cache.handle_mem("get", AZURE), None);
        cache.handle_mem(
            "store",
            "protocol=https\nhost=dev.azure.com\nusername=me\npassword=pat-1\n",
        );
        let answer = Some("username=me\npassword=pat-1\n".to_string());
        assert_eq!(cache.handle_mem("get", AZURE), answer);
        assert_eq!(
            cache.handle_mem("get", "protocol=https\nhost=dev.azure.com\nusername=me\n"),
            answer
        );
        assert_eq!(
            cache.handle_mem(
                "get",
                "protocol=https\nhost=dev.azure.com\nusername=other\n"
            ),
            None
        );
        assert_eq!(
            cache.handle_mem("get", "protocol=https\nhost=github.com\n"),
            None
        );
        assert_eq!(
            cache.handle_mem("get", "protocol=http\nhost=dev.azure.com\n"),
            None
        );
        cache.handle_mem(
            "erase",
            "protocol=https\nhost=dev.azure.com\nusername=me\npassword=pat-1\n",
        );
        assert_eq!(cache.handle_mem("get", AZURE), None);
    }

    #[test]
    fn a_new_password_replaces_the_old_and_erasing_the_old_keeps_the_new() {
        let mut cache = CredentialCache::default();
        cache.handle_mem(
            "store",
            "protocol=https\nhost=h\nusername=me\npassword=old\n",
        );
        cache.handle_mem(
            "store",
            "protocol=https\nhost=h\nusername=me\npassword=new\n",
        );
        cache.handle_mem(
            "erase",
            "protocol=https\nhost=h\nusername=me\npassword=old\n",
        );
        assert_eq!(
            cache.handle_mem("get", "protocol=https\nhost=h\n"),
            Some("username=me\npassword=new\n".to_string())
        );
        assert_eq!(cache.entries.len(), 1);
    }

    #[test]
    fn with_use_http_path_each_repository_has_its_own_credential() {
        let mut cache = CredentialCache::default();
        cache.handle_mem(
            "store",
            "protocol=https\nhost=h\npath=org/a.git\nusername=me\npassword=a\n",
        );
        assert_eq!(
            cache.handle_mem("get", "protocol=https\nhost=h\npath=org/b.git\n"),
            None
        );
        assert!(
            cache
                .handle_mem("get", "protocol=https\nhost=h\npath=org/a.git\n")
                .is_some()
        );
    }

    #[test]
    fn an_incomplete_credential_is_not_stored() {
        let mut cache = CredentialCache::default();
        cache.handle_mem("store", "protocol=https\nhost=h\nusername=me\n");
        cache.handle_mem("store", "host=h\nusername=me\npassword=p\n");
        assert!(cache.entries.is_empty());
    }
}
