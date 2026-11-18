//! Review 2026-11-18, user flows (flowb): exploratory tests, moved by the main session after the
//! review. The Repositories view, the single-repository sidebar, the Create Pull Request window,
//! the branch menus, used as a user would.

use super::*;
use crate::modals::create_pull_request::CreatePrPhase;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------------------------

fn sidebar_right(d: &Driver) -> f32 {
    d.app.config.sidebar_width.clamp(140.0, 600.0)
}

/// The groups as the app holds them and as the config file on disk has them.
fn groups_of(config: &CtrlGitConfig) -> Vec<(String, Vec<String>)> {
    config
        .repo_groups
        .iter()
        .map(|g| (g.name.clone(), g.repos.clone()))
        .collect()
}

/// What the app shows and what is on disk are the same categories.
fn assert_disk_matches(d: &Driver, step: &str) {
    let disk = ctrlgit_core::config::load_config();
    assert_eq!(
        groups_of(&d.app.config),
        groups_of(&disk),
        "{step}: the categories on disk differ from the ones shown"
    );
}

/// The sidebar's texts drawn whole, apart and inside the sidebar; the view's header and filter
/// still there.
fn assert_repositories_view_whole(d: &Driver, step: &str) {
    assert!(
        d.app.sidebar_state.show_repo_manager,
        "{step}: the Repositories view closed"
    );
    let right = sidebar_right(d);
    let in_sidebar = |t: &&TextHit| t.rect.left() < right - 1.0 && t.center.y > TOOLBAR_HEIGHT;
    let problems = text_problems(d.texts.iter().filter(in_sidebar), &d.inputs);
    assert!(problems.is_empty(), "{step}: {problems:#?}");
    assert!(
        d.has("Back to repository"),
        "{step}: no back arrow: {:?}",
        d.visible_labels()
    );
    assert!(
        d.texts.iter().any(|t| t.text == "Filter repos...") || d.has("Clear filter"),
        "{step}: no filter: {:?}",
        d.visible_labels()
    );
    // Nothing drawn past the sidebar's right edge, from the view's own rows.
    for t in d.texts.iter().filter(|t| {
        t.center.y > TOOLBAR_HEIGHT + 30.0
            && t.rect.left() < right - 1.0
            && t.clip.right() <= right + 1.0
    }) {
        assert!(
            t.rect.intersect(t.clip).right() <= right + 1.0,
            "{step}: `{}` runs past the sidebar ({:?}, sidebar {right})",
            t.text,
            t.rect
        );
    }
}

fn status_of(d: &Driver) -> String {
    d.app
        .status_message
        .as_ref()
        .map(|(m, _)| m.clone())
        .unwrap_or_default()
}

/// The row of `name` in the Repositories view.
fn row_of(d: &Driver, name: &str) -> Option<Pos2> {
    let right = sidebar_right(d);
    d.texts
        .iter()
        .filter(|hit| {
            hit.text == name
                && hit.center.x < right
                && hit.center.y > TOOLBAR_HEIGHT + 60.0
                && hit.clip.contains(hit.center)
        })
        .map(|hit| hit.center)
        .next_back()
}

/// The header of the category `name` (its name drawn in the list, below the filter).
fn category_header(d: &Driver, name: &str) -> Option<Pos2> {
    row_of(d, name)
}

fn click_new_category(d: &mut Driver) {
    let label = if d.has("Create category") {
        "Create category"
    } else {
        "\u{E3D4} New Category"
    };
    d.click_label(label);
    d.settle();
}

fn open_category_menu(d: &mut Driver, name: &str) {
    let label = format!("Category Options: {name}");
    let pos = d.target(&label).unwrap_or_else(|| {
        let y = category_header(d, name).expect("the category's header").y;
        pos2(sidebar_right(d) - 16.0, y)
    });
    d.click(pos);
    d.settle();
}

/// Closes the app as the window does and starts it again on the same config folder.
fn restart(d: Driver) -> Driver {
    let mut old = d;
    eframe::App::on_exit(&mut old.app);
    let viewport = old.viewport;
    drop(old);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let app = CtrlGitApp::started(&ctx, None, ctrlgit_core::config::load_config());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        icons: Vec::new(),
        inputs: Vec::new(),
        viewport,
        tessellate: false,
        clock: 0.0,
        copied: None,
    };
    d.run_until("the app to start again", |app| {
        app.repo_state.is_some() && !app.is_refreshing
    });
    d.settle_until_still();
    d
}

fn new_repo(area: &Path, name: &str) -> String {
    let path = area.join(name);
    fs::create_dir_all(&path).expect("repository folder");
    git(&path, &["init", "-q", "-b", "main"]);
    git(&path, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&path, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&path, &["commit", "-q", "--allow-empty", "-m", "first"]);
    canonical_path(&path)
        .expect("canonical")
        .to_string_lossy()
        .into_owned()
}

/// `repo` (the fixture, open), `other` and `third` in `Repositories`, `empty` category `Work`;
/// saved to disk as the app would have; the Repositories view open.
fn categories(area: &Path) -> (Driver, String, String, String) {
    let repo = fixture_repo(area);
    let other = new_repo(area, "other");
    let third = new_repo(area, "third");
    let mut d = Driver::open(&repo);
    let root = d.app.repo_root.clone();
    d.app.config.repo_groups = vec![
        ctrlgit_core::config::RepoGroup {
            name: "Repositories".into(),
            repos: vec![root.clone(), other.clone(), third.clone()],
        },
        ctrlgit_core::config::RepoGroup {
            name: "Work".into(),
            repos: Vec::new(),
        },
    ];
    ctrlgit_core::config::save_config(&d.app.config).expect("save");
    d.app.sidebar_state.show_repo_manager = true;
    d.settle_until_still();
    (d, root, other, third)
}

fn narrow_sidebar(d: &mut Driver, width: f32) {
    let right = sidebar_right(d);
    let y = d.viewport.y * 0.6;
    d.drag(pos2(right, y), pos2(width, y));
    d.settle();
}

// ---------------------------------------------------------------------------------------------
// 1. The Repositories view
// ---------------------------------------------------------------------------------------------

