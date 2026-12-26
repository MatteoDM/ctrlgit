//! The secrets of the settings — the forge Personal Access Tokens and the AI assistant's API
//! key — live in the system's keychain ([`SystemKeychain`], service [`KEYCHAIN_SERVICE`]), never in
//! `config.json`: a token under `forge:<host>` (the exact server name,
//! [`forge_host_name`]), a key under `ai:<provider>`, the passphrase of an SSH key under
//! `ssh-passphrase:<fingerprint>` ([`crate::ssh::passphrase`], only when the user chose so). The config's fields (`ForgeAccountConfig::token`,
//! `AiConfig::api_key`) are read from old files but never written; they are the in-memory copy
//! Settings edits and requests read, filled from here when a config is loaded ([`fill`]) and
//! written back here when it is saved ([`save`]).
//!
//! The keychain is read once, when [`use_keychain`] is called at startup, on a thread of its
//! own; loading a config waits for it, but for the window's first load, which goes on without
//! the secrets and gets them a moment later ([`crate::config::fill_pending_secrets`]). Writes happen on that thread too, a moment after the last
//! change (a host typed letter by letter is one write), and only for the values that changed. A
//! keychain that can't be reached leaves the secrets in memory, for this session only, and
//! [`status`] says so. Until [`use_keychain`] is called (tests, the credential helper) there is
//! no keychain at all: the memory only.
//!
//! [`SystemKeychain`]: crate::credential_cache::SystemKeychain
//! [`KEYCHAIN_SERVICE`]: crate::credential_cache::KEYCHAIN_SERVICE

use crate::ai::AiProvider;
use crate::config::{AppConfig, ForgeAccountConfig, IntegrationsConfig, forge_host_name};
use crate::credential_cache::Keychain;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The entry listing the others (no secret in it), read first at startup.
const SAVED_LIST: &str = "settings:saved";
/// Quiet time after a change before it is written; a change keeps coming no longer than
/// [`LONGEST_WAIT`].
const DEBOUNCE: Duration = Duration::from_millis(400);
const LONGEST_WAIT: Duration = Duration::from_secs(2);
/// How long loading a config waits for the keychain before going on without it.
const LOAD_TIMEOUT: Duration = Duration::from_secs(5);

/// The keychain entry of the token for the server `host` (a host setting or a remote's host,
/// with or without scheme, user or port); `None` for no server.
pub fn forge_account(host: &str) -> Option<String> {
    let name = forge_host_name(host);
    (!name.is_empty()).then(|| format!("forge:{name}"))
}

/// The keychain entry of the API key of `provider`.
pub fn ai_account(provider: AiProvider) -> String {
    format!("ai:{provider:?}").to_lowercase()
}

/// The [`SecretsStatus::SessionOnly`] reason when no keychain was ever asked (the tests).
pub const NO_KEYCHAIN_IN_USE: &str = "no keychain in use";

/// Where the secrets of the settings are kept, for Settings to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretsStatus {
    /// The keychain is being read.
    Loading,
    /// Saved in the system's keychain.
    Keychain,
    /// In memory only, until CtrlGit closes; why.
    SessionOnly(String),
}

enum Wake {
    /// A value changed: written after [`DEBOUNCE`].
    Change,
    /// Written now ([`SecretStore::flush`], a migration).
    Now,
}

type AfterSaved = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct State {
    loading: bool,
    /// No keychain, or one that can't be reached: the memory only, for the session.
    problem: Option<String>,
    /// The secrets, by keychain entry.
    values: BTreeMap<String, String>,
    /// Counts the changes the writer has to see; `written` is the last one it saw.
    generation: u64,
    written: u64,
    /// Run once the keychain holds the secrets of an old config file: removes them from it.
    after_saved: Option<AfterSaved>,
    writer: Option<crossbeam_channel::Sender<Wake>>,
}

/// The secrets of this session, and the thread writing them to the keychain.
pub struct SecretStore {
    state: Mutex<State>,
    changed: Condvar,
}

impl SecretStore {
    /// A store with no keychain: the memory only.
    pub fn without_keychain() -> Self {
        Self {
            state: Mutex::new(State {
                problem: Some(NO_KEYCHAIN_IN_USE.into()),
                ..State::default()
            }),
            changed: Condvar::new(),
        }
    }

    /// A store saving in `keychain`, read on a thread started here.
    pub fn with_keychain(keychain: Box<dyn Keychain + Send>) -> Arc<Self> {
        let store = Arc::new(Self::without_keychain());
        store.attach(keychain);
        store
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts reading and writing `keychain`; what is already in memory stays.
    fn attach(self: &Arc<Self>, keychain: Box<dyn Keychain + Send>) {
        let (tx, rx) = crossbeam_channel::unbounded();
        {
            let mut state = self.lock();
            state.loading = true;
            state.problem = None;
            state.writer = Some(tx);
        }
        let store = Arc::clone(self);
        let started = std::thread::Builder::new()
            .name("ctrlgit-secrets".into())
            .spawn(move || store.run(keychain.as_ref(), &rx));
        if let Err(error) = started {
            self.give_up(&mut self.lock(), error.to_string());
        }
    }

    /// The memory only from now on; a failure is logged once (never with a secret).
    fn give_up(&self, state: &mut State, error: String) {
        log::warn!(
            "The system keychain can't be used, tokens and keys are kept for this session only: {error}"
        );
        state.loading = false;
        state.problem = Some(error);
        state.writer = None;
        state.written = state.generation;
        self.changed.notify_all();
    }

    /// The state once the keychain has been read, or given up on after [`LOAD_TIMEOUT`].
    fn ready(&self) -> MutexGuard<'_, State> {
        let deadline = Instant::now() + LOAD_TIMEOUT;
        let mut state = self.lock();
        while state.loading {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.give_up(
                    &mut state,
                    crate::credential_cache::KEYCHAIN_DID_NOT_ANSWER.into(),
                );
                break;
            }
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        state
    }

