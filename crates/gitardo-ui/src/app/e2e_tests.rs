//! End-to-end tests that drive a whole `GitardoApp` with synthetic pointer and keyboard input
//! against a real git repository. Widgets are located by their visible text, the same way a
//! user finds them, so a broken flow fails here even when every unit still passes.

use super::*;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, Vec2, vec2};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const VIEWPORT: Vec2 = vec2(1440.0, 900.0);
const CHILD_TEST_ENV: &str = "GITARDO_E2E_CHILD_TEST";
const CHILD_AREA_ENV: &str = "GITARDO_E2E_AREA";

/// Runs `body` in a child process whose config directory is a throwaway folder. The app writes
/// its configuration on several actions, and those writes must never reach the real one.
fn run_isolated(test_name: &str, body: impl FnOnce(&Path)) {
    if std::env::var(CHILD_TEST_ENV).as_deref() == Ok(test_name) {
        let area = PathBuf::from(std::env::var_os(CHILD_AREA_ENV).expect("isolated test area"));
        body(&area);
        return;
    }

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is after Unix epoch")
        .as_nanos();
    let area = std::env::temp_dir().join(format!(
        "gitardo_app_e2e_{}_{}_{}",
        std::process::id(),
        test_name,
        nonce
    ));
    fs::create_dir_all(&area).expect("create isolated test area");
    let output = Command::new(std::env::current_exe().expect("test executable"))
        .args([
            "--exact",
            &format!("app::e2e_tests::{test_name}"),
            "--nocapture",
        ])
        .env("XDG_CONFIG_HOME", &area)
        .env(CHILD_AREA_ENV, &area)
        .env(CHILD_TEST_ENV, test_name)
        .output()
        .expect("run isolated app test");
    let cleanup = fs::remove_dir_all(&area);
    assert!(
        output.status.success(),
        "isolated test `{test_name}` failed:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    cleanup.expect("remove isolated test area");
}

fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Two commits (`a.txt` modified and `dir/c.txt` added in the second) plus an unstaged edit,
/// so the Compare tab has changed files and the Changes tab has a working-tree entry.
fn fixture_repo(area: &Path) -> PathBuf {
    let repo = area.join("repo");
    fs::create_dir_all(repo.join("dir")).expect("create fixture repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Gitardo UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    fs::write(repo.join("a.txt"), "one\n").expect("write a.txt");
    fs::write(repo.join("dir/b.txt"), "bee\n").expect("write dir/b.txt");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);

    fs::write(repo.join("a.txt"), "one\ntwo\n").expect("modify a.txt");
    fs::write(repo.join("dir/c.txt"), "cee\n").expect("write dir/c.txt");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "second"]);

    fs::write(repo.join("dir/b.txt"), "bee changed\n").expect("edit dir/b.txt");
    repo.canonicalize()
        .expect("canonicalize fixture repository")
}

#[derive(Clone)]
struct TextHit {
    text: String,
    center: Pos2,
    clip: Rect,
}

fn collect_texts(shape: &Shape, clip: Rect, out: &mut Vec<TextHit>) {
    match shape {
        Shape::Text(text) => out.push(TextHit {
            text: text.galley.job.text.clone(),
            center: Rect::from_min_size(text.pos, text.galley.rect.size()).center(),
            clip,
        }),
        Shape::Vec(shapes) => {
            for shape in shapes {
                collect_texts(shape, clip, out);
            }
        }
        _ => {}
    }
}

/// Feeds real input events through the same `logic` + `ui` path eframe uses.
struct Driver {
    ctx: egui::Context,
    frame: eframe::Frame,
    app: GitardoApp,
    texts: Vec<TextHit>,
}

impl Driver {
    fn open(repo: &Path) -> Self {
        let ctx = egui::Context::default();
        let app =
            GitardoApp::from_context(&ctx, Some(repo.to_path_buf()), GitardoConfig::default());
        let mut driver = Self {
            ctx,
            frame: eframe::Frame::_new_kittest(),
            app,
            texts: Vec::new(),
        };
        driver.run_until("repository state with a working-tree change", |app| {
            app.repo_state.as_ref().is_some_and(|repo| repo.changes > 0)
        });
        driver
    }

