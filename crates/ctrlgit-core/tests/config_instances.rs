//! `settings.save` with several CtrlGit instances (decision Q4 of the 0.34 plan): processes that
//! save `config.json` at the same moment keep every change of each other. Each save rereads the
//! file and merges with it under the lock of `config.json.lock`; without that lock, two saves
//! read the same file and the second writes over the first's change.
//!
//! The instances are this test's binary run again as two child processes, with a settings
//! folder of their own (`CTRLGIT_CONFIG_DIR`): the developer's settings are never read.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::config::{CONFIG_DIR_ENV, load_config_checked, save_config};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const INSTANCE: &str = "CTRLGIT_TEST_CONFIG_INSTANCE";
const SAVES: usize = 15;
const NAME: &str = "settings_save__instances_saving_at_once_keep_every_change";

#[test]
fn settings_save__instances_saving_at_once_keep_every_change() {
    if let Ok(instance) = std::env::var(INSTANCE) {
        return instance_saving(&instance);
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_config_instances_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("config.json"), "{}").unwrap();
    // Both started before either is waited for.
    let children: Vec<_> = ["a", "b"]
        .into_iter()
        .map(|instance| {
            Command::new(std::env::current_exe().unwrap())
                .args([NAME, "--exact", "--nocapture"])
                .env(INSTANCE, instance)
                .env(CONFIG_DIR_ENV, &dir)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in children {
        let output = child.wait_with_output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "an instance failed:\n{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("config.json")).unwrap()).unwrap();
    let trusted = saved["ctrlgit.security.trustedRepositories"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let _ = fs::remove_dir_all(&dir);
    for instance in ["a", "b"] {
        for i in 0..SAVES {
            let repo = format!("/{instance}/{i}");
            assert!(
                trusted.iter().any(|t| t == repo.as_str()),
                "{repo} lost: {trusted:?}"
            );
        }
    }
    assert_eq!(trusted.len(), 2 * SAVES, "{trusted:?}");
}

/// One instance: says it is ready, waits for the other, then trusts a repository and saves,
/// [`SAVES`] times.
fn instance_saving(instance: &str) {
    let (mut config, problem) = load_config_checked();
    assert_eq!(problem, None);
    let dir = std::env::var_os(CONFIG_DIR_ENV).expect("a folder of its own");
    let dir = Path::new(&dir);
    fs::write(dir.join(format!("ready-{instance}")), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !(dir.join("ready-a").exists() && dir.join("ready-b").exists()) {
        assert!(
            Instant::now() < deadline,
            "the other instance never started"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    for i in 0..SAVES {
        config.trusted_repositories.push(format!("/{instance}/{i}"));
        save_config(&mut config).expect("saved");
    }
}

/// What a save costs on the window's thread with a large `config.json`: 500 recent and 500
/// trusted repositories, 20 groups of 25, 200 repositories hiding 5 branches each. Each save
/// changes one setting, as a click does. Run with
/// `cargo test --release -p ctrlgit-core --test config_instances bench_settings_save -- --ignored --nocapture`.
#[test]
#[ignore = "benchmark"]
fn bench_settings_save_large_config() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("ctrlgit_bench_save_{}_{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    // SAFETY: the benchmark runs alone (`--ignored`, one test), before any thread reads it.
    unsafe { std::env::set_var(CONFIG_DIR_ENV, &dir) };
    let repo = |i: usize| format!("/home/u/src/a-fairly-long-folder-name/repository-{i:04}");
    let mut config = ctrlgit_core::config::AppConfig {
        recent_repos: (0..500).map(repo).collect(),
        trusted_repositories: (0..500).map(repo).collect(),
        repo_groups: (0..20)
            .map(|g| ctrlgit_core::config::RepoGroup {
                name: format!("Group {g}"),
                repos: (g * 25..g * 25 + 25).map(repo).collect(),
            })
            .collect(),
        ..Default::default()
    };
    for i in 0..200 {
        let hidden = ctrlgit_core::config::HiddenRefs {
            branches: (0..5).map(|b| format!("feature/branch-{b}")).collect(),
            ..Default::default()
        };
        config.graph_hidden_refs.insert(repo(i), hidden);
    }
    save_config(&mut config).unwrap();
    let (mut config, _) = load_config_checked();
    let mut times = Vec::new();
    for i in 0..50 {
        config.show_sidebar = i % 2 == 0;
        let started = Instant::now();
        save_config(&mut config).unwrap();
        times.push(started.elapsed());
    }
    times.sort();
    let size = fs::metadata(dir.join("config.json")).unwrap().len();
    println!(
        "save of a {} KB config.json: median {:.2} ms, max {:.2} ms over {} saves",
        size / 1024,
        times[times.len() / 2].as_secs_f64() * 1000.0,
        times[times.len() - 1].as_secs_f64() * 1000.0,
        times.len()
    );
    let _ = fs::remove_dir_all(&dir);
}
