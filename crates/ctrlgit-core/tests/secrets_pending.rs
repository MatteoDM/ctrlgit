//! The window's first load does not wait for the keychain (on Linux without Secret Service it
//! held the first frame 5 s): the config comes without its secrets, marked pending, a save made
//! meanwhile leaves the keychain alone, and the secrets are filled in once it answered.
//!
//! One test in its own binary: the keychain of the settings is one per process.

mod common;

use ctrlgit_core::config::{
    CONFIG_DIR_ENV, fill_pending_secrets, load_config_checked, load_config_checked_without_waiting,
    save_config,
};
use ctrlgit_core::credential_cache::Keychain;
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// A keychain in memory whose reads wait until [`Gate::open`].
#[derive(Clone, Default)]
struct GatedKeychain {
    entries: Arc<Mutex<BTreeMap<String, String>>>,
    gate: Arc<Gate>,
}

#[derive(Default)]
struct Gate {
    open: Mutex<bool>,
    opened: Condvar,
}

impl Gate {
    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.opened.notify_all();
    }

    fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.opened.wait(open).unwrap();
        }
    }
}

impl Keychain for GatedKeychain {
    fn read(&self, account: &str) -> Result<Option<String>, String> {
        self.gate.wait();
        Ok(self.entries.lock().unwrap().get(account).cloned())
    }

    fn write(&self, account: &str, secret: &str) -> Result<(), String> {
        self.entries
            .lock()
            .unwrap()
            .insert(account.to_string(), secret.to_string());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        self.entries.lock().unwrap().remove(account);
        Ok(())
    }
}

#[test]
fn the_first_load_does_not_wait_for_the_keychain_and_a_save_meanwhile_keeps_its_tokens() {
    let dir = std::env::temp_dir().join(format!("ctrlgit_secrets_pending_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: the only test of this binary, before any thread reads the environment.
    unsafe { std::env::set_var(CONFIG_DIR_ENV, &dir) };

    let keychain = GatedKeychain::default();
    keychain.entries.lock().unwrap().extend([
        (
            "settings:saved".to_string(),
            "forge:github.com\n".to_string(),
        ),
        ("forge:github.com".to_string(), "ghp_saved".to_string()),
    ]);
    ctrlgit_core::secrets::use_keychain(Box::new(keychain.clone()));

    // No config.json yet: the defaults, saved at once (with the keychain still silent).
    let started = Instant::now();
    let (mut config, problem) = load_config_checked_without_waiting();
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the first load waited for the keychain: {:?}",
        started.elapsed()
    );
    assert!(problem.is_none());
    assert!(config.secrets_pending, "the secrets are still to come");
    assert!(config.integrations.github.token.is_empty());

    // A setting changed before the keychain answered: its empty token deletes nothing.
    config.ui_zoom_factor = 1.25;
    save_config(&mut config).expect("saved");
    assert!(
        !fill_pending_secrets(&mut config),
        "nothing to fill while the keychain is read"
    );

    keychain.gate.open();
    let deadline = Instant::now() + Duration::from_secs(10);
    while ctrlgit_core::secrets::is_loading() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(fill_pending_secrets(&mut config), "filled once it answered");
    assert!(!config.secrets_pending);
    assert_eq!(config.integrations.github.token, "ghp_saved");
    assert!(!fill_pending_secrets(&mut config), "only once");

    save_config(&mut config).expect("saved");
    ctrlgit_core::secrets::flush(Duration::from_secs(10));
    assert_eq!(
        keychain
            .entries
            .lock()
            .unwrap()
            .get("forge:github.com")
            .map(String::as_str),
        Some("ghp_saved"),
        "the saved token is still in the keychain"
    );
    // Every other load waits, as before, and has the token.
    let (again, _) = load_config_checked();
    assert!(!again.secrets_pending);
    assert_eq!(again.integrations.github.token, "ghp_saved");
    assert!((again.ui_zoom_factor - 1.25).abs() < f32::EPSILON);

    let _ = std::fs::remove_dir_all(&dir);
}