/// A new category: Enter on an empty name does nothing, a name creates it, the same name again
/// does not make a second one, a long name stays inside the sidebar, Escape cancels; the file
/// on disk follows each step, at three window sizes and a narrow sidebar.
#[test]
fn flowb_new_category_names_and_keys() {
    run_isolated!("flowb_new_category_names_and_keys", |area| {
        let (mut d, ..) = categories(area);
        assert_repositories_view_whole(&d, "opened");

        // Empty name and Enter.
        click_new_category(&mut d);
        assert!(d.app.sidebar_state.show_new_group_row);
        d.key(Key::Enter, Modifiers::NONE);
        assert_eq!(d.app.config.repo_groups.len(), 2, "nothing created");
        assert_repositories_view_whole(&d, "empty name and Enter");
        // Spaces only.
        d.app.sidebar_state.show_new_group_row = false;
        d.settle();
        click_new_category(&mut d);
        d.type_text("   ");
        d.key(Key::Enter, Modifiers::NONE);
        assert_eq!(d.app.config.repo_groups.len(), 2, "nothing created");

        // A name and Enter.
        d.app.sidebar_state.show_new_group_row = false;
        d.settle();
        click_new_category(&mut d);
        d.type_text("Clients");
        d.key(Key::Enter, Modifiers::NONE);
        assert!(!d.app.sidebar_state.show_new_group_row);
        assert!(d.app.config.repo_groups.iter().any(|g| g.name == "Clients"));
        assert_disk_matches(&d, "created");
        assert_repositories_view_whole(&d, "created");

        // The same name again.
        click_new_category(&mut d);
        d.type_text("Clients");
        d.key(Key::Enter, Modifiers::NONE);
        assert_eq!(
            d.app
                .config
                .repo_groups
                .iter()
                .filter(|g| g.name == "Clients")
                .count(),
            1
        );
        eprintln!(
            "duplicate new category: row open {}, status {:?}",
            d.app.sidebar_state.show_new_group_row,
            status_of(&d)
        );
        assert_disk_matches(&d, "duplicate");

        // Escape cancels, and only the field: the view stays.
        d.app.sidebar_state.show_new_group_row = false;
        d.settle();
        click_new_category(&mut d);
        d.type_text("Temporary");
        d.key(Key::Escape, Modifiers::NONE);
        assert!(
            !d.app.sidebar_state.show_new_group_row,
            "Escape closes the row"
        );
        assert!(
            !d.app
                .config
                .repo_groups
                .iter()
                .any(|g| g.name == "Temporary")
        );
        assert_repositories_view_whole(&d, "Escape");

        // A very long name, at three sizes and a narrow sidebar.
        let long = "Customer projects of the automotive division for the quarterly integration with a very long name";
        click_new_category(&mut d);
        d.type_text(long);
        assert_repositories_view_whole(&d, "long name typed");
        d.click_label("Create Category");
        assert!(d.app.config.repo_groups.iter().any(|g| g.name == long));
        assert_disk_matches(&d, "long created");
        for viewport in [vec2(1280.0, 820.0), vec2(800.0, 500.0), vec2(640.0, 420.0)] {
            d.viewport = viewport;
            d.settle_until_still();
            assert_repositories_view_whole(&d, &format!("long name at {viewport:?}"));
        }
        d.viewport = vec2(1280.0, 820.0);
        d.settle();
        narrow_sidebar(&mut d, 150.0);
        assert!(
            sidebar_right(&d) < 200.0,
            "the sidebar narrowed: {}",
            sidebar_right(&d)
        );
        assert_repositories_view_whole(&d, "narrow sidebar");
        click_new_category(&mut d);
        assert_repositories_view_whole(&d, "narrow sidebar, new category row");
        for (button, icon) in [("Create Category", "\u{E182}"), ("Cancel", "\u{E4F6}")] {
            let rect = d
                .widget_matches(button)
                .first()
                .map(|w| w.rect)
                .or_else(|| d.widget_matches(icon).first().map(|w| w.rect))
                .unwrap_or_else(|| panic!("no {button}: {:?}", d.visible_labels()));
            assert!(
                rect.right() <= sidebar_right(&d),
                "{button} {rect:?} past the narrow sidebar {}",
                sidebar_right(&d)
            );
        }
        d.click_label("Cancel");
        assert!(!d.app.sidebar_state.show_new_group_row);
    });
}

/// Renaming a category to the name another one has leaves two categories of one name: every
/// action by name (rename, delete, move, collapse) then reaches the first of them only.
#[test]
fn flowb_renaming_a_category_to_a_name_in_use_does_not_make_two() {
    run_isolated!(
        "flowb_renaming_a_category_to_a_name_in_use_does_not_make_two",
        |area| {
            let (mut d, ..) = categories(area);
            open_category_menu(&mut d, "Work");
            d.click_label("\u{E3B4} Rename Category");
            assert_eq!(d.app.sidebar_state.editing_group.as_deref(), Some("Work"));
            assert_repositories_view_whole(&d, "rename field");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("Repositories");
            d.key(Key::Enter, Modifiers::NONE);
            assert_disk_matches(&d, "renamed");
            let names: Vec<String> = d
                .app
                .config
                .repo_groups
                .iter()
                .map(|g| g.name.clone())
                .collect();
            eprintln!("after the rename: {names:?}, status {:?}", status_of(&d));
            let mut unique = names.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(
                unique.len(),
                names.len(),
                "two categories share a name after a rename: {names:?}"
            );
        }
    );
}

/// Rename (Enter and Escape) and delete from the `…` and from a right click; a deleted
/// category's repositories go to another; the disk follows; a restart shows the same.
#[test]
fn flowb_category_rename_delete_and_restart() {
    run_isolated!("flowb_category_rename_delete_and_restart", |area| {
        let (mut d, root, other, third) = categories(area);

        // Rename from the right click, Escape: nothing changes.
        let header = category_header(&d, "Work").expect("Work");
        d.click_with(header, PointerButton::Secondary);
        d.click_label("\u{E3B4} Rename Category");
        d.type_text(" more");
        d.key(Key::Escape, Modifiers::NONE);
        assert_eq!(d.app.sidebar_state.editing_group, None);
        assert!(d.app.config.repo_groups.iter().any(|g| g.name == "Work"));
        assert_repositories_view_whole(&d, "rename cancelled");

        // Rename from the `…`, the check button.
        open_category_menu(&mut d, "Work");
        d.click_label("\u{E3B4} Rename Category");
        d.key(Key::A, Modifiers::COMMAND);
        d.type_text("Office");
        d.click_label("Rename Category");
        assert!(d.app.config.repo_groups.iter().any(|g| g.name == "Office"));
        assert_disk_matches(&d, "renamed");
        assert_repositories_view_whole(&d, "renamed");

        // Move `other` into it from the menu.
        d.click_with(
            row_of(&d, "other").expect("other"),
            PointerButton::Secondary,
        );
        d.click_label("\u{E25A} Move to Category");
        d.click_label("Office");
        assert_disk_matches(&d, "moved");
        assert_eq!(
            groups_of(&d.app.config),
            [
                (
                    "Repositories".to_string(),
                    vec![root.clone(), third.clone()]
                ),
                ("Office".to_string(), vec![other.clone()]),
            ]
        );

        // Delete the first category from its `…`: its repositories go to the one left.
        open_category_menu(&mut d, "Repositories");
        d.click_label("\u{E4A6} Delete Category");
        assert_disk_matches(&d, "deleted");
        assert_eq!(
            groups_of(&d.app.config),
            [(
                "Office".to_string(),
                vec![other.clone(), root.clone(), third.clone()]
            )]
        );
        assert_repositories_view_whole(&d, "deleted");

        // Restart: the same categories.
        let before = groups_of(&d.app.config);
        let tabs = d.app.open_repo_tabs.clone();
        let mut d = restart(d);
        assert_eq!(groups_of(&d.app.config), before, "after a restart");
        assert_eq!(d.app.open_repo_tabs, tabs, "tabs after a restart");
        d.app.sidebar_state.show_repo_manager = true;
        d.settle_until_still();
        for name in ["other", "repo", "third", "Office"] {
            assert!(
                row_of(&d, name).is_some(),
                "{name} after a restart: {:?}",
                d.visible_labels()
            );
        }
    });
}

