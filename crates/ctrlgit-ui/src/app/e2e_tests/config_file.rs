//! `config.json` as the window reads and saves it (`settings.read`, `settings.save`): the file
//! that cannot be read, left as it is until **Retry** reads it (decision Q5 of the 0.34 plan);
//! a slider of Settings written once, when it is let go; a save that fails, said.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::palette::palette_with;
use super::*;
use crate::app::config_file::SETTINGS_NOT_SAVED;
use crate::modals::PaletteCommand;

/// Keeps `path` from being read until dropped: no permission on Unix, held open without
/// sharing on Windows.
struct Unreadable {
    #[cfg(unix)]
    path: std::path::PathBuf,
    #[cfg(windows)]
    _held: fs::File,
}

impl Unreadable {
    fn new(path: &Path) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        }
        #[cfg(windows)]
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(path)
                .unwrap()
        };
        assert!(
            fs::read(path).is_err(),
            "{} is still readable",
            path.display()
        );
        Self {
            #[cfg(unix)]
            path: path.to_path_buf(),
            #[cfg(windows)]
            _held: held,
        }
    }
}

impl Drop for Unreadable {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o644));
        }
    }
}

/// M2's first exit criterion in the window: a `config.json` that cannot be read is said in the
/// banner, left as it is by every save, the one on exit too, and read by **Retry**, with what
/// was changed meanwhile laid over it.
#[test]
fn settings_read__a_file_that_cannot_be_read_is_said_kept_on_exit_and_read_by_retry() {
    run_isolated!(
        "settings_read__a_file_that_cannot_be_read_is_said_kept_on_exit_and_read_by_retry",
        |area| {
            let repo = fixture_repo(area);
            let path = ctrlgit_core::config::get_config_path();
            let saved = CtrlGitConfig {
                recent_repos: vec!["/nowhere/kept".to_string()],
                diff_style: "side-by-side".to_string(),
                ..test_config()
            };
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text = ctrlgit_core::config::export_config_to_string(&saved).unwrap();
            fs::write(&path, &text).unwrap();

            let held = Unreadable::new(&path);
            let (config, problem) = ctrlgit_core::config::load_config_checked();
            assert!(problem.expect("said").not_read.is_some());
            let mut d = Driver::open_with_config(&repo, config);
            assert!(d.has(SETTINGS_NOT_SAVED), "{:?}", d.visible_labels());
            assert!(d.has("Retry") && d.has("Show in Folder"));

            let shown = d.app.config.show_sidebar;
            d.app.execute_palette_command(PaletteCommand::ToggleSidebar);
            d.settle();
            assert_eq!(d.app.config.show_sidebar, !shown);
            assert!(
                !d.app
                    .status_message
                    .as_ref()
                    .is_some_and(|(m, _)| m.starts_with("Could not save")),
                "the banner says it, not every change"
            );
            eframe::App::on_exit(&mut d.app);
            drop(held);
            assert_eq!(fs::read_to_string(&path).unwrap(), text, "never written");
            assert!(!path.with_extension("json.tmp").exists());

            palette_with(&mut d, "retry reading");
            assert!(d.has("Preferences: Retry Reading the Settings File"));
            d.key(Key::Escape, Modifiers::NONE);
            d.click_label("Retry");
            assert!(!d.has(SETTINGS_NOT_SAVED), "read");
            assert_eq!(d.app.config.file_unread, None);
            assert!(
                d.app
                    .config
                    .recent_repos
                    .iter()
                    .any(|r| r == "/nowhere/kept")
            );
            assert_eq!(d.app.config.diff_style, "side-by-side", "the file's");
            assert_eq!(
                d.app.config.show_sidebar, !shown,
                "the change made meanwhile"
            );
            let read = ctrlgit_core::config::load_config();
            assert!(read.recent_repos.iter().any(|r| r == "/nowhere/kept"));
            assert_eq!(read.show_sidebar, !shown, "saved again");
            // Read: the palette's command says why there is nothing to do.
            assert!(
                PaletteCommand::RetryReadingSettings
                    .unavailable(&d.app.palette_context())
                    .is_some()
            );
        }
    );
}

