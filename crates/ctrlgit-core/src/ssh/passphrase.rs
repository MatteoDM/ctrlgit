//! The passphrases of SSH keys, remembered as the user chose — in *Settings → SSH* or in the
//! dialog that asks one (`ctrlgit.ssh.passphraseStorage`): not at all (*ask*, the default), in
//! memory until CtrlGit closes (*session*), or also in the system's keychain (*keychain*,
//! [`crate::secrets`], one entry per key, `ssh-passphrase:<fingerprint>`), so that it is not asked
//! again after a restart. In the keychain it is protected by the user's sign-in to the system,
//! as CtrlGit's tokens are.
//!
//! - Any key ssh asks about, in every SSH mode: the user's own `~/.ssh` keys in the System mode
//!   as much as CtrlGit's key. The key is the file ssh names in its question ([`key_file`]).
//! - Remembered only after the user typed it in CtrlGit's dialog and it opened that key
//!   ([`keys::passphrase_opens`], decrypted in process): a wrong passphrase is never remembered,
//!   so it is never given again and again.
//! - Checked twice when kept in the keychain: before it is saved there (also when the user moves
//!   from *session* to *keychain* with passphrases in memory), and again each time it is read
//!   back, the first time ssh asks for that key after a restart. One that no longer opens the
//!   key (the file was replaced) is deleted from the keychain, and the user is asked again.
//! - Given only to ssh asking for that key's passphrase, while the key file is as it was. Git's
//!   own questions (HTTPS user names and passwords) never get it.
//! - Never written to a file of CtrlGit's, never logged; overwritten in memory when forgotten.
//!   Leaving *keychain* deletes the saved copies; *ask* drops those in memory too, as do
//!   *Forget* and *Forget Saved Credentials*.
//! - With it, the background fetch — which may not ask the user anything — can use the keys too:
//!   its ssh gets an askpass token that answers remembered passphrases and nothing else
//!   ([`crate::askpass`]).
//!
//! Saving to and deleting from the keychain go through one thread of their own, in the order
//! they were asked, never from the UI thread: [`set_storage`] and [`forget`] only queue them.
//! Reading back happens on the thread of the question that needs it.

use super::keys;
use crate::askpass::wipe;
use crossbeam_channel::Sender;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::SystemTime;

/// The keychain entries of the passphrases start with it.
const ENTRY_PREFIX: &str = "ssh-passphrase:";

/// What becomes of the passphrase of an SSH key once typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PassphraseStorage {
    /// Nothing: ssh asks it each time it needs it.
    #[default]
    Ask,
    /// Kept in memory until CtrlGit closes.
    Session,
    /// Also saved in the system's keychain: not asked again after a restart.
    Keychain,
}

impl PassphraseStorage {
    pub const ALL: [PassphraseStorage; 3] = [
        PassphraseStorage::Ask,
        PassphraseStorage::Session,
        PassphraseStorage::Keychain,
    ];

    /// The choice a `ctrlgit.ssh.passphraseStorage` value names; anything else is
    /// [`PassphraseStorage::Ask`].
    pub fn from_setting(value: &str) -> Self {
        match value {
            "session" => PassphraseStorage::Session,
            "keychain" => PassphraseStorage::Keychain,
            _ => PassphraseStorage::Ask,
        }
    }

    /// The value saved in `ctrlgit.ssh.passphraseStorage`.
    pub fn setting(self) -> &'static str {
        match self {
            PassphraseStorage::Ask => "ask",
            PassphraseStorage::Session => "session",
            PassphraseStorage::Keychain => "keychain",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PassphraseStorage::Ask => "Ask every time",
            PassphraseStorage::Session => "Remember until CtrlGit closes",
            PassphraseStorage::Keychain => "Remember in the system keychain",
        }
    }

    /// What the choice means, for its tooltip.
    pub fn explanation(self) -> &'static str {
        match self {
            PassphraseStorage::Ask => {
                "Asked each time ssh needs it; the background fetch skips the remotes that need it"
            }
            PassphraseStorage::Session => "Kept in memory until CtrlGit closes, then asked again",
            PassphraseStorage::Keychain => {
                "Saved in the system keychain, where CtrlGit keeps its tokens: not asked again after a restart. It is then protected by your sign-in to this computer: whoever uses your account, or a program running as you, can read it"
            }
        }
    }

    fn code(self) -> u8 {
        self as u8
    }

    fn of_code(code: u8) -> Self {
        match code {
            1 => PassphraseStorage::Session,
            2 => PassphraseStorage::Keychain,
            _ => PassphraseStorage::Ask,
        }
    }
}