/// Dragging a repository: onto its own category, onto nothing, onto an empty category, with a
/// filter typed; the disk follows each one.
#[test]
fn flowb_drag_a_repository_everywhere() {
    run_isolated!("flowb_drag_a_repository_everywhere", |area| {
        let (mut d, root, other, third) = categories(area);
        let before = groups_of(&d.app.config);

        // Onto its own category's header.
        d.drag(
            row_of(&d, "other").unwrap(),
            category_header(&d, "Repositories").unwrap(),
        );
        assert_eq!(groups_of(&d.app.config), before, "own header: no move");
        assert_eq!(d.app.repo_root, root, "a drag opens nothing");
        assert_repositories_view_whole(&d, "dragged onto its own header");

        // Onto a row of its own category.
        d.drag(row_of(&d, "other").unwrap(), row_of(&d, "third").unwrap());
        assert_eq!(groups_of(&d.app.config), before, "own row: no move");

        // Onto nothing, below the list.
        let empty = pos2(sidebar_right(&d) / 2.0, d.viewport.y - 80.0);
        d.drag(row_of(&d, "other").unwrap(), empty);
        assert_eq!(groups_of(&d.app.config), before, "nowhere: no move");
        assert_eq!(d.app.repo_root, root);
        assert_repositories_view_whole(&d, "dropped on nothing");

        // Onto the empty category.
        d.drag(
            row_of(&d, "other").unwrap(),
            category_header(&d, "Work").unwrap(),
        );
        assert_eq!(
            groups_of(&d.app.config),
            [
                (
                    "Repositories".to_string(),
                    vec![root.clone(), third.clone()]
                ),
                ("Work".to_string(), vec![other.clone()]),
            ]
        );
        assert_disk_matches(&d, "onto the empty category");

        // With a filter typed: only `third` shows; dragged onto Work.
        d.click_label("Filter repos...");
        d.type_text("thi");
        assert!(row_of(&d, "other").is_none(), "{:?}", d.visible_labels());
        assert_repositories_view_whole(&d, "filtered");
        d.drag(
            row_of(&d, "third").unwrap(),
            category_header(&d, "Work").unwrap(),
        );
        assert_eq!(
            groups_of(&d.app.config),
            [
                ("Repositories".to_string(), vec![root.clone()]),
                ("Work".to_string(), vec![other.clone(), third.clone()]),
            ]
        );
        assert_disk_matches(&d, "filtered drag");
        assert_eq!(d.app.repo_root, root);
    });
}

/// A repository whose folder is gone, opened by a click, a middle click and a double click:
/// it leaves the list (and the file), the open one stays, the user is told.
#[test]
fn flowb_open_a_repository_whose_folder_is_gone() {
    run_isolated!("flowb_open_a_repository_whose_folder_is_gone", |area| {
        let (mut d, root, other, third) = categories(area);
        fs::remove_dir_all(&other).unwrap();
        fs::remove_dir_all(&third).unwrap();

        d.click(row_of(&d, "other").unwrap());
        for _ in 0..40 {
            d.step(Vec::new());
        }
        d.settle();
        assert_eq!(d.app.repo_root, root, "the open repository stays");
        assert!(
            !d.app
                .config
                .repo_groups
                .iter()
                .any(|g| g.repos.contains(&other)),
            "the missing one left the list"
        );
        assert!(status_of(&d).contains("no longer"), "{}", status_of(&d));
        assert_disk_matches(&d, "click on a gone repository");

        d.app.sidebar_state.show_repo_manager = true;
        d.settle();
        d.click_with(row_of(&d, "third").unwrap(), PointerButton::Middle);
        assert_eq!(d.app.repo_root, root);
        assert_eq!(d.app.open_repo_tabs, std::slice::from_ref(&root));
        assert!(
            !d.app
                .config
                .repo_groups
                .iter()
                .any(|g| g.repos.contains(&third)),
            "the missing one left the list"
        );
        assert_disk_matches(&d, "middle click on a gone repository");
        assert!(
            d.app.sidebar_state.show_repo_manager,
            "a middle click stays in the view"
        );
    });
}

/// The ✕ on the open repository's row: it leaves the list; once the app is restarted it does
/// not come back by itself, and the open tabs on disk agree with what is shown.
#[test]
fn flowb_remove_the_open_repository_with_its_x() {
    run_isolated!("flowb_remove_the_open_repository_with_its_x", |area| {
        let (mut d, root, other, third) = categories(area);
        d.click_with(row_of(&d, "other").unwrap(), PointerButton::Middle);
        assert_eq!(d.app.open_repo_tabs, [root.clone(), other.clone()]);

        let row = row_of(&d, "repo").unwrap();
        hover(&mut d, row);
        d.click_label("Remove repo from CtrlGit");
        let listed = |config: &CtrlGitConfig, path: &str| {
            config
                .repo_groups
                .iter()
                .any(|g| g.repos.iter().any(|p| p == path))
        };
        assert!(!listed(&d.app.config, &root), "removed from the list");
        assert_disk_matches(&d, "removed the open one");
        let disk = ctrlgit_core::config::load_config();
        eprintln!(
            "after ✕ on the open one: repo_root {}, app tabs {:?}, disk tabs {:?}, disk last {:?}",
            d.app.repo_root, d.app.open_repo_tabs, disk.open_repo_tabs, disk.last_opened_repo
        );
        assert_repositories_view_whole(&d, "removed the open one");
        // The app goes on: a few seconds of frames (a refresh), then a tab switch.
        for _ in 0..30 {
            d.step(Vec::new());
        }
        d.settle_until_still();
        assert!(
            !listed(&d.app.config, &root),
            "came back into the list by itself: {:?}",
            groups_of(&d.app.config)
        );
        let tabs_shown = d.app.open_repo_tabs.clone();
        let disk = ctrlgit_core::config::load_config();
        eprintln!(
            "before restart: shown tabs {tabs_shown:?}, disk tabs {:?}",
            disk.open_repo_tabs
        );
        let d = restart(d);
        eprintln!(
            "after restart: repo_root {}, tabs {:?}, groups {:?}",
            d.app.repo_root,
            d.app.open_repo_tabs,
            groups_of(&d.app.config)
        );
        assert_eq!(d.app.open_repo_tabs, tabs_shown, "tabs after restart");
        assert!(
            !listed(&d.app.config, &root),
            "the removed repository is listed again after a restart"
        );
        let _ = third;
    });
}

