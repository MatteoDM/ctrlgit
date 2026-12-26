//! `config.json` cut short, removed, with a wrong value in the accounts, or put back from an older
//! copy while CtrlGit was closed (SETTINGS-3 of the data loss hunt): the settings read then do not
//! name a self-hosted server, and the first save, or closing CtrlGit, deleted its token from the
//! keychain. With the file back as it was, the server had no token. A token goes only when its
//! server is removed in Settings.
//!
//! The keychain of the settings is one per process: each case runs in a process of its own. It is
//! a stand-in in memory, never the system's.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::config::{
    self, AppConfig, CONFIG_DIR_ENV, fill_pending_secrets, load_config_checked,
    load_config_checked_without_waiting, save_config,
};
use ctrlgit_core::credential_cache::Keychain;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
struct InMemory(Arc<Mutex<BTreeMap<String, String>>>);

impl Keychain for InMemory {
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

const SERVER: &str = "forge:git.corp.example";
const CHILD: &str = "CTRLGIT_TEST_TOKENS_CHILD";

/// Runs `case` in a process of its own, its settings in a folder of its own.
fn alone(name: &str, case: impl FnOnce()) {
    if std::env::var_os(CHILD).is_some() {
        case();
        return;
    }
    let dir = std::env::temp_dir().join(format!("ctrlgit_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(CHILD, "1")
        .env(CONFIG_DIR_ENV, &dir)
        .output()
        .expect("run the test again");
    let _ = std::fs::remove_dir_all(&dir);
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{said}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// CtrlGit starts, as the window does, after `harm` was done to a file that names the server; `then`
/// changes the settings, which are saved. What the keychain holds, and the server's token once the
/// file is back as it was.
fn after(
    harm: impl FnOnce(&Path, &str),
    then: impl FnOnce(&mut AppConfig),
) -> (BTreeMap<String, String>, Option<String>) {
    let path = config::get_config_path();
    let keychain = InMemory::default();
    keychain.0.lock().unwrap().extend([
        (
            "settings:saved".to_string(),
            format!("{SERVER}\nforge:github.com\n"),
        ),
        ("forge:github.com".to_string(), "ghp_mine".to_string()),
        (SERVER.to_string(), "glpat_mine".to_string()),
    ]);
    let mut file: serde_json::Value =
        serde_json::from_str(&config::export_config_to_string(&AppConfig::default()).unwrap())
            .unwrap();
    file["ctrlgit.integrations"]["custom_hosts"] = serde_json::json!([{
        "enabled": true, "host": "git.corp.example", "username": "me",
        "preferred_protocol": "https", "kind": "gitlab"
    }]);
    let good = serde_json::to_string_pretty(&file).unwrap();
    std::fs::write(&path, &good).unwrap();
    harm(&path, &good);

    ctrlgit_core::secrets::use_keychain(Box::new(keychain.clone()));
    let (mut settings, _) = load_config_checked_without_waiting();
    let deadline = Instant::now() + Duration::from_secs(10);
    while ctrlgit_core::secrets::is_loading() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    fill_pending_secrets(&mut settings);
    settings.show_sidebar = !settings.show_sidebar;
    save_config(&mut settings).unwrap();
    then(&mut settings);
    save_config(&mut settings).unwrap();
    ctrlgit_core::secrets::flush(Duration::from_secs(10));
    let held = keychain.0.lock().unwrap().clone();

    std::fs::write(&path, &good).unwrap();
    let token = load_config_checked()
        .0
        .integrations
        .custom_hosts
        .first()
        .map(|server| server.token.clone());
    (held, token)
}

fn is_kept(harm: impl FnOnce(&Path, &str)) {
    let (held, token) = after(harm, |_| {});
    assert_eq!(held.get(SERVER).map(String::as_str), Some("glpat_mine"));
    assert_eq!(
        held.get("forge:github.com").map(String::as_str),
        Some("ghp_mine")
    );
    assert_eq!(token.as_deref(), Some("glpat_mine"), "with the file back");
}

#[test]
fn account_secret_storage__a_config_cut_short_keeps_the_tokens_of_its_servers() {
    alone(
        "account_secret_storage__a_config_cut_short_keeps_the_tokens_of_its_servers",
        || is_kept(|path, good| std::fs::write(path, &good[..good.len() / 2]).unwrap()),
    );
}

#[test]
fn account_secret_storage__a_config_removed_keeps_the_tokens_of_its_servers() {
    alone(
        "account_secret_storage__a_config_removed_keeps_the_tokens_of_its_servers",
        || is_kept(|path, _| std::fs::remove_file(path).unwrap()),
    );
}

#[test]
fn account_secret_storage__a_wrong_value_in_the_accounts_keeps_the_tokens() {
    alone(
        "account_secret_storage__a_wrong_value_in_the_accounts_keeps_the_tokens",
        || {
            is_kept(|path, good| {
                let mut file: serde_json::Value = serde_json::from_str(good).unwrap();
                file["ctrlgit.integrations"]["pr_sidebar_limit"] = serde_json::json!("25");
                std::fs::write(path, file.to_string()).unwrap();
            });
        },
    );
}

#[test]
fn account_secret_storage__an_older_config_keeps_the_tokens_of_the_servers_it_lacks() {
    alone(
        "account_secret_storage__an_older_config_keeps_the_tokens_of_the_servers_it_lacks",
        || {
            is_kept(|path, good| {
                let mut file: serde_json::Value = serde_json::from_str(good).unwrap();
                file["ctrlgit.integrations"]["custom_hosts"] = serde_json::json!([]);
                std::fs::write(path, file.to_string()).unwrap();
            });
        },
    );
}

/// The file put back while CtrlGit runs, and read by a thread (a list of pull requests), which finds
/// the server and its token: the window's settings, which never had them, take nothing away.
#[test]
fn account_secret_storage__another_read_of_the_settings_takes_no_token_away() {
    alone(
        "account_secret_storage__another_read_of_the_settings_takes_no_token_away",
        || {
            let (held, token) = after(
                |path, good| {
                    std::fs::write(path.with_extension("good"), good).unwrap();
                    std::fs::write(path, &good[..good.len() / 2]).unwrap();
                },
                |settings| {
                    let path = config::get_config_path();
                    let good = std::fs::read_to_string(path.with_extension("good")).unwrap();
                    std::fs::write(&path, good).unwrap();
                    let read = config::load_config();
                    assert_eq!(read.integrations.custom_hosts[0].token, "glpat_mine");
                    settings.show_sidebar = !settings.show_sidebar;
                },
            );
            assert_eq!(held.get(SERVER).map(String::as_str), Some("glpat_mine"));
            assert_eq!(token.as_deref(), Some("glpat_mine"));
        },
    );
}

/// Removed in Settings, or its token cleared: gone from the keychain, as ever.
#[test]
fn account_secret_storage__a_server_removed_in_settings_loses_its_token() {
    alone(
        "account_secret_storage__a_server_removed_in_settings_loses_its_token",
        || {
            let (held, _) = after(
                |_, _| {},
                |settings| {
                    settings.integrations.custom_hosts.clear();
                    settings.integrations.github.token.clear();
                },
            );
            assert_eq!(held.get(SERVER), None);
            assert_eq!(held.get("forge:github.com"), None);
        },
    );
}