    fn run(&self, keychain: &dyn Keychain, wake: &crossbeam_channel::Receiver<Wake>) {
        let mut saved = match load(keychain) {
            Ok(saved) => saved,
            Err(error) => return self.give_up(&mut self.lock(), error),
        };
        {
            let mut state = self.lock();
            if !state.loading {
                return; // Given up on: the session goes on without the keychain.
            }
            for (account, secret) in &saved {
                state
                    .values
                    .entry(account.clone())
                    .or_insert_with(|| secret.clone());
            }
            state.loading = false;
            self.changed.notify_all();
        }
        while let Ok(first) = wake.recv() {
            let started = Instant::now();
            let mut now = matches!(first, Wake::Now);
            while !now && started.elapsed() < LONGEST_WAIT {
                match wake.recv_timeout(DEBOUNCE) {
                    Ok(Wake::Change) => {}
                    Ok(Wake::Now) => now = true,
                    Err(_) => break,
                }
            }
            // Taken with the values: the old file loses its secrets only once these are written.
            let (wanted, generation, after_saved) = {
                let mut state = self.lock();
                (
                    state.values.clone(),
                    state.generation,
                    state.after_saved.take(),
                )
            };
            if let Err(error) = write_changes(keychain, &mut saved, &wanted) {
                return self.give_up(&mut self.lock(), error);
            }
            if let Some(after_saved) = after_saved {
                after_saved();
            }
            let mut state = self.lock();
            state.written = state.written.max(generation);
            self.changed.notify_all();
        }
    }

    /// Gives the forge accounts and the AI provider of `config` that have no secret in memory
    /// the one saved for their exact server, or provider.
    pub fn fill(&self, config: &mut AppConfig) {
        self.fill_except(config, &BTreeSet::new());
    }

    /// [`Self::fill`], but for the entries of `cleared` (`forge:<host>`, `ai:<provider>`): secrets
    /// the user cleared, which stay empty.
    pub fn fill_except(&self, config: &mut AppConfig, cleared: &BTreeSet<String>) {
        let state = self.ready();
        let saved = |entry: Option<String>| {
            entry
                .filter(|entry| !cleared.contains(entry))
                .and_then(|entry| state.values.get(&entry))
        };
        for (account, default_host) in accounts_mut(&mut config.integrations) {
            if account.token.trim().is_empty()
                && let Some(saved) = saved(server_account(account, default_host))
            {
                account.token = saved.clone();
            }
        }
        if config.ai.api_key.trim().is_empty()
            && let Some(saved) = saved(Some(ai_account(config.ai.provider)))
        {
            config.ai.api_key = saved.clone();
        }
        let cleared = cleared.iter().filter(|entry| entry.starts_with("forge:"));
        config.servers_had.extend(cleared.cloned());
        remember_servers(config);
    }

    /// The tokens and the AI key of `from`, the settings of this session, laid over those of
    /// `to`, server by server: for *Retry* of a settings file that could not be read, whose
    /// changes the keychain did not take meanwhile ([`crate::config::retry_reading_config`]).
    /// A token typed is kept, and one removed stays removed; a server only `to` names keeps the
    /// keychain's. While `from` waits for the keychain its empty fields say nothing: only what
    /// was typed is laid over.
    pub fn carry_secrets(from: &AppConfig, to: &mut AppConfig) {
        let known = !from.secrets_pending;
        let mut session: BTreeMap<String, String> = BTreeMap::new();
        for (account, default_host) in accounts(&from.integrations) {
            // An empty one says "removed" only of a server these settings had a token for.
            if let Some(entry) = server_account(account, default_host)
                && ((known && from.servers_had.contains(&entry))
                    || !account.token.trim().is_empty())
            {
                // The first account of a server, as `save` keeps it.
                session
                    .entry(entry)
                    .or_insert_with(|| account.token.clone());
            }
        }
        for (account, default_host) in accounts_mut(&mut to.integrations) {
            if let Some(token) = server_account(account, default_host).and_then(|e| session.get(&e))
            {
                account.token = token.clone();
            }
        }
        if from.ai.provider == to.ai.provider && (known || !from.ai.api_key.trim().is_empty()) {
            to.ai.api_key = from.ai.api_key.clone();
        }
    }