/// 300 repositories in 30 categories: the list scrolls with the wheel and every row comes into
/// view once; with the console at its tallest nothing overlaps the header.
#[test]
fn flowb_three_hundred_repositories_scroll_and_each_is_reachable() {
    run_isolated!(
        "flowb_three_hundred_repositories_scroll_and_each_is_reachable",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let mut groups = Vec::new();
            let mut names = Vec::new();
            for c in 0..30 {
                let mut repos = Vec::new();
                for r in 0..10 {
                    let name = format!("proj-{c:02}-{r}");
                    let path = area.join("many").join(&name);
                    fs::create_dir_all(&path).unwrap();
                    repos.push(path.to_string_lossy().into_owned());
                    names.push(name);
                }
                groups.push(ctrlgit_core::config::RepoGroup {
                    name: format!("Category {c:02}"),
                    repos,
                });
            }
            groups[0].repos.insert(0, d.app.repo_root.clone());
            d.app.config.repo_groups = groups;
            ctrlgit_core::config::save_config(&d.app.config).unwrap();
            d.app.sidebar_state.show_repo_manager = true;
            for viewport in [vec2(1280.0, 820.0), vec2(640.0, 420.0)] {
                d.viewport = viewport;
                d.settle_until_still();
                let mut seen = std::collections::HashSet::new();
                let at = pos2(sidebar_right(&d) / 2.0, viewport.y * 0.6);
                d.step(vec![Event::PointerMoved(at)]);
                // To the top first.
                for _ in 0..40 {
                    d.step(vec![Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, 2000.0),
                        phase: egui::TouchPhase::Move,
                        modifiers: Modifiers::NONE,
                        source: egui::MouseWheelSource::Wheel,
                    }]);
                }
                d.settle_until_still();
                for _ in 0..400 {
                    for t in &d.texts {
                        if t.text.starts_with("proj-") && t.clip.contains(t.center) {
                            seen.insert(t.text.clone());
                        }
                    }
                    if seen.len() == names.len() {
                        break;
                    }
                    d.step(vec![Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, -60.0),
                        phase: egui::TouchPhase::Move,
                        modifiers: Modifiers::NONE,
                        source: egui::MouseWheelSource::Wheel,
                    }]);
                    d.step(Vec::new());
                    d.step(Vec::new());
                }
                let missing: Vec<&String> = names.iter().filter(|n| !seen.contains(*n)).collect();
                assert!(
                    missing.is_empty(),
                    "{viewport:?}: {} rows never came into view, first {:?}",
                    missing.len(),
                    missing.first()
                );
                // The last row can be opened from the menu.
                let last = row_of(&d, "proj-29-9").expect("the last row in view");
                d.click_with(last, PointerButton::Secondary);
                assert!(d.has("\u{E256} Open"), "{:?}", d.visible_labels());
                d.key(Key::Escape, Modifiers::NONE);
            }
            // The console at its tallest.
            d.app.console_state.is_open = true;
            d.app.console_state.height = 2000.0;
            for viewport in [vec2(1280.0, 820.0), vec2(800.0, 500.0), vec2(640.0, 420.0)] {
                d.viewport = viewport;
                d.settle_until_still();
                assert_repositories_view_whole(&d, &format!("tall console at {viewport:?}"));
            }
        }
    );
}

// ---------------------------------------------------------------------------------------------
// Stub forge (copied from pull_request_window.rs, private there)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct Asked {
    line: String,
    authorization: String,
    body: String,
}

struct FakeForge {
    base: String,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl FakeForge {
    fn start(answer: impl Fn(&str, &str) -> (u16, String, u64) + Send + Sync + 'static) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let answer = Arc::new(answer);
        let record = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let (record, answer) = (record.clone(), answer.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().expect("stream"));
                    let mut first = String::new();
                    let _ = reader.read_line(&mut first);
                    let (mut length, mut authorization) = (0usize, String::new());
                    let mut line = String::new();
                    while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                        let lower = line.to_ascii_lowercase();
                        if let Some(value) = lower.strip_prefix("content-length:") {
                            length = value.trim().parse().unwrap_or(0);
                        }
                        if lower.starts_with("authorization:") {
                            authorization = line["authorization:".len()..].trim().to_string();
                        }
                        line.clear();
                    }
                    let mut body = vec![0; length];
                    let _ = reader.read_exact(&mut body);
                    let body = String::from_utf8_lossy(&body).into_owned();
                    let first = first.trim().to_string();
                    let (status, json, delay) = if first.contains(".git/") {
                        (404, "{}".to_string(), 0)
                    } else {
                        answer(&first, &body)
                    };
                    record.lock().unwrap().push(Asked {
                        line: first,
                        authorization,
                        body,
                    });
                    std::thread::sleep(Duration::from_millis(delay));
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
                        json.len()
                    );
                });
            }
        });
        Self { base, asked }
    }

    fn asked(&self, start: &str) -> Vec<Asked> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.line.starts_with(start))
            .cloned()
            .collect()
    }
}

fn repo_on_service(
    area: &Path,
    server: &str,
    project: &str,
    kind: ctrlgit_core::hosting::HostingKind,
    token: &str,
) -> (PathBuf, PathBuf, Driver) {
    let (origin, me) = origin_and_clone(area, "me");
    git(
        &me,
        &[
            "remote",
            "set-url",
            "origin",
            &format!("{server}/{project}.git"),
        ],
    );
    git(
        &me,
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            origin.to_str().expect("UTF-8"),
        ],
    );
    fs::write(me.join("a.txt"), "changed\n").expect("edit a.txt");
    let mut d = Driver::open(&me);
    d.app.config.forge_ci_status = false;
    if !token.is_empty() {
        d.app
            .config
            .integrations
            .custom_hosts
            .push(ctrlgit_core::config::ForgeAccountConfig {
                host: server.to_string(),
                username: "ada".to_string(),
                token: token.to_string(),
                kind: Some(kind),
                ..Default::default()
            });
    }
    ctrlgit_core::config::save_config(&d.app.config).expect("save the account");
    d.app.refresh_state();
    d.settle_until_still();
    (origin, me, d)
}

fn wait_for_proposal(d: &mut Driver) {
    d.settle();
    if d.app.create_pr.is_none() {
        panic!(
            "the window did not open; status {:?}, modal {}, labels {:?}",
            d.app.status_message,
            d.app.prompt_modal.is_some(),
            d.visible_labels()
        );
    }
    d.run_until("the proposal", |app| {
        app.create_pr.as_ref().is_some_and(|w| !w.reading)
    });
    d.settle();
}

fn wait_until_done(d: &mut Driver) {
    d.run_until("the pull request", |app| {
        app.create_pr.as_ref().is_some_and(|w| {
            matches!(w.phase, CreatePrPhase::Done(_) | CreatePrPhase::Editing) && w.answer.is_none()
        })
    });
    d.settle();
}