    fn step(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, VIEWPORT)),
            focused: true,
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let frame = &mut self.frame;
        let mut output = self.ctx.run_ui(input, |ui| {
            eframe::App::logic(app, ui.ctx(), frame);
            eframe::App::ui(app, ui, frame);
        });
        output.textures_delta.clear();

        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, clipped.clip_rect, &mut texts);
        }
        self.texts = texts;
    }

    fn settle(&mut self) {
        self.step(Vec::new());
        self.step(Vec::new());
    }

    fn run_until(&mut self, what: &str, done: impl Fn(&GitardoApp) -> bool) {
        for _ in 0..400 {
            self.step(Vec::new());
            if done(&self.app) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("timed out waiting for {what}");
    }

    fn click(&mut self, pos: Pos2) {
        self.step(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.step(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.settle();
    }

    /// egui takes modifier state from `ModifiersChanged`, not from the key event itself.
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.step(vec![Event::ModifiersChanged(modifiers)]);
        for pressed in [true, false] {
            self.step(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.step(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        self.settle();
    }

    fn type_text(&mut self, text: &str) {
        self.step(vec![Event::Text(text.to_string())]);
        self.settle();
    }

    fn visible_labels(&self) -> Vec<String> {
        self.texts
            .iter()
            .filter(|hit| hit.clip.contains(hit.center))
            .map(|hit| hit.text.clone())
            .take(80)
            .collect()
    }

    /// Visible text is listed in paint order, so the last match is the topmost widget.
    fn text_center(&self, label: &str) -> Option<Pos2> {
        self.texts
            .iter()
            .rev()
            .find(|hit| hit.text == label && hit.clip.contains(hit.center))
            .map(|hit| hit.center)
    }

    fn has_text(&self, label: &str) -> bool {
        self.text_center(label).is_some()
    }

    fn count_text(&self, label: &str) -> usize {
        self.texts
            .iter()
            .filter(|hit| hit.text == label && hit.clip.contains(hit.center))
            .count()
    }

    fn click_text(&mut self, label: &str) {
        let pos = self.text_center(label).unwrap_or_else(|| {
            panic!(
                "no visible `{label}`; visible text: {:?}",
                self.visible_labels()
            )
        });
        self.click(pos);
    }
}

fn open_compare(d: &mut Driver) {
    d.click_text("Compare");
    assert_eq!(d.app.active_tab, AppTab::Compare);
    d.settle();
}

#[test]
fn e2e_tabs_menu_and_settings_round_trip() {
    run_isolated("e2e_tabs_menu_and_settings_round_trip", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        assert_eq!(d.app.active_tab, AppTab::Graph);

        d.click_text("Compare");
        assert_eq!(d.app.active_tab, AppTab::Compare);

        d.click_text("Changes");
        assert_eq!(d.app.active_tab, AppTab::Graph);
        assert!(d.app.selected_hashes.contains("WORKTREE"));

        d.click_text("Graph");
        assert_eq!(d.app.active_tab, AppTab::Graph);

        d.click_text("File");
        d.click_text("Settings (Ctrl+,)");
        assert_eq!(d.app.active_tab, AppTab::Settings);
        assert_eq!(
            d.count_text("✕ Exit Settings (Esc)"),
            1,
            "settings must expose a single exit button"
        );

        d.click_text("✕ Exit Settings (Esc)");
        assert_eq!(d.app.active_tab, AppTab::Graph);

        d.key(Key::Comma, Modifiers::CTRL);
        assert_eq!(d.app.active_tab, AppTab::Settings);
        d.key(Key::Escape, Modifiers::NONE);
        assert_eq!(d.app.active_tab, AppTab::Graph);
    });
}

#[test]
fn e2e_compare_lists_changed_files_and_filters_them() {
    run_isolated("e2e_compare_lists_changed_files_and_filters_them", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        open_compare(&mut d);

        let mut paths: Vec<&str> = d
            .app
            .compare_files
            .iter()
            .map(|f| f.path.as_str())
            .collect();
        paths.sort_unstable();
        assert_eq!(paths, ["a.txt", "dir/c.txt"]);
        assert!(d.has_text("Changed Files (2)"));
        assert!(
            d.has_text("dir"),
            "tree mode groups dir/c.txt under its folder"
        );

        d.click_text("Filter files...");
        d.type_text("c.txt");
        assert_eq!(d.app.compare_files_filter, "c.txt");
        assert!(d.has_text("(1 matched)"));
        assert!(d.has_text("dir"));
    });
}

#[test]
fn e2e_compare_swap_selects_files_and_collapses_diffs() {
    run_isolated(
        "e2e_compare_swap_selects_files_and_collapses_diffs",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            open_compare(&mut d);

            d.click_text("⇄ Swap");
            assert_eq!(d.app.compare_base, "HEAD");
            assert_eq!(d.app.compare_target, "HEAD~1");
            let added_then_removed = d
                .app
                .compare_files
                .iter()
                .find(|f| f.path == "dir/c.txt")
                .map(|f| f.status.as_str());
            assert_eq!(added_then_removed, Some("D"));

            d.click_text("a.txt");
            assert_eq!(
                d.app
                    .compare_selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("a.txt")
            );

            d.click_text("Collapse All");
            assert!(d.app.compare_collapsed_files.contains("a.txt"));
            assert!(d.app.compare_collapsed_files.contains("dir/c.txt"));

            d.click_text("Expand All");
            assert!(d.app.compare_collapsed_files.is_empty());
        },
    );
}

#[test]
fn e2e_compare_flat_rows_select_files() {
    run_isolated("e2e_compare_flat_rows_select_files", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        open_compare(&mut d);

        // The list/tree toggle is icon-only, so its state is set directly. The rows are clicked.
        d.app.inspector_state.tree_mode = false;
        d.settle();

        d.click_text("dir/c.txt");
        assert_eq!(
            d.app
                .compare_selected_file
                .as_ref()
                .map(|f| f.path.as_str()),
            Some("dir/c.txt")
        );
        assert!(d.app.compare_stream_files.iter().any(|p| p == "dir/c.txt"));
    });
}