    /// Takes the secrets of `config` as they are now: a token per server, the key of the
    /// selected AI provider (those of the others stay). A token is removed only when these settings
    /// had it ([`AppConfig::servers_had`]), and it was cleared or its server removed: any other server
    /// is one the file lost (SETTINGS-3 of the data loss hunt), a newer version's, or one another
    /// instance added. Returns whether anything changed.
    pub fn save(&self, config: &AppConfig) -> bool {
        if config.secrets_pending {
            // Loaded before the keychain answered: its empty fields are not "no token".
            return false;
        }
        let mut state = self.ready();
        let mut values: BTreeMap<String, String> = state
            .values
            .iter()
            .filter(|(entry, _)| !config.servers_had.contains(entry.as_str()))
            .map(|(entry, secret)| (entry.clone(), secret.clone()))
            .collect();
        let mut servers: BTreeMap<String, String> = BTreeMap::new();
        for (account, default_host) in accounts(&config.integrations) {
            let token = account.token.trim();
            if let Some(entry) = server_account(account, default_host).filter(|_| !token.is_empty())
            {
                servers.entry(entry).or_insert_with(|| token.to_string());
            }
        }
        values.extend(servers);
        let key = config.ai.api_key.trim();
        let ai = ai_account(config.ai.provider);
        if key.is_empty() {
            values.remove(&ai);
        } else {
            values.insert(ai, key.to_string());
        }
        if values == state.values {
            return false;
        }
        state.values = values;
        state.generation += 1;
        if let Some(writer) = &state.writer {
            let _ = writer.send(Wake::Change);
        }
        true
    }

    /// Takes the secrets an old config file had ([`Self::save`]) and writes them now; once the
    /// keychain holds them, `after_saved` runs (it removes them from the file). With no keychain
    /// it never runs: the file keeps them until it is saved again.
    pub fn migrate(&self, config: &AppConfig, after_saved: impl FnOnce() + Send + 'static) {
        if config.secrets_pending {
            // Nothing is written yet: the old file keeps its secrets until a later load.
            return;
        }
        self.save(config);
        let mut state = self.ready();
        if let Some(writer) = state.writer.clone() {
            state.after_saved = Some(Box::new(after_saved));
            state.generation += 1;
            let _ = writer.send(Wake::Now);
        }
    }