/// The Create Pull Request window is all there: inside the viewport, its buttons inside it,
/// nothing overlapping or cut.
fn assert_pr_window_whole(d: &Driver, title: &str, step: &str) -> Rect {
    let before: Vec<TextHit> = Vec::new();
    assert_pr_window_whole_over(d, title, &before, step)
}

/// [`assert_pr_window_whole`], comparing only the texts not drawn in `before` (the window's own).
fn assert_pr_window_whole_over(d: &Driver, title: &str, before: &[TextHit], step: &str) -> Rect {
    let (rect, inside) = d
        .window(title)
        .unwrap_or_else(|| panic!("{step}: no window `{title}`: {:?}", d.visible_labels()));
    let screen = Rect::from_min_size(Pos2::ZERO, d.viewport);
    let own: Vec<(String, Rect)> = d
        .texts
        .iter()
        .filter(|t| rect.expand(2.0).contains_rect(t.clip) && !t.monospace)
        .map(|t| (t.text.chars().take(50).collect(), t.rect))
        .collect();
    assert!(
        screen.expand(1.0).contains_rect(rect),
        "{step}: the window {rect:?} is outside the screen {screen:?}; its texts {own:?}; state {:?}",
        d.app.create_pr.as_ref().map(|w| (w.base, w.template, w.draft, w.error.clone(), w.blocker()))
    );
    assert!(
        rect.height() > 200.0,
        "{step}: the window folded to {rect:?}"
    );
    let own = [
        "Cancel (Esc)",
        "Cancel",
        "Create Pull Request",
        "Publish and Create",
        "Open on Web",
        "Into",
        "Draft",
        "Title",
        "Description",
        "Template",
    ];
    for w in &inside {
        if own.contains(&w.label.as_str()) {
            assert!(
                rect.expand(1.0).contains_rect(w.rect),
                "{step}: `{}` {:?} is not inside the window {rect:?}",
                w.label,
                w.rect
            );
        }
    }
    // The window's own texts: clipped to it (the panels behind are clipped to themselves).
    let is_new = |t: &&TextHit| {
        rect.contains(t.center)
            && rect.expand(2.0).contains_rect(t.clip)
            && !t.monospace
            && !before
                .iter()
                .any(|b| b.text == t.text && (b.rect.min - t.rect.min).length() < 1.0)
    };
    let problems = text_problems(d.texts.iter().filter(is_new), &d.inputs);
    assert!(problems.is_empty(), "{step}: {problems:#?}");
    rect
}

/// Category headers scrolled out of the list are clipped to the list: neither drawn over the
/// buttons and the filter above it, nor taking their clicks (`sidebar/mod.rs:1426` sets the
/// header's clip to its own row, growing it past the scroll area).
#[test]
fn flowb_category_headers_scrolled_away_stay_inside_the_list() {
    run_isolated!(
        "flowb_category_headers_scrolled_away_stay_inside_the_list",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let mut groups = Vec::new();
            for c in 0..30 {
                groups.push(ctrlgit_core::config::RepoGroup {
                    name: format!("Category {c:02}"),
                    repos: (0..3)
                        .map(|r| {
                            area.join(format!("p{c}-{r}"))
                                .to_string_lossy()
                                .into_owned()
                        })
                        .collect(),
                });
            }
            groups[0].repos.insert(0, d.app.repo_root.clone());
            d.app.config.repo_groups = groups;
            ctrlgit_core::config::save_config(&d.app.config).unwrap();
            d.app.sidebar_state.show_repo_manager = true;
            d.viewport = vec2(1280.0, 820.0);
            d.settle_until_still();
            let filter = text_rect(&d, "Filter repos...");
            let at = pos2(sidebar_right(&d) / 2.0, 500.0);
            d.step(vec![Event::PointerMoved(at)]);
            let mut overlaps = Vec::new();
            for step in 0..60 {
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -7.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                d.settle();
                for t in &d.texts {
                    let shown = t.rect.intersect(t.clip);
                    if t.text.starts_with("Category ")
                        && shown.height() > 1.0
                        && shown.top() < filter.bottom() + 4.0
                    {
                        overlaps.push(format!(
                            "step {step}: `{}` drawn at {shown:?}, filter at {filter:?}",
                            t.text
                        ));
                    }
                }
                // A header under the filter field: a click on the field is the field's.
                if let Some(t) = d.texts.iter().find(|t| {
                    t.text.starts_with("Category ")
                        && t.rect
                            .intersect(t.clip)
                            .contains(pos2(t.rect.center().x, filter.center().y))
                }) {
                    let name = t.text.clone();
                    let collapsed = d.app.sidebar_state.collapsed_repo_groups.clone();
                    d.click(pos2(t.rect.center().x, filter.center().y));
                    assert_eq!(
                        d.app.sidebar_state.collapsed_repo_groups, collapsed,
                        "a click on the filter field folded `{name}`, a category scrolled under it"
                    );
                }
            }
            assert!(
                overlaps.is_empty(),
                "{} overlaps: {:#?}",
                overlaps.len(),
                &overlaps[..overlaps.len().min(4)]
            );
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 2. The single-repository sidebar
// ---------------------------------------------------------------------------------------------

/// Sections folded by a click on their header stay folded across a repository switch and a
/// restart; the remote's row folds and unfolds as a branch folder.
#[test]
fn flowb_sidebar_sections_kept_across_switch_and_restart() {
    run_isolated!(
        "flowb_sidebar_sections_kept_across_switch_and_restart",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            git(&me, &["tag", "v1"]);
            fs::write(me.join("scratch.txt"), "x\n").unwrap();
            let other = new_repo(area, "other");
            fs::write(Path::new(&other).join("u.txt"), "u\n").unwrap();
            let mut d = Driver::open(&me);
            d.settle_until_still();
            let me_root = d.app.repo_root.clone();
            d.app.config.ensure_repo_in_group(&me_root, None);
            d.app.config.ensure_repo_in_group(&other, None);
            ctrlgit_core::config::save_config(&d.app.config).unwrap();

            // The remote's row.
            assert!(d.has("Remote branch origin/main"), "{:?}", d.visible_labels());
            d.click_label("Remote origin");
            d.settle_until_still();
            assert!(!d.has("Remote branch origin/main"), "the row folds");
            d.click_label("Remote origin");
            d.settle_until_still();
            assert!(d.has("Remote branch origin/main"), "the row unfolds");

            // Fold TAGS and REMOTE.
            eprintln!(
                "TAGS section at {:?}",
                d.widget_matches("TAGS section").iter().map(|w| w.rect).collect::<Vec<_>>()
            );
            // TAGS starts folded: unfold it; fold REMOTE.
            assert!(!d.app.sidebar_state.tags_open && d.app.sidebar_state.remotes_open);
            d.click_label("TAGS section");
            d.settle_until_still();
            d.click_label("REMOTE section");
            d.settle_until_still();
            let kept = |app: &CtrlGitApp| app.sidebar_state.tags_open && !app.sidebar_state.remotes_open;
            assert!(kept(&d.app));
            assert!(!d.has("Remote origin"), "{:?}", d.visible_labels());
            let disk = ctrlgit_core::config::load_config();
            eprintln!("saved sections: {:?}", disk.sidebar_open_sections);

            // Another repository, by a click in the Repositories view, and back.
            d.app.sidebar_state.show_repo_manager = true;
            d.settle();
            d.click(row_of(&d, "other").expect("other's row"));
            d.run_until("other opened", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root == other)
            });
            d.settle_until_still();
            assert!(kept(&d.app), "in other");
            d.app.sidebar_state.show_repo_manager = true;
            d.settle();
            d.click(row_of(&d, "me").expect("me's row"));
            d.run_until("me opened", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root == me_root)
            });
            d.settle_until_still();
            assert!(kept(&d.app), "back in me");
            assert!(!d.has("Remote origin"), "REMOTE still folded: {:?}", d.visible_labels());

            let mut d = restart(d);
            assert!(
                kept(&d.app),
                "after a restart: tags {} remotes {}",
                d.app.sidebar_state.tags_open,
                d.app.sidebar_state.remotes_open
            );
            d.settle_until_still();
            assert!(!d.has("Remote origin"), "REMOTE folded after a restart: {:?}", d.visible_labels());
            d.click_label("REMOTE section");
            d.settle_until_still();
            assert!(d.has("Remote origin"), "{:?}", d.visible_labels());
        }
    );
}

