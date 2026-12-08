//! The notice of a new version: when CtrlGit looks, what the status bar says, the setting and
//! the palette. GitHub is never reached: the read is a stand-in.

use super::*;
use ctrlgit_core::config::APP_VERSION;
use ctrlgit_core::update_check::Release;
use std::sync::atomic::{AtomicUsize, Ordering};

static READS: AtomicUsize = AtomicUsize::new(0);

const PAGE: &str = "https://github.com/MatteoDM/ctrlgit/releases/tag/v99.0.0";

fn newer() -> Result<Release, String> {
    READS.fetch_add(1, Ordering::SeqCst);
    Ok(Release {
        version: "99.0.0".into(),
        url: PAGE.into(),
    })
}

fn same() -> Result<Release, String> {
    READS.fetch_add(1, Ordering::SeqCst);
    Ok(Release {
        version: APP_VERSION.into(),
        url: PAGE.into(),
    })
}

fn offline() -> Result<Release, String> {
    READS.fetch_add(1, Ordering::SeqCst);
    Err("Could not resolve host: api.github.com".into())
}

/// The window looks once, says the newer version in the status bar with its page, and does
/// not look again within a day, after a restart too.
#[test]
fn e2e_a_newer_version_is_said_in_the_status_bar_once_a_day() {
    run_isolated!(
        "e2e_a_newer_version_is_said_in_the_status_bar_once_a_day",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            assert_eq!(
                READS.load(Ordering::SeqCst),
                0,
                "a test never looks by itself"
            );

            d.app.update_check.fetch = newer;
            d.app.update_check.automatic = true;
            d.run_until("the newer version to be known", |app| {
                app.update_check.available.is_some()
            });
            d.settle();
            assert_eq!(READS.load(Ordering::SeqCst), 1);
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(
                saved.update_latest.as_ref().map(|r| r.version.as_str()),
                Some("99.0.0")
            );
            assert!(saved.update_last_check > 0);

            crate::external::take_opened();
            d.click_label("CtrlGit 99.0.0");
            assert_eq!(crate::external::take_opened(), vec![PAGE.to_string()]);
            assert_eq!(d.layout_problems(), Vec::<String>::new());

            // Restarted the same day: the version is known, GitHub is not asked again.
            let mut restarted = Driver::open_with_config(&repo, saved.clone());
            restarted.app.update_check.fetch = newer;
            restarted.app.update_check.automatic = true;
            restarted.settle();
            assert_eq!(READS.load(Ordering::SeqCst), 1, "at most once a day");
            assert!(
                restarted.has("CtrlGit 99.0.0"),
                "{:?}",
                restarted.visible_labels()
            );

            // Turned off, nothing is said and nothing is asked.
            restarted.key(Key::Comma, Modifiers::CTRL);
            restarted.click_label("\u{E30C} Filter settings...");
            restarted.type_text("new versions");
            restarted.click_label("Check for new versions");
            assert!(!restarted.app.config.update_check);
            restarted.key(Key::Escape, Modifiers::NONE);
            restarted.settle();
            assert!(!restarted.has("CtrlGit 99.0.0"));
            let mut off = Driver::open_with_config(&repo, ctrlgit_core::config::load_config());
            off.app.update_check.fetch = newer;
            off.app.update_check.automatic = true;
            off.app.config.update_last_check = 0;
            off.settle();
            assert_eq!(READS.load(Ordering::SeqCst), 1, "off, never asked");
        }
    );
}

/// *Help: Check for Updates* looks now, whatever the setting, and says what it found.
#[test]
fn e2e_check_for_updates_says_what_it_found() {
    run_isolated!("e2e_check_for_updates_says_what_it_found", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.app.config.update_check = false;
        d.app.update_check.fetch = same;
        d.app
            .execute_palette_command(PaletteCommand::CheckForUpdates);
        d.run_until("the answer", |app| {
            app.status_message
                .as_ref()
                .is_some_and(|(m, _)| m.contains("is the latest version"))
        });

        d.app.update_check.fetch = offline;
        d.app
            .execute_palette_command(PaletteCommand::CheckForUpdates);
        d.run_until("the failure", |app| {
            app.status_message
                .as_ref()
                .is_some_and(|(m, _)| m.starts_with("Could not check for a new version"))
        });
        assert!(d.app.update_check.available.is_none());
    });
}