    /// Writes what changed now and waits for it, at most `timeout` (on exit, in tests).
    pub fn flush(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let mut state = self.ready();
        let target = state.generation;
        let Some(writer) = state.writer.as_ref().filter(|_| state.written < target) else {
            return;
        };
        let _ = writer.send(Wake::Now);
        while state.written < target {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// The secret saved under `entry`, once the keychain has been read (it may take a moment:
    /// off the UI thread).
    pub fn secret(&self, entry: &str) -> Option<String> {
        self.ready().values.get(entry).cloned()
    }

    /// Saves `secret` under `entry`, or deletes the entry with `None`; written to the keychain
    /// a moment later, as a token is.
    pub fn set_secret(&self, entry: &str, secret: Option<&str>) {
        let mut state = self.ready();
        let changed = match secret {
            Some(secret) => {
                state.values.get(entry).map(String::as_str) != Some(secret) && {
                    state.values.insert(entry.to_string(), secret.to_string());
                    true
                }
            }
            None => state.values.remove(entry).is_some(),
        };
        if changed {
            state.generation += 1;
            if let Some(writer) = &state.writer {
                let _ = writer.send(Wake::Change);
            }
        }
    }

    /// Deletes every entry whose name starts with `prefix`.
    pub fn remove_prefix(&self, prefix: &str) {
        let mut state = self.ready();
        let before = state.values.len();
        state.values.retain(|entry, _| !entry.starts_with(prefix));
        if state.values.len() != before {
            state.generation += 1;
            if let Some(writer) = &state.writer {
                let _ = writer.send(Wake::Change);
            }
        }
    }

    /// How many entries start with `prefix`; `None` while the keychain is still being read.
    /// Never waits: Settings asks it while drawing.
    pub fn count_prefix(&self, prefix: &str) -> Option<usize> {
        let state = self.lock();
        (!state.loading).then(|| {
            state
                .values
                .keys()
                .filter(|entry| entry.starts_with(prefix))
                .count()
        })
    }

    /// The API key saved for `provider`, empty when none: Settings shows it when the provider
    /// is chosen.
    pub fn ai_key(&self, provider: AiProvider) -> String {
        self.ready()
            .values
            .get(&ai_account(provider))
            .cloned()
            .unwrap_or_default()
    }

    /// Whether the keychain is still being read. Never waits.
    pub fn is_loading(&self) -> bool {
        self.lock().loading
    }

    pub fn status(&self) -> SecretsStatus {
        let state = self.lock();
        match &state.problem {
            _ if state.loading => SecretsStatus::Loading,
            Some(problem) => SecretsStatus::SessionOnly(problem.clone()),
            None => SecretsStatus::Keychain,
        }
    }
}

/// The forge accounts of the settings, each with the server it stands for when its host is
/// empty, in the order [`IntegrationsConfig::token_for_host`] tries them.
fn accounts(
    integrations: &IntegrationsConfig,
) -> impl Iterator<Item = (&ForgeAccountConfig, &'static str)> {
    [
        (&integrations.github, "github.com"),
        (&integrations.gitlab, "gitlab.com"),
        (&integrations.azure_devops, "dev.azure.com"),
        (&integrations.bitbucket, "bitbucket.org"),
    ]
    .into_iter()
    .chain(integrations.custom_hosts.iter().map(|custom| (custom, "")))
}

fn accounts_mut(
    integrations: &mut IntegrationsConfig,
) -> impl Iterator<Item = (&mut ForgeAccountConfig, &'static str)> {
    [
        (&mut integrations.github, "github.com"),
        (&mut integrations.gitlab, "gitlab.com"),
        (&mut integrations.azure_devops, "dev.azure.com"),
        (&mut integrations.bitbucket, "bitbucket.org"),
    ]
    .into_iter()
    .chain(
        integrations
            .custom_hosts
            .iter_mut()
            .map(|custom| (custom, "")),
    )
}

/// The keychain entry of an account's server; `None` for a custom host not named yet.
fn server_account(account: &ForgeAccountConfig, default_host: &str) -> Option<String> {
    forge_account(&account.host).or_else(|| forge_account(default_host))
}

/// Everything CtrlGit saved for the settings.
fn load(keychain: &dyn Keychain) -> Result<BTreeMap<String, String>, String> {
    let mut saved = BTreeMap::new();
    for entry in read_list(keychain)? {
        if let Some(secret) = keychain.read(&entry)? {
            saved.insert(entry, secret);
        }
    }
    Ok(saved)
}

/// The entries the keychain's list names now.
fn read_list(keychain: &dyn Keychain) -> Result<BTreeSet<String>, String> {
    let list = keychain.read(SAVED_LIST)?.unwrap_or_default();
    Ok(list
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect())
}

/// Writes the entries of `wanted` that differ from `saved` (what the keychain holds) and deletes
/// those gone; `saved` follows each step that succeeded. The list is read again first and only
/// this process's entries change in it: another CtrlGit may have listed a token since this one
/// read the keychain, and an entry missing from the list is never read again.
fn write_changes(
    keychain: &dyn Keychain,
    saved: &mut BTreeMap<String, String>,
    wanted: &BTreeMap<String, String>,
) -> Result<(), String> {
    let mut written = read_list(keychain)?;
    let mut listed: BTreeSet<String> = written.iter().chain(saved.keys()).cloned().collect();
    // Listed before it is written: an entry missing from the list is never read again.
    if wanted.keys().any(|entry| !listed.contains(entry)) {
        listed.extend(wanted.keys().cloned());
        write_list(keychain, &listed)?;
        written.clone_from(&listed);
    }
    for (entry, secret) in wanted {
        if saved.get(entry) != Some(secret) {
            keychain.write(entry, secret)?;
            saved.insert(entry.clone(), secret.clone());
        }
    }
    let gone: Vec<String> = saved
        .keys()
        .filter(|entry| !wanted.contains_key(*entry))
        .cloned()
        .collect();
    for entry in gone {
        keychain.delete(&entry)?;
        saved.remove(&entry);
        listed.remove(&entry);
    }
    if listed != written {
        write_list(keychain, &listed)?;
    }
    Ok(())
}

fn write_list(keychain: &dyn Keychain, listed: &BTreeSet<String>) -> Result<(), String> {
    if listed.is_empty() {
        return keychain.delete(SAVED_LIST);
    }
    let list: String = listed.iter().map(|entry| format!("{entry}\n")).collect();
    keychain.write(SAVED_LIST, &list)
}

/// The secrets of this CtrlGit process.
static STORE: LazyLock<Arc<SecretStore>> =
    LazyLock::new(|| Arc::new(SecretStore::without_keychain()));

/// Saves the secrets of the settings in `keychain` from now on, and reads those saved before.
/// Called once, at startup, by the app only: tests never reach the system's keychain.
pub fn use_keychain(keychain: Box<dyn Keychain + Send>) {
    STORE.attach(keychain);
}

/// See [`SecretStore::fill`].
pub fn fill(config: &mut AppConfig) {
    STORE.fill(config);
}

/// See [`SecretStore::fill_except`].
pub fn fill_except(config: &mut AppConfig, cleared: &BTreeSet<String>) {
    STORE.fill_except(config, cleared);
}

/// Adds to [`AppConfig::servers_had`] the servers `config` has a token for now.
pub(crate) fn remember_servers(config: &mut AppConfig) {
    let held = held(config);
    let servers = held.into_iter().filter(|entry| entry.starts_with("forge:"));
    config.servers_had.extend(servers);
}

/// Adds to [`AppConfig::servers_had`] every server `config` names, before the keychain gives their
/// tokens: one removed meanwhile loses the token it has there.
pub(crate) fn remember_servers_named(config: &mut AppConfig) {
    let named: Vec<String> = accounts(&config.integrations)
        .filter_map(|(account, default_host)| server_account(account, default_host))
        .collect();
    config.servers_had.extend(named);
}

/// *Remove Server* of `host` in Settings: the next save takes its token out of the keychain, also one
/// these settings never had (the file had lost the server, and it was added again without its token).
/// Called once the server is out of `config`: another account of the same server keeps it.
pub fn server_removed(config: &mut AppConfig, host: &str) {
    let removed = forge_account(host);
    let still_named = accounts(&config.integrations)
        .any(|(account, default_host)| server_account(account, default_host) == removed);
    if !still_named {
        config.servers_had.extend(removed);
    }
}

/// The keychain entries (`forge:<host>`, `ai:<provider>`) whose secret `config` holds, not
/// empty: what a config loaded before the keychain answered had, to tell later which of them
/// the user cleared meanwhile ([`crate::config::fill_pending_secrets`]). Names only.
pub fn held(config: &AppConfig) -> BTreeSet<String> {
    let mut held: BTreeSet<String> = accounts(&config.integrations)
        .filter(|(account, _)| !account.token.trim().is_empty())
        .filter_map(|(account, default_host)| server_account(account, default_host))
        .collect();
    if !config.ai.api_key.trim().is_empty() {
        held.insert(ai_account(config.ai.provider));
    }
    held
}

/// See [`SecretStore::is_loading`].
pub fn is_loading() -> bool {
    STORE.is_loading()
}

/// See [`SecretStore::save`].
pub fn save(config: &AppConfig) -> bool {
    STORE.save(config)
}

/// See [`SecretStore::migrate`].
pub fn migrate(config: &AppConfig, after_saved: impl FnOnce() + Send + 'static) {
    STORE.migrate(config, after_saved);
}

/// See [`SecretStore::flush`].
pub fn flush(timeout: Duration) {
    STORE.flush(timeout);
}

/// See [`SecretStore::secret`].
pub fn secret(entry: &str) -> Option<String> {
    STORE.secret(entry)
}

/// See [`SecretStore::set_secret`].
pub fn set_secret(entry: &str, secret: Option<&str>) {
    STORE.set_secret(entry, secret);
}

/// See [`SecretStore::remove_prefix`].
pub fn remove_prefix(prefix: &str) {
    STORE.remove_prefix(prefix);
}

/// See [`SecretStore::count_prefix`].
pub fn count_prefix(prefix: &str) -> Option<usize> {
    STORE.count_prefix(prefix)
}

/// See [`SecretStore::ai_key`].
pub fn ai_key(provider: AiProvider) -> String {
    STORE.ai_key(provider)
}

/// See [`SecretStore::status`]; the system's keychain given up on by another read (the token
/// of a pull request, a git credential) is said too: the secrets typed now stay in memory.
pub fn status() -> SecretsStatus {
    match STORE.status() {
        SecretsStatus::Keychain if !crate::credential_cache::system_keychain_answers() => {
            SecretsStatus::SessionOnly(crate::credential_cache::KEYCHAIN_DID_NOT_ANSWER.into())
        }
        status => status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{parse_config, remove_secrets_from_files};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A keychain in memory counting its writes; `broken` fails every call, as a locked or
    /// missing Secret Service. Never the system's: tests don't touch the real keychain.
    #[derive(Clone, Default)]
    struct FakeKeychain {
        entries: Arc<Mutex<BTreeMap<String, String>>>,
        writes: Arc<AtomicUsize>,
        broken: bool,
    }

    impl FakeKeychain {
        fn get(&self, account: &str) -> Option<String> {
            self.entries.lock().unwrap().get(account).cloned()
        }
        fn store(&self) -> Arc<SecretStore> {
            SecretStore::with_keychain(Box::new(self.clone()))
        }
    }

    impl Keychain for FakeKeychain {
        fn read(&self, account: &str) -> Result<Option<String>, String> {
            if self.broken {
                return Err("locked".into());
            }
            Ok(self.get(account))
        }
        fn write(&self, account: &str, secret: &str) -> Result<(), String> {
            if self.broken {
                return Err("locked".into());
            }
            self.writes.fetch_add(1, Ordering::SeqCst);
            self.entries
                .lock()
                .unwrap()
                .insert(account.into(), secret.into());
            Ok(())
        }
        fn delete(&self, account: &str) -> Result<(), String> {
            if self.broken {
                return Err("locked".into());
            }
            self.entries.lock().unwrap().remove(account);
            Ok(())
        }
    }

    const WAIT: Duration = Duration::from_secs(10);

    fn custom(host: &str, token: &str) -> ForgeAccountConfig {
        ForgeAccountConfig {
            host: host.into(),
            token: token.into(),
            ..ForgeAccountConfig::default()
        }
    }

    fn configured() -> AppConfig {
        let mut config = AppConfig::default();
        config.integrations.github.token = "gh-secret".into();
        config
            .integrations
            .custom_hosts
            .push(custom("https://Git.Corp.Internal:8443/tfs", "corp-secret"));
        config.ai.provider = AiProvider::OpenAi;
        config.ai.model = "gpt-4o".into();
        config.ai.api_key = "sk-secret".into();
        config
    }

    /// `configured()` as a later session reads it from config.json: no secret in it.
    fn as_saved(config: &AppConfig) -> AppConfig {
        serde_json::from_str(&serde_json::to_string(config).unwrap()).unwrap()
    }

    #[test]
    fn tokens_and_keys_are_saved_in_the_keychain_and_never_in_the_config_file() {
        let keychain = FakeKeychain::default();
        let store = keychain.store();
        let config = configured();
        assert!(store.save(&config));
        store.flush(WAIT);
        assert_eq!(store.status(), SecretsStatus::Keychain);
        assert_eq!(
            keychain.get("forge:github.com").as_deref(),
            Some("gh-secret")
        );
        assert_eq!(
            keychain.get("forge:git.corp.internal").as_deref(),
            Some("corp-secret")
        );
        assert_eq!(keychain.get("ai:openai").as_deref(), Some("sk-secret"));
        assert_eq!(keychain.get("forge:gitlab.com"), None, "no token, no entry");

        let file = crate::config::export_config_to_string(&config).unwrap();
        for secret in [
            "gh-secret",
            "corp-secret",
            "sk-secret",
            "\"token\"",
            "\"api_key\"",
        ] {
            assert!(
                !file.contains(secret),
                "{secret} written to config.json:\n{file}"
            );
        }

        // A later session: the file has no secret, the keychain gives them back.
        let mut restarted = as_saved(&config);
        assert!(restarted.integrations.github.token.is_empty());
        keychain.store().fill(&mut restarted);
        assert_eq!(restarted.integrations.github.token, "gh-secret");
        assert_eq!(restarted.integrations.custom_hosts[0].token, "corp-secret");
        assert_eq!(restarted.ai.api_key, "sk-secret");
        assert_eq!(restarted.ai.effective_api_key(), "sk-secret");
        assert_eq!(
            restarted
                .integrations
                .token_for_host("git.corp.internal:8443")
                .as_deref(),
            Some("corp-secret")
        );
    }

    #[test]
    fn a_saved_token_is_given_back_only_to_the_server_it_was_saved_for() {
        let keychain = FakeKeychain::default();
        let store = keychain.store();
        store.save(&configured());
        store.flush(WAIT);

        let mut other = AppConfig::default();
        other.integrations.github.host = "github.com.attacker.net".into();
        other.integrations.custom_hosts = vec![
            custom("git.corp.internal.attacker.net", ""),
            custom("corp.internal", ""),
            custom("", ""),
        ];
        other.ai.provider = AiProvider::Claude;
        keychain.store().fill(&mut other);
        assert!(other.integrations.github.token.is_empty());
        assert!(
            other
                .integrations
                .custom_hosts
                .iter()
                .all(|custom| custom.token.is_empty())
        );
        assert!(other.ai.api_key.is_empty(), "OpenAI's key is not Claude's");
    }

    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn settings_save__a_newer_versions_servers_keep_their_tokens() {
        let keychain = FakeKeychain::default();
        let store = keychain.store();
        store.save(&configured());
        store.flush(WAIT);
        let server = "forge:git.corp.internal";
        assert!(keychain.get(server).is_some(), "{:?}", keychain.entries);

        // A newer version's servers, read as the defaults: their tokens stay.
        let store = keychain.store();
        let mut newer = AppConfig::default();
        store.fill(&mut newer);
        newer.integrations.github.token = "gh-changed".into();
        store.save(&newer);
        store.flush(WAIT);
        assert_eq!(keychain.get(server).as_deref(), Some("corp-secret"));
        assert_eq!(
            keychain.get("forge:github.com").as_deref(),
            Some("gh-changed")
        );
        // A server these settings name loses a token removed here: a sign-out stays one.
        newer.integrations.github.token.clear();
        store.save(&newer);
        store.flush(WAIT);
        assert_eq!(keychain.get("forge:github.com"), None);
        assert_eq!(keychain.get(server).as_deref(), Some("corp-secret"));

        // Named by the settings and then removed from them: its token goes.
        let store = keychain.store();
        let mut own = configured();
        store.fill(&mut own);
        store.save(&own);
        own.integrations.custom_hosts.clear();
        store.save(&own);
        store.flush(WAIT);
        assert_eq!(keychain.get(server), None);
    }

    /// SETTINGS-3 of the data loss hunt: a server the settings of this session never had is one the
    /// file lost, and its token stays, also for the same server added again by hand.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn settings_save__a_server_the_file_lost_keeps_its_token() {
        let keychain = FakeKeychain::default();
        let store = keychain.store();
        store.save(&configured());
        store.flush(WAIT);
        let server = "forge:git.corp.internal";

        let store = keychain.store();
        let mut defaults = AppConfig::default();
        store.fill(&mut defaults);
        store.save(&defaults);
        // Added again, no token typed: a letter at a time, each saved.
        defaults
            .integrations
            .custom_hosts
            .push(custom("git.corp", ""));
        store.save(&defaults);
        defaults.integrations.custom_hosts[0].host = "git.corp.internal".into();
        store.save(&defaults);
        store.save(&defaults);
        store.flush(WAIT);
        assert_eq!(keychain.get(server).as_deref(), Some("corp-secret"));

        // Another read of the settings, on a thread, finds the server and its token (a list of pull
        // requests): it says nothing of these settings.
        store.fill(&mut defaults.clone());
        store.save(&defaults);
        store.flush(WAIT);
        assert_eq!(keychain.get(server).as_deref(), Some("corp-secret"));

        // The next start finds it.
        let store = keychain.store();
        let mut again = defaults.clone();
        store.fill(&mut again);
        assert_eq!(again.integrations.custom_hosts[0].token, "corp-secret");
        // Its host changed: the token goes with the new name, the old one's is removed.
        again.integrations.custom_hosts[0].host = "git.corp.example".into();
        store.save(&again);
        store.flush(WAIT);
        assert_eq!(keychain.get(server), None);
        assert_eq!(
            keychain.get("forge:git.corp.example").as_deref(),
            Some("corp-secret")
        );

        // Lost again, added again with no token, and removed in Settings: gone.
        let store = keychain.store();
        let mut lost = AppConfig::default();
        store.fill(&mut lost);
        lost.integrations
            .custom_hosts
            .push(custom("git.corp.example", ""));
        store.save(&lost);
        // Twice: one of the two removed takes nothing away.
        let again = custom("https://git.corp.example", "");
        lost.integrations.custom_hosts.push(again);
        lost.integrations.custom_hosts.remove(0);
        server_removed(&mut lost, "git.corp.example");
        store.save(&lost);
        store.flush(WAIT);
        assert!(keychain.get("forge:git.corp.example").is_some());
        lost.integrations.custom_hosts.clear();
        server_removed(&mut lost, "git.corp.example");
        store.save(&lost);
        store.flush(WAIT);
        assert_eq!(keychain.get("forge:git.corp.example"), None);
    }

    /// *Retry* of a file not read at the start: a server added again meanwhile with no token has the
    /// file's, as the keychain keeps it; one whose token was cleared here stays cleared.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn settings_read__a_retry_takes_no_token_the_session_never_had() {
        let mut session = AppConfig::default();
        session
            .integrations
            .custom_hosts
            .push(custom("git.corp.internal", ""));
        session.integrations.github.token = "typed".into();
        remember_servers(&mut session);
        session.integrations.github.token.clear();
        let mut file = configured();
        SecretStore::carry_secrets(&session, &mut file);
        assert_eq!(file.integrations.custom_hosts[0].token, "corp-secret");
        assert_eq!(file.integrations.github.token, "");
    }

    /// A server removed in Settings while the keychain was still being read.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn settings_save__a_server_removed_before_the_keychain_answered_loses_its_token() {
        let keychain = FakeKeychain::default();
        let store = keychain.store();
        store.save(&configured());
        store.flush(WAIT);

        let store = keychain.store();
        let mut config = configured();
        for (account, _) in accounts_mut(&mut config.integrations) {
            account.token.clear();
        }
        remember_servers_named(&mut config);
        config.integrations.custom_hosts.clear();
        store.fill(&mut config);
        store.save(&config);
        store.flush(WAIT);
        assert_eq!(keychain.get("forge:git.corp.internal"), None);
        assert!(keychain.get("forge:github.com").is_some());
    }

    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn settings_save__a_token_another_instance_saved_meanwhile_is_kept() {
        let keychain = FakeKeychain::default();
        let mut first = AppConfig::default();
        first.integrations.github.token = "gh-secret".into();
        let a = keychain.store();
        remember_servers(&mut first);
        a.save(&first);
        a.flush(WAIT);

        // A second CtrlGit, started now, adds a server of its own.
        let b = keychain.store();
        let mut second = AppConfig::default();
        b.fill(&mut second);
        second
            .integrations
            .custom_hosts
            .push(custom("git.corp.internal", "corp-secret"));
        b.save(&second);
        b.flush(WAIT);

        // The first one, which never saw that server, saves a new secret, then removes one.
        first.ai.provider = AiProvider::OpenAi;
        first.ai.api_key = "sk-secret".into();
        a.save(&first);
        a.flush(WAIT);
        first.integrations.github.token.clear();
        a.save(&first);
        a.flush(WAIT);

        // The next start still reads the second one's token.
        let mut restarted = AppConfig::default();
        restarted
            .integrations
            .custom_hosts
            .push(custom("git.corp.internal", ""));
        keychain.store().fill(&mut restarted);
        assert_eq!(
            restarted.integrations.custom_hosts[0].token, "corp-secret",
            "{:?}",
            keychain.entries
        );
        assert_eq!(keychain.get("forge:github.com"), None, "removed here");
    }