const PR_LIST: &str = r#"[{"number":7,"title":"Fix the parser","user":{"login":"bob"},"head":{"ref":"feature"},"base":{"ref":"main"},"draft":false,"state":"open","merged_at":null,"html_url":"https://ghe.example.invalid/acme/app/pull/7","updated_at":"2026-11-01T10:00:00Z"}]"#;

/// The PULL REQUESTS header: its ↻ against a server that answers, refuses (401), fails (500)
/// and is slow; a second ↻ while one runs asks nothing more; switched off from the palette while
/// a read runs, nothing read then shows when switched on again with *Load automatically* off.
#[test]
fn flowb_pull_request_header_refresh_against_a_server() {
    run_isolated!(
        "flowb_pull_request_header_refresh_against_a_server",
        |area| {
            let mode = Arc::new(Mutex::new(0u8));
            let now = mode.clone();
            let server = FakeForge::start(move |line, _| {
                if line.starts_with("GET /api/v3/repos/acme/app/pulls") {
                    return match *now.lock().unwrap() {
                        0 => (200, PR_LIST.to_string(), 0),
                        1 => (401, r#"{"message":"Bad credentials"}"#.to_string(), 0),
                        2 => (500, r#"{"message":"Server Error"}"#.to_string(), 0),
                        _ => (200, PR_LIST.to_string(), 3000),
                    };
                }
                (200, "[]".to_string(), 0)
            });
            let (_origin, _me, mut d) = repo_on_service(
                area,
                &server.base,
                "acme/app",
                ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
                "srv-token",
            );
            let lists = || server.asked("GET /api/v3/repos/acme/app/pulls").len();
            d.run_until("the list", |app| {
                app.sidebar_state.pull_requests_loaded && !app.sidebar_state.pull_requests_loading
            });
            d.settle_until_still();
            assert!(
                d.texts.iter().any(|t| t.text.contains("Fix the parser")),
                "{:?}",
                d.visible_labels()
            );
            // Layout problems are gathered and asserted at the end, so every step runs.
            let found = std::cell::RefCell::new(Vec::<String>::new());
            let sidebar_ok = |d: &Driver, step: &str| {
                let right = sidebar_right(d);
                let problems = text_problems(
                    d.texts.iter().filter(|t| t.rect.left() < right - 1.0 && t.center.y > TOOLBAR_HEIGHT),
                    &d.inputs,
                );
                found.borrow_mut().extend(problems.into_iter().map(|p| format!("{step}: {p}")));
            };
            sidebar_ok(&d, "listed");

            // 401.
            *mode.lock().unwrap() = 1;
            let before = lists();
            d.click_label("Refresh pull requests");
            d.run_until("the answer", |app| !app.sidebar_state.pull_requests_loading);
            d.settle_until_still();
            eprintln!("one click on the refresh: {} list requests", lists() - before);
            let error = d.app.sidebar_state.pull_requests_error.clone();
            eprintln!("401 says: {error:?}");
            assert!(error.is_some(), "401 is an error");
            assert!(d.has("\u{E094} Retry"), "{:?}", d.visible_labels());
            sidebar_ok(&d, "401");

            // 500, from Retry.
            *mode.lock().unwrap() = 2;
            d.click_label("\u{E094} Retry");
            d.run_until("the answer", |app| !app.sidebar_state.pull_requests_loading);
            d.settle_until_still();
            eprintln!("500 says: {:?}", d.app.sidebar_state.pull_requests_error);
            assert!(d.app.sidebar_state.pull_requests_error.is_some());
            sidebar_ok(&d, "500");

            // Slow: ↻ twice, one request; the body says it loads.
            *mode.lock().unwrap() = 3;
            let before = lists();
            d.click_label("Refresh pull requests");
            assert!(d.app.sidebar_state.pull_requests_loading);
            assert!(d.has("Loading..."), "{:?}", d.visible_labels());
            d.click_label("Refresh pull requests");
            sidebar_ok(&d, "loading");
            // Off from the palette while it runs, with Load automatically off.
            d.app.config.pull_requests_auto_load = false;
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::TogglePullRequests,
            );
            assert!(!d.app.config.pull_requests_enabled);
            std::thread::sleep(Duration::from_millis(3500));
            d.settle_until_still();
            assert_eq!(lists(), before + 1, "a second ↻ while one runs asks again");
            assert!(
                !d.has_text_starting_with("PULL REQUESTS"),
                "the section is gone while off"
            );
            eprintln!(
                "list read while off, kept: {} items",
                d.app.sidebar_state.pull_requests.len()
            );
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::TogglePullRequests,
            );
            d.settle_until_still();
            eprintln!(
                "on again, auto-load off: `Not loaded yet` shown {}, list {}",
                d.has("Not loaded yet"),
                d.app.sidebar_state.pull_requests.len()
            );
            let found = found.into_inner();
            assert!(found.is_empty(), "{found:#?}");
        }
    );
}

