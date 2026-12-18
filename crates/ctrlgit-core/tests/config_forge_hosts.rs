//! The servers of the accounts of Settings, which decide the service of a company's remotes, are
//! kept in memory: a settings file that can't be read for a moment (on Windows, read while a save
//! renames it into place) must not make them forgotten.
//!
//! The test runs in a child process with a settings folder of its own (`CTRLGIT_CONFIG_DIR`), so
//! it never reads or writes the developer's settings.

mod common;

use ctrlgit_core::config::{
    AppConfig, CONFIG_DIR_ENV, ForgeAccountConfig, load_config, save_config,
};
use ctrlgit_core::forge::{ForgeProvider, parse_forge_url};
use ctrlgit_core::hosting::HostingKind;
use std::fs;
use std::process::Command;

const CHILD: &str = "CTRLGIT_FORGE_HOSTS_CHILD";

#[test]
fn a_settings_file_that_cannot_be_read_keeps_the_servers_of_the_accounts() {
    if std::env::var_os(CHILD).is_none() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_forge_hosts_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "a_settings_file_that_cannot_be_read_keeps_the_servers_of_the_accounts",
                "--exact",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env(CONFIG_DIR_ENV, &dir)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let _ = fs::remove_dir_all(&dir);
        assert!(
            output.status.success(),
            "child failed:\n{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            stdout.contains("1 passed"),
            "the child ran no test:\n{stdout}"
        );
        return;
    }

    let remote = "https://git.corp.invalid/group/project.git";
    let service = || parse_forge_url(remote).map(|(provider, _, _)| provider);
    assert_eq!(service(), None, "a name that says nothing");
    let mut config = AppConfig::default();
    config.integrations.custom_hosts.push(ForgeAccountConfig {
        host: "https://git.corp.invalid".to_string(),
        kind: Some(HostingKind::GitLabSelfManaged),
        ..Default::default()
    });
    save_config(&mut config).expect("save the settings");
    assert_eq!(
        service(),
        Some(ForgeProvider::GitLab),
        "the account's server"
    );

    // An Azure DevOps Server on http, at a port of its own: asked there, on http, also from an
    // SSH remote (review 2026-11-16, M26).
    config.integrations.custom_hosts.push(ForgeAccountConfig {
        host: "http://tfs.corp.invalid:8081/tfs".to_string(),
        kind: Some(HostingKind::AzureDevOpsServer),
        ..Default::default()
    });
    save_config(&mut config).expect("save the settings");
    for remote in [
        "http://tfs.corp.invalid:8081/tfs/Coll/Proj/_git/Repo",
        "ssh://tfs.corp.invalid:22/tfs/Coll/Proj/_git/Repo",
    ] {
        let (provider, host, path) = parse_forge_url(remote).expect("on the server");
        assert_eq!(provider, ForgeProvider::AzureDevOps, "{remote}");
        assert_eq!(host, "http://tfs.corp.invalid:8081", "{remote}");
        assert!(path.ends_with("Coll/Proj/_git/Repo"), "{remote}: {path}");
    }
    config.integrations.custom_hosts.pop();
    save_config(&mut config).expect("save the settings");

    // The file can't be read: the defaults come back, the servers known stay.
    let path = ctrlgit_core::config::get_config_path();
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let loaded = load_config();
    assert!(loaded.integrations.custom_hosts.is_empty());
    assert_eq!(service(), Some(ForgeProvider::GitLab));

    // A file read is what is known.
    fs::remove_dir(&path).unwrap();
    save_config(&mut AppConfig::default()).unwrap();
    load_config();
    assert_eq!(service(), None, "the account was removed");
}