    #[test]
    fn only_what_changed_is_written() {
        let keychain = FakeKeychain::default();
        let store = keychain.store();
        let mut config = configured();
        store.save(&config);
        store.flush(WAIT);
        let written = keychain.writes.load(Ordering::SeqCst);
        assert_eq!(written, 4, "three secrets and the list");

        // Saved again (any other setting changed): nothing for the keychain.
        config.ui_zoom_factor = 1.2;
        assert!(!store.save(&config));
        store.flush(WAIT);
        assert_eq!(keychain.writes.load(Ordering::SeqCst), written);

        // Typed one letter at a time: one write, of the last value.
        for typed in ["gh-n", "gh-ne", "gh-new"] {
            config.integrations.github.token = typed.into();
            // As `save_config` does before each save.
            remember_servers(&mut config);
            store.save(&config);
        }
        store.flush(WAIT);
        assert_eq!(keychain.writes.load(Ordering::SeqCst), written + 1);
        assert_eq!(keychain.get("forge:github.com").as_deref(), Some("gh-new"));

        // Moved to another server: the token goes with it; a removed host loses its own.
        config.integrations.github.host = "github.mycorp.com".into();
        config.integrations.custom_hosts.clear();
        store.save(&config);
        store.flush(WAIT);
        assert_eq!(keychain.get("forge:github.com"), None);
        assert_eq!(keychain.get("forge:git.corp.internal"), None);
        assert_eq!(
            keychain.get("forge:github.mycorp.com").as_deref(),
            Some("gh-new")
        );
        assert_eq!(
            keychain.get(SAVED_LIST).as_deref(),
            Some("ai:openai\nforge:github.mycorp.com\n")
        );
        remember_servers(&mut config);

        // Everything cleared: nothing left, not even the list.
        config.integrations.github.token.clear();
        config.ai.api_key.clear();
        store.save(&config);
        store.flush(WAIT);
        assert!(
            keychain.entries.lock().unwrap().is_empty(),
            "{:?}",
            keychain.entries
        );
    }