/// Without an account, the section says so with the button that fixes it.
#[test]
fn flowb_pull_request_section_without_a_token() {
    run_isolated!("flowb_pull_request_section_without_a_token", |area| {
        let server = FakeForge::start(|line, _| {
            if line.starts_with("GET /api/v3/repos/acme/app/pulls") {
                return (401, r#"{"message":"Requires authentication"}"#.to_string(), 0);
            }
            (200, "[]".to_string(), 0)
        });
        let (_origin, _me, mut d) = repo_on_service(
            area,
            &server.base,
            "acme/app",
            ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
            "",
        );
        d.app.load_pull_requests_async();
        d.run_until("the answer", |app| !app.sidebar_state.pull_requests_loading);
        d.settle_until_still();
        eprintln!(
            "no token: provider {:?}, note {:?}, error {:?}, labels {:?}",
            d.app.sidebar_state.forge_provider,
            d.app.sidebar_state.pull_requests_account_note,
            d.app.sidebar_state.pull_requests_error,
            d.visible_labels()
        );
    });
}

// ---------------------------------------------------------------------------------------------
// 3. The Create Pull Request window
// ---------------------------------------------------------------------------------------------

/// A clone on a GitHub Enterprise stub with `feature` pushed, bases `release` and `develop`.
fn feature_ready(area: &Path, server: &FakeForge) -> (PathBuf, PathBuf, Driver) {
    let (origin, me, mut d) = repo_on_service(
        area,
        &server.base,
        "acme/app",
        ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
        "srv-token",
    );
    git(&me, &["checkout", "-q", "main"]);
    fs::create_dir_all(me.join(".github/PULL_REQUEST_TEMPLATE")).unwrap();
    fs::write(me.join(".github/pull_request_template.md"), "## What\n").unwrap();
    fs::write(me.join(".github/PULL_REQUEST_TEMPLATE/bug.md"), "## Bug\n").unwrap();
    git(&me, &["add", "."]);
    git(&me, &["commit", "-qm", "templates"]);
    git(&me, &["push", "-q", "origin", "main"]);
    for base in ["release", "develop"] {
        git(&me, &["push", "-q", "origin", &format!("main:{base}")]);
    }
    git(&me, &["checkout", "-q", "-b", "feature"]);
    fs::write(me.join("one.txt"), "one").unwrap();
    git(&me, &["add", "one.txt"]);
    git(&me, &["commit", "-qm", "One step"]);
    git(&me, &["push", "-q", "-u", "origin", "feature"]);
    d.app.refresh_state();
    d.run_until("feature checked out", current_branch_is("feature"));
    d.run_until("the pull request list and the refresh", |app| {
        app.sidebar_state.pull_requests_loaded
            && !app.sidebar_state.pull_requests_loading
            && !app.is_refreshing
    });
    d.settle_until_still();
    (origin, me, d)
}

fn open_pr_window_from_the_sidebar(d: &mut Driver) {
    if d.has("Create a pull request for 'feature'…") {
        d.click_label("Create a pull request for 'feature'…");
    }
    if d.app.create_pr.is_none() {
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::CreatePullRequest,
        );
    }
    wait_for_proposal(d);
    d.settle_until_still();
}

const LONG_REFUSAL: &str = r#"{"message":"Validation Failed","errors":[{"resource":"PullRequest","code":"custom","message":"The base branch release is protected by an organization rule that requires every pull request opened against it to reference an approved change ticket in its title, to be opened from a branch of this repository and not from a fork, and to have a linked issue in the same project before it can be created."}]}"#;