static STORAGE: AtomicU8 = AtomicU8::new(0);
static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
/// The choice [`set_storage`] last saw; `None` before its first call.
static APPLIED: Mutex<Option<PassphraseStorage>> = Mutex::new(None);

/// The key file as it was when its passphrase was checked: its size and modification time.
type Stamp = Option<(u64, Option<SystemTime>)>;

struct Kept {
    key: PathBuf,
    stamp: Stamp,
    secret: String,
}

impl Drop for Kept {
    fn drop(&mut self) {
        wipe(std::mem::take(&mut self.secret));
    }
}

fn kept() -> MutexGuard<'static, Vec<Kept>> {
    KEPT.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The choice in force.
pub fn storage() -> PassphraseStorage {
    PassphraseStorage::of_code(STORAGE.load(Ordering::Relaxed))
}

fn stamp(key: &Path) -> Stamp {
    std::fs::metadata(key)
        .ok()
        .map(|meta| (meta.len(), meta.modified().ok()))
}

/// The keychain entry of `key`'s passphrase: by the key's fingerprint, so that it follows the
/// key and not its path. `None` when the key can't be read.
fn entry_of(key: &Path) -> Option<String> {
    keys::read_public_key(key)
        .ok()
        .map(|info| format!("{ENTRY_PREFIX}{}", info.fingerprint))
}

/// Keeps `secret` for `key` in memory, in place of what was kept for it.
fn keep(key: &Path, secret: String) {
    let mut kept = kept();
    kept.retain(|kept| !same_file(&kept.key, key));
    kept.push(Kept {
        key: key.to_path_buf(),
        stamp: stamp(key),
        secret,
    });
}

/// Work for the keychain's thread, done in the order it was queued.
enum Job {
    /// Saves `secret` for `key` if it still opens it and the keychain is still the choice.
    Save { key: PathBuf, secret: String },
    /// Deletes every passphrase the keychain holds.
    DeleteAll,
    /// Answers once the jobs queued before it are done ([`settle`]).
    Done(Sender<()>),
}

fn queue(job: Job) {
    static WORKER: OnceLock<Option<Sender<Job>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = crossbeam_channel::unbounded::<Job>();
        std::thread::Builder::new()
            .name("ctrlgit-ssh-passphrase".into())
            .spawn(move || {
                for job in rx {
                    run(job);
                }
            })
            .ok()
            .map(|_| tx)
    });
    if let Some(worker) = worker {
        let _ = worker.send(job);
    }
}

fn run(job: Job) {
    match job {
        Job::Save { key, secret } => {
            if storage() == PassphraseStorage::Keychain
                && keys::passphrase_opens(&key, &secret)
                && let Some(entry) = entry_of(&key)
            {
                crate::secrets::set_secret(&entry, Some(&secret));
            }
            wipe(secret);
        }
        Job::DeleteAll => crate::secrets::remove_prefix(ENTRY_PREFIX),
        Job::Done(done) => {
            let _ = done.send(());
        }
    }
}