    #[test]
    fn each_ai_provider_keeps_its_own_key() {
        let keychain = FakeKeychain::default();
        let store = keychain.store();
        let mut config = configured();
        store.save(&config);

        // Settings chose another provider: its own key, none yet.
        config.ai.provider = AiProvider::Claude;
        config.ai.api_key = store.ai_key(AiProvider::Claude);
        assert!(config.ai.api_key.is_empty());
        config.ai.api_key = "sk-ant".into();
        store.save(&config);
        store.flush(WAIT);
        assert_eq!(keychain.get("ai:claude").as_deref(), Some("sk-ant"));
        assert_eq!(keychain.get("ai:openai").as_deref(), Some("sk-secret"));
        assert_eq!(store.ai_key(AiProvider::OpenAi), "sk-secret");
    }

    #[test]
    fn an_unreachable_keychain_keeps_the_secrets_for_this_session_only() {
        let keychain = FakeKeychain {
            broken: true,
            ..FakeKeychain::default()
        };
        let store = keychain.store();
        let config = configured();
        store.save(&config);
        store.flush(WAIT);
        assert_eq!(store.status(), SecretsStatus::SessionOnly("locked".into()));

        let mut reloaded = as_saved(&config);
        store.fill(&mut reloaded);
        assert_eq!(reloaded.integrations.github.token, "gh-secret");
        assert_eq!(reloaded.ai.api_key, "sk-secret");

        let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&ran);
        store.migrate(&config, move || flag.store(true, Ordering::SeqCst));
        store.flush(WAIT);
        assert!(
            !ran.load(Ordering::SeqCst),
            "the old file keeps what the keychain could not take"
        );
        assert!(matches!(
            SecretStore::without_keychain().status(),
            SecretsStatus::SessionOnly(_)
        ));
    }

    #[test]
    fn old_config_files_move_their_secrets_to_the_keychain() {
        let old = r#"{
            "ctrlgit.configVersion": 3,
            "ctrlgit.ui.theme": "nord",
            "ctrlgit.ai": {
                "provider": "OpenAi", "model": "gpt-4o", "endpoint": "https://api.openai.com/v1",
                "api_key": "sk-old", "prompt_style": "Standard", "max_tokens": 300, "temperature": 0.2
            },
            "ctrlgit.integrations": {
                "github": { "enabled": true, "host": "github.com", "token": "gh-old", "username": "me", "preferred_protocol": "https" },
                "gitlab": { "enabled": true, "host": "gitlab.com", "token": "", "username": "", "preferred_protocol": "https" },
                "custom_hosts": [ { "host": "git.corp", "token": "corp-old" } ]
            }
        }"#;
        let dir = std::env::temp_dir().join(format!(
            "cg_secrets_{}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, old).unwrap();
        std::fs::write(dir.join("config.v2.json.bak"), old).unwrap();

        let (config, _) = parse_config(old);
        assert_eq!(config.integrations.github.token, "gh-old");
        assert_eq!(config.ai.api_key, "sk-old");

        let keychain = FakeKeychain::default();
        let store = keychain.store();
        let file = path.clone();
        store.migrate(&config, move || remove_secrets_from_files(&file));
        store.flush(WAIT);
        assert_eq!(keychain.get("forge:github.com").as_deref(), Some("gh-old"));
        assert_eq!(keychain.get("forge:git.corp").as_deref(), Some("corp-old"));
        assert_eq!(keychain.get("ai:openai").as_deref(), Some("sk-old"));

        for file in [path.clone(), dir.join("config.v2.json.bak")] {
            let content = std::fs::read_to_string(&file).unwrap();
            for secret in ["gh-old", "corp-old", "sk-old", "\"token\"", "\"api_key\""] {
                assert!(
                    !content.contains(secret),
                    "{secret} left in {}:\n{content}",
                    file.display()
                );
            }
            // Everything else is still read: the AI settings without their key, too.
            let (mut migrated, _) = parse_config(&content);
            assert_eq!(migrated.ui_theme, "nord");
            assert_eq!(migrated.ai.provider, AiProvider::OpenAi);
            // Its model too, as the file had it. What reading it makes of it depends on the
            // keychain's answer (`config::keychain_answered`): this test process has none, while
            // the app fills the key from its keychain first and keeps the model (the targeted
            // review of 0.33, minor 27).
            assert!(content.contains("\"gpt-4o\""), "{content}");
            assert_eq!(migrated.integrations.github.username, "me");
            store.fill(&mut migrated);
            assert_eq!(migrated.integrations.github.token, "gh-old");
            assert_eq!(migrated.ai.api_key, "sk-old");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