/// The window at 1280x820, 800x500 and 640x420: every control used, title and description typed,
/// sent to a server that refuses it with a long message (422): the window stays whole, its
/// buttons inside it, the message said; closed and opened again, the text is kept.
#[test]
fn flowb_pull_request_window_at_three_sizes_with_a_refusal() {
    run_isolated!(
        "flowb_pull_request_window_at_three_sizes_with_a_refusal",
        |area| {
            let server = FakeForge::start(|line, _| {
                if line.starts_with("POST /api/v3/repos/acme/app/pulls") {
                    return (422, LONG_REFUSAL.to_string(), 0);
                }
                (200, "[]".to_string(), 0)
            });
            let (_origin, _me, mut d) = feature_ready(area, &server);
            let title = "Create Pull Request";
            for viewport in [vec2(1280.0, 820.0), vec2(800.0, 500.0), vec2(640.0, 420.0)] {
                d.viewport = viewport;
                // The background fetch's failure (the stub is not a git server) opens the
                // console behind the window: closed, its rows are not the window's.
                d.app.console_state.is_open = false;
                d.settle_until_still();
                let bg = d.texts.clone();
                open_pr_window_from_the_sidebar(&mut d);
                assert_pr_window_whole_over(&d, title, &bg, &format!("{viewport:?} opened"));
                let used = d.exercise_window(title, &[]);
                eprintln!("{viewport:?}: exercise_window used {used} controls");
                assert_pr_window_whole_over(&d, title, &bg, &format!("{viewport:?} exercised"));
                // Type a title and a description.
                d.click_label("Title");
                d.key(Key::A, Modifiers::COMMAND);
                d.type_text("Typed title");
                d.click_label("Description");
                d.type_text("Typed body line\nsecond line");
                assert_pr_window_whole_over(&d, title, &bg, &format!("{viewport:?} typed"));
                // Into: release.
                d.click_label("Into");
                d.type_text("release");
                d.key(Key::Enter, Modifiers::NONE);
                d.settle_until_still();
                assert_pr_window_whole_over(&d, title, &bg, &format!("{viewport:?} base chosen"));
                assert_eq!(
                    d.app
                        .create_pr
                        .as_ref()
                        .and_then(|w| w.chosen_base())
                        .map(|b| b.label()),
                    Some("origin/release".to_string())
                );
                // Sent: refused.
                let before = server.asked("POST").len();
                d.click_label("Create Pull Request");
                wait_until_done(&mut d);
                assert_eq!(server.asked("POST").len(), before + 1);
                let sent = server.asked("POST").last().unwrap().body.clone();
                assert!(sent.contains(r#""title":"Typed title""#), "{sent}");
                assert!(sent.contains(r#""base":"release""#), "{sent}");
                let error = d.app.create_pr.as_ref().unwrap().error.clone();
                eprintln!("{viewport:?} refusal: {error:?}");
                assert!(
                    error.as_deref().is_some_and(|e| e.contains("protected by an organization rule")),
                    "the server's message is said: {error:?}"
                );
                assert_pr_window_whole_over(&d, title, &bg, &format!("{viewport:?} refused"));
                assert!(
                    d.has("Cancel (Esc)") && d.has("Create Pull Request"),
                    "{viewport:?}: the buttons after the refusal: {:?}",
                    d.visible_labels()
                );
                // Closed and opened again: the typed text is kept.
                d.click_label("Cancel (Esc)");
                assert!(d.app.create_pr.is_none());
                d.settle_until_still();
                eprintln!("{viewport:?}: + shown {}", d.has("Create a pull request for 'feature'…"));
                open_pr_window_from_the_sidebar(&mut d);
                let w = d.app.create_pr.as_ref().unwrap();
                assert_eq!(w.title, "Typed title", "{viewport:?}: kept on reopening");
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
                // Next size starts from scratch.
                if let Some(w) = d.app.create_pr.as_ref() {
                    panic!("Escape left the window open: {:?}", w.phase);
                }
            }
        }
    );
}

/// Unreachable server: the window says so and stays whole; shortcuts that switch tab or open
/// the palette do nothing under it; opened twice from the sidebar and the palette, one window.
#[test]
fn flowb_pull_request_window_unreachable_server_and_shortcuts_under_it() {
    run_isolated!(
        "flowb_pull_request_window_unreachable_server_and_shortcuts_under_it",
        |area| {
            let server = FakeForge::start(|_, _| (200, "[]".to_string(), 0));
            let (_origin, me, mut d) = feature_ready(area, &server);
            let other = new_repo(area, "other");
            d.app.open_repository_in_background(other.clone());
            d.settle();
            assert_eq!(d.app.open_repo_tabs.len(), 2);
            d.viewport = vec2(800.0, 500.0);
            d.settle_until_still();
            let bg = d.texts.clone();
            open_pr_window_from_the_sidebar(&mut d);
            let root = d.app.repo_root.clone();

            // Ctrl+Tab, Ctrl+Shift+P under the window.
            d.key(Key::Tab, Modifiers::CTRL);
            assert_eq!(d.app.repo_root, root, "Ctrl+Tab switched the repository under the window");
            assert!(d.app.create_pr.is_some());
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            assert!(!d.app.command_palette.is_open, "the palette opened over the window");
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CreatePullRequest,
            );
            d.settle();
            let windows = d
                .widgets
                .iter()
                .filter(|w| w.role == Role::Window)
                .count();
            assert_eq!(windows, 1, "one window");
            assert_pr_window_whole_over(&d, "Create Pull Request", &bg, "opened twice");

            // The server goes away: the account's host now points to a closed port.
            let closed = {
                let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                format!("http://{}", l.local_addr().unwrap())
            };
            d.key(Key::Escape, Modifiers::NONE);
            git(&me, &["remote", "set-url", "origin", &format!("{closed}/acme/app.git")]);
            git(&me, &["remote", "set-url", "--push", "origin", _origin.to_str().unwrap()]);
            d.app.config.integrations.custom_hosts[0].host = closed.clone();
            ctrlgit_core::config::save_config(&d.app.config).unwrap();
            d.app.refresh_state();
            d.settle_until_still();
            let bg = d.texts.clone();
            open_pr_window_from_the_sidebar(&mut d);
            d.click_label("Create Pull Request");
            wait_until_done(&mut d);
            let error = d.app.create_pr.as_ref().unwrap().error.clone();
            eprintln!("unreachable: {error:?}");
            assert!(error.is_some(), "an unreachable server is said");
            assert_pr_window_whole_over(&d, "Create Pull Request", &bg, "unreachable");
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 4. Branch menus
// ---------------------------------------------------------------------------------------------

/// A branch's menu opened in the sidebar, then the list changes under it (a branch created by
/// a fetch or another tool sorts above it): the menu still acts on the branch it was opened on.
#[test]
fn flowb_a_branch_menu_acts_on_its_branch_when_the_list_changes_under_it() {
    run_isolated!(
        "flowb_a_branch_menu_acts_on_its_branch_when_the_list_changes_under_it",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "b-one"]);
            git(&repo, &["branch", "c-two"]);
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            d.context_click_label("Local branch c-two");
            assert!(d.has("\u{E182} Checkout Branch"), "{:?}", d.visible_labels());
            let menu_texts: Vec<String> = d
                .texts
                .iter()
                .filter(|t| t.text.contains("c-two"))
                .map(|t| t.text.clone())
                .collect();
            eprintln!("menu on c-two: {menu_texts:?}");

            // Another tool adds a branch that sorts first; the app reads it.
            git(&repo, &["branch", "a-new"]);
            d.app.refresh_state();
            d.run_until("a-new listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branches.iter().any(|b| b.name == "a-new"))
            });
            d.settle_until_still();
            let now: Vec<String> = d
                .texts
                .iter()
                .filter(|t| t.text.starts_with('\u{E280}') || t.text.starts_with('\u{E026}') || t.text.starts_with('\u{E0A0}'))
                .map(|t| t.text.clone())
                .collect();
            eprintln!("menu after the change: {now:?}");
            if d.has("\u{E182} Checkout Branch") {
                d.click_label("\u{E182} Checkout Branch");
                d.run_until("a checkout", |app| {
                    app.repo_state
                        .as_ref()
                        .and_then(|r| r.branch.as_deref())
                        .is_some_and(|b| b != "main")
                        || app.prompt_modal.is_some()
                });
                d.settle_until_still();
                let head = git_stdout(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
                assert_eq!(
                    head.trim(),
                    "c-two",
                    "the menu opened on c-two checked out another branch"
                );
            } else {
                eprintln!("the menu closed when the list changed");
            }
        }
    );
}


/// The same on a remote branch: its menu open, a fetch brings a branch that sorts above it;
/// the menu's Checkout checks out the branch it was opened on.
#[test]
fn flowb_a_remote_branch_menu_acts_on_its_branch_after_a_fetch() {
    run_isolated!(
        "flowb_a_remote_branch_menu_acts_on_its_branch_after_a_fetch",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let them = clone_of(area, &origin, "them");
            for b in ["b-one", "c-two"] {
                git(&them, &["push", "-q", "origin", &format!("main:{b}")]);
            }
            git(&me, &["fetch", "-q"]);
            fs::write(me.join("scratch.txt"), "x\n").unwrap();
            let mut d = Driver::open(&me);
            d.settle_until_still();
            d.context_click_label("Remote branch origin/c-two");
            let entry = |d: &Driver| {
                d.texts
                    .iter()
                    .find(|t| t.text.starts_with("\u{E182} Checkout"))
                    .map(|t| t.text.clone())
            };
            eprintln!("menu entry before: {:?}", entry(&d));
            assert!(entry(&d).is_some_and(|e| e.contains("c-two")));

            // A fetch finishing (another clone pushed `a-new`).
            git(&them, &["push", "-q", "origin", "main:a-new"]);
            git(&me, &["fetch", "-q"]);
            d.app.refresh_state();
            d.run_until("origin/a-new listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remote_branches.iter().any(|b| b.name == "origin/a-new"))
            });
            d.settle_until_still();
            let now = entry(&d);
            eprintln!("menu entry after the fetch: {now:?}");
            let Some(now) = now else {
                eprintln!("the menu closed");
                return;
            };
            d.click_label(&now);
            d.settle_until_still();
            d.run_until("a checkout", |app| {
                app.repo_state
                    .as_ref()
                    .and_then(|r| r.branch.as_deref())
                    .is_some_and(|b| b != "main")
                    || app.prompt_modal.is_some()
            });
            let head = git_stdout(&me, &["rev-parse", "--abbrev-ref", "HEAD"]);
            assert_eq!(
                head.trim(),
                "c-two",
                "the menu opened on origin/c-two acted on another branch (it now read {now:?})"
            );
        }
    );
}