/// Follows `ctrlgit.ssh.passphraseStorage`. Cheap to call every frame: only a change does
/// something, and what reaches the keychain is queued on its thread.
pub fn set_storage(chosen: PassphraseStorage) {
    let mut applied = APPLIED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *applied == Some(chosen) {
        return;
    }
    // At startup there is nothing to move: saved passphrases are read when ssh asks.
    let before = applied.replace(chosen);
    drop(applied);
    STORAGE.store(chosen.code(), Ordering::Relaxed);
    let Some(before) = before else {
        return;
    };
    if chosen == PassphraseStorage::Ask {
        kept().clear();
    }
    // Out of the keychain: its copies are deleted, as the user no longer wants them there.
    if before == PassphraseStorage::Keychain && chosen != PassphraseStorage::Keychain {
        queue(Job::DeleteAll);
    }
    // Into the keychain: what memory holds is checked again, then saved.
    if chosen == PassphraseStorage::Keychain && before != PassphraseStorage::Keychain {
        let carried: Vec<(PathBuf, String)> = kept()
            .iter()
            .map(|kept| (kept.key.clone(), kept.secret.clone()))
            .collect();
        for (key, secret) in carried {
            queue(Job::Save { key, secret });
        }
    }
}

/// Forgets every remembered passphrase now: in memory and in the keychain.
pub fn forget() {
    kept().clear();
    queue(Job::DeleteAll);
}

/// Drops what memory holds, as when CtrlGit closes; the keychain keeps its copies.
pub fn forget_session() {
    kept().clear();
}

/// How many keys have their passphrase in memory now: for Settings. Reads no file.
pub fn kept_count() -> usize {
    kept().len()
}

/// How many keys have their passphrase in the keychain; `None` while it is being read.
/// Never waits: Settings asks it while drawing.
pub fn saved_count() -> Option<usize> {
    crate::secrets::count_prefix(ENTRY_PREFIX)
}

/// Whether ssh started without the user asking may be handed remembered passphrases: whenever
/// the user chose to remember them. Without one for the key ssh asks about, it is refused.
pub(crate) fn ready() -> bool {
    storage() != PassphraseStorage::Ask
}

/// The remembered passphrase of the key ssh names in its question (`prompt_key`): from memory,
/// or — the first time after a restart — from the keychain, kept only if it still opens the key
/// (a stale one is deleted there). `None` otherwise, or when the key file changed since. May
/// wait for the keychain and decrypt the key: called on the thread of the question.
pub(crate) fn answer_for(prompt_key: &str) -> Option<String> {
    let chosen = storage();
    if chosen == PassphraseStorage::Ask {
        return None;
    }
    let key = key_file(prompt_key)?;
    {
        let mut kept = kept();
        if let Some(at) = kept.iter().position(|kept| same_file(&kept.key, &key)) {
            if stamp(&key) == kept[at].stamp {
                return Some(kept[at].secret.clone());
            }
            // The file changed: what was kept may not open it any more.
            kept.remove(at);
        }
    }
    if chosen != PassphraseStorage::Keychain {
        return None;
    }
    let entry = entry_of(&key)?;
    let secret = crate::secrets::secret(&entry)?;
    if !keys::passphrase_opens(&key, &secret) {
        log::info!("A passphrase saved for an SSH key no longer opens it: removed");
        crate::secrets::set_secret(&entry, None);
        wipe(secret);
        return None;
    }
    // The user may have changed their mind while the key was being opened.
    if storage() != PassphraseStorage::Keychain {
        wipe(secret);
        return None;
    }
    keep(&key, secret.clone());
    Some(secret)
}

/// What the user typed for the passphrase of the key ssh named, with what they chose to do
/// with it (`chosen`, in the dialog or Settings): remembered unless it is *ask*, if it opens the
/// key; with *keychain* saved there too. Decrypts the key: call it off the UI thread, after the
/// answer went to ssh.
pub(crate) fn offer(prompt_key: &str, typed: &str, chosen: PassphraseStorage) {
    if chosen == PassphraseStorage::Ask || typed.is_empty() {
        return;
    }
    let Some(key) = key_file(prompt_key) else {
        return;
    };
    if !keys::passphrase_opens(&key, typed) {
        return;
    }
    keep(&key, typed.to_string());
    if chosen == PassphraseStorage::Keychain {
        queue(Job::Save {
            key,
            secret: typed.to_string(),
        });
    }
}