/// A slider of Settings dragged writes `config.json` once, when it is let go, not in every
/// frame its value moves (`settings.save`, RS4).
#[test]
fn settings_save__a_slider_dragged_writes_the_file_once_when_released() {
    run_isolated!(
        "settings_save__a_slider_dragged_writes_the_file_once_when_released",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.key(Key::Comma, Modifiers::CTRL);
            // Found by the search of Settings, as a user types it.
            d.app.settings_state.search_query = "trackpad".into();
            d.settle();
            let slider = d
                .widgets
                .iter()
                .find(|w| w.label == "Scroll Speed" && w.role == Role::Slider)
                .map(|w| w.rect)
                .unwrap_or_else(|| panic!("no Scroll Speed slider: {:?}", d.visible_labels()));
            let before = d.app.config.scroll_speed;
            let saves = ctrlgit_core::config::saves_so_far();
            let from = pos2(slider.left() + slider.width() * 0.2, slider.center().y);
            d.drag(from, from + vec2(slider.width() * 0.6, 0.0));
            let after = d.app.config.scroll_speed;
            assert!(after > before + 0.5, "dragged: {before} -> {after}");
            assert_eq!(
                ctrlgit_core::config::saves_so_far() - saves,
                1,
                "written once, when released"
            );
            assert_eq!(ctrlgit_core::config::load_config().scroll_speed, after);
        }
    );
}

/// Keeps the settings from being written until dropped: the folder read-only on Unix (the
/// file cannot be created next to it), the file held open without sharing its deletion on
/// Windows (it cannot be replaced).
struct SavesFail {
    #[cfg(unix)]
    dir: std::path::PathBuf,
    #[cfg(windows)]
    _held: fs::File,
}

impl SavesFail {
    fn new(path: &Path) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir = path.parent().unwrap().to_path_buf();
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
            Self { dir }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_SHARE_READ: u32 = 1;
            const FILE_SHARE_WRITE: u32 = 2;
            let held = fs::OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .open(path)
                .unwrap();
            Self { _held: held }
        }
    }
}

impl Drop for SavesFail {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o755));
        }
    }
}

/// A change saved outside Settings that cannot be written is said in the status bar, where
/// before the error was dropped and the change was gone at the next start unannounced.
#[test]
fn settings_save__a_save_that_fails_outside_settings_is_said() {
    run_isolated!(
        "settings_save__a_save_that_fails_outside_settings_is_said",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let path = ctrlgit_core::config::get_config_path();
            d.app.save_settings();
            assert!(path.exists());
            let failing = SavesFail::new(&path);
            d.app.execute_palette_command(PaletteCommand::ToggleSidebar);
            d.settle();
            drop(failing);
            let said = d.app.status_message.as_ref().map(|(m, _)| m.clone());
            assert!(
                said.as_deref()
                    .is_some_and(|m| m.starts_with("Could not save the settings:")
                        && m.ends_with("The changes last until CtrlGit closes.")),
                "{said:?}"
            );
        }
    );
}

/// **Retry** reads the graph's columns and the sidebar's sections too: the window had taken
/// them from the defaults at its start, and the next frame wrote those over the file's (review
/// of the 0.34, minor 23).
#[test]
fn settings_read__retry_gives_back_the_columns_and_the_sections_of_the_file() {
    run_isolated!(
        "settings_read__retry_gives_back_the_columns_and_the_sections_of_the_file",
        |area| {
            let repo = fixture_repo(area);
            let path = ctrlgit_core::config::get_config_path();
            let mut saved = CtrlGitConfig {
                show_author: false,
                sha_width: 123.0,
                ..test_config()
            };
            saved
                .sidebar_open_sections
                .insert("local".to_string(), false);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text = ctrlgit_core::config::export_config_to_string(&saved).unwrap();
            fs::write(&path, &text).unwrap();

            let held = Unreadable::new(&path);
            let (config, _) = ctrlgit_core::config::load_config_checked();
            let mut d = Driver::open_with_config(&repo, config);
            assert!(d.has(SETTINGS_NOT_SAVED));
            assert!(d.app.graph_state.show_author && d.app.sidebar_state.branches_open);
            drop(held);
            d.click_label("Retry");
            // The section closes as a click closes it: once its animation ends.
            d.run_until("the file's sections", |app| {
                !app.sidebar_state.branches_open
            });
            d.settle();
            assert!(!d.has(SETTINGS_NOT_SAVED), "read");
            assert!(!d.app.graph_state.show_author, "the file's columns");
            assert!((d.app.graph_state.sha_width - 123.0).abs() < 0.5);
            let read = ctrlgit_core::config::load_config();
            assert!(!read.show_author, "not written over");
            assert!((read.sha_width - 123.0).abs() < 0.5);
            assert_eq!(read.sidebar_open_sections.get("local"), Some(&false));
        }
    );
}
