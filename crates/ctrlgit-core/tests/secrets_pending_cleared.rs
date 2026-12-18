//! Code review 2026-11-21, 7: a token cleared in Settings while the keychain was still being
//! read (the window's first seconds, `secrets_pending`) came back: filling the pending secrets
//! fills every empty token from the keychain, and the save after it wrote the token back. A
//! token the config held when it was loaded (one an older version wrote in `config.json`) and
//! that is empty once the keychain answered was cleared by the user: it stays cleared, and
//! leaves the keychain.
//!
//! One test in its own binary: the keychain of the settings is one per process.

mod common;

use ctrlgit_core::config::{
    CONFIG_DIR_ENV, fill_pending_secrets, load_config_checked_without_waiting, save_config,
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
fn a_token_cleared_before_the_keychain_answered_stays_cleared() {
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_secrets_pending_cleared_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: the only test of this binary, before any thread reads the environment.
    unsafe { std::env::set_var(CONFIG_DIR_ENV, &dir) };
    // A config file of an older version, with the GitHub token in it.
    std::fs::write(
        dir.join("config.json"),
        r#"{ "ctrlgit.integrations": { "github": { "token": "ghp_from_the_file" } } }"#,
    )
    .unwrap();

    let keychain = GatedKeychain::default();
    keychain.entries.lock().unwrap().extend([
        (
            "settings:saved".to_string(),
            "forge:github.com\nforge:gitlab.com\n".to_string(),
        ),
        ("forge:github.com".to_string(), "ghp_saved".to_string()),
        ("forge:gitlab.com".to_string(), "glpat-saved".to_string()),
    ]);
    ctrlgit_core::secrets::use_keychain(Box::new(keychain.clone()));

    let (mut config, _) = load_config_checked_without_waiting();
    assert!(config.secrets_pending);
    assert_eq!(config.integrations.github.token, "ghp_from_the_file");

    // The user clears the GitHub token in Settings before the keychain answered.
    config.integrations.github.token.clear();
    save_config(&mut config).expect("saved");

    keychain.gate.open();
    let deadline = Instant::now() + Duration::from_secs(10);
    while ctrlgit_core::secrets::is_loading() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(fill_pending_secrets(&mut config));
    assert_eq!(
        config.integrations.github.token, "",
        "the token cleared stays cleared"
    );
    assert_eq!(
        config.integrations.gitlab.token, "glpat-saved",
        "an empty token the user did not touch is filled"
    );

    // What the app does next: the secrets saved, the cleared one leaves the keychain.
    ctrlgit_core::secrets::save(&config);
    ctrlgit_core::secrets::flush(Duration::from_secs(10));
    let entries = keychain.entries.lock().unwrap().clone();
    assert_eq!(entries.get("forge:github.com"), None, "{entries:?}");
    assert_eq!(
        entries.get("forge:gitlab.com").map(String::as_str),
        Some("glpat-saved")
    );

    let _ = std::fs::remove_dir_all(&dir);
}