/// Waits until what was queued for the keychain so far is done, at most `timeout`: for tests,
/// and before the window closes.
pub fn settle(timeout: std::time::Duration) {
    let (tx, rx) = crossbeam_channel::bounded::<()>(1);
    queue(Job::Done(tx));
    let _ = rx.recv_timeout(timeout);
}

/// The key file ssh names in its question. ssh prints the path it was given or found:
/// `~/.ssh/id_ed25519`, `C:\Users\me/.ssh/id_ed25519` (Windows' ssh), `/c/Users/me/.ssh/id_ed25519`
/// (Git for Windows' ssh, read here as `c:/Users/…`) or the `C:/…` path CtrlGit gave it. A path
/// of 100 bytes or more was cut by ssh (`'%.100s'`): only CtrlGit's own key, which starts with
/// it, can then be told.
fn key_file(prompt_key: &str) -> Option<PathBuf> {
    let asked = prompt_key.trim();
    if asked.is_empty() {
        return None;
    }
    if asked.len() >= 100 {
        return super::ctrlgit_key()
            .filter(|key| normal(&key.to_string_lossy()).starts_with(&normal(asked)));
    }
    if let Some(rest) = asked.strip_prefix("~/") {
        return super::home_dir().map(|home| home.join(rest));
    }
    #[cfg(windows)]
    if let [b'/', drive, b'/', ..] = asked.as_bytes()
        && drive.is_ascii_alphabetic()
    {
        return Some(PathBuf::from(format!("{}:{}", *drive as char, &asked[2..])));
    }
    Some(PathBuf::from(asked))
}

/// A path as compared: forward slashes, and on Windows without case.
fn normal(path: &str) -> String {
    let path = path.trim().replace('\\', "/");
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    normal(&a.to_string_lossy()) == normal(&b.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::{PassphraseStorage, key_file};
    use std::path::PathBuf;

    #[test]
    fn the_key_is_the_file_ssh_names() {
        assert_eq!(
            key_file("/home/me/.ssh/id_ed25519"),
            Some(PathBuf::from("/home/me/.ssh/id_ed25519"))
        );
        assert_eq!(key_file("  "), None);
        assert!(
            key_file("~/.ssh/id_ed25519").is_some_and(|key| key.ends_with(".ssh/id_ed25519")),
            "the home folder"
        );
        // Cut by ssh at 100 bytes, and not CtrlGit's key: not told.
        let long = format!("/home/me/{}/ctrlgit_ed25519", "deep/".repeat(30));
        assert_eq!(key_file(&long[..100]), None);
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_every_ssh_names_the_same_file() {
        use super::same_file;
        use std::path::Path;
        let git_for_windows = key_file("/c/Users/Me/.ssh/id_ed25519").expect("a path");
        let windows = key_file(r"C:\Users\me/.ssh/id_ed25519").expect("a path");
        let ctrlgit = key_file("C:/Users/me/.ssh/ID_ED25519").expect("a path");
        assert!(same_file(&git_for_windows, &windows));
        assert!(same_file(&windows, &ctrlgit));
        assert!(!same_file(&windows, Path::new("C:/Users/me/.ssh/id_rsa")));
    }

    #[test]
    fn the_setting_names_one_of_three_choices() {
        for storage in PassphraseStorage::ALL {
            assert_eq!(PassphraseStorage::from_setting(storage.setting()), storage);
            assert_eq!(PassphraseStorage::of_code(storage.code()), storage);
        }
        assert_eq!(
            PassphraseStorage::from_setting("disk"),
            PassphraseStorage::Ask
        );
    }

    #[test]
    fn the_keychain_choice_says_what_protects_it() {
        assert!(
            PassphraseStorage::Keychain
                .explanation()
                .contains("protected by your sign-in")
        );
    }
}
