//! End-to-end tests that drive a whole `CtrlGitApp` with synthetic pointer and keyboard input
//! against a real git repository. Widgets are located by their visible text, the same way a
//! user finds them, so a broken flow fails here even when every unit still passes.

use super::*;
use crate::app::DestructiveAction;
use egui::accesskit::Toggled;
use egui::{
    Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Role, Shape, Vec2, pos2, vec2,
};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const VIEWPORT: Vec2 = vec2(1440.0, 900.0);
const CHILD_TEST_ENV: &str = "CTRLGIT_E2E_CHILD_TEST";
const CHILD_AREA_ENV: &str = "CTRLGIT_E2E_AREA";
const TOOLBAR_HEIGHT: f32 = 40.0;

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
    // Kept short: Windows paths stop at 260 characters, and some fixtures nest long names. The
    // counter tells apart tests started in the same clock tick (100 ns on Windows).
    static NEXT_AREA: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = NEXT_AREA.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let area = std::env::temp_dir().join(format!("cg_e2e_{}_{seq}_{nonce}", std::process::id()));
    fs::create_dir_all(&area).expect("create isolated test area");
    let output = Command::new(std::env::current_exe().expect("test executable"))
        .args([
            "--exact",
            &format!("app::e2e_tests::{test_name}"),
            "--nocapture",
        ])
        .env("XDG_CONFIG_HOME", &area)
        .env("HOME", &area)
        .env(ctrlgit_core::config::CONFIG_DIR_ENV, area.join("ctrlgit"))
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

/// What `git args` prints in `dir`.
fn git_output(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Two commits (`a.txt` modified and `dir/c.txt` added in the second) plus an unstaged edit,
/// so the Compare tab has changed files and the Changes tab has a working-tree entry.
fn fixture_repo(area: &Path) -> PathBuf {
    let repo = area.join("repo");
    fs::create_dir_all(repo.join("dir")).expect("create fixture repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("a.txt"), "one\n").expect("write a.txt");
    fs::write(repo.join("dir/b.txt"), "bee\n").expect("write dir/b.txt");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);

    fs::write(repo.join("a.txt"), "one\ntwo\n").expect("modify a.txt");
    fs::write(repo.join("dir/c.txt"), "cee\n").expect("write dir/c.txt");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "second"]);

    fs::write(repo.join("dir/b.txt"), "bee changed\n").expect("edit dir/b.txt");
    canonical_path(&repo).expect("canonicalize fixture repository")
}

#[derive(Clone)]
struct TextHit {
    text: String,
    center: Pos2,
    clip: Rect,
    /// Where the text itself is drawn.
    rect: Rect,
    /// Characters on each laid-out row, to spot text squeezed into a too narrow column.
    rows: Vec<usize>,
    /// Code (diffs, merge panes) scrolls sideways like in an editor, so its clipping is expected.
    monospace: bool,
}

fn collect_texts(shape: &Shape, clip: Rect, out: &mut Vec<TextHit>) {
    match shape {
        // Icons are glyphs of the icon font (Private Use Area), not text to read or click.
        Shape::Text(text)
            if !text.galley.job.text.is_empty()
                && text
                    .galley
                    .job
                    .text
                    .chars()
                    .all(|c| ('\u{E000}'..='\u{F8FF}').contains(&c)) => {}
        Shape::Text(text) => {
            // The glyphs' extent: a label continuing a wrapped row has a galley that starts at
            // the row's left edge, with its text indented after the previous widget.
            let rect = text
                .galley
                .rows
                .iter()
                .filter(|row| row.char_count_excluding_newline().0 > 0)
                .map(|row| {
                    row.rect_without_leading_space()
                        .translate(text.pos.to_vec2())
                })
                .reduce(|a, b| a.union(b))
                .unwrap_or_else(|| Rect::from_min_size(text.pos, text.galley.rect.size()));
            out.push(TextHit {
                text: text.galley.job.text.clone(),
                center: rect.center(),
                clip,
                rect,
                rows: text
                    .galley
                    .rows
                    .iter()
                    .map(|row| row.char_count_excluding_newline().0)
                    .collect(),
                monospace: text
                    .galley
                    .job
                    .sections
                    .iter()
                    .all(|section| section.format.font_id.family == egui::FontFamily::Monospace),
            })
        }
        Shape::Vec(shapes) => {
            for shape in shapes {
                collect_texts(shape, clip, out);
            }
        }
        _ => {}
    }
}

/// Problems among `texts`: pairs drawn over each other, and texts squeezed one or two
/// characters per row.
fn text_problems<'a>(texts: impl Iterator<Item = &'a TextHit>, inputs: &[Rect]) -> Vec<String> {
    let visible: Vec<(&TextHit, Rect)> = texts
        .filter(|t| !t.text.trim().is_empty())
        .map(|t| (t, t.rect.intersect(t.clip)))
        .filter(|(_, r)| r.width() > 0.5 && r.height() > 0.5)
        .collect();
    let mut problems = Vec::new();
    for (text, rect) in &visible {
        // Cut by its clip rect instead of shortened with "…": part of a character or word just
        // disappears at the edge of a column or panel.
        let hidden_right = text.rect.right() - text.clip.right();
        let hidden_left = text.clip.left() - text.rect.left();
        let in_text_field = inputs.iter().any(|field| field.contains(rect.center()));
        if (hidden_right > 3.0 || hidden_left > 3.0)
            && text.rows.len() == 1
            && !text.monospace
            && !in_text_field
        {
            problems.push(format!(
                "`{}` is cut off at the edge of its area instead of shortened with … ({rect:?} of {:?})",
                text.text, text.rect
            ));
        }
        // Taller than the row, bar or badge it is drawn in: the box kept a size made for a
        // smaller font, and both the top and the bottom of the letters are cut. (A row half
        // scrolled out of a list is cut on one side only.)
        if text.rows.len() == 1
            && text.rect.top() < text.clip.top() - 0.5
            && text.rect.bottom() > text.clip.bottom() + 0.5
        {
            problems.push(format!(
                "`{}` is taller than its area ({:?} in {:?})",
                text.text, text.rect, text.clip
            ));
        }
        let rows = &text.rows;
        if rows.len() >= 3 && rows[..rows.len() - 1].iter().all(|&chars| chars <= 2) {
            problems.push(format!(
                "`{}` is squeezed into one or two characters per row at {rect:?}",
                text.text
            ));
        }
    }
    for (i, (a, ra)) in visible.iter().enumerate() {
        for (b, rb) in &visible[i + 1..] {
            let overlap = ra.intersect(*rb);
            if overlap.width() > 2.0 && overlap.height() > 2.0 {
                problems.push(format!("`{}` {ra:?} overlaps `{}` {rb:?}", a.text, b.text));
            }
        }
    }
    problems
}

/// A widget exposed through AccessKit: its accessible name, role, centre and toggle state.
#[derive(Clone)]
struct Widget {
    label: String,
    role: Role,
    center: Pos2,
    toggled: Option<Toggled>,
}

/// Feeds real input events through the same `logic` + `ui` path eframe uses, and finds
/// widgets through the AccessKit tree, so icon-only buttons are reachable by name.
struct Driver {
    ctx: egui::Context,
    frame: eframe::Frame,
    app: CtrlGitApp,
    widgets: Vec<Widget>,
    texts: Vec<TextHit>,
    /// Text fields, whose text scrolls inside them when longer than the field.
    inputs: Vec<Rect>,
    /// Window size; the layout audit varies it.
    viewport: Vec2,
    /// Also turn each frame into triangles, as the window does before drawing (benchmarks).
    tessellate: bool,
}

impl Driver {
    fn open(repo: &Path) -> Self {
        Self::open_with(repo, |_| {})
    }

    /// Opens the repository with `config`, as the app does at startup with the saved one.
    /// Opens a repository whose own hooks or settings run commands, trusted beforehand
    /// (`trust.rs`): otherwise it would wait for the user to trust it.
    fn open_trusted(repo: &Path) -> Self {
        let key = ctrlgit_core::trust::trust_key(repo.to_str().expect("UTF-8 path"))
            .expect("a repository");
        let config = CtrlGitConfig {
            trusted_repositories: vec![key],
            ..CtrlGitConfig::default()
        };
        Self::open_with_config(repo, config)
    }

    fn open_with_config(repo: &Path, config: CtrlGitConfig) -> Self {
        Self::open_with(repo, |app| {
            *app = CtrlGitApp::from_context(&app.repaint, Some(repo.to_path_buf()), config);
        })
    }

    /// Opens the repository after `setup` has changed the app's initial state, for panels that
    /// start collapsed.
    fn open_with(repo: &Path, setup: impl FnOnce(&mut CtrlGitApp)) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app =
            CtrlGitApp::from_context(&ctx, Some(repo.to_path_buf()), CtrlGitConfig::default());
        setup(&mut app);
        let mut driver = Self {
            ctx,
            frame: eframe::Frame::_new_kittest(),
            app,
            widgets: Vec::new(),
            texts: Vec::new(),
            inputs: Vec::new(),
            viewport: VIEWPORT,
            tessellate: false,
        };
        driver.run_until("repository state with a working-tree change", |app| {
            app.repo_state.as_ref().is_some_and(|repo| repo.changes > 0)
        });
        driver
    }

    fn step(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.viewport)),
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
        if self.tessellate {
            // A benchmark times what the window does, not the test's own bookkeeping below.
            let shapes = std::mem::take(&mut output.shapes);
            std::hint::black_box(self.ctx.tessellate(shapes, output.pixels_per_point));
            return;
        }

        if let Some(update) = output.platform_output.accesskit_update.take() {
            self.inputs = update
                .nodes
                .iter()
                .filter(|(_, node)| {
                    matches!(
                        node.role(),
                        Role::TextInput | Role::MultilineTextInput | Role::SearchInput
                    )
                })
                .filter_map(|(_, node)| node.bounds())
                .map(|b| {
                    Rect::from_min_max(
                        pos2(b.x0 as f32, b.y0 as f32),
                        pos2(b.x1 as f32, b.y1 as f32),
                    )
                })
                .collect();
            self.widgets = update
                .nodes
                .iter()
                .filter_map(|(_, node)| {
                    if node.is_hidden() {
                        return None;
                    }
                    let label = node.label()?;
                    let bounds = node.bounds()?;
                    Some(Widget {
                        label: label.to_string(),
                        role: node.role(),
                        center: pos2(
                            ((bounds.x0 + bounds.x1) / 2.0) as f32,
                            ((bounds.y0 + bounds.y1) / 2.0) as f32,
                        ),
                        toggled: node.toggled(),
                    })
                })
                .collect();
        }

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

    /// Steps frames until the drawn texts stay put for a while: results from background git
    /// threads can still add or move text a few frames after `settle`, slower on CI runners.
    fn settle_until_still(&mut self) {
        let same = |a: &[TextHit], b: &[TextHit]| {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|(a, b)| a.text == b.text && a.rect == b.rect)
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut still_frames = 0;
        while still_frames < 10 && std::time::Instant::now() < deadline {
            let before = self.texts.clone();
            std::thread::sleep(Duration::from_millis(20));
            self.step(Vec::new());
            still_frames = if same(&before, &self.texts) {
                still_frames + 1
            } else {
                0
            };
        }
    }

    /// Steps frames until `done` holds. The deadline is generous because git runs on background
    /// threads and shared CI runners (macOS especially) can be several times slower than a laptop.
    fn run_until(&mut self, what: &str, done: impl Fn(&CtrlGitApp) -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while std::time::Instant::now() < deadline {
            self.step(Vec::new());
            if done(&self.app) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("timed out waiting for {what}");
    }

    fn click(&mut self, pos: Pos2) {
        self.click_with(pos, PointerButton::Primary);
    }

    fn click_with(&mut self, pos: Pos2, button: PointerButton) {
        self.step(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.step(vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.settle();
    }

    fn ctrl_click(&mut self, pos: Pos2) {
        self.modified_click(pos, Modifiers::CTRL);
    }

    fn shift_click(&mut self, pos: Pos2) {
        self.modified_click(pos, Modifiers::SHIFT);
    }

    /// Holds `modifiers` down for the click, as `key` does.
    fn modified_click(&mut self, pos: Pos2, modifiers: Modifiers) {
        self.step(vec![
            Event::PointerMoved(pos),
            Event::ModifiersChanged(modifiers),
        ]);
        for pressed in [true, false] {
            self.step(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            }]);
        }
        self.step(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        self.settle();
    }

    fn double_click(&mut self, pos: Pos2) {
        self.step(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false, true, false] {
            self.step(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.settle();
    }

    /// Presses on `from`, moves in steps past the drag threshold and releases on `to`.
    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.step(vec![Event::PointerMoved(from)]);
        self.step(vec![Event::PointerButton {
            pos: from,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            self.step(vec![Event::PointerMoved(from + (to - from) * t)]);
        }
        self.step(vec![Event::PointerButton {
            pos: to,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        self.settle();
    }

    fn drag_label_onto(&mut self, source: &str, target: &str) {
        let from = self
            .target(source)
            .unwrap_or_else(|| panic!("no `{source}`: {:?}", self.visible_labels()));
        let to = self
            .target(target)
            .unwrap_or_else(|| panic!("no `{target}`: {:?}", self.visible_labels()));
        self.drag(from, to);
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
        let mut labels: Vec<String> = self.widgets.iter().map(|w| w.label.clone()).collect();
        labels.extend(
            self.texts
                .iter()
                .filter(|hit| hit.clip.contains(hit.center))
                .map(|hit| hit.text.clone()),
        );
        labels.truncate(256);
        labels
    }

    fn widget_matches(&self, label: &str) -> Vec<&Widget> {
        let viewport = Rect::from_min_size(Pos2::ZERO, self.viewport);
        self.widgets
            .iter()
            .filter(|w| w.label == label && viewport.contains(w.center))
            .collect()
    }

    /// Resolves a label to one widget. Ambiguity is an error, so tests never click the wrong
    /// control silently. Plain text (tabs, folder names, hints) is used when no widget has it.
    fn target(&self, label: &str) -> Option<Pos2> {
        let matches = self.widget_matches(label);
        match matches.as_slice() {
            [] => self.text_center(label),
            [only] => Some(only.center),
            many => {
                let buttons: Vec<&&Widget> =
                    many.iter().filter(|w| w.role == Role::Button).collect();
                if let [only] = buttons.as_slice() {
                    Some(only.center)
                } else {
                    panic!(
                        "label `{label}` matches {} widgets: {:?}",
                        many.len(),
                        many.iter().map(|w| w.center).collect::<Vec<_>>()
                    )
                }
            }
        }
    }

    /// Text shapes are listed in paint order, so the last match is the topmost text.
    fn text_center(&self, label: &str) -> Option<Pos2> {
        self.texts
            .iter()
            .rev()
            .find(|hit| hit.text == label && hit.clip.contains(hit.center))
            .map(|hit| hit.center)
    }

    fn has(&self, label: &str) -> bool {
        self.target(label).is_some()
    }

    /// A commit's row in the graph: its hash, or the start of its message where the window is
    /// too narrow for the Commit Hash column.
    fn commit_row(&self, short_sha: &str, subject: &str) -> Option<Pos2> {
        self.text_center(short_sha).or_else(|| {
            self.texts
                .iter()
                .rev()
                .find(|hit| hit.text == subject && hit.clip.intersects(hit.rect))
                .map(|hit| pos2(hit.rect.left().max(hit.clip.left()) + 6.0, hit.center.y))
        })
    }

    fn has_text_starting_with(&self, start: &str) -> bool {
        self.texts.iter().any(|hit| hit.text.starts_with(start))
    }

    fn count_text(&self, label: &str) -> usize {
        self.texts
            .iter()
            .filter(|hit| hit.text == label && hit.clip.contains(hit.center))
            .count()
    }

    /// Whether a toggle widget with this label is currently selected.
    fn toggled(&self, label: &str) -> Option<bool> {
        let matches = self.widget_matches(label);
        let widget = matches.first()?;
        widget.toggled.map(|state| state == Toggled::True)
    }

    /// Clicks a widget below the top toolbar, for menu items that share a label with a toolbar
    /// control (for example the File menu entry and the gear button).
    fn click_label_below_toolbar(&mut self, label: &str) {
        let pos = self
            .widget_matches(label)
            .into_iter()
            .map(|w| w.center)
            .chain(
                self.texts
                    .iter()
                    .rev()
                    .filter(|hit| hit.text == label && hit.clip.contains(hit.center))
                    .map(|hit| hit.center),
            )
            .find(|center| center.y > TOOLBAR_HEIGHT)
            .unwrap_or_else(|| panic!("no `{label}` below the toolbar"));
        self.click(pos);
    }

    /// Opens the context menu of the labelled widget with a secondary click.
    fn context_click_label(&mut self, label: &str) {
        let pos = self.target(label).unwrap_or_else(|| {
            panic!("no visible `{label}`; visible: {:?}", self.visible_labels())
        });
        self.click_with(pos, PointerButton::Secondary);
    }

    /// Text drawn over other text, or squeezed into a column so narrow that it runs down one or
    /// two characters per row. Each problem names the texts and where they are.
    fn layout_problems(&self) -> Vec<String> {
        text_problems(self.texts.iter(), &self.inputs)
    }

    /// The same check limited to what appeared since `before` was taken: a menu or dialog
    /// covers the window on purpose, so only its own texts are compared with each other.
    fn overlay_problems(&self, before: &[TextHit]) -> Vec<String> {
        let is_new = |t: &&TextHit| {
            !before
                .iter()
                .any(|b| b.text == t.text && (b.rect.min - t.rect.min).length() < 1.0)
        };
        text_problems(self.texts.iter().filter(is_new), &self.inputs)
    }

    fn click_label(&mut self, label: &str) {
        let pos = self.target(label).unwrap_or_else(|| {
            panic!("no visible `{label}`; visible: {:?}", self.visible_labels())
        });
        self.click(pos);
    }
}

fn open_compare(d: &mut Driver) {
    d.click_label("Compare");
    assert_eq!(d.app.active_tab, AppTab::Compare);
    wait_for_compare(d);
}

/// The changed files and the diffs of a comparison are read in the background.
fn wait_for_compare(d: &mut Driver) {
    d.run_until("the comparison to load", |app| {
        !app.compare_files_loading
            && app.compare_diff_pending.is_empty()
            && app
                .compare_files
                .iter()
                .all(|f| app.compare_diff_cache.contains_key(&f.path))
    });
    d.settle();
}

#[test]
fn e2e_tabs_menu_and_settings_round_trip() {
    run_isolated("e2e_tabs_menu_and_settings_round_trip", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        assert_eq!(d.app.active_tab, AppTab::Graph);

        d.click_label("Compare");
        assert_eq!(d.app.active_tab, AppTab::Compare);

        d.click_label("Changes");
        assert_eq!(d.app.active_tab, AppTab::Graph);
        assert!(d.app.selected_hashes.contains("WORKTREE"));

        d.click_label("Graph");
        assert_eq!(d.app.active_tab, AppTab::Graph);

        d.click_label("File");
        d.click_label_below_toolbar("Settings");
        assert_eq!(d.app.active_tab, AppTab::Settings);
        assert_eq!(
            d.count_text("✕ Exit Settings (Esc)"),
            1,
            "settings must expose a single exit button"
        );

        d.click_label("✕ Exit Settings (Esc)");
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
        assert!(d.has("Changed Files (2)"));
        assert!(d.has("dir"), "tree mode groups dir/c.txt under its folder");

        d.click_label("Filter files...");
        d.type_text("c.txt");
        assert_eq!(d.app.compare_files_filter, "c.txt");
        assert!(d.has("(1 matched)"));
        assert!(d.has("dir"));
    });
}

#[test]
fn e2e_compare_swap_selects_files_and_collapses_diffs() {
    run_isolated(
        "e2e_compare_swap_selects_files_and_collapses_diffs",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            open_compare(&mut d);

            d.click_label(&format!("{} Swap", Codicon::Swap.glyph()));
            wait_for_compare(&mut d);
            assert_eq!(d.app.compare_base, "HEAD");
            assert_eq!(d.app.compare_target, "HEAD~1");
            let added_then_removed = d
                .app
                .compare_files
                .iter()
                .find(|f| f.path == "dir/c.txt")
                .map(|f| f.status.as_str());
            assert_eq!(added_then_removed, Some("D"));

            d.click_label("a.txt");
            assert_eq!(
                d.app
                    .compare_selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("a.txt")
            );

            d.click_label("Collapse All Files");
            assert!(d.app.compare_collapsed_files.contains("a.txt"));
            assert!(d.app.compare_collapsed_files.contains("dir/c.txt"));

            d.click_label("Expand All Files");
            assert!(d.app.compare_collapsed_files.is_empty());
        },
    );
}

#[test]
fn e2e_compare_flat_rows_select_files() {
    run_isolated("e2e_compare_flat_rows_select_files", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        open_compare(&mut d);
        assert_eq!(d.toggled("Tree View"), Some(true));

        d.click_label("Path View");
        assert!(!d.app.inspector_state.tree_mode);
        assert_eq!(d.toggled("Path View"), Some(true));

        d.click_label("dir/c.txt");
        assert_eq!(
            d.app
                .compare_selected_file
                .as_ref()
                .map(|f| f.path.as_str()),
            Some("dir/c.txt")
        );
        let shown = d.app.compare_index["dir/c.txt"];
        assert!(
            d.app.compare_stream.shown.contains(&shown),
            "the clicked file is in view"
        );

        d.click_label("Tree View");
        assert!(d.app.inspector_state.tree_mode);
    });
}

/// The Compare tab has the diff header's buttons that apply to a stream of read-only diffs:
/// stepping through the files, the whole file or the changes only, and whitespace changes at
/// line ends; and the file list has the explorer's context menus.
#[test]
fn e2e_compare_steps_files_and_toggles_whole_file_and_whitespace() {
    run_isolated(
        "e2e_compare_steps_files_and_toggles_whole_file_and_whitespace",
        |area| {
            let repo = fixture_repo(area);
            let lines: String = (1..=20).map(|i| format!("line {i}\n")).collect();
            fs::write(repo.join("dir/ws.txt"), format!("  pad\n{lines}")).expect("write ws.txt");
            git(&repo, &["add", "dir/ws.txt"]);
            git(&repo, &["commit", "-qm", "ws"]);
            fs::write(
                repo.join("dir/ws.txt"),
                format!("    pad  \n{}", lines.replace("line 20", "line twenty")),
            )
            .expect("edit ws.txt");
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("edit a.txt");
            git(&repo, &["add", "a.txt", "dir/ws.txt"]);
            git(&repo, &["commit", "-qm", "edit"]);
            let mut d = Driver::open(&repo);
            d.app.config.flow_diff_collapse_unchanged = true;
            open_compare(&mut d);
            let ws_diff = |app: &CtrlGitApp| {
                app.compare_diff_cache
                    .get("dir/ws.txt")
                    .cloned()
                    .unwrap_or_default()
            };
            assert!(
                ws_diff(&d.app).contains("-  pad") && !ws_diff(&d.app).contains(" line 10\n"),
                "{}",
                ws_diff(&d.app)
            );

            // Previous/Next File step through the stream with wrap-around.
            let selected =
                |app: &CtrlGitApp| app.compare_selected_file.as_ref().map(|f| f.path.clone());
            assert_eq!(selected(&d.app).as_deref(), Some("a.txt"));
            d.click_label("Next File (Alt+Down)");
            assert_eq!(selected(&d.app).as_deref(), Some("dir/ws.txt"));
            d.settle();
            d.click_label("Next File (Alt+Down)");
            assert_eq!(
                selected(&d.app).as_deref(),
                Some("a.txt"),
                "wraps around to the first file"
            );
            d.settle();
            d.click_label("Previous File (Alt+Up)");
            assert_eq!(
                selected(&d.app).as_deref(),
                Some("dir/ws.txt"),
                "wraps around to the last file"
            );

            // The whole file, read again for every file of the stream.
            d.click_label("Show Full File");
            assert!(!d.app.config.flow_diff_collapse_unchanged);
            wait_for_compare(&mut d);
            assert!(
                ws_diff(&d.app).contains(" line 10\n"),
                "{}",
                ws_diff(&d.app)
            );
            d.click_label("Show Changes Only");
            assert!(d.app.config.flow_diff_collapse_unchanged);
            wait_for_compare(&mut d);
            assert!(!ws_diff(&d.app).contains(" line 10\n"));

            // Whitespace changes at line ends hidden, then shown again.
            d.click_label("Show Leading/Trailing Whitespace Differences");
            assert!(d.app.config.diff_ignore_trim_whitespace);
            wait_for_compare(&mut d);
            assert!(
                !ws_diff(&d.app).contains("-  pad") && ws_diff(&d.app).contains("+line twenty"),
                "{}",
                ws_diff(&d.app)
            );
            d.click_label("Show Leading/Trailing Whitespace Differences");
            assert!(!d.app.config.diff_ignore_trim_whitespace);
            wait_for_compare(&mut d);
            assert!(ws_diff(&d.app).contains("-  pad"));

            // The file list's context menus, as in the Files explorer.
            d.context_click_label("ws.txt");
            assert!(d.has("Copy File Path"), "{:?}", d.visible_labels());
            d.click_label("Go to Diff");
            assert_eq!(selected(&d.app).as_deref(), Some("dir/ws.txt"));
            d.context_click_label("dir");
            assert!(d.has("Copy Folder Path"), "{:?}", d.visible_labels());
            d.click_label("Collapse Folder");
            assert!(d.app.compare_closed_folders.contains("dir"));
            assert!(
                d.widget_matches("ws.txt").is_empty(),
                "{:?}",
                d.visible_labels()
            );
            d.context_click_label("dir");
            d.click_label("Expand Folder");
            assert!(!d.app.compare_closed_folders.contains("dir"));

            // Every folder at once, from the list's header.
            d.click_label("Collapse All Folders");
            assert!(d.app.compare_closed_folders.contains("dir"));
            assert!(
                d.widget_matches("ws.txt").is_empty(),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Expand All Folders");
            assert!(d.app.compare_closed_folders.is_empty());
            assert!(d.has("ws.txt"));
        },
    );
}

/// Scrolled into a diff longer than the view, the file's header stays pinned at the top of
/// the stream, so the file being read is always named; it still collapses the file, which then
/// comes to the top of the view.
#[test]
fn e2e_compare_pins_the_header_of_the_file_scrolled_through() {
    run_isolated(
        "e2e_compare_pins_the_header_of_the_file_scrolled_through",
        |area| {
            let repo = fixture_repo(area);
            let lines = |tag: &str| -> String {
                (0..400).map(|l| format!("line {l:04} {tag}\n")).collect()
            };
            fs::write(repo.join("long.txt"), lines("old")).expect("write long.txt");
            fs::write(repo.join("zz.txt"), "zz\n").expect("write zz.txt");
            git(&repo, &["add", "long.txt", "zz.txt"]);
            git(&repo, &["commit", "-qm", "long"]);
            fs::write(repo.join("long.txt"), lines("new")).expect("edit long.txt");
            fs::write(repo.join("zz.txt"), "zz changed\n").expect("edit zz.txt");
            git(&repo, &["add", "long.txt", "zz.txt"]);
            git(&repo, &["commit", "-qm", "long edits"]);

            let mut d = Driver::open(&repo);
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            open_compare(&mut d);
            let long = d.app.compare_index["long.txt"];
            assert_eq!(
                d.app.compare_stream.pinned, None,
                "at the top, the header is in its place"
            );

            let ruler = d
                .app
                .compare_stream
                .ruler_rect
                .expect("the stream was drawn");
            d.step(vec![Event::PointerMoved(pos2(
                ruler.left() - 200.0,
                ruler.center().y,
            ))]);
            d.step(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -1500.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }]);
            d.settle_until_still();
            assert!(
                d.app.compare_stream.offset > 1000.0,
                "{}",
                d.app.compare_stream.offset
            );
            assert_eq!(d.app.compare_stream.pinned, Some(long));
            let name = d
                .texts
                .iter()
                .rev()
                .find(|t| t.text == "long.txt" && t.center.x < ruler.left())
                .expect("the file's name is drawn");
            assert!(
                (name.center.y - (ruler.top() + 14.0)).abs() < 4.0,
                "pinned to the top of the stream: {:?} in {ruler:?}",
                name.center
            );

            // A click on the pinned header collapses the file and brings it to the top.
            d.click(pos2(ruler.left() - 300.0, ruler.top() + 14.0));
            d.settle_until_still();
            assert!(d.app.compare_collapsed_files.contains("long.txt"));
            assert_eq!(d.app.compare_stream.pinned, None);
            assert!(
                d.app.compare_stream.offset < 1.0,
                "{}",
                d.app.compare_stream.offset
            );
        },
    );
}

/// Side by side, the Compare stream scrolls its diffs sideways from one slide bar fixed under
/// the view, as unified does, instead of a bar at the end of each file: in the middle of a
/// file taller than the view, its long lines can still be read.
#[test]
fn e2e_compare_side_by_side_scrolls_sideways_from_a_bar_under_the_view() {
    run_isolated(
        "e2e_compare_side_by_side_scrolls_sideways_from_a_bar_under_the_view",
        |area| {
            let repo = fixture_repo(area);
            let wide = |edited: bool| -> String {
                (0..300)
                    .map(|l| {
                        let tail = if edited && l % 3 == 0 {
                            format!(" CHANGED {}", "y".repeat(120))
                        } else {
                            String::new()
                        };
                        format!(
                            "line {l:04} {}{tail}\n",
                            "long text ".repeat(if l % 7 == 0 { 30 } else { 1 })
                        )
                    })
                    .collect()
            };
            fs::write(repo.join("wide.txt"), wide(false)).expect("write wide.txt");
            git(&repo, &["add", "wide.txt"]);
            git(&repo, &["commit", "-qm", "wide"]);
            fs::write(repo.join("wide.txt"), wide(true)).expect("edit wide.txt");
            // Only wide.txt: the fixture's edit of dir/b.txt stays in the working tree.
            git(&repo, &["add", "wide.txt"]);
            git(&repo, &["commit", "-qm", "wide edits"]);

            let mut d = Driver::open(&repo);
            d.app.config.diff_style = diff_style_of(DiffMode::SideBySide).into();
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            d.click_label("Compare");
            d.run_until("the wide diff", |app| {
                !app.compare_files_loading && app.compare_diff_cache.contains_key("wide.txt")
            });
            d.settle();
            assert_eq!(d.app.inspector_state.diff_mode, DiffMode::SideBySide);
            assert!(!d.has("line 0299"), "the file goes on below the view");
            assert!(
                d.app.compare_stream.split_x.max > 0.0,
                "the long lines are wider than the sides"
            );
            let bar = d
                .app
                .compare_stream
                .slide_rect
                .expect("a slide bar under the view");
            assert!(
                bar.bottom() <= d.viewport.y && bar.width() > 200.0,
                "{bar:?}"
            );

            d.drag(
                pos2(bar.left() + 10.0, bar.center().y),
                pos2(bar.center().x, bar.center().y),
            );
            let dragged = d.app.compare_stream.split_x.offset;
            assert!(dragged > 0.0, "the bar scrolls the sides");
            assert!(d.app.compare_stream.split_x.offset <= d.app.compare_stream.split_x.max);

            // The wheel sideways, over the diff, scrolls them back.
            let over = pos2(bar.center().x, bar.top() - 100.0);
            d.step(vec![Event::PointerMoved(over)]);
            d.step(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(dragged + 50.0, 0.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }]);
            d.settle();
            assert!(
                d.app.compare_stream.split_x.offset < dragged,
                "{}",
                d.app.compare_stream.split_x.offset
            );

            // Unified keeps its own bar, over the whole stream.
            d.app.config.diff_style = diff_style_of(DiffMode::Unified).into();
            d.settle();
            assert_eq!(d.app.inspector_state.diff_mode, DiffMode::Unified);
            assert!(d.app.compare_stream.slide_rect.is_some());
        },
    );
}

/// The Compare stream has the diff view's overview ruler (the changes of the files drawn, a
/// click scrolls there) and its word wrap.
#[test]
fn e2e_compare_has_the_overview_ruler_and_word_wrap_of_the_diff_view() {
    run_isolated(
        "e2e_compare_has_the_overview_ruler_and_word_wrap_of_the_diff_view",
        |area| {
            let repo = fixture_repo(area);
            for i in 0..30 {
                let lines: String = (0..30).map(|l| format!("line {l} of file {i}\n")).collect();
                fs::write(repo.join(format!("f_{i:02}.txt")), lines).expect("write file");
            }
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "files"]);
            for i in 0..30 {
                let mut lines: String =
                    (0..30).map(|l| format!("line {l} of file {i}\n")).collect();
                lines = lines.replace(
                    &format!("line 3 of file {i}\n"),
                    &format!("{} end {i}\n", "word ".repeat(80)),
                );
                fs::write(repo.join(format!("f_{i:02}.txt")), lines).expect("edit file");
            }
            git(&repo, &["commit", "-qam", "edits"]);
            fs::write(repo.join("a.txt"), "edited\n").expect("edit a.txt");
            let mut d = Driver::open(&repo);
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            d.click_label("Compare");
            d.run_until("the first diffs", |app| {
                !app.compare_files_loading
                    && app.compare_diff_pending.is_empty()
                    && !app.compare_diff_cache.is_empty()
            });
            d.settle();
            let drawn = |d: &Driver| d.app.compare_stream.shown.clone();
            assert!(drawn(&d).start == 0, "the stream starts at the top");
            let marks = d.app.compare_stream.ruler_marks(|_| false).len();
            assert!(marks > 0, "the changes of the files drawn are on the ruler");

            // A click low on the ruler scrolls there, as in the diff view.
            let ruler = d.app.compare_stream.ruler_rect.expect("the ruler is drawn");
            assert!(ruler.width() > 10.0 && ruler.height() > 100.0, "{ruler:?}");
            d.click(pos2(ruler.center().x, ruler.bottom() - 10.0));
            d.settle();
            d.settle();
            assert!(drawn(&d).start > 10, "scrolled down to {:?}", drawn(&d));
            // The files scrolled to are read in the background, slower on Windows runners.
            d.run_until("the diffs scrolled to", |app| {
                app.compare_diff_pending.is_empty()
            });
            d.settle_until_still();

            // Word wrap: the long line takes several rows instead of one.
            let long_rows = |d: &Driver| {
                d.texts
                    .iter()
                    .filter(|t| t.text.contains("word word"))
                    .count()
            };
            let unwrapped = long_rows(&d);
            assert!(unwrapped > 0);
            d.click_label("Word Wrap (Alt+Z)");
            assert!(d.app.config.diff_word_wrap);
            d.settle();
            d.settle();
            assert!(
                long_rows(&d) > unwrapped,
                "wrapped: {} rows, unwrapped {unwrapped}",
                long_rows(&d)
            );
        },
    );
}

/// A comparison of many files reads only the diffs in view, jumps to a file far down the list,
/// and frees its diffs when the tab is left.
#[test]
fn e2e_compare_of_many_files_reads_what_is_in_view() {
    run_isolated("e2e_compare_of_many_files_reads_what_is_in_view", |area| {
        let repo = fixture_repo(area);
        for i in 0..300 {
            let lines: String = (0..40)
                .map(|l| {
                    format!(
                        "line {l} of file {i}
"
                    )
                })
                .collect();
            fs::write(repo.join(format!("many_{i:03}.txt")), lines).expect("write many file");
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "many files"]);
        fs::write(
            repo.join("a.txt"),
            "edited
",
        )
        .expect("edit a.txt");
        let mut d = Driver::open(&repo);
        d.app.compare_base = "HEAD~1".into();
        d.app.compare_target = "HEAD".into();
        d.click_label("Compare");
        d.run_until("the first diffs", |app| {
            !app.compare_files_loading
                && app.compare_files.len() == 301
                && app.compare_diff_pending.is_empty()
                && !app.compare_diff_cache.is_empty()
        });
        assert!(
            d.app.compare_diff_cache.len() < 40,
            "only the files in view and a few ahead are read, not {}",
            d.app.compare_diff_cache.len()
        );

        d.click_label("Path View");
        d.click_label("Filter files...");
        d.type_text("many_299");
        d.click_label("many_299.txt");
        d.run_until("the diff of the file jumped to", |app| {
            app.compare_diff_cache.contains_key("many_299.txt")
        });
        d.settle();
        let last = d.app.compare_index["many_299.txt"];
        assert!(
            d.app.compare_stream.shown.contains(&last),
            "the file jumped to is in view"
        );
        assert!(d.has("line 0 of file 299"), "its diff is drawn");

        d.click_label("Graph");
        d.settle();
        assert!(
            d.app.compare_diff_cache.is_empty(),
            "leaving the tab frees the diffs"
        );

        d.click_label("Compare");
        d.run_until("the diffs in view again", |app| {
            app.compare_diff_cache.contains_key("many_299.txt")
        });
        assert_eq!(d.app.compare_files.len(), 301, "the comparison is kept");
    });
}

#[test]
fn e2e_blame_loads_in_the_background() {
    run_isolated("e2e_blame_loads_in_the_background", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        d.app.editor_blame_active = true;
        d.app.open_editor_file("a.txt".into());
        assert!(
            d.app.editor_blame_result.is_none(),
            "git blame must not run on the UI thread"
        );
        d.run_until("the blame of a.txt", |app| {
            app.editor_blame_result.is_some()
        });
        let blame = d.app.editor_blame_result.as_ref().expect("blame");
        assert_eq!(blame.lines.len(), 2);
        assert!(d.app.editor_blame_active);
    });
}

#[test]
fn e2e_multi_commit_selection_reads_files_in_the_background() {
    run_isolated(
        "e2e_multi_commit_selection_reads_files_in_the_background",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            d.run_until("the history", |app| {
                app.repo_state.as_ref().is_some_and(|repo| {
                    repo.rows
                        .iter()
                        .filter(|row| row.hash != "WORKTREE")
                        .count()
                        >= 2
                })
            });
            let hashes: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .iter()
                .filter(|row| row.hash != "WORKTREE")
                .map(|row| row.hash.clone())
                .collect();
            d.app.selected_hashes = hashes.iter().cloned().collect();
            d.app.update_commit_selection_details();
            assert!(
                d.app
                    .multi_commit_detail
                    .as_ref()
                    .is_some_and(|md| md.loading),
                "git diff must not run on the UI thread"
            );
            d.run_until("the files of the selection", |app| {
                app.multi_commit_detail
                    .as_ref()
                    .is_some_and(|md| !md.loading)
            });
            let md = d
                .app
                .multi_commit_detail
                .as_ref()
                .expect("multi-commit detail");
            assert_eq!(md.count, 2);
            assert!(md.pair, "two commits are compared with each other");
            let mut paths: Vec<&str> = md.files.iter().map(|f| f.path.as_str()).collect();
            paths.sort_unstable();
            // From the older commit itself: what it added is not a change.
            assert_eq!(paths, ["a.txt", "dir/c.txt"]);

            git(Path::new(&d.app.repo_root), &["commit", "-qam", "third"]);
            d.app.refresh_state();
            d.run_until("the third commit", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.rows.iter().any(|row| row.subject == "third"))
            });
            let hashes: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .filter(|row| row.hash != "WORKTREE")
                .map(|row| row.hash.clone())
                .collect();
            assert_eq!(hashes.len(), 3);
            d.app.selected_hashes = hashes.into_iter().collect();
            d.app.update_commit_selection_details();
            d.run_until("the files of the selection", |app| {
                app.multi_commit_detail
                    .as_ref()
                    .is_some_and(|md| !md.loading)
            });
            let md = d
                .app
                .multi_commit_detail
                .as_ref()
                .expect("multi-commit detail");
            assert!(!md.pair);
            let mut paths: Vec<&str> = md.files.iter().map(|f| f.path.as_str()).collect();
            paths.sort_unstable();
            // The selection reaches the root commit: everything it added counts too.
            assert_eq!(paths, ["a.txt", "dir/b.txt", "dir/c.txt"]);
        },
    );
}

#[test]
fn e2e_shift_click_starts_from_the_commit_clicked_after_new_commits_arrive() {
    run_isolated(
        "e2e_shift_click_starts_from_the_commit_clicked_after_new_commits_arrive",
        |area| {
            // The range started from a row number: a commit added on top moved it to another
            // commit (docs/CODE_REVIEW_2026-11.md, 5.6).
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let base = d.target("base").expect("the root commit");
            d.click(base);
            fs::write(repo.join("late.txt"), "late\n").expect("write late.txt");
            git(&repo, &["add", "late.txt"]);
            git(&repo, &["commit", "-qm", "late commit"]);
            d.app.refresh_state();
            d.run_until("the new commit", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.iter().any(|row| row.subject == "late commit"))
            });
            d.settle_until_still();
            let second = d.target("second").expect("the second commit");
            d.shift_click(second);
            let picked: HashSet<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .filter(|row| d.app.selected_hashes.contains(&row.hash))
                .map(|row| row.subject.clone())
                .collect();
            assert_eq!(
                picked,
                ["second", "base"].iter().map(|s| s.to_string()).collect()
            );
        },
    );
}

#[test]
fn e2e_shift_click_selects_the_history_and_ctrl_click_compares_any_two_commits() {
    run_isolated(
        "e2e_shift_click_selects_the_history_and_ctrl_click_compares_any_two_commits",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "-b", "feature", "HEAD~1"]);
            fs::write(repo.join("f.txt"), "feature\n").expect("write f.txt");
            git(&repo, &["add", "f.txt"]);
            git(&repo, &["commit", "-qm", "feature one"]);
            git(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "feature two"],
            );
            git(&repo, &["checkout", "-q", "main"]);
            let mut d = Driver::open(&repo);
            d.run_until("the history", |app| {
                app.repo_state.as_ref().is_some_and(|repo| {
                    repo.rows
                        .iter()
                        .filter(|row| row.hash != "WORKTREE")
                        .count()
                        == 4
                })
            });
            let rows: Vec<(String, String, Vec<String>)> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .filter(|row| row.hash != "WORKTREE")
                .map(|row| (row.subject.clone(), row.hash.clone(), row.parents.clone()))
                .collect();
            let hash = |subject: &str| rows.iter().find(|r| r.0 == subject).unwrap().1.clone();
            // The newest commit and the root, with the other branch's commits drawn somewhere
            // in between: only the newest one's history is selected.
            let top = rows[0].0.clone();
            let history: HashSet<String> = if top == "feature two" {
                ["feature two", "feature one", "base"]
                    .iter()
                    .map(|s| hash(s))
                    .collect()
            } else {
                ["second", "base"].iter().map(|s| hash(s)).collect()
            };
            let top_pos = d.target(&top).expect("the newest commit");
            d.click(top_pos);
            let base_pos = d.target("base").expect("the root commit");
            d.shift_click(base_pos);
            assert_eq!(d.app.selected_hashes, history);
            d.run_until("the files of the range", |app| {
                app.multi_commit_detail
                    .as_ref()
                    .is_some_and(|md| !md.loading)
            });
            assert_eq!(
                d.app.multi_commit_detail.as_ref().unwrap().pair,
                history.len() == 2
            );

            // Ctrl+click compares the first commit with any other, on whatever branch.
            let second_pos = d.target("second").expect("the main commit");
            d.click(second_pos);
            let feature_pos = d.target("feature one").expect("the feature commit");
            d.ctrl_click(feature_pos);
            assert_eq!(
                d.app.selected_hashes,
                [hash("second"), hash("feature one")].into_iter().collect()
            );
            d.run_until("the files of the comparison", |app| {
                app.multi_commit_detail
                    .as_ref()
                    .is_some_and(|md| !md.loading)
            });
            let md = d.app.multi_commit_detail.as_ref().unwrap();
            assert!(md.pair);
            let older = rows.iter().position(|r| r.0 == "second").unwrap()
                > rows.iter().position(|r| r.0 == "feature one").unwrap();
            let (from, to) = if older {
                (hash("second"), hash("feature one"))
            } else {
                (hash("feature one"), hash("second"))
            };
            assert_eq!(
                (md.base.clone(), md.target.clone()),
                (from, to),
                "from the older to the newer"
            );
            let mut paths: Vec<&str> = md.files.iter().map(|f| f.path.as_str()).collect();
            paths.sort_unstable();
            // `git diff second "feature one"`: the feature adds f.txt and lacks second's changes.
            assert_eq!(paths, ["a.txt", "dir/c.txt", "f.txt"]);
        },
    );
}

#[test]
fn e2e_diff_style_setting_applies_now_and_after_a_restart() {
    run_isolated(
        "e2e_diff_style_setting_applies_now_and_after_a_restart",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert_eq!(d.app.inspector_state.diff_mode, DiffMode::Unified);

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Diff & Blame");
            d.click_label("Side-by-Side (Split)");
            assert_eq!(d.app.config.diff_style, "side-by-side");
            d.settle();
            assert_eq!(d.app.inspector_state.diff_mode, DiffMode::SideBySide);

            // A restart reads the saved file.
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.diff_style, "side-by-side");
            let mut restarted = Driver::open_with_config(&repo, saved);
            restarted.settle();
            assert_eq!(
                restarted.app.inspector_state.diff_mode,
                DiffMode::SideBySide
            );

            // The diff toolbar's toggle is the same setting.
            restarted.app.set_diff_mode(DiffMode::Unified);
            assert_eq!(ctrlgit_core::config::load_config().diff_style, "unified");
        },
    );
}

#[test]
fn e2e_dragged_sidebar_width_is_saved() {
    run_isolated("e2e_dragged_sidebar_width_is_saved", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let before = d.app.config.sidebar_width;
        let y = VIEWPORT.y / 2.0;
        d.drag(Pos2::new(before, y), Pos2::new(before + 60.0, y));
        let after = d.app.config.sidebar_width;
        assert!(
            after > before + 30.0,
            "the drag widened the sidebar: {before} -> {after}"
        );
        assert_eq!(ctrlgit_core::config::load_config().sidebar_width, after);

        // Anything not saved yet is saved on the way out.
        d.app.config.inspector_width = 512.0;
        eframe::App::on_exit(&mut d.app);
        assert_eq!(ctrlgit_core::config::load_config().inspector_width, 512.0);
    });
}

#[test]
fn e2e_blame_settings_hide_and_reread_blame() {
    run_isolated("e2e_blame_settings_hide_and_reread_blame", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        d.app.editor_blame_active = true;
        d.app.open_editor_file("a.txt".into());
        d.run_until("the blame of a.txt", |app| {
            app.editor_blame_result.is_some()
        });

        // -w -M changed: the blame is read again.
        d.app.config.blame_ignore_whitespace_and_moves = true;
        d.settle();
        assert!(d.app.editor_blame_active);
        d.run_until("the blame read again", |app| {
            app.editor_blame_result.is_some()
        });

        // Blame turned off: the blame closes and its button is gone.
        d.app.config.blame_enabled = false;
        d.settle();
        assert!(!d.app.editor_blame_active);
        assert!(d.app.editor_blame_result.is_none());
        assert!(!d.has("Toggle Git Blame"));
    });
}

#[test]
fn e2e_diff_stays_where_it_is_scrolled_after_esc_and_staging() {
    run_isolated(
        "e2e_diff_stays_where_it_is_scrolled_after_esc_and_staging",
        |area| {
            let repo = fixture_repo(area);
            let body: String = (0..400).map(|n| format!("line {n}\n")).collect();
            fs::write(repo.join("long.txt"), &body).expect("write long.txt");
            git(&repo, &["add", "long.txt"]);
            git(&repo, &["commit", "-qm", "long"]);
            let edited: String = (0..400)
                .map(|n| {
                    if n % 40 == 0 {
                        format!("CHANGED {n}\n")
                    } else {
                        format!("line {n}\n")
                    }
                })
                .collect();
            fs::write(repo.join("long.txt"), edited).expect("edit long.txt");
            let mut d = Driver::open(&repo);
            let file = FileChange {
                status: "M".into(),
                path: "long.txt".into(),
                old_path: None,
            };
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.inspector_state.is_working_tree = true;
            d.app.request_file_diff(DiffSource::Unstaged, &file, true);
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| diff.contains("+CHANGED 360"))
            });
            d.settle();
            assert!(d.has("CHANGED 0"), "the first change is in view on open");
            d.click_label("Previous Change (Shift+F7)");
            d.settle();
            assert!(
                d.has("CHANGED 360") && !d.has("CHANGED 0"),
                "at the last change"
            );

            // A click places the caret; Esc drops it and the diff stays where it is.
            d.click_label("CHANGED 360");
            d.settle();
            assert!(
                d.app
                    .inspector_state
                    .diff_selection
                    .view
                    .selection
                    .is_some()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(
                d.app
                    .inspector_state
                    .diff_selection
                    .view
                    .selection
                    .is_none()
            );
            assert!(
                d.app.inspector_state.selected_file.is_some(),
                "the first Esc keeps the diff open"
            );
            assert!(
                d.has("CHANGED 360") && !d.has("CHANGED 0"),
                "Esc keeps the diff where it is"
            );

            // Staging the line under the caret reads the diff again, still at the same place.
            d.click_label("CHANGED 360");
            d.settle();
            d.context_click_label("CHANGED 360");
            d.click_label("Stage Selected Lines (1)");
            let index = repo.clone();
            d.run_until("the line to be staged", move |_| {
                git_stdout(&index, &["show", ":long.txt"]).contains("CHANGED 360")
            });
            d.run_until("the diff read again", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| !diff.contains("+CHANGED 360"))
            });
            d.settle();
            assert!(!d.has("CHANGED 0"), "staging keeps the diff where it is");

            // Closing the diff frees its layout.
            assert!(crate::inspector::diff_view::diff_layouts_kept(&d.ctx) > 0);
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(
                d.app.inspector_state.diff_content.is_none(),
                "Esc closed the diff"
            );
            assert_eq!(crate::inspector::diff_view::diff_layouts_kept(&d.ctx), 0);
        },
    );
}

#[test]
fn e2e_collapse_unchanged_off_shows_the_whole_file() {
    run_isolated("e2e_collapse_unchanged_off_shows_the_whole_file", |area| {
        let repo = fixture_repo(area);
        let body: String = (1..=40).map(|n| format!("line {n}\n")).collect();
        fs::write(repo.join("long.txt"), &body).expect("write long.txt");
        git(&repo, &["add", "long.txt"]);
        git(&repo, &["commit", "-qm", "long"]);
        fs::write(
            repo.join("long.txt"),
            body.replace("line 20\n", "line twenty\n")
                .replace("line 35\n", "line thirty-five\n"),
        )
        .expect("edit long.txt");
        let mut d = Driver::open(&repo);
        let file = FileChange {
            status: "M".into(),
            path: "long.txt".into(),
            old_path: None,
        };
        d.app.inspector_state.selected_file = Some(file.clone());
        d.app.inspector_state.is_working_tree = true;
        d.app.request_file_diff(DiffSource::Unstaged, &file, true);
        d.run_until("the collapsed diff", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| diff.contains("+line twenty"))
        });
        let collapsed = d.app.inspector_state.diff_content.clone().unwrap();
        assert!(
            !collapsed.contains(" line 1\n"),
            "5 lines of context only:\n{collapsed}"
        );

        d.app.config.flow_diff_collapse_unchanged = false;
        d.run_until("the whole file", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| diff.contains(" line 1\n"))
        });
        assert!(
            d.app
                .inspector_state
                .diff_content
                .as_deref()
                .unwrap()
                .contains(" line 40\n")
        );
        d.app.config.flow_diff_collapse_unchanged = true;
        d.run_until("the changes only", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| !diff.contains(" line 1\n"))
        });
        d.settle();

        // The diff header's button switches between the changes and the whole file, the first
        // change is focused automatically on open, and the arrows step through the changes
        // with wrap-around.
        d.click_label("Show Full File");
        assert!(!d.app.config.flow_diff_collapse_unchanged);
        d.run_until("the whole file from the button", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| diff.contains(" line 1\n"))
        });
        d.settle();
        assert_eq!(
            d.app.inspector_state.diff_selection.active_change,
            Some(0),
            "first diff is focused automatically on open"
        );
        d.click_label("Next Change (F7)");
        d.settle();
        assert_eq!(d.app.inspector_state.diff_selection.active_change, Some(1));
        d.click_label("Next Change (F7)");
        d.settle();
        assert_eq!(
            d.app.inspector_state.diff_selection.active_change,
            Some(0),
            "wraps around to the first change"
        );
        d.click_label("Previous Change (Shift+F7)");
        d.settle();
        assert_eq!(
            d.app.inspector_state.diff_selection.active_change,
            Some(1),
            "wraps around to the last change"
        );
        d.click_label("Show Changes Only");
        assert!(d.app.config.flow_diff_collapse_unchanged);
        d.run_until("the changes only again", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| !diff.contains(" line 1\n"))
        });
    });
}

#[test]
fn e2e_cherry_pick_without_prompt_applies_right_away() {
    run_isolated(
        "e2e_cherry_pick_without_prompt_applies_right_away",
        |area| {
            let repo = fixture_repo(area);
            // The working-tree edit comes along; the cherry-pick runs with --autostash.
            git(&repo, &["switch", "-q", "-c", "side", "HEAD~1"]);
            let mut d = Driver::open(&repo);
            let second = git_stdout(&repo, &["rev-parse", "main"]).trim().to_string();

            d.app.open_cherry_pick_editor(std::slice::from_ref(&second));
            assert!(d.app.rebase_editor.is_some(), "prompted by default");
            d.app.rebase_editor = None;

            d.app.config.cherry_pick_prompt_confirmation = false;
            d.app.open_cherry_pick_editor(std::slice::from_ref(&second));
            assert!(
                d.app.rebase_editor.is_none(),
                "no editor when the prompt is off"
            );
            d.run_until("the cherry-pick", |app| {
                !app.git_action_running() && app.local_jobs_pending == 0
            });
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).expect("read a.txt"),
                "one\ntwo\n"
            );
        },
    );
}

/// Runs git, which may fail on purpose (a merge stopping at a conflict): whether it succeeded.
fn git_output_ok(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("run git")
        .status
        .success()
}

fn git_stdout(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn e2e_changes_stage_all_then_unstage_all() {
    run_isolated("e2e_changes_stage_all_then_unstage_all", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        assert_eq!(d.app.active_tab, AppTab::Graph);

        d.click_label("Stage all");
        d.run_until("the working-tree change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty() && r.working.unstaged.is_empty())
        });
        assert_eq!(
            git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
            "dir/b.txt"
        );

        d.click_label("Unstage all");
        d.run_until("the staged change to be unstaged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.is_empty() && !r.working.unstaged.is_empty())
        });
        assert_eq!(
            git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
            ""
        );
    });
}

/// The Changes tree is rebuilt when other files take the place of the listed ones in equal
/// number: in another repository, or in the same one.
#[test]
fn e2e_changes_tree_follows_the_files_not_their_count() {
    run_isolated(
        "e2e_changes_tree_follows_the_files_not_their_count",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            fs::write(other.join("o.txt"), "other\n").expect("write o.txt");
            git(&other, &["add", "-A"]);
            git(&other, &["commit", "-qm", "other base"]);
            fs::write(other.join("o.txt"), "other changed\n").expect("edit o.txt");
            let other = canonical_path(&other).expect("canonicalize second repository");

            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("the first repository to load", |app| !app.is_refreshing);
            d.settle();
            assert!(d.app.inspector_state.tree_mode);
            assert!(d.has("b.txt"), "{:?}", d.visible_labels());

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository's change", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working
                        .unstaged
                        .iter()
                        .map(|f| f.path.as_str())
                        .eq(["o.txt"])
                })
            });
            d.settle();
            assert!(d.has("o.txt"), "{:?}", d.visible_labels());
            assert!(!d.has("b.txt"), "{:?}", d.visible_labels());

            fs::write(other.join("o.txt"), "other\n").expect("revert o.txt");
            fs::write(other.join("p.txt"), "pee\n").expect("write p.txt");
            d.app.refresh_incremental();
            d.run_until("the new change to replace the old one", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working
                        .unstaged
                        .iter()
                        .map(|f| f.path.as_str())
                        .eq(["p.txt"])
                })
            });
            d.settle();
            assert!(d.has("p.txt"), "{:?}", d.visible_labels());
            assert!(!d.has("o.txt"), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn e2e_changes_commit_staged_file() {
    run_isolated("e2e_changes_commit_staged_file", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.click_label("Stage all");
        d.run_until("the working-tree change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });

        d.click_label("Summary (Ctrl+Enter to commit)");
        d.type_text("Update dir/b.txt from E2E");
        d.click_label("Commit changes to 1 file");
        d.run_until("the commit to be created", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.is_empty() && r.working.unstaged.is_empty())
        });

        assert_eq!(
            git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
            "Update dir/b.txt from E2E"
        );
        assert_eq!(git_stdout(&repo, &["status", "--porcelain"]).trim(), "");
    });
}

#[test]
fn e2e_commit_box_controls_signoff_and_gpg_toggles() {
    run_isolated("e2e_commit_box_controls_signoff_and_gpg_toggles", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.click_label("Stage all");
        d.run_until("the working-tree change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });

        // Verify the checkboxes exist in the Commit Box
        assert!(d.has("Sign-off"));
        assert!(d.has("GPG Sign"));

        // Enable sign-off
        d.app.inspector_state.signoff = true;
        d.settle();

        d.click_label("Summary (Ctrl+Enter to commit)");
        d.type_text("feat: signed off commit");
        d.click_label("Commit changes to 1 file");
        d.run_until("the commit to be created", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.is_empty() && r.working.unstaged.is_empty())
        });

        let full_msg = git_stdout(&repo, &["log", "-1", "--format=%B"]);
        assert!(full_msg.contains("feat: signed off commit"));
        assert!(full_msg.contains("Signed-off-by:"));
        assert!(
            d.app.inspector_state.signoff,
            "sign-off setting remains active"
        );
    });
}

/// A repository whose own settings run commands is not read before the user trusts it: git
/// would run them on the first `git status`. Trusting it opens it and is remembered.
#[test]
fn e2e_a_repository_that_runs_commands_opens_only_once_trusted() {
    run_isolated(
        "e2e_a_repository_that_runs_commands_opens_only_once_trusted",
        |area| {
            let repo = fixture_repo(area);
            let marker = area.join("filter-ran");
            fs::write(repo.join(".gitattributes"), "*.txt filter=evil\n").expect("attributes");
            let clean = format!("touch '{}'; cat", marker.display());
            git(&repo, &["config", "filter.evil.clean", &clean]);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("other repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&other, &["commit", "-q", "--allow-empty", "-m", "x"]);
            // Driver::open waits for a change in the working tree.
            fs::write(other.join("new.txt"), "new\n").expect("untracked file");
            let other = canonical_path(&other).expect("canonical");
            let mut d = Driver::open(&other);

            d.app.open_repository(repo.display().to_string());
            d.settle();
            assert!(
                matches!(&d.app.prompt_modal, Some(PromptModal::TrustRepository { commands, .. })
                if commands.iter().any(|c| c.source == "filter.evil.clean")),
                "{:?}",
                d.app.prompt_modal.is_some()
            );
            assert_eq!(
                d.app.repo_root,
                other.display().to_string(),
                "the open repository stays"
            );
            assert!(d.has("Trust This Repository?"), "{:?}", d.visible_labels());

            d.click_label("Don't Open");
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(d.app.repo_root, other.display().to_string());
            assert!(
                !marker.exists(),
                "the filter ran before the repository was trusted"
            );
            assert!(d.app.config.trusted_repositories.is_empty());

            d.app.open_repository(repo.display().to_string());
            d.settle();
            d.click_label("Trust and Open");
            d.run_until("the trusted repository to load", |app| {
                app.repo_root == repo.display().to_string() && app.repo_state.is_some()
            });
            assert_eq!(d.app.config.trusted_repositories.len(), 1);
            assert!(
                d.app.trust_needed(&repo.display().to_string()).is_none(),
                "trusted once, not asked again"
            );

            // Settings list it, and can forget it.
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Git & Identity");
            assert!(d.has("Trusted Repositories"), "{:?}", d.visible_labels());
            d.click_label("Forget");
            assert!(d.app.config.trusted_repositories.is_empty());
            assert!(
                d.app.trust_needed(&repo.display().to_string()).is_some(),
                "asked again"
            );
        },
    );
}

/// At startup too: the repository to reopen waits for the user's answer, and nothing of it is
/// read meanwhile.
#[test]
fn e2e_at_startup_a_repository_that_runs_commands_waits_to_be_trusted() {
    run_isolated(
        "e2e_at_startup_a_repository_that_runs_commands_waits_to_be_trusted",
        |area| {
            let repo = fixture_repo(area);
            let hook = repo.join(".git/hooks/post-index-change");
            fs::write(
                &hook,
                format!("#!/bin/sh\ntouch '{}'\n", area.join("hook-ran").display()),
            )
            .expect("write hook");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("executable");
            }
            let ctx = egui::Context::default();
            let app = CtrlGitApp::from_context(&ctx, Some(repo.clone()), CtrlGitConfig::default());
            assert!(app.repo_root.is_empty(), "not opened: {}", app.repo_root);
            assert!(app.open_repo_tabs.is_empty());
            assert!(matches!(
                &app.prompt_modal,
                Some(PromptModal::TrustRepository { commands, .. })
                    if commands.iter().any(|c| c.source == "hook post-index-change")
            ));
        },
    );
}

#[test]
fn e2e_a_refused_commit_keeps_its_message() {
    run_isolated("e2e_a_refused_commit_keeps_its_message", |area| {
        // The message box empties on click; a commit-msg hook that rejects the commit used to
        // lose what was typed.
        let repo = fixture_repo(area);
        let hook = repo.join(".git/hooks/commit-msg");
        fs::write(
            &hook,
            "#!/bin/sh\necho 'subject must reference a ticket' >&2\nexit 1\n",
        )
        .expect("write hook");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&hook, fs::Permissions::from_mode(0o755))
                .expect("make hook executable");
        }
        let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
        let mut d = Driver::open_trusted(&repo);
        d.click_label("Changes");
        d.click_label("Stage all");
        d.run_until("the change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });
        d.click_label("Summary (Ctrl+Enter to commit)");
        d.type_text("Update b");
        d.click_label("Commit changes to 1 file");
        d.run_until("the commit to be refused", |app| {
            app.local_jobs_pending == 0 && !app.inspector_state.commit_message.is_empty()
        });
        assert_eq!(d.app.inspector_state.commit_message, "Update b");
        assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);
    });
}

#[test]
fn e2e_amend_starts_from_the_last_message_and_warns_when_pushed() {
    run_isolated(
        "e2e_amend_starts_from_the_last_message_and_warns_when_pushed",
        |area| {
            // Amend used to start from an empty box, and whatever was typed replaced the message.
            let repo = fixture_repo(area);
            git(
                &repo,
                &["commit", "-q", "--amend", "-m", "second\n\nWhy it changed"],
            );
            git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
            let warning = "The last commit is already pushed: amending it will need a force push.";
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.click_label("Amend");
            d.settle();
            assert_eq!(d.app.inspector_state.commit_message, "second");
            assert_eq!(d.app.inspector_state.commit_description, "Why it changed");
            assert!(d.has(warning), "no warning that the commit is pushed");

            d.click_label("Amend");
            d.settle();
            assert_eq!(d.app.inspector_state.commit_message, "");
            assert_eq!(d.app.inspector_state.commit_description, "");
            assert!(!d.has(warning));
        },
    );
}

#[test]
fn e2e_toolbar_stash_then_pop_restores_the_change() {
    run_isolated("e2e_toolbar_stash_then_pop_restores_the_change", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);

        d.click_label("Stash");
        d.run_until("the working tree to be stashed", |app| {
            app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
        });
        assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);

        d.click_label("Pop");
        d.run_until("the stash to be popped", |app| {
            app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
        });
        assert_eq!(git_stdout(&repo, &["stash", "list"]).trim(), "");
        assert_eq!(
            fs::read_to_string(repo.join("dir/b.txt")).expect("read restored file"),
            "bee changed\n"
        );
    });
}

#[test]
fn e2e_toolbar_branch_prompt_creates_and_checks_out_a_branch() {
    run_isolated(
        "e2e_toolbar_branch_prompt_creates_and_checks_out_a_branch",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.click_label("Branch");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::CreateBranch { .. })
            ));

            d.type_text("feature-e2e");
            d.click_label("Create & Checkout");
            d.run_until("the branch to be created", |app| {
                app.prompt_modal.is_none()
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref())
                        == Some("feature-e2e")
            });
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "feature-e2e"
            );
        },
    );
}

#[test]
fn e2e_graph_selects_a_commit_row() {
    run_isolated("e2e_graph_selects_a_commit_row", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();

        d.click_label("second");
        d.run_until("the commit detail to load", |app| {
            app.commit_detail
                .as_ref()
                .is_some_and(|detail| detail.hash == head)
        });
        assert!(d.app.selected_hashes.contains(&head));
    });
}

#[test]
fn e2e_open_repository_uses_the_system_folder_dialog() {
    run_isolated(
        "e2e_open_repository_uses_the_system_folder_dialog",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            let before = crate::dialog::DIALOGS_REQUESTED.with(|count| count.get());

            d.key(Key::O, Modifiers::CTRL);
            assert_eq!(
                crate::dialog::DIALOGS_REQUESTED.with(|count| count.get()),
                before + 1,
                "Ctrl+O opens the system folder dialog, not a browser of CtrlGit's own"
            );
            assert!(!d.app.clone_repo_modal.is_open);
        },
    );
}

#[test]
fn e2e_a_picked_folder_outside_any_repository_is_reported() {
    run_isolated(
        "e2e_a_picked_folder_outside_any_repository_is_reported",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let plain = area.join("not-a-repository");
            std::fs::create_dir_all(&plain).expect("create plain folder");

            d.app
                .folder_pick_tx
                .send(plain.clone())
                .expect("send picked folder");
            d.run_until("the status about the plain folder", |app| {
                app.status_message
                    .as_ref()
                    .is_some_and(|(status, _)| status.ends_with("is not a Git repository"))
            });
        },
    );
}

#[test]
fn e2e_sidebar_checks_out_a_branch_from_its_context_menu() {
    run_isolated(
        "e2e_sidebar_checks_out_a_branch_from_its_context_menu",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "topic"]);
            let mut d = Driver::open(&repo);

            d.context_click_label("Local branch topic");
            d.click_label("✓ Checkout Branch");
            d.run_until("the branch checkout to finish", |app| {
                app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("topic")
            });
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "topic"
            );
        },
    );
}

#[test]
fn e2e_sidebar_deletes_a_merged_branch_from_its_context_menu() {
    run_isolated(
        "e2e_sidebar_deletes_a_merged_branch_from_its_context_menu",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "old"]);
            let mut d = Driver::open(&repo);

            d.context_click_label("Local branch old");
            d.click_label("🗑 Delete Branch");
            d.run_until("the branch to disappear from the sidebar state", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branches.iter().all(|b| b.name != "old"))
            });
            assert!(!git_stdout(&repo, &["branch", "--list", "old"]).contains("old"));
        },
    );
}

#[test]
fn e2e_a_worktree_is_added_next_to_the_repository_from_a_branch() {
    run_isolated(
        "e2e_a_worktree_is_added_next_to_the_repository_from_a_branch",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "topic"]);
            let name = repo.file_name().unwrap().to_string_lossy().into_owned();
            let trees = repo.parent().unwrap().join(format!("{name}.worktrees"));
            let mut d = Driver::open(&repo);

            // An existing branch, checked out as itself in <repo>.worktrees/<branch>.
            d.context_click_label("Local branch topic");
            d.click_label("Create Worktree...");
            assert!(
                matches!(&d.app.prompt_modal, Some(PromptModal::AddWorktree(form)) if form.reference == "topic")
            );
            d.click_label("Create Worktree");
            d.run_until("the worktree to be listed", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.worktrees.len() == 2)
            });
            assert_eq!(
                git_stdout(&trees.join("topic"), &["symbolic-ref", "HEAD"]).trim(),
                "refs/heads/topic"
            );

            // Checked out there now: refused before git runs, until a new branch is named.
            d.context_click_label("Local branch topic");
            d.click_label("Create Worktree...");
            d.settle();
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.contains("'topic' is already checked out in"))
            );
            d.click_label("Create Worktree");
            assert!(
                d.app.prompt_modal.is_some(),
                "a refused worktree keeps the dialog open"
            );
            d.click_label("empty: check out the reference itself");
            d.type_text("feature/e2e");
            d.click_label("Create Worktree");
            d.run_until("the second worktree", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.worktrees.len() == 3)
            });
            let feature = trees.join("feature-e2e");
            assert_eq!(
                git_stdout(&feature, &["symbolic-ref", "HEAD"]).trim(),
                "refs/heads/feature/e2e"
            );
            assert_eq!(
                head_hash(&feature),
                head_hash(&repo),
                "topic starts at main's commit"
            );
        },
    );
}

#[test]
fn e2e_force_removing_a_worktree_asks_first() {
    run_isolated("e2e_force_removing_a_worktree_asks_first", |area| {
        // `git worktree remove --force` deletes what is not committed there; it ran at the first
        // click (docs/CODE_REVIEW_2026-11.md, 5.3).
        let repo = fixture_repo(area);
        let side = repo.parent().unwrap().join("side-tree");
        git(
            &repo,
            &["worktree", "add", "-q", "--detach", side.to_str().unwrap()],
        );
        fs::write(side.join("work.txt"), "not committed\n").expect("write work.txt");
        let mut d = Driver::open(&repo);
        d.run_until("the worktree to be listed", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.worktrees.len() == 2)
        });
        d.settle_until_still();
        d.context_click_label("side-tree");
        d.click_label("⚠ Force Remove Worktree");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::DestructiveConfirm {
                action: DestructiveAction::ForceRemoveWorktree { .. }
            })
        ));
        d.click_label("Cancel");
        d.settle();
        assert!(side.join("work.txt").exists());

        d.context_click_label("side-tree");
        d.click_label("⚠ Force Remove Worktree");
        d.click_label("Force remove worktree");
        d.run_until("the worktree to be removed", |app| {
            app.local_jobs_pending == 0
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.worktrees.len() == 1)
        });
        assert!(!side.exists());
    });
}

fn head_hash(repo: &Path) -> String {
    git_stdout(repo, &["rev-parse", "HEAD"]).trim().to_string()
}

#[test]
fn e2e_graph_context_menu_creates_a_branch_at_a_commit() {
    run_isolated(
        "e2e_graph_context_menu_creates_a_branch_at_a_commit",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);

            d.context_click_label("base");
            d.click_label("+ Create Branch Here...");
            d.type_text("from-base");
            d.click_label("Create & Checkout");
            d.run_until("the branch to be created at the commit", |app| {
                app.prompt_modal.is_none()
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref())
                        == Some("from-base")
            });
            assert_eq!(git_stdout(&repo, &["rev-parse", "from-base"]).trim(), base);
        },
    );
}

#[test]
fn e2e_graph_soft_reset_moves_the_branch_and_keeps_changes_staged() {
    run_isolated(
        "e2e_graph_soft_reset_moves_the_branch_and_keeps_changes_staged",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);

            d.context_click_label("base");
            d.click_label("Reset current branch to this...");
            d.click_label("Soft (keep staged changes)");
            d.run_until("the reset changes to show as staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.len() == 2)
            });
            assert_eq!(head_hash(&repo), base);
            let staged = git_stdout(&repo, &["diff", "--cached", "--name-only"]);
            assert!(
                staged.lines().any(|l| l == "a.txt") && staged.lines().any(|l| l == "dir/c.txt")
            );
        },
    );
}

#[test]
fn e2e_sidebar_stash_with_message_saves_a_named_stash() {
    run_isolated(
        "e2e_sidebar_stash_with_message_saves_a_named_stash",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.click_label("Stash changes...");
            d.type_text("e2e named stash");
            d.click_label("Save Stash");
            d.run_until("the stash to be saved", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert!(git_stdout(&repo, &["stash", "list"]).contains("e2e named stash"));
        },
    );
}

#[test]
fn e2e_changes_discard_restores_the_working_tree() {
    run_isolated("e2e_changes_discard_restores_the_working_tree", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");

        d.click_label("Discard");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::DestructiveConfirm { .. })
        ));
        d.click_label("Discard all changes");
        d.run_until("the working tree to be clean", |app| {
            app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
        });
        assert_eq!(
            fs::read_to_string(repo.join("dir/b.txt")).expect("read restored file"),
            "bee\n"
        );
    });
}

#[test]
fn e2e_sidebar_merges_a_branch_into_the_current_one() {
    run_isolated("e2e_sidebar_merges_a_branch_into_the_current_one", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["checkout", "-q", "-b", "feat"]);
        fs::write(repo.join("e.txt"), "feature\n").expect("write feature file");
        git(&repo, &["add", "e.txt"]);
        git(&repo, &["commit", "-qm", "feature commit"]);
        git(&repo, &["checkout", "-q", "main"]);
        let feature_head = git_stdout(&repo, &["rev-parse", "feat"]).trim().to_string();

        let mut d = Driver::open(&repo);
        d.context_click_label("Local branch feat");
        d.click_label("Merge 'feat' into 'main'");
        // The graph lists every branch, so the feature commit is visible before the merge runs;
        // wait for HEAD itself to reach it instead.
        d.run_until("the merge to land on main", |app| {
            !app.git_action_running()
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.head.as_deref() == Some(feature_head.as_str()))
        });
        assert!(repo.join("e.txt").exists());
        assert!(git_stdout(&repo, &["log", "--format=%s", "main"]).contains("feature commit"));
    });
}

#[test]
fn e2e_graph_creates_a_tag_at_a_commit() {
    run_isolated("e2e_graph_creates_a_tag_at_a_commit", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);

        d.context_click_label("base");
        d.click_label("🏷 Create Tag Here...");
        d.type_text("v0.1-e2e");
        d.click_label("Create Tag");
        // The dialog closes at once and `git tag` runs in the background: wait for its result.
        d.run_until("the tag to be created", |app| {
            app.prompt_modal.is_none()
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.tags.iter().any(|t| t.name == "v0.1-e2e"))
        });
        let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
            .trim()
            .to_string();
        assert_eq!(
            git_stdout(&repo, &["rev-parse", "v0.1-e2e^{commit}"]).trim(),
            base
        );
    });
}

#[test]
fn e2e_clone_modal_opens_from_shortcut_and_cancels() {
    run_isolated("e2e_clone_modal_opens_from_shortcut_and_cancels", |area| {
        let mut d = Driver::open(&fixture_repo(area));

        d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
        assert!(d.app.clone_repo_modal.is_open);

        d.click_label("Cancel");
        assert!(!d.app.clone_repo_modal.is_open);
    });
}

#[test]
fn e2e_discard_all_is_cancelled_by_default_and_keeps_changes() {
    run_isolated(
        "e2e_discard_all_is_cancelled_by_default_and_keeps_changes",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");

            d.click_label("Discard");
            d.click_label("Cancel");
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read unchanged file"),
                "bee changed\n"
            );
            assert!(d.app.repo_state.as_ref().is_some_and(|r| r.changes > 0));
        },
    );
}

#[test]
fn e2e_discard_all_deletes_untracked_files_after_confirmation() {
    run_isolated(
        "e2e_discard_all_deletes_untracked_files_after_confirmation",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("scratch.txt"), "temporary\n").expect("write untracked file");
            let mut d = Driver::open(&repo);
            d.click_label("Changes");

            d.click_label("Discard");
            d.click_label("Discard all changes");
            d.run_until("the untracked file to be removed", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert!(!repo.join("scratch.txt").exists());
        },
    );
}

#[test]
fn e2e_discard_one_file_from_its_context_menu_after_confirmation() {
    run_isolated(
        "e2e_discard_one_file_from_its_context_menu_after_confirmation",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");

            d.context_click_label("b.txt");
            d.click_label("Discard Changes...");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::DiscardFiles(_)
                })
            ));
            d.click_label("Discard changes");
            d.run_until("the file to be restored", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read restored file"),
                "bee\n"
            );
        },
    );
}

#[test]
fn e2e_changed_files_collapse_and_expand_all_folders() {
    run_isolated(
        "e2e_changed_files_collapse_and_expand_all_folders",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            // The working changes: dir/b.txt is edited.
            d.click_label("Changes");
            d.run_until("the edit of dir/b.txt", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.unstaged.is_empty())
            });
            d.settle();
            assert!(d.has("b.txt"), "labels: {:?}", d.visible_labels());
            d.click_label("Collapse All Folders");
            d.settle();
            assert!(d.has("dir"));
            assert!(
                !d.has("b.txt"),
                "its folder is closed: {:?}",
                d.visible_labels()
            );
            d.click_label("Expand All Folders");
            d.settle();
            assert!(d.has("b.txt"));

            // A commit of only files at the top: nothing to collapse, so no button.
            let second = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            fs::write(repo.join("top.txt"), "top\n").expect("write top.txt");
            git(&repo, &["add", "top.txt"]);
            git(&repo, &["commit", "-qm", "top only"]);
            d.app.refresh_state();
            let top_only = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            d.run_until("the new commit", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.iter().any(|row| row.hash == top_only))
            });
            d.app.select_commit(top_only.clone());
            d.run_until("the top-only commit", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.hash == top_only)
            });
            d.settle();
            assert!(d.has("top.txt"), "labels: {:?}", d.visible_labels());
            assert!(!d.has("Collapse All Folders") && !d.has("Expand All Folders"));

            // A commit's changed files: a.txt and dir/c.txt.
            let head = second;
            d.app.select_commit(head.clone());
            d.run_until("the commit detail to load", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.hash == head)
            });
            d.settle();
            assert!(d.has("c.txt"), "labels: {:?}", d.visible_labels());
            d.click_label("Collapse All Folders");
            d.settle();
            assert!(d.has("dir") && d.has("a.txt"));
            assert!(
                !d.has("c.txt"),
                "its folder is closed: {:?}",
                d.visible_labels()
            );

            // Opening the folder by hand leaves the others closed by default.
            d.click_label("dir");
            d.settle();
            assert!(d.has("c.txt"));
            assert!(d.has("Expand All Folders"));

            // No folders in the flat list, so no button.
            d.click_label("Path View");
            d.settle();
            assert!(!d.has("Expand All Folders") && !d.has("Collapse All Folders"));
        },
    );
}

#[test]
fn e2e_discard_from_the_unstaged_list_keeps_what_is_staged() {
    run_isolated(
        "e2e_discard_from_the_unstaged_list_keeps_what_is_staged",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("dir/b.txt"), "bee staged\n").expect("edit b.txt");
            git(&repo, &["add", "dir/b.txt"]);
            fs::write(repo.join("dir/b.txt"), "bee staged\nnot staged\n")
                .expect("edit b.txt again");
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("b.txt in both lists", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty() && !r.working.unstaged.is_empty())
            });
            d.settle();

            // b.txt is listed twice; the unstaged row's menu is the one with Discard.
            let rows: Vec<Pos2> = d
                .texts
                .iter()
                .filter(|hit| hit.text == "b.txt" && hit.clip.contains(hit.center))
                .map(|hit| hit.center)
                .collect();
            assert_eq!(
                rows.len(),
                2,
                "b.txt is staged and unstaged: {:?}",
                d.visible_labels()
            );
            let mut opened = false;
            for row in rows {
                d.click_with(row, PointerButton::Secondary);
                if d.has("Discard Changes...") {
                    opened = true;
                    break;
                }
                d.key(Key::Escape, Modifiers::NONE);
            }
            assert!(opened, "the unstaged row offers Discard");
            d.click_label("Discard Changes...");
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.contains("Their staged changes are kept")),
                "the confirmation says what stays"
            );
            d.click_label("Discard changes");
            d.run_until("the unstaged change to be discarded", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.is_empty())
            });
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read"),
                "bee staged\n"
            );
            assert_eq!(git_stdout(&repo, &["show", ":dir/b.txt"]), "bee staged\n");
        },
    );
}

#[test]
fn e2e_a_rejected_push_offers_pull_before_force() {
    run_isolated("e2e_a_rejected_push_offers_pull_before_force", |area| {
        // A colleague pushed first. The rejected push used to open the force push dialog
        // straight away; the way forward is a pull (docs/GIT_SEMANTICS_AUDIT.md, 3).
        let origin = area.join("origin.git");
        git(
            area,
            &[
                "init",
                "--bare",
                "-q",
                "-b",
                "main",
                origin.to_str().expect("UTF-8"),
            ],
        );
        let clone = |name: &str| {
            let dir = area.join(name);
            git(
                area,
                &[
                    "clone",
                    "-q",
                    "-c",
                    "core.autocrlf=false",
                    origin.to_str().expect("UTF-8"),
                    dir.to_str().expect("UTF-8"),
                ],
            );
            git(&dir, &["config", "user.name", name]);
            git(&dir, &["config", "user.email", "e2e@example.invalid"]);
            dir
        };
        let me = clone("me");
        fs::write(me.join("a.txt"), "base\n").expect("write");
        git(&me, &["add", "."]);
        git(&me, &["commit", "-qm", "base"]);
        git(&me, &["push", "-q", "-u", "origin", "main"]);
        let other = clone("other");
        fs::write(other.join("theirs.txt"), "theirs\n").expect("write");
        git(&other, &["add", "."]);
        git(&other, &["commit", "-qm", "colleague work"]);
        git(&other, &["push", "-q"]);
        fs::write(me.join("mine.txt"), "mine\n").expect("write");
        git(&me, &["add", "."]);
        git(&me, &["commit", "-qm", "my work"]);
        fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
        let me = canonical_path(&me).expect("canonical");

        let mut d = Driver::open(&me);
        d.click_label("Push ↑1");
        d.run_until("the push to be rejected", |app| {
            matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
        });
        d.settle();
        assert!(
            d.has("Pull") && d.has("Force Push…"),
            "{:?}",
            d.visible_labels()
        );

        // Force is a second step, with its own confirmation.
        d.click_label("Force Push…");
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::ForcePushConfirm { .. })
        ));
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(d.app.prompt_modal.is_none());
        assert_eq!(
            git_stdout(&origin, &["log", "--format=%s", "main"]),
            "colleague work\nbase\n"
        );

        d.click_label("Push ↑1");
        d.run_until("the push to be rejected again", |app| {
            matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
        });
        d.settle();
        d.click_label("Pull");
        d.run_until("the pull", |app| {
            app.local_jobs_pending == 0 && app.prompt_modal.is_none()
        });
        assert!(git_stdout(&me, &["log", "--format=%s"]).contains("colleague work"));
        assert_eq!(
            git_stdout(&origin, &["log", "--format=%s", "main"]),
            "colleague work\nbase\n"
        );
    });
}

#[test]
fn e2e_a_push_git_refuses_for_the_upstream_name_asks_where_to_push() {
    run_isolated(
        "e2e_a_push_git_refuses_for_the_upstream_name_asks_where_to_push",
        |area| {
            // A branch created from origin/main tracks it: `git push` refuses with
            // push.default=simple, and used to end in an error (docs/GIT_SEMANTICS_AUDIT.md, 26).
            let origin = area.join("origin.git");
            git(
                area,
                &[
                    "init",
                    "--bare",
                    "-q",
                    "-b",
                    "main",
                    origin.to_str().expect("UTF-8"),
                ],
            );
            let me = area.join("me");
            git(
                area,
                &[
                    "clone",
                    "-q",
                    "-c",
                    "core.autocrlf=false",
                    origin.to_str().expect("UTF-8"),
                    me.to_str().expect("UTF-8"),
                ],
            );
            git(&me, &["config", "user.name", "me"]);
            git(&me, &["config", "user.email", "e2e@example.invalid"]);
            git(&me, &["config", "push.default", "simple"]);
            fs::write(me.join("a.txt"), "base\n").expect("write");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "base"]);
            git(&me, &["push", "-q", "-u", "origin", "main"]);
            git(
                &me,
                &["checkout", "-q", "-b", "feature", "--track", "origin/main"],
            );
            fs::write(me.join("a.txt"), "feature\n").expect("write");
            git(&me, &["commit", "-qam", "feature work"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
            let me = canonical_path(&me).expect("canonical");

            let mut d = Driver::open(&me);
            d.click_label("Push ↑1");
            d.run_until("git to refuse and the dialog to open", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::PushTo {
                        upstream: Some(_),
                        ..
                    })
                )
            });
            d.settle();
            assert!(
                d.has("Push to the upstream, origin/main"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Push to origin/feature and make it the upstream");
            d.settle();
            d.click_label("Push to origin/feature");
            d.run_until("the push", |app| {
                app.local_jobs_pending == 0 && app.prompt_modal.is_none()
            });
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "-1", "feature"]),
                "feature work\n"
            );
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "main"]),
                "base\n"
            );
            assert_eq!(
                git_stdout(&me, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
                "origin/feature\n"
            );
        },
    );
}

#[test]
fn e2e_git_and_ssh_questions_are_answered_in_a_dialog() {
    run_isolated(
        "e2e_git_and_ssh_questions_are_answered_in_a_dialog",
        |area| {
            // git and ssh used to fail at once when a remote wanted a password, a key its
            // passphrase or an unknown host a confirmation (docs/GIT_SEMANTICS_AUDIT.md, 23). The
            // questions come as the askpass client sends them (apps/ctrlgit/tests/askpass.rs
            // covers git and ssh running it).
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let endpoint = d
                .app
                .askpass
                .as_ref()
                .expect("the askpass server runs")
                .endpoint()
                .clone();
            let ask = |prompt: &'static str| {
                let endpoint = endpoint.clone();
                std::thread::spawn(move || {
                    ctrlgit_core::askpass::ask(&endpoint, prompt, None)
                        .expect("the question reaches CtrlGit")
                })
            };
            let shows = |d: &Driver, secret: &str| {
                d.texts.iter().any(|hit| hit.text.contains(secret))
                    || d.widgets.iter().any(|w| w.label.contains(secret))
            };

            // A password: masked while typed, sent with Enter.
            let asked = ask("Password for 'https://me@example.com': ");
            d.run_until("the password dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            assert!(
                d.has("Git Credentials") && d.has("https://me@example.com"),
                "{:?}",
                d.visible_labels()
            );
            d.type_text("s3cret-pw");
            assert!(!shows(&d, "s3cret-pw"), "the password is on screen");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(asked.join().unwrap(), Some("s3cret-pw".to_string()));
            assert!(d.app.askpass_dialog.is_none());

            // Cancelled: git gets no answer.
            let asked = ask("Username for 'https://example.com': ");
            d.run_until("the user name dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            d.type_text("octo-user");
            assert!(shows(&d, "octo-user"), "a user name is shown as typed");
            d.click_label("Cancel");
            assert_eq!(asked.join().unwrap(), None);

            // An unknown SSH host: the fingerprint to check; Escape answers no, trusting yes.
            const HOST_KEY: &str = "The authenticity of host 'example.com (192.0.2.1)' can't be established.\n\
            ED25519 key fingerprint is SHA256:Q2RcvsDy0Ss3m0jWvlK5Ug4aFGhZAoMa2l9wGCi9DQk.\n\
            Are you sure you want to continue connecting (yes/no/[fingerprint])? ";
            let asked = ask(HOST_KEY);
            d.run_until("the host key dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            assert!(
                d.has("Unknown SSH Host")
                    && d.has("SHA256:Q2RcvsDy0Ss3m0jWvlK5Ug4aFGhZAoMa2l9wGCi9DQk"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(asked.join().unwrap(), Some("no".to_string()));
            let asked = ask(HOST_KEY);
            d.run_until("the host key dialog again", |app| {
                app.askpass_dialog.is_some()
            });
            d.settle();
            d.click_label("Trust and Connect");
            assert_eq!(asked.join().unwrap(), Some("yes".to_string()));

            // Nothing typed reached the log.
            assert!(
                ctrlgit_core::get_git_command_log()
                    .iter()
                    .all(|entry| !format!("{entry:?}").contains("s3cret-pw"))
            );
        },
    );
}

#[test]
fn e2e_hard_reset_is_cancelled_and_then_confirmed() {
    run_isolated("e2e_hard_reset_is_cancelled_and_then_confirmed", |area| {
        let repo = fixture_repo(area);
        let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
            .trim()
            .to_string();
        let second = head_hash(&repo);
        let mut d = Driver::open(&repo);

        d.context_click_label("base");
        d.click_label("Reset current branch to this...");
        d.click_label("Hard (discard all changes)");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::DestructiveConfirm {
                action: DestructiveAction::HardReset { .. }
            })
        ));
        d.click_label("Cancel");
        assert_eq!(head_hash(&repo), second);

        d.context_click_label("base");
        d.click_label("Reset current branch to this...");
        d.click_label("Hard (discard all changes)");
        d.click_label("Hard reset");
        d.run_until("the reset to finish", |app| {
            app.prompt_modal.is_none() && app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
        });
        assert_eq!(head_hash(&repo), base);
        assert_eq!(git_stdout(&repo, &["status", "--porcelain"]).trim(), "");
    });
}

#[test]
fn e2e_sidebar_drop_stash_is_confirmed_before_it_runs() {
    run_isolated(
        "e2e_sidebar_drop_stash_is_confirmed_before_it_runs",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "to drop"]);
            fs::write(repo.join("dir/b.txt"), "bee changed\n")
                .expect("recreate working-tree change");
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            assert!(git_stdout(&repo, &["stash", "list"]).contains("to drop"));

            d.context_click_label("Stash stash@{0}");
            d.click_label("🗑 Drop Stash");
            d.click_label("Drop stash");
            // The drop runs in the background after the dialog closes: wait for its result.
            d.run_until("the stash to be dropped", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.stashes.is_empty())
            });
            assert_eq!(git_stdout(&repo, &["stash", "list"]).trim(), "");
        },
    );
}

#[test]
fn e2e_saving_credentials_in_the_keychain_can_be_turned_off() {
    run_isolated(
        "e2e_saving_credentials_in_the_keychain_can_be_turned_off",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            assert!(d.app.config.git_save_credentials, "on by default");
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Git & Identity");
            d.click_label("Save credentials in the system keychain");
            assert!(!d.app.config.git_save_credentials);
            // Not clicked here: it would forget the credentials saved on the machine running the test.
            assert!(d.has("Forget Saved Credentials"));
        },
    );
}

#[test]
fn e2e_settings_can_disable_a_confirmation_and_the_action_runs_directly() {
    run_isolated(
        "e2e_settings_can_disable_a_confirmation_and_the_action_runs_directly",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Confirmations");
            d.click_label("Discard all changes");
            assert!(!d.app.config.confirm_discard_all);
            assert!(
                d.app.config.confirm_discard_files,
                "other confirmations stay on"
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.active_tab, AppTab::Graph);

            d.click_label("Changes");
            d.click_label("Discard");
            assert!(
                d.app.prompt_modal.is_none(),
                "no confirmation when disabled"
            );
            d.run_until("the working tree to be clean", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read restored file"),
                "bee\n"
            );
        },
    );
}

#[test]
fn e2e_settings_choose_how_the_date_column_writes_day_and_time() {
    run_isolated(
        "e2e_settings_choose_how_the_date_column_writes_day_and_time",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let head_date = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.rows.iter().find(|row| row.date > 0))
                .map(|row| row.date)
                .expect("a commit in the graph");
            let local = chrono::DateTime::from_timestamp(head_date, 0)
                .expect("commit time")
                .with_timezone(&chrono::Local);
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text == local.format("%Y-%m-%d").to_string())
            );

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Graph View");
            d.click_label("dd/mm/yyyy");
            d.click_label("12-hour (hh:mm AM/PM)");
            assert_eq!(d.app.config.graph_date_format, "dd/mm/yyyy");
            assert_eq!(d.app.config.graph_time_format, "12h");
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.active_tab, AppTab::Graph);

            d.settle();
            let expected = local.format("%d/%m/%Y %I:%M %p").to_string();
            assert!(
                d.texts.iter().any(|hit| hit.text == expected),
                "the Date column shows `{expected}`"
            );
        },
    );
}

#[test]
fn e2e_commits_show_their_author_avatar_and_settings_turn_it_off() {
    run_isolated(
        "e2e_commits_show_their_author_avatar_and_settings_turn_it_off",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            // "CtrlGit UI E2E": tests are offline, so the nodes show the initials.
            let initials_shown = |d: &Driver| d.texts.iter().any(|hit| hit.text == "CE");
            assert!(d.app.graph_state.show_avatars);
            assert!(
                initials_shown(&d),
                "a commit node shows its author's initials"
            );

            // With the author's picture on Gravatar, it replaces the initials.
            let email = "ui-e2e@example.invalid";
            let url = ctrlgit_core::avatars::picture_url(email);
            let picture = {
                let image = image::RgbImage::from_pixel(64, 64, image::Rgb([30, 120, 220]));
                let mut bytes = std::io::Cursor::new(Vec::new());
                image
                    .write_to(&mut bytes, image::ImageFormat::Png)
                    .expect("encode png");
                bytes.into_inner()
            };
            crate::avatars::start_for_test(
                &d.ctx,
                std::sync::Arc::new(move |jobs: &[(String, PathBuf)], _: &str| {
                    jobs.iter()
                        .map(|(asked, file)| {
                            if Some(asked) == url.as_ref() {
                                fs::write(file, &picture).expect("write the download");
                                ctrlgit_core::avatars::Download::Saved
                            } else {
                                ctrlgit_core::avatars::Download::Missing
                            }
                        })
                        .collect()
                }),
                ctrlgit_core::avatars::cache_dir(),
            );
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while crate::avatars::picture(email).is_none() && std::time::Instant::now() < deadline {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(
                crate::avatars::picture(email).is_some(),
                "the picture arrived"
            );
            d.settle();
            assert!(
                !initials_shown(&d),
                "the picture is drawn instead of the initials"
            );

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("🔍 Filter settings...");
            d.type_text("gravatar");
            d.click_label("Avatars in the graph");
            assert!(!d.app.config.graph_avatars);
            d.click_label("Download profile pictures");
            assert!(!d.app.config.avatars_download);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(!d.app.graph_state.show_avatars, "plain dots again");
            assert!(
                crate::avatars::picture(email).is_none(),
                "no pictures while downloads are off"
            );
        },
    );
}

#[test]
fn e2e_the_interface_font_size_is_set_apart_from_the_code() {
    run_isolated(
        "e2e_the_interface_font_size_is_set_apart_from_the_code",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let toolbar_label = |d: &Driver| text_rect(d, "Changes").height();
            let before = toolbar_label(&d);

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Appearance");
            assert!(
                d.texts.iter().any(|t| t.text == "Interface Font Size"),
                "the row is in Appearance"
            );
            assert_eq!(d.app.config.ui_font_size, 16.0);
            // What the slider sets, and saves.
            d.app.config.ui_font_size = 20.0;
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            assert!(toolbar_label(&d) > before + 1.0, "the interface text grows");
            assert_eq!(crate::theme::font_body().size, 20.0);
            let body = d.ctx.global_style().text_styles[&egui::TextStyle::Body].size;
            assert_eq!(body, 20.0, "egui's own text styles too");
            assert_eq!(
                crate::theme::editor_font_size(),
                d.app.config.editor_font_size,
                "the code keeps its size"
            );
        },
    );
}

#[test]
fn e2e_settings_pick_a_theme_and_customize_its_colors() {
    run_isolated(
        "e2e_settings_pick_a_theme_and_customize_its_colors",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let dracula = crate::theme::preset("dracula").expect("preset").colors;

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Appearance");
            d.click_label("Dracula");
            d.settle();
            assert_eq!(d.app.config.ui_theme, "dracula");
            assert_eq!(crate::theme::bg_primary(), dracula.bg_primary);
            assert_eq!(d.ctx.global_style().visuals.panel_fill, dracula.bg_primary);
            assert_eq!(
                ctrlgit_core::config::load_config().ui_theme,
                "dracula",
                "saved"
            );

            d.click_label("Customize Dracula");
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_ID);
            assert_eq!(
                crate::theme::resolve_theme("custom", &d.app.config.custom_theme_colors),
                dracula,
                "the custom theme starts from the preset"
            );

            d.click_label("Accent hex");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("#ff8800");
            assert_eq!(d.app.config.custom_theme_colors["accent"], "#ff8800");
            assert_eq!(
                crate::theme::accent(),
                egui::Color32::from_rgb(0xff, 0x88, 0x00)
            );
            assert_eq!(
                crate::theme::bg_primary(),
                dracula.bg_primary,
                "other colors kept"
            );

            d.click_label("Dark+");
            d.settle();
            assert_eq!(crate::theme::accent(), crate::theme::DARK_PLUS.accent);
            assert_eq!(
                d.app.config.custom_theme_colors["accent"], "#ff8800",
                "the custom colors are kept for later"
            );
        },
    );
}

#[test]
fn e2e_settings_three_theme_slots_and_export_import_portability() {
    run_isolated(
        "e2e_settings_three_theme_slots_and_export_import_portability",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let nord = crate::theme::preset("nord").expect("preset").colors;

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Appearance");

            // Select Nord and save it into Custom 2
            d.click_label("Nord");
            d.settle();
            d.click_label("Save to Custom 2");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            assert_eq!(crate::theme::bg_primary(), nord.bg_primary);

            // Customize Accent in Custom 2, give the slot a custom name, and copy to Custom 3
            d.click_label("Custom theme slot name");
            d.type_text("Aurora Nord");
            assert_eq!(d.app.config.custom_theme_2["name"], "Aurora Nord");

            d.click_label("Accent hex");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("#12ab34");
            assert_eq!(d.app.config.custom_theme_2["accent"], "#12ab34");
            assert_eq!(
                d.app.config.custom_theme_2["name"], "Aurora Nord",
                "editing colors keeps the slot's custom name"
            );
            assert_eq!(
                crate::theme::accent(),
                egui::Color32::from_rgb(0x12, 0xab, 0x34)
            );

            d.click_label("Copy → Custom 3");
            d.settle();
            assert_eq!(d.app.config.custom_theme_3["accent"], "#12ab34");

            // Switch to Custom 3 via the slot switcher and tweak its accent
            d.click_label("Custom 3");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_3_ID);
            d.click_label("Accent hex");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("#ee5522");
            assert_eq!(d.app.config.custom_theme_3["accent"], "#ee5522");
            assert_eq!(
                crate::theme::accent(),
                egui::Color32::from_rgb(0xee, 0x55, 0x22)
            );

            // Switch back to Custom 2 ("Aurora Nord")
            d.click_label("Aurora Nord");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            assert_eq!(
                crate::theme::accent(),
                egui::Color32::from_rgb(0x12, 0xab, 0x34)
            );

            // Verify clicking the Export / Import buttons requests the OS file dialogs
            let dialogs_before = crate::dialog::DIALOGS_REQUESTED.with(|c| c.get());
            d.click_label("📤 Export Settings…");
            assert_eq!(
                crate::dialog::DIALOGS_REQUESTED.with(|c| c.get()),
                dialogs_before + 1
            );
            d.click_label("📥 Import Settings…");
            assert_eq!(
                crate::dialog::DIALOGS_REQUESTED.with(|c| c.get()),
                dialogs_before + 2
            );

            // Export full settings to a file
            let export_path = area.join("exported-settings.json");
            d.app
                .export_settings_pick_tx
                .send(export_path.clone())
                .unwrap();
            d.settle();
            assert!(export_path.exists(), "settings file exported");

            // Reset to defaults, then import the exported settings file. The reset asks first,
            // and keeps what belongs to the repositories (docs/CODE_REVIEW_2026-11.md, 5.5).
            d.app.config.repo_groups = vec![ctrlgit_core::config::RepoGroup {
                name: "Work".into(),
                repos: vec![repo.to_string_lossy().into_owned()],
            }];
            d.app.config.trusted_repositories = vec!["trusted-key".into()];
            d.app.config.recent_repos = vec![repo.to_string_lossy().into_owned()];
            let recent = d.app.config.recent_repos.clone();
            d.click_label("↺ Reset Defaults");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            d.click_label("Cancel");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            assert!(!d.app.settings_state.confirm_reset);
            d.click_label("↺ Reset Defaults");
            d.click_label("Reset preferences");
            d.settle();
            assert_eq!(d.app.config.recent_repos, recent);
            assert_eq!(d.app.config.repo_groups.len(), 1);
            assert_eq!(d.app.config.trusted_repositories, ["trusted-key"]);
            assert_eq!(d.app.config.ui_theme, "dark-plus");
            assert!(d.app.config.custom_theme_2.is_empty());

            d.app
                .import_settings_pick_tx
                .send(export_path.clone())
                .unwrap();
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            assert_eq!(d.app.config.custom_theme_2["name"], "Aurora Nord");
            assert_eq!(d.app.config.custom_theme_2["accent"], "#12ab34");
            assert_eq!(d.app.config.custom_theme_3["accent"], "#ee5522");
            assert_eq!(
                crate::theme::accent(),
                egui::Color32::from_rgb(0x12, 0xab, 0x34)
            );
        },
    );
}

#[test]
fn e2e_settings_turn_off_the_built_in_reader() {
    run_isolated("e2e_settings_turn_off_the_built_in_reader", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        assert!(ctrlgit_core::git::inproc::enabled());

        d.key(Key::Comma, Modifiers::CTRL);
        d.click_label("Git only");
        assert!(!d.app.config.git_in_process_reads);
        d.settle();
        assert!(
            !ctrlgit_core::git::inproc::enabled(),
            "reads go through git once the setting is off"
        );

        d.click_label("Built-in fast reader (gitoxide) + git");
        d.settle();
        assert!(d.app.config.git_in_process_reads);
        assert!(ctrlgit_core::git::inproc::enabled());
    });
}

#[test]
fn e2e_settings_choose_a_custom_git_executable() {
    run_isolated("e2e_settings_choose_a_custom_git_executable", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let system_git = ctrlgit_core::git::exec::find_system_git().expect("git on PATH");

        d.key(Key::Comma, Modifiers::CTRL);
        assert!(!d.app.config.git_use_custom_executable);
        assert!(d.has(&format!("Will run {}", system_git.display())));

        d.click_label("Custom");
        assert!(d.app.config.git_use_custom_executable);
        d.settle();
        assert!(d.has("No path yet: the git on PATH is used"));
        assert_eq!(
            ctrlgit_core::git::exec::find_git().expect("git"),
            system_git
        );

        // What the Browse… dialog sends back.
        let missing = area.join("no-such-git");
        d.app.git_executable_pick_tx.send(missing.clone()).unwrap();
        d.settle();
        assert_eq!(d.app.config.git_executable_path, missing.to_string_lossy());
        assert_eq!(
            d.app.settings_state.git_executable_input,
            missing.to_string_lossy()
        );
        assert_eq!(
            ctrlgit_core::config::load_config().git_executable_path,
            missing.to_string_lossy(),
            "saved"
        );
        assert!(d.has("No file at this path: git commands will fail"));
        assert_eq!(ctrlgit_core::git::exec::find_git().expect("git"), missing);
        assert!(
            ctrlgit_core::git_exec(&repo, &["status"]).is_err(),
            "git commands run the chosen executable"
        );

        d.click_label("System git (PATH)");
        d.settle();
        assert!(!d.app.config.git_use_custom_executable);
        assert_eq!(
            d.app.config.git_executable_path,
            missing.to_string_lossy(),
            "kept for later"
        );
        assert_eq!(
            ctrlgit_core::git::exec::find_git().expect("git"),
            system_git
        );
        assert!(ctrlgit_core::git_exec(&repo, &["status"]).is_ok());
    });
}

#[test]
fn e2e_settings_a_custom_git_path_is_used_once_confirmed() {
    run_isolated(
        "e2e_settings_a_custom_git_path_is_used_once_confirmed",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let system_git = ctrlgit_core::git::exec::find_system_git().expect("git on PATH");

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Custom");
            d.settle();
            d.click_label(if cfg!(windows) {
                r"C:\Program Files\Git\cmd\git.exe"
            } else {
                "/usr/local/bin/git"
            });
            let typed = system_git.to_string_lossy().to_string();
            let (partial, rest) = typed.split_at(typed.len() / 2);
            d.type_text(partial);
            d.settle();
            assert_eq!(d.app.settings_state.git_executable_input, partial);
            assert_eq!(d.app.config.git_executable_path, "", "not used while typed");
            assert_eq!(
                ctrlgit_core::git::exec::find_git().expect("git"),
                system_git
            );
            assert_eq!(
                ctrlgit_core::config::load_config().git_executable_path,
                "",
                "not saved"
            );

            d.type_text(rest);
            d.settle();
            assert!(
                d.has(&format!("Press Enter to run {typed}")),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.app.config.git_executable_path, "");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(d.app.config.git_executable_path, typed);
            assert_eq!(
                ctrlgit_core::config::load_config().git_executable_path,
                typed,
                "saved"
            );
            assert_eq!(
                ctrlgit_core::git::exec::find_git().expect("git"),
                system_git
            );
            assert!(
                d.has(&format!("Will run {typed}")),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

#[test]
fn e2e_settings_editor_sets_autocrlf_for_the_repository() {
    run_isolated(
        "e2e_settings_editor_sets_autocrlf_for_the_repository",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Editor & Line Endings");
            assert_eq!(d.app.config.editor_font_size, 14.0);
            assert_eq!(d.app.config.editor_tab_size, 4);
            // "input" is offered for this repository (first row) and globally (second row).
            let this_repository = d
                .widget_matches("input")
                .into_iter()
                .map(|w| w.center)
                .min_by(|a, b| a.y.total_cmp(&b.y))
                .expect("autocrlf choices are shown");
            d.click(this_repository);
            assert_eq!(
                ctrlgit_core::ops::get_autocrlf(repo.to_str().unwrap(), false)
                    .as_deref()
                    .unwrap_or(""),
                "input"
            );
            d.settle();
            d.click_label("CRLF");
            assert_eq!(d.app.config.editor_line_ending, "crlf");
        },
    );
}

#[test]
fn e2e_stash_of_only_untracked_files_lists_shows_and_applies_them() {
    run_isolated(
        "e2e_stash_of_only_untracked_files_lists_shows_and_applies_them",
        |area| {
            let repo = fixture_repo(area);
            // Only an untracked file: `git stash -u` keeps it in the stash's third parent, so the
            // stash itself changes no file. The fixture's edit of dir/b.txt stays in the tree.
            fs::write(repo.join("notes.txt"), "hello untracked\n").expect("write untracked file");
            git(
                &repo,
                &[
                    "stash",
                    "push",
                    "-u",
                    "-q",
                    "-m",
                    "only untracked",
                    "--",
                    "notes.txt",
                ],
            );
            assert!(!repo.join("notes.txt").exists());
            let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"])
                .trim()
                .to_string();

            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.click_label("Stash stash@{0}");
            d.run_until("the stash detail to load", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.hash == stash)
            });
            d.settle();
            assert!(
                d.has("Changed Files (1)"),
                "labels: {:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Untracked Files (1)"),
                "labels: {:?}",
                d.visible_labels()
            );

            d.click_label("notes.txt");
            d.run_until("the untracked file's diff to load", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| diff.contains("+hello untracked"))
            });

            // The sidebar stepped aside for the diff: back to the graph to reach the stash.
            d.key(Key::Escape, Modifiers::NONE);
            d.context_click_label("Stash stash@{0}");
            d.click_label("📥 Apply Stash (keep in list)");
            d.run_until("the stash to be applied", |app| !app.git_action_running());
            assert_eq!(
                fs::read_to_string(repo.join("notes.txt")).expect("restored untracked file"),
                "hello untracked\n"
            );
            // The restored file is a change like any other, and the inspector switches from the
            // stash details to the Changes panel, which lists it.
            d.run_until("the restored file to be listed as a change", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "notes.txt"))
            });
            d.settle();
            assert!(
                d.app.commit_detail.is_none(),
                "the Changes panel should replace the stash details"
            );
            assert!(d.app.selected_hashes.contains("WORKTREE"));
            assert!(
                !d.has("Untracked Files (1)"),
                "labels: {:?}",
                d.visible_labels()
            );
            assert!(d.has("notes.txt"), "labels: {:?}", d.visible_labels());
        },
    );
}

#[test]
fn e2e_stash_file_menu_applies_one_file_and_keeps_the_stash() {
    run_isolated(
        "e2e_stash_file_menu_applies_one_file_and_keeps_the_stash",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("edit a.txt");
            git(&repo, &["stash", "push", "-q", "-m", "two files"]);
            fs::write(repo.join("scratch.txt"), "scratch\n").expect("write an unrelated change");
            let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"])
                .trim()
                .to_string();

            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.click_label("Stash stash@{0}");
            d.run_until("the stash detail to load", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.hash == stash)
            });
            d.settle();

            d.context_click_label("b.txt");
            d.click_label("Apply This File from Stash");
            d.run_until("the file to be applied", |app| app.local_jobs_pending == 0);

            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "one\ntwo\n"
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "stash@{0}"]).trim(), stash);
            // The stash stays selected, so its other files can follow.
            d.settle();
            assert!(
                d.app
                    .commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.hash == stash)
            );

            // A commit's files have no such entry.
            d.key(Key::Escape, Modifiers::NONE);
            d.click_label("second");
            d.run_until("the commit detail to load", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.subject == "second")
            });
            d.settle();
            d.context_click_label("a.txt");
            assert!(d.has("Copy File Path"), "labels: {:?}", d.visible_labels());
            assert!(
                !d.has("Apply This File from Stash"),
                "labels: {:?}",
                d.visible_labels()
            );
        },
    );
}

#[test]
fn e2e_clear_all_stashes_asks_before_removing_everything() {
    run_isolated(
        "e2e_clear_all_stashes_asks_before_removing_everything",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "first"]);
            fs::write(repo.join("dir/b.txt"), "bee changed again\n").expect("recreate change");
            git(&repo, &["stash", "push", "-q", "-m", "second"]);
            fs::write(repo.join("dir/b.txt"), "bee changed\n").expect("recreate change");
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);

            d.click_label("Clear all stashes");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::ClearStashes
                })
            ));
            assert_eq!(
                git_stdout(&repo, &["stash", "list"]).lines().count(),
                2,
                "nothing removed yet"
            );

            d.click_label("Clear stashes");
            // The dialog closes at once; `git stash clear` runs on the local job queue, and
            // reading the stash list while it deletes the ref fails on Windows.
            d.run_until("the stashes to be cleared", |app| {
                app.prompt_modal.is_none() && app.local_jobs_pending == 0
            });
            assert_eq!(git_stdout(&repo, &["stash", "list"]).trim(), "");
        },
    );
}

#[test]
fn e2e_stash_message_is_typed_and_saved_in_the_prompt() {
    run_isolated(
        "e2e_stash_message_is_typed_and_saved_in_the_prompt",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);

            d.click_label("Stash changes...");
            d.type_text("typed stash message");
            d.click_label("Save Stash");
            d.run_until("the stash to be saved", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert!(git_stdout(&repo, &["stash", "list"]).contains("typed stash message"));
        },
    );
}

#[test]
fn e2e_incremental_refresh_picks_up_external_edits_and_commits() {
    run_isolated(
        "e2e_incremental_refresh_picks_up_external_edits_and_commits",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the initial refresh to finish", |app| !app.is_refreshing);
            let rows_before = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .len();
            assert!(d.app.refresh_cursor.is_some());

            fs::write(repo.join("a.txt"), "edited outside CtrlGit\n").expect("edit a.txt");
            d.app.refresh_incremental();
            d.run_until("the external edit to be listed", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 2)
            });
            assert_eq!(
                d.app
                    .repo_state
                    .as_ref()
                    .expect("repository state")
                    .rows
                    .len(),
                rows_before,
                "a working-tree refresh keeps the history"
            );

            d.run_until("the edit refresh to finish", |app| !app.is_refreshing);
            git(&repo, &["commit", "-qam", "committed outside CtrlGit"]);
            d.app.refresh_incremental();
            d.run_until("the external commit to appear in the graph", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.len() == rows_before + 1 && r.changes == 0)
            });
            assert!(
                !d.app.auto_fetch_running,
                "a repository without remotes is never fetched"
            );
        },
    );
}

#[test]
fn e2e_returning_to_a_repository_shows_it_at_once_and_picks_up_new_commits() {
    run_isolated(
        "e2e_returning_to_a_repository_shows_it_at_once_and_picks_up_new_commits",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            fs::write(other.join("o.txt"), "other\n").expect("write o.txt");
            git(&other, &["add", "-A"]);
            git(&other, &["commit", "-qm", "other base"]);
            let other = canonical_path(&other).expect("canonicalize second repository");

            let mut d = Driver::open(&repo);
            d.run_until("the first repository to load", |app| !app.is_refreshing);
            let rows_before = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .len();

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository to load", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 1)
            });

            git(
                &repo,
                &["commit", "-qam", "committed while away", "--allow-empty"],
            );
            d.app.open_repository(repo.to_string_lossy().into_owned());
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.len() == rows_before),
                "the cached graph is shown without waiting for git"
            );
            d.run_until("the revalidation to show the new commit", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.rows.len() == rows_before + 1 && r.rows[0].subject == "committed while away"
                })
            });
        },
    );
}

#[test]
fn e2e_tag_deleted_locally_is_listed_as_remote_tag_and_can_be_restored() {
    run_isolated(
        "e2e_tag_deleted_locally_is_listed_as_remote_tag_and_can_be_restored",
        |area| {
            let repo = fixture_repo(area);
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = area.join("origin.git");
            git(
                &repo,
                &["remote", "add", "origin", &remote.to_string_lossy()],
            );
            // Otherwise the fetch the app runs on opening follows the tag back in, and whether
            // the row is still remote-only when it is clicked depends on that fetch's timing.
            git(&repo, &["config", "remote.origin.tagOpt", "--no-tags"]);
            git(&repo, &["tag", "release-1"]);
            git(&repo, &["push", "-q", "origin", "main", "--tags"]);
            ctrlgit_core::ops::fetch(&repo.to_string_lossy(), true).expect("fetch remote tag list");
            git(&repo, &["tag", "-d", "release-1"]);

            // The TAGS section starts collapsed.
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.tags_open = true);
            d.run_until("the remote-only tag to be listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remote_only_tags.iter().any(|t| t.name == "release-1"))
            });
            d.settle();
            assert!(
                d.has("Remote tag release-1"),
                "sidebar row: {:?}",
                d.visible_labels()
            );

            d.context_click_label("Remote tag release-1");
            d.click_label("⬇ Restore Tag from origin");
            d.run_until("the tag to be restored locally", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.tags.iter().any(|t| t.name == "release-1") && r.remote_only_tags.is_empty()
                })
            });
            assert_eq!(
                git_stdout(&repo, &["tag", "--list", "release-1"]).trim(),
                "release-1"
            );
        },
    );
}

#[test]
fn e2e_clicking_a_changed_file_loads_its_diff_in_the_background() {
    run_isolated(
        "e2e_clicking_a_changed_file_loads_its_diff_in_the_background",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            d.click_label("b.txt");
            assert_eq!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("dir/b.txt"),
                "the file is selected on the click itself"
            );
            d.run_until("the diff to arrive", |app| {
                !app.diff_loading
                    && app
                        .inspector_state
                        .diff_content
                        .as_deref()
                        .is_some_and(|diff| diff.contains("+bee changed"))
            });
        },
    );
}

#[test]
fn e2e_local_git_jobs_run_in_click_order() {
    run_isolated("e2e_local_git_jobs_run_in_click_order", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.run_until("the repository to load", |app| !app.is_refreshing);

        // A stage and a commit clicked back to back: the commit must see the staged file.
        let paths = vec!["dir/b.txt".to_string()];
        d.app.queue_local_job("Staging", None, move |root| {
            stage_files(root, &paths)
                .map(|_| "Staged".into())
                .map_err(|e| e.to_string())
        });
        d.app.queue_local_job("Committing", None, |root| {
            commit_changes(root, "queued commit", false)
                .map(|_| "Changes committed".into())
                .map_err(|e| e.to_string())
        });
        assert_eq!(d.app.local_jobs_pending, 2);

        d.run_until("both jobs and the refresh to finish", |app| {
            app.local_jobs_pending == 0
                && app.repo_state.as_ref().is_some_and(|r| {
                    r.changes == 0
                        && r.rows
                            .first()
                            .is_some_and(|row| row.subject == "queued commit")
                })
        });
        assert_eq!(
            git_stdout(&repo, &["show", "--name-only", "--format=", "HEAD"]).trim(),
            "dir/b.txt"
        );
    });
}

#[test]
fn e2e_sidebar_sections_stay_collapsed_across_repositories_and_restarts() {
    run_isolated(
        "e2e_sidebar_sections_stay_collapsed_across_repositories_and_restarts",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(
                &other,
                &["commit", "-q", "--allow-empty", "-m", "other base"],
            );

            let mut d = Driver::open(&repo);
            d.settle();
            assert!(d.has("Local branch main"), "LOCAL starts expanded");
            d.click_label("LOCAL section");
            d.run_until("the collapse animation to finish", |app| {
                !app.sidebar_state.branches_open
            });
            assert!(!d.has("Local branch main"));

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository to load", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 1)
            });
            d.settle();
            assert!(
                !d.app.sidebar_state.branches_open,
                "still collapsed in another repository"
            );
            assert!(!d.has("Local branch main"));

            // A restart reads the saved config.
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.sidebar_open_sections.get("local"), Some(&false));
            let restarted = crate::sidebar::SidebarState::with_saved_sections(&saved);
            assert!(!restarted.branches_open);
            assert!(
                restarted.remotes_open,
                "untouched sections keep their state"
            );
        },
    );
}

#[test]
fn e2e_long_active_branch_keeps_sidebar_badges_inside_a_narrow_sidebar() {
    run_isolated(
        "e2e_long_active_branch_keeps_sidebar_badges_inside_a_narrow_sidebar",
        |area| {
            let repo = fixture_repo(area);
            let long = "feature/a-very-long-branch-name-that-does-not-fit-the-sidebar";
            git(&repo, &["checkout", "-q", "-b", long]);
            let mut d = Driver::open_with(&repo, |app| app.config.sidebar_width = 160.0);
            d.settle();

            let sidebar_right = d.app.config.sidebar_width;
            let badges: Vec<&TextHit> = d
                .texts
                .iter()
                .filter(|hit| matches!(hit.text.as_str(), "LOCAL" | "L"))
                .filter(|hit| hit.clip.contains(hit.center))
                .collect();
            assert_eq!(
                badges.len(),
                2,
                "one badge per local branch: {:?}",
                d.visible_labels()
            );
            for badge in badges {
                assert!(
                    badge.center.x < sidebar_right,
                    "badge at x={} is past the sidebar edge {sidebar_right}",
                    badge.center.x
                );
            }
        },
    );
}

/// The "Show N more / Browse All..." row under a long pull request list used to be wider than
/// the sidebar; it widened the scroll content, so the submodule badges below it were drawn
/// past the sidebar's edge and cut.
#[test]
fn e2e_pull_request_more_row_keeps_submodule_badges_inside_the_sidebar() {
    run_isolated(
        "e2e_pull_request_more_row_keeps_submodule_badges_inside_the_sidebar",
        |area| {
            let child = area.join("child");
            fs::create_dir(&child).unwrap();
            git(&child, &["init", "-q", "-b", "main"]);
            git(&child, &["config", "user.name", "Tester"]);
            git(&child, &["config", "user.email", "test@example.com"]);
            fs::write(child.join("lib.txt"), "lib\n").unwrap();
            git(&child, &["add", "lib.txt"]);
            git(&child, &["commit", "-qm", "child"]);

            let repo = fixture_repo(area);
            git(&repo, &["config", "protocol.file.allow", "always"]);
            ctrlgit_core::ops::add_submodule(
                &repo.to_string_lossy(),
                &child.to_string_lossy(),
                "deps/child",
                Some("main"),
            )
            .expect("add submodule");

            for width in [160.0, 240.0] {
                let mut d = Driver::open_with(&repo, |app| app.config.sidebar_width = width);
                d.run_until("submodule listed", |app| {
                    app.repo_state
                        .as_ref()
                        .is_some_and(|r| !r.submodules.is_empty())
                });
                d.app.sidebar_state.forge_provider = ctrlgit_core::ForgeProvider::GitHub;
                d.app.sidebar_state.pull_requests_loading = false;
                d.app.sidebar_state.pull_requests_error = None;
                d.app.sidebar_state.pull_requests_open = true;
                d.app.sidebar_state.pull_requests_filter_state = Some("open".to_string());
                d.app.sidebar_state.pull_requests_limit = Some(3);
                d.app.sidebar_state.pull_requests = (1..=10)
                    .map(|n| ctrlgit_core::PullRequestItem {
                        number: n,
                        title: format!("Pull request {n}"),
                        head_ref: format!("feature/{n}"),
                        base_ref: "main".to_string(),
                        author: "alice".to_string(),
                        state: ctrlgit_core::PullRequestState::Open,
                        url: String::new(),
                        updated_at: String::new(),
                        is_draft: false,
                    })
                    .collect();
                d.settle();

                let sidebar_right = d.app.config.sidebar_width;
                assert!(
                    d.texts.iter().any(|hit| hit.text.starts_with("➕")),
                    "expected the show-more button at width {width}: {:?}",
                    d.visible_labels()
                );
                let badges: Vec<&TextHit> = d
                    .texts
                    .iter()
                    .filter(|hit| matches!(hit.text.as_str(), "synced" | "✓"))
                    .collect();
                assert_eq!(
                    badges.len(),
                    1,
                    "one submodule badge at width {width}: {:?}",
                    d.visible_labels()
                );
                for hit in badges
                    .iter()
                    .copied()
                    .chain(d.texts.iter().filter(|hit| hit.text.starts_with("➕")))
                {
                    assert!(
                        hit.rect.right() <= sidebar_right,
                        "`{}` ends at x={} past the sidebar edge {sidebar_right} (width {width})",
                        hit.text,
                        hit.rect.right()
                    );
                }
            }
        },
    );
}

#[test]
fn e2e_graph_is_drawn_after_reopening_a_repository() {
    run_isolated("e2e_graph_is_drawn_after_reopening_a_repository", |area| {
        let repo = fixture_repo(area);
        let other = area.join("other");
        fs::create_dir_all(&other).expect("create second repository");
        git(&other, &["init", "-q", "-b", "main"]);
        git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
        fs::write(other.join("x.txt"), "x\n").expect("write x.txt");
        git(&other, &["add", "-A"]);
        git(&other, &["commit", "-qm", "other"]);
        fs::write(other.join("x.txt"), "x changed\n").expect("edit x.txt");

        let mut d = Driver::open(&repo);
        let repo_root = d.app.repo_root.clone();
        let graph_drawn = |app: &CtrlGitApp| {
            app.repo_state.as_ref().is_some_and(|state| {
                state.root == app.repo_root
                    && !app.is_refreshing
                    && app.graph_state.layouts.len() == state.rows.len() + 1
            })
        };
        d.run_until("the graph of the first repository", graph_drawn);

        // Opening the repository that is already shown.
        d.app.open_repository(repo_root.clone());
        d.run_until("the graph after reopening the same repository", graph_drawn);

        // Leaving for another repository and returning before it was ever drawn.
        d.app.open_repository(other.to_string_lossy().to_string());
        d.app.open_repository(repo_root);
        d.run_until(
            "the graph after returning to a cached repository",
            graph_drawn,
        );
    });
}

/// Adds a commit on a new branch `name` without touching the fixture's uncommitted change, and
/// returns to `main`.
fn commit_on_branch(repo: &Path, name: &str, file: &str) -> String {
    git(repo, &["stash", "-q"]);
    git(repo, &["checkout", "-q", "-b", name]);
    fs::write(repo.join(file), format!("{name}\n")).expect("write branch file");
    git(repo, &["add", "--", file]);
    git(repo, &["commit", "-qm", &format!("{name} work")]);
    git(repo, &["checkout", "-q", "main"]);
    git(repo, &["stash", "pop", "-q"]);
    git_stdout(repo, &["rev-parse", name]).trim().to_string()
}

fn current_branch_is(name: &'static str) -> impl Fn(&CtrlGitApp) -> bool {
    move |app| app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some(name)
}

#[test]
fn e2e_graph_branch_label_menu_renames_the_branch() {
    run_isolated("e2e_graph_branch_label_menu_renames_the_branch", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["branch", "topic"]);
        let mut d = Driver::open(&repo);

        // The commit menu offers rename for each local branch on the commit.
        d.context_click_label("second");
        assert!(
            d.has("✏ Rename branch 'topic'..."),
            "{:?}",
            d.visible_labels()
        );
        d.key(Key::Escape, Modifiers::NONE);

        // The label's own menu shows the branch's actions, rename included. topic is on main's
        // commit, counted after main's label: hovering it lists both.
        let main = d.target("Branch label main").expect("main label");
        hover(&mut d, main);
        d.context_click_label("Branch label topic");
        assert!(d.has("✓ Checkout Branch"));
        assert!(d.has("🗑 Delete Branch"));
        d.click_label("✏ Rename Branch...");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::RenameBranch { .. })
        ));
        d.type_text("renamed");
        d.click_label("Rename Branch");
        d.run_until("the branch to be renamed", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.branches.iter().any(|b| b.name == "renamed"))
        });
        assert!(
            git_stdout(&repo, &["branch", "--list", "topic"])
                .trim()
                .is_empty()
        );
    });
}

#[test]
fn e2e_graph_branch_label_checks_out_on_double_click_only() {
    run_isolated(
        "e2e_graph_branch_label_checks_out_on_double_click_only",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "topic", "HEAD~1"]);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);

            d.click_label("Branch label topic");
            assert!(
                d.app.selected_hashes.contains(&base),
                "a single click selects the commit"
            );
            assert_eq!(
                d.app.repo_state.as_ref().and_then(|r| r.branch.as_deref()),
                Some("main")
            );

            let pos = d.target("Branch label topic").expect("topic label");
            d.double_click(pos);
            d.run_until(
                "the double-clicked branch to be checked out",
                current_branch_is("topic"),
            );
        },
    );
}

#[test]
fn e2e_dragging_a_graph_label_onto_a_sidebar_branch_offers_fast_forward() {
    run_isolated(
        "e2e_dragging_a_graph_label_onto_a_sidebar_branch_offers_fast_forward",
        |area| {
            let repo = fixture_repo(area);
            let topic = commit_on_branch(&repo, "topic", "topic.txt");
            let mut d = Driver::open(&repo);

            d.drag_label_onto("Branch label topic", "Local branch main");
            let menu = d
                .app
                .branch_drop_menu
                .as_ref()
                .expect("drop menu opens where released");
            assert_eq!(
                (menu.source.as_str(), menu.target.as_str()),
                ("topic", "main")
            );
            assert!(d.has("Merge 'topic' into 'main'"));
            d.click_label("⏩ Fast-forward 'main' to 'topic'");
            d.run_until("main to be fast-forwarded", |app| {
                app.branch_drop_menu.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.head.clone())
                        .as_deref()
                        == Some(topic.as_str())
            });
            assert_eq!(git_stdout(&repo, &["rev-parse", "main"]).trim(), topic);
            assert!(repo.join("dir/b.txt").exists());
        },
    );
}

#[test]
fn e2e_dragging_a_sidebar_branch_onto_a_graph_label_merges_diverged_branches() {
    run_isolated(
        "e2e_dragging_a_sidebar_branch_onto_a_graph_label_merges_diverged_branches",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "topic", "topic.txt");
            git(&repo, &["stash", "-q"]);
            fs::write(repo.join("main.txt"), "main\n").expect("write main file");
            git(&repo, &["add", "--", "main.txt"]);
            git(&repo, &["commit", "-qm", "main work"]);
            git(&repo, &["stash", "pop", "-q"]);
            let mut d = Driver::open(&repo);

            d.drag_label_onto("Local branch topic", "Branch label main");
            assert!(d.app.branch_drop_menu.is_some(), "{:?}", d.visible_labels());
            assert!(
                !d.has("⏩ Fast-forward 'main' to 'topic'"),
                "diverged branches cannot be fast-forwarded"
            );
            assert!(d.has("Rebase 'main' onto 'topic'"));
            d.click_label("Merge 'topic' into 'main'");
            d.run_until("the merge to finish", |app| {
                app.branch_drop_menu.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });
            let merged = Command::new("git")
                .args(["merge-base", "--is-ancestor", "topic", "main"])
                .current_dir(&repo)
                .status()
                .expect("run git merge-base");
            assert!(merged.success(), "main now contains topic");
        },
    );
}

#[test]
fn e2e_drop_menu_is_dismissed_with_escape() {
    run_isolated("e2e_drop_menu_is_dismissed_with_escape", |area| {
        let repo = fixture_repo(area);
        let topic = commit_on_branch(&repo, "topic", "topic.txt");
        let mut d = Driver::open(&repo);
        d.drag_label_onto("Local branch topic", "Local branch main");
        assert!(d.app.branch_drop_menu.is_some());
        d.key(Key::Escape, Modifiers::NONE);
        assert!(d.app.branch_drop_menu.is_none());
        assert_ne!(
            git_stdout(&repo, &["rev-parse", "main"]).trim(),
            topic,
            "nothing ran"
        );
    });
}

#[test]
fn e2e_dragging_local_branch_onto_remote_branch_pushes_changes() {
    run_isolated(
        "e2e_dragging_local_branch_onto_remote_branch_pushes_changes",
        |area| {
            let bare = area.join("origin.git");
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "DND E2E"]);
            git(&repo, &["config", "user.email", "dnd@example.invalid"]);

            fs::write(repo.join("file.txt"), "hello\n").expect("write file");
            git(&repo, &["add", "file.txt"]);
            git(&repo, &["commit", "-qm", "initial"]);

            let bare_str = bare.to_str().unwrap();
            git(&repo, &["remote", "add", "origin", bare_str]);
            git(&repo, &["push", "-u", "origin", "main"]);

            // Create a local feature branch with a new commit
            git(&repo, &["checkout", "-qb", "feat-dnd"]);
            fs::write(repo.join("feat.txt"), "feat content\n").unwrap();
            git(&repo, &["add", "feat.txt"]);
            git(&repo, &["commit", "-qm", "exclusive feat"]);
            let feat_hash = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();

            // Checkout main so feat-dnd is not active
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("file1.txt"), "wip\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("origin remotes are loaded", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remote_branches.iter().any(|rb| rb.name == "origin/main"))
            });
            d.settle();

            // Drag local feat-dnd onto remote origin/main
            d.drag_label_onto("Local branch feat-dnd", "Remote branch origin/main");
            let menu = d
                .app
                .branch_drop_menu
                .as_ref()
                .expect("drop menu opens for local onto remote");
            assert_eq!(
                (menu.source.as_str(), menu.target.as_str()),
                ("feat-dnd", "origin/main")
            );
            assert!(d.has("🚀 Push 'feat-dnd' to 'origin/main'"));
            assert!(d.has("🔗 Push 'feat-dnd' and set upstream to 'origin/main'"));
            assert!(d.has("🔍 Compare 'feat-dnd' with 'origin/main'"));

            // Click push
            d.click_label("🚀 Push 'feat-dnd' to 'origin/main'");
            d.run_until("push job to complete", |app| {
                app.branch_drop_menu.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });

            // Verify origin/main has been updated to feat_hash
            let remote_main_hash = git_stdout(&bare, &["rev-parse", "main"]).trim().to_string();
            assert_eq!(
                remote_main_hash, feat_hash,
                "feat commit must be pushed to origin/main"
            );
        },
    );
}

#[test]
fn e2e_rebase_local_branch_onto_remote_branch_via_dnd() {
    run_isolated(
        "e2e_rebase_local_branch_onto_remote_branch_via_dnd",
        |area| {
            let bare = area.join("origin.git");
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "Rebase DND"]);
            git(
                &repo,
                &["config", "user.email", "rebase-dnd@example.invalid"],
            );

            fs::write(repo.join("base.txt"), "base commit A\n").expect("write base");
            git(&repo, &["add", "base.txt"]);
            git(&repo, &["commit", "-qm", "commit A"]);

            let bare_str = bare.to_str().unwrap();
            git(&repo, &["remote", "add", "origin", bare_str]);
            git(&repo, &["push", "-u", "origin", "main"]);

            // Create commit B on main and push to origin
            fs::write(repo.join("b.txt"), "commit B on main\n").expect("write b");
            git(&repo, &["add", "b.txt"]);
            git(&repo, &["commit", "-qm", "commit B"]);
            git(&repo, &["push", "origin", "main"]);

            // Create local branch feature based on commit A (HEAD~1)
            git(&repo, &["checkout", "-q", "HEAD~1", "-b", "feature"]);
            fs::write(repo.join("feat.txt"), "feat commit C\n").expect("write feat");
            git(&repo, &["add", "feat.txt"]);
            git(&repo, &["commit", "-qm", "commit C"]);

            // Switch to a third branch so feature is NOT active
            git(&repo, &["checkout", "-qb", "other"]);
            fs::write(repo.join("wip.txt"), "wip\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("origin remotes are loaded", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remote_branches.iter().any(|rb| rb.name == "origin/main"))
            });
            d.settle();

            // Drag local branch feature onto remote branch origin/main
            d.drag_label_onto("Local branch feature", "Remote branch origin/main");
            let menu = d
                .app
                .branch_drop_menu
                .as_ref()
                .expect("drop menu must open for local onto remote");
            assert_eq!(
                (menu.source.as_str(), menu.target.as_str()),
                ("feature", "origin/main")
            );

            // Both rebase, merge, push and compare are offered
            assert!(d.has("Rebase 'feature' onto 'origin/main'"));
            assert!(d.has("Merge 'origin/main' into 'feature'"));
            assert!(d.has("🚀 Push 'feature' to 'origin/main'"));

            // Click Rebase
            d.click_label("Rebase 'feature' onto 'origin/main'");
            d.run_until("rebase job to complete", |app| {
                app.branch_drop_menu.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });

            // Verify feature has been rebased onto origin/main
            let feature_log = git_stdout(&repo, &["log", "--oneline", "feature", "-3"]);
            assert!(
                feature_log.contains("commit C"),
                "feature commit must be kept"
            );
            assert!(
                feature_log.contains("commit B"),
                "commit B from origin/main must be in feature history"
            );
            assert!(
                feature_log.contains("commit A"),
                "base commit A must be in feature history"
            );
        },
    );
}

#[test]
fn e2e_solo_mode_has_a_visible_exit_button() {
    run_isolated("e2e_solo_mode_has_a_visible_exit_button", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["branch", "topic", "HEAD~1"]);
        let mut d = Driver::open(&repo);

        d.context_click_label("Branch label topic");
        d.click_label("🎯 Solo this Branch in Graph");
        d.run_until("solo mode", |app| {
            app.solo_ref.as_deref() == Some("refs/heads/topic") && !app.is_refreshing
        });
        d.settle();
        // The branch's menu now offers the way out too.
        d.context_click_label("Branch label topic");
        assert!(d.has("✕ Show All Branches (exit solo)"));
        d.key(Key::Escape, Modifiers::NONE);

        d.click_label("✕ Show All Branches");
        assert!(d.app.solo_ref.is_none());
    });
}

/// Commits `file` on the checked-out branch with committer date `date`, so the graph's order
/// does not depend on commits made within the same second.
fn commit_at(repo: &Path, date: &str, file: &str) -> String {
    fs::write(repo.join(file), format!("{file} {date}\n")).expect("write commit file");
    git(repo, &["add", "--", file]);
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["commit", "-qm", &format!("{file} work")])
        .env("GIT_COMMITTER_DATE", date)
        .env("GIT_AUTHOR_DATE", date)
        .output()
        .expect("run git commit");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    git_stdout(repo, &["rev-parse", "HEAD"]).trim().to_string()
}

/// Every row hash of the graph, newest first.
fn graph_hashes(app: &CtrlGitApp) -> Vec<String> {
    app.repo_state
        .as_ref()
        .map(|r| r.rows.iter().map(|row| row.hash.clone()).collect())
        .unwrap_or_default()
}

/// The graph shows what the solo setting asks for, solo or not, and nothing is loading.
fn solo_loaded(app: &CtrlGitApp) -> bool {
    !app.is_refreshing
        && !app.pending_full_refresh
        && app
            .repo_state
            .as_ref()
            .is_some_and(|r| r.scope.is_some() == app.solo_ref.is_some())
}

#[test]
fn e2e_graph_is_laid_out_again_after_every_history_reload() {
    run_isolated(
        "e2e_graph_is_laid_out_again_after_every_history_reload",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "topic", "topic.txt");
            let mut d = Driver::open(&repo);
            d.settle();
            assert_eq!(d.app.graph_state.max_lanes, 2);

            // A reload can bring rows that start at the same commit, with the same count and HEAD
            // (solo mode on the newest branch of a history longer than the commit limit): what
            // the graph shows must come from the new rows, never from the old layout.
            d.app.graph_state.max_lanes = 99;
            d.app.refresh_state();
            d.run_until("the reload", solo_loaded);
            d.settle();
            assert_eq!(d.app.graph_state.max_lanes, 2);
        },
    );
}

/// The fixture with 700 commits more on main, over a side branch forked at the bottom and
/// merged at the top, so a lane stays open across every page the graph loads.
fn long_history_repo(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    let mut import = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    let mut stream = String::new();
    let date = 1_900_000_000;
    stream.push_str(&format!(
        "commit refs/heads/side\nmark :1\ncommitter E2E <e2e@example.invalid> {date} +0000\ndata 4\nside\nfrom refs/heads/main^0\n\n"
    ));
    for i in 0..700 {
        let message = format!("main {i}");
        let from = if i == 0 {
            "from refs/heads/main^0\n".to_string()
        } else {
            String::new()
        };
        stream.push_str(&format!(
            "commit refs/heads/main\nmark :{}\ncommitter E2E <e2e@example.invalid> {} +0000\ndata {}\n{message}\n{from}\n",
            i + 2,
            date + 60 * (i + 1),
            message.len()
        ));
    }
    stream.push_str(&format!(
        "commit refs/heads/main\ncommitter E2E <e2e@example.invalid> {} +0000\ndata 5\nmerge\nfrom :701\nmerge :1\n\n",
        date + 60 * 702
    ));
    use std::io::Write;
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());

    repo
}

#[test]
fn e2e_scrolling_to_the_end_of_the_graph_appends_pages_without_reading_the_history_again() {
    run_isolated(
        "e2e_scrolling_to_the_end_of_the_graph_appends_pages_without_reading_the_history_again",
        |area| {
            let repo = long_history_repo(area);
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.settle();
            assert_eq!(d.app.repo_state.as_ref().unwrap().rows.len(), 50);
            let refreshes = d.app.refresh_epoch;

            d.step(vec![Event::PointerMoved(pos2(
                VIEWPORT.x / 2.0,
                VIEWPORT.y / 2.0,
            ))]);
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while d.app.repo_state.as_ref().is_some_and(|r| r.has_more) {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the end of the history was not reached"
                );
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -100_000.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                std::thread::sleep(Duration::from_millis(5));
            }
            d.settle();
            assert_eq!(
                d.app.refresh_epoch, refreshes,
                "the pages were appended, not read again whole"
            );

            let state = d.app.repo_state.as_ref().unwrap();
            let full = ctrlgit_core::repo::assemble_repo_state(
                &d.app.repo_root,
                10_000,
                None,
                None,
                &CtrlGitConfig::default(),
            )
            .expect("read the whole history");
            let hashes = |rows: &[Row]| rows.iter().map(|r| r.hash.clone()).collect::<Vec<_>>();
            assert_eq!(hashes(&state.rows), hashes(&full.rows));
            assert_eq!(
                state.rows.len(),
                704,
                "the fixture's 2, the side branch's, 700 and the merge"
            );
            assert_eq!(
                d.app.commit_limit, 1050,
                "a full read later keeps every row shown"
            );

            let stashes = state.stashes.iter().map(|s| s.hash.clone()).collect();
            let laid_out = crate::graph::lanes::compute_graph_lanes(
                &state.rows,
                state.head.as_deref(),
                state.changes > 0,
                &stashes,
            );
            assert_eq!(
                d.app.graph_state.layouts, laid_out,
                "the lanes continue across the pages"
            );
            assert_eq!(
                d.app.graph_state.max_lanes,
                crate::graph::lanes::max_lane_count(&laid_out)
            );
            assert_eq!(d.app.graph_state.max_lanes, 2);
            assert_eq!(d.app.graph_state.hash_to_idx.len(), 704);
            assert_eq!(d.app.graph_state.hash_to_idx[&state.rows[703].hash], 703);
        },
    );
}

#[test]
fn e2e_selecting_a_commit_past_the_loaded_rows_loads_the_pages_up_to_it() {
    run_isolated(
        "e2e_selecting_a_commit_past_the_loaded_rows_loads_the_pages_up_to_it",
        |area| {
            let repo = long_history_repo(area);
            let fork = git_output(&repo, &["rev-parse", "main~701"])
                .trim()
                .to_string();
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.settle();
            let refreshes = d.app.refresh_epoch;
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .unwrap()
                    .rows
                    .iter()
                    .all(|r| r.hash != fork)
            );

            d.app.select_commit(fork.clone());
            d.run_until("the commit's page", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.iter().any(|row| row.hash == fork))
            });
            d.settle();
            assert_eq!(
                d.app.refresh_epoch, refreshes,
                "the rows up to it were appended"
            );
            assert!(d.app.selected_hashes.contains(&fork));
            let state = d.app.repo_state.as_ref().unwrap();
            let full = ctrlgit_core::repo::assemble_repo_state(
                &d.app.repo_root,
                d.app.commit_limit,
                None,
                None,
                &CtrlGitConfig::default(),
            )
            .expect("read the history up to the commit limit");
            let hashes = |rows: &[Row]| rows.iter().map(|r| r.hash.clone()).collect::<Vec<_>>();
            assert_eq!(hashes(&state.rows), hashes(&full.rows));
            assert_eq!(state.has_more, full.has_more);
        },
    );
}

#[test]
fn e2e_solo_mode_lays_out_only_the_branch() {
    run_isolated("e2e_solo_mode_lays_out_only_the_branch", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "-q"]);
        git(&repo, &["checkout", "-q", "-b", "topic"]);
        let topic = commit_at(&repo, "2030-01-01T10:00:00", "topic.txt");
        git(&repo, &["checkout", "-q", "main"]);
        let newest = commit_at(&repo, "2030-01-02T10:00:00", "main.txt");
        git(&repo, &["stash", "pop", "-q"]);

        let mut d = Driver::open(&repo);
        d.settle();
        assert_eq!(d.app.graph_state.max_lanes, 2);

        d.context_click_label("Branch label main");
        d.click_label("🎯 Solo this Branch in Graph");
        d.run_until("solo mode on main", solo_loaded);
        d.settle();
        let rows = graph_hashes(&d.app);
        assert_eq!(rows.first(), Some(&newest));
        assert!(
            !rows.contains(&topic),
            "topic's commit is not main's history: {rows:?}"
        );
        assert_eq!(d.app.graph_state.max_lanes, 1, "one lane for one branch");
        assert!(!d.has("Branch label topic"), "{:?}", d.visible_labels());
    });
}

#[test]
fn e2e_solo_mode_shows_the_upstream_and_hides_other_branches() {
    run_isolated(
        "e2e_solo_mode_shows_the_upstream_and_hides_other_branches",
        |area| {
            let repo = fixture_repo(area);
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = area.join("origin.git");
            git(
                &repo,
                &["remote", "add", "origin", &remote.to_string_lossy()],
            );
            git(&repo, &["push", "-q", "-u", "origin", "main"]);
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "-b", "topic"]);
            commit_at(&repo, "2030-01-01T10:00:00", "topic.txt");
            // origin/topic has a commit topic has not pulled yet.
            let pushed = commit_at(&repo, "2030-01-02T10:00:00", "pushed.txt");
            git(&repo, &["push", "-q", "-u", "origin", "topic"]);
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            git(&repo, &["checkout", "-q", "main"]);
            // A branch of its own, newer than everything else.
            git(&repo, &["checkout", "-q", "-b", "other"]);
            let other = commit_at(&repo, "2030-01-03T10:00:00", "other.txt");
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["stash", "pop", "-q"]);

            let mut d = Driver::open(&repo);
            d.settle();
            d.context_click_label("Branch label topic");
            d.click_label("🎯 Solo this Branch in Graph");
            d.run_until("solo mode on topic", solo_loaded);
            d.settle();

            let rows = graph_hashes(&d.app);
            assert!(
                rows.contains(&pushed),
                "the upstream's commit stays in view: {rows:?}"
            );
            assert!(
                !rows.contains(&other),
                "another branch's commit is hidden: {rows:?}"
            );
            let labels = d.visible_labels();
            assert!(d.has("Branch label topic"), "{labels:?}");
            assert!(d.has("Remote branch label origin/topic"), "{labels:?}");
            // main and origin/main point into topic's history, but they are other branches.
            assert!(!d.has("Branch label main"), "{labels:?}");
            assert!(!d.has("Remote branch label origin/main"), "{labels:?}");
            assert!(
                d.app.graph_state.worktrees_by_hash.is_empty(),
                "the worktree of main is not labelled either"
            );

            d.click_label("✕ Show All Branches");
            d.run_until("every branch again", solo_loaded);
            d.settle();
            assert!(graph_hashes(&d.app).contains(&other));
            assert!(d.has("Branch label main"));
        },
    );
}

#[test]
fn e2e_remote_branch_labels_never_vanish_in_a_narrow_graph() {
    run_isolated(
        "e2e_remote_branch_labels_never_vanish_in_a_narrow_graph",
        |area| {
            let repo = fixture_repo(area);
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = area.join("origin.git");
            git(
                &repo,
                &["remote", "add", "origin", &remote.to_string_lossy()],
            );
            git(&repo, &["push", "-q", "-u", "origin", "main"]);
            // A second name for main's commit on the remote, tracked by no branch.
            git(
                &repo,
                &[
                    "push",
                    "-q",
                    "origin",
                    "main:refs/heads/a-rather-long-release-branch",
                ],
            );
            ctrlgit_core::ops::fetch(&repo.to_string_lossy(), true).expect("fetch remote branches");

            let mut d = Driver::open(&repo);
            d.settle();
            let labels = d.visible_labels();
            // origin/main is main's upstream on the same commit: a cloud on main's own label.
            assert!(d.has("Branch label main"), "{labels:?}");
            assert!(!d.has("Remote branch label origin/main"), "{labels:?}");
            // The other one is counted next to it instead of dropped.
            assert!(d.has("1 more labels"), "{labels:?}");
            assert!(
                !d.has("Remote branch label origin/a-rather-long-release-branch"),
                "{labels:?}"
            );
        },
    );
}

/// A repository whose checked-out commit has the branch `main`, another branch and a tag.
fn repo_with_three_labels_on_head(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["branch", "topic"]);
    git(&repo, &["tag", "v1.0"]);
    repo
}

/// Moves the pointer without clicking, as hovering does.
fn hover(d: &mut Driver, pos: Pos2) {
    d.step(vec![Event::PointerMoved(pos)]);
    d.settle();
}

#[test]
fn e2e_branch_tag_column_shows_the_first_label_and_opens_every_label_on_hover() {
    run_isolated(
        "e2e_branch_tag_column_shows_the_first_label_and_opens_every_label_on_hover",
        |area| {
            let repo = repo_with_three_labels_on_head(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let labels = d.visible_labels();
            // The checked-out branch first, the others counted next to it.
            assert!(d.has("Branch label main"), "{labels:?}");
            assert!(d.has("2 more labels"), "{labels:?}");
            assert!(!d.has("Branch label topic"), "{labels:?}");
            assert!(!d.has("Tag label v1.0"), "{labels:?}");
            // In their own column, left of the graph, not in the commit message.
            let main = d.target("Branch label main").expect("main label");
            let header = d.text_center("BRANCH / TAG").expect("the column's header");
            let subject = d.text_center("second").expect("the commit's message");
            assert!(
                (main.x - header.x).abs() < 80.0 && main.x < subject.x - 60.0,
                "{main:?} {header:?} {subject:?}"
            );

            hover(&mut d, main);
            let labels = d.visible_labels();
            assert!(d.has("Branch label topic"), "{labels:?}");
            assert!(d.has("Tag label v1.0"), "{labels:?}");
            // Each label of the list has its own menu, and the list stays open while it is open.
            d.context_click_label("Branch label topic");
            assert!(d.has("✏ Rename Branch..."), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.has("Tag label v1.0"), "{:?}", d.visible_labels());

            // Away from it, the list closes.
            hover(&mut d, subject);
            assert!(!d.has("Branch label topic"), "{:?}", d.visible_labels());
            assert!(d.has("Branch label main"));
        },
    );
}

#[test]
fn e2e_a_collapsed_branch_tag_column_still_shows_that_a_commit_has_labels() {
    run_isolated(
        "e2e_a_collapsed_branch_tag_column_still_shows_that_a_commit_has_labels",
        |area| {
            let repo = repo_with_three_labels_on_head(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.graph_state.refs_width = crate::graph::canvas::MIN_REFS_COLUMN_WIDTH;
            });
            d.settle();
            // One chip with the number of labels in place of the name and the counter.
            let labels = d.visible_labels();
            assert!(d.has("Branch label main"), "{labels:?}");
            assert!(!d.has("2 more labels"), "{labels:?}");
            let main = d.target("Branch label main").expect("main label");
            assert!(
                d.texts
                    .iter()
                    .any(|t| t.text == "3" && t.rect.contains(main)),
                "{labels:?}"
            );

            hover(&mut d, main);
            let labels = d.visible_labels();
            assert!(d.has("Branch label topic"), "{labels:?}");
            assert!(d.has("Tag label v1.0"), "{labels:?}");
            // The whole names, though the column is narrower than any of them.
            assert!(labels.iter().any(|l| l == "topic"), "{labels:?}");
        },
    );
}

#[test]
fn e2e_hiding_the_branch_tag_column_puts_the_labels_before_the_message() {
    run_isolated(
        "e2e_hiding_the_branch_tag_column_puts_the_labels_before_the_message",
        |area| {
            let repo = repo_with_three_labels_on_head(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let header = d.text_center("BRANCH / TAG").expect("the column's header");
            d.click_with(header, PointerButton::Secondary);
            d.click_label("Branch / Tag");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(!d.app.graph_state.show_refs);
            assert!(
                !d.app.config.show_refs,
                "the choice is saved with the other columns"
            );
            assert!(d.text_center("BRANCH / TAG").is_none());

            let labels = d.visible_labels();
            assert!(d.has("Branch label main"), "{labels:?}");
            assert!(d.has("2 more labels"), "{labels:?}");
            let main = d.target("Branch label main").expect("main label");
            let subject = d.text_center("second").expect("the commit's message");
            assert!(
                main.x < subject.x && (subject.y - main.y).abs() < 2.0,
                "{main:?} {subject:?}"
            );
        },
    );
}

#[test]
fn e2e_solo_mode_on_a_remote_branch_shows_its_history() {
    run_isolated(
        "e2e_solo_mode_on_a_remote_branch_shows_its_history",
        |area| {
            let repo = fixture_repo(area);
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = area.join("origin.git");
            git(
                &repo,
                &["remote", "add", "origin", &remote.to_string_lossy()],
            );
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            let feature = commit_at(&repo, "2030-01-01T10:00:00", "feature.txt");
            git(&repo, &["push", "-q", "origin", "feature"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["branch", "-q", "-D", "feature"]);
            let newer = commit_at(&repo, "2030-01-02T10:00:00", "main.txt");
            git(&repo, &["stash", "pop", "-q"]);

            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.remotes_open = true);
            d.settle();
            d.context_click_label("Remote branch origin/feature");
            d.click_label("🎯 Solo this Branch in Graph");
            d.run_until("solo mode on origin/feature", solo_loaded);
            d.settle();

            let rows = graph_hashes(&d.app);
            assert_eq!(rows.first(), Some(&feature), "{rows:?}");
            assert!(!rows.contains(&newer), "{rows:?}");
            assert!(d.has("✕ Show All Branches"), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn e2e_solo_mode_ends_when_the_branch_is_deleted() {
    run_isolated("e2e_solo_mode_ends_when_the_branch_is_deleted", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["branch", "topic", "HEAD~1"]);
        let mut d = Driver::open(&repo);
        d.settle();
        d.context_click_label("Branch label topic");
        d.click_label("🎯 Solo this Branch in Graph");
        d.run_until("solo mode on topic", solo_loaded);

        git(&repo, &["branch", "-q", "-D", "topic"]);
        d.app.refresh_state();
        d.run_until("solo mode to end", |app| {
            app.solo_ref.is_none() && solo_loaded(app)
        });
        assert_eq!(graph_hashes(&d.app).len(), 2, "every commit again");
    });
}

#[test]
fn e2e_force_delete_dialog_keeps_its_buttons_apart_for_long_names() {
    run_isolated(
        "e2e_force_delete_dialog_keeps_its_buttons_apart_for_long_names",
        |area| {
            let repo = fixture_repo(area);
            let long = "feature/GEN-4066_CDD_r42205_integration_with_a_much_longer_suffix";
            commit_on_branch(&repo, long, "long.txt");
            let mut d = Driver::open(&repo);

            d.context_click_label(&format!("Local branch {long}"));
            d.click_label("🗑 Delete Branch");
            // `git branch -d` runs in the background and refuses; the dialog then offers -D.
            d.run_until("the unmerged branch to offer -D", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::DeleteBranchConfirm { unmerged: true, .. })
                )
            });
            // A window shows from its second frame; the first one measures it.
            d.settle();
            let cancel = d.target("Cancel (Esc)").expect("cancel button");
            let force = d.target("Force Delete (-D)").expect("force delete button");
            assert!((force.y - cancel.y).abs() < 4.0, "buttons share a row");
            assert!(
                force.x - cancel.x > 120.0,
                "buttons do not overlap: {cancel:?} {force:?}"
            );
            assert!(force.x < VIEWPORT.x, "button stays on screen");

            d.click_label("Force Delete (-D)");
            d.run_until("the branch to be deleted", |app| {
                app.prompt_modal.is_none() && app.local_jobs_pending == 0
            });
            assert!(
                git_stdout(&repo, &["branch", "--list", long])
                    .trim()
                    .is_empty()
            );
        },
    );
}

#[test]
fn e2e_fetch_button_arrow_chooses_the_default_operation() {
    run_isolated(
        "e2e_fetch_button_arrow_chooses_the_default_operation",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert!(d.has("Fetch"));

            d.click_label("Fetch options");
            for option in [
                "Fetch All",
                "Pull (as set in Settings)",
                "Pull (fast-forward only)",
                "Pull (rebase)",
            ] {
                assert!(
                    d.has(&format!("○  {option}")) || d.has(&format!("◉  {option}")),
                    "{option}"
                );
            }
            d.click_label("○  Pull (fast-forward only)");
            assert_eq!(d.app.config.toolbar_fetch_action, "pullFfOnly");
            assert!(d.has("Pull") && !d.has("Fetch"), "the button now pulls");

            // The fixture has no remote, so the pull fails, but it is the chosen variant that ran.
            d.click_label("Pull");
            d.run_until("the pull to finish", |app| {
                !app.git_action_running() && !app.is_refreshing
            });
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|m| m.0.clone())
                .unwrap_or_default();
            assert!(status.contains("Pull (fast-forward only)"), "{status}");
        },
    );
}

#[test]
fn e2e_toolbar_undo_then_redo_restores_the_commit() {
    run_isolated("e2e_toolbar_undo_then_redo_restores_the_commit", |area| {
        let repo = fixture_repo(area);
        let second = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
            .trim()
            .to_string();
        let mut d = Driver::open(&repo);
        assert!(!d.app.redo_available, "Redo starts disabled");
        assert!(
            d.has("Redo") && d.has("Branch") && d.has("Publish"),
            "{:?}",
            d.visible_labels()
        );
        assert!(
            d.widget_matches("Terminal")
                .iter()
                .any(|w| w.center.y < TOOLBAR_HEIGHT + 60.0),
            "Terminal sits in the toolbar"
        );

        // Both run on the Git worker, off the UI thread.
        d.click_label("Undo");
        d.run_until("the undo", |app| app.local_jobs_pending == 0);
        assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]).trim(), base);
        assert!(d.app.redo_available);
        d.click_label("Redo");
        d.run_until("the redo", |app| app.local_jobs_pending == 0);
        assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]).trim(), second);
        assert!(!d.app.redo_available);
    });
}

#[test]
fn e2e_ctrl_enter_in_a_dialog_does_not_commit_the_message_being_written() {
    run_isolated(
        "e2e_ctrl_enter_in_a_dialog_does_not_commit_the_message_being_written",
        |area| {
            // The tag dialog creates its tag with Ctrl+Enter; the commit box took the same key
            // and committed the half-written message (docs/CODE_REVIEW_2026-11.md, 5.2).
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.click_label("Stage all");
            d.run_until("the change to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty())
            });
            d.click_label("Summary (Ctrl+Enter to commit)");
            d.type_text("half written");
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            d.context_click_label("base");
            d.click_label("🏷 Create Tag Here...");
            d.type_text("v1");
            d.key(Key::Enter, Modifiers::COMMAND);
            d.run_until("the tag", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.tags.iter().any(|t| t.name == "v1"))
                    && app.local_jobs_pending == 0
            });
            d.settle_until_still();
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);
            assert_eq!(d.app.inspector_state.commit_message, "half written");

            // From the message itself Ctrl+Enter still commits.
            // The summary is the upper of the two message fields in the inspector.
            let summary = d
                .inputs
                .iter()
                .filter(|field| field.left() > VIEWPORT.x / 2.0)
                .min_by(|a, b| a.top().total_cmp(&b.top()))
                .map(|field| field.right_center() - vec2(8.0, 0.0))
                .expect("the summary field");
            d.click(summary);
            assert!(
                d.ctx.egui_wants_keyboard_input(),
                "the summary has the keyboard"
            );
            d.type_text(" message");
            d.key(Key::Enter, Modifiers::COMMAND);
            d.run_until("the commit", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.is_empty())
                    && app.local_jobs_pending == 0
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "half written message"
            );
        },
    );
}

#[test]
fn e2e_alt_left_while_editing_a_file_moves_the_caret_and_keeps_it_open() {
    run_isolated(
        "e2e_alt_left_while_editing_a_file_moves_the_caret_and_keeps_it_open",
        |area| {
            // Alt+← is a word back in a text field (Option+← on macOS); it closed the file being
            // edited (docs/CODE_REVIEW_2026-11.md, 5.7).
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.open_file_in_editor("a.txt".into());
            d.settle_until_still();
            let text = d
                .texts
                .iter()
                .find(|hit| hit.text.contains("two"))
                .map(|hit| hit.rect.center())
                .expect("the file's text is shown");
            d.click(text);
            d.settle();
            assert!(
                d.ctx.egui_wants_keyboard_input(),
                "the editor has the keyboard"
            );
            d.key(Key::ArrowLeft, Modifiers::ALT);
            assert_eq!(d.app.editor_file_path.as_deref(), Some("a.txt"));

            // Outside the text it still goes back.
            d.ctx.memory_mut(|memory| memory.stop_text_input());
            d.settle();
            d.key(Key::ArrowLeft, Modifiers::ALT);
            assert_eq!(d.app.editor_file_path, None);
        },
    );
}

#[test]
fn e2e_ctrl_z_while_typing_does_not_undo_a_commit() {
    run_isolated("e2e_ctrl_z_while_typing_does_not_undo_a_commit", |area| {
        // Ctrl+Z in the commit message undoes the typing, as in every text field. It used to
        // also run Undo, which reset the branch to before its last commit.
        let repo = fixture_repo(area);
        let reflog = git_stdout(&repo, &["reflog", "--format=%H %gs"]);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.click_label("Summary (Ctrl+Enter to commit)");
        d.type_text("Fix typo");
        for (key, modifiers) in [
            (Key::Z, Modifiers::COMMAND),
            (Key::Y, Modifiers::COMMAND),
            (Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
        ] {
            d.key(key, modifiers);
            d.settle();
            d.run_until("no Git job to be left", |app| app.local_jobs_pending == 0);
            assert_eq!(
                git_stdout(&repo, &["reflog", "--format=%H %gs"]),
                reflog,
                "{modifiers:?}+{key:?} in the message box moved HEAD"
            );
        }
    });
}

#[test]
fn e2e_ctrl_z_outside_text_fields_still_undoes_the_last_commit() {
    run_isolated(
        "e2e_ctrl_z_outside_text_fields_still_undoes_the_last_commit",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.key(Key::Z, Modifiers::COMMAND);
            d.run_until("the undo", |app| {
                app.local_jobs_pending == 0 && app.redo_available
            });
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]).trim(), base);
        },
    );
}

#[test]
fn e2e_ctrl_z_in_the_conflict_output_keeps_the_merge() {
    run_isolated(
        "e2e_ctrl_z_in_the_conflict_output_keeps_the_merge",
        |area| {
            let repo = merge_conflict_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            assert!(d.app.inspector_state.conflict_editor.is_some());
            d.click_label("Merge output");
            assert!(d.ctx.text_edit_focused(), "the click focused the output");
            d.type_text("x");
            d.key(Key::Z, Modifiers::COMMAND);
            d.settle();
            d.run_until("no Git job to be left", |app| app.local_jobs_pending == 0);
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "HEAD"]).trim(),
                head,
                "HEAD did not move"
            );
            assert!(
                repo.join(".git/MERGE_HEAD").exists(),
                "the merge is still in progress"
            );
        },
    );
}

/// `main` and `incoming` both changed `conflict.txt`; `git merge incoming` stopped at the conflict.
fn merge_conflict_repo(area: &Path) -> PathBuf {
    merge_conflict_repo_with(
        area,
        "before\nbase\nafter\n",
        "before\ncurrent\nafter\n",
        "before\nincoming\nafter\n",
    )
}

/// `merge_conflict_repo` with these three versions of `conflict.txt`.
fn merge_conflict_repo_with(area: &Path, base: &str, current: &str, incoming: &str) -> PathBuf {
    let repo = area.join("merge");
    fs::create_dir_all(&repo).expect("create merge repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("conflict.txt"), base).expect("write base");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "incoming"]);
    fs::write(repo.join("conflict.txt"), incoming).expect("write incoming");
    git(&repo, &["commit", "-qam", "incoming change"]);
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("conflict.txt"), current).expect("write current");
    git(&repo, &["commit", "-qam", "current change"]);
    let merge = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at a conflict");
    canonical_path(&repo).expect("canonicalize merge repository")
}

fn in_merge_with_conflicts(app: &CtrlGitApp) -> bool {
    app.repo_state.as_ref().is_some_and(|repo| {
        repo.operation.as_deref() == Some("merge")
            && !repo.working.conflicts.is_empty()
            && repo.operation_detail.is_some()
    })
}

#[test]
fn e2e_merge_conflict_is_resolved_and_committed_from_the_conflicts_panel() {
    run_isolated(
        "e2e_merge_conflict_is_resolved_and_committed_from_the_conflicts_panel",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            // The right panel replaces the working-tree view while the merge is in progress.
            for label in [
                "Merge Conflicts",
                "Merging incoming into main",
                "▼ Conflicted Files (1)",
                "Commit and Merge",
                "Abort Merge",
            ] {
                assert!(d.has(label), "missing `{label}`: {:?}", d.visible_labels());
            }
            assert!(
                !d.has("Continue merge"),
                "the status bar no longer carries the operation buttons"
            );
            assert_eq!(
                d.app.inspector_state.operation_summary, "Merge branch 'incoming'",
                "the summary starts from git's prepared message"
            );

            // Open the file in the merge tool, take B and save.
            d.click_label("C conflict.txt");
            assert!(d.app.inspector_state.conflict_editor.is_some());
            let labels = d.visible_labels();
            assert!(
                labels
                    .iter()
                    .filter(|label| label.starts_with("Commit "))
                    .count()
                    >= 2
                    && d.has("main")
                    && d.has("incoming")
                    && d.widget_matches("Take all of B").len() == 1,
                "each pane names its commit and branch: {labels:?}"
            );
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("the conflict to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            assert!(d.has("▼ Resolved Files (1)"), "{:?}", d.visible_labels());

            d.app.inspector_state.operation_summary = "Merge incoming, keeping its line".into();
            d.app.inspector_state.operation_description = "B's line was kept.".into();
            d.click_label("Commit and Merge");
            d.run_until("the merge commit", |app| {
                !app.git_action_running()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%B"]).trim(),
                "Merge incoming, keeping its line\n\nB's line was kept."
            );
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read merged file"),
                "before\nincoming\nafter\n"
            );
            d.settle();
            assert!(
                !d.has("Merge Conflicts"),
                "the panel goes away once the merge is done"
            );
        },
    );
}

#[test]
fn e2e_opening_and_saving_a_conflict_runs_only_git_add() {
    run_isolated(
        "e2e_opening_and_saving_a_conflict_runs_only_git_add",
        |area| {
            // On Windows a git process can cost a second: clicks on conflicts read in process.
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            let before = last_git_command_id();
            d.click_label("C conflict.txt");
            assert!(d.app.inspector_state.conflict_editor.is_some());
            assert_eq!(
                d.widget_matches("Take all of B").len(),
                1,
                "the editor shows both sides"
            );
            assert_eq!(
                git_commands_since(&repo, before),
                Vec::<String>::new(),
                "opening reads in process"
            );

            d.click_label("Take all of B");
            let before = last_git_command_id();
            d.click_label("Save and mark resolved");
            d.run_until("the refresh after saving", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            let commands = git_commands_since(&repo, before);
            assert_eq!(
                commands.len(),
                1,
                "only staging the file runs git: {commands:?}"
            );
            assert!(commands[0].starts_with("git add"), "{commands:?}");
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read"),
                "before
incoming
after
"
            );
        },
    );
}

#[test]
fn e2e_merge_can_be_aborted_from_the_conflicts_panel() {
    run_isolated(
        "e2e_merge_can_be_aborted_from_the_conflicts_panel",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            d.click_label("Abort Merge");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::AbortOperationConfirm { .. })
            ));
            d.click_label("Abort merge");
            d.run_until("the merge to be aborted", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "before\ncurrent\nafter\n"
            );
        },
    );
}

/// Ctrl+F in the merge tool searches it, not the graph behind it, and Esc takes the search away
/// before the merge tool: it used to close the file.
#[test]
fn e2e_ctrl_f_searches_the_merge_tool_and_esc_closes_the_search_first() {
    run_isolated(
        "e2e_ctrl_f_searches_the_merge_tool_and_esc_closes_the_search_first",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();

            d.key(Key::F, Modifiers::CTRL);
            d.settle();
            assert!(!d.app.graph_search_open, "the graph behind stays as it was");
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the merge tool stays open");
            assert!(editor.find_open());

            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the merge tool stays open");
            assert!(!editor.find_open());

            d.click_label("Find (Ctrl+F)");
            d.settle();
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the merge tool stays open");
            assert!(editor.find_open(), "the toolbar's button opens it too");
        },
    );
}

#[test]
fn e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal() {
    use ctrlgit_core::ai::{AiConfidence, AiResolution};
    run_isolated(
        "e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal",
        |area| {
            let repo = merge_conflict_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            let working = fs::read_to_string(repo.join("conflict.txt")).expect("read file");
            // Nothing listens at this address: a request that left would come back as an error.
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "llama3".into();
                app.config.ai.endpoint = "http://127.0.0.1:9".into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let editor = |d: &Driver| {
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("the merge tool stays open")
                    .clone()
            };

            d.click_label("Auto-resolve with AI");
            d.settle();
            let Some(PromptModal::ResolveWithAi { send, .. }) = &d.app.prompt_modal else {
                panic!("a confirmation")
            };
            assert_eq!(
                (
                    send.path.as_str(),
                    send.asked.as_slice(),
                    send.lines,
                    send.local
                ),
                ("conflict.txt", [1].as_slice(), 2, true)
            );
            assert_eq!(send.who, "Ollama (llama3) at 127.0.0.1:9");
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("Ollama (llama3) at 127.0.0.1:9")),
                "{:?}",
                d.visible_labels()
            );
            let sent = send.batches[0].user.clone();
            assert!(sent.contains("side A"), "{sent}");
            d.click_label("Show exactly what is sent");
            d.settle();
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.ends_with(" file: conflict.txt")),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                !editor(&d).ai_running(),
                "nothing leaves before the answer to the question"
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.prompt_modal.is_none());
            assert!(!editor(&d).ai_running(), "Cancel sends nothing");

            d.click_label("Auto-resolve with AI");
            d.settle();
            d.click_label("Send to AI");
            d.settle();
            assert!(editor(&d).ai_running());
            assert!(d.has("Asking the AI…"), "{:?}", d.visible_labels());
            assert!(d.has("Cancel request"), "{:?}", d.visible_labels());
            d.run_until("the refused request to come back", |app| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| !editor.ai_running())
            });
            assert!(
                status_text(&d.app).starts_with("AI resolution failed"),
                "{}",
                status_text(&d.app)
            );
            assert!(d.has("Auto-resolve with AI"), "it can be asked again");

            let answer = |confidence| AiResolution {
                number: 1,
                text: Some("current incoming\n".into()),
                summary: "Kept the new line".into(),
                confidence,
            };
            let send_answer = |d: &mut Driver, id: u64, confidence| {
                let _ = d
                    .app
                    .inspector_state
                    .conflict_editor
                    .as_mut()
                    .expect("open")
                    .ai_asked(id, 1);
                d.app
                    .ai_conflicts_tx
                    .send((
                        d.app.repo_root.clone(),
                        "conflict.txt".into(),
                        id,
                        Ok(vec![answer(confidence)]),
                    ))
                    .expect("send");
                d.settle();
            };
            send_answer(&mut d, 100, AiConfidence::Medium);
            assert_eq!(editor(&d).proposal, "before\ncurrent incoming\nafter\n");
            for label in [
                "Medium confidence",
                "Kept the new line",
                "Accept",
                "Discard",
                "Ask again…",
                "Reset",
                "Next to review",
            ] {
                assert!(d.has(label), "`{label}`: {:?}", d.visible_labels());
            }
            assert!(editor(&d).can_save(), "it counts as resolved by hand");
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                working,
                "nothing was saved"
            );
            assert_eq!(
                git_stdout(&repo, &["ls-files", "--unmerged"])
                    .lines()
                    .count(),
                3,
                "nothing was staged"
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);

            // Asking again goes through the confirmation too, with what the user wrote.
            d.click_label("Ask again…");
            d.settle();
            d.app
                .inspector_state
                .conflict_editor
                .as_mut()
                .expect("open")
                .set_ai_hint_for_test("Keep the old line");
            d.settle();
            d.click_label("Ask");
            d.settle();
            let Some(PromptModal::ResolveWithAi { send, .. }) = &d.app.prompt_modal else {
                panic!("a confirmation")
            };
            assert!(send.system.contains("Keep the old line"), "{}", send.system);
            assert!(
                send.batches[0]
                    .user
                    .contains("your previous answer\ncurrent incoming\n"),
                "{}",
                send.batches[0].user
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(
                editor(&d).proposal,
                "before\ncurrent incoming\nafter\n",
                "Cancel changes nothing"
            );

            d.click_label("Reset");
            d.settle();
            assert!(
                editor(&d).proposal.contains("<<<<<<< A"),
                "{}",
                editor(&d).proposal
            );
            assert!(!d.has("Kept the new line"));

            // An answer that comes after Cancel, or for another request, goes nowhere.
            let open = editor(&d).proposal;
            let _ = d
                .app
                .inspector_state
                .conflict_editor
                .as_mut()
                .expect("open")
                .ai_asked(101, 1);
            d.settle();
            d.click_label("Cancel request");
            d.settle();
            assert_eq!(status_text(&d.app), "The request to the AI was cancelled");
            d.app
                .ai_conflicts_tx
                .send((
                    d.app.repo_root.clone(),
                    "conflict.txt".into(),
                    101,
                    Ok(vec![answer(AiConfidence::High)]),
                ))
                .expect("send");
            d.settle();
            assert_eq!(editor(&d).proposal, open, "a cancelled request has no say");
            let _ = d
                .app
                .inspector_state
                .conflict_editor
                .as_mut()
                .expect("open")
                .ai_asked(102, 1);
            d.app
                .ai_conflicts_tx
                .send((
                    d.app.repo_root.clone(),
                    "conflict.txt".into(),
                    101,
                    Ok(vec![answer(AiConfidence::High)]),
                ))
                .expect("send");
            d.settle();
            assert_eq!(editor(&d).proposal, open, "nor does it answer the next one");
            d.click_label("Cancel request");
            d.settle();

            // An answer of low confidence nobody looked at stops the save once.
            send_answer(&mut d, 103, AiConfidence::Low);
            d.click_label("Save and mark resolved");
            d.settle();
            assert!(matches!(
                &d.app.prompt_modal,
                Some(PromptModal::SaveLowConfidence {
                    answers: 1,
                    doubt: None,
                    ..
                })
            ));
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                working,
                "nothing was saved yet"
            );
            d.click_label("Keep reviewing");
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                working,
                "keeps reviewing"
            );
            d.click_label("Save and mark resolved");
            d.settle();
            d.click_label("Save anyway");
            d.run_until("the file to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|state| state.working.conflicts.is_empty())
            });
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "before\ncurrent incoming\nafter\n"
            );
            assert_eq!(
                git_stdout(&repo, &["ls-files", "--unmerged"])
                    .lines()
                    .count(),
                0
            );
        },
    );
}

#[test]
fn e2e_an_answer_the_checks_doubt_says_so_and_asks_before_saving() {
    use ctrlgit_core::ai::{AiConfidence, AiResolution};
    run_isolated(
        "e2e_an_answer_the_checks_doubt_says_so_and_asks_before_saving",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "stub".into();
                app.config.ai.endpoint = "http://127.0.0.1:9".into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let working = fs::read_to_string(repo.join("conflict.txt")).expect("read file");
            let answer = AiResolution {
                number: 1,
                text: Some("current invented_call(\n".into()),
                summary: "Sure of it".into(),
                confidence: AiConfidence::High,
            };
            let _ = d
                .app
                .inspector_state
                .conflict_editor
                .as_mut()
                .expect("open")
                .ai_asked(7, 1);
            d.app
                .ai_conflicts_tx
                .send((
                    d.app.repo_root.clone(),
                    "conflict.txt".into(),
                    7,
                    Ok(vec![answer]),
                ))
                .expect("send");
            d.settle();
            assert!(
                d.has("Low confidence (the AI said high confidence)"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Nothing of what side B changed is in it"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("invented_call")),
                "{:?}",
                d.visible_labels()
            );

            d.click_label("Save and mark resolved");
            d.settle();
            assert!(matches!(
                &d.app.prompt_modal,
                Some(PromptModal::SaveLowConfidence { answers: 1, .. })
            ));
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                working,
                "nothing was saved"
            );
        },
    );
}

#[test]
fn e2e_conflict_instructions_of_the_settings_reach_the_ai_for_their_repository() {
    run_isolated(
        "e2e_conflict_instructions_of_the_settings_reach_the_ai_for_their_repository",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "stub".into();
                app.config.ai.endpoint = "http://127.0.0.1:9".into();
                app.config.ai.conflict_instructions = "Rule for all.".into();
                let root = app.repo_root.clone();
                app.config
                    .ai_repository_instructions
                    .insert(root, "Rule for this one.".into());
                app.config
                    .ai_repository_instructions
                    .insert("/another/repository".into(), "Rule for another.".into());
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            d.click_label("Auto-resolve with AI");
            d.settle();
            let Some(PromptModal::ResolveWithAi { send, .. }) = &d.app.prompt_modal else {
                panic!("a confirmation")
            };
            assert!(
                send.system.contains("Rule for all.") && send.system.contains("Rule for this one."),
                "{}",
                send.system
            );
            assert!(
                !send.system.contains("Rule for another."),
                "{}",
                send.system
            );
        },
    );
}

#[test]
fn e2e_what_cannot_go_to_the_ai_is_said_before_any_confirmation() {
    run_isolated(
        "e2e_what_cannot_go_to_the_ai_is_said_before_any_confirmation",
        |area| {
            let key = format!("-----BEGIN RSA {}-----\n", "PRIVATE KEY");
            let repo = merge_conflict_repo_with(
                area,
                "base\n",
                &format!("{key}one\n"),
                &format!("{key}two\n"),
            );
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Custom;
                app.config.ai.endpoint = "https://llm.example.invalid/v1".into();
                app.config.ai.api_key = "key".into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            d.click_label("Auto-resolve with AI");
            d.settle();
            assert!(
                d.app.prompt_modal.is_none(),
                "no question about what cannot go"
            );
            assert!(
                status_text(&d.app).contains("Nothing was sent"),
                "{}",
                status_text(&d.app)
            );
            assert!(
                !d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("open")
                    .ai_running()
            );
        },
    );
}

#[test]
fn e2e_a_commit_message_names_who_gets_the_diff() {
    run_isolated("e2e_a_commit_message_names_who_gets_the_diff", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open_with(&repo, |app| {
            app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
            app.config.ai.model = "llama3".into();
            app.config.ai.endpoint = "http://127.0.0.1:9".into();
        });
        d.settle();
        d.click_label("✨ AI Generate");
        assert!(
            status_text(&d.app).contains("Ollama (llama3) at 127.0.0.1:9"),
            "{}",
            status_text(&d.app)
        );
        d.run_until("the request to fail", |app| !app.ai_generating);
        d.settle();
        assert!(
            status_text(&d.app).contains("AI generation failed"),
            "{}",
            status_text(&d.app)
        );
        assert!(
            d.app.inspector_state.commit_message.is_empty(),
            "nothing came back"
        );

        // Settings says the same before anything goes, and so does its test.
        d.key(Key::Comma, Modifiers::CTRL);
        d.settle();
        d.click_label("AI Assistant");
        d.settle();
        assert!(
            d.has("Goes to Ollama (llama3) at 127.0.0.1:9, and to nobody else"),
            "{:?}",
            d.visible_labels()
        );
        d.click_label("⚡ Test Connection");
        d.run_until("the test to end", |app| {
            app.settings_state.ai_test_status.is_some()
        });
        let tested = d
            .app
            .settings_state
            .ai_test_status
            .clone()
            .expect("a result")
            .expect_err("nothing listens there");
        assert!(
            tested.starts_with("Ollama (llama3) at 127.0.0.1:9: "),
            "{tested}"
        );
    });
}

#[cfg(unix)]
#[test]
fn e2e_antigravity_is_named_with_the_tools_it_keeps_before_anything_goes() {
    use std::os::unix::fs::PermissionsExt;
    run_isolated(
        "e2e_antigravity_is_named_with_the_tools_it_keeps_before_anything_goes",
        |area| {
            // A stand-in, in the temporary home: nothing in this test may reach the real one.
            let bin = area.join("home/.local/bin");
            let home_bin = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .map_or(bin, |home| home.join(".local/bin"));
            fs::create_dir_all(&home_bin).expect("create the folder");
            let agy = home_bin.join("agy");
            fs::write(&agy, "#!/bin/sh\nexit 1\n").expect("write the stand-in");
            fs::set_permissions(&agy, fs::Permissions::from_mode(0o755)).expect("make it run");

            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Antigravity;
                app.config.ai.model = "gemini-3.8-flash-medium".into();
                app.config.ai.endpoint = "cli://agy".into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            d.click_label("Auto-resolve with AI");
            d.settle();
            let Some(PromptModal::ResolveWithAi { send, .. }) = &d.app.prompt_modal else {
                panic!("a confirmation")
            };
            assert!(
                send.who.starts_with("Antigravity CLI (Google)"),
                "{}",
                send.who
            );
            assert!(!send.local);
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("keeps web search")),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(
                !d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("open")
                    .ai_running(),
                "Cancel sends nothing"
            );

            // Its note is long, and wraps: it does not widen the page and push the fields away.
            d.key(Key::Comma, Modifiers::CTRL);
            d.settle();
            d.click_label("AI Assistant");
            d.settle();
            let note = d
                .texts
                .iter()
                .find(|hit| hit.text.starts_with("Goes to Antigravity"))
                .expect("the note");
            assert!(
                note.rect.right() <= d.viewport.x,
                "{:?} in {:?}",
                note.rect,
                d.viewport
            );
        },
    );
}

#[test]
fn e2e_the_output_of_the_merge_tool_completes_the_words_of_the_file() {
    run_isolated(
        "e2e_the_output_of_the_merge_tool_completes_the_words_of_the_file",
        |area| {
            let repo = merge_conflict_repo_with(
                area,
                "alpha_value\nalpha_other\nbase\n",
                "alpha_value\nalpha_other\ncurrent\n",
                "alpha_value\nalpha_other\nincoming\n",
            );
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.click_label("Merge output");
            assert!(d.ctx.text_edit_focused(), "the click focused the output");
            let text = |d: &Driver| {
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("the merge tool stays open")
                    .proposal
                    .clone()
            };

            let list = "↑↓ choose · Enter/Tab insert · Esc close";
            d.type_text("a");
            assert!(!d.has(list), "not from a single letter");
            d.type_text("l");
            assert!(d.has(list), "{:?}", d.visible_labels());

            d.key(Key::Escape, Modifiers::NONE);
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "Esc closes the list before the merge tool"
            );
            assert!(!d.has(list));
            assert!(d.ctx.text_edit_focused(), "the caret stays in the output");

            d.type_text("p");
            assert!(d.has(list), "the next letter offers the words again");
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.key(Key::Tab, Modifiers::NONE);
            assert!(!d.has(list));
            let inserted = text(&d);
            assert!(inserted.contains("alpha_other"), "{inserted}");
            assert!(
                !inserted.contains("alp\t"),
                "Tab inserted the word, not a tab: {inserted}"
            );
            d.type_text("Z");
            assert!(text(&d).contains("Z"), "the caret stays in the text");

            d.key(Key::Enter, Modifiers::NONE);
            assert!(
                text(&d).contains("Z\n"),
                "with the list closed Enter is a new line"
            );
        },
    );
}

/// `main` deleted `conflict.txt` and `incoming` changed it; `git merge incoming` stopped there.
fn deleted_file_merge_repo(area: &Path) -> PathBuf {
    let repo = area.join("merge");
    fs::create_dir_all(&repo).expect("create merge repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("conflict.txt"), "base\n").expect("write base");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "incoming"]);
    fs::write(repo.join("conflict.txt"), "incoming\n").expect("write incoming");
    git(&repo, &["commit", "-qam", "incoming change"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["rm", "-q", "conflict.txt"]);
    git(&repo, &["commit", "-qm", "delete the file"]);
    let merge = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at a conflict");
    canonical_path(&repo).expect("canonicalize merge repository")
}

#[test]
fn e2e_a_file_one_side_deleted_keeps_its_base_version() {
    run_isolated(
        "e2e_a_file_one_side_deleted_keeps_its_base_version",
        |area| {
            let repo = deleted_file_merge_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let base = git_stdout(&repo, &["rev-parse", ":1:conflict.txt"]);

            d.click_label("Keep base version");
            d.settle();
            d.run_until("no Git job to be left", |app| {
                app.local_jobs_pending == 0 && !app.is_refreshing
            });

            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "base\n"
            );
            assert_eq!(
                git_stdout(&repo, &["rev-parse", ":0:conflict.txt"]),
                base,
                "stage 1 in the index"
            );
            assert_eq!(
                git_stdout(&repo, &["ls-files", "--unmerged"]),
                "",
                "nothing left to resolve"
            );
            assert!(
                d.app.inspector_state.conflict_editor.is_none(),
                "the merge tool closed with the last conflict"
            );
        },
    );
}

#[test]
fn e2e_a_conflict_with_both_sides_offers_no_base_version() {
    run_isolated(
        "e2e_a_conflict_with_both_sides_offers_no_base_version",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            assert!(d.app.inspector_state.conflict_editor.is_some());
            assert!(!d.has("Keep base version"));
        },
    );
}

#[test]
fn e2e_the_divider_of_the_merge_tool_keeps_its_place_after_a_restart() {
    run_isolated(
        "e2e_the_divider_of_the_merge_tool_keeps_its_place_after_a_restart",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let before = d.app.config.conflicts_panes_share;
            let from = d.target("Resize the panes").expect("the divider is there");
            d.drag(from, from + egui::vec2(0.0, 80.0));
            let after = d.app.config.conflicts_panes_share;
            assert!(after > before + 0.05, "{before} -> {after}");
            assert_eq!(
                ctrlgit_core::config::load_config().conflicts_panes_share,
                after,
                "saved when let go"
            );
            drop(d);

            let mut d = Driver::open_with_config(&repo, ctrlgit_core::config::load_config());
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            assert_eq!(d.app.config.conflicts_panes_share, after, "after a restart");
            d.click_label("C conflict.txt");
            d.settle();
            let at = d.target("Resize the panes").expect("the divider is there");
            assert!((at.y - from.y - 80.0).abs() < 10.0, "{from:?} -> {at:?}");

            // Time for the click that opened the file not to count as the first of these.
            for _ in 0..30 {
                d.step(Vec::new());
            }
            d.double_click(at);
            d.settle();
            assert_eq!(
                d.app.config.conflicts_panes_share, before,
                "a double click puts it back"
            );
            assert_eq!(
                ctrlgit_core::config::load_config().conflicts_panes_share,
                before
            );
        },
    );
}

#[test]
fn e2e_f7_goes_through_the_conflicts_from_the_output_and_the_find_bar() {
    run_isolated(
        "e2e_f7_goes_through_the_conflicts_from_the_output_and_the_find_bar",
        |area| {
            let repo = merge_conflict_repo_with(
                area,
                "a\n1\n2\n3\n4\n5\nb\n",
                "a mine\n1\n2\n3\n4\n5\nb mine\n",
                "a theirs\n1\n2\n3\n4\n5\nb theirs\n",
            );
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let active = |d: &Driver| {
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("the merge tool stays open")
                    .active_conflict
            };
            let text = |d: &Driver| {
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("the merge tool stays open")
                    .proposal
                    .clone()
            };
            assert_eq!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .map(|editor| editor.conflict_count()),
                Some(2)
            );
            assert_eq!(active(&d), 0);

            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(active(&d), 1, "with nothing focused");

            d.click_label("Merge output");
            assert!(d.ctx.text_edit_focused(), "the click focused the output");
            let before = text(&d);
            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(active(&d), 0, "F7 goes around the end, from the output");
            d.key(Key::F7, Modifiers::SHIFT);
            assert_eq!(active(&d), 1, "Shift+F7 goes around the start");
            assert_eq!(text(&d), before, "the text stays as it was");
            assert!(d.ctx.text_edit_focused(), "the caret stays in the output");

            d.key(Key::F, Modifiers::CTRL);
            d.settle();
            assert!(d.ctx.text_edit_focused(), "the find bar has the keyboard");
            let before = text(&d);
            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(active(&d), 0, "from the find bar");
            assert_eq!(text(&d), before, "the text stays as it was");

            // What is not the merge tool's keeps the key: the palette on top, the message of the merge.
            d.app
                .command_palette
                .open(PaletteMode::Commands, &repo.to_string_lossy());
            d.settle();
            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(active(&d), 0, "the palette is on top");
            d.app.command_palette.close();
            d.settle();
            d.click_label("Merge branch 'incoming'");
            assert!(d.ctx.text_edit_focused(), "the click focused the message");
            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(active(&d), 0, "the message of the merge has the keyboard");
        },
    );
}

#[test]
fn e2e_aborting_closes_the_open_conflict_editor() {
    run_isolated("e2e_aborting_closes_the_open_conflict_editor", |area| {
        let repo = merge_conflict_repo(area);
        let mut d = Driver::open(&repo);
        d.run_until("the merge to be detected", in_merge_with_conflicts);
        d.settle();

        d.click_label("C conflict.txt");
        assert!(d.app.inspector_state.conflict_editor.is_some());
        d.click_label("Abort");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::AbortOperationConfirm { .. })
        ));
        d.click_label("Abort merge");
        d.run_until("the editor to close after the abort", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.operation.is_none())
                && !app.is_refreshing
                && app.inspector_state.conflict_editor.is_none()
                && app.inspector_state.selected_file.is_none()
        });
        d.settle();
        assert!(!d.has("Save and mark resolved"), "{:?}", d.visible_labels());
    });
}

#[test]
fn e2e_aborting_from_a_terminal_closes_the_open_conflict_editor() {
    run_isolated(
        "e2e_aborting_from_a_terminal_closes_the_open_conflict_editor",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            d.click_label("C conflict.txt");
            assert!(d.app.inspector_state.conflict_editor.is_some());
            git(&repo, &["merge", "--abort"]);
            d.app.refresh_state();
            d.run_until("the editor to close after the refresh", |app| {
                !app.is_refreshing && app.inspector_state.conflict_editor.is_none()
            });
        },
    );
}

#[test]
fn e2e_conflicts_panel_buttons_stay_above_the_status_bar() {
    run_isolated(
        "e2e_conflicts_panel_buttons_stay_above_the_status_bar",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            let status_bar_top = d
                .texts
                .iter()
                .find(|hit| hit.text.starts_with("Git Console"))
                .map(|hit| hit.clip.min.y)
                .expect("status bar rendered");
            for label in ["Commit and Merge", "Abort Merge"] {
                let center = d.target(label).unwrap_or_else(|| panic!("no {label}"));
                // Action buttons are 32px tall.
                assert!(
                    center.y + 16.0 <= status_bar_top,
                    "{label} ends at {} but the status bar starts at {status_bar_top}",
                    center.y + 16.0
                );
            }
        },
    );
}

#[test]
fn e2e_console_resize_handle_stays_reachable_at_minimum_height() {
    run_isolated(
        "e2e_console_resize_handle_stays_reachable_at_minimum_height",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            // A failed fetch fills the details pane with its badge, cwd/cmd card and stderr.
            ctrlgit_core::log_git_command(
                &repo,
                &["fetch", "--all", "--prune"],
                1067,
                false,
                Some(1),
                "",
                "fatal: unable to access remote",
            );
            d.key(Key::J, Modifiers::CTRL);
            d.settle_until_still();
            assert!(d.app.console_state.is_open);
            // The resize handle is the first thing at the top of the drawer.
            let drawer_top = |d: &Driver| {
                d.texts
                    .iter()
                    .find(|hit| hit.text == "Git Console & Diagnostics")
                    .map(|hit| hit.clip.min.y)
                    .expect("console title")
            };
            let x = VIEWPORT.x / 2.0;

            // Shrink to the minimum: the contents are taller than that and used to push the
            // panel's top edge, with the handle, under the graph.
            let handle_y = drawer_top(&d) + 3.0;
            d.drag(pos2(x, handle_y), pos2(x, VIEWPORT.y));
            let min_height = d.app.console_state.height;
            assert_eq!(min_height, 140.0);

            // The panels above stop where the drawer starts instead of covering its top edge.
            let top = drawer_top(&d);
            for hit in d.texts.iter().filter(|hit| hit.clip.min.y < top) {
                assert!(
                    hit.clip.max.y <= top + 1.0,
                    "{:?} is drawn down to {} over the drawer starting at {top}",
                    hit.text,
                    hit.clip.max.y
                );
            }

            // The handle is still where the drawer's top edge is, so it can be grown back.
            let handle_y = top + 3.0;
            d.drag(pos2(x, handle_y), pos2(x, handle_y - 100.0));
            assert!(
                (d.app.console_state.height - (min_height + 100.0)).abs() < 2.0,
                "grew to {}",
                d.app.console_state.height
            );
        },
    );
}

#[test]
fn e2e_settings_choose_a_merge_tool_preset() {
    run_isolated("e2e_settings_choose_a_merge_tool_preset", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.key(Key::Comma, Modifiers::CTRL);
        d.click_label("🔍 Filter settings...");
        d.type_text("merge tool");
        assert!(d.has("Merge Tool"), "{:?}", d.visible_labels());
        // The label gains a ✓ when the tool is installed, so match its start.
        let preset = d
            .texts
            .iter()
            .find(|hit| hit.text.starts_with("P4Merge") && hit.clip.contains(hit.center))
            .map(|hit| hit.center)
            .expect("P4Merge preset");
        d.click(preset);
        assert_eq!(
            d.app.config.merge_tool_command,
            "p4merge $BASE $LOCAL $REMOTE $MERGED"
        );
    });
}

#[cfg(unix)]
#[test]
fn e2e_external_merge_tool_resolves_the_file_when_it_closes() {
    run_isolated(
        "e2e_external_merge_tool_resolves_the_file_when_it_closes",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                // A "tool" that keeps the incoming version, like picking B in a real merge tool.
                app.config.merge_tool_command =
                    r#"sh -c 'cp "$1" "$2"' tool $REMOTE $MERGED"#.into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            assert!(
                d.has("Open in sh"),
                "the button names the tool: {:?}",
                d.visible_labels()
            );
            d.click_label("Open in sh");
            d.run_until("the tool to close and the file to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && app.inspector_state.conflict_editor.is_none()
            });
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "before\nincoming\nafter\n"
            );
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|m| m.0.clone())
                .unwrap_or_default();
            assert!(status.contains("Resolved 'conflict.txt' in sh"), "{status}");
        },
    );
}

#[test]
fn e2e_graph_rewords_an_older_commit_through_a_rebase() {
    run_isolated(
        "e2e_graph_rewords_an_older_commit_through_a_rebase",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.context_click_label("base");
            d.click_label("✏ Edit commit message...");
            // What the rewrite involves is read in the background; the button waits for it.
            d.run_until("what the rewrite involves", |app| {
                !matches!(
                    app.prompt_modal,
                    Some(PromptModal::RewordCommit {
                        impact: RewordScope::Reading,
                        ..
                    })
                )
            });
            match d.app.prompt_modal.as_mut() {
                Some(PromptModal::RewordCommit {
                    message, impact, ..
                }) => {
                    assert_eq!(message, "base", "the full message is loaded");
                    let RewordScope::Older(Some(found)) = impact else {
                        panic!("an older commit: {impact:?}");
                    };
                    assert_eq!(found.commits_after, 1, "one commit is replayed");
                    *message = "base, reworded".into();
                }
                other => panic!("expected the reword dialog, got {}", other.is_some()),
            }
            // The dialog grows by the lines that took the spinner's place, a frame later.
            d.settle();
            assert!(d.has("Rewrite Commit"));
            d.click_label("Rewrite Commit");
            d.run_until("the history to be rewritten", |app| {
                app.prompt_modal.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
                "base, reworded"
            );
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "second"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read b"),
                "bee changed\n",
                "the uncommitted change is kept"
            );
        },
    );
}

#[test]
fn e2e_rebase_stop_lets_the_replayed_commit_message_be_edited() {
    run_isolated(
        "e2e_rebase_stop_lets_the_replayed_commit_message_be_edited",
        |area| {
            let repo = area.join("rebase");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f.txt"), "base\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            fs::write(repo.join("f.txt"), "feature\n").unwrap();
            git(&repo, &["commit", "-qam", "feature change"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("f.txt"), "main\n").unwrap();
            git(&repo, &["commit", "-qam", "main change"]);
            git(&repo, &["checkout", "-q", "feature"]);
            let rebase = Command::new("git")
                .args(["rebase", "main"])
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(!rebase.status.success(), "the rebase stops at a conflict");
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.operation.as_deref() == Some("rebase") && r.operation_detail.is_some()
                })
            });
            d.settle();
            assert!(
                d.has("Rebase Conflicts") && d.has("Rebasing feature onto main"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.starts_with("Message of commit ")),
                "the panel names the commit being replayed"
            );
            assert_eq!(d.app.inspector_state.operation_summary, "feature change");

            d.click_label("C f.txt");
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("the conflict to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.app.inspector_state.operation_summary = "feature change, rebased on main".into();
            d.click_label("Continue Rebase");
            d.run_until("the rebase to finish", |app| {
                !app.git_action_running()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "feature change, rebased on main"
            );
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "feature"
            );
        },
    );
}

/// A whole bisect from the graph: start it on a commit that worked, answer Good / Bad on each
/// commit it checks out, see the first bad commit, finish and land on it in the graph.
#[test]
fn e2e_bisect_finds_the_commit_that_broke_it() {
    run_isolated("e2e_bisect_finds_the_commit_that_broke_it", |area| {
        use ctrlgit_core::bisect::BisectPhase;
        let repo = area.join("bisect");
        fs::create_dir_all(&repo).expect("create repository");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        for i in 1..=8 {
            let state = if i < 6 { "works" } else { "broken" };
            fs::write(repo.join("state.txt"), format!("{state}\n{i}\n")).unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", &format!("step {i}")]);
        }
        let culprit = git_stdout(&repo, &["rev-parse", "HEAD~2"])
            .trim()
            .to_string(); // step 6
        // An untracked file: the app opens on a repository with changes, and it does not stop
        // git from checking out the commits to test.
        fs::write(repo.join("notes.txt"), "notes\n").unwrap();
        let repo = canonical_path(&repo).expect("canonicalize");

        let mut d = Driver::open(&repo);
        d.context_click_label("step 1");
        d.click_label("Git Bisect");
        d.click_label("Start Bisect: It Worked Here");
        d.run_until("the first commit to test", |app| {
            app.bisect_view
                .as_ref()
                .is_some_and(|v| matches!(v.phase, BisectPhase::Testing { .. }))
        });
        d.settle();
        assert!(d.app.bisect_open, "the bisect view replaces the graph");
        assert!(d.has("TEST THIS COMMIT"), "{:?}", d.visible_labels());
        assert!(d.layout_problems().is_empty(), "{:?}", d.layout_problems());

        let mut answers = 0;
        loop {
            let view = d.app.bisect_view.clone().expect("bisect view");
            if let BisectPhase::Found { hash } = &view.phase {
                assert_eq!(hash, &culprit);
                break;
            }
            let tested = view.current.expect("a commit to test").hash;
            let broken = fs::read_to_string(repo.join("state.txt"))
                .unwrap()
                .starts_with("broken");
            d.click_label(if broken { "✗ Bad" } else { "✓ Good" });
            d.run_until("the next answer to be read", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app.bisect_view.as_ref().is_some_and(|v| {
                        matches!(v.phase, BisectPhase::Found { .. })
                            || v.current.as_ref().is_some_and(|c| c.hash != tested)
                    })
            });
            d.settle();
            answers += 1;
            assert!(answers <= 4, "8 commits take at most 3-4 answers");
        }
        assert!(d.has("FIRST BAD COMMIT"), "{:?}", d.visible_labels());
        assert!(
            d.app.selected_hashes.contains(&culprit),
            "the inspector shows the culprit"
        );

        d.click_label("Finish and Show in Graph");
        d.run_until("the bisect to end", |app| {
            app.local_jobs_pending == 0
                && !app.is_refreshing
                && app.repo_state.as_ref().is_some_and(|r| r.bisect.is_none())
        });
        d.settle();
        assert!(!d.app.bisect_open);
        assert_eq!(
            git_stdout(&repo, &["branch", "--show-current"]).trim(),
            "main"
        );
        assert!(
            d.app.selected_hashes.contains(&culprit),
            "the culprit is selected in the graph"
        );
        assert!(!d.has("Bisect"), "the Bisect tab is gone");
    });
}

/// Started on a broken commit, the bisect asks for a good one among its ancestors; Stop ends it
/// and the graph is back.
#[test]
fn e2e_bisect_started_on_a_bad_commit_asks_for_a_good_one() {
    run_isolated(
        "e2e_bisect_started_on_a_bad_commit_asks_for_a_good_one",
        |area| {
            use ctrlgit_core::bisect::BisectPhase;
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "--short", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.context_click_label("second");
            d.click_label("Git Bisect");
            d.click_label("Start Bisect: It's Broken Here");
            d.run_until("the bisect to ask for a good commit", |app| {
                app.bisect_view
                    .as_ref()
                    .is_some_and(|v| v.phase == BisectPhase::NeedGood)
            });
            d.settle();
            assert!(
                d.has("Pick a commit where it still worked"),
                "{:?}",
                d.visible_labels()
            );

            d.click_label(&format!("Mark {base} good"));
            d.run_until("the search to begin", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .bisect_view
                        .as_ref()
                        .is_some_and(|v| v.phase != BisectPhase::NeedGood)
            });
            d.settle();
            // One commit between: the bad one is the first bad commit.
            assert!(d.has("FIRST BAD COMMIT"), "{:?}", d.visible_labels());

            d.click_label("Graph");
            assert!(!d.app.bisect_open);
            assert!(d.has("Bisect in progress"), "the graph says a bisect runs");
            d.click_label("Stop");
            d.run_until("the bisect to end", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app.repo_state.as_ref().is_some_and(|r| r.bisect.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "main"
            );
        },
    );
}

/// Inside a submodule, the top bar's first crumb is the one visible way back to the main
/// repository, at every window size (on a narrow one it is "↖" alone).
#[test]
fn e2e_a_submodule_returns_to_its_main_repository_from_the_top_bar() {
    run_isolated(
        "e2e_a_submodule_returns_to_its_main_repository_from_the_top_bar",
        |area| {
            let source = area.join("library");
            fs::create_dir_all(&source).expect("create submodule source");
            git(&source, &["init", "-q", "-b", "main"]);
            git(
                &source,
                &[
                    "-c",
                    "user.name=E2E",
                    "-c",
                    "user.email=e2e@example.invalid",
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "library",
                ],
            );
            let main = area.join("superproject");
            fs::create_dir_all(&main).expect("create main repository");
            git(&main, &["init", "-q", "-b", "main"]);
            git(&main, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&main, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(
                &main,
                &[
                    "-c",
                    "protocol.file.allow=always",
                    "submodule",
                    "add",
                    "-q",
                    source.to_str().unwrap(),
                    LONG_RELEASE,
                ],
            );
            git(&main, &["commit", "-qm", "add the submodule"]);
            let sub = canonical_path(&main.join(LONG_RELEASE)).expect("canonicalize submodule");
            fs::write(sub.join("new.txt"), "a change\n").expect("write a change");
            let main = canonical_path(&main).expect("canonicalize main repository");

            for size in [vec2(1440.0, 900.0), vec2(1100.0, 760.0), vec2(860.0, 600.0)] {
                let mut d = Driver::open(&sub);
                d.viewport = size;
                d.settle();
                assert!(
                    d.app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.parent_repo.is_some())
                );
                assert_eq!(
                    d.widget_matches("Return to the main repository").len(),
                    1,
                    "[{}x{}] one way back, in the top bar",
                    size.x,
                    size.y
                );
                d.click_label("Return to the main repository");
                d.run_until("the main repository to open", |app| {
                    app.repo_state.as_ref().is_some_and(|r| {
                        canonical_path(Path::new(&r.root)).ok() == Some(main.clone())
                    })
                });
                d.settle();
                assert!(
                    !d.has("Return to the main repository"),
                    "no way back from the main repository"
                );
            }
        },
    );
}

#[test]
fn e2e_rebase_in_progress_shows_a_bar_to_resolve_or_abort_it() {
    run_isolated(
        "e2e_rebase_in_progress_shows_a_bar_to_resolve_or_abort_it",
        |area| {
            let repo = area.join("rebase");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f.txt"), "base\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", LONG_BRANCH]);
            fs::write(repo.join("f.txt"), "feature\n").unwrap();
            git(&repo, &["commit", "-qam", "feature change"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("f.txt"), "main\n").unwrap();
            git(&repo, &["commit", "-qam", "main change"]);
            git(&repo, &["checkout", "-q", LONG_BRANCH]);
            let rebase = Command::new("git")
                .args(["rebase", "main"])
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(!rebase.status.success(), "the rebase stops at a conflict");
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.operation.as_deref() == Some("rebase") && r.operation_detail.is_some()
                })
            });
            d.settle();
            assert!(d.has("Rebase in progress"), "{:?}", d.visible_labels());
            // HEAD is detached while rebasing: the top bar names the branch being rebased.
            assert!(
                d.texts
                    .iter()
                    .any(|t| t.rect.bottom() < 30.0 && t.text.starts_with("fix/GEN-5908")),
                "the rebased branch, shortened, in the top bar"
            );
            assert!(d.layout_problems().is_empty(), "{:?}", d.layout_problems());

            d.click_label("Abort");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::AbortOperationConfirm { ref operation }) if operation == "rebase"
            ));
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.prompt_modal.is_none());

            d.click_label("Resolve Conflicts (1)");
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the next conflict opens"
            );
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("the conflict to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            assert!(!d.has("Resolve Conflicts (1)"));
            assert!(
                d.has("Continue Rebase"),
                "the panel with the message and the button that finishes"
            );
            d.click_label("Continue Rebase…");
            d.run_until("the rebase to finish from the banner button", |app| {
                !app.git_action_running()
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
        },
    );
}

#[test]
fn e2e_a_rebase_stopped_by_a_hook_continues_without_hooks() {
    run_isolated(
        "e2e_a_rebase_stopped_by_a_hook_continues_without_hooks",
        |area| {
            // Hooks run as with git, so a prepare-commit-msg hook that needs a branch name stops a
            // rebase (detached HEAD) with no conflict to resolve; the panel offers to go on once
            // without them.
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "topic", "HEAD~1"]);
            fs::write(repo.join("t.txt"), "t\n").expect("write t.txt");
            git(&repo, &["add", "t.txt"]);
            git(&repo, &["commit", "-qm", "topic work"]);
            let hook = repo.join(".git/hooks/prepare-commit-msg");
            fs::write(&hook, "#!/bin/sh\ngit symbolic-ref -q HEAD >/dev/null || { echo 'No branch name' >&2; exit 1; }\n")
            .expect("write hook");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&hook, fs::Permissions::from_mode(0o755))
                    .expect("make hook executable");
            }
            assert!(
                !Command::new("git")
                    .args(["rebase", "main"])
                    .current_dir(&repo)
                    .output()
                    .unwrap()
                    .status
                    .success()
            );

            let mut d = Driver::open_trusted(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
            });
            d.settle();
            assert!(d.has("Continue without hooks"), "{:?}", d.visible_labels());
            d.click_label("Continue without hooks");
            d.run_until("the rebase to finish", |app| {
                !app.git_action_running()
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "topic work"
            );
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
                "second"
            );
        },
    );
}

#[test]
fn e2e_tools_live_in_the_action_bar_and_the_commit_header_does_not_overlap() {
    run_isolated(
        "e2e_tools_live_in_the_action_bar_and_the_commit_header_does_not_overlap",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open_with(&repo, |app| app.config.inspector_width = 260.0);

            for label in ["Folder", "Search", "Terminal"] {
                let in_bar = d
                    .widget_matches(label)
                    .iter()
                    .filter(|w| w.center.y < 120.0)
                    .count();
                assert_eq!(in_bar, 1, "one `{label}` at the top, in the action bar");
            }
            for gone in [
                "Open System Terminal in repository root",
                "Find in Graph (Ctrl+F)",
                "Settings (Ctrl+,)",
                "Reload the repository (F5)",
            ] {
                assert!(
                    d.widget_matches(gone).is_empty(),
                    "`{gone}` is no longer a top-bar icon"
                );
            }
            d.click_label("Search");
            assert!(d.app.graph_search_open);
            assert!(
                d.has("Close search (Esc)"),
                "the search field opens in the action bar"
            );
            d.click_label("Close search (Esc)");

            // An older commit of the branch shows Reword and its hash next to the title.
            d.click_label("base");
            d.run_until("the commit details", |app| app.commit_detail.is_some());
            d.settle();
            let reword = d
                .target("Reword")
                .or_else(|| d.target("Edit commit message"))
                .expect("reword button");
            let title = d
                .texts
                .iter()
                .find(|hit| {
                    hit.text.starts_with("Commit")
                        && hit.center.y < reword.y + 10.0
                        && hit.center.x > 1000.0
                })
                .map(|hit| hit.rect)
                .expect("commit title");
            // The title ends before the buttons start (Reword is ~70px wide around its centre).
            assert!(
                title.max.x < reword.x - 30.0,
                "title {title:?} runs into the Reword button at {reword:?}"
            );
        },
    );
}

#[test]
fn e2e_commit_details_show_people_dates_refs_and_parents() {
    run_isolated(
        "e2e_commit_details_show_people_dates_refs_and_parents",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.click_label("second");
            d.run_until("the commit details", |app| app.commit_detail.is_some());
            d.settle();

            let labels = d.visible_labels();
            let has =
                |predicate: &dyn Fn(&str) -> bool| labels.iter().any(|label| predicate(label));
            assert!(has(&|l| l == "CtrlGit UI E2E"), "author name: {labels:?}");
            assert!(has(&|l| l == "ui-e2e@example.invalid"), "author email");
            let year = chrono::Local::now().format("%Y").to_string();
            assert!(
                has(&|l| l.starts_with("Authored ")
                    && l.contains(&year)
                    && l.contains(':')
                    && l.ends_with("just now")),
                "authored date, time and age: {labels:?}"
            );
            assert!(!has(&|l| l.contains('\0')), "no stray NUL from git show -z");
            assert_eq!(
                labels.iter().filter(|l| l.as_str() == "second").count(),
                2,
                "subject shown once in the details (and once in the graph): {labels:?}"
            );
            assert!(
                has(&|l| l == "On") && has(&|l| l == "main"),
                "the branch on the commit"
            );
            assert!(has(&|l| l == "Parent"), "the parent heading");
            assert!(
                has(&|l| l == "2 modified" || l == "1 added"),
                "the change summary: {labels:?}"
            );

            d.click_label(&base[..7]);
            assert!(
                d.app.selected_hashes.contains(&base),
                "clicking the parent selects it"
            );
        },
    );
}

#[test]
fn e2e_a_long_commit_message_scrolls_in_an_area_the_user_resizes() {
    run_isolated(
        "e2e_a_long_commit_message_scrolls_in_an_area_the_user_resizes",
        |area| {
            let repo = fixture_repo(area);
            let long: String = (1..=60)
                .map(|i| format!("line {i} of a long description\n"))
                .collect();
            git(
                &repo,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "short one",
                    "-m",
                    "just two\nlines",
                ],
            );
            git(
                &repo,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "long one",
                    "-m",
                    &long,
                ],
            );
            let mut d = Driver::open(&repo);
            let default_height = ctrlgit_core::config::default_commit_message_height();

            // The handle sits right below the message, wherever its scroll area ends.
            // A background refresh can request the details again; the inspector shows a spinner
            // until they are back, so wait for no request in flight, not only for the details.
            d.run_until("the repository to load", |app| !app.is_refreshing);
            let handle_below = |d: &mut Driver, subject: &str| {
                d.click_label(subject);
                d.run_until("the commit details", |app| {
                    app.commit_detail
                        .as_ref()
                        .is_some_and(|c| c.subject == subject)
                        && app.commit_detail_loading.is_none()
                        && !app.is_refreshing
                });
                d.settle();
                let title = d
                    .texts
                    .iter()
                    .find(|hit| hit.text == subject && hit.center.x > 1000.0)
                    .unwrap_or_else(|| {
                        panic!(
                            "title `{subject}` in the inspector: {:?}",
                            d.visible_labels()
                        )
                    })
                    .rect;
                d.target("Resize commit message").expect("message handle").y - title.max.y
            };

            // A short message takes only the room it needs.
            let short_gap = handle_below(&mut d, "short one");
            assert!(short_gap < 60.0, "two lines take {short_gap}px");

            // A long one stops at the chosen height and scrolls.
            let long_gap = handle_below(&mut d, "long one");
            assert!(
                (long_gap - default_height).abs() < 30.0,
                "60 lines are cut at {default_height}px, not {long_gap}px"
            );

            // Dragging the handle down shows more, and the height is saved.
            let handle = d.target("Resize commit message").unwrap();
            d.drag(handle, handle + vec2(0.0, 150.0));
            let grown = d.app.config.commit_message_height;
            assert!(
                (grown - (default_height + 150.0)).abs() < 20.0,
                "dragged to {grown}px"
            );
            assert!(handle_below(&mut d, "long one") > long_gap + 120.0);
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.commit_message_height, grown, "the height is saved");

            // Double-click restores the default. Frames are 1/60 s apart here, so wait out egui's
            // triple-click window after the click on the commit, or this counts as a third click.
            for _ in 0..60 {
                d.step(Vec::new());
            }
            let handle = d.target("Resize commit message").unwrap();
            d.double_click(handle);
            assert_eq!(d.app.config.commit_message_height, default_height);
        },
    );
}

#[test]
fn e2e_a_repository_that_no_longer_exists_is_forgotten() {
    run_isolated(
        "e2e_a_repository_that_no_longer_exists_is_forgotten",
        |area| {
            let repo = fixture_repo(area);
            let gone = area.join("gone");
            let other = area.join("other");
            for path in [&gone, &other] {
                fs::create_dir_all(path).unwrap();
                git(path, &["init", "-q", "-b", "main"]);
            }
            let gone = canonical_path(&gone)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let other = canonical_path(&other)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| !app.is_refreshing);
            let current = d.app.repo_root.clone();
            d.app.config.ensure_repo_in_group(&other, None);
            d.app.config.ensure_repo_in_group(&gone, None);
            fs::remove_dir_all(&gone).unwrap();
            let listed = |app: &CtrlGitApp, path: &str| {
                app.config.recent_repos.iter().any(|p| p == path)
                    || app
                        .config
                        .repo_groups
                        .iter()
                        .any(|g| g.repos.iter().any(|p| p == path))
            };

            // Opening it removes it and keeps the repository that is open.
            d.app.open_repository(gone.clone());
            assert!(
                !listed(&d.app, &gone),
                "the missing repository left the list"
            );
            assert_eq!(d.app.repo_root, current, "the open repository stays");
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|m| m.0.clone())
                .unwrap_or_default();
            assert!(status.contains("no longer a Git repository"), "{status}");

            // When the open repository is gone too, the first listed one that exists opens.
            d.app.config.ensure_repo_in_group(&gone, None);
            d.app.config.remove_repo(&current);
            fs::remove_dir_all(&current).unwrap();
            d.app.open_repository(gone.clone());
            assert_eq!(
                d.app.repo_root, other,
                "falls back to a repository that exists"
            );
            assert!(!listed(&d.app, &gone));
        },
    );
}

#[test]
fn e2e_startup_reopens_the_last_opened_repository() {
    run_isolated("e2e_startup_reopens_the_last_opened_repository", |area| {
        let repo = fixture_repo(area);
        let other = area.join("other");
        fs::create_dir_all(&other).unwrap();
        git(&other, &["init", "-q", "-b", "main"]);
        let other = canonical_path(&other)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let mut d = Driver::open(&repo);
        d.app.open_repository(other.clone());
        let start = |config| CtrlGitApp::from_context(&egui::Context::default(), None, config);

        // Started without a path, the app opens the repository saved on the last switch.
        let saved = ctrlgit_core::config::load_config();
        assert_eq!(saved.last_opened_repo.as_deref(), Some(other.as_str()));
        assert_eq!(start(saved).repo_root, other);

        // One that is no longer a repository is skipped.
        fs::remove_dir_all(Path::new(&other).join(".git")).unwrap();
        assert_ne!(start(ctrlgit_core::config::load_config()).repo_root, other);
    });
}

#[test]
fn e2e_rebase_editor_rewords_several_selected_commits() {
    run_isolated(
        "e2e_rebase_editor_rewords_several_selected_commits",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let commits: HashSet<String> = ["HEAD", "HEAD~1"]
                .iter()
                .map(|rev| git_stdout(&repo, &["rev-parse", rev]).trim().to_string())
                .collect();
            d.app.selected_hashes = commits;

            d.context_click_label("second");
            d.click_label("✏ Edit messages of 2 commits...");
            assert!(
                d.app.rebase_editor.is_some(),
                "the editor replaces the graph"
            );
            d.target("Start Rebase").expect("the editor is shown");

            // The newest reworded commit's message is focused: replace it.
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("second, reworded");
            d.click_label("Start Rebase");
            d.run_until("the rebase to finish", |app| {
                app.rebase_editor.is_none()
                    && !app.git_action_running()
                    && app.local_jobs_pending == 0
            });

            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s"]).trim(),
                "second, reworded\nbase"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n",
                "uncommitted changes are kept"
            );
        },
    );
}

#[test]
fn e2e_rebase_editor_stops_at_a_commit_to_edit() {
    run_isolated("e2e_rebase_editor_stops_at_a_commit_to_edit", |area| {
        // `edit` stops the rebase without an error, as git does; the status bar says so
        // instead of "completed" (docs/GIT_SEMANTICS_AUDIT.md, 24).
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        d.app.selected_hashes = [head].into_iter().collect();
        d.context_click_label("second");
        d.click_label("Interactive rebase from here...");
        d.target("Start Rebase").expect("the editor is shown");
        d.key(Key::E, Modifiers::NONE);
        d.settle();
        assert_eq!(
            d.app.rebase_editor.as_ref().unwrap().steps()[0].action,
            ctrlgit_core::RebaseAction::Edit
        );
        d.click_label("Start Rebase");
        d.run_until("the rebase to stop", |app| {
            app.rebase_editor.is_none() && app.local_jobs_pending == 0
        });
        let status = d
            .app
            .status_message
            .as_ref()
            .map(|(text, _)| text.clone())
            .unwrap_or_default();
        assert!(status.starts_with("Stopped at"), "{status}");
        assert_eq!(
            ctrlgit_core::git::gitdir::detect_operation(&repo).as_deref(),
            Some("rebase")
        );
    });
}

#[test]
fn e2e_a_plan_made_before_the_branch_changed_is_not_applied() {
    run_isolated(
        "e2e_a_plan_made_before_the_branch_changed_is_not_applied",
        |area| {
            // The todo is the plan: a commit made after it was read would be dropped by git, and
            // the status bar said "completed" (docs/CODE_REVIEW_2026-11.md, 5.1).
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            d.app.selected_hashes = [head.clone()].into_iter().collect();
            d.context_click_label("second");
            d.click_label("Interactive rebase from here...");
            d.target("Start Rebase").expect("the editor is shown");
            fs::write(repo.join("late.txt"), "late\n").expect("write late.txt");
            git(&repo, &["add", "late.txt"]);
            git(&repo, &["commit", "-qm", "late commit"]);
            d.app.refresh_state();
            d.settle_until_still();
            d.click_label("Start Rebase");
            d.run_until("the rebase to be refused", |app| {
                app.rebase_editor.is_none() && app.local_jobs_pending == 0
            });
            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s"]),
                "late commit\nsecond\nbase\n"
            );
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|(text, _)| text.clone())
                .unwrap_or_default();
            assert!(status.contains("not in the plan"), "{status}");
            assert!(is_failure_status(&status), "{status}");

            // An interactive cherry-pick goes where the editor says, or nowhere.
            d.app.selected_hashes = [head].into_iter().collect();
            d.context_click_label("second");
            d.click_label("Cherry-Pick 1 commit(s)...");
            d.target("Start Cherry-Pick")
                .expect("the cherry-pick editor is shown");
            git(&repo, &["checkout", "-q", "-b", "elsewhere", "HEAD~2"]);
            d.app.refresh_state();
            d.run_until("the checkout to show", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branch.as_deref() == Some("elsewhere"))
            });
            d.click_label("Start Cherry-Pick");
            d.settle();
            assert!(d.app.rebase_editor.is_none());
            assert_eq!(git_stdout(&repo, &["log", "--format=%s"]), "base\n");
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|(text, _)| text.clone())
                .unwrap_or_default();
            assert!(status.starts_with("Cannot cherry-pick"), "{status}");
        },
    );
}

#[test]
fn e2e_rebase_editor_cherry_picks_selected_commits_dropping_one() {
    run_isolated(
        "e2e_rebase_editor_cherry_picks_selected_commits_dropping_one",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-qb", "topic", "HEAD~1"]);
            fs::write(repo.join("one.txt"), "one\n").unwrap();
            git(&repo, &["add", "one.txt"]);
            git(&repo, &["commit", "-qm", "topic one"]);
            fs::write(repo.join("two.txt"), "two\n").unwrap();
            git(&repo, &["add", "two.txt"]);
            git(&repo, &["commit", "-qm", "topic two"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["stash", "pop", "-q"]);
            let mut d = Driver::open(&repo);
            d.app.selected_hashes = ["topic", "topic~1"]
                .iter()
                .map(|rev| git_stdout(&repo, &["rev-parse", rev]).trim().to_string())
                .collect();

            d.context_click_label("topic two");
            d.click_label("Cherry-Pick 2 commit(s)...");
            d.target("Start Cherry-Pick").expect("the editor is shown");
            // The newest row is selected: drop it.
            d.key(Key::D, Modifiers::NONE);
            assert_eq!(
                d.app
                    .rebase_editor
                    .as_ref()
                    .map(|editor| editor.rows[0].action),
                Some(ctrlgit_core::RebaseAction::Drop)
            );
            d.click_label("Start Cherry-Pick");
            d.run_until("the cherry-pick to finish", |app| {
                app.rebase_editor.is_none()
                    && !app.git_action_running()
                    && app.local_jobs_pending == 0
            });

            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s", "main"]).trim(),
                "topic one\nsecond\nbase"
            );
            assert_eq!(
                git_stdout(&repo, &["symbolic-ref", "--short", "HEAD"]).trim(),
                "main"
            );
        },
    );
}

const LONG_BRANCH: &str =
    "fix/GEN-5908_sin_cos_fusa_diagnostic_with_a_branch_name_far_longer_than_any_panel";
const LONG_RELEASE: &str =
    "release/EVIVCU_D010_00_0_integration_candidate_for_the_quarterly_delivery";
const LONG_TAG: &str = "gen2vi_R_INT_DEV_20261019T150901Z_nightly_integration_build";
const LONG_PATH: &str = "code/TC_5781002/TC_5781002_very_long_component_folder/src/drivers/cdd/sensor_fusion_diagnostics.c";

/// A repository whose names are all far too long for their columns: branches, a remote branch,
/// tags, a deep path, a long subject, a merge and a working-tree change.
fn long_names_repo(area: &Path) -> PathBuf {
    let repo = area.join("repo");
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(
        &repo,
        &[
            "config",
            "user.name",
            "Thibault, Vincent Alexandre Maximilian",
        ],
    );
    git(
        &repo,
        &[
            "config",
            "user.email",
            "vincent.alexandre.maximilian.thibault@an-example-company.invalid",
        ],
    );
    git(&repo, &["config", "core.autocrlf", "false"]);
    let file = repo.join(LONG_PATH);
    fs::create_dir_all(file.parent().unwrap()).expect("create deep folders");
    fs::write(&file, "int a = 1;\n").expect("write deep file");
    git(&repo, &["add", "-A"]);
    git(
        &repo,
        &[
            "commit",
            "-qm",
            "Merged PR 29611: Feature/fix pipfile for standard odms core POST with a subject long enough to need wrapping in every panel",
        ],
    );
    git(&repo, &["checkout", "-qb", LONG_BRANCH]);
    fs::write(&file, "int a = 2;\n").expect("edit deep file");
    git(&repo, &["commit", "-qam", "Fix sin/cos FuSa diagnostic"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["checkout", "-qb", LONG_RELEASE]);
    fs::write(repo.join("other.txt"), "x\n").expect("write other file");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "Prepare release"]);
    git(
        &repo,
        &[
            "merge",
            "-q",
            "--no-ff",
            "-m",
            &format!("Merge branch '{LONG_BRANCH}' into '{LONG_RELEASE}'"),
            LONG_BRANCH,
        ],
    );
    git(
        &repo,
        &[
            "update-ref",
            &format!("refs/remotes/origin/{LONG_RELEASE}"),
            "HEAD",
        ],
    );
    git(
        &repo,
        &[
            "update-ref",
            &format!("refs/remotes/origin/{LONG_BRANCH}"),
            LONG_BRANCH,
        ],
    );
    git(&repo, &["tag", LONG_TAG]);
    git(&repo, &["tag", "v1.2.3-rc.1+build.20261019.with.metadata"]);
    fs::write(&file, "int a = 3;\n").expect("change deep file");
    canonical_path(&repo).expect("canonicalize repository")
}

/// A merge of two long-named branches stopped at a conflict in a deeply nested file.
fn long_names_conflict_repo(area: &Path) -> PathBuf {
    let repo = area.join("conflict");
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", LONG_RELEASE]);
    git(
        &repo,
        &["config", "user.name", "Marzo, Pierluigi Giovanni Battista"],
    );
    git(
        &repo,
        &[
            "config",
            "user.email",
            "pierluigi.giovanni.battista.marzo@an-example-company.invalid",
        ],
    );
    git(&repo, &["config", "core.autocrlf", "false"]);
    let file = repo.join(LONG_PATH);
    fs::create_dir_all(file.parent().unwrap()).expect("create deep folders");
    fs::write(&file, "before\nbase\nafter\n").expect("write base");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-qb", LONG_BRANCH]);
    fs::write(
        &file,
        "before\nincoming change with a long line of code that keeps going\nafter\n",
    )
    .expect("write incoming");
    git(
        &repo,
        &[
            "commit",
            "-qam",
            "Fix sin/cos FuSa diagnostic thresholds for the sensor fusion component",
        ],
    );
    git(&repo, &["checkout", "-q", LONG_RELEASE]);
    fs::write(&file, "before\ncurrent change\nafter\n").expect("write current");
    git(
        &repo,
        &[
            "commit",
            "-qam",
            "Prepare the release candidate with the integration fixes",
        ],
    );
    let merge = Command::new("git")
        .args(["merge", LONG_BRANCH])
        .current_dir(&repo)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at a conflict");
    canonical_path(&repo).expect("canonicalize repository")
}

/// No text drawn over other text, nor squeezed one character per row, with very long names, at
/// several window sizes: graph, commit card, working changes, sidebar, Compare, the conflicts
/// panel and the merge tool.
#[test]
fn e2e_layout_survives_very_long_names() {
    run_isolated("e2e_layout_survives_very_long_names", |area| {
        let repo = long_names_repo(area);
        let head_short = git_stdout(&repo, &["rev-parse", "--short=7", "HEAD"])
            .trim()
            .to_string();
        let head_subject = git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD"])
            .trim()
            .to_string();
        let mut problems = Vec::new();
        // The default fonts at three window sizes, and the smaller interface font of earlier
        // versions (13 / 12) once: rows and columns follow the font both ways.
        let default_fonts = (
            CtrlGitConfig::default().ui_font_size,
            CtrlGitConfig::default().editor_font_size,
        );
        for (size, (ui_font, editor_font)) in [
            (vec2(1440.0, 900.0), default_fonts),
            (vec2(1100.0, 760.0), default_fonts),
            (vec2(860.0, 600.0), default_fonts),
            (vec2(1100.0, 760.0), (13.0, 12.0)),
        ] {
            let mut d = Driver::open_with(&repo, |app| {
                app.sidebar_state.branches_open = true;
                app.sidebar_state.remotes_open = true;
                app.sidebar_state.tags_open = true;
                app.config.ui_font_size = ui_font;
                app.config.editor_font_size = editor_font;
            });
            d.viewport = size;
            // A status message narrows the status bar's repository zone; keep one showing so
            // the long path and branch are checked in that state on every machine.
            d.app.set_status("Repository refreshed");
            d.settle();
            let check = |d: &Driver, screen: &str, problems: &mut Vec<String>| {
                for problem in d.layout_problems() {
                    problems.push(format!(
                        "[{}x{} font {ui_font} {screen}] {problem}",
                        size.x, size.y
                    ));
                }
            };
            check(&d, "graph", &mut problems);
            // The status bar keeps room for the current branch next to a long repository path.
            let branch_shown = d.texts.iter().any(|t| {
                // The status bar grows with the interface font.
                t.rect.center().y > size.y - crate::theme::ui_px(20.0) - 12.0
                    && t.text.starts_with("release/")
                    && t.rect.intersect(t.clip).width() > 60.0
            });
            if !branch_shown {
                problems.push(format!(
                    "[{}x{}] the status bar has no room left for the branch",
                    size.x, size.y
                ));
            }
            if size.x < 900.0 {
                let mut v: Vec<_> = d
                    .texts
                    .iter()
                    .filter(|t| t.center.y > 130.0 && t.center.y < 215.0)
                    .map(|t| {
                        (
                            t.text.chars().take(20).collect::<String>(),
                            t.center.x as i32,
                            t.center.y as i32,
                            t.clip.min.x as i32,
                            t.clip.max.x as i32,
                        )
                    })
                    .collect();
                v.sort_by_key(|t| (t.2, t.1));
                eprintln!("DBGA {v:?}");
            }
            if let Some(pos) = d.commit_row(&head_short, &head_subject) {
                d.click(pos);
                d.run_until("the commit detail to load", |app| {
                    app.commit_detail.is_some()
                });
                d.settle();
                check(&d, "commit card", &mut problems);
            } else {
                let mut v: Vec<_> = d
                    .texts
                    .iter()
                    .filter(|t| t.center.y > 120.0 && t.center.y < 260.0)
                    .map(|t| {
                        (
                            t.text.clone(),
                            t.center.x as i32,
                            t.center.y as i32,
                            t.clip.min.x as i32,
                            t.clip.max.x as i32,
                        )
                    })
                    .collect();
                v.sort_by_key(|t| (t.2, t.1));
                eprintln!("DBGT {v:?}");
                problems.push(format!(
                    "[{}x{}] commit {head_short} not visible",
                    size.x, size.y
                ));
            }
            d.click_label("Changes");
            d.settle();
            check(&d, "changes", &mut problems);
            d.app.config.files_tree_view = false;
            d.settle();
            check(&d, "changes, path view", &mut problems);
            d.app.config.files_tree_view = true;
            d.click_label("Compare");
            d.settle();
            check(&d, "compare", &mut problems);
            // The console's time, duration and command columns, with a slow failed command.
            ctrlgit_core::log_git_command(
                &repo,
                &["push", "--force-with-lease", "origin", LONG_BRANCH],
                12_345,
                false,
                Some(128),
                "",
                "fatal: unable to access remote",
            );
            d.key(Key::J, Modifiers::CTRL);
            d.settle_until_still();
            assert!(d.app.console_state.is_open, "the console opens");
            d.click_label("12345ms");
            d.settle();
            check(&d, "console", &mut problems);
            d.key(Key::J, Modifiers::CTRL);
            d.settle();
        }
        let conflict = long_names_conflict_repo(area);
        for size in [vec2(1440.0, 900.0), vec2(1100.0, 760.0), vec2(860.0, 600.0)] {
            let mut d = Driver::open_with(&conflict, |app| app.sidebar_state.branches_open = true);
            d.viewport = size;
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            for problem in d.layout_problems() {
                problems.push(format!("[{}x{} conflicts panel] {problem}", size.x, size.y));
            }
            // The branch stays readable in the top bar, shortened; the merge is in its own bar.
            let branch_in_top_bar = d.texts.iter().any(|t| {
                t.rect.center().y < 30.0
                    && t.text.starts_with("release/")
                    && t.rect.intersect(t.clip).width() > 60.0
            });
            if !branch_in_top_bar {
                problems.push(format!(
                    "[{}x{}] the top bar has no room for the branch",
                    size.x, size.y
                ));
            }
            for label in ["Merge in progress", "Resolve Conflicts (1)", "Abort"] {
                if !d.has(label) {
                    problems.push(format!(
                        "[{}x{}] `{label}` not visible in the operation bar",
                        size.x, size.y
                    ));
                }
            }
            d.click_label(&format!("C {LONG_PATH}"));
            d.settle();
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the merge tool opens"
            );
            for problem in d.layout_problems() {
                problems.push(format!("[{}x{} merge tool] {problem}", size.x, size.y));
            }
        }
        problems.dedup();
        assert!(
            problems.is_empty(),
            "{} layout problems:\n{}",
            problems.len(),
            problems.join("\n")
        );
    });
}

/// Menus, dialogs and Settings with very long names: nothing in them is drawn over other text of
/// theirs or squeezed into a narrow column.
#[test]
fn e2e_menus_dialogs_and_settings_survive_very_long_names() {
    run_isolated(
        "e2e_menus_dialogs_and_settings_survive_very_long_names",
        |area| {
            let repo = long_names_repo(area);
            // Outside any folder, so its row is listed directly under LOCAL, and with a commit of
            // its own, so deleting it asks for confirmation instead of running at once.
            let hotfix =
                "EVIVCU_D010_00_0_hotfix_for_the_customer_escalation_with_a_very_long_name";
            let tree = git_stdout(&repo, &["rev-parse", "main^{tree}"])
                .trim()
                .to_string();
            let commit = Command::new("git")
                .args([
                    "commit-tree",
                    &tree,
                    "-p",
                    "main",
                    "-m",
                    "Hotfix for the customer escalation",
                ])
                .current_dir(&repo)
                .output()
                .expect("create the hotfix commit");
            let commit = String::from_utf8_lossy(&commit.stdout).trim().to_string();
            git(&repo, &["branch", hotfix, &commit]);
            let fix_short = git_stdout(&repo, &["rev-parse", "--short=7", LONG_BRANCH])
                .trim()
                .to_string();
            let mut problems = Vec::new();
            for size in [vec2(1440.0, 900.0), vec2(1100.0, 760.0), vec2(860.0, 600.0)] {
                let mut d = Driver::open_with(&repo, |app| app.sidebar_state.branches_open = true);
                d.viewport = size;
                d.settle();
                let tag = |what: &str| format!("[{}x{} {what}]", size.x, size.y);
                let mut overlay = |d: &mut Driver, what: &str, open: &dyn Fn(&mut Driver)| {
                    // Otherwise background text that is still loading counts as part of the overlay.
                    d.settle_until_still();
                    let before = d.texts.clone();
                    open(d);
                    d.settle_until_still();
                    for problem in d.overlay_problems(&before) {
                        problems.push(format!("{} {problem}", tag(what)));
                    }
                };

                let branch_row = format!("Local branch {hotfix}");
                overlay(&mut d, "branch menu", &|d| {
                    d.context_click_label(&branch_row)
                });
                overlay(&mut d, "rename dialog", &|d| {
                    d.click_label("✏ Rename Branch...")
                });
                d.click_label("Cancel");
                d.settle();
                assert!(d.app.prompt_modal.is_none(), "the rename dialog closes");
                overlay(&mut d, "branch menu again", &|d| {
                    d.context_click_label(&branch_row)
                });
                overlay(&mut d, "delete dialog", &|d| {
                    d.click_label("🗑 Delete Branch");
                    // `git branch -d` runs in the background and refuses; the dialog follows.
                    d.run_until("the delete dialog", |app| {
                        matches!(
                            app.prompt_modal,
                            Some(PromptModal::DeleteBranchConfirm { .. })
                        )
                    });
                });
                d.click_label("Cancel (Esc)");
                d.settle();
                assert!(d.app.prompt_modal.is_none(), "the delete dialog closes");
                overlay(&mut d, "commit menu", &|d| {
                    let pos = d
                        .commit_row(&fix_short, "Hotfix for the customer escalation")
                        .expect("commit row visible");
                    d.click_with(pos, PointerButton::Secondary);
                });
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();

                d.key(Key::Comma, Modifiers::CTRL);
                for category in [
                    "General",
                    "Git & Identity",
                    "Diff & Blame",
                    "Editor & Line Endings",
                ] {
                    d.click_label(category);
                    d.settle();
                    for problem in d.layout_problems() {
                        problems.push(format!(
                            "{} {problem}",
                            tag(&format!("settings {category}"))
                        ));
                    }
                }
            }
            problems.dedup();
            assert!(
                problems.is_empty(),
                "{} layout problems:\n{}",
                problems.len(),
                problems.join("\n")
            );
        },
    );
}

#[test]
fn e2e_arrow_keys_move_through_the_graph() {
    run_isolated("e2e_arrow_keys_move_through_the_graph", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let hashes: Vec<String> = d
            .app
            .repo_state
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|r| r.hash.clone())
            .collect();
        assert_eq!(hashes.len(), 2, "second, then base");
        let selected = |d: &Driver| d.app.selected_hashes.iter().cloned().collect::<Vec<_>>();
        let detail_of = |d: &mut Driver, hash: &str| {
            let hash = hash.to_string();
            d.run_until("the selected commit's details", move |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == hash)
            });
        };

        d.click_label("second");
        detail_of(&mut d, &hashes[0]);
        d.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(
            selected(&d),
            vec![hashes[1].clone()],
            "↓ selects the next commit"
        );
        detail_of(&mut d, &hashes[1]);
        d.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(
            selected(&d),
            vec![hashes[1].clone()],
            "the last commit stays selected"
        );
        d.key(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(selected(&d), vec![hashes[0].clone()], "↑ goes back");
        d.key(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(
            selected(&d),
            vec!["WORKTREE".to_string()],
            "above the commits are the working changes"
        );
        d.key(Key::End, Modifiers::NONE);
        assert_eq!(selected(&d), vec![hashes[1].clone()]);
        d.key(Key::Home, Modifiers::NONE);
        assert_eq!(selected(&d), vec!["WORKTREE".to_string()]);

        // Keys typed into a text field don't move the selection.
        d.key(Key::ArrowDown, Modifiers::NONE);
        d.key(Key::F, Modifiers::COMMAND);
        let before = selected(&d);
        d.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(
            selected(&d),
            before,
            "arrows in the search field stay there"
        );
    });
}

/// git commands run in `repo` since the log entry `after`.
fn git_commands_since(repo: &Path, after: u64) -> Vec<String> {
    ctrlgit_core::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > after && Path::new(&entry.repo_path) == repo)
        .map(|entry| entry.command)
        .collect()
}

fn last_git_command_id() -> u64 {
    ctrlgit_core::get_git_command_log()
        .last()
        .map_or(0, |entry| entry.id)
}

#[test]
fn e2e_diffs_and_refreshes_start_no_git_process() {
    run_isolated("e2e_diffs_and_refreshes_start_no_git_process", |area| {
        // On Windows a git process can cost a second; clicks and refreshes read in process.
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);

        let before = last_git_command_id();
        d.click_label("b.txt");
        d.run_until("the diff of b.txt", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| diff.contains("+bee changed"))
        });
        assert_eq!(
            git_commands_since(&repo, before),
            Vec::<String>::new(),
            "a working-tree diff"
        );
        d.key(Key::Escape, Modifiers::NONE);

        d.context_click_label("second");
        d.click_label("🏷 Create Tag Here...");
        match d.app.prompt_modal.as_mut() {
            Some(PromptModal::CreateTag { name, .. }) => *name = "v1".into(),
            _ => panic!("expected the tag dialog"),
        }
        let before = last_git_command_id();
        d.click_label("Create Tag");
        d.run_until("the tag and the refresh after it", |app| {
            app.local_jobs_pending == 0
                && !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.tags.iter().any(|t| t.name == "v1"))
        });
        let commands = git_commands_since(&repo, before);
        assert_eq!(
            commands.len(),
            1,
            "only the tag itself runs git: {commands:?}"
        );
        assert!(commands[0].starts_with("git tag"), "{commands:?}");
    });
}

#[test]
fn e2e_annotated_and_signed_tag_creation_and_details() {
    run_isolated(
        "e2e_annotated_and_signed_tag_creation_and_details",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            // 1. Open CreateTag modal from commit context menu
            d.context_click_label("second");
            d.click_label("🏷 Create Tag Here...");
            match d.app.prompt_modal.as_mut() {
                Some(PromptModal::CreateTag { name, message, .. }) => {
                    *name = "v1.2.0".into();
                    *message = "Release v1.2.0\n\n- Highlight 1\n- Highlight 2".into();
                }
                _ => panic!("expected CreateTag modal"),
            }
            d.settle();
            assert!(d.has("Create Annotated Tag"));

            // 2. Click Create Annotated Tag
            d.click_label("Create Annotated Tag");
            d.run_until("the annotated tag appears", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.tags.iter().any(|t| t.name == "v1.2.0"))
            });

            // 3. Inspect tag detail
            let detail = ctrlgit_core::ops::read_tag_detail(repo.to_str().unwrap(), "v1.2.0")
                .expect("read tag detail");
            assert_eq!(detail.name, "v1.2.0");
            assert!(detail.is_annotated);
            assert!(!detail.is_signed);
            assert!(
                detail
                    .message
                    .as_deref()
                    .unwrap()
                    .contains("Release v1.2.0")
            );
            assert!(detail.message.as_deref().unwrap().contains("- Highlight 1"));

            // 4. Open TagDetail modal, as the sidebar and the graph ask: read on a thread (the
            // signature check runs gpg), shown when it answers.
            d.app.open_tag_detail("v1.2.0".into());
            d.run_until("the tag details dialog opens", |app| {
            matches!(&app.prompt_modal, Some(PromptModal::TagDetail(shown)) if *shown == detail)
        });
            d.settle();
            assert!(d.has("Close"));
            assert!(d.has("v1.2.0"));
            assert!(d.has("(Annotated Tag)"));

            // 5. Close modal
            d.click_label("Close");
            assert!(d.app.prompt_modal.is_none());
        },
    );
}

/// The Git LFS buttons of Settings run on the app's job queue, never on the UI thread (most go
/// to the server): the page waits for the answer and then says how it went. Without git-lfs
/// they are off, the page saying to install it.
#[test]
fn e2e_settings_lfs_actions_run_on_the_job_queue() {
    run_isolated("e2e_settings_lfs_actions_run_on_the_job_queue", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.app.active_tab = AppTab::Settings;
        d.app.settings_state.active_category = crate::settings::SettingsCategory::GitLfs;
        d.settle();

        if !ctrlgit_core::ops::is_lfs_installed() {
            d.click_label("🧹 Prune LFS Cache Now");
            assert_eq!(
                d.app.settings_state.lfs_actions_pending, 0,
                "nothing to run without git-lfs"
            );
            assert!(d.has("⚠ git-lfs binary was not found on PATH. Install Git LFS (https://git-lfs.com) to track files."));
            return;
        }
        d.click_label("🧹 Prune LFS Cache Now");
        assert_eq!(
            d.app.settings_state.lfs_actions_pending, 1,
            "queued, not run in the click's frame"
        );
        d.run_until("the prune answers", |app| {
            app.settings_state.lfs_actions_pending == 0
        });
        let (message, _) = d
            .app
            .settings_state
            .feedback_message
            .clone()
            .expect("the page says how it went");
        assert!(
            message.contains("LFS cache pruned") || message.contains("LFS prune"),
            "{message}"
        );
    });
}

/// The LFS locks dialog releases your own locks and takes someone else's only after asking:
/// `git lfs unlock` without force fails on them.
#[test]
fn e2e_lfs_locks_dialog_unlocks_yours_and_asks_before_forcing_theirs() {
    run_isolated(
        "e2e_lfs_locks_dialog_unlocks_yours_and_asks_before_forcing_theirs",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let lock = |path: &str, owner: &str, ours: Option<bool>| ctrlgit_core::ops::LfsLock {
                id: path.len().to_string(),
                path: path.to_string(),
                owner: owner.to_string(),
                locked_at: "2026-11-01T10:00:00Z".to_string(),
                ours,
            };
            d.app.prompt_modal = Some(PromptModal::LfsLocks {
                locks: vec![
                    lock("art/hero.psd", "Alice", Some(false)),
                    lock("data.bin", "Me", Some(true)),
                ],
            });
            d.settle();
            assert!(d.has("locked by Alice, since 2026-11-01"));
            assert!(d.has("locked by Me (you), since 2026-11-01"));
            assert_eq!(
                d.count_text("🔓 Unlock"),
                1,
                "only your own lock is released plainly"
            );
            assert_eq!(
                d.count_text("Force Unlock…"),
                1,
                "only someone else's lock is forced"
            );

            d.click_label("Force Unlock…");
            match &d.app.prompt_modal {
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::ForceUnlockLfs { path, owner },
                }) => {
                    assert_eq!((path.as_str(), owner.as_str()), ("art/hero.psd", "Alice"));
                }
                other => panic!("the force unlock asks first, got {other:?}"),
            }
            assert!(d.has("Take Alice's Git LFS lock on 'art/hero.psd' away? Changes Alice is making to it can then conflict with yours."));
            d.click_label("Cancel");
            assert!(d.app.prompt_modal.is_none(), "nothing is forced on Cancel");
        },
    );
}

/// A failure in the status bar stays readable: hovered, it shows the whole message, and a click
/// opens the Git Console with the command's output.
#[test]
fn e2e_a_failure_in_the_status_bar_opens_the_git_console() {
    run_isolated(
        "e2e_a_failure_in_the_status_bar_opens_the_git_console",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.console_state.is_open = false;
            d.app.set_status("Push failed: Git error: Unable to push locked files:\n* a.psd - Alice (refs: main)");
            d.settle();
            let shown = "Push failed: Git error: Unable to push locked files: · * a.psd - Alice (refs: main)";
            assert!(
                d.has(shown),
                "the lines of the message are joined in the badge"
            );
            d.click_label(shown);
            assert!(
                d.app.console_state.is_open,
                "a click on a failure opens the console"
            );

            d.app.console_state.is_open = false;
            d.app.set_status("Push completed");
            d.settle();
            d.click_label("Push completed");
            assert!(!d.app.console_state.is_open, "other news is only news");
        },
    );
}

/// Lists of thousands of changed files drew, or stepped over one by one, every row each frame
/// (13 ms with 50 000 files as a tree). A frame now draws the rows in view, flat or as a tree,
/// in the working changes and in a commit, and the file stepped to with the arrow keys still
/// comes into view wherever it is.
#[test]
fn e2e_thousands_of_changed_files_draw_only_the_rows_in_view() {
    run_isolated(
        "e2e_thousands_of_changed_files_draw_only_the_rows_in_view",
        |area| {
            let repo = fixture_repo(area);
            let path = |i: usize| format!("many/d{:02}/f{i:04}.txt", i / 100);
            for i in 0..3_000 {
                let file = repo.join(path(i));
                fs::create_dir_all(file.parent().unwrap()).expect("create folder");
                fs::write(&file, "x\n").expect("write file");
            }
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "many files"]);
            for i in 0..3_000 {
                fs::write(repo.join(path(i)), "y\n").expect("edit file");
            }
            let head = git_output(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let mut d = Driver::open(&repo);
            d.run_until("the changes", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.len() == 3_000)
            });
            let rows = |d: &Driver| {
                d.texts
                    .iter()
                    .filter(|hit| {
                        hit.text.contains("f0")
                            || hit.text.contains("f1")
                            || hit.text.contains("f2")
                    })
                    .count()
            };
            for tree in [false, true] {
                d.app.config.files_tree_view = tree;
                d.app.inspector_state.tree_mode = tree;

                open_working_changes(&mut d.app);
                // Past the moment after a change in which a tree is drawn whole.
                for _ in 0..30 {
                    d.step(Vec::new());
                }
                let drawn = rows(&d);
                assert!(
                    (5..120).contains(&drawn),
                    "working changes (tree: {tree}): {drawn} rows drawn of 3 000"
                );
                if tree {
                    // Folders out of view are passed over whole, not drawn (all 30 were).
                    let folders = d
                        .texts
                        .iter()
                        .filter(|hit| hit.text.len() == 3 && hit.text.starts_with('d'))
                        .count();
                    assert!(folders < 10, "{folders} folders of 30 drawn");
                }
                d.app.step_inspector_file(false);
                d.settle();
                let last = d
                    .app
                    .inspector_state
                    .selected_file
                    .clone()
                    .expect("a file is stepped to");
                let name = last.path.rsplit('/').next().unwrap().to_string();
                d.run_until("the file stepped to in view", |app| {
                    !app.inspector_state.scroll_to_selected
                });
                d.settle();
                assert!(
                    d.texts.iter().any(|hit| hit.text.contains(&name)),
                    "{name} is brought into view (tree: {tree})"
                );

                d.app.select_commit(head.clone());
                d.run_until("the commit of 3 000 files", |app| {
                    app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
                });
                for _ in 0..30 {
                    d.step(Vec::new());
                }
                let drawn = rows(&d);
                assert!(
                    (5..120).contains(&drawn),
                    "commit files (tree: {tree}): {drawn} rows drawn of 3 000"
                );
            }

            // The sidebar's Files tab with every folder open.
            d.app.sidebar_state.tab = crate::sidebar::SidebarTab::Explorer;
            d.run_until("the files", |app| {
                app.sidebar_state.files_loaded && app.sidebar_state.cached_tree.is_some()
            });
            let all = crate::inspector::file_tree::TreeNode::collect_all_folder_paths(
                d.app.sidebar_state.cached_tree.as_ref().unwrap(),
            );
            d.app.sidebar_state.expanded_folders = all.into_iter().collect();
            for _ in 0..5 {
                d.step(Vec::new());
            }
            let folders = d
                .texts
                .iter()
                .filter(|hit| hit.text.len() == 3 && hit.text.starts_with('d'))
                .count();
            assert!(folders < 10, "Files tab: {folders} folders of 30 drawn");
            assert!(d.has("f0000.txt"), "the first files are drawn");
        },
    );
}

/// Ctrl+P listed the repository's files with git on the interface's thread at its first
/// opening (37 ms with 80 000 files here, seconds under an antivirus) and never again, so a
/// file added later could not be found. The files are listed on a thread at every opening now.
#[test]
fn e2e_the_file_palette_lists_files_on_a_thread_at_every_opening() {
    run_isolated(
        "e2e_the_file_palette_lists_files_on_a_thread_at_every_opening",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let root = d.app.repo_root.clone();
            let search = |d: &mut Driver, query: &str| {
                d.app.command_palette.query = query.into();
                d.settle();
                d.app.command_palette.matching_files.clone()
            };

            d.app.command_palette.open(PaletteMode::Files, &root);
            assert!(
                d.app.command_palette.cached_files.is_empty()
                    && d.app.command_palette.files_loading(),
                "the opening does not wait for git"
            );
            d.step(Vec::new());
            d.run_until("the files", |app| !app.command_palette.files_loading());
            assert_eq!(search(&mut d, "c.txt"), vec!["dir/c.txt".to_string()]);
            d.app.command_palette.close();

            fs::write(repo.join("added_later.txt"), "new\n").expect("write file");
            git(&repo, &["add", "added_later.txt"]);
            d.app.command_palette.open(PaletteMode::Files, &root);
            assert!(
                !d.app.command_palette.cached_files.is_empty(),
                "the last list is searched meanwhile"
            );
            d.run_until("the files again", |app| {
                !app.command_palette.files_loading()
            });
            assert_eq!(
                search(&mut d, "added_later"),
                vec!["added_later.txt".to_string()]
            );
        },
    );
}

/// The benchmarks read the repositories with no user or system git configuration, so their
/// numbers compare between machines: a `diff.algorithm=histogram` in the developer's config
/// alone makes the 100k-line diff take 8 s to read instead of 60 ms. Set
/// `CTRLGIT_BENCH_USER_CONFIG=1` to measure with the developer's configuration.
fn isolate_bench_config() {
    if std::env::var_os("CTRLGIT_BENCH_USER_CONFIG").is_some() {
        return;
    }
    let empty = std::env::temp_dir().join("ctrlgit_bench_empty_gitconfig");
    fs::write(&empty, "").expect("write an empty git config");
    // SAFETY: the first thing a benchmark does, before it starts the app and its threads; the
    // benchmarks are run one at a time (`--ignored` with a filter).
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
}

/// Frame times while moving around the graph of a large repository:
/// `CTRLGIT_BENCH_REPO=/path cargo test --release -p ctrlgit-ui --lib bench_graph -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_graph_navigation() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let ctx = egui::Context::default();
    let app = CtrlGitApp::from_context(&ctx, Some(repo.clone()), CtrlGitConfig::default());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        inputs: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        tessellate: true,
    };
    let started = std::time::Instant::now();
    d.run_until("the history", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty()) && !app.is_refreshing
    });
    eprintln!(
        "open: {:.0?}, {} rows",
        started.elapsed(),
        d.app.repo_state.as_ref().unwrap().rows.len()
    );

    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {} frames",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("idle", idle);

    let over_graph = pos2(700.0, 500.0);
    d.step(vec![Event::PointerMoved(over_graph)]);
    let scroll: Vec<_> = (0..200)
        .map(|i| {
            let delta = if i < 150 { -120.0 } else { 120.0 };
            time(
                &mut d,
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, delta),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }],
            )
        })
        .collect();
    report("scrolling", scroll);

    // Select the first commit, then walk down with the arrow key, waiting for each detail.
    let first = d.app.repo_state.as_ref().unwrap().rows[0].hash.clone();
    d.app.select_commit(first);
    d.settle();
    let mut key_frames = Vec::new();
    let mut until_detail = Vec::new();
    for _ in 0..60 {
        let started = std::time::Instant::now();
        for pressed in [true, false] {
            key_frames.push(time(
                &mut d,
                vec![Event::Key {
                    key: Key::ArrowDown,
                    physical_key: Some(Key::ArrowDown),
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            ));
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            let selected = d.app.selected_hashes.iter().next().cloned();
            if d.app
                .commit_detail
                .as_ref()
                .is_some_and(|c| Some(&c.hash) == selected.as_ref())
            {
                break;
            }
            d.step(Vec::new());
        }
        until_detail.push(started.elapsed());
    }
    report("arrow key frames", key_frames);
    report("arrow key until details shown", until_detail);

    // Scroll to the end of the graph until the whole history is loaded, a page at a time.
    let started = std::time::Instant::now();
    let mut frames = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(600);
    while d.app.repo_state.as_ref().is_some_and(|r| r.has_more)
        && std::time::Instant::now() < deadline
    {
        frames.push(time(
            &mut d,
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -1_000_000.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }],
        ));
    }
    eprintln!(
        "scroll to the end of the history: {:.0?}, {} rows, {:.1} MB live",
        started.elapsed(),
        d.app.repo_state.as_ref().unwrap().rows.len(),
        live_mb()
    );
    report("frames while loading to the end", frames);
}

/// Counts the heap bytes the test binary holds, so the benchmarks can tell what a view keeps.
struct CountingAlloc;

static LIVE_BYTES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        LIVE_BYTES.fetch_add(layout.size(), std::sync::atomic::Ordering::Relaxed);
        unsafe { std::alloc::System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        LIVE_BYTES.fetch_sub(layout.size(), std::sync::atomic::Ordering::Relaxed);
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        LIVE_BYTES.fetch_add(new_size, std::sync::atomic::Ordering::Relaxed);
        LIVE_BYTES.fetch_sub(layout.size(), std::sync::atomic::Ordering::Relaxed);
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

fn live_mb() -> f64 {
    LIVE_BYTES.load(std::sync::atomic::Ordering::Relaxed) as f64 / (1024.0 * 1024.0)
}

/// Frame times and heap use of the Compare tab on a comparison with many changed files:
/// `CTRLGIT_BENCH_REPO=/path [CTRLGIT_BENCH_BASE=HEAD~1] cargo test --release -p ctrlgit-ui
/// --lib bench_compare -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_compare_navigation() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let base = std::env::var("CTRLGIT_BENCH_BASE").unwrap_or_else(|_| "HEAD~1".into());
    let repo = std::path::PathBuf::from(repo);
    let ctx = egui::Context::default();
    let app = CtrlGitApp::from_context(&ctx, Some(repo.clone()), CtrlGitConfig::default());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        inputs: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        tessellate: true,
    };
    d.run_until("the history", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty()) && !app.is_refreshing
    });
    d.settle();
    eprintln!("heap after open: {:.1} MB", live_mb());

    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {} frames",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let wheel = |delta: f32| {
        vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]
    };

    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("idle on the graph", idle);
    d.app.compare_base = base;
    d.app.compare_target = "HEAD".into();
    d.app.active_tab = AppTab::Compare;
    let started = std::time::Instant::now();
    d.run_until("the changed files", |app| {
        !app.compare_files_loading && !app.compare_files.is_empty()
    });
    eprintln!(
        "files listed: {:.0?}, {} files",
        started.elapsed(),
        d.app.compare_files.len()
    );
    d.run_until("the first diffs", |app| {
        app.compare_diff_pending.is_empty() && !app.compare_diff_cache.is_empty()
    });
    eprintln!(
        "first diffs shown: {:.0?}; heap {:.1} MB",
        started.elapsed(),
        live_mb()
    );

    let over_diffs = pos2(600.0, 500.0);
    d.step(vec![Event::PointerMoved(over_diffs)]);
    let scroll: Vec<_> = (0..300)
        .map(|i| time(&mut d, wheel(if i < 250 { -200.0 } else { 200.0 })))
        .collect();
    report("scrolling the diffs", scroll);

    // Jump to files spread over the list, as clicking them in the file list does.
    let count = d.app.compare_files.len();
    let mut jump_frames = Vec::new();
    let mut until_shown = Vec::new();
    for k in 0..40 {
        let file = d.app.compare_files[(k * 7919) % count].clone();
        let started = std::time::Instant::now();
        d.app.compare_jump_to(&file);
        jump_frames.push(time(&mut d, Vec::new()));
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while std::time::Instant::now() < deadline
            && !d.app.compare_diff_cache.contains_key(&file.path)
        {
            d.step(Vec::new());
        }
        d.step(Vec::new());
        until_shown.push(started.elapsed());
    }
    report("frame after a jump", jump_frames);
    report("jump until its diff is shown", until_shown);
    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("idle after jumps", idle);
    eprintln!("heap after jumps: {:.1} MB", live_mb());

    // All the way down and back up, reading diffs as they come into view.
    let started = std::time::Instant::now();
    let mut peak = live_mb();
    let mut frames = Vec::new();
    for i in 0..600 {
        frames.push(time(&mut d, wheel(if i < 500 { -2500.0 } else { 2500.0 })));
        peak = peak.max(live_mb());
    }
    eprintln!(
        "scrolled through: {:.0?}, {} diffs in memory, heap {:.1} MB (peak {:.1} MB)",
        started.elapsed(),
        d.app.compare_diff_cache.len(),
        live_mb(),
        peak
    );
    report("scrolling through every file", frames);

    d.app.active_tab = AppTab::Graph;
    for _ in 0..30 {
        d.step(Vec::new());
    }
    std::thread::sleep(Duration::from_millis(200));
    d.settle();
    eprintln!("heap after leaving Compare: {:.1} MB", live_mb());
}

/// What clicking the graph's working-changes row does.
fn open_working_changes(app: &mut CtrlGitApp) {
    app.selected_hashes.clear();
    app.selected_hashes.insert("WORKTREE".to_string());
    app.commit_detail = None;
    app.inspector_state.selected_file = None;
    app.inspector_state.diff_content = None;
    app.inspector_state.is_working_tree = true;
}

/// Timings of the reads behind opening and refreshing a large repository, and frame times of
/// the working changes and of a commit with many files:
/// `CTRLGIT_BENCH_REPO=/path cargo test --release -p ctrlgit-ui --lib bench_workflows -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_workflows() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let root = repo.to_string_lossy().to_string();
    let config = CtrlGitConfig::default();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let median = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.1} ms, max {:.1} ms over {}",
            ms(times[times.len() / 2]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let timed = |f: &mut dyn FnMut()| {
        let started = std::time::Instant::now();
        f();
        started.elapsed()
    };

    let limit = config.initial_load_commits as usize;
    let mut cursor = None;
    let full: Vec<_> = (0..3)
        .map(|_| {
            timed(&mut || {
                let (_, next) =
                    ctrlgit_core::repo::refresh_repo_state(&root, limit, None, None, &config, None)
                        .expect("full refresh");
                cursor = Some(next);
            })
        })
        .collect();
    median("full refresh", full);
    let incremental: Vec<_> = (0..5)
        .map(|_| {
            timed(&mut || {
                ctrlgit_core::repo::refresh_repo_state(
                    &root,
                    limit,
                    None,
                    None,
                    &config,
                    cursor.as_ref(),
                )
                .expect("incremental refresh");
            })
        })
        .collect();
    median("incremental refresh (idle tick)", incremental);
    let status: Vec<_> = (0..5)
        .map(|_| {
            timed(&mut || {
                ctrlgit_core::repo::working_status(&root).expect("status");
            })
        })
        .collect();
    median("status", status);
    let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    let detail: Vec<_> = (0..3)
        .map(|_| {
            timed(&mut || {
                ctrlgit_core::repo::get_commit_detail(&root, &head).expect("detail");
            })
        })
        .collect();
    median("detail of HEAD (first is cold)", detail);
    let probes = |f: &mut dyn FnMut()| {
        let before = ctrlgit_core::git::inproc::config_probes();
        f();
        ctrlgit_core::git::inproc::config_probes() - before
    };
    eprintln!(
        "config probes: full refresh {}, idle tick {}, cached detail {}",
        probes(&mut || {
            ctrlgit_core::repo::refresh_repo_state(&root, limit, None, None, &config, None)
                .expect("full refresh");
        }),
        probes(&mut || {
            ctrlgit_core::repo::refresh_repo_state(
                &root,
                limit,
                None,
                None,
                &config,
                cursor.as_ref(),
            )
            .expect("incremental refresh");
        }),
        probes(&mut || {
            ctrlgit_core::repo::get_commit_detail(&root, &head).expect("detail");
        }),
    );

    let ctx = egui::Context::default();
    let app = CtrlGitApp::from_context(&ctx, Some(repo.clone()), config.clone());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        inputs: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        tessellate: true,
    };
    let started = std::time::Instant::now();
    d.run_until("the history", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty()) && !app.is_refreshing
    });
    eprintln!("open: {:.0?}; heap {:.1} MB", started.elapsed(), live_mb());

    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {} frames",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let wheel = |delta: f32| {
        vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]
    };
    let over_inspector = pos2(1450.0, 600.0);

    for (what, tree) in [("tree", true), ("flat", false)] {
        d.app.config.files_tree_view = tree;
        open_working_changes(&mut d.app);
        d.settle();
        let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
        report(&format!("working changes ({what}), idle"), idle);
        d.step(vec![Event::PointerMoved(over_inspector)]);
        let scroll: Vec<_> = (0..200)
            .map(|i| time(&mut d, wheel(if i < 150 { -300.0 } else { 300.0 })))
            .collect();
        report(&format!("working changes ({what}), scrolling"), scroll);

        let started = std::time::Instant::now();
        d.app.select_commit(head.clone());
        d.run_until("the wide commit", |app| {
            app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
        });
        eprintln!("wide commit shown ({what}): {:.0?}", started.elapsed());
        let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
        report(&format!("wide commit ({what}), idle"), idle);
        d.step(vec![Event::PointerMoved(over_inspector)]);
        let scroll: Vec<_> = (0..200)
            .map(|i| time(&mut d, wheel(if i < 150 { -300.0 } else { 300.0 })))
            .collect();
        report(&format!("wide commit ({what}), scrolling"), scroll);
    }
    // One huge diff in the diff view, when the repository has a changed `huge.txt`.
    if repo.join("huge.txt").exists() {
        open_working_changes(&mut d.app);
        d.settle();
        let file = FileChange {
            status: "M".into(),
            path: "huge.txt".into(),
            old_path: None,
        };
        let started = std::time::Instant::now();
        d.app.inspector_state.selected_file = Some(file.clone());
        d.app.inspector_state.is_working_tree = true;
        d.app.inspector_state.is_staged = false;
        d.app.request_file_diff(DiffSource::Unstaged, &file, true);
        d.run_until("the huge diff", |app| {
            app.inspector_state
                .diff_content
                .as_ref()
                .is_some_and(|diff| diff.len() > 1_000_000)
        });
        eprintln!("huge diff shown: {:.0?}", started.elapsed());
        for mode in [DiffMode::Unified, DiffMode::SideBySide] {
            d.app.config.diff_style = diff_style_of(mode).into();
            d.settle();
            let idle: Vec<_> = (0..30).map(|_| time(&mut d, Vec::new())).collect();
            report(&format!("huge diff ({mode:?}), idle"), idle);
            d.step(vec![Event::PointerMoved(pos2(700.0, 500.0))]);
            let scroll: Vec<_> = (0..100).map(|_| time(&mut d, wheel(-3000.0))).collect();
            report(&format!("huge diff ({mode:?}), scrolling"), scroll);
        }
        // Ctrl+F: each key of the query searches the whole diff again.
        d.key(Key::F, Modifiers::CTRL);
        let typing: Vec<_> = "CHANGED text 9"
            .chars()
            .map(|c| time(&mut d, vec![Event::Text(c.to_string())]))
            .collect();
        assert!(
            d.app
                .inspector_state
                .diff_selection
                .view
                .find
                .query
                .ends_with("text 9"),
            "typed into the search"
        );
        report("huge diff, Ctrl+F typing", typing);
        d.key(Key::Escape, Modifiers::NONE);
    }
    eprintln!("heap at the end: {:.1} MB", live_mb());
}

/// Frame times of a diff of source code, with its syntax colours, in both modes, wrapped
/// and not: `CTRLGIT_BENCH_REPO=/path CTRLGIT_BENCH_FILE=src/main.rs cargo test --release -p
/// ctrlgit-ui --lib bench_code_diff -- --ignored --nocapture`. The file must have unstaged
/// changes.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO and CTRLGIT_BENCH_FILE"]
fn bench_code_diff() {
    let (Some(repo), Some(path)) = (
        std::env::var_os("CTRLGIT_BENCH_REPO"),
        std::env::var("CTRLGIT_BENCH_FILE").ok(),
    ) else {
        return;
    };
    isolate_bench_config();
    let repo = std::path::PathBuf::from(repo);
    let ctx = egui::Context::default();
    let app = CtrlGitApp::from_context(&ctx, Some(repo.clone()), CtrlGitConfig::default());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        inputs: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        tessellate: true,
    };
    d.run_until("the history", |app| {
        app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty()) && !app.is_refreshing
    });
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {} frames",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let wheel = |delta: f32| {
        vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]
    };
    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("idle on the graph", idle);

    open_working_changes(&mut d.app);
    d.settle();
    let file = FileChange {
        status: "M".into(),
        path: path.clone(),
        old_path: None,
    };
    d.app.inspector_state.selected_file = Some(file.clone());
    d.app.inspector_state.is_working_tree = true;
    d.app.inspector_state.is_staged = false;
    d.app.request_file_diff(DiffSource::Unstaged, &file, true);
    d.run_until("the diff", |app| {
        app.inspector_state
            .diff_content
            .as_ref()
            .is_some_and(|diff| !diff.is_empty())
    });
    for wrap in [false, true] {
        d.app.config.diff_word_wrap = wrap;
        for mode in [DiffMode::Unified, DiffMode::SideBySide] {
            d.app.config.diff_style = diff_style_of(mode).into();
            d.settle();
            // The colours arrive from the worker.
            for _ in 0..50 {
                std::thread::sleep(Duration::from_millis(10));
                d.step(Vec::new());
            }
            let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
            report(&format!("{path} ({mode:?}, wrap {wrap}), idle"), idle);
            d.step(vec![Event::PointerMoved(pos2(700.0, 500.0))]);
            let scroll: Vec<_> = (0..200)
                .map(|i| time(&mut d, wheel(if i < 150 { -400.0 } else { 400.0 })))
                .collect();
            report(
                &format!("{path} ({mode:?}, wrap {wrap}), scrolling"),
                scroll,
            );
            let hover: Vec<_> = (0..100)
                .map(|i| {
                    time(
                        &mut d,
                        vec![Event::PointerMoved(pos2(
                            300.0 + (i % 10) as f32 * 80.0,
                            200.0 + (i / 10) as f32 * 50.0,
                        ))],
                    )
                })
                .collect();
            report(
                &format!("{path} ({mode:?}, wrap {wrap}), pointer moving"),
                hover,
            );
        }
    }
    d.app.config.diff_word_wrap = false;

    // Clicking through the changed files: until each diff is read and drawn, and its first
    // frame (the layout is built then).
    let changed: Vec<String> = git_stdout(&repo, &["diff", "--name-only"])
        .lines()
        .map(str::to_string)
        .collect();
    for mode in [DiffMode::Unified, DiffMode::SideBySide] {
        d.app.config.diff_style = diff_style_of(mode).into();
        let (mut shown, mut first) = (Vec::new(), Vec::new());
        for change in changed.iter().take(40) {
            let file = FileChange {
                status: "M".into(),
                path: change.clone(),
                old_path: None,
            };
            let started = std::time::Instant::now();
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.request_file_diff(DiffSource::Unstaged, &file, true);
            let mut frame = Duration::ZERO;
            let deadline = std::time::Instant::now() + Duration::from_secs(20);
            while std::time::Instant::now() < deadline {
                frame = time(&mut d, Vec::new());
                if d.app.inspector_state.diff_content.is_some() && !d.app.diff_loading {
                    break;
                }
            }
            first.push(frame);
            shown.push(started.elapsed());
        }
        report(&format!("click a file until shown ({mode:?})"), shown);
        report(&format!("first frame of a diff ({mode:?})"), first);
    }

    // A comparison of many files of code, when CTRLGIT_BENCH_BASE names a commit.
    if let Ok(base) = std::env::var("CTRLGIT_BENCH_BASE") {
        d.app.compare_base = base;
        d.app.compare_target = "HEAD".into();
        d.app.active_tab = AppTab::Compare;
        d.run_until("the changed files", |app| {
            !app.compare_files_loading && !app.compare_files.is_empty()
        });
        d.run_until("the first diffs", |app| {
            app.compare_diff_pending.is_empty() && !app.compare_diff_cache.is_empty()
        });
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(10));
            d.step(Vec::new());
        }
        let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
        report("compare, idle", idle);
        d.step(vec![Event::PointerMoved(pos2(600.0, 500.0))]);
        let scroll: Vec<_> = (0..300)
            .map(|i| time(&mut d, wheel(if i < 250 { -300.0 } else { 300.0 })))
            .collect();
        report("compare, scrolling", scroll);
    }
    eprintln!("heap at the end: {:.1} MB", live_mb());
}

/// Clicks, frame times and git processes of the conflicts panel and the conflict editor, on a
/// merge stopped at many conflicts (`scripts/bench_repos.py conflicts`):
/// `CTRLGIT_BENCH_REPO=/path cargo test --release -p ctrlgit-ui --lib bench_conflicts -- --ignored --nocapture`.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_conflicts() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    isolate_bench_config();
    let repo =
        canonical_path(&std::path::PathBuf::from(repo)).expect("canonicalize the repository");
    // Saving resolves files: every run starts from the merge stopped at all of its conflicts.
    git(&repo, &["reset", "-q", "--hard", "HEAD"]);
    let merge = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at conflicts");
    let ctx = egui::Context::default();
    let app = CtrlGitApp::from_context(&ctx, Some(repo.clone()), CtrlGitConfig::default());
    let mut d = Driver {
        ctx,
        frame: eframe::Frame::_new_kittest(),
        app,
        widgets: Vec::new(),
        texts: Vec::new(),
        inputs: Vec::new(),
        viewport: vec2(1600.0, 1000.0),
        tessellate: true,
    };
    let started = std::time::Instant::now();
    d.run_until("the conflicts", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| !r.working.conflicts.is_empty())
            && !app.is_refreshing
    });
    eprintln!(
        "open: {:.0?}, {} conflicted files",
        started.elapsed(),
        d.app.repo_state.as_ref().unwrap().working.conflicts.len()
    );
    open_working_changes(&mut d.app);
    d.settle();

    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let report = |what: &str, mut times: Vec<Duration>| {
        times.sort();
        eprintln!(
            "{what}: median {:.2} ms, p90 {:.2} ms, max {:.2} ms over {}",
            ms(times[times.len() / 2]),
            ms(times[times.len() * 9 / 10]),
            ms(*times.last().unwrap()),
            times.len()
        );
    };
    let time = |d: &mut Driver, events: Vec<Event>| {
        let started = std::time::Instant::now();
        d.step(events);
        started.elapsed()
    };
    let wheel = |delta: f32| {
        vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]
    };
    // Finds the widget on an untimed frame with AccessKit on (the window builds its tree only for
    // a screen reader, and a long text costs a node per row), then times the click's frames.
    let click = |d: &mut Driver, label: &str, rightmost: bool| -> Duration {
        d.tessellate = false;
        d.ctx.enable_accesskit();
        d.step(Vec::new());
        d.ctx.disable_accesskit();
        d.tessellate = true;
        let mut matches: Vec<Pos2> = d.widget_matches(label).iter().map(|w| w.center).collect();
        matches.sort_by(|a, b| a.x.total_cmp(&b.x));
        let pos = if rightmost {
            matches.last().copied()
        } else {
            matches.first().copied()
        }
        .unwrap_or_else(|| panic!("no `{label}`: {:?}", d.visible_labels()));
        d.step(vec![Event::PointerMoved(pos)]);
        let started = std::time::Instant::now();
        for pressed in [true, false] {
            d.step(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        started.elapsed()
    };
    let conflict = |path: &str| FileChange {
        status: "C".into(),
        path: path.into(),
        old_path: None,
    };

    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("conflicts panel, idle", idle);

    let paths: Vec<String> = d
        .app
        .repo_state
        .as_ref()
        .unwrap()
        .working
        .conflicts
        .iter()
        .map(|f| f.path.clone())
        .collect();
    let small: Vec<&String> = paths.iter().filter(|p| !p.starts_with("large/")).collect();
    let mut opens = Vec::new();
    let (mut processes, mut probes) = (0, 0);
    for path in small.iter().take(10) {
        let before = last_git_command_id();
        let probes_before = ctrlgit_core::git::inproc::config_probes_on_this_thread();
        let started = std::time::Instant::now();
        d.app.open_conflict_file(conflict(path));
        probes = ctrlgit_core::git::inproc::config_probes_on_this_thread() - probes_before;
        d.step(Vec::new());
        opens.push(started.elapsed());
        processes = git_commands_since(&repo, before).len();
    }
    report("open a 200-line conflict until drawn", opens);
    eprintln!("git processes per open: {processes}, configuration probes: {probes}");

    let big = paths
        .iter()
        .find(|p| p.starts_with("large/"))
        .expect("the big conflicted file")
        .clone();
    let before = last_git_command_id();
    let started = std::time::Instant::now();
    d.app.open_conflict_file(conflict(&big));
    d.step(Vec::new());
    eprintln!(
        "open the 20 000-line, 500-conflict file until drawn: {:.1} ms, {} git processes",
        ms(started.elapsed()),
        git_commands_since(&repo, before).len()
    );
    d.settle();
    let idle: Vec<_> = (0..60).map(|_| time(&mut d, Vec::new())).collect();
    report("big conflict, idle", idle);
    let hover: Vec<_> = (0..60)
        .map(|i| {
            time(
                &mut d,
                vec![Event::PointerMoved(pos2(300.0 + i as f32 * 5.0, 300.0))],
            )
        })
        .collect();
    report("big conflict, pointer over the panes", hover);
    let scroll: Vec<_> = (0..100)
        .map(|i| time(&mut d, wheel(if i < 80 { -400.0 } else { 400.0 })))
        .collect();
    report("big conflict, scrolling the panes", scroll);
    d.step(vec![Event::PointerMoved(pos2(500.0, 800.0))]);
    let scroll: Vec<_> = (0..100)
        .map(|i| time(&mut d, wheel(if i < 80 { -400.0 } else { 400.0 })))
        .collect();
    report("big conflict, scrolling the output", scroll);
    // The scrolling left the first conflict out of view: back to it.
    let editor = d
        .app
        .inspector_state
        .conflict_editor
        .as_mut()
        .expect("the big file is open");
    editor.active_conflict = 1;
    editor.step_conflict(false);
    d.settle();
    let picks: Vec<_> = (0..10)
        .map(|i| {
            let pick = click(
                &mut d,
                &format!("{} conflict {}", if i % 2 == 0 { "B" } else { "A" }, i + 1),
                false,
            );
            pick + click(
                &mut d,
                "Next conflict, after the last the first (F7)",
                false,
            )
        })
        .collect();
    report(
        "big conflict, pick a side and go to the next one (4 frames)",
        picks,
    );
    let take_all = click(&mut d, "Take all of B", true);
    eprintln!("big conflict, take all of B: {:.1} ms", ms(take_all));
    let idle: Vec<_> = (0..30).map(|_| time(&mut d, Vec::new())).collect();
    report("big conflict, idle with every conflict resolved", idle);

    // Resolve small files one after the other, as Save opens the next conflicted file.
    d.app.open_conflict_file(conflict(small[0]));
    d.settle();
    let mut saves = Vec::new();
    let mut processes = 0;
    for _ in 0..5 {
        let path = d
            .app
            .inspector_state
            .conflict_editor
            .as_ref()
            .map(|e| e.path.clone());
        click(&mut d, "Take all of B", true);
        d.step(Vec::new());
        let before = last_git_command_id();
        let took = click(&mut d, "Save and mark resolved", false);
        let next = d
            .app
            .inspector_state
            .conflict_editor
            .as_ref()
            .map(|e| e.path.clone());
        assert_ne!(path, next, "Save opens the next conflict");
        saves.push(took);
        processes = git_commands_since(&repo, before).len();
        d.run_until("the refresh after saving", |app| !app.is_refreshing);
        d.step(Vec::new());
    }
    report("save and open the next conflict (2 frames)", saves);
    eprintln!("git processes per save: {processes}");
}

/// Two repositories, each stopped at a merge conflict on `conflict.txt`.
fn two_merge_conflict_repos(area: &Path) -> (PathBuf, PathBuf) {
    let first = merge_conflict_repo(area);
    let second_area = area.join("second");
    fs::create_dir_all(&second_area).expect("create the second area");
    (first, merge_conflict_repo(&second_area))
}

fn status_text(app: &CtrlGitApp) -> String {
    app.status_message
        .as_ref()
        .map(|m| m.0.clone())
        .unwrap_or_default()
}

fn has_unmerged_files(repo: &Path) -> bool {
    !git_stdout(repo, &["ls-files", "--unmerged"])
        .trim()
        .is_empty()
}

#[test]
fn e2e_leaving_a_repository_with_unsaved_merge_tool_picks_asks_first() {
    run_isolated(
        "e2e_leaving_a_repository_with_unsaved_merge_tool_picks_asks_first",
        |area| {
            let (first, second) = two_merge_conflict_repos(area);
            let mut d = Driver::open(&first);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.click_label("Take all of B");
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| e.has_unsaved_work())
            );

            // Stay: nothing changes, the picks are still there.
            d.app.open_repository(second.to_string_lossy().into_owned());
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::LeaveConfirm {
                    target: LeaveTarget::OpenRepository(_),
                    ..
                })
            ));
            d.settle();
            assert!(d.has("Leave This Repository?"), "{:?}", d.visible_labels());
            d.click_label("Stay (Esc)");
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(d.app.repo_root, first.to_string_lossy());
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| e.has_unsaved_work())
            );

            // Leave anyway: the second repository opens; the first keeps its conflict on disk.
            d.app.open_repository(second.to_string_lossy().into_owned());
            d.settle();
            d.click_label("Leave anyway");
            d.run_until("the second repository", |app| {
                app.repo_root == second.to_string_lossy() && in_merge_with_conflicts(app)
            });
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| !e.has_unsaved_work()),
                "the second repository auto-opens its conflict editor with no unsaved edits"
            );
            assert!(
                has_unmerged_files(&first),
                "nothing was written to the first repository"
            );

            // Without unsaved work there is nothing to ask.
            d.app.open_repository(first.to_string_lossy().into_owned());
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(d.app.repo_root, first.to_string_lossy());
        },
    );
}

#[test]
fn e2e_an_edited_operation_message_survives_a_visit_to_another_repository() {
    run_isolated(
        "e2e_an_edited_operation_message_survives_a_visit_to_another_repository",
        |area| {
            let (first, second) = two_merge_conflict_repos(area);
            let mut d = Driver::open(&first);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.app.inspector_state.operation_summary = "My own merge message".into();
            d.app.open_repository(second.to_string_lossy().into_owned());
            assert!(
                d.app.prompt_modal.is_none(),
                "the message is kept, not lost: no question"
            );
            d.run_until("the second repository", |app| {
                app.repo_root == second.to_string_lossy() && in_merge_with_conflicts(app)
            });
            d.settle();
            assert_eq!(
                d.app.inspector_state.operation_summary,
                "Merge branch 'incoming'"
            );

            d.app.open_repository(first.to_string_lossy().into_owned());
            d.run_until("the first repository", |app| {
                app.repo_root == first.to_string_lossy() && in_merge_with_conflicts(app)
            });
            d.settle();
            assert_eq!(
                d.app.inspector_state.operation_summary,
                "My own merge message"
            );
        },
    );
}

#[test]
fn e2e_quitting_asks_while_git_runs_or_work_is_unsaved() {
    run_isolated(
        "e2e_quitting_asks_while_git_runs_or_work_is_unsaved",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            // Nothing to lose: the window closes.
            d.app.handle_close_request(&d.ctx.clone(), true);
            assert!(d.app.prompt_modal.is_none());

            // An edited operation message.
            d.app.inspector_state.operation_summary = "Edited".into();
            d.app.handle_close_request(&d.ctx.clone(), true);
            match &d.app.prompt_modal {
                Some(PromptModal::LeaveConfirm {
                    target: LeaveTarget::Quit,
                    reasons,
                    running: false,
                }) => {
                    assert!(
                        reasons.iter().any(|r| r.contains("commit message")),
                        "{reasons:?}"
                    );
                }
                other => panic!("expected the quit question, got {}", other.is_some()),
            }
            d.settle();
            d.click_label("Stay (Esc)");
            assert!(!d.app.quit_confirmed);

            // A Git command still running: quitting can wait for it.
            d.app
                .git_actions
                .insert(d.app.repo_root.clone(), "Interactive rebase".into());
            d.app.handle_close_request(&d.ctx.clone(), true);
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::LeaveConfirm { running: true, .. })
            ));
            d.settle();
            assert!(d.has("Quit CtrlGit?"), "{:?}", d.visible_labels());
            d.click_label("Quit when finished");
            assert!(d.app.quit_when_idle && !d.app.quit_confirmed);
            d.settle();
            assert!(!d.app.quit_confirmed, "still running");
            d.app.git_actions.clear();
            d.settle();
            assert!(d.app.quit_confirmed, "quits once the command is done");
        },
    );
}

#[test]
fn e2e_a_result_from_a_repository_left_meanwhile_stays_there() {
    run_isolated(
        "e2e_a_result_from_a_repository_left_meanwhile_stays_there",
        |area| {
            let repo = fixture_repo(area);
            let elsewhere = area.join("elsewhere");
            let mut d = Driver::open(&repo);
            d.app
                .git_actions
                .insert(elsewhere.to_string_lossy().into_owned(), "Push".into());
            d.app
                .git_action_tx
                .send((
                    elsewhere.to_string_lossy().into_owned(),
                    "Push".into(),
                    Err("! [rejected] main -> main (non-fast-forward)".into()),
                ))
                .expect("send the push result");
            d.settle();
            assert!(
                d.app.prompt_modal.is_none(),
                "no force push offered for this repository"
            );
            assert!(d.app.git_actions.is_empty());
            let status = status_text(&d.app);
            assert!(status.contains("Push failed in elsewhere"), "{status}");
        },
    );
}

#[test]
fn e2e_a_merge_tool_closed_after_switching_resolves_its_own_repository() {
    run_isolated(
        "e2e_a_merge_tool_closed_after_switching_resolves_its_own_repository",
        |area| {
            let (first, second) = two_merge_conflict_repos(area);
            let gate = area.join("gate");
            let mut d = Driver::open_with(&first, |app| {
                // Keeps the incoming version once the test lets it close.
                app.config.merge_tool_command = format!(
                    r#"sh -c 'while [ ! -e {} ]; do sleep 0.05; done; cp "$1" "$2"' tool $REMOTE $MERGED"#,
                    gate.to_string_lossy().replace('\\', "/")
                );
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.click_label("Open in sh");
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| e.external_running)
            );

            d.app.open_repository(second.to_string_lossy().into_owned());
            d.run_until("the second repository", |app| {
                app.repo_root == second.to_string_lossy() && in_merge_with_conflicts(app)
            });
            fs::write(&gate, "").expect("let the tool close");
            d.run_until("the tool's result", |app| {
                status_text(app).contains("Resolved 'conflict.txt' in merge")
            });
            assert!(!has_unmerged_files(&first), "resolved where the tool ran");
            assert!(
                has_unmerged_files(&second),
                "the repository on screen is untouched"
            );
        },
    );
}

/// A cherry-pick of two commits stopped at the first, whose only change conflicts.
fn cherry_pick_conflict_repo(area: &Path) -> PathBuf {
    let repo = area.join("pick");
    fs::create_dir_all(&repo).expect("create cherry-pick repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("f.txt"), "base\n").expect("write base");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    fs::write(repo.join("f.txt"), "topic\n").expect("write topic");
    git(&repo, &["commit", "-qam", "topic change"]);
    fs::write(repo.join("g.txt"), "new\n").expect("write g");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "add g"]);
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("f.txt"), "main\n").expect("write main");
    git(&repo, &["commit", "-qam", "main change"]);
    let pick = Command::new("git")
        .args(["cherry-pick", "topic~1", "topic"])
        .current_dir(&repo)
        .output()
        .expect("start the cherry-pick");
    assert!(
        !pick.status.success(),
        "the cherry-pick stops at a conflict"
    );
    canonical_path(&repo).expect("canonicalize cherry-pick repository")
}

#[test]
fn e2e_a_cherry_pick_left_empty_by_its_resolution_is_skipped() {
    run_isolated(
        "e2e_a_cherry_pick_left_empty_by_its_resolution_is_skipped",
        |area| {
            let repo = cherry_pick_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the cherry-pick to be detected", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.operation.as_deref() == Some("cherry-pick") && r.operation_detail.is_some()
                })
            });
            // Resolved by keeping the current side: nothing is left of the picked commit.
            fs::write(repo.join("f.txt"), "main\n").expect("keep main's line");
            git(&repo, &["add", "f.txt"]);
            d.app.refresh_state();
            d.run_until("the conflict to be resolved", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.is_empty())
            });
            d.settle();
            d.click_label("Continue Cherry-pick");
            d.run_until("continue to fail", |app| {
                !app.git_action_running() && !app.is_refreshing
            });
            assert!(
                status_text(&d.app).contains("skip this commit"),
                "{}",
                status_text(&d.app)
            );

            let commit = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.operation_detail.as_ref())
                .and_then(|o| o.commit.clone());
            let label = format!("Skip commit {}", commit.expect("the stopped commit"));
            d.settle();
            d.click_label(&label);
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::SkipCommitConfirm { .. })
            ));
            d.settle();
            d.click_label("Skip commit");
            d.run_until("the cherry-pick to finish", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-2", "--format=%s"]).trim(),
                "add g\nmain change"
            );
            assert_eq!(
                fs::read_to_string(repo.join("f.txt")).expect("read f"),
                "main\n"
            );
        },
    );
}

#[test]
fn e2e_a_lock_file_left_by_an_interrupted_command_can_be_removed() {
    run_isolated(
        "e2e_a_lock_file_left_by_an_interrupted_command_can_be_removed",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let lock = repo.join(".git/index.lock");
            let file = fs::File::create(&lock).expect("leave a lock file");
            file.set_modified(SystemTime::now() - Duration::from_secs(600))
                .expect("age it");
            drop(file);

            d.click_label("Stage all");
            d.run_until("staging to fail on the lock", |app| {
                matches!(app.prompt_modal, Some(PromptModal::RemoveStaleLock { .. }))
            });
            d.settle();
            assert!(d.has("Remove Git Lock File"), "{:?}", d.visible_labels());
            d.click_label("Remove lock file");
            assert!(!lock.exists());
            d.click_label("Stage all");
            d.run_until("staging to work", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.unstaged.is_empty())
            });
        },
    );
}

#[test]
fn e2e_top_bar_zoom_controls_adjust_and_persist_zoom() {
    run_isolated(
        "e2e_top_bar_zoom_controls_adjust_and_persist_zoom",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();

            let zoom_out = d.target("Zoom Out (Ctrl+-)").expect("Zoom Out button");
            let zoom_pct = d.target("100%").expect("100% zoom indicator");
            let zoom_in = d.target("Zoom In (Ctrl++)").expect("Zoom In button");
            let sidebar_btn = d
                .target("Hide Left Sidebar (Ctrl+Shift+B)")
                .expect("Left sidebar toggle");
            let inspector_btn = d
                .target("Hide Inspector Panel (Ctrl+B)")
                .expect("Inspector toggle");

            assert!(
                zoom_out.x < zoom_pct.x
                    && zoom_pct.x < zoom_in.x
                    && zoom_in.x < sidebar_btn.x
                    && sidebar_btn.x < inspector_btn.x,
                "zoom controls sit left of the panel toggles: out={zoom_out:?}, pct={zoom_pct:?}, in={zoom_in:?}, sb={sidebar_btn:?}, insp={inspector_btn:?}"
            );

            // 100% is the window scaled by the base, 110%.
            assert!((d.ctx.zoom_factor() - ctrlgit_core::config::UI_ZOOM_BASE).abs() < 0.005);

            d.click_label("Zoom In (Ctrl++)");
            d.settle();
            assert!((d.app.config.ui_zoom_factor - 1.1).abs() < 0.005);
            assert!((d.ctx.zoom_factor() - 1.1 * ctrlgit_core::config::UI_ZOOM_BASE).abs() < 0.005);
            assert!(d.has("110%"));

            let saved = ctrlgit_core::config::load_config();
            assert!(
                (saved.ui_zoom_factor - 1.1).abs() < 0.005,
                "zoom factor is saved to config.json: {}",
                saved.ui_zoom_factor
            );

            let mut restarted = Driver::open_with_config(&repo, saved);
            restarted.settle();
            assert!(
                (restarted.ctx.zoom_factor() - 1.1 * ctrlgit_core::config::UI_ZOOM_BASE).abs()
                    < 0.005
            );
            assert!(restarted.has("110%"));

            restarted.click_label("Zoom Out (Ctrl+-)");
            restarted.settle();
            restarted.click_label("Zoom Out (Ctrl+-)");
            restarted.settle();
            assert!((restarted.app.config.ui_zoom_factor - 0.9).abs() < 0.005);
            assert!(restarted.has("90%"));

            restarted.click_label("Reset Zoom");
            restarted.settle();
            assert!((restarted.app.config.ui_zoom_factor - 1.0).abs() < 0.005);
            assert!(restarted.has("100%"));
            let reset_saved = ctrlgit_core::config::load_config();
            assert!((reset_saved.ui_zoom_factor - 1.0).abs() < 0.005);

            // The keyboard steps the same 10%, and Ctrl+0 comes back to 100%.
            restarted.key(Key::Equals, Modifiers::CTRL);
            assert!((restarted.app.config.ui_zoom_factor - 1.1).abs() < 0.005);
            assert!(restarted.has("110%"));
            restarted.key(Key::Minus, Modifiers::CTRL);
            restarted.key(Key::Minus, Modifiers::CTRL);
            assert!((restarted.app.config.ui_zoom_factor - 0.9).abs() < 0.005);
            restarted.key(Key::Num0, Modifiers::CTRL);
            assert!((restarted.app.config.ui_zoom_factor - 1.0).abs() < 0.005);
            assert!(
                (restarted.ctx.zoom_factor() - ctrlgit_core::config::UI_ZOOM_BASE).abs() < 0.005
            );
        },
    );
}

#[test]
fn e2e_conflict_resolution_auto_opens_hides_sidebar_counts_commits_and_restarts() {
    run_isolated(
        "e2e_conflict_resolution_auto_opens_hides_sidebar_counts_commits_and_restarts",
        |area| {
            let repo = area.join("rebase-multi");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f1.txt"), "base 1\n").unwrap();
            fs::write(repo.join("f2.txt"), "base 2\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);

            git(&repo, &["checkout", "-q", "-b", "feature"]);
            fs::write(repo.join("f1.txt"), "feature 1\n").unwrap();
            git(&repo, &["commit", "-qam", "feature commit 1"]);
            fs::write(repo.join("f2.txt"), "feature 2\n").unwrap();
            git(&repo, &["commit", "-qam", "feature commit 2"]);

            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("f1.txt"), "main 1\n").unwrap();
            fs::write(repo.join("f2.txt"), "main 2\n").unwrap();
            git(&repo, &["commit", "-qam", "main change"]);
            git(&repo, &["checkout", "-q", "feature"]);

            let rebase = Command::new("git")
                .args(["rebase", "main"])
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(!rebase.status.success(), "the rebase stops at commit 1");
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.operation.as_deref() == Some("rebase") && r.operation_detail.is_some()
                })
            });
            d.settle();

            // 1. Conflict editor opens immediately without clicking "Resolve Conflicts (1)".
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "conflict editor auto-opened immediately"
            );
            // 2. Left sidebar is hidden while in conflict editor by default.
            assert!(
                !d.app.is_sidebar_visible(),
                "left sidebar is hidden during conflict resolution"
            );
            // 3. Step counter shows "Commit 1 of 2".
            assert!(
                d.has("Commit 1 of 2"),
                "missing Commit 1 of 2 in {:?}",
                d.visible_labels()
            );

            // Resolve commit 1, then test "Restart Conflicts" before continuing.
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("commit 1 conflict resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            assert!(
                d.app.is_sidebar_visible(),
                "left sidebar returns when conflict editor closes"
            );
            assert!(
                d.has("Restart Conflicts") && d.has("Restart conflicts"),
                "restart buttons shown in banner and Resolved Files: {:?}",
                d.visible_labels()
            );

            // Restart conflicts on commit 1 asks first: the resolution would be lost
            // (docs/CODE_REVIEW_2026-11.md, 5.4). Keeping it changes nothing.
            let resolved = d
                .app
                .repo_state
                .as_ref()
                .map(|r| r.working.clone().staged)
                .unwrap_or_default();
            d.click_label("Restart Conflicts");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::RestartConflictsConfirm { paths: None })
            ));
            d.click_label("Keep resolutions");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty() && r.working.staged == resolved)
            );
            // Confirmed: restores conflict markers and reopens conflict editor.
            d.click_label("Restart Conflicts");
            d.click_label("Put markers back");
            d.run_until("conflict restored on commit 1", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "conflict editor reopened after Restart Conflicts"
            );
            assert!(!d.app.is_sidebar_visible());

            // Resolve commit 1 again and continue to commit 2 using the top banner button.
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("commit 1 conflict resolved again", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            d.click_label("Continue Rebase…");
            d.run_until("rebase advances to commit 2", |app| {
                !app.git_action_running()
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.operation_detail.as_ref())
                        .and_then(|det| det.current_step)
                        == Some(2)
            });
            d.settle();

            // Commit 2 auto-opens its conflict editor and shows "Commit 2 of 2".
            assert!(d.has("Commit 2 of 2"), "{:?}", d.visible_labels());
            assert!(d.app.inspector_state.conflict_editor.is_some());

            // Simulate closing and reopening the application mid-rebase on commit 2.
            let mut reopened = Driver::open(&repo);
            reopened.run_until("reopened repo detects rebase step 2", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.operation_detail.as_ref())
                        .and_then(|det| det.current_step)
                        == Some(2)
            });
            reopened.settle();
            assert!(reopened.has("Commit 2 of 2"));
            assert!(reopened.app.inspector_state.conflict_editor.is_some());
        },
    );
}

/// Started on a commit that worked, the bisect asks for a bad one: the pick button says so,
/// in red, and marks the commit bad.
#[test]
fn e2e_bisect_started_on_a_good_commit_asks_for_a_bad_one() {
    run_isolated(
        "e2e_bisect_started_on_a_good_commit_asks_for_a_bad_one",
        |area| {
            use ctrlgit_core::bisect::BisectPhase;
            let repo = fixture_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "--short", "HEAD"])
                .trim()
                .to_string();
            // Only a good commit marked, as `git bisect start; git bisect good` in a terminal leaves it.
            git(&repo, &["bisect", "start"]);
            git(&repo, &["bisect", "good", "HEAD~1"]);
            let mut d = Driver::open(&repo);
            d.run_until("the bisect", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.bisect.is_some())
            });
            d.settle();
            d.click_label("Bisect");
            d.run_until("the bisect to ask for a bad commit", |app| {
                app.bisect_view
                    .as_ref()
                    .is_some_and(|v| v.phase == BisectPhase::NeedBad)
            });
            d.settle();
            assert!(d.has("Mark Bad"), "{:?}", d.visible_labels());
            assert!(!d.has("Mark Good"), "the pick marks the missing bad commit");

            d.click_label(&format!("Mark {head} bad"));
            d.run_until("the first bad commit", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .bisect_view
                        .as_ref()
                        .is_some_and(|v| matches!(v.phase, BisectPhase::Found { .. }))
            });
            let bad = git_stdout(&repo, &["rev-parse", "refs/bisect/bad"])
                .trim()
                .to_string();
            assert_eq!(bad, head_hash(&repo), "the picked commit is the bad one");
        },
    );
}

/// Checking out a tag from the sidebar moves HEAD there (detached), not only the selection.
#[test]
fn e2e_sidebar_checks_out_a_tag() {
    run_isolated("e2e_sidebar_checks_out_a_tag", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["tag", "release-one", "HEAD~1"]);
        let tagged = git_stdout(&repo, &["rev-parse", "HEAD~1"])
            .trim()
            .to_string();
        let mut d = Driver::open(&repo);
        d.run_until("the tag", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.tags.iter().any(|t| t.name == "release-one"))
        });
        d.click_label("TAGS section");
        d.settle();
        // The graph draws the tag too: the sidebar's is the leftmost.
        let pos = d
            .texts
            .iter()
            .filter(|hit| hit.text == "release-one" && hit.clip.contains(hit.center))
            .map(|hit| hit.center)
            .min_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap_or_else(|| panic!("no tag in the sidebar: {:?}", d.visible_labels()));
        d.click_with(pos, PointerButton::Secondary);
        d.click_label("✓ Checkout Tag (detached)");
        d.run_until("the tag checkout", |app| {
            app.local_jobs_pending == 0
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.head.as_deref() == Some(tagged.as_str()))
        });
        assert_eq!(head_hash(&repo), tagged);
        assert!(
            git_stdout(&repo, &["branch", "--show-current"])
                .trim()
                .is_empty(),
            "detached"
        );
    });
}

/// Committing every change removes the working-tree row: the new commit is selected.
#[test]
fn e2e_committing_everything_selects_the_new_commit() {
    run_isolated("e2e_committing_everything_selects_the_new_commit", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.click_label("Stage all");
        d.run_until("the change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });
        d.click_label("Summary (Ctrl+Enter to commit)");
        d.type_text("Everything");
        d.click_label("Commit changes to 1 file");
        let before = d.app.repo_state.as_ref().and_then(|r| r.head.clone());
        d.run_until("the new commit to be selected", |app| {
            let head = app.repo_state.as_ref().and_then(|r| r.head.clone());
            head != before && head.is_some_and(|head| app.selected_hashes.contains(&head))
        });
        assert!(!d.app.selected_hashes.contains("WORKTREE"));
        assert_eq!(d.app.selected_hashes.len(), 1);
    });
}

/// A file changed in both sections is selected in one: selecting files among the unstaged
/// changes offers to stage them, and nothing to unstage.
#[test]
fn e2e_changes_selection_belongs_to_one_section() {
    run_isolated("e2e_changes_selection_belongs_to_one_section", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("a.txt"), "one\ntwo\nstaged\n").expect("edit a.txt");
        git(&repo, &["add", "-A"]);
        fs::write(repo.join("a.txt"), "one\ntwo\nstaged\nunstaged\n").expect("edit a.txt again");
        fs::write(repo.join("dir/b.txt"), "bee changed again\n").expect("edit dir/b.txt again");
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.run_until("both sections", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.len() == 2 && r.working.unstaged.len() == 2)
        });
        d.app.inspector_state.selected_files = ["a.txt", "dir/b.txt"].map(String::from).into();
        d.settle();
        assert!(d.has("Stage (2)"), "{:?}", d.visible_labels());
        assert!(
            !d.has("Unstage (2)"),
            "the staged section has nothing selected"
        );

        d.app.inspector_state.clear_file_selection();
        d.app.inspector_state.selected_staged_files =
            ["a.txt", "dir/b.txt"].map(String::from).into();
        d.settle();
        assert!(d.has("Unstage (2)"), "{:?}", d.visible_labels());
        assert!(!d.has("Stage (2)"));
    });
}

/// Unstaging a staged rename puts the old file back in the index too.
#[test]
fn e2e_unstaging_a_rename_unstages_both_names() {
    run_isolated("e2e_unstaging_a_rename_unstages_both_names", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "push", "-q"]);
        git(&repo, &["mv", "a.txt", "renamed.txt"]);
        let mut d = Driver::open_with(&repo, |app| app.config.files_tree_view = false);
        d.click_label("Changes");
        d.run_until("the staged rename", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.iter().any(|f| f.old_path.is_some()))
        });
        d.settle();
        d.context_click_label("a.txt → renamed.txt");
        d.click_label("Unstage File");
        d.run_until("the rename to be unstaged", |app| {
            app.local_jobs_pending == 0
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.is_empty())
        });
        assert!(
            git_stdout(&repo, &["diff", "--cached", "--name-only"])
                .trim()
                .is_empty()
        );
    });
}

/// A long path in the path view keeps the file's name whole, right after what fits of its folders.
#[test]
fn e2e_path_view_keeps_the_file_name_of_a_long_path_whole() {
    run_isolated(
        "e2e_path_view_keeps_the_file_name_of_a_long_path_whole",
        |area| {
            let repo = fixture_repo(area);
            let folders = "packages/a-rather-long-folder-name/another-rather-long-folder-name/one-more-for-good-measure/src";
            fs::create_dir_all(repo.join(folders)).expect("create folders");
            fs::write(repo.join(folders).join("the_file.rs"), "x\n").expect("write the file");
            git(&repo, &["add", "-A"]);
            let mut d = Driver::open_with(&repo, |app| app.config.files_tree_view = false);
            d.click_label("Changes");
            d.settle();

            let name = d
                .texts
                .iter()
                .find(|hit| hit.text == "the_file.rs")
                .expect("the name, whole")
                .clone();
            let cut = d
                .texts
                .iter()
                .find(|hit| hit.text == folders)
                .expect("what fits of the folders");
            assert!(
                cut.rows[0] < folders.chars().count(),
                "the folders are shortened: {:?}",
                cut.rows
            );
            assert!(cut.rect.right() < name.rect.left(), "the name follows them");
            assert!(
                name.rect.right() <= name.clip.right(),
                "the name is not cut by the panel"
            );
            assert!(
                d.has(&format!("{folders}/the_file.rs")),
                "the row is named by its whole path"
            );

            d.key(Key::J, Modifiers::CTRL);
            d.settle();
            d.key(Key::J, Modifiers::CTRL);
            d.settle();
            // Short paths are left alone: folders and name, whole.
            let short = d
                .texts
                .iter()
                .find(|hit| hit.text == "dir/")
                .expect("the folder of a short path");
            assert_eq!(short.rows, ["dir/".len()]);
        },
    );
}

/// The graph and the sidebar put what a message says first and the rest after it; a stash has no
/// label of its own, and the commit being written shows on the WIP row once it has a title.
#[test]
fn e2e_lists_show_the_title_and_the_rest_of_the_message_after_it() {
    run_isolated(
        "e2e_lists_show_the_title_and_the_rest_of_the_message_after_it",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "my named stash"]);
            git(
                &repo,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "A title",
                    "-m",
                    "why it was done,\nin two lines",
                    "-m",
                    "Signed-off-by: Someone <someone@example.invalid>",
                ],
            );
            git(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "Only a title"],
            );
            fs::write(repo.join("a.txt"), "edited\n").expect("edit a.txt");
            let branch = git_stdout(&repo, &["branch", "--show-current"])
                .trim()
                .to_string();

            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.settle();
            let text = |d: &Driver, label: &str| {
                d.texts
                    .iter()
                    .find(|hit| hit.text == label)
                    .unwrap_or_else(|| panic!("`{label}` is drawn"))
                    .clone()
            };

            let (title, tail) = (
                text(&d, "A title"),
                text(&d, "why it was done, in two lines"),
            );
            assert_eq!(title.center.y, tail.center.y);
            assert!(title.rect.right() < tail.rect.left());

            // The sidebar's row and the graph's.
            assert_eq!(
                d.texts
                    .iter()
                    .filter(|hit| hit.text == "my named stash")
                    .count(),
                2
            );
            assert_eq!(
                d.texts
                    .iter()
                    .filter(|hit| hit.text == format!("On {branch}"))
                    .count(),
                2
            );
            assert!(!d.has("Stash label stash@{0}"));

            assert!(d.has_text_starting_with("// WIP"));
            d.app.inspector_state.commit_message = "Draft title".to_string();
            d.app.inspector_state.commit_description = "Draft why\nand more".to_string();
            d.settle();
            let tail = text(&d, "Draft why and more");
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text == "Draft title" && hit.center.y == tail.center.y),
                "on the WIP row"
            );
            assert!(!d.has_text_starting_with("// WIP"));
        },
    );
}

/// The Files tree's folder menu closes and opens the folder.
#[test]
fn e2e_files_folder_menu_expands_and_collapses_it() {
    run_isolated("e2e_files_folder_menu_expands_and_collapses_it", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Files");
        d.run_until("the repository files", |app| {
            app.sidebar_state.expanded_folders.contains("dir")
        });
        d.settle();
        // The inspector lists a `dir` folder too: the sidebar's is the leftmost.
        let folder = |d: &Driver| {
            d.texts
                .iter()
                .filter(|hit| hit.text == "dir" && hit.clip.contains(hit.center))
                .map(|hit| hit.center)
                .min_by(|a, b| a.x.total_cmp(&b.x))
                .expect("the dir folder")
        };
        assert!(
            d.app.sidebar_state.expanded_folders.contains("dir"),
            "folders start open"
        );

        let pos = folder(&d);
        d.click_with(pos, PointerButton::Secondary);
        d.click_label("Collapse Folder");
        d.settle();
        assert!(!d.app.sidebar_state.expanded_folders.contains("dir"));

        let pos = folder(&d);
        d.click_with(pos, PointerButton::Secondary);
        d.click_label("Expand Folder");
        d.settle();
        assert!(d.app.sidebar_state.expanded_folders.contains("dir"));
    });
}

#[test]
fn e2e_diff_view_rereads_another_encoding_wraps_and_highlights_a_word() {
    run_isolated(
        "e2e_diff_view_rereads_another_encoding_wraps_and_highlights_a_word",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("latin.txt"), b"caf\xe9 au lait\n").expect("write latin.txt");
            git(&repo, &["add", "latin.txt"]);
            git(&repo, &["commit", "-qm", "latin"]);
            fs::write(repo.join("latin.txt"), b"caf\xe9 cr\xe8me au lait\n")
                .expect("edit latin.txt");
            let mut d = Driver::open(&repo);
            let file = FileChange {
                status: "M".into(),
                path: "latin.txt".into(),
                old_path: None,
            };
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.inspector_state.is_working_tree = true;
            d.app.request_file_diff(DiffSource::Unstaged, &file, true);
            d.run_until("the diff read as UTF-8", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| diff.contains("+caf"))
            });
            d.settle();
            assert!(d.app.diff_has_invalid_utf8, "Latin-1 bytes aren't UTF-8");
            assert_eq!(d.app.diff_encoding, None);

            // Read it again in Windows 1252 from the encoding button.
            d.click_label("UTF-8");
            d.click_label("Western (Windows 1252, ISO 8859-1)    windows-1252");
            d.run_until("the diff read in Windows 1252", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| diff.contains("+café crème au lait"))
            });
            d.settle();
            assert_eq!(d.app.diff_encoding, Some("windows-1252"));
            assert!(!d.app.diff_has_invalid_utf8);
            assert!(d.has("café crème au lait"), "the line is drawn decoded");

            // Back to UTF-8, then guessed: the guess finds Windows 1252 again.
            d.click_label("windows-1252");
            d.click_label("Unicode (UTF-8)    UTF-8");
            d.run_until("the diff read as UTF-8 again", |app| {
                app.diff_encoding.is_none() && app.diff_has_invalid_utf8
            });
            assert!(!d.app.file_encodings.contains_key("latin.txt"));
            d.settle();
            d.click_label("UTF-8");
            d.click_label("Guess encoding");
            d.run_until("the guessed encoding", |app| {
                app.diff_encoding == Some("windows-1252")
            });
            assert_eq!(
                d.app.file_encodings.get("latin.txt").map(String::as_str),
                Some(ctrlgit_core::encoding::GUESS)
            );
            d.settle();

            // Alt+Z wraps long lines, and again unwraps them.
            assert!(!d.app.config.diff_word_wrap);
            d.key(Key::Z, Modifiers::ALT);
            assert!(d.app.config.diff_word_wrap);
            d.key(Key::Z, Modifiers::ALT);
            assert!(!d.app.config.diff_word_wrap);

            // A double click on a word selects it; Esc drops the selection before closing the diff.
            let line = d
                .texts
                .iter()
                .rev()
                .find(|hit| hit.text == "café crème au lait")
                .map(|hit| hit.rect)
                .expect("the added line");
            let char_w = line.width() / "café crème au lait".chars().count() as f32;
            d.double_click(pos2(line.left() + char_w * 7.5, line.center().y));
            let selection = d
                .app
                .inspector_state
                .diff_selection
                .view
                .selection
                .expect("the word is selected");
            // "café " is 6 bytes, "crème" 6 more.
            assert_eq!((selection.start().col, selection.end().col), (6, 12));
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.inspector_state.diff_selection.view.selection, None);
            assert!(
                d.app.inspector_state.selected_file.is_some(),
                "the first Esc only drops the selection"
            );
        },
    );
}

#[test]
fn e2e_file_view_reads_a_file_in_the_guessed_encoding() {
    run_isolated(
        "e2e_file_view_reads_a_file_in_the_guessed_encoding",
        |area| {
            let repo = fixture_repo(area);
            let text = "Perché è così difficile? Più caffè, già pronto, però è là.\n";
            // Latin-1, which these letters share with Windows 1252.
            let latin: Vec<u8> = text.chars().map(|c| c as u32 as u8).collect();
            fs::write(repo.join("latin.txt"), &latin).expect("write latin.txt");
            let mut d = Driver::open(&repo);
            d.app.open_editor_file("latin.txt".into());
            d.settle();
            assert_eq!(d.app.editor_encoding, "UTF-8");
            assert!(d.app.editor_has_invalid_text);

            d.click_label("UTF-8");
            d.click_label("Guess encoding");
            assert_eq!(d.app.editor_encoding, "windows-1252");
            assert!(!d.app.editor_has_invalid_text);
            assert_eq!(d.app.editor_file_content.as_deref(), Some(text));
            d.settle();
            assert!(d.has(text.trim_end()));
        },
    );
}

/// Opens the unstaged diff of `path` and waits for it to contain `marker`.
fn open_unstaged_diff(d: &mut Driver, path: &str, marker: &str) {
    let file = FileChange {
        status: "M".into(),
        path: path.into(),
        old_path: None,
    };
    d.app.inspector_state.selected_file = Some(file.clone());
    d.app.inspector_state.is_working_tree = true;
    d.app.inspector_state.is_staged = false;
    d.app.request_file_diff(DiffSource::Unstaged, &file, true);
    d.run_until("the diff", |app| {
        app.inspector_state
            .diff_content
            .as_deref()
            .is_some_and(|t| t.contains(marker))
    });
    d.settle();
}

/// Lets egui's double-click window pass, so the next click counts as a first one.
fn pause_clicks(d: &mut Driver) {
    for _ in 0..40 {
        d.step(Vec::new());
    }
}

fn text_rect(d: &Driver, text: &str) -> Rect {
    d.texts
        .iter()
        .rev()
        .find(|hit| hit.text == text)
        .map(|hit| hit.rect)
        .unwrap_or_else(|| panic!("no `{text}` drawn"))
}

#[test]
fn e2e_diff_view_selects_text_searches_it_and_stages_the_selected_lines() {
    run_isolated(
        "e2e_diff_view_selects_text_searches_it_and_stages_the_selected_lines",
        |area| {
            let repo = fixture_repo(area);
            fs::write(
                repo.join("notes.txt"),
                "alpha one\nbeta two\ngamma three\nalpha four\n",
            )
            .expect("write notes.txt");
            git(&repo, &["add", "notes.txt"]);
            git(&repo, &["commit", "-qm", "notes"]);
            fs::write(
                repo.join("notes.txt"),
                "alpha one\nbeta 2\ngamma three\nalpha four\nalpha five\n",
            )
            .expect("edit notes.txt");
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "notes.txt", "+alpha five");
            let selection = |d: &Driver| d.app.inspector_state.diff_selection.view.selection;

            // A click places the caret; a double click selects a word, whose other occurrences
            // are highlighted and marked in the ruler.
            let gamma = text_rect(&d, "gamma three");
            d.click(pos2(gamma.left() + 20.0, gamma.center().y));
            let caret = selection(&d).expect("a caret");
            assert!(caret.is_empty());
            assert_eq!(
                d.app.inspector_state.diff_selection.selected_changes, 0,
                "a context line changes nothing"
            );
            assert!(!d.has("Stage (1)"));
            pause_clicks(&mut d);
            let alpha = text_rect(&d, "alpha four");
            d.double_click(pos2(alpha.left() + 10.0, alpha.center().y));
            let word = selection(&d).expect("the word");
            assert_eq!((word.start().col, word.end().col), (0, 5));

            // Dragging from "beta 2" to the end of "alpha five" selects the lines between: the
            // header and the right-click menu act on the changed ones.
            pause_clicks(&mut d);
            let beta = text_rect(&d, "beta 2");
            let five = text_rect(&d, "alpha five");
            d.drag(
                pos2(beta.left() + 1.0, beta.center().y),
                pos2(five.right() + 30.0, five.center().y),
            );
            let dragged = selection(&d).expect("the dragged selection");
            assert!(dragged.end().line > dragged.start().line, "{dragged:?}");
            assert_eq!(
                d.app.inspector_state.diff_selection.selected_changes, 2,
                "+beta 2 and +alpha five"
            );
            assert!(d.has("Stage (2)"));

            // Ctrl+F searches the diff from the caret on, as VS Code does: the selection starts
            // at "beta 2", so the first match it goes to is "alpha four", the second of three.
            d.key(Key::F, Modifiers::CTRL);
            assert!(d.app.inspector_state.diff_selection.view.find.open);
            d.type_text("alpha");
            d.settle();
            assert!(d.has("2 of 3"));
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.has("3 of 3"));
            assert_eq!(
                selection(&d).map(|s| (s.start().col, s.end().col)),
                Some((0, 5))
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.has("1 of 3"), "after the last match comes the first");
            // Esc closes the search, then drops the selection; the diff stays open.
            d.key(Key::Escape, Modifiers::NONE);
            assert!(!d.app.inspector_state.diff_selection.view.find.open);
            assert!(selection(&d).is_some());
            d.key(Key::Escape, Modifiers::NONE);
            assert!(selection(&d).is_none());
            assert!(d.app.inspector_state.selected_file.is_some());

            // Ctrl+click toggles non-contiguous lines for staging/discarding.
            pause_clicks(&mut d);
            let beta = text_rect(&d, "beta 2");
            let five = text_rect(&d, "alpha five");
            d.ctrl_click(pos2(beta.left() + 4.0, beta.center().y));
            assert_eq!(d.app.inspector_state.diff_selection.selected_changes, 1);
            d.ctrl_click(pos2(five.left() + 4.0, five.center().y));
            assert_eq!(
                d.app.inspector_state.diff_selection.selected_changes, 2,
                "both non-contiguous lines selected"
            );
            d.ctrl_click(pos2(five.left() + 4.0, five.center().y));
            assert_eq!(
                d.app.inspector_state.diff_selection.selected_changes, 1,
                "Ctrl+click again deselects the line"
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.inspector_state.diff_selection.selected_changes, 0);

            // Shift+Down extends a selection line by line; the right-click menu stages it.
            pause_clicks(&mut d);
            let beta = text_rect(&d, "beta 2");
            d.click(pos2(beta.left() + 1.0, beta.center().y));
            d.key(Key::ArrowDown, Modifiers::SHIFT);
            let extended = selection(&d).expect("extended");
            assert_eq!(extended.caret.line, extended.anchor.line + 1);
            d.click_with(
                pos2(beta.left() + 4.0, beta.center().y),
                PointerButton::Secondary,
            );
            assert!(d.has("Copy"), "{:?}", d.visible_labels());
            d.click_label("Stage Selected Lines (1)");
            d.run_until("the line staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.working.staged.iter().any(|f| f.path == "notes.txt"))
            });
            let staged = git_output(&repo, &["diff", "--cached", "--", "notes.txt"]);
            assert!(
                staged.contains("+beta 2") && !staged.contains("+alpha five"),
                "{staged}"
            );
        },
    );
}

#[test]
fn e2e_whitespace_toggle_hides_changes_at_line_ends() {
    run_isolated("e2e_whitespace_toggle_hides_changes_at_line_ends", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("ws.txt"), "one\n  two\nthree\n").expect("write ws.txt");
        git(&repo, &["add", "ws.txt"]);
        git(&repo, &["commit", "-qm", "ws"]);
        fs::write(repo.join("ws.txt"), "one\n    two  \nthree changed\nfour\n")
            .expect("edit ws.txt");
        let mut d = Driver::open(&repo);
        open_unstaged_diff(&mut d, "ws.txt", "+three changed");
        assert!(
            d.app
                .inspector_state
                .diff_content
                .as_deref()
                .unwrap()
                .contains("-  two")
        );
        assert!(!d.app.config.diff_ignore_trim_whitespace);

        d.click_label("Show Leading/Trailing Whitespace Differences");
        assert!(d.app.config.diff_ignore_trim_whitespace);
        d.run_until("the diff without whitespace changes", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|t| !t.contains("-  two") && t.contains("+three changed"))
        });
        d.settle();

        // Lines can still be staged: the patch is made from the real diff, without the hidden
        // whitespace change.
        let changed = text_rect(&d, "three changed");
        // Past the first of its 13 characters, at any font size.
        d.click(pos2(
            changed.left() + changed.width() * 1.5 / 13.0,
            changed.center().y,
        ));
        d.key(Key::ArrowUp, Modifiers::SHIFT);
        assert_eq!(
            d.app.inspector_state.diff_selection.selected_changes, 2,
            "-three and +three changed"
        );
        assert!(d.has("Stage (2)"), "{:?}", d.visible_labels());
        d.click_label("Stage (2)");
        d.run_until("the lines staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|repo| repo.working.staged.iter().any(|f| f.path == "ws.txt"))
        });
        let staged = git_output(&repo, &["diff", "--cached", "--", "ws.txt"]);
        assert!(
            staged.contains("+three changed")
                && !staged.contains("-  two")
                && !staged.contains("+four"),
            "{staged}"
        );
        d.run_until("the rest of the diff", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|t| !t.contains("+three changed") && t.contains("+four"))
        });
        d.settle();

        d.click_label("Show Leading/Trailing Whitespace Differences");
        assert!(!d.app.config.diff_ignore_trim_whitespace);
        d.run_until("the whitespace changes back", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|t| t.contains("-  two"))
        });
    });
}

#[test]
fn e2e_a_caret_in_a_diff_that_gets_shorter_on_disk_is_dropped() {
    run_isolated(
        "e2e_a_caret_in_a_diff_that_gets_shorter_on_disk_is_dropped",
        |area| {
            let repo = fixture_repo(area);
            let base: String = (1..=30).map(|i| format!("line {i}\n")).collect();
            fs::write(repo.join("notes.txt"), &base).expect("write notes.txt");
            git(&repo, &["add", "notes.txt"]);
            git(&repo, &["commit", "-qm", "notes"]);
            let edited = base
                .replace("line 1\n", "first changed\n")
                .replace("line 30\n", "last line changed here\n");
            fs::write(repo.join("notes.txt"), edited).expect("edit notes.txt");
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "notes.txt", "+last line changed here");
            let last = text_rect(&d, "last line changed here");
            d.click(pos2(last.right() - 2.0, last.center().y));
            let caret = d.app.inspector_state.diff_selection.view.selection;
            assert!(caret.is_some_and(|c| c.caret.line > 8), "{caret:?}");

            // An editor saves the file with one change left: the diff the refresh reads is
            // shorter than the line the caret was on.
            fs::write(
                repo.join("notes.txt"),
                base.replace("line 1\n", "first changed\n"),
            )
            .expect("edit notes.txt again");
            d.app.refresh_state();
            d.run_until("the shorter diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| !t.contains("last line changed here"))
            });
            d.settle();
            assert!(
                d.app
                    .inspector_state
                    .diff_selection
                    .view
                    .selection
                    .is_none()
            );
            // The keys find no caret to move, and the diff stays open.
            d.key(Key::ArrowUp, Modifiers::NONE);
            d.settle();
            assert!(d.app.inspector_state.selected_file.is_some());
        },
    );
}

#[test]
fn e2e_a_caret_on_a_line_that_changed_on_disk_is_dropped() {
    run_isolated(
        "e2e_a_caret_on_a_line_that_changed_on_disk_is_dropped",
        |area| {
            let repo = fixture_repo(area);
            let base: String = (1..=10).map(|i| format!("line {i}\n")).collect();
            fs::write(repo.join("notes.txt"), &base).expect("write notes.txt");
            git(&repo, &["add", "notes.txt"]);
            git(&repo, &["commit", "-qm", "notes"]);
            fs::write(
                repo.join("notes.txt"),
                base.replace("line 5\n", "abcdefghijklmnop\n"),
            )
            .expect("edit notes.txt");
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "notes.txt", "+abcdefghijklmnop");
            let changed = text_rect(&d, "abcdefghijklmnop");
            d.click(pos2(
                changed.left() + changed.width() * 7.0 / 16.0,
                changed.center().y,
            ));
            assert!(
                d.app
                    .inspector_state
                    .diff_selection
                    .view
                    .selection
                    .is_some()
            );

            // The same line, as many letters, now two bytes each: the caret's byte would be
            // inside one.
            fs::write(
                repo.join("notes.txt"),
                base.replace("line 5\n", "èèèèèèèèèèèèèèèè\n"),
            )
            .expect("edit notes.txt again");
            d.app.refresh_state();
            d.run_until("the new diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("èèèè"))
            });
            d.settle();
            assert!(
                d.app
                    .inspector_state
                    .diff_selection
                    .view
                    .selection
                    .is_none()
            );
            d.key(Key::ArrowLeft, Modifiers::NONE);
            d.settle();
            assert!(d.app.inspector_state.selected_file.is_some());
        },
    );
}

#[test]
fn e2e_a_diff_too_large_is_read_only_when_asked() {
    run_isolated("e2e_a_diff_too_large_is_read_only_when_asked", |area| {
        let repo = fixture_repo(area);
        // Text at its start, sparse after: over the limit without writing 50 MB.
        let huge = fs::File::create(repo.join("huge.log")).expect("create huge.log");
        std::io::Write::write_all(&mut &huge, &b"a line of a log\n".repeat(600))
            .expect("write huge.log");
        huge.set_len(ctrlgit_core::ops::DIFF_SIZE_LIMIT + 1)
            .expect("grow huge.log");
        drop(huge);
        let mut d = Driver::open(&repo);
        let file = FileChange {
            status: "?".into(),
            path: "huge.log".into(),
            old_path: None,
        };
        d.app.inspector_state.selected_file = Some(file.clone());
        d.app.inspector_state.is_working_tree = true;
        d.app.inspector_state.is_staged = false;
        d.app.request_file_diff(DiffSource::Unstaged, &file, true);
        d.run_until("the size said", |app| app.diff_too_large.is_some());
        d.settle();
        assert!(
            d.has("This diff is too large to show (50.00 MB)."),
            "{:?}",
            d.visible_labels()
        );
        assert!(d.app.diff_error.is_none(), "not a failure of git");
        assert!(
            d.app
                .status_message
                .as_ref()
                .is_none_or(|(message, _)| !message.contains("Could not load")),
            "{:?}",
            d.app.status_message
        );

        let asked = d.app.diff_request_id;
        d.click_label("Show Anyway");
        assert!(d.app.diff_too_large.is_none());
        assert!(d.app.diff_request_id > asked, "read again");
        assert!(
            d.app
                .large_diffs_shown
                .contains(&(d.app.repo_root.clone(), "huge.log".to_string()))
        );
    });
}

#[test]
fn e2e_a_diff_of_only_hidden_whitespace_changes_says_so() {
    run_isolated(
        "e2e_a_diff_of_only_hidden_whitespace_changes_says_so",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("ind.txt"), "a\n  b\nc\n").expect("write ind.txt");
            git(&repo, &["add", "ind.txt"]);
            git(&repo, &["commit", "-qm", "ind"]);
            fs::write(repo.join("ind.txt"), "a\n    b\nc\n").expect("indent ind.txt");
            git(&repo, &["commit", "-qam", "indent"]);
            fs::write(repo.join("ind.txt"), "a\n\tb\nc\n").expect("indent ind.txt again");
            let hidden = "Only whitespace changes at the start or end of lines (hidden).";
            let mut d = Driver::open(&repo);
            d.app.config.diff_ignore_trim_whitespace = true;

            // The diff view: not "no differences", and a button to show them.
            let file = FileChange {
                status: "M".into(),
                path: "ind.txt".into(),
                old_path: None,
            };
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.inspector_state.is_working_tree = true;
            d.app.inspector_state.is_staged = false;
            d.app.request_file_diff(DiffSource::Unstaged, &file, true);
            d.run_until("the diff", |app| {
                !app.diff_loading && app.diff_whitespace_hidden.is_some()
            });
            d.settle();
            assert_eq!(d.app.inspector_state.diff_content.as_deref(), Some(""));
            assert!(d.has(hidden), "{:?}", d.visible_labels());
            assert!(!d.has("Binary file or no differences."));
            d.click_label("Show Whitespace Changes");
            assert!(!d.app.config.diff_ignore_trim_whitespace);
            d.run_until("the whitespace change", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("+\tb"))
            });
            d.settle();
            assert!(!d.has(hidden));

            // The Compare stream, for the commit that only indented the file.
            d.app.config.diff_ignore_trim_whitespace = true;
            d.app.inspector_state.selected_file = None;
            d.settle();
            open_compare(&mut d);
            assert_eq!(
                d.app
                    .compare_diff_cache
                    .get("ind.txt")
                    .map(|diff| diff.len()),
                Some(0)
            );
            assert!(d.has(hidden), "{:?}", d.visible_labels());
            d.click_label("Show Leading/Trailing Whitespace Differences");
            wait_for_compare(&mut d);
            assert!(!d.has(hidden), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn e2e_diff_banner_stage_and_unstage_hunk_buttons() {
    run_isolated("e2e_diff_banner_stage_and_unstage_hunk_buttons", |area| {
        let repo = fixture_repo(area);
        let mut initial = String::from("header\nblock1_a\nblock1_b\n");
        for i in 0..15 {
            initial.push_str(&format!("context_line_{i}\n"));
        }
        initial.push_str("block2_a\nblock2_b\nfooter\n");
        fs::write(repo.join("hunk.txt"), &initial).expect("write initial");
        git(&repo, &["add", "hunk.txt"]);
        git(&repo, &["commit", "-qm", "initial"]);

        let mut modified = String::from("header\nBLOCK1_A\nBLOCK1_B\n");
        for i in 0..15 {
            modified.push_str(&format!("context_line_{i}\n"));
        }
        modified.push_str("BLOCK2_A\nBLOCK2_B\nfooter\n");
        fs::write(repo.join("hunk.txt"), modified).expect("write modified");

        let mut d = Driver::open(&repo);
        open_unstaged_diff(&mut d, "hunk.txt", "+BLOCK1_A");

        // Check buttons exist on the hunk banners (both hunks have stage & discard buttons)
        let mut stage_buttons = d.widget_matches("+ Stage Hunk");
        assert_eq!(stage_buttons.len(), 2, "each hunk has a stage button");
        stage_buttons.sort_by(|a, b| a.center.y.partial_cmp(&b.center.y).unwrap());

        // Click + Stage Hunk on the first hunk (topmost on screen)
        d.click(stage_buttons[0].center);
        d.run_until("the hunk is staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|repo| repo.working.staged.iter().any(|f| f.path == "hunk.txt"))
        });

        let staged = git_output(&repo, &["diff", "--cached", "--", "hunk.txt"]);
        assert!(
            staged.contains("+BLOCK1_A") && !staged.contains("+BLOCK2_A"),
            "{staged}"
        );

        // Now select the staged version of the file
        let file = FileChange {
            status: "M".into(),
            path: "hunk.txt".into(),
            old_path: None,
        };
        d.app.inspector_state.selected_file = Some(file.clone());
        d.app.inspector_state.is_working_tree = true;
        d.app.inspector_state.is_staged = true;
        d.app.request_file_diff(DiffSource::Staged, &file, true);
        d.run_until("the staged diff loaded", |app| {
            !app.diff_loading && app.inspector_state.diff_content.is_some()
        });
        d.settle();

        let unstage_buttons = d.widget_matches("- Unstage Hunk");
        assert_eq!(unstage_buttons.len(), 1, "staged diff has 1 hunk");
        d.click(unstage_buttons[0].center);
        d.run_until("the hunk is unstaged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|repo| !repo.working.staged.iter().any(|f| f.path == "hunk.txt"))
        });

        let staged_after = git_output(&repo, &["diff", "--cached", "--", "hunk.txt"]);
        assert!(!staged_after.contains("+BLOCK1_A"), "{staged_after}");

        // Now reopen the unstaged diff to test Discard Hunk
        open_unstaged_diff(&mut d, "hunk.txt", "+BLOCK1_A");

        let mut discard_buttons = d.widget_matches("Discard Hunk");
        assert_eq!(discard_buttons.len(), 2);
        discard_buttons.sort_by(|a, b| a.center.y.partial_cmp(&b.center.y).unwrap());

        // Click Discard Hunk on the first hunk (topmost)
        d.click(discard_buttons[0].center);
        d.settle();

        // Confirmation modal appears: click "Discard hunk"
        assert!(d.has("Discard hunk"), "{:?}", d.visible_labels());
        d.click_label("Discard hunk");
        d.run_until("hunk 0 is discarded", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| !diff.contains("+BLOCK1_A") && diff.contains("+BLOCK2_A"))
        });

        let content_after = fs::read_to_string(repo.join("hunk.txt")).expect("read hunk.txt");
        assert!(
            content_after.contains("block1_a"),
            "hunk 0 was discarded back to original"
        );
        assert!(
            content_after.contains("BLOCK2_A"),
            "hunk 1 is still modified"
        );
    });
}

#[test]
fn e2e_previous_comes_before_next_in_the_diff_and_compare_headers() {
    run_isolated(
        "e2e_previous_comes_before_next_in_the_diff_and_compare_headers",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let x_of = |d: &Driver, label: &str| {
                let found = d.widget_matches(label);
                assert_eq!(found.len(), 1, "{label}: {:?}", d.visible_labels());
                found[0].center.x
            };
            open_unstaged_diff(&mut d, "dir/b.txt", "+");
            assert!(
                x_of(&d, "Previous Change (Shift+F7)") < x_of(&d, "Next Change (F7)"),
                "the diff header, as VS Code"
            );
            d.app.inspector_state.selected_file = None;
            d.settle();
            open_compare(&mut d);
            assert!(
                x_of(&d, "Previous File (Alt+Up)") < x_of(&d, "Next File (Alt+Down)"),
                "the Compare bar"
            );
        },
    );
}

#[test]
fn e2e_file_view_selects_and_searches_text() {
    run_isolated("e2e_file_view_selects_and_searches_text", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("list.txt"), "apple\nbanana apple\ncherry\n").expect("write list.txt");
        let mut d = Driver::open(&repo);
        d.app.open_editor_file("list.txt".into());
        d.settle();
        let cherry = text_rect(&d, "cherry");
        d.double_click(pos2(cherry.left() + 5.0, cherry.center().y));
        assert_eq!(
            d.app
                .editor_view
                .selection
                .map(|s| (s.start().col, s.end().col)),
            Some((0, 6))
        );

        d.key(Key::F, Modifiers::CTRL);
        assert!(d.app.editor_view.find.open);
        assert_eq!(
            d.app.editor_view.find.query, "cherry",
            "the search starts from the selection"
        );
        d.app.editor_view.find.query = "apple".into();
        d.settle();
        assert!(d.has("1 of 2"), "{:?}", d.visible_labels());
        // Esc closes the search, then drops the selection, then closes the file.
        d.key(Key::Escape, Modifiers::NONE);
        assert!(!d.app.editor_view.find.open);
        d.key(Key::Escape, Modifiers::NONE);
        assert!(d.app.editor_view.selection.is_none());
        assert!(d.app.editor_file_path.is_some());
        d.key(Key::Escape, Modifiers::NONE);
        assert!(d.app.editor_file_path.is_none());
    });
}

#[test]
fn e2e_graph_search_follows_a_rewritten_history() {
    run_isolated("e2e_graph_search_follows_a_rewritten_history", |area| {
        let repo = fixture_repo(area);
        // A side branch with an old commit, so the newest commit (the first row) stays "second".
        let old_commit = |message: &str| {
            let out = Command::new("git")
                .args([
                    "commit-tree",
                    "HEAD~1^{tree}",
                    "-p",
                    "HEAD~1",
                    "-m",
                    message,
                ])
                .current_dir(&repo)
                .env("GIT_AUTHOR_DATE", "2001-01-01T00:00:00Z")
                .env("GIT_COMMITTER_DATE", "2001-01-01T00:00:00Z")
                .output()
                .expect("run git commit-tree");
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let side = old_commit("side work");
        git(&repo, &["branch", "side", &side]);
        let mut d = Driver::open(&repo);
        d.key(Key::F, Modifiers::CTRL);
        d.type_text("side");
        d.settle();
        assert_eq!(d.app.graph_search_hits, std::slice::from_ref(&side));
        let first_row = |app: &CtrlGitApp| {
            app.repo_state
                .as_ref()
                .and_then(|r| r.rows.first())
                .map(|row| row.hash.clone())
        };
        let first = first_row(&d.app);

        // The side branch rewritten (say a force-push fetched): as many commits, the same
        // first row, but another commit where "side work" was.
        let reworded = old_commit("side work, reworded");
        git(&repo, &["branch", "-f", "side", &reworded]);
        d.app.refresh_state();
        d.run_until("the reworded commit", |app| {
            !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.iter().any(|row| row.hash == reworded))
        });
        d.settle();
        assert_eq!(first_row(&d.app), first);
        assert_eq!(
            d.app.graph_search_hits,
            [reworded],
            "the search runs again over the new commits"
        );
    });
}

#[test]
fn e2e_graph_search_highlights_matching_commits_and_steps_through_them() {
    run_isolated(
        "e2e_graph_search_highlights_matching_commits_and_steps_through_them",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.key(Key::F, Modifiers::CTRL);
            assert!(d.app.graph_search_open);
            d.type_text("s");
            d.settle();
            // "second" and "base" both have an s: the newest is selected first.
            assert_eq!(d.app.graph_search_hits.len(), 2);
            assert!(d.has("1 of 2"), "{:?}", d.visible_labels());
            let first = d
                .app
                .selected_hashes
                .iter()
                .next()
                .cloned()
                .expect("a selected commit");
            assert_eq!(first, d.app.graph_search_hits[0]);
            d.click_label("Next Result (Enter, Down)");
            assert!(d.has("2 of 2"), "current={:?}", d.app.graph_search_current);
            assert!(d.app.selected_hashes.contains(&d.app.graph_search_hits[1]));
            assert_eq!(
                d.app.graph_state.search_matches.as_ref().map(|m| m.len()),
                Some(2)
            );

            d.click_label("Message, author or SHA");
            d.type_text("ec");
            d.settle();
            assert_eq!(
                d.app.graph_search_hits.len(),
                1,
                "only \"second\" has \"sec\""
            );

            // The filter button shows only the matching commits, read by git.
            d.click_label("Show only matching commits (searches the whole history)");
            assert!(d.app.graph_search_filter);
            assert!(d.app.graph_state.search_matches.is_none());
            d.run_until("the filtered graph", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.rows.iter().all(|r| r.subject != "base"))
            });
            d.key(Key::Escape, Modifiers::NONE);
            assert!(!d.app.graph_search_open);
            d.run_until("every commit again", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.rows.iter().any(|r| r.subject == "base"))
            });
        },
    );
}

#[test]
fn e2e_reverting_a_merge_asks_which_parent_to_keep() {
    // docs/GIT_SEMANTICS_AUDIT.md, 15: git refuses to revert a merge without `-m`.
    run_isolated("e2e_reverting_a_merge_asks_which_parent_to_keep", |area| {
        // The uncommitted change to dir/b.txt comes along: no commit here touches it.
        let repo = fixture_repo(area);
        git(&repo, &["checkout", "-qb", "topic", "HEAD~1"]);
        fs::write(repo.join("topic.txt"), "topic\n").unwrap();
        git(&repo, &["add", "topic.txt"]);
        git(&repo, &["commit", "-qm", "topic work"]);
        git(&repo, &["checkout", "-q", "main"]);
        git(
            &repo,
            &["merge", "-q", "--no-ff", "-m", "Merge topic", "topic"],
        );
        let mut d = Driver::open(&repo);

        d.context_click_label("Merge topic");
        d.click_label("Revert 1 commit(s)...");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::ReplayMerge {
                revert: true,
                mainline: 1,
                ..
            })
        ));
        d.settle();
        assert!(
            d.visible_labels()
                .iter()
                .any(|label| label.starts_with("Parent 1:")
                    && label.contains("second")
                    && label.ends_with("the branch it was merged into")),
            "{:?}",
            d.visible_labels()
        );
        assert!(
            d.visible_labels()
                .iter()
                .any(|label| label.starts_with("Parent 2:") && label.contains("topic"))
        );
        d.click_label("Revert (parent 1)");
        // A local job: it is queued, not a git action.
        d.run_until("the revert", |app| {
            app.prompt_modal.is_none() && app.local_jobs_pending == 0 && !app.git_action_running()
        });

        assert!(
            !repo.join("topic.txt").exists(),
            "what the merge brought is gone"
        );
        assert_eq!(
            git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
            "Revert \"Merge topic\""
        );
    });
}

#[test]
fn e2e_files_with_leftover_markers_are_marked_resolved_only_when_confirmed() {
    // docs/GIT_SEMANTICS_AUDIT.md, 17.
    run_isolated(
        "e2e_files_with_leftover_markers_are_marked_resolved_only_when_confirmed",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            d.click_label("Mark all resolved");
            d.run_until("the question", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::MarkResolvedWithMarkers { .. })
                )
            });
            d.settle();
            assert!(
                git_stdout(&repo, &["ls-files", "-u"]).contains("conflict.txt"),
                "nothing staged yet"
            );
            d.click_label("Mark resolved anyway");
            d.run_until("the file to be staged", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.is_empty())
            });
            assert!(
                git_stdout(&repo, &["show", ":conflict.txt"]).contains("<<<<<<<"),
                "staged as it is, like git add"
            );
        },
    );
}

#[test]
fn e2e_a_diff_git_cannot_give_is_shown_as_an_error() {
    // docs/GIT_SEMANTICS_AUDIT.md, 20: it used to read "Binary file or no differences.".
    run_isolated("e2e_a_diff_git_cannot_give_is_shown_as_an_error", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.settle();
        let file = FileChange {
            status: "M".to_string(),
            path: "a.txt".to_string(),
            old_path: None,
        };
        d.app.inspector_state.selected_file = Some(file.clone());
        let source = DiffSource::Compare {
            from: "no-such-revision".to_string(),
            to: "HEAD".to_string(),
        };
        d.app.request_file_diff(source, &file, true);
        d.run_until("the diff to fail", |app| app.diff_error.is_some());
        d.settle();
        assert!(
            d.has("Git could not show the changes of this file."),
            "{:?}",
            d.visible_labels()
        );
        assert!(!d.has("Binary file or no differences."));
    });
}

#[test]
fn e2e_the_sidebar_steps_aside_while_a_diff_is_open() {
    run_isolated("e2e_the_sidebar_steps_aside_while_a_diff_is_open", |area| {
        // GitKraken hides the left panel while a file fills the centre and brings it back with
        // the graph (docs/UX_AUDIT.md, 1).
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        assert!(d.app.is_sidebar_visible() && d.has("LOCAL"));
        d.click_label("b.txt");
        d.run_until("the diff of b.txt", |app| {
            app.inspector_state.diff_content.is_some()
        });
        d.settle();
        assert!(!d.app.is_sidebar_visible());
        assert!(!d.has("LOCAL"), "the sidebar is not drawn");

        // Shown by hand, it stays for this diff only.
        d.key(Key::B, Modifiers::COMMAND | Modifiers::SHIFT);
        d.settle();
        assert!(d.app.is_sidebar_visible() && d.has("LOCAL"));
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(d.app.inspector_state.selected_file.is_none());
        assert!(d.app.is_sidebar_visible());
        d.click_label("b.txt");
        d.run_until("the diff again", |app| {
            app.inspector_state.diff_content.is_some()
        });
        assert!(
            !d.app.is_sidebar_visible(),
            "hidden again for the next diff"
        );
        assert!(
            d.app.config.show_sidebar,
            "the sidebar setting itself is untouched"
        );

        // Off in Settings: the sidebar stays.
        d.key(Key::Escape, Modifiers::NONE);
        d.app.config.diff_hide_sidebar = false;
        d.click_label("b.txt");
        d.run_until("the diff with the setting off", |app| {
            app.inspector_state.diff_content.is_some()
        });
        assert!(d.app.is_sidebar_visible());
    });
}

#[test]
fn e2e_the_sidebar_steps_aside_while_two_commits_are_compared() {
    run_isolated(
        "e2e_the_sidebar_steps_aside_while_two_commits_are_compared",
        |area| {
            // The comparison is a diff too: it gets the width the file diffs get.
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert!(d.app.is_sidebar_visible() && d.has("LOCAL"));
            open_compare(&mut d);
            assert!(!d.app.is_sidebar_visible());
            assert!(!d.has("LOCAL"), "the sidebar is not drawn");

            // Shown by hand, it stays until the comparison is left.
            d.key(Key::B, Modifiers::COMMAND | Modifiers::SHIFT);
            d.settle();
            assert!(d.app.is_sidebar_visible() && d.has("LOCAL"));
            d.click_label("Graph");
            d.settle();
            assert!(
                d.app.is_sidebar_visible() && d.has("LOCAL"),
                "back with the graph"
            );
            open_compare(&mut d);
            assert!(
                !d.app.is_sidebar_visible(),
                "hidden again for the next comparison"
            );
            assert!(
                d.app.config.show_sidebar,
                "the sidebar setting itself is untouched"
            );

            // Off in Settings: the sidebar stays.
            d.click_label("Graph");
            d.app.config.diff_hide_sidebar = false;
            open_compare(&mut d);
            assert!(d.app.is_sidebar_visible());
        },
    );
}

#[test]
fn e2e_the_diff_keeps_its_line_through_resizes_wrap_and_the_whole_file() {
    run_isolated(
        "e2e_the_diff_keeps_its_line_through_resizes_wrap_and_the_whole_file",
        |area| {
            // GitKraken keeps the line you are reading; CtrlGit kept the offset in points, so a new
            // width with word wrap, wrap itself or the whole file showed another part of the file
            // (docs/UX_AUDIT.md, 3).
            let repo = fixture_repo(area);
            let long = "lorem ipsum dolor sit amet ".repeat(8);
            let original: String = (1..=300).map(|i| format!("line {i} {long}\n")).collect();
            fs::write(repo.join("long.txt"), &original).expect("write");
            git(&repo, &["add", "long.txt"]);
            git(&repo, &["commit", "-qm", "long file"]);
            let changed: String = original
                .lines()
                .enumerate()
                .map(|(i, line)| {
                    if i % 40 == 5 {
                        format!("{line} changed\n")
                    } else {
                        format!("{line}\n")
                    }
                })
                .collect();
            fs::write(repo.join("long.txt"), changed).expect("write");
            let mut d = Driver::open(&repo);
            d.click_label("long.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("changed"))
            });
            d.settle();
            d.step(vec![Event::PointerMoved(pos2(500.0, 500.0))]);
            for _ in 0..8 {
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -120.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
            }
            // The wheel scrolls smoothly over the next frames: wait until it stops.
            for _ in 0..120 {
                d.step(Vec::new());
            }
            let top = d
                .app
                .inspector_state
                .diff_selection
                .top_line()
                .expect("a line at the top");
            assert!(top > 20, "scrolled into the file: {top}");

            let check = |d: &mut Driver, what: &str| {
                d.settle();
                assert_eq!(
                    d.app.inspector_state.diff_selection.top_line(),
                    Some(top),
                    "after {what}"
                );
            };
            d.key(Key::Z, Modifiers::ALT);
            check(&mut d, "turning word wrap on");
            d.viewport = vec2(1100.0, 900.0);
            check(&mut d, "a narrower window with word wrap");
            d.click_label("Show Full File");
            d.run_until("the whole file", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains(" line 1 "))
            });
            check(&mut d, "showing the whole file");
            d.key(Key::Z, Modifiers::ALT);
            check(&mut d, "turning word wrap off");
            d.viewport = VIEWPORT;
        },
    );
}

#[test]
fn e2e_the_file_of_a_diff_is_edited_completed_and_saved() {
    run_isolated(
        "e2e_the_file_of_a_diff_is_edited_completed_and_saved",
        |area| {
            // GitKraken shows a diff's file whole and lets you edit it; CtrlGit had only the diff
            // (docs/UX_AUDIT.md, 5).
            let repo = fixture_repo(area);
            fs::write(repo.join("dir/b.txt"), "bee changed\nbumblebee\n").expect("write");
            let mut d = Driver::open(&repo);
            d.click_label("b.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("bumblebee"))
            });
            d.click_label("Edit File (Ctrl+S saves)");
            d.settle();
            assert!(d.app.diff_file_mode);
            // The editor draws the file as one text.
            // Inside the second line: the middle of the text is the border between the two lines,
            // on one side or the other depending on the window's scale.
            let text = d
                .texts
                .iter()
                .find(|hit| hit.text.contains("bumblebee"))
                .map(|hit| pos2(hit.rect.center().x, hit.rect.bottom() - 4.0))
                .expect("the file's text is shown");
            d.click(text);
            d.key(Key::End, Modifiers::COMMAND);
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.type_text("bum");
            // The words of the file are offered: Enter takes the first.
            assert!(
                d.has("bumblebee") && d.has("↑↓ choose · Enter/Tab insert · Esc close"),
                "{:?}",
                d.app.editors.get("dir/b.txt").map(|e| e.text.clone())
            );
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(
                d.app.editors["dir/b.txt"].text,
                "bee changed\nbumblebee\nbumblebee"
            );
            // Enter keeps the indentation; Tab indents.
            d.key(Key::Enter, Modifiers::NONE);
            d.key(Key::Tab, Modifiers::NONE);
            d.type_text("x");
            assert_eq!(
                d.app.editors["dir/b.txt"].text,
                "bee changed\nbumblebee\nbumblebee\n    x"
            );
            // Ctrl+Z is the text's undo (egui groups the typing of a moment), never the app's Undo.
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            d.key(Key::Z, Modifiers::COMMAND);
            let undone = d.app.editors["dir/b.txt"].text.clone();
            assert!(
                !undone.ends_with("    x") && undone.starts_with("bee changed\nbumblebee"),
                "{undone:?}"
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);
            d.app.editors.get_mut("dir/b.txt").unwrap().text =
                "bee changed\nbumblebee\nbumblebee".into();
            assert!(
                d.app
                    .unsaved_work(false)
                    .iter()
                    .any(|r| r.contains("dir/b.txt")),
                "leaving would lose it"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\nbumblebee\n",
                "not saved yet"
            );

            d.key(Key::S, Modifiers::COMMAND);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\nbumblebee\nbumblebee"
            );
            assert!(d.app.unsaved_work(false).is_empty());
            d.run_until("the diff to follow the saved file", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| {
                        t.matches("+bumblebee").count() == 2 && t.contains("No newline")
                    })
            });
            // Esc leaves the text first, then closes the diff.
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.inspector_state.selected_file.is_none());
        },
    );
}

#[test]
fn e2e_the_file_of_a_commit_is_shown_as_committed() {
    run_isolated("e2e_the_file_of_a_commit_is_shown_as_committed", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("second");
        d.run_until("the commit's files", |app| app.commit_detail.is_some());
        d.settle();
        d.click_label("a.txt");
        d.run_until("the diff", |app| app.inspector_state.diff_content.is_some());
        d.click_label("Show the File as Committed");
        d.settle();
        assert!(d.has("two"), "{:?}", d.visible_labels());
        assert!(d.app.editors.is_empty(), "a committed file is not edited");
    });
}

#[test]
fn e2e_the_history_of_a_file_lists_its_commits_and_their_diffs() {
    run_isolated(
        "e2e_the_history_of_a_file_lists_its_commits_and_their_diffs",
        |area| {
            // Next to Blame, GitKraken has the file's History (docs/UX_AUDIT.md, 6).
            let repo = fixture_repo(area);
            git(&repo, &["mv", "a.txt", "renamed.txt"]);
            git(&repo, &["commit", "-qm", "rename a"]);
            fs::write(repo.join("renamed.txt"), "one\ntwo\nthree\n").expect("write");
            git(&repo, &["commit", "-qam", "add three"]);
            fs::write(repo.join("renamed.txt"), "one\ntwo\nthree\nfour\n").expect("write");
            let mut d = Driver::open(&repo);
            d.click_label("renamed.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("+four"))
            });
            d.click_label("File History");
            d.run_until("the history and the first commit's diff", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    matches!(&h.entries, Some(Ok(e)) if e.len() == 4)
                        && h.diff
                            .as_ref()
                            .is_some_and(|(_, d)| d.as_deref().is_ok_and(|d| d.contains("+three")))
                })
            });
            d.settle();
            assert!(
                d.has("add three") && d.has("rename a") && d.has("second") && d.has("base"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.app.is_sidebar_visible());

            // ↓ goes to the next commit; the older ones know the file by its old name.
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.run_until("the diff of 'second'", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.diff
                        .as_ref()
                        .is_some_and(|(_, d)| d.as_deref().is_ok_and(|d| d.contains("+two")))
                })
            });
            assert_eq!(
                d.app
                    .file_history
                    .as_ref()
                    .unwrap()
                    .selected_entry()
                    .unwrap()
                    .path,
                "a.txt"
            );

            // A double click shows the commit in the graph.
            let base = git_stdout(&repo, &["rev-parse", "HEAD~3"])
                .trim()
                .to_string();
            let row = d.target("base").expect("the oldest commit");
            d.step(vec![Event::PointerMoved(row)]);
            for _ in 0..2 {
                for pressed in [true, false] {
                    d.step(vec![Event::PointerButton {
                        pos: row,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }]);
                }
            }
            d.settle();
            assert!(d.app.inspector_state.selected_file.is_none() && !d.app.diff_history_active);
            assert_eq!(
                d.app.selected_hashes.iter().collect::<Vec<_>>(),
                [&base],
                "the double-clicked commit is selected"
            );
        },
    );
}

/// A repository on `main`, with `feature` not checked out: three commits bring `new.txt`, and
/// the last one `other.txt`. Returns the hash of the three, oldest first.
fn repo_with_a_file_on_another_branch(area: &Path) -> (PathBuf, Vec<String>) {
    let repo = fixture_repo(area);
    git(&repo, &["stash", "-q"]);
    git(&repo, &["checkout", "-qb", "feature"]);
    let mut commits = Vec::new();
    for (number, text) in ["alpha\n", "alpha\nbeta\n", "alpha\nbeta\ngamma\n"]
        .into_iter()
        .enumerate()
    {
        fs::write(repo.join("new.txt"), text).expect("write");
        if number == 2 {
            fs::write(repo.join("other.txt"), "other\n").expect("write");
        }
        git(&repo, &["add", "-A"]);
        git(
            &repo,
            &["commit", "-qm", &format!("feature {}", number + 1)],
        );
        commits.push(git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string());
    }
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["stash", "pop", "-q"]);
    (repo, commits)
}

/// Selects `commit` in the graph and opens the diff of `path` in it.
fn open_diff_in_commit(d: &mut Driver, commit: &str, path: &str) {
    d.app.select_commit_in_graph(commit.to_string());
    d.run_until("the commit's files", |app| {
        app.commit_detail
            .as_ref()
            .is_some_and(|c| c.hash == commit && !c.files.is_empty())
    });
    d.settle();
    d.click_label(path);
    d.run_until("the diff", |app| {
        app.inspector_state.selected_file.as_ref().is_some_and(|f| f.path == path)
            && matches!(&app.active_diff_source, Some(ctrlgit_core::DiffSource::Commit { hash, .. }) if hash == commit)
    });
}

fn history_subjects(app: &CtrlGitApp) -> Vec<String> {
    match app.file_history.as_ref().and_then(|h| h.entries.as_ref()) {
        Some(Ok(entries)) => entries.iter().map(|e| e.subject.clone()).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn e2e_the_history_opened_from_a_commit_on_another_branch_is_not_empty() {
    run_isolated(
        "e2e_the_history_opened_from_a_commit_on_another_branch_is_not_empty",
        |area| {
            // The file doesn't exist from `HEAD`: the history must be the one of the branch on screen.
            let (repo, commits) = repo_with_a_file_on_another_branch(area);
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &commits[1], "new.txt");
            d.click_label("File History");
            d.run_until("the file's three commits", |app| {
                history_subjects(app).len() == 3
            });

            // The commit the diff came from is selected, with that diff beside it.
            d.run_until("the selected commit's diff", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.diff.as_ref().is_some_and(|(hash, diff)| {
                        *hash == commits[1] && diff.as_deref().is_ok_and(|d| d.contains("+beta"))
                    })
                })
            });
            d.settle();
            assert_eq!(d.app.file_history.as_ref().unwrap().selected, 1);
            assert!(
                d.has("feature 1") && d.has("feature 2") && d.has("feature 3"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("No commit has this file yet."));
            assert!(
                d.has_text_starting_with("on feature"),
                "where it is read from: {:?}",
                d.visible_labels()
            );

            d.key(Key::ArrowUp, Modifiers::NONE);
            d.run_until("the diff of the newest", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.diff
                        .as_ref()
                        .is_some_and(|(_, d)| d.as_deref().is_ok_and(|d| d.contains("+gamma")))
                })
            });
        },
    );
}

#[test]
fn e2e_the_history_on_screen_follows_the_diff_that_is_open() {
    run_isolated(
        "e2e_the_history_on_screen_follows_the_diff_that_is_open",
        |area| {
            let (repo, commits) = repo_with_a_file_on_another_branch(area);
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &commits[2], "new.txt");
            d.click_label("File History");
            d.run_until("the history of new.txt", |app| {
                history_subjects(app).len() == 3
            });

            // Another file of the commit: its history, not the one of the file before.
            d.app.step_inspector_file(true);
            d.run_until("the history of other.txt", |app| {
                app.file_history
                    .as_ref()
                    .is_some_and(|h| h.path == "other.txt")
                    && history_subjects(app) == ["feature 3"]
            });
            assert!(d.app.diff_history_active);

            // The same file in another commit: that commit is the one selected.
            d.app.step_inspector_file(false);
            d.run_until("the history of new.txt again", |app| {
                history_subjects(app).len() == 3
            });
            d.app.select_commit_in_graph(commits[0].clone());
            d.run_until("the older commit's files", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|c| c.hash == commits[0])
            });
            d.settle();
            let file = d.app.commit_detail.as_ref().unwrap().files[0].clone();
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.request_file_diff(
                d.app.commit_detail.as_ref().unwrap().diff_source_for(&file),
                &file,
                true,
            );
            d.run_until("the older commit selected in its history", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.at.as_deref() == Some(commits[0].as_str()) && h.selected == 2
                })
            });
        },
    );
}

#[test]
fn e2e_the_history_opened_again_has_the_commits_made_since() {
    run_isolated(
        "e2e_the_history_opened_again_has_the_commits_made_since",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.open_editor_file("a.txt".into());
            d.settle();
            d.click_label("File History");
            d.run_until("the history", |app| history_subjects(app).len() == 2);
            d.click_label("File History");
            d.settle();

            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("write");
            git(&repo, &["commit", "-qam", "third"]);
            d.click_label("File History");
            d.run_until("the new commit", |app| history_subjects(app).len() == 3);
            assert_eq!(history_subjects(&d.app)[0], "third");
        },
    );
}

#[test]
fn e2e_a_commit_deep_in_the_history_is_brought_into_view() {
    run_isolated(
        "e2e_a_commit_deep_in_the_history_is_brought_into_view",
        |area| {
            // The list draws only the rows in view: the row selected can't scroll itself there.
            let repo = fixture_repo(area);
            let mut text = String::new();
            let mut oldest = String::new();
            for number in 0..60 {
                text.push_str("line\n");
                fs::write(repo.join("long.txt"), &text).expect("write");
                git(&repo, &["add", "long.txt"]);
                git(&repo, &["commit", "-qm", &format!("step {number}")]);
                if number == 0 {
                    oldest = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
                }
            }
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &oldest, "long.txt");
            d.click_label("File History");
            d.run_until("the history", |app| history_subjects(app).len() == 60);
            d.settle();
            assert_eq!(d.app.file_history.as_ref().unwrap().selected, 59);
            assert!(
                d.has("step 0") && !d.has("step 59"),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

#[test]
fn e2e_the_history_can_be_read_from_another_branch_that_holds_the_commit() {
    run_isolated(
        "e2e_the_history_can_be_read_from_another_branch_that_holds_the_commit",
        |area| {
            let (repo, commits) = repo_with_a_file_on_another_branch(area);
            git(&repo, &["branch", "-q", "short", &commits[1]]);
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &commits[0], "new.txt");
            d.click_label("File History");
            d.run_until("the history of the newest branch", |app| {
                !app.file_history.as_ref().is_some_and(|h| h.loading) && app.file_history.is_some()
            });
            d.settle();

            let start = d
                .app
                .file_history
                .as_ref()
                .unwrap()
                .start
                .clone()
                .expect("where it was read from");
            assert_eq!(start.branches.len(), 2, "{:?}", start.branches);
            let shown = start.rev.trim_start_matches("refs/heads/").to_string();
            let other = if shown == "short" { "feature" } else { "short" };
            d.click_label(&shown);
            d.settle();
            d.click_label(other);
            let expected = if other == "short" {
                vec!["feature 2", "feature 1"]
            } else {
                vec!["feature 3", "feature 2", "feature 1"]
            };
            d.run_until("the other branch's commits", |app| {
                history_subjects(app) == expected
            });

            // The choice stays, with the commit on screen selected.
            d.run_until("the commit opened from", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.selected_entry().is_some_and(|e| e.hash == commits[0]) && !h.loading
                })
            });
            assert!(
                d.app
                    .file_history
                    .as_ref()
                    .unwrap()
                    .start
                    .as_ref()
                    .is_some_and(|s| s.rev.ends_with(other) && s.branches.len() == 2)
            );
        },
    );
}

#[test]
fn e2e_a_closed_history_stops_reading_and_lets_go_of_its_commits() {
    run_isolated(
        "e2e_a_closed_history_stops_reading_and_lets_go_of_its_commits",
        |area| {
            let (repo, commits) = repo_with_a_file_on_another_branch(area);
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &commits[1], "new.txt");
            d.click_label("File History");
            let cancel = d
                .app
                .file_history
                .as_ref()
                .expect("the history")
                .cancel
                .clone();
            d.run_until("the history", |app| history_subjects(app).len() == 3);
            assert!(!cancel.load(std::sync::atomic::Ordering::Relaxed));

            d.click_label("File History");
            d.settle();
            assert!(d.app.file_history.is_none(), "a closed view keeps nothing");
            assert!(
                cancel.load(std::sync::atomic::Ordering::Relaxed),
                "and git is told to stop"
            );

            // Back in the same place.
            d.click_label("File History");
            d.run_until("the history again", |app| {
                history_subjects(app).len() == 3
                    && app.file_history.as_ref().is_some_and(|h| h.selected == 1)
            });
        },
    );
}

#[test]
fn e2e_opening_a_history_starts_a_few_git_commands() {
    run_isolated("e2e_opening_a_history_starts_a_few_git_commands", |area| {
        let (repo, commits) = repo_with_a_file_on_another_branch(area);
        let mut d = Driver::open(&repo);
        open_diff_in_commit(&mut d, &commits[1], "new.txt");
        let before = last_git_command_id();
        d.click_label("File History");
        d.run_until("the history and its diff", |app| {
            app.file_history
                .as_ref()
                .is_some_and(|h| h.diff.is_some() && !h.loading)
        });
        let commands = git_commands_since(&repo, before);
        assert!(commands.len() <= 3, "{commands:?}");
    });
}

#[test]
fn e2e_blame_from_a_commit_is_of_the_file_that_commit_has() {
    run_isolated(
        "e2e_blame_from_a_commit_is_of_the_file_that_commit_has",
        |area| {
            // The file isn't in HEAD: blaming the working tree failed.
            let (repo, commits) = repo_with_a_file_on_another_branch(area);
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &commits[1], "new.txt");
            d.click_label("Toggle Git Blame");
            d.run_until("the blame of the commit", |app| {
                app.diff_blame_result.as_ref().is_some_and(|b| {
                    b.content == ["alpha", "beta"]
                        && b.revision.as_deref() == Some(commits[1].as_str())
                })
            });
            assert!(d.app.diff_blame_active);

            // Another commit's version of the file, then another file: its blame, not the last one.
            d.app.select_commit_in_graph(commits[2].clone());
            d.run_until("the newer commit", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|c| c.hash == commits[2])
            });
            d.settle();
            let file = d.app.commit_detail.as_ref().unwrap().files[0].clone();
            assert_eq!(file.path, "new.txt");
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.request_file_diff(
                d.app.commit_detail.as_ref().unwrap().diff_source_for(&file),
                &file,
                true,
            );
            d.run_until("the newer version", |app| {
                app.diff_blame_result
                    .as_ref()
                    .is_some_and(|b| b.content.len() == 3)
            });

            d.app.step_inspector_file(true);
            d.run_until("the other file's blame", |app| {
                app.diff_blame_active
                    && app
                        .diff_blame_result
                        .as_ref()
                        .is_some_and(|b| b.path == "other.txt" && b.content == ["other"])
            });
        },
    );
}

#[test]
fn e2e_blame_of_a_deleted_file_is_of_the_version_that_went() {
    run_isolated(
        "e2e_blame_of_a_deleted_file_is_of_the_version_that_went",
        |area| {
            let repo = fixture_repo(area);
            fs::remove_file(repo.join("a.txt")).expect("delete");
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "delete a"]);
            let deleted = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            fs::remove_file(repo.join("dir/c.txt")).expect("delete in the working tree");

            let mut d = Driver::open(&repo);
            // In a commit: the file as it was before it.
            open_diff_in_commit(&mut d, &deleted, "a.txt");
            d.click_label("Toggle Git Blame");
            d.run_until("the blame of the parent's file", |app| {
                app.diff_blame_result
                    .as_ref()
                    .is_some_and(|b| b.content == ["one", "two"])
            });
            d.click_label("Toggle Git Blame");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // In the working tree: `git blame` can't find it there, `HEAD` has it.
            d.app.show_working_changes();
            d.settle();
            d.click_label("c.txt");
            d.run_until("the working tree's diff", |app| {
                app.inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|f| f.path == "dir/c.txt")
            });
            d.settle();
            d.click_label("Toggle Git Blame");
            d.run_until("the blame of HEAD's file", |app| {
                app.diff_blame_result
                    .as_ref()
                    .is_some_and(|b| b.content == ["cee"])
            });
        },
    );
}

#[test]
fn e2e_the_file_view_has_the_history_too() {
    run_isolated("e2e_the_file_view_has_the_history_too", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.app.open_editor_file("a.txt".into());
        d.settle();
        d.click_label("File History");
        d.run_until("the history", |app| {
            app.file_history
                .as_ref()
                .is_some_and(|h| matches!(&h.entries, Some(Ok(e)) if e.len() == 2))
        });
        d.settle();
        assert!(d.has("second") && d.has("base"), "{:?}", d.visible_labels());
        d.click_label("File History");
        d.settle();
        assert!(
            !d.app.editor_history_active && d.has("two"),
            "back to the file: {} {:?}",
            d.app.editor_history_active,
            d.visible_labels()
        );
    });
}

#[test]
fn e2e_the_status_bar_terminal_runs_a_shell_in_the_repository_over_the_graph() {
    run_isolated(
        "e2e_the_status_bar_terminal_runs_a_shell_in_the_repository_over_the_graph",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.console_state.is_open = true;
            d.settle();

            // The status bar's Terminal, not the toolbar's one that opens the system terminal.
            let status_bar_terminal = d
                .widget_matches("Terminal")
                .into_iter()
                .map(|w| w.center)
                .find(|c| c.y > VIEWPORT.y - 60.0)
                .expect("a Terminal button in the status bar");
            d.click(status_bar_terminal);
            d.run_until("the shell to start", |app| {
                app.terminal_state.screen_text().is_some()
            });
            assert!(
                !d.app.console_state.is_open,
                "the terminal takes the console's place"
            );
            let root = d.app.repo_root.clone();
            assert_eq!(
                d.app.terminal_state.session_cwd(),
                Some(root.as_str()),
                "in the repository root"
            );
            assert!(
                d.ctx.memory(|m| m.has_focus(TerminalDrawerState::id())),
                "the terminal has the keyboard as soon as it opens"
            );

            // Keys go to the shell, not to CtrlGit's shortcuts.
            d.type_text("echo ctrlgit-terminal-ok");
            d.key(Key::Enter, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            d.run_until("the shell to echo", |app| {
                app.terminal_state
                    .screen_text()
                    .is_some_and(|t| t.matches("ctrlgit-terminal-ok").count() >= 2)
            });
            assert!(
                d.app.terminal_state.is_open,
                "Escape reaches the shell and leaves the terminal open"
            );

            d.click_label("Hide the terminal");
            assert!(!d.app.terminal_state.is_open, "the X hides it");
            assert_eq!(
                d.app.terminal_state.shell_count(),
                (1, 1),
                "the shell goes on running"
            );
            d.settle_until_still();
            assert!(!d.has("Hide the terminal"), "it slid away");
        },
    );
}

#[test]
fn e2e_the_refs_and_files_filters_keep_their_own_text() {
    run_isolated(
        "e2e_the_refs_and_files_filters_keep_their_own_text",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.click_label("Filter refs...");
            d.type_text("main");
            d.settle();
            assert_eq!(d.app.sidebar_state.refs_filter, "main");

            // The files tab shows all its files: what was typed for the refs is not its filter.
            d.click_label("Files");
            d.run_until("the file list", |app| app.sidebar_state.files_loaded);
            d.settle();
            assert!(
                d.has("Filter files..."),
                "its box is empty: {:?}",
                d.visible_labels()
            );
            assert!(d.has("a.txt"), "{:?}", d.visible_labels());

            d.click_label("Filter files...");
            d.type_text("a.txt");
            d.settle();
            assert_eq!(d.app.sidebar_state.files_filter, "a.txt");
            assert_eq!(
                d.app.sidebar_state.refs_filter, "main",
                "the refs keep theirs"
            );
            assert!(!d.has("c.txt"), "{:?}", d.visible_labels());

            d.click_label("Git Refs");
            d.settle();
            assert!(
                !d.has("Filter refs..."),
                "its box holds what was typed for it"
            );
            assert_eq!(
                d.app.sidebar_state.files_filter, "a.txt",
                "the files keep theirs"
            );
        },
    );
}

/// The status bar's Terminal, not the toolbar's one that opens the system terminal.
#[cfg(unix)]
fn open_terminal_drawer(d: &mut Driver) {
    let status_bar_terminal = d
        .widget_matches("Terminal")
        .iter()
        .map(|w| w.center)
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("a Terminal button in the status bar");
    d.click(status_bar_terminal);
    d.run_until("the shell to start", |app| {
        app.terminal_state.screen_text().is_some()
    });
}

/// Types `command` in the shell in view and waits for what it prints: `marker` on a line of its
/// own, which the echo of the command line does not give.
#[cfg(unix)]
fn run_in_terminal(d: &mut Driver, command: &str, marker: &'static str) {
    d.type_text(command);
    d.key(Key::Enter, Modifiers::NONE);
    d.run_until("the shell to answer", move |app| {
        app.terminal_state
            .screen_text()
            .is_some_and(|t| t.lines().any(|l| l.trim() == marker))
    });
}

#[cfg(unix)]
#[test]
fn e2e_terminals_keep_running_across_repositories_until_killed() {
    run_isolated(
        "e2e_terminals_keep_running_across_repositories_until_killed",
        |area| {
            let repo = fixture_repo(area);
            let other = fixture_repo(&area.join("other"));
            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();

            open_terminal_drawer(&mut d);
            run_in_terminal(&mut d, "x=first-shell; echo mark-$((1+1))", "mark-2");

            // A second shell, beside the first one.
            d.click_label("New terminal");
            d.run_until("the second shell", |app| {
                app.terminal_state.shell_count() == (2, 2)
            });
            run_in_terminal(&mut d, "x=second-shell; echo mark-$((2+1))", "mark-3");

            // Another repository: its own shell, with the others still running behind it.
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root != root)
            });
            d.run_until("a shell for it", |app| {
                app.terminal_state.shell_count() == (1, 3)
            });
            let other_root = d.app.repo_root.clone();
            assert_eq!(
                d.app.terminal_state.session_cwd(),
                Some(other_root.as_str())
            );
            run_in_terminal(&mut d, "echo mark-$((3+1))", "mark-4");

            // Back: the shell last used, with what it remembers.
            d.app.open_repository(root.clone());
            d.run_until("the repository again", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root == root)
            });
            d.run_until("its shells", |app| {
                app.terminal_state.shell_count() == (2, 3)
            });
            assert_eq!(d.app.terminal_state.session_cwd(), Some(root.as_str()));
            run_in_terminal(&mut d, "echo $x-$((4+1))", "second-shell-5");

            // Hiding kills nothing, and the first shell is one click away.
            d.click_label("Hide the terminal");
            assert_eq!(d.app.terminal_state.shell_count(), (2, 3));
            open_terminal_drawer(&mut d);
            d.click_label("Terminal 1");
            d.settle();
            run_in_terminal(&mut d, "echo $x-$((5+1))", "first-shell-6");

            // Kill ends the shell in view and shows the one used before it.
            d.click_label("Kill the terminal");
            d.run_until("the first shell to go", |app| {
                app.terminal_state.shell_count() == (1, 2)
            });
            run_in_terminal(&mut d, "echo $x-$((6+1))", "second-shell-7");

            // Each tab kills its own shell, the one in view or not.
            d.click_label("New terminal");
            d.run_until("the third shell", |app| {
                app.terminal_state.shell_count() == (2, 3)
            });
            d.settle();
            assert!(
                d.has("Terminal 2") && d.has("Terminal 3"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.layout_problems(), Vec::<String>::new());
            d.click_label("Kill Terminal 2");
            d.run_until("the second shell to go", |app| {
                app.terminal_state.shell_count() == (1, 2)
            });
            d.settle();
            assert!(
                !d.has("Terminal 2") && d.has("Terminal 3"),
                "{:?}",
                d.visible_labels()
            );

            // The last one of a repository takes the drawer with it, and no new shell starts.
            d.click_label("Kill the terminal");
            d.run_until("the last shell to go", |app| {
                app.terminal_state.shell_count() == (0, 1)
            });
            assert!(!d.app.terminal_state.is_open);
            d.settle_until_still();
            assert_eq!(
                d.app.terminal_state.shell_count(),
                (0, 1),
                "the other repository's shell lives on"
            );
        },
    );
}

#[cfg(unix)]
#[test]
fn e2e_closing_ctrlgit_ends_the_terminals_of_every_repository() {
    run_isolated(
        "e2e_closing_ctrlgit_ends_the_terminals_of_every_repository",
        |area| {
            let repo = fixture_repo(area);
            let other = fixture_repo(&area.join("other"));
            let pid_file = area.join("shells");
            let write_pid = format!("echo $$ >> '{}'; echo mark-$((1+1))", pid_file.display());
            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();

            open_terminal_drawer(&mut d);
            run_in_terminal(&mut d, &write_pid, "mark-2");
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root != root)
            });
            d.run_until("a shell for it", |app| {
                app.terminal_state.shell_count() == (1, 2)
            });
            run_in_terminal(&mut d, &write_pid, "mark-2");

            let pids = fs::read_to_string(&pid_file).expect("the shells' process ids");
            let pids: Vec<&str> = pids.lines().collect();
            assert_eq!(pids.len(), 2);
            let alive = |pid: &str| std::path::Path::new("/proc").join(pid).exists();
            if cfg!(target_os = "linux") {
                assert!(pids.iter().all(|pid| alive(pid)));
            }

            drop(d);

            if cfg!(target_os = "linux") {
                for pid in pids {
                    assert!(!alive(pid), "shell {pid} ended with the window");
                }
            }
        },
    );
}

#[test]
fn e2e_add_untracked_file_to_gitignore_from_context_menu() {
    run_isolated(
        "e2e_add_untracked_file_to_gitignore_from_context_menu",
        |area| {
            let repo = fixture_repo(area);
            fs::write(
                repo.join("debug.log"),
                "some debug output
",
            )
            .expect("write debug.log");
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("debug.log to appear in unstaged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "debug.log"))
            });
            d.settle();

            // Right-click debug.log in working changes
            d.context_click_label("debug.log");
            d.settle();
            assert!(
                d.has("Add to .gitignore"),
                "context menu should have 'Add to .gitignore': {:?}",
                d.visible_labels()
            );

            // Open "Add to .gitignore" submenu
            d.click_label("Add to .gitignore");
            d.settle();
            assert!(
                d.has("File '/debug.log'"),
                "expected File '/debug.log': {:?}",
                d.visible_labels()
            );
            assert!(
                d.has("All '*.log' Files"),
                "expected All '*.log' Files: {:?}",
                d.visible_labels()
            );

            // Click "File '/debug.log'"
            d.click_label("File '/debug.log'");

            // Wait for background job to finish and refresh state
            d.run_until("debug.log to be ignored and removed from unstaged", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| !r.working.unstaged.iter().any(|f| f.path == "debug.log"))
            });

            // Verify .gitignore was created and contains /debug.log
            let content = fs::read_to_string(repo.join(".gitignore")).expect("read .gitignore");
            assert!(
                content.contains("/debug.log"),
                ".gitignore should contain /debug.log, got: {content}"
            );
        },
    );
}

#[test]
fn e2e_add_extension_and_directory_to_gitignore() {
    run_isolated("e2e_add_extension_and_directory_to_gitignore", |area| {
        let repo = fixture_repo(area);
        let temp_dir = repo.join("temp_dir");
        fs::create_dir_all(&temp_dir).expect("create temp_dir");
        fs::write(
            temp_dir.join("one.tmp"),
            "temp1
",
        )
        .expect("write one.tmp");
        fs::write(
            temp_dir.join("two.tmp"),
            "temp2
",
        )
        .expect("write two.tmp");

        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.run_until("temp_dir files to appear in unstaged", |app| {
            app.repo_state.as_ref().is_some_and(|r| {
                r.working
                    .unstaged
                    .iter()
                    .any(|f| f.path == "temp_dir/one.tmp")
            })
        });
        d.settle();

        // Right-click one.tmp and ignore all *.tmp files
        d.context_click_label("one.tmp");
        d.settle();
        d.click_label("Add to .gitignore");
        d.settle();
        assert!(d.has("All '*.tmp' Files"), "{:?}", d.visible_labels());
        d.click_label("All '*.tmp' Files");

        d.run_until("all *.tmp files to be ignored", |app| {
            app.local_jobs_pending == 0
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.unstaged.iter().any(|f| f.path.ends_with(".tmp")))
        });

        let content = fs::read_to_string(repo.join(".gitignore")).expect("read .gitignore");
        assert!(
            content.contains("*.tmp"),
            ".gitignore should contain *.tmp, got: {content}"
        );
    });
}

#[test]
fn e2e_signed_commit_displays_verified_badge_in_graph_and_details() {
    run_isolated(
        "e2e_signed_commit_displays_verified_badge_in_graph_and_details",
        |area| {
            let repo = fixture_repo(area);
            let key_path = area.join("test_ssh_key");
            let mut keygen = Command::new("ssh-keygen");
            keygen.args([
                "-q",
                "-t",
                "ed25519",
                "-N",
                "",
                "-f",
                key_path.to_str().unwrap(),
            ]);
            assert!(keygen.status().expect("run ssh-keygen").success());

            let pub_key =
                fs::read_to_string(format!("{}.pub", key_path.display())).expect("read pubkey");
            let allowed_file = area.join("allowed_signers");
            fs::write(&allowed_file, format!("signer@example.invalid {pub_key}\n"))
                .expect("write allowed_signers");

            git(&repo, &["config", "user.name", "Signer Test"]);
            git(&repo, &["config", "user.email", "signer@example.invalid"]);
            git(&repo, &["config", "gpg.format", "ssh"]);
            git(
                &repo,
                &["config", "user.signingkey", key_path.to_str().unwrap()],
            );
            git(
                &repo,
                &[
                    "config",
                    "gpg.ssh.allowedSignersFile",
                    allowed_file.to_str().unwrap(),
                ],
            );

            fs::write(repo.join("signed_file.txt"), "signed content\n").expect("write file");
            git(&repo, &["add", "signed_file.txt"]);
            git(
                &repo,
                &["commit", "-S", "-m", "A cryptographically signed commit"],
            );
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();

            let mut d = Driver::open(&repo);
            d.settle();

            // The graph row gets its "Verified" badge once git checked the signature in the background.
            d.run_until("the signature badge", |app| {
                app.graph_state
                    .signatures
                    .get(&head)
                    .is_some_and(|s| *s == ctrlgit_core::types::SignatureStatus::Good)
            });
            d.settle();
            assert!(
                d.has("Verified"),
                "Graph should display 'Verified' badge: {:?}",
                d.visible_labels()
            );

            // Select the signed commit by clicking on its subject
            d.click_label("A cryptographically signed commit");
            d.settle();

            // Wait for commit details to load and verify signature status
            d.run_until("commit detail to show signature", |app| {
                app.commit_detail.as_ref().is_some_and(|detail| {
                    detail.hash == head && detail.signature_status.is_verified()
                })
            });
            d.settle();
            assert!(
                d.has("Signature"),
                "Commit detail should have 'Signature' heading: {:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Verified"),
                "Commit detail should display 'Verified' chip: {:?}",
                d.visible_labels()
            );
        },
    );
}

#[test]
fn e2e_command_palette_and_quick_file_open() {
    run_isolated("e2e_command_palette_and_quick_file_open", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.settle();

        // 1. Press Ctrl+P to open quick file search
        d.key(Key::P, Modifiers::CTRL);
        assert!(
            d.app.command_palette.is_open,
            "Command palette should open on Ctrl+P"
        );
        assert_eq!(d.app.command_palette.mode, PaletteMode::Files);
        // The files come from a thread: on Windows git takes longer than the frames of a key.
        d.run_until("the files", |app| !app.command_palette.files_loading());
        d.settle();
        assert!(
            d.has("a.txt"),
            "Should show tracked file a.txt: {:?}",
            d.visible_labels()
        );

        // Filter files for 'b.txt'
        d.type_text("b.txt");
        d.settle();

        // Press Enter to open the selected file
        d.key(Key::Enter, Modifiers::NONE);

        assert!(
            !d.app.command_palette.is_open,
            "Command palette should close after selection"
        );
        assert_eq!(
            d.app.editor_file_path.as_deref(),
            Some("dir/b.txt"),
            "Editor should open dir/b.txt"
        );

        // 2. Press Ctrl+Shift+P to open Command Palette
        d.key(
            Key::P,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        );

        assert!(
            d.app.command_palette.is_open,
            "Command palette should open on Ctrl+Shift+P"
        );
        assert_eq!(d.app.command_palette.mode, PaletteMode::Commands);
        assert!(
            d.has("Git: Fetch All Remotes"),
            "Should list commands: {:?}",
            d.visible_labels()
        );

        // Filter for terminal
        d.type_text("terminal");
        d.settle();

        // Press Enter to toggle terminal drawer
        assert!(!d.app.terminal_state.is_open);
        d.key(Key::Enter, Modifiers::NONE);

        assert!(
            !d.app.command_palette.is_open,
            "Command palette should close after execution"
        );
        assert!(
            d.app.terminal_state.is_open,
            "Terminal drawer should be opened by command"
        );

        // 3. Test Escape closes palette without executing
        d.key(Key::P, Modifiers::CTRL);
        assert!(d.app.command_palette.is_open);

        d.key(Key::Escape, Modifiers::NONE);
        assert!(
            !d.app.command_palette.is_open,
            "Escape should close palette"
        );
    });
}

#[test]
fn e2e_graph_path_filter_isolates_commits_and_renders_dashed_lines() {
    run_isolated(
        "e2e_graph_path_filter_isolates_commits_and_renders_dashed_lines",
        |area| {
            let repo = fixture_repo(area);

            // Add a commit that only touches dir/c.txt
            fs::write(repo.join("dir/c.txt"), "cee modified\n").expect("modify dir/c.txt");
            git(&repo, &["add", "dir/c.txt"]);
            git(&repo, &["commit", "-qm", "third commit touching c"]);

            // Add a commit that only touches a.txt
            fs::write(repo.join("a.txt"), "a modified again\n").expect("modify a.txt");
            git(&repo, &["add", "a.txt"]);
            git(&repo, &["commit", "-qm", "fourth commit touching a"]);

            let mut d = Driver::open(&repo);
            d.settle();

            // 1. Initially all 4 commits are shown
            let initial_rows = d.app.repo_state.as_ref().unwrap().rows.len();
            assert_eq!(initial_rows, 4, "Initial commit count should be 4");
            // Layout lines in unfiltered graph should NOT be dashed, but for the working changes'
            // line down to HEAD (the fixture edits dir/b.txt).
            let layouts = &d.app.graph_state.layouts;
            assert!(d.app.graph_state.last_has_wip);
            assert!(
                layouts[0].bottom.iter().all(|line| line.is_dashed),
                "the working changes' line is dashed"
            );
            assert!(
                layouts[1..]
                    .iter()
                    .all(|l| l.bottom.iter().all(|line| !line.is_dashed)),
                "Unfiltered commits should have solid lines"
            );

            // 2. Set graph path filter to dir/c.txt
            d.app.set_graph_path_filter(Some("dir/c.txt".to_string()));
            d.run_until("path filtered to dir/c.txt", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 2)
            });
            d.settle();

            assert_eq!(d.app.graph_path_filter.as_deref(), Some("dir/c.txt"));
            let filtered_rows = &d.app.repo_state.as_ref().unwrap().rows;
            assert_eq!(
                filtered_rows.len(),
                2,
                "Only commits modifying dir/c.txt should be shown (third and second)"
            );
            assert_eq!(filtered_rows[0].subject, "third commit touching c");
            assert_eq!(filtered_rows[1].subject, "second");

            // 3. Verify path filter banner is displayed
            assert!(d.has("Path Filter:"), "Banner must show 'Path Filter:'");
            assert!(d.has("dir/c.txt"), "Banner must show the filtered path");

            // 4. Verify lines between commits in path filter mode are dashed Bézier connectors
            let filtered_layouts = &d.app.graph_state.layouts;
            assert!(
                filtered_layouts
                    .iter()
                    .any(|l| l.bottom.iter().any(|line| line.is_dashed && !line.is_stash)),
                "Path-filtered layout must produce dashed lines for temporal skips"
            );

            // 5. Filter by directory "dir/"
            d.app.set_graph_path_filter(Some("dir/".to_string()));
            d.run_until("path filtered to dir/", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 3)
            });
            d.settle();
            let dir_rows = &d.app.repo_state.as_ref().unwrap().rows;
            // third (touched c.txt), second (touched c.txt), base (touched b.txt) - fourth only touched a.txt
            assert_eq!(dir_rows.len(), 3, "Commits touching 'dir/' should be 3");

            // 6. Clear path filter
            d.app.set_graph_path_filter(None);
            d.run_until("path filter cleared", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 4)
            });
            d.settle();

            assert!(d.app.graph_path_filter.is_none());
            assert_eq!(
                d.app.repo_state.as_ref().unwrap().rows.len(),
                4,
                "All 4 commits should be restored"
            );
            assert!(
                d.app.graph_state.layouts[1..]
                    .iter()
                    .all(|l| l.bottom.iter().all(|line| !line.is_dashed)),
                "Restored graph must have solid lines again"
            );
        },
    );
}

#[test]
fn e2e_context_menu_filter_graph_by_file() {
    run_isolated("e2e_context_menu_filter_graph_by_file", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.settle();

        // Right-click dir/b.txt in working changes
        d.context_click_label("b.txt");
        d.settle();
        assert!(
            d.has("Filter Graph by 'dir/b.txt'"),
            "Context menu should have 'Filter Graph by ...': {:?}",
            d.visible_labels()
        );

        // Click it
        d.click_label("Filter Graph by 'dir/b.txt'");
        d.run_until("graph filtered by dir/b.txt", |app| {
            app.graph_path_filter.as_deref() == Some("dir/b.txt")
        });
        d.settle();

        // Verify banner
        assert!(d.has("Path Filter:"));
        assert!(d.has("dir/b.txt"));

        // Press Escape to clear
        d.key(Key::Escape, Modifiers::NONE);
        d.run_until("path filter cleared", |app| app.graph_path_filter.is_none());

        // Re-apply path filter, from the row of the list: the diff's header names the file too.
        let row = d
            .texts
            .iter()
            .filter(|hit| hit.text == "b.txt")
            .map(|hit| hit.center)
            .max_by(|a, b| a.x.total_cmp(&b.x));
        d.click_with(row.expect("the file's row"), PointerButton::Secondary);
        d.settle();
        d.click_label("Filter Graph by 'dir/b.txt'");
        d.run_until("graph filtered by dir/b.txt", |app| {
            app.graph_path_filter.as_deref() == Some("dir/b.txt")
        });
        d.settle();

        // Clear via Command Palette
        d.key(
            Key::P,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        );
        d.settle();
        assert!(d.app.command_palette.is_open);
        d.type_text("clear path");
        d.settle();
        d.key(Key::Enter, Modifiers::NONE);
        d.run_until("path filter cleared via command palette", |app| {
            app.graph_path_filter.is_none()
        });
        assert!(!d.app.command_palette.is_open);
    });
}

/// A PNG of one color.
fn png(size: (u32, u32), color: [u8; 3]) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(size.0, size.1, image::Rgb(color));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("encode png");
    bytes.into_inner()
}

/// The widths of the image viewer's two sides, once the images are decoded.
fn image_widths(app: &CtrlGitApp) -> (Option<usize>, Option<usize>) {
    let width = |side: &Option<Result<crate::inspector::ImageEntry, String>>| {
        side.as_ref()
            .and_then(|image| image.as_ref().ok())
            .map(|image| image.width)
    };
    (
        width(&app.image_diff_state.old_image),
        width(&app.image_diff_state.new_image),
    )
}

#[test]
fn e2e_an_image_opened_as_a_file_shows_as_one_and_its_history_as_image_diffs() {
    run_isolated(
        "e2e_an_image_opened_as_a_file_shows_as_one_and_its_history_as_image_diffs",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("pic.png"), png((40, 20), [200, 30, 30])).expect("write pic.png");
            git(&repo, &["add", "pic.png"]);
            git(&repo, &["commit", "-qm", "add pic"]);
            fs::write(repo.join("pic.png"), png((80, 40), [30, 30, 200])).expect("write pic.png");
            git(&repo, &["commit", "-qam", "bigger pic"]);
            fs::write(repo.join("change.txt"), "a change\n").expect("write change.txt");

            let mut d = Driver::open(&repo);
            d.run_until("the repository", |app| app.repo_state.is_some());

            // The file: the image, alone, and not its bytes as text.
            d.app.open_editor_file("pic.png".into());
            d.run_until("the image of the file", |app| {
                image_widths(app) == (None, Some(80))
            });
            d.settle();
            assert_eq!(d.app.editor_file_content.as_deref(), Some(""));
            assert!(d.has("Fit"), "the image can be shown at 1:1");
            assert!(
                d.has("80×40 px · ") || d.has_text_starting_with("80×40 px"),
                "its size is shown"
            );
            assert!(!d.has("2-Up"), "there is nothing to compare it with");

            // Its history: each commit's image diff, with no text diff to read.
            d.app.editor_history_active = true;
            d.app.open_file_history("pic.png", None);
            d.run_until("the newest commit's two images", |app| {
                image_widths(app) == (Some(40), Some(80))
            });
            d.settle();
            assert!(
                d.has("2-Up") && d.has("Swipe") && d.has("Onion Skin"),
                "the whole image diff"
            );
            assert!(d.app.file_history.as_ref().unwrap().diff.is_none());
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.run_until("the first commit, with nothing before it", |app| {
                image_widths(app) == (None, Some(40))
            });

            // Back to the file, which is read again when opened again.
            d.app.editor_history_active = false;
            d.run_until("the image of the file again", |app| {
                image_widths(app) == (None, Some(80))
                    && app
                        .image_diff_state
                        .current_key
                        .as_deref()
                        .is_some_and(|k| k.starts_with("file:"))
            });
            fs::write(repo.join("pic.png"), png((60, 30), [30, 200, 30])).expect("write pic.png");
            d.app.open_editor_file("pic.png".into());
            d.run_until("the file as it is now", |app| {
                image_widths(app) == (None, Some(60))
            });

            // Not on disk, it is the committed one.
            fs::remove_file(repo.join("pic.png")).expect("remove pic.png");
            d.app.open_editor_file("pic.png".into());
            d.run_until("the file as committed", |app| {
                image_widths(app) == (None, Some(80))
            });

            // Closed, its textures go.
            d.app.editor_file_path = None;
            d.app.editor_file_content = None;
            d.run_until("the textures freed", |app| {
                app.image_diff_state.new_image.is_none()
            });
        },
    );
}

#[test]
fn e2e_only_an_image_with_text_can_be_edited_or_blamed() {
    run_isolated(
        "e2e_only_an_image_with_text_can_be_edited_or_blamed",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="red"/></svg>"#;
            fs::write(repo.join("icon.svg"), svg).expect("write icon.svg");
            fs::write(repo.join("pic.png"), png((20, 20), [200, 30, 30])).expect("write pic.png");
            fs::write(repo.join("a.txt"), "text\n").expect("write a.txt");
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "files"]);
            fs::write(repo.join("change.txt"), "a change\n").expect("write change.txt");

            let mut d = Driver::open(&repo);
            d.run_until("the repository", |app| app.repo_state.is_some());

            // An SVG shows as an image until it is edited, and keeps its text for that.
            d.app.open_editor_file("icon.svg".into());
            d.run_until("the image of the SVG", |app| image_widths(app).1.is_some());
            assert!(
                d.app
                    .editor_file_content
                    .as_deref()
                    .is_some_and(|text| text.contains("<svg"))
            );
            d.settle();
            assert!(d.has("Fit"));
            d.app.editor_edit_mode = true;
            d.settle();
            assert!(!d.has("Fit"), "the editor takes the image's place");
            assert!(d.app.editors.contains_key("icon.svg"));

            // Another image has no text to edit, and blame on doesn't stay on for it.
            d.app.editor_edit_mode = false;
            d.app.open_file_in_editor("pic.png".into());
            assert!(!d.app.editor_edit_mode);
            d.run_until("the image of the PNG", |app| {
                image_widths(app).1 == Some(20)
            });
            d.app.open_editor_file("a.txt".into());
            d.app.editor_blame_active = true;
            d.app.open_editor_file("pic.png".into());
            assert!(!d.app.editor_blame_active);
            d.run_until("the image of the PNG again", |app| {
                image_widths(app).1 == Some(20)
            });
        },
    );
}

/// A repository with `git` set up and a change in the working tree, as `Driver::open` waits for.
fn image_repo(area: &Path) -> PathBuf {
    let repo = area.join("repo");
    fs::create_dir_all(&repo).expect("create repo");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    repo
}

/// Compares the last commit with the one before it.
fn compare_last_commit(d: &mut Driver, files: usize) {
    d.app.compare_base = "HEAD~1".to_string();
    d.app.compare_target = "HEAD".to_string();
    d.click_label("Compare");
    assert_eq!(d.app.active_tab, AppTab::Compare);
    d.run_until("the comparison", |app| {
        !app.compare_files_loading && app.compare_files.len() == files
    });
    d.settle();
}

/// Brings a file of the comparison into view and waits for its preview.
fn preview_of<'a>(d: &'a mut Driver, path: &str) -> &'a crate::inspector::image_diff::ImagePreview {
    let file = d
        .app
        .compare_files
        .iter()
        .find(|f| f.path == path)
        .expect("a file of the comparison")
        .clone();
    d.app.compare_jump_to(&file);
    d.run_until("the file's preview", |app| {
        app.compare_previews.contains_key(path)
    });
    &d.app.compare_previews[path]
}

/// The widths of an image preview's two sides, the images' own, and what each side says instead.
fn preview_sides(
    preview: &crate::inspector::image_diff::ImagePreview,
) -> [Option<Result<usize, String>>; 2] {
    [&preview.old, &preview.new].map(|side| {
        side.as_ref()
            .map(|s| s.as_ref().map(|i| i.width).map_err(Clone::clone))
    })
}

#[test]
fn e2e_compare_shows_images_as_previews_and_opens_one_in_the_image_diff() {
    run_isolated(
        "e2e_compare_shows_images_as_previews_and_opens_one_in_the_image_diff",
        |area| {
            let repo = image_repo(area);
            let svg = |fill: &str| {
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="{fill}"/></svg>"#
                )
            };
            fs::write(repo.join("a.png"), png((400, 200), [200, 30, 30])).expect("write a.png");
            fs::write(repo.join("broken.png"), "a text").expect("write broken.png");
            fs::write(repo.join("gone.png"), png((30, 30), [30, 200, 30])).expect("write gone.png");
            fs::write(repo.join("icon.svg"), svg("red")).expect("write icon.svg");
            fs::write(repo.join("moved.png"), png((50, 50), [30, 30, 200]))
                .expect("write moved.png");
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "images"]);
            fs::write(repo.join("a.png"), png((900, 600), [30, 30, 200])).expect("write a.png");
            fs::write(repo.join("broken.png"), "another text").expect("write broken.png");
            fs::remove_file(repo.join("gone.png")).expect("remove gone.png");
            fs::write(repo.join("icon.svg"), svg("blue")).expect("write icon.svg");
            fs::write(repo.join("new.png"), png((60, 60), [30, 200, 200])).expect("write new.png");
            git(&repo, &["mv", "moved.png", "renamed.png"]);
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "changes"]);
            fs::write(repo.join("change.txt"), "a change\n").expect("write change.txt");

            let mut d = Driver::open(&repo);
            let after = last_git_command_id();
            compare_last_commit(&mut d, 6);

            // What each image came to, small, with its own size.
            let sides = preview_sides(preview_of(&mut d, "a.png"));
            assert_eq!(sides, [Some(Ok(400)), Some(Ok(900))]);
            let preview = &d.app.compare_previews["a.png"];
            let new = preview.new.as_ref().unwrap().as_ref().unwrap();
            assert_eq!(
                new.texture.size(),
                [640, 426],
                "a large image is kept small"
            );
            assert_eq!(
                preview_sides(preview_of(&mut d, "new.png")),
                [None, Some(Ok(60))]
            );
            assert_eq!(
                preview_sides(preview_of(&mut d, "gone.png")),
                [Some(Ok(30)), None]
            );
            assert_eq!(
                preview_sides(preview_of(&mut d, "renamed.png")),
                [Some(Ok(50)), Some(Ok(50))]
            );
            let [old, new] = preview_sides(preview_of(&mut d, "broken.png"));
            assert!(old.is_some_and(|side| side.is_err()) && new.is_some_and(|side| side.is_err()));

            // An SVG keeps its text diff under its preview; the others have none to read.
            assert_eq!(
                preview_sides(preview_of(&mut d, "icon.svg")),
                [Some(Ok(40)), Some(Ok(40))]
            );
            d.run_until("the SVG's diff", |app| {
                app.compare_diff_cache
                    .get("icon.svg")
                    .is_some_and(|diff| diff.contains("+<svg"))
            });
            d.run_until("the PNG's place", |app| {
                app.compare_diff_cache
                    .get("broken.png")
                    .is_some_and(|diff| diff.is_empty())
            });
            let shows = git_commands_since(&repo, after)
                .into_iter()
                .filter(|c| c.contains(" show "))
                .collect::<Vec<_>>();
            assert!(
                shows.is_empty(),
                "the versions are read in process: {shows:?}"
            );

            // A click on a preview opens the whole image, in place of the stream.
            let file = d.app.compare_files[0].clone();
            d.app.compare_jump_to(&file);
            d.settle_until_still();
            let stream = d
                .app
                .compare_stream
                .ruler_rect
                .expect("the stream was drawn");
            d.click(pos2(stream.left() - 100.0, stream.top() + 28.0 + 110.0));
            d.settle();
            assert_eq!(d.app.compare_image.as_deref(), Some("a.png"));
            d.run_until("the whole images", |app| {
                image_widths(app) == (Some(400), Some(900))
            });
            d.settle();
            assert!(
                d.has("2-Up") && d.has("Swipe") && d.has("Onion Skin"),
                "{:?}",
                d.visible_labels()
            );

            // The keys step through the files: the next image, then out of it at a text.
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.settle();
            assert_eq!(d.app.compare_image.as_deref(), Some("broken.png"));
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(d.app.compare_image, None);
            assert_eq!(d.app.active_tab, AppTab::Compare);

            // An image with no text opens that way from "Edit" too.
            d.app.compare_edit("a.png".into());
            assert_eq!(
                (
                    d.app.compare_editing.as_deref(),
                    d.app.compare_image.as_deref()
                ),
                (None, Some("a.png"))
            );

            // Leaving the tab frees the previews and the whole images, and coming back reads them.
            d.run_until("the whole images", |app| {
                image_widths(app) == (Some(400), Some(900))
            });
            d.click_label("Graph");
            d.run_until("the memory freed", |app| {
                app.compare_previews.is_empty()
                    && app.compare_preview_bytes == 0
                    && app.image_diff_state.new_image.is_none()
            });
            d.click_label("Compare");
            d.run_until("the whole images again", |app| {
                image_widths(app) == (Some(400), Some(900))
            });
        },
    );
}

#[test]
fn e2e_compare_keeps_few_previews_however_many_images_it_scrolls_through() {
    run_isolated(
        "e2e_compare_keeps_few_previews_however_many_images_it_scrolls_through",
        |area| {
            let repo = image_repo(area);
            let name = |i: usize| format!("{i:02}.png");
            for i in 0..24 {
                fs::write(repo.join(name(i)), png((640, 440), [i as u8, 30, 30]))
                    .expect("write image");
            }
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "images"]);
            for i in 0..24 {
                fs::write(repo.join(name(i)), png((640, 440), [30, i as u8, 30]))
                    .expect("write image");
            }
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "changes"]);
            fs::write(repo.join("change.txt"), "a change\n").expect("write change.txt");

            let mut d = Driver::open(&repo);
            compare_last_commit(&mut d, 24);
            let mut most = 0;
            for i in 0..24 {
                preview_of(&mut d, &name(i));
                d.settle();
                most = most.max(d.app.compare_preview_bytes);
            }
            assert!(most <= 34 * 1024 * 1024, "{most} bytes of previews");
            assert!(
                d.app.compare_previews.len() < 24,
                "{} previews",
                d.app.compare_previews.len()
            );
            let counted: usize = d.app.compare_previews.values().map(|p| p.bytes()).sum();
            assert_eq!(d.app.compare_preview_bytes, counted);

            // One dropped comes back when it is in view again.
            preview_of(&mut d, &name(0));
        },
    );
}

#[test]
fn e2e_compare_shows_an_image_on_disk_on_either_side() {
    run_isolated(
        "e2e_compare_shows_an_image_on_disk_on_either_side",
        |area| {
            let repo = image_repo(area);
            fs::write(repo.join("pic.png"), png((40, 20), [200, 30, 30])).expect("write pic.png");
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "image"]);
            fs::write(repo.join("pic.png"), png((80, 40), [30, 30, 200])).expect("write pic.png");

            let mut d = Driver::open(&repo);
            let working_tree = ctrlgit_core::ops::WORKING_TREE.to_string();
            for (base, target, sides) in [
                ("HEAD".to_string(), working_tree.clone(), [40, 80]),
                (working_tree.clone(), "HEAD".to_string(), [80, 40]),
            ] {
                d.app.compare_base = base;
                d.app.compare_target = target;
                d.click_label("Compare");
                d.run_until("the comparison", |app| {
                    !app.compare_files_loading
                        && app.compare_files.len() == 1
                        && app.compare_last_key.is_some()
                });
                d.settle();
                let [old, new] = sides.map(|width| Some(Ok(width)));
                d.run_until("the two versions", |app| {
                    app.compare_previews
                        .get("pic.png")
                        .is_some_and(|p| preview_sides(p) == [old.clone(), new.clone()])
                });
            }
        },
    );
}

/// A file renamed far from the first view is read against its old name, as one near it is.
#[test]
fn e2e_compare_reads_a_rename_scrolled_to_against_its_old_name() {
    run_isolated(
        "e2e_compare_reads_a_rename_scrolled_to_against_its_old_name",
        |area| {
            let repo = image_repo(area);
            let text: String = (0..30).map(|i| format!("line {i}\n")).collect();
            for i in 0..40 {
                fs::write(repo.join(format!("{i:02}.txt")), format!("{i}\n{text}"))
                    .expect("write file");
            }
            fs::write(repo.join("zz_old.txt"), &text).expect("write zz_old.txt");
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "files"]);
            for i in 0..40 {
                fs::write(
                    repo.join(format!("{i:02}.txt")),
                    format!("{i}\nchanged\n{text}"),
                )
                .expect("write file");
            }
            git(&repo, &["mv", "zz_old.txt", "zz_new.txt"]);
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "changes"]);
            fs::write(repo.join("change.txt"), "a change\n").expect("write change.txt");

            let mut d = Driver::open(&repo);
            compare_last_commit(&mut d, 41);
            d.run_until("the first diffs", |app| !app.compare_diff_cache.is_empty());
            assert!(
                !d.app.compare_diff_cache.contains_key("zz_new.txt"),
                "far from the view"
            );
            let file = d
                .app
                .compare_files
                .iter()
                .find(|f| f.path == "zz_new.txt")
                .expect("the rename")
                .clone();
            assert_eq!(file.old_path.as_deref(), Some("zz_old.txt"));
            d.app.compare_jump_to(&file);
            d.run_until("its diff", |app| {
                app.compare_diff_cache.contains_key("zz_new.txt")
            });
            let diff = d.app.compare_diff_cache["zz_new.txt"].clone();
            assert!(!diff.contains("+line 1"), "not all new: {diff}");
        },
    );
}

#[test]
fn e2e_visual_image_diffing_modes_and_interactions() {
    run_isolated("e2e_visual_image_diffing_modes_and_interactions", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        let svg_v1 = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="red"/></svg>"#;
        fs::write(repo.join("icon.svg"), svg_v1).expect("write icon.svg");
        git(&repo, &["add", "icon.svg"]);
        git(&repo, &["commit", "-qm", "add icon"]);

        let svg_v2 = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><rect width="80" height="80" fill="blue"/></svg>"#;
        fs::write(repo.join("icon.svg"), svg_v2).expect("modify icon.svg");

        let mut d = Driver::open(&repo);
        d.run_until("unstaged icon.svg is visible", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "icon.svg"))
        });

        d.click_label("icon.svg");
        d.run_until("image diff is active", |app| {
            app.inspector_state
                .selected_file
                .as_ref()
                .is_some_and(|f| f.path == "icon.svg")
        });
        d.settle();

        // Check header and mode selector
        assert!(d.has("Image Diff"), "expected Image Diff header label");
        assert!(d.has("2-Up"), "expected 2-Up mode button");
        assert!(d.has("Swipe"), "expected Swipe mode button");
        assert!(d.has("Onion Skin"), "expected Onion Skin mode button");

        // Click Swipe mode
        d.click_label("Swipe");
        d.settle();
        assert_eq!(
            d.app.image_diff_state.mode,
            crate::inspector::ImageDiffMode::Swipe
        );

        // Click Onion Skin mode
        d.click_label("Onion Skin");
        d.settle();
        assert_eq!(
            d.app.image_diff_state.mode,
            crate::inspector::ImageDiffMode::OnionSkin
        );

        // Check Stage Image button in toolbar
        assert!(d.has("Stage Image"), "expected Stage Image button");
        d.click_label("Stage Image");
        d.run_until("icon.svg is staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.iter().any(|f| f.path == "icon.svg"))
        });
    });
}

#[test]
fn e2e_remote_management_in_sidebar_and_modals() {
    run_isolated("e2e_remote_management_in_sidebar_and_modals", |area| {
        let repo = area.join("repo");
        let bare = area.join("bare_origin");
        fs::create_dir_all(&repo).expect("create repo");
        fs::create_dir_all(&bare).expect("create bare");

        git(&bare, &["init", "--bare", "-q", "-b", "main"]);
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        fs::write(repo.join("file.txt"), "hello\n").expect("write file");
        git(&repo, &["add", "file.txt"]);
        git(&repo, &["commit", "-qm", "initial"]);

        let bare_str = bare.to_str().unwrap();
        git(&repo, &["remote", "add", "origin", bare_str]);
        git(&repo, &["push", "-u", "origin", "main"]);

        // Leave a working tree change so Driver::open finishes its initial check
        fs::write(
            repo.join("file.txt"),
            "hello modified
",
        )
        .expect("write uncommitted");

        let mut d = Driver::open(&repo);
        d.run_until("origin remote is loaded", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.remotes.contains(&"origin".to_string()))
        });
        d.settle();

        // 1. Check sidebar has REMOTE section and origin
        assert!(d.has("REMOTE"), "expected REMOTE section header");
        assert!(d.has("origin"), "expected origin remote row");

        // 2. Open Rename Remote modal from context menu
        d.context_click_label("origin");
        d.settle();
        assert!(
            d.has("Rename Remote..."),
            "expected Rename Remote menu item"
        );
        d.click_label("Rename Remote...");
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(crate::app::PromptModal::RenameRemote { .. })
        ));

        // Type new name \x27upstream\x27 and press Enter
        d.type_text("upstream");
        d.key(Key::Enter, Modifiers::NONE);
        d.run_until("remote renamed to upstream", |app| {
            app.repo_state.as_ref().is_some_and(|r| {
                r.remotes.contains(&"upstream".to_string())
                    && !r.remotes.contains(&"origin".to_string())
            })
        });
        d.settle();
        assert!(d.has("upstream"));

        // 3. Open Add Remote modal from Command Palette
        d.key(
            Key::P,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        );
        d.settle();
        d.type_text("add remote");
        d.settle();
        d.key(Key::Enter, Modifiers::NONE);
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(crate::app::PromptModal::AddRemote { .. })
        ));

        // Cancel Add Remote
        d.click_label("Cancel");
        d.settle();
        assert!(d.app.prompt_modal.is_none());

        // 4. Test Edit Remote URL modal
        d.context_click_label("upstream");
        d.settle();
        assert!(d.has("Edit Remote URL..."));
        d.click_label("Edit Remote URL...");
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(crate::app::PromptModal::EditRemoteUrl { .. })
        ));
        d.click_label("Cancel");
        d.settle();

        // 5. Test Remove Remote modal
        d.context_click_label("upstream");
        d.settle();
        assert!(d.has("Remove Remote..."));
        d.click_label("Remove Remote...");
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(crate::app::PromptModal::RemoveRemoteConfirm { .. })
        ));

        // Click Remove button
        d.click_label("Remove \x27upstream\x27");
        d.run_until("upstream remote removed", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.remotes.is_empty())
        });
        d.settle();
        assert!(!d.has("upstream"));
    });
}

#[test]
fn e2e_hex_and_binary_diff_viewer() {
    run_isolated("e2e_hex_and_binary_diff_viewer", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        let bin_v1 = b"CtrlGitBinaryData\x00\x01\x02\x03\x04";
        fs::write(repo.join("test.bin"), bin_v1).expect("write test.bin");
        git(&repo, &["add", "test.bin"]);
        git(&repo, &["commit", "-qm", "add binary test.bin"]);

        let bin_v2 = b"CtrlGitBinaryData\x00\x09\x02\x03\x04";
        fs::write(repo.join("test.bin"), bin_v2).expect("modify test.bin");

        let mut d = Driver::open(&repo);
        d.run_until("unstaged test.bin is visible", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "test.bin"))
        });

        d.click_label("test.bin");
        d.run_until("diff of test.bin is loaded", |app| {
            app.inspector_state
                .selected_file
                .as_ref()
                .is_some_and(|f| f.path == "test.bin")
                && app.inspector_state.diff_content.is_some()
        });
        d.settle();
        d.run_until("the hex diff is read", |app| {
            !app.hex_diff_state.is_loading()
        });
        d.settle();
        // Verify that the useless static message is NOT shown
        assert!(!d.has("Binary file or no differences."));

        // Verify Hex Diff headers and elements
        assert!(d.has("OFFSET"), "expected OFFSET header in hex dump");
        assert!(
            d.has("ASCII / TEXT"),
            "expected ASCII / TEXT header in hex dump"
        );
        assert!(d.has("~1 Modified B"), "expected ~1 Modified B badge");

        // Verify Stage Binary button is present
        assert!(d.has("Stage Binary"), "expected Stage Binary button");

        // Stage the binary file
        d.click_label("Stage Binary");
        d.run_until("test.bin is staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.iter().any(|f| f.path == "test.bin"))
        });
        d.settle();

        // Now in staged: verify Unstage Binary button appears
        assert!(
            d.has("Unstage Binary"),
            "expected Unstage Binary button when staged"
        );

        // Toggle to Unified Diff mode
        d.click_label("Unified Diff");
        d.run_until("the staged hex diff is read", |app| {
            !app.hex_diff_state.is_loading()
        });
        d.settle();
        assert!(d.has("[DIFF]"), "expected [DIFF] title in unified hex view");

        // Switch back to text diff mode using the Code toggle button
        d.click_label("Switch to Text Diff");
        d.settle();
        let shown = d
            .app
            .inspector_state
            .diff_content
            .clone()
            .unwrap_or_default();
        assert!(!d.app.is_hex_diff_active(&shown, "test.bin"));

        // Switch back to hex diff mode
        d.click_label("Switch to Hex Diff");
        d.settle();
        // Both versions are read again on a thread.
        d.run_until("the hex diff is read", |app| {
            !app.hex_diff_state.is_loading()
        });
        d.settle();
        assert!(!d.has("Binary file or no differences."));
        assert!(d.has("OFFSET"));

        // Unstage binary file
        d.click_label("Unstage Binary");
        d.run_until("test.bin is unstaged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "test.bin"))
        });
        d.settle();
        assert!(
            d.has("Stage Binary"),
            "expected Stage Binary button back when unstaged"
        );
    });
}

#[test]
fn e2e_assume_unchanged_and_skip_worktree() {
    run_isolated("e2e_assume_unchanged_and_skip_worktree", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        fs::write(repo.join("tracked.txt"), "hello world\n").expect("write tracked.txt");
        git(&repo, &["add", "tracked.txt"]);
        git(&repo, &["commit", "-qm", "initial commit"]);

        // Uncommitted file so driver.open succeeds with repo.changes > 0
        fs::write(repo.join("dummy.txt"), "dummy unstaged\n").expect("write dummy.txt");

        let repo_str = repo.to_string_lossy().to_string();

        // 1. Mark file as assume-unchanged via ops
        ctrlgit_core::ops::set_assume_unchanged(&repo_str, &["tracked.txt".to_string()], true)
            .expect("set assume-unchanged");

        let mut d = Driver::open(&repo);
        d.run_until("assume-unchanged is tracked in repo_state", |app| {
            app.repo_state.as_ref().is_some_and(|r| {
                r.working
                    .assume_unchanged
                    .contains(&"tracked.txt".to_string())
            })
        });
        d.settle();

        // Check section heading and badge
        assert!(
            d.has("▼ Locally Ignored Files (1)"),
            "expected Locally Ignored Files section heading"
        );
        assert!(d.has("assumed"), "expected 'assumed' badge");
        assert!(d.has("tracked.txt"), "expected 'tracked.txt' in list");

        // 2. Open Command Palette and run ManageLocallyIgnored
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::ManageLocallyIgnored,
        );
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::LocallyIgnoredFiles { .. })
        ));
        assert!(d.has("Locally Ignored Files (update-index)"));
        assert!(d.has("[ASSUMED]"));

        // Close modal
        d.click_label("Close");
        d.settle();
        assert!(d.app.prompt_modal.is_none());

        // 3. Switch to skip-worktree
        ctrlgit_core::ops::set_assume_unchanged(&repo_str, &["tracked.txt".to_string()], false)
            .expect("clear assume-unchanged");
        ctrlgit_core::ops::set_skip_worktree(&repo_str, &["tracked.txt".to_string()], true)
            .expect("set skip-worktree");

        d.app.refresh_state();
        d.run_until("skip-worktree is tracked in repo_state", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.skip_worktree.contains(&"tracked.txt".to_string()))
        });
        d.settle();

        assert!(d.has("skipped"), "expected 'skipped' badge");

        // 4. Clear skip-worktree via Command Palette
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::ClearSkipWorktree,
        );
        d.run_until("skip-worktree cleared in repo_state", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.skip_worktree.is_empty())
        });
        d.settle();
        assert!(!d.has("skipped"));
    });
}

#[test]
fn e2e_submodule_add_deinit_and_sync() {
    run_isolated("e2e_submodule_add_deinit_and_sync", |area| {
        let parent = area.join("parent");
        let child = area.join("child");
        fs::create_dir_all(&parent).expect("create parent");
        fs::create_dir_all(&child).expect("create child");

        // Child repo setup
        git(&child, &["init", "-q", "-b", "main"]);
        git(&child, &["config", "user.name", "CtrlGit Submodule E2E"]);
        git(&child, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&child, &["config", "core.autocrlf", "false"]);
        fs::write(child.join("lib.txt"), "submodule library content\n").unwrap();
        git(&child, &["add", "lib.txt"]);
        git(&child, &["commit", "-qm", "child initial"]);

        // Parent repo setup
        git(&parent, &["init", "-q", "-b", "main"]);
        git(&parent, &["config", "user.name", "CtrlGit Submodule E2E"]);
        git(&parent, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&parent, &["config", "core.autocrlf", "false"]);
        git(&parent, &["config", "protocol.file.allow", "always"]);
        fs::write(parent.join("README.md"), "# Parent Repo\n").unwrap();
        git(&parent, &["add", "README.md"]);
        git(&parent, &["commit", "-qm", "parent initial"]);

        // Make an uncommitted change so Driver::open succeeds
        fs::write(parent.join("working.txt"), "working changes\n").unwrap();

        let mut d = Driver::open(&parent);
        d.settle();

        // 1. Verify SUBMODULES section is visible even when empty
        assert!(d.has("SUBMODULES"), "expected SUBMODULES header");
        assert!(d.has("  (No submodules)"), "expected empty placeholder");

        // 2. Open Add Submodule modal via PaletteCommand
        d.app
            .execute_palette_command(crate::modals::command_palette::PaletteCommand::AddSubmodule);
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::AddSubmodule { .. })
        ));
        assert!(
            d.has("Add Submodule"),
            "expected Add Submodule dialog title"
        );

        // Close modal
        d.click_label("Cancel");
        d.settle();
        assert!(d.app.prompt_modal.is_none());

        // 3. Add submodule via core ops
        let parent_str = parent.to_string_lossy().to_string();
        let child_str = child.to_string_lossy().to_string();
        ctrlgit_core::ops::add_submodule(&parent_str, &child_str, "deps/child", Some("main"))
            .expect("add submodule");

        // Refresh app state
        d.app.refresh_state();
        d.run_until("submodule appears in repo_state", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.submodules.iter().any(|s| s.path == "deps/child"))
        });
        d.settle();

        assert!(d.has("SUBMODULES"), "expected SUBMODULES header");
        assert!(d.has("child"), "expected child submodule in list");
        assert!(d.has("Sync all"), "expected Sync all quick button");
        assert!(d.has("Update all"), "expected Update all quick button");

        // 4. Open Deinit Submodule modal
        d.app.prompt_modal = Some(PromptModal::DeinitSubmoduleConfirm {
            path: "deps/child".to_string(),
            force: false,
        });
        d.settle();
        assert!(
            d.has("Deinitialize Submodule"),
            "expected Deinitialize Submodule modal title"
        );
        assert!(d.has("Force (--force - discard uncommitted changes in submodule)"));

        // Close deinit modal
        d.click_label("Cancel");
        d.settle();
        assert!(d.app.prompt_modal.is_none());

        // 5. Run SyncAllSubmodules palette command
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::SyncAllSubmodules,
        );
        d.settle();

        // 6. Run UpdateAllSubmodules palette command
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::UpdateAllSubmodules,
        );
        d.settle();
    });
}

#[test]
fn e2e_reflog_explorer() {
    run_isolated("e2e_reflog_explorer", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit Reflog E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        // Commit 1
        fs::write(repo.join("file1.txt"), "first line\n").unwrap();
        git(&repo, &["add", "file1.txt"]);
        git(&repo, &["commit", "-qm", "initial commit"]);

        // Commit 2
        fs::write(repo.join("file2.txt"), "second line\n").unwrap();
        git(&repo, &["add", "file2.txt"]);
        git(&repo, &["commit", "-qm", "second commit"]);

        // Checkout a new branch
        git(&repo, &["checkout", "-q", "-b", "feature"]);
        fs::write(repo.join("feature.txt"), "feature data\n").unwrap();
        git(&repo, &["add", "feature.txt"]);
        git(&repo, &["commit", "-qm", "feature commit"]);

        // Working change so Driver::open succeeds
        fs::write(repo.join("working.txt"), "uncommitted\n").unwrap();

        let mut d = Driver::open(&repo);
        d.settle();

        // 1. Verify Reflog tab exists in primary tabs
        assert!(d.has("Reflog"), "expected Reflog primary tab");

        // 2. Click Reflog tab
        d.click_label("Reflog");
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Reflog);

        // Verify Reflog Explorer UI elements
        assert!(d.has("Reflog Explorer"), "expected Reflog Explorer header");
        assert!(d.has("Ref:"), "expected Ref: label");
        assert!(d.has("Filter:"), "expected Filter: label");
        assert!(d.has("HEAD@{0}"), "expected HEAD selector");
        assert!(d.has("feature commit"), "expected feature commit message");
        assert!(d.has("commit"), "expected commit action badge");

        // 3. Open Command Palette and switch to Graph
        d.app
            .execute_palette_command(crate::modals::command_palette::PaletteCommand::FindInGraph);
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Graph);

        // 4. Open Reflog via Command Palette
        d.app
            .execute_palette_command(crate::modals::command_palette::PaletteCommand::OpenReflog);
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Reflog);

        // 5. Test filter box
        d.app.reflog_state.filter = "initial".to_string();
        d.settle();
        assert!(
            d.has("initial commit"),
            "expected initial commit under filter"
        );
        assert!(
            !d.has("feature commit"),
            "feature commit should be filtered out"
        );

        // Clear filter
        d.click_label("Clear filter");
        d.settle();
        assert!(
            d.has("feature commit"),
            "feature commit should be visible again"
        );

        // 6. Test row selection loading commit into Inspector
        d.click_label("feature commit");
        d.run_until("the commit details", |app| app.commit_detail.is_some());
        d.settle();
        assert_eq!(d.app.selected_hashes.len(), 1);

        // 7. View in Graph
        d.app
            .execute_palette_command(crate::modals::command_palette::PaletteCommand::FindInGraph);
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Graph);
    });
}

#[test]
fn e2e_export_import_patch_and_archive() {
    run_isolated("e2e_export_import_patch_and_archive", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit Patch E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        // Commit 1
        fs::write(repo.join("file1.txt"), "hello world\n").unwrap();
        git(&repo, &["add", "file1.txt"]);
        git(&repo, &["commit", "-qm", "initial commit"]);

        // Commit 2
        fs::write(repo.join("file2.txt"), "awesome feature\n").unwrap();
        git(&repo, &["add", "file2.txt"]);
        git(&repo, &["commit", "-qm", "add file2 feature"]);

        // Working change so Driver::open succeeds
        fs::write(repo.join("uncommitted.txt"), "work in progress\n").unwrap();

        let mut d = Driver::open(&repo);
        d.settle();

        // 1. Test Export Commit as Patch modal
        d.app
            .open_export_commit_patch_prompt("HEAD", "add file2 feature");
        d.settle();
        assert!(d.has("Export Patch"), "expected Export Patch modal");
        assert!(d.has("add file2 feature"), "expected target description");

        // Set target output path and click Export Patch
        let target_patch = area.join("exported_feature.patch");
        if let Some(crate::app::PromptModal::ExportPatch {
            ref mut output_path,
            ..
        }) = d.app.prompt_modal
        {
            *output_path = target_patch.to_string_lossy().to_string();
        }
        d.settle();
        d.click_label("Export Patch");
        // git creates the file before writing it: wait for the job, not for the file.
        d.run_until("the patch is written", |app| {
            app.local_jobs_pending == 0 && target_patch.exists()
        });
        d.settle();
        assert!(
            target_patch.exists(),
            "target patch file must have been created on disk"
        );
        let patch_text = fs::read_to_string(&target_patch).unwrap();
        assert!(patch_text.contains("Subject: [PATCH] add file2 feature"));
        assert!(patch_text.contains("awesome feature"));

        // 2. Test Export Archive modal
        d.app.open_export_archive_prompt("HEAD");
        d.settle();
        assert!(d.has("Export Archive"), "expected Export Archive modal");
        assert!(
            d.has("Archive Format:"),
            "expected Archive Format radio group"
        );

        let target_archive = area.join("repo_archive.zip");
        if let Some(crate::app::PromptModal::ExportArchive {
            ref mut output_path,
            ..
        }) = d.app.prompt_modal
        {
            *output_path = target_archive.to_string_lossy().to_string();
        }
        d.settle();
        d.click_label("Export Archive");
        d.run_until("the archive is written", |app| {
            app.local_jobs_pending == 0 && target_archive.exists()
        });
        d.settle();
        assert!(
            target_archive.exists(),
            "target archive must have been created on disk"
        );
        assert!(
            fs::metadata(&target_archive).unwrap().len() > 0,
            "archive must not be empty"
        );

        // 3. Test Apply Patch modal
        // Reset to commit 1 so commit 2 / file2 is gone
        git(&repo, &["reset", "--hard", "HEAD~1"]);
        assert!(
            !repo.join("file2.txt").exists(),
            "file2 should be gone after hard reset"
        );

        d.app.open_apply_patch_prompt();
        d.settle();
        assert!(d.has("Apply Patch from File"), "expected Apply Patch modal");
        assert!(
            d.has("Application Mode:"),
            "expected Application Mode section"
        );

        // Set patch path and switch to Apply as Commit (git am)
        if let Some(crate::app::PromptModal::ApplyPatch {
            ref mut patch_path,
            ref mut as_commit,
            ..
        }) = d.app.prompt_modal
        {
            *patch_path = target_patch.to_string_lossy().to_string();
            *as_commit = true;
        }
        d.settle();

        // Test cleanliness check button
        d.click_label("Test Patch Cleanliness (apply --check)");
        d.settle();
        assert!(
            d.has("✓ Patch applies cleanly without conflicts."),
            "cleanliness check should succeed"
        );

        // Click Apply Patch
        d.click_label("Apply Patch");
        d.run_until("patch to be applied", |app| {
            !app.git_action_running() && !app.is_refreshing && repo.join("file2.txt").exists()
        });
        d.settle();

        // Verify git am restored file2.txt
        assert!(
            repo.join("file2.txt").exists(),
            "file2 must be restored by patch apply"
        );
        assert_eq!(
            fs::read_to_string(repo.join("file2.txt")).unwrap(),
            "awesome feature\n"
        );
    });
}

#[test]
fn e2e_forge_pull_requests_listing_and_checkout() {
    run_isolated("e2e_forge_pull_requests_listing_and_checkout", |area| {
        let repo = area.join("repo");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-b", "main"]);
        git(&repo, &["config", "user.name", "Tester"]);
        git(&repo, &["config", "user.email", "test@example.com"]);

        fs::write(repo.join("file1.txt"), "hello world\n").unwrap();
        git(&repo, &["add", "file1.txt"]);
        git(&repo, &["commit", "-qm", "initial commit"]);

        fs::write(repo.join("uncommitted.txt"), "work in progress\n").unwrap();

        let mut d = Driver::open(&repo);
        d.settle();

        // Populate mock pull requests and forge provider
        d.app.sidebar_state.forge_provider = ctrlgit_core::ForgeProvider::GitHub;
        d.app.sidebar_state.pull_requests_loading = false;
        d.app.sidebar_state.pull_requests_error = None;
        d.app.sidebar_state.pull_requests = vec![
            ctrlgit_core::PullRequestItem {
                number: 42,
                title: "Add awesome feature".to_string(),
                head_ref: "feature/awesome".to_string(),
                base_ref: "main".to_string(),
                author: "alice".to_string(),
                state: ctrlgit_core::PullRequestState::Open,
                url: "https://github.com/example/repo/pull/42".to_string(),
                updated_at: "2 hours ago".to_string(),
                is_draft: false,
            },
            ctrlgit_core::PullRequestItem {
                number: 101,
                title: "Fix nasty bug".to_string(),
                head_ref: "fix/bug-101".to_string(),
                base_ref: "main".to_string(),
                author: "bob".to_string(),
                state: ctrlgit_core::PullRequestState::Merged,
                url: "https://github.com/example/repo/pull/101".to_string(),
                updated_at: "yesterday".to_string(),
                is_draft: false,
            },
        ];

        // 1. Sidebar section rendering (default filter is 'open', so only #42 is visible initially)
        d.app.sidebar_state.pull_requests_open = true;
        d.settle();
        assert!(
            d.has("PULL REQUESTS"),
            "expected PULL REQUESTS sidebar section header"
        );
        assert!(
            d.has("#42: Add awesome feature"),
            "expected PR #42 in sidebar"
        );

        // Switch to 'all' state filter: both #42 and merged #101 become visible
        d.app.sidebar_state.pull_requests_filter_state = Some("all".to_string());
        d.settle();
        assert!(
            d.has("#42: Add awesome feature"),
            "expected PR #42 in sidebar"
        );
        assert!(d.has("#101: Fix nasty bug"), "expected PR #101 in sidebar");

        // 2. Open Pull Requests modal via command palette
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::CheckoutPullRequest,
        );
        d.settle();
        assert!(
            d.has("GitHub Pull Requests"),
            "expected GitHub Pull Requests modal title"
        );
        assert!(d.has("#42"), "expected #42 badge in modal");
        assert!(d.has("Add awesome feature"), "expected PR title in modal");
        assert!(d.has("by alice"), "expected author alice in modal");
        assert!(
            d.has("feature/awesome -> main"),
            "expected ref flow in modal"
        );

        // 3. Test filtering inside modal
        if let Some(crate::app::PromptModal::PullRequests { ref mut filter, .. }) =
            d.app.prompt_modal
        {
            *filter = "awesome".to_string();
        }
        d.settle();
        assert!(
            d.has("Add awesome feature"),
            "matching PR should remain visible"
        );
        assert!(
            !d.has("Fix nasty bug"),
            "non-matching PR should be filtered out"
        );

        // 4. Test state filter chips
        if let Some(crate::app::PromptModal::PullRequests {
            ref mut filter,
            ref mut state_filter,
            ..
        }) = d.app.prompt_modal
        {
            filter.clear();
            *state_filter = "MERGED".to_string();
        }
        d.settle();
        assert!(d.has("Fix nasty bug"), "merged PR should be visible");
        assert!(
            !d.has("Add awesome feature"),
            "open PR should be hidden under MERGED filter"
        );

        // 5. Click Close button
        d.click_label("Close");
        d.settle();
        assert!(d.app.prompt_modal.is_none(), "modal should be closed");
    });
}

#[test]
fn e2e_apply_patch_conflict_shows_patch_operation_and_aborts_cleanly() {
    run_isolated(
        "e2e_apply_patch_conflict_shows_patch_operation_and_aborts_cleanly",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit Patch E2E"]);
            git(
                &repo,
                &["config", "user.email", "patch-e2e@example.invalid"],
            );
            git(&repo, &["config", "commit.gpgsign", "false"]);

            fs::write(
                repo.join("file1.txt"),
                "original line
",
            )
            .unwrap();
            git(&repo, &["add", "file1.txt"]);
            git(&repo, &["commit", "-qm", "initial commit"]);

            fs::write(
                repo.join("file1.txt"),
                "feature line
",
            )
            .unwrap();
            git(&repo, &["commit", "-qam", "feature patch"]);

            let patch_text = Command::new("git")
                .args(["format-patch", "-1", "HEAD", "--stdout"])
                .current_dir(&repo)
                .output()
                .unwrap()
                .stdout;
            let patch_path_str = area.join("test.patch").to_string_lossy().to_string();
            fs::write(&patch_path_str, patch_text).unwrap();

            // Reset to initial commit and introduce conflict
            git(&repo, &["reset", "--hard", "HEAD~1"]);
            fs::write(
                repo.join("file1.txt"),
                "conflicting line
",
            )
            .unwrap();
            git(&repo, &["commit", "-qam", "conflict on main"]);

            // Apply patch via git am --3way to produce conflict state
            let am = Command::new("git")
                .args(["am", "--3way", &patch_path_str])
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(!am.status.success(), "git am stops at conflict");
            let repo = canonical_path(&repo).expect("canonicalize");

            // Open UI
            let mut d = Driver::open(&repo);
            d.run_until("the am patch operation to be detected", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.operation.as_deref() == Some("am") && r.operation_detail.is_some()
                })
            });
            d.settle();

            // Verify operation is am
            assert_eq!(
                d.app.repo_state.as_ref().and_then(|r| r.operation.clone()),
                Some("am".to_string()),
                "repository operation should be am"
            );

            // Verify UI texts
            assert!(
                d.has("Patch Conflicts (am)"),
                "expected Patch Conflicts heading in inspector: {:?}",
                d.visible_labels()
            );
            assert!(d.has("Abort Patch"), "expected Abort Patch button");

            // Click Abort Patch button
            d.click_label("Abort Patch");
            d.settle();

            // Confirm modal opens
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::AbortOperationConfirm { ref operation }) if operation == "am"
            ));
            d.click_label("Abort patch");
            d.run_until("the am patch operation to abort", |app| {
                !app.git_action_running()
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            d.settle();

            // Verify am is aborted and repository is clean
            assert_eq!(
                d.app.repo_state.as_ref().and_then(|r| r.operation.clone()),
                None,
                "operation must be None after aborting patch"
            );
            assert!(
                !repo.join(".git/rebase-apply").exists(),
                ".git/rebase-apply must be removed"
            );
        },
    );
}

#[test]
fn e2e_instant_squash_and_autosquash() {
    run_isolated("e2e_instant_squash_and_autosquash", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Squash E2E"]);
        git(
            &repo,
            &["config", "user.email", "squash-e2e@example.invalid"],
        );
        git(&repo, &["config", "commit.gpgsign", "false"]);

        fs::write(repo.join("file1.txt"), "line 1\n").unwrap();
        git(&repo, &["add", "file1.txt"]);
        git(&repo, &["commit", "-m", "feat: initial commit"]);

        fs::write(repo.join("file2.txt"), "line 2\n").unwrap();
        git(&repo, &["add", "file2.txt"]);
        git(&repo, &["commit", "-m", "feat: base feature"]);

        fs::write(repo.join("file3.txt"), "line 3\n").unwrap();
        git(&repo, &["add", "file3.txt"]);
        git(&repo, &["commit", "-m", "feat: added secondary part"]);

        let log = Command::new("git")
            .args(["log", "--format=%H %s"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let log_str = String::from_utf8_lossy(&log.stdout);
        let lines: Vec<&str> = log_str.lines().collect();
        assert_eq!(lines.len(), 3);

        let hash_top = lines[0].split_whitespace().next().unwrap();
        let hash_mid = lines[1].split_whitespace().next().unwrap();

        // 1. Instant squash top into mid
        let repo_str = repo.to_str().unwrap();
        let outcome = ctrlgit_core::interactive_rebase::instant_squash_or_fixup(
            repo_str, hash_top, hash_mid, false,
        )
        .unwrap();
        assert_eq!(
            outcome,
            ctrlgit_core::interactive_rebase::RebaseOutcome::Finished
        );

        let log_after = Command::new("git")
            .args(["log", "--format=%s"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let log_after_str = String::from_utf8_lossy(&log_after.stdout);
        let subjects: Vec<&str> = log_after_str.lines().collect();
        assert_eq!(subjects.len(), 2);
        assert!(subjects[0].contains("base feature"));

        // 2. Create fixup commit
        fs::write(repo.join("file2.txt"), "line 2 modified\n").unwrap();
        git(&repo, &["add", "file2.txt"]);
        let new_head = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let new_head_str = String::from_utf8_lossy(&new_head.stdout).trim().to_string();

        let fixup_res = ctrlgit_core::ops::create_fixup_commit(repo_str, &new_head_str).unwrap();
        assert!(!fixup_res.contains("error"));

        let log_fixup = Command::new("git")
            .args(["log", "-n", "1", "--format=%s"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let log_fixup_str = String::from_utf8_lossy(&log_fixup.stdout);
        assert!(log_fixup_str.starts_with("fixup!"));
    });
}

#[test]
fn e2e_muted_branches_and_rerere_info() {
    run_isolated("e2e_muted_branches_and_rerere_info", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Mute Rerere E2E"]);
        git(
            &repo,
            &["config", "user.email", "mute-rerere-e2e@example.invalid"],
        );

        fs::write(repo.join("base.txt"), "base content\n").unwrap();
        git(&repo, &["add", "base.txt"]);
        git(&repo, &["commit", "-qm", "Base commit on main"]);

        git(&repo, &["checkout", "-qb", "feature-xyz"]);
        fs::write(repo.join("feat.txt"), "feat content\n").unwrap();
        git(&repo, &["add", "feat.txt"]);
        git(&repo, &["commit", "-qm", "Exclusive feature commit"]);

        git(&repo, &["checkout", "-q", "main"]);
        fs::write(repo.join("file1.txt"), "uncommitted work\n").unwrap();

        let repo_str = repo.to_str().unwrap();
        let rerere = ctrlgit_core::ops::get_rerere_info(repo_str);
        assert_eq!(rerere.cache_count, 0);

        ctrlgit_core::ops::rerere_set_enabled(repo_str, true).unwrap();
        let rerere_after = ctrlgit_core::ops::get_rerere_info(repo_str);
        assert!(rerere_after.enabled);

        git(&repo, &["tag", "v1.0.0"]);
        let mut d = Driver::open(&repo);
        assert!(
            d.app
                .repo_state
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .any(|r| r.subject == "Exclusive feature commit")
        );

        // 1. Mute the feature branch
        let ctx = d.ctx.clone();
        d.app
            .handle_branch_action(&ctx, BranchAction::ToggleMute("feature-xyz".to_string()));
        d.run_until("feature branch to be muted and state refreshed", |app| {
            !app.is_refreshing && app.muted_branches.contains("feature-xyz")
        });

        // Verify that the exclusive feature commit is no longer present in rows
        let rows = &d.app.repo_state.as_ref().unwrap().rows;
        assert!(
            !rows.iter().any(|r| r.subject == "Exclusive feature commit"),
            "muted branch commit must be hidden from graph rows"
        );
        assert!(
            rows.iter().any(|r| r.subject == "Base commit on main"),
            "main base commit must remain visible"
        );

        // Verify that muted branch chip is not in branches_by_hash
        assert!(
            !d.app
                .graph_state
                .branches_by_hash
                .values()
                .any(|branches| branches.iter().any(|b| b.name == "feature-xyz"))
        );

        // 2. Hide tags
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleHideTags);
        d.run_until("tags to be hidden", |app| {
            !app.is_refreshing && app.hide_tags
        });
        assert!(
            d.app.graph_state.tags_by_hash.is_empty(),
            "tags must be hidden in graph canvas"
        );

        // 3. Hide stashes
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleHideStashes);
        d.run_until("stashes to be hidden", |app| {
            !app.is_refreshing && app.hide_stashes
        });
        assert!(
            d.app.graph_state.stashes_by_hash.is_empty(),
            "stashes must be hidden in graph canvas"
        );

        // 4. Unmute all elements via banner
        d.click_label("👁 Show All (Unmute All)");
        d.run_until("all elements to be unmuted", |app| {
            !app.is_refreshing
                && app.muted_branches.is_empty()
                && !app.hide_tags
                && !app.hide_stashes
        });

        // Verify exclusive feature commit is back
        let rows_back = &d.app.repo_state.as_ref().unwrap().rows;
        assert!(
            rows_back
                .iter()
                .any(|r| r.subject == "Exclusive feature commit"),
            "unmuted branch commit must reappear in graph"
        );
        assert!(
            !d.app.graph_state.tags_by_hash.is_empty(),
            "tags must reappear in graph canvas"
        );

        // 5. Test ToggleMuteAllLocalBranches
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteAllLocalBranches);
        d.run_until("all local branches to be muted", |app| {
            !app.is_refreshing
                && app.muted_branches.contains("main")
                && app.muted_branches.contains("feature-xyz")
        });

        // Toggle again to unmute all local branches
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteAllLocalBranches);
        d.run_until("all local branches to be unmuted", |app| {
            !app.is_refreshing
                && !app.muted_branches.contains("main")
                && !app.muted_branches.contains("feature-xyz")
        });
    });
}

#[test]
fn e2e_individual_tag_and_stash_muting() {
    run_isolated("e2e_individual_tag_and_stash_muting", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Individual Mute E2E"]);
        git(
            &repo,
            &["config", "user.email", "ind-mute-e2e@example.invalid"],
        );

        fs::write(repo.join("file1.txt"), "first content\n").unwrap();
        git(&repo, &["add", "file1.txt"]);
        git(&repo, &["commit", "-qm", "First commit"]);
        git(&repo, &["tag", "v1.0.0"]);

        fs::write(repo.join("file2.txt"), "second content\n").unwrap();
        git(&repo, &["add", "file2.txt"]);
        git(&repo, &["commit", "-qm", "Second commit"]);
        git(&repo, &["tag", "v2.0.0"]);

        fs::write(repo.join("file1.txt"), "stash content\n").unwrap();
        git(&repo, &["stash", "push", "-qm", "my stash item"]);
        fs::write(repo.join("wip.txt"), "wip\n").unwrap();

        let mut d = Driver::open(&repo);
        let ctx = d.ctx.clone();

        // Check initial state: both tags and stash are present in graph_state
        assert!(
            d.app
                .graph_state
                .tags_by_hash
                .values()
                .any(|tags| tags.iter().any(|t| t.name == "v1.0.0"))
        );
        assert!(
            d.app
                .graph_state
                .tags_by_hash
                .values()
                .any(|tags| tags.iter().any(|t| t.name == "v2.0.0"))
        );
        assert!(
            !d.app.graph_state.stashes_by_hash.is_empty(),
            "stash must be present initially"
        );

        // 1. Mute only tag v1.0.0
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteTag("v1.0.0".to_string()));
        d.run_until("tag v1.0.0 to be muted", |app| {
            !app.is_refreshing && app.muted_tags.contains("v1.0.0")
        });

        // v1.0.0 must be gone from graph canvas, but v2.0.0 must remain!
        assert!(
            !d.app
                .graph_state
                .tags_by_hash
                .values()
                .any(|tags| tags.iter().any(|t| t.name == "v1.0.0")),
            "v1.0.0 must be hidden"
        );
        assert!(
            d.app
                .graph_state
                .tags_by_hash
                .values()
                .any(|tags| tags.iter().any(|t| t.name == "v2.0.0")),
            "v2.0.0 must remain visible"
        );

        // 2. Mute stash item
        let stash_hash = d.app.repo_state.as_ref().unwrap().stashes[0].hash.clone();
        d.app.handle_sidebar_action(
            &ctx,
            SidebarAction::ToggleMuteStash("stash@{0}".to_string()),
        );
        d.run_until("stash@{0} to be muted", |app| {
            !app.is_refreshing && app.muted_stashes.contains(&stash_hash)
        });

        // Stash must be gone from graph canvas
        assert!(
            d.app.graph_state.stashes_by_hash.is_empty(),
            "stash item must be hidden from graph canvas"
        );

        // 3. Unmute tag v1.0.0
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteTag("v1.0.0".to_string()));
        d.run_until("tag v1.0.0 to be unmuted", |app| {
            !app.is_refreshing && !app.muted_tags.contains("v1.0.0")
        });
        assert!(
            d.app
                .graph_state
                .tags_by_hash
                .values()
                .any(|tags| tags.iter().any(|t| t.name == "v1.0.0")),
            "v1.0.0 must reappear"
        );

        // 4. Click Show All (Unmute All) to restore stash
        d.click_label("👁 Show All (Unmute All)");
        d.run_until("all items to be unmuted", |app| {
            !app.is_refreshing && app.muted_stashes.is_empty() && app.muted_tags.is_empty()
        });
        assert!(
            !d.app.graph_state.stashes_by_hash.is_empty(),
            "stash must reappear after unmute all"
        );
    });
}

/// As with branches, after *Hide all* a single tag or stash can be shown again from its eye,
/// while the others, and tags made later, stay hidden.
#[test]
fn e2e_single_tags_and_stashes_show_again_after_hide_all() {
    run_isolated(
        "e2e_single_tags_and_stashes_show_again_after_hide_all",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "Hide All E2E"]);
            git(
                &repo,
                &["config", "user.email", "hide-all-e2e@example.invalid"],
            );
            fs::write(repo.join("file1.txt"), "first\n").unwrap();
            git(&repo, &["add", "file1.txt"]);
            git(&repo, &["commit", "-qm", "First commit"]);
            git(&repo, &["tag", "v1.0.0"]);
            // A commit only a tag leads to: shown again, its history is walked again too.
            git(&repo, &["checkout", "-qb", "gone"]);
            fs::write(repo.join("tagged.txt"), "tagged\n").unwrap();
            git(&repo, &["add", "tagged.txt"]);
            git(&repo, &["commit", "-qm", "Commit only a tag leads to"]);
            git(&repo, &["tag", "v-only"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["branch", "-qD", "gone"]);
            fs::write(repo.join("file1.txt"), "stash one\n").unwrap();
            git(&repo, &["stash", "push", "-qm", "stash one"]);
            fs::write(repo.join("file1.txt"), "stash two\n").unwrap();
            git(&repo, &["stash", "push", "-qm", "stash two"]);
            fs::write(repo.join("wip.txt"), "wip\n").unwrap();

            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();
            let tag_shown = |d: &Driver, name: &str| {
                d.app
                    .graph_state
                    .tags_by_hash
                    .values()
                    .any(|tags| tags.iter().any(|t| t.name == name))
            };
            let tagged_walked = |d: &Driver| {
                d.app
                    .repo_state
                    .as_ref()
                    .unwrap()
                    .rows
                    .iter()
                    .any(|r| r.subject == "Commit only a tag leads to")
            };
            assert!(tag_shown(&d, "v1.0.0") && tag_shown(&d, "v-only") && tagged_walked(&d));
            assert_eq!(d.app.graph_state.stashes_by_hash.len(), 2);

            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleHideTags);
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleHideStashes);
            d.run_until("tags and stashes hidden", |app| {
                !app.is_refreshing && app.hide_tags && app.hide_stashes
            });
            d.settle();
            assert!(
                d.app.graph_state.tags_by_hash.is_empty()
                    && d.app.graph_state.stashes_by_hash.is_empty()
            );
            assert!(
                !tagged_walked(&d),
                "with its tag hidden, nothing leads to the commit"
            );

            // One tag and one stash shown again, from their eyes.
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteTag("v-only".to_string()));
            d.run_until("v-only shown again", |app| {
                !app.is_refreshing && app.muted_tags.contains("v-only")
            });
            let stash_one = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .stashes
                .iter()
                .find(|s| s.message.contains("stash one"))
                .unwrap()
                .clone();
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::ToggleMuteStash(stash_one.r#ref.clone()),
            );
            d.run_until("stash one shown again", |app| {
                !app.is_refreshing && app.muted_stashes.contains(&stash_one.hash)
            });
            d.settle();
            assert!(
                d.app.hide_tags && d.app.hide_stashes,
                "the others stay hidden"
            );
            assert!(tag_shown(&d, "v-only") && !tag_shown(&d, "v1.0.0"));
            assert!(tagged_walked(&d), "the tag shown again is walked");
            let stashes: Vec<&String> = d.app.graph_state.stashes_by_hash.keys().collect();
            assert_eq!(stashes, [&stash_one.hash], "only the stash shown again");
            assert!(
                d.has("👁 Elements hidden in graph: all tags but 1, all stashes but 1"),
                "{:?}",
                d.visible_labels()
            );

            // A tag made later stays hidden, as all tags are.
            git(&repo, &["tag", "v3.0.0"]);
            d.app.refresh_state();
            d.run_until("v3.0.0 read", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.tags.iter().any(|t| t.name == "v3.0.0"))
            });
            d.settle();
            assert!(!tag_shown(&d, "v3.0.0") && tag_shown(&d, "v-only"));

            // Hidden again from its eye, then Show all brings back everything.
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteTag("v-only".to_string()));
            d.run_until("v-only hidden again", |app| {
                !app.is_refreshing && !app.muted_tags.contains("v-only")
            });
            assert!(!tag_shown(&d, "v-only"));
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleHideTags);
            d.run_until("all tags shown", |app| {
                !app.is_refreshing && !app.hide_tags && app.muted_tags.is_empty()
            });
            assert!(tag_shown(&d, "v1.0.0") && tag_shown(&d, "v-only") && tag_shown(&d, "v3.0.0"));
        },
    );
}

#[test]
fn e2e_ai_commit_assistant_config_and_actions() {
    run_isolated("e2e_ai_commit_assistant_config_and_actions", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);

        // 1. Verify the AI Assistant settings category exists
        d.key(Key::Comma, Modifiers::CTRL);
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Settings);

        d.click_label("AI Assistant");
        d.settle();
        assert!(
            d.has("AI Provider & Model"),
            "AI settings page must show provider header: {:?}",
            d.visible_labels()
        );
        assert!(d.has("Ollama (Local Offline)"), "must show Ollama option");
        assert!(d.has("OpenAI / Codex"), "must show OpenAI option");
        assert!(d.has("GitHub Copilot"), "must show Copilot option");
        assert!(d.has("Anthropic Claude"), "must show Claude option");
        assert!(d.has("Google Gemini"), "must show Gemini option");
        assert!(d.has("Custom Endpoint / BYOK"), "must show BYOK option");
        // The whole page in the window: what scrolled away is not drawn.
        let window = d.viewport;
        d.viewport.y = 2400.0;
        d.settle();
        let on_the_page = |d: &Driver, label: &str| d.texts.iter().any(|hit| hit.text == label);
        for label in [
            "Text Sent, at Most",
            "Wait for Each Request",
            "Diff Sent, at Most",
            "Wait for an Answer",
        ] {
            assert!(on_the_page(&d, label), "{label}");
        }

        // What a request is told shows only where a request goes: Ollama takes all of it, the
        // API of Anthropic no temperature, and a CLI none of that.
        d.click_label("Ollama (Local Offline)");
        d.settle();
        for label in ["API Endpoint URL", "Max Response Tokens", "Temperature"] {
            assert!(on_the_page(&d, label), "{label}");
        }
        d.app.config.ai.provider = ctrlgit_core::AiProvider::Claude;
        d.app.config.ai.api_key = "sk-test".into();
        d.settle();
        assert!(on_the_page(&d, "Max Response Tokens") && !on_the_page(&d, "Temperature"));
        d.app.config.ai.api_key = String::new();
        d.app.config.ai.provider = ctrlgit_core::AiProvider::Copilot;
        d.settle();
        for label in ["API Endpoint URL", "Max Response Tokens", "Temperature"] {
            assert!(!on_the_page(&d, label), "{label}");
        }
        d.app.config.ai.provider = ctrlgit_core::AiProvider::Ollama;
        d.viewport = window;
        d.settle();

        // 2. Select Claude provider
        d.click_label("Anthropic Claude");
        d.settle();
        assert_eq!(d.app.config.ai.provider, ctrlgit_core::AiProvider::Claude);
        assert_eq!(d.app.config.ai.model, "claude-haiku-5-5");
        assert_eq!(d.app.config.ai.endpoint, "https://api.anthropic.com/v1");

        // 3. Return to graph and verify Inspector button
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Graph);

        // Stage a file change
        fs::write(
            repo.join("ai_feature.txt"),
            "new content for AI commit message\n",
        )
        .unwrap();
        git(&repo, &["add", "ai_feature.txt"]);
        d.app.refresh_state();
        d.settle();

        // Verify Inspector button ✨ AI Generate
        assert!(
            d.has("✨ AI Generate"),
            "WIP commit box must show ✨ AI Generate button: {:?}",
            d.visible_labels()
        );

        // Test prompt formatting & message splitting
        let staged_diff = "diff --git a/ai_feature.txt b/ai_feature.txt\n+new content\n";
        let (sys, user) =
            ctrlgit_core::ai::build_commit_prompt(d.app.config.ai.prompt_style, staged_diff);
        assert!(sys.contains("Conventional Commits"));
        assert!(user.contains("ai_feature.txt"));

        // Simulate incoming response on channel
        let mock_summary = "feat(ai): integrate multi-provider AI commit assistant";
        let mock_desc = "- Support Ollama, OpenAI, Claude, Gemini, BYOK\n- Add Settings menu";
        d.app
            .ai_commit_tx
            .send((
                d.app.repo_root.clone(),
                Ok((mock_summary.to_string(), mock_desc.to_string())),
            ))
            .unwrap();
        d.settle();

        assert_eq!(d.app.inspector_state.commit_message, mock_summary);
        assert_eq!(d.app.inspector_state.commit_description, mock_desc);
        assert!(!d.app.ai_generating);
    });
}

#[test]
fn e2e_multi_repo_tabs_switching_and_management() {
    run_isolated("e2e_multi_repo_tabs_switching_and_management", |area| {
        let repo1 = fixture_repo(area);
        let mut d = Driver::open(&repo1);
        d.settle();

        // 1. Initial state: exactly 1 tab open for repo1
        assert_eq!(d.app.open_repo_tabs.len(), 1);
        let repo1_canonical = canonical_path(&repo1)
            .unwrap()
            .to_string_lossy()
            .to_string();
        assert_eq!(d.app.open_repo_tabs[0], repo1_canonical);
        assert_eq!(d.app.repo_root, repo1_canonical);

        // 2. Create second repository repo2
        let repo2 = area.join("second_repo");
        fs::create_dir_all(&repo2).unwrap();
        git(&repo2, &["init", "-b", "main"]);
        git(&repo2, &["config", "user.name", "Test User"]);
        git(&repo2, &["config", "user.email", "test@example.com"]);
        fs::write(repo2.join("second.txt"), "hello repo 2\n").unwrap();
        git(&repo2, &["add", "second.txt"]);
        git(&repo2, &["commit", "-m", "second repo initial commit"]);

        let repo2_canonical = canonical_path(&repo2)
            .unwrap()
            .to_string_lossy()
            .to_string();

        // 3. Open second repository
        d.app.open_repository_now(repo2_canonical.clone());
        d.settle();

        // Both tabs should now be open!
        assert_eq!(d.app.open_repo_tabs.len(), 2);
        assert_eq!(d.app.open_repo_tabs[0], repo1_canonical);
        assert_eq!(d.app.open_repo_tabs[1], repo2_canonical);
        assert_eq!(d.app.repo_root, repo2_canonical);

        // 4. Test cycling to next tab (Ctrl+Tab)
        d.app.next_repo_tab();
        d.settle();
        assert_eq!(d.app.repo_root, repo1_canonical);

        // 5. Test cycling to prev tab (Ctrl+Shift+Tab)
        d.app.prev_repo_tab();
        d.settle();
        assert_eq!(d.app.repo_root, repo2_canonical);

        // 6. Test Command Palette tabs commands
        d.app.execute_palette_command(PaletteCommand::NextRepoTab);
        d.settle();
        assert_eq!(d.app.repo_root, repo1_canonical);

        d.app.execute_palette_command(PaletteCommand::PrevRepoTab);
        d.settle();
        assert_eq!(d.app.repo_root, repo2_canonical);

        // 7. Test closing active tab
        d.app.execute_palette_command(PaletteCommand::CloseRepoTab);
        d.settle();
        assert_eq!(d.app.open_repo_tabs.len(), 1);
        assert_eq!(d.app.open_repo_tabs[0], repo1_canonical);
        assert_eq!(d.app.repo_root, repo1_canonical);
    });
}

#[test]
fn e2e_selective_stash_stashes_only_selected_files_in_flat_and_tree_modes() {
    run_isolated(
        "e2e_selective_stash_stashes_only_selected_files_in_flat_and_tree_modes",
        |area| {
            let repo = fixture_repo(area);
            for i in 1..=5 {
                fs::write(repo.join(format!("f{i}.txt")), format!("initial {i}\n")).unwrap();
            }
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "five files"]);
            for i in 1..=5 {
                fs::write(repo.join(format!("f{i}.txt")), format!("modified {i}\n")).unwrap();
            }

            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("five modified files in working tree", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.len() >= 5)
            });
            d.settle();

            // Select 3 out of 5 files (f1.txt, f2.txt, f3.txt)
            d.app.inspector_state.selected_files.clear();
            for p in ["f1.txt", "f2.txt", "f3.txt"] {
                d.app.inspector_state.selected_files.insert(p.to_string());
            }
            d.settle();

            // Right-click f1.txt and verify selective stash + editor + folder actions appear
            d.context_click_label("f1.txt");
            assert!(
                d.has("Stash 3 Selected Files..."),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Quick Stash 3 Selected Files"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("Open in Editor"), "{:?}", d.visible_labels());
            assert!(d.has("Open in Folder"), "{:?}", d.visible_labels());

            // Click Quick Stash 3 Selected Files
            d.click_label("Quick Stash 3 Selected Files");
            d.run_until("only 2 files remain modified", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    let wt = &r.working;
                    !wt.unstaged
                        .iter()
                        .any(|f| ["f1.txt", "f2.txt", "f3.txt"].contains(&f.path.as_str()))
                        && wt.unstaged.iter().any(|f| f.path == "f4.txt")
                        && wt.unstaged.iter().any(|f| f.path == "f5.txt")
                })
            });
            d.settle();

            // Now test Stash File... modal on f4.txt alone
            d.app.inspector_state.selected_files.clear();
            d.app
                .inspector_state
                .selected_files
                .insert("f4.txt".to_string());
            d.settle();
            d.context_click_label("f4.txt");
            assert!(d.has("Stash File..."), "{:?}", d.visible_labels());
            d.click_label("Stash File...");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::StashSave { paths: Some(ref p), .. }) if p == &vec!["f4.txt".to_string()]
            ));
            d.type_text("selective f4 stash");
            d.click_label("Save Stash");
            d.run_until("f4.txt is stashed and f5.txt remains", |app| {
                app.prompt_modal.is_none()
                    && app.repo_state.as_ref().is_some_and(|r| {
                        let wt = &r.working;
                        !wt.unstaged.iter().any(|f| f.path == "f4.txt")
                            && wt.unstaged.iter().any(|f| f.path == "f5.txt")
                    })
            });
            let stashes = git_stdout(&repo, &["stash", "list"]);
            assert!(
                stashes.contains("selective f4 stash"),
                "stash list: {stashes}"
            );
        },
    );
}

/// Shift+click selects a run of files in the flat Staged list as it does in the Unstaged one,
/// and the run goes to the list it was picked in.
#[test]
fn e2e_shift_click_selects_a_run_in_the_flat_staged_and_unstaged_lists() {
    run_isolated(
        "e2e_shift_click_selects_a_run_in_the_flat_staged_and_unstaged_lists",
        |area| {
            let repo = fixture_repo(area);
            for i in 1..=4 {
                fs::write(repo.join(format!("s{i}.txt")), format!("staged {i}\n")).unwrap();
                fs::write(repo.join(format!("u{i}.txt")), format!("unstaged {i}\n")).unwrap();
            }
            git(&repo, &["add", "s1.txt", "s2.txt", "s3.txt", "s4.txt"]);

            let config = CtrlGitConfig {
                files_tree_view: false,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.click_label("Changes");
            d.run_until("four staged and four untracked files", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.len() == 4 && r.working.unstaged.len() >= 4)
            });
            d.settle();
            assert!(!d.app.inspector_state.tree_mode, "the flat lists");

            let sorted = |set: &std::collections::HashSet<String>| {
                let mut v: Vec<String> = set.iter().cloned().collect();
                v.sort();
                v
            };

            d.click(d.target("s1.txt").expect("s1.txt row"));
            d.shift_click(d.target("s3.txt").expect("s3.txt row"));
            assert_eq!(
                sorted(&d.app.inspector_state.selected_staged_files),
                ["s1.txt", "s2.txt", "s3.txt"]
            );
            assert!(d.app.inspector_state.selected_files.is_empty());

            d.click(d.target("u2.txt").expect("u2.txt row"));
            d.shift_click(d.target("u4.txt").expect("u4.txt row"));
            assert_eq!(
                sorted(&d.app.inspector_state.selected_files),
                ["u2.txt", "u3.txt", "u4.txt"]
            );
            assert!(d.app.inspector_state.selected_staged_files.is_empty());
        },
    );
}

#[test]
fn e2e_file_view_and_compare_view_built_in_editor_and_context_menus() {
    run_isolated(
        "e2e_file_view_and_compare_view_built_in_editor_and_context_menus",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            // 1. Open File View on a.txt and toggle built-in editor
            d.app.open_editor_file("a.txt".into());
            d.settle();
            assert_eq!(d.app.editor_file_path.as_deref(), Some("a.txt"));
            assert!(!d.app.editor_edit_mode);
            assert!(
                d.has("Edit File (Ctrl+S saves)"),
                "{:?}",
                d.visible_labels()
            );

            d.click_label("Edit File (Ctrl+S saves)");
            assert!(d.app.editor_edit_mode);
            assert!(d.has("Editing"), "{:?}", d.visible_labels());

            // Modify content in built-in editor and save via toolbar button
            if let Some(ed) = d.app.editors.get_mut("a.txt") {
                ed.text = "edited from file view\n".to_string();
            }
            d.settle();
            assert!(d.has("Save (Ctrl+S)"), "{:?}", d.visible_labels());
            d.click_label("Save (Ctrl+S)");
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "edited from file view\n"
            );

            // 2. Open Compare View and use right-click "Edit File": it edits in the tab itself
            open_compare(&mut d);
            d.context_click_label("a.txt");
            assert!(d.has("Edit File"), "{:?}", d.visible_labels());
            assert!(d.has("Open in Folder"), "{:?}", d.visible_labels());
            assert!(d.has("Filter Graph by 'a.txt'"), "{:?}", d.visible_labels());

            d.click_label("Edit File");
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Compare);
            assert_eq!(d.app.compare_editing.as_deref(), Some("a.txt"));
            assert_eq!(
                d.app.editors.get("a.txt").map(|e| e.text.as_str()),
                Some("edited from file view\n")
            );
        },
    );
}

/// A keychain in memory for the isolated app (`ctrlgit_core::secrets::use_keychain`): tests never
/// reach the system's. `broken` fails every call, as a locked or missing Secret Service.
#[derive(Clone, Default)]
struct FakeKeychain {
    entries: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, String>>>,
    broken: bool,
}

impl FakeKeychain {
    fn get(&self, account: &str) -> Option<String> {
        self.entries.lock().unwrap().get(account).cloned()
    }
}

impl ctrlgit_core::credential_cache::Keychain for FakeKeychain {
    fn read(&self, account: &str) -> Result<Option<String>, String> {
        if self.broken {
            return Err("locked".into());
        }
        Ok(self.get(account))
    }
    fn write(&self, account: &str, secret: &str) -> Result<(), String> {
        if self.broken {
            return Err("locked".into());
        }
        self.entries
            .lock()
            .unwrap()
            .insert(account.into(), secret.into());
        Ok(())
    }
    fn delete(&self, account: &str) -> Result<(), String> {
        if self.broken {
            return Err("locked".into());
        }
        self.entries.lock().unwrap().remove(account);
        Ok(())
    }
}

fn config_file() -> String {
    fs::read_to_string(ctrlgit_core::config::get_config_path()).unwrap_or_default()
}

#[test]
fn e2e_settings_cloud_and_forge_integrations() {
    run_isolated("e2e_settings_cloud_and_forge_integrations", |area| {
        let repo = fixture_repo(area);
        let keychain = FakeKeychain::default();
        ctrlgit_core::secrets::use_keychain(Box::new(keychain.clone()));

        // A config.json of an older version, with its token and key in plain text: they move
        // to the keychain and leave the file.
        let config_path = ctrlgit_core::config::get_config_path();
        fs::create_dir_all(config_path.parent().unwrap()).unwrap();
        fs::write(
            &config_path,
            r#"{
                "ctrlgit.configVersion": 3,
                "ctrlgit.ai": { "provider": "OpenAi", "model": "gpt-4o", "endpoint": "https://api.openai.com/v1",
                    "api_key": "sk-old-plain", "prompt_style": "Standard", "max_tokens": 300, "temperature": 0.2 },
                "ctrlgit.integrations": { "github": { "host": "github.com", "token": "gh-old-plain" } }
            }"#,
        )
        .unwrap();
        let migrated = ctrlgit_core::config::load_config();
        ctrlgit_core::secrets::flush(Duration::from_secs(10));
        assert_eq!(
            keychain.get("forge:github.com").as_deref(),
            Some("gh-old-plain")
        );
        assert_eq!(keychain.get("ai:openai").as_deref(), Some("sk-old-plain"));
        let file = config_file();
        assert!(
            !file.contains("gh-old-plain") && !file.contains("sk-old-plain"),
            "{file}"
        );
        assert_eq!(migrated.integrations.github.token, "gh-old-plain");
        assert_eq!(migrated.ai.effective_api_key(), "sk-old-plain");

        let mut d = Driver::open_with_config(&repo, migrated);

        // Open settings modal and navigate to Cloud & Forge Integrations
        d.app.active_tab = AppTab::Settings;
        d.app.settings_state.active_category = crate::settings::SettingsCategory::Integrations;
        d.settle();

        assert!(d.has("Cloud & Forge Accounts"), "{:?}", d.visible_labels());
        assert!(d.has("GitHub"), "{:?}", d.visible_labels());
        assert!(d.has("GitLab"), "{:?}", d.visible_labels());
        assert!(d.has("Azure DevOps"), "{:?}", d.visible_labels());
        assert!(d.has("Custom / Enterprise"), "{:?}", d.visible_labels());

        // Default tab is GitHub, with the token read back from the keychain.
        assert_eq!(
            d.app.settings_state.forge_active_tab,
            crate::settings::ForgeTab::GitHub
        );
        assert!(d.has("GitHub Account & Token"), "{:?}", d.visible_labels());
        assert!(d.has("✓ Configured"), "{:?}", d.visible_labels());
        assert!(
            d.has("Saved in the system keychain (Secret Service, Keychain or Credential Manager), never in config.json"),
            "{:?}",
            d.visible_labels()
        );

        // Switch to Azure DevOps tab
        d.click_label("Azure DevOps");
        d.settle();
        assert_eq!(
            d.app.settings_state.forge_active_tab,
            crate::settings::ForgeTab::AzureDevOps
        );
        assert!(
            d.has("Azure DevOps Account & Token"),
            "{:?}",
            d.visible_labels()
        );

        // Configure Azure DevOps token and preferred protocol
        d.app.config.integrations.azure_devops.token = "az-sample-pat-secret-123".to_string();
        d.app.config.integrations.azure_devops.username = "corp-org".to_string();
        d.click_label("SSH (with keys)");
        d.settle();

        assert_eq!(
            d.app.config.integrations.azure_devops.preferred_protocol,
            "ssh"
        );
        assert_eq!(
            d.app.config.integrations.azure_devops.token,
            "az-sample-pat-secret-123"
        );
        assert_eq!(
            d.app.config.integrations.token_for_host("dev.azure.com"),
            Some("az-sample-pat-secret-123".to_string())
        );

        // Switch to GitLab tab
        d.click_label("GitLab");
        d.settle();
        assert_eq!(
            d.app.settings_state.forge_active_tab,
            crate::settings::ForgeTab::GitLab
        );
        assert!(d.has("GitLab Account & Token"), "{:?}", d.visible_labels());

        // Switch to Custom / Enterprise tab
        d.click_label("Custom / Enterprise");
        d.settle();
        assert_eq!(
            d.app.settings_state.forge_active_tab,
            crate::settings::ForgeTab::Custom
        );
        assert!(
            d.has("Custom / On-Premises Git Hosts"),
            "{:?}",
            d.visible_labels()
        );

        // Add a custom host
        d.app.settings_state.custom_host_input = "git.mycompany.internal".to_string();
        d.app.settings_state.custom_token_input = "custom-company-pat".to_string();
        d.click_label("+ Add Host");
        d.settle();

        assert_eq!(d.app.config.integrations.custom_hosts.len(), 1);
        assert_eq!(
            d.app.config.integrations.custom_hosts[0].host,
            "git.mycompany.internal"
        );
        assert_eq!(
            d.app
                .config
                .integrations
                .token_for_host("git.mycompany.internal"),
            Some("custom-company-pat".to_string())
        );

        // Saved in the keychain under each exact server, never in config.json.
        ctrlgit_core::secrets::flush(Duration::from_secs(10));
        assert_eq!(
            keychain.get("forge:dev.azure.com").as_deref(),
            Some("az-sample-pat-secret-123")
        );
        assert_eq!(
            keychain.get("forge:git.mycompany.internal").as_deref(),
            Some("custom-company-pat")
        );
        let file = config_file();
        assert!(file.contains("git.mycompany.internal"), "{file}");
        for secret in [
            "az-sample-pat-secret-123",
            "custom-company-pat",
            "gh-old-plain",
            "sk-old-plain",
            "\"token\"",
        ] {
            assert!(
                !file.contains(secret),
                "{secret} written to config.json:\n{file}"
            );
        }

        // The forge requests read the token for the server they call, and only for it.
        assert_eq!(
            ctrlgit_core::forge::get_saved_forge_token(
                ctrlgit_core::ForgeProvider::GitHub,
                "git.mycompany.internal:443"
            ),
            Some("custom-company-pat".to_string())
        );
        assert_eq!(
            ctrlgit_core::config::load_config()
                .integrations
                .token_for_host("git.mycompany.internal.attacker.net"),
            None
        );

        // Clearing a token removes it from the keychain.
        d.click_label("Azure DevOps");
        d.settle();
        d.click_label("🗑 Clear Token");
        d.settle();
        ctrlgit_core::secrets::flush(Duration::from_secs(10));
        assert_eq!(keychain.get("forge:dev.azure.com"), None);
    });
}

#[test]
fn e2e_settings_say_when_the_keychain_cannot_keep_a_token() {
    run_isolated(
        "e2e_settings_say_when_the_keychain_cannot_keep_a_token",
        |area| {
            let repo = fixture_repo(area);
            ctrlgit_core::secrets::use_keychain(Box::new(FakeKeychain {
                broken: true,
                ..FakeKeychain::default()
            }));
            let mut d = Driver::open(&repo);
            d.app.active_tab = AppTab::Settings;
            d.app.settings_state.active_category = crate::settings::SettingsCategory::Integrations;
            d.settle();
            assert!(
            d.has("The system keychain can't be used (locked): kept in memory for this session only"),
            "{:?}",
            d.visible_labels()
        );

            // Kept for the session: the forge requests still get it, the file still doesn't.
            d.app.config.integrations.github.token = "gh-session-only".to_string();
            d.click_label("SSH (with keys)");
            d.settle();
            assert_eq!(
                ctrlgit_core::forge::get_saved_forge_token(
                    ctrlgit_core::ForgeProvider::GitHub,
                    "github.com"
                ),
                Some("gh-session-only".to_string())
            );
            assert!(!config_file().contains("gh-session-only"));
        },
    );
}

#[test]
fn e2e_arrow_key_file_and_list_navigation() {
    run_isolated("e2e_arrow_key_file_and_list_navigation", |area| {
        let repo = fixture_repo(area);
        // Add multiple files and commit them to test multi-file stepping
        let f1 = repo.join("alpha.txt");
        let f2 = repo.join("beta.txt");
        let f3 = repo.join("gamma.txt");
        std::fs::write(&f1, "alpha content\n").unwrap();
        std::fs::write(&f2, "beta content\n").unwrap();
        std::fs::write(&f3, "gamma content\n").unwrap();
        // The fixture's own working-tree change stays: the driver waits for one.
        git(&repo, &["add", "alpha.txt", "beta.txt", "gamma.txt"]);
        git(&repo, &["commit", "-qm", "add multiple files"]);

        let mut d = Driver::open(&repo);
        d.settle();

        // 1. Commit details file navigation
        let latest_hash = d.app.repo_state.as_ref().unwrap().rows[0].hash.clone();
        d.app.select_commit_internal(latest_hash, false);
        d.run_until("the commit details", |app| app.commit_detail.is_some());
        d.settle();

        let files_count = d.app.commit_detail.as_ref().unwrap().files.len();
        assert!(files_count >= 3, "commit should have at least 3 files");

        // Stepping forward selects the first file
        d.app.step_inspector_file(true);
        d.settle();
        assert!(d.app.inspector_state.selected_file.is_some());
        let first_selected = d
            .app
            .inspector_state
            .selected_file
            .as_ref()
            .unwrap()
            .path
            .clone();

        // Stepping forward again selects the second file
        d.app.step_inspector_file(true);
        d.settle();
        let second_selected = d
            .app
            .inspector_state
            .selected_file
            .as_ref()
            .unwrap()
            .path
            .clone();
        assert_ne!(first_selected, second_selected);

        // Stepping backward returns to the first file
        d.app.step_inspector_file(false);
        d.settle();
        assert_eq!(
            d.app.inspector_state.selected_file.as_ref().unwrap().path,
            first_selected
        );

        // 2. Working tree unstaged and staged file stepping
        std::fs::write(&f1, "alpha modified unstaged\n").unwrap();
        std::fs::write(&f2, "beta modified to stage\n").unwrap();
        git(&repo, &["add", "beta.txt"]); // staged
        // alpha.txt remains unstaged; the fixture's change is put back so it is the only one
        git(&repo, &["checkout", "--", "dir/b.txt"]);
        d.app.refresh_state();
        d.run_until("the two working-tree changes", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.len() == 1 && r.working.staged.len() == 1)
        });

        // Clear commit details selection and test WIP stepping
        d.app.commit_detail = None;
        d.app.multi_commit_detail = None;
        d.app.inspector_state.selected_file = None;

        // Step into first working file (unstaged)
        d.app.step_inspector_file(true);
        d.settle();
        assert!(d.app.inspector_state.selected_file.is_some());
        assert!(
            !d.app.inspector_state.is_staged,
            "First file should be unstaged"
        );
        assert_eq!(
            d.app.inspector_state.selected_file.as_ref().unwrap().path,
            "alpha.txt"
        );

        // Step forward into second working file (staged)
        d.app.step_inspector_file(true);
        d.settle();
        assert!(d.app.inspector_state.selected_file.is_some());
        assert!(
            d.app.inspector_state.is_staged,
            "Second file should be staged"
        );
        assert_eq!(
            d.app.inspector_state.selected_file.as_ref().unwrap().path,
            "beta.txt"
        );

        // Step forward wraps back to first unstaged file
        d.app.step_inspector_file(true);
        d.settle();
        assert!(!d.app.inspector_state.is_staged);
        assert_eq!(
            d.app.inspector_state.selected_file.as_ref().unwrap().path,
            "alpha.txt"
        );

        // 3. Settings Category stepping with Arrow keys
        d.app.active_tab = AppTab::Settings;
        d.app.settings_state.active_category = crate::settings::SettingsCategory::General;
        d.settle();

        d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        d.settle();
        assert_eq!(
            d.app.settings_state.active_category,
            crate::settings::SettingsCategory::Appearance
        );

        d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        d.settle();
        assert_eq!(
            d.app.settings_state.active_category,
            crate::settings::SettingsCategory::GitIdentity
        );

        d.key(egui::Key::ArrowUp, egui::Modifiers::NONE);
        d.settle();
        assert_eq!(
            d.app.settings_state.active_category,
            crate::settings::SettingsCategory::Appearance
        );

        // 4. Reflog View Arrow Key Navigation
        d.app.active_tab = AppTab::Reflog;
        d.app.load_reflog_if_needed();
        d.settle();

        assert!(
            !d.app.reflog_state.entries.is_empty(),
            "Reflog should have entries"
        );
        let initial_entry = d.app.reflog_state.entries[0].full_hash.clone();

        // Step down in reflog
        d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        d.settle();
        assert_eq!(
            d.app.reflog_state.selected_hash.as_deref(),
            Some(initial_entry.as_str())
        );
        assert_eq!(d.app.reflog_state.selected.as_deref(), Some("HEAD@{0}"));
        // Entries of the same commit are still told apart: the selection moves to the next one.
        d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
        d.settle();
        assert_eq!(d.app.reflog_state.selected.as_deref(), Some("HEAD@{1}"));
    });
}

#[test]
fn e2e_an_arrow_key_in_compare_steps_one_file() {
    // The window's shortcut handler and the Compare view both stepped on the same key: every
    // press skipped a file.
    run_isolated("e2e_an_arrow_key_in_compare_steps_one_file", |area| {
        let repo = fixture_repo(area);
        for name in ["c1.txt", "c2.txt", "c3.txt", "c4.txt"] {
            fs::write(repo.join(name), format!("{name}\n")).expect("write");
        }
        git(&repo, &["add", "c1.txt", "c2.txt", "c3.txt", "c4.txt"]);
        git(&repo, &["commit", "-qm", "four files"]);
        let mut d = Driver::open(&repo);
        d.app.compare_base = "HEAD~2".into();
        d.app.compare_target = "HEAD".into();
        open_compare(&mut d);
        let files: Vec<String> = d.app.compare_files.iter().map(|f| f.path.clone()).collect();
        assert!(files.len() >= 4, "{files:?}");
        let index = |d: &Driver| {
            d.app
                .compare_selected_file
                .as_ref()
                .and_then(|f| files.iter().position(|p| *p == f.path))
        };
        d.key(Key::ArrowDown, Modifiers::NONE);
        d.settle();
        let first = index(&d).expect("a file is selected");
        d.key(Key::ArrowDown, Modifiers::NONE);
        d.settle();
        assert_eq!(
            index(&d),
            Some((first + 1) % files.len()),
            "one press, one file"
        );
        d.key(Key::ArrowUp, Modifiers::NONE);
        d.settle();
        assert_eq!(index(&d), Some(first));
    });
}

/// When HEAD is detached (e.g. checked out at a specific commit), the graph displays
/// a checked-out branch label for HEAD on that commit.
#[test]
fn e2e_graph_shows_head_label_when_detached() {
    run_isolated("e2e_graph_shows_head_label_when_detached", |area| {
        let repo = fixture_repo(area);
        let head = head_hash(&repo);
        git(&repo, &["checkout", "-q", "--detach"]);
        let mut d = Driver::open(&repo);
        d.run_until("detached HEAD in repo_state", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.branch.is_none() && r.head.as_deref() == Some(head.as_str()))
        });
        d.settle();
        assert!(
            d.has("Branch label HEAD"),
            "HEAD label should be visible on detached commit: {:?}",
            d.visible_labels()
        );
    });
}

/// When opening a submodule repository (which is typically in detached HEAD), its graph
/// displays a checked-out branch label for HEAD.
#[test]
fn e2e_submodule_graph_shows_head_label() {
    run_isolated("e2e_submodule_graph_shows_head_label", |area| {
        let upstream = area.join("upstream");
        fs::create_dir_all(&upstream).expect("create upstream dir");
        git(&upstream, &["init", "-q", "-b", "main"]);
        git(&upstream, &["config", "user.name", "CtrlGit UI E2E"]);
        git(
            &upstream,
            &["config", "user.email", "ui-e2e@example.invalid"],
        );
        git(&upstream, &["config", "core.autocrlf", "false"]);
        fs::write(upstream.join("sub.txt"), "hello from sub\n").expect("write sub.txt");
        git(&upstream, &["add", "sub.txt"]);
        git(&upstream, &["commit", "-qm", "sub commit"]);
        let sub_head = head_hash(&upstream);

        let parent = area.join("parent");
        fs::create_dir_all(&parent).expect("create parent dir");
        git(&parent, &["init", "-q", "-b", "main"]);
        git(&parent, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&parent, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&parent, &["config", "core.autocrlf", "false"]);
        fs::write(parent.join("readme.txt"), "parent repo\n").expect("write readme");
        git(&parent, &["add", "readme.txt"]);
        git(&parent, &["commit", "-qm", "parent initial"]);

        git(
            &parent,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                upstream.to_str().unwrap(),
                "mysub",
            ],
        );
        git(&parent, &["commit", "-qm", "add submodule"]);

        let sub_path = canonical_path(&parent.join("mysub")).expect("canonicalize submodule");
        // Detach HEAD in the submodule, as git submodule update / recursive clones leave them
        git(&sub_path, &["checkout", "-q", "--detach"]);
        // With changes, so the HEAD label sits on the commit under the WIP row
        fs::write(sub_path.join("sub.txt"), "hello changed\n").expect("edit sub.txt");
        let mut d = Driver::open(&sub_path);
        d.run_until("submodule repo_state", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.head.as_deref() == Some(sub_head.as_str()))
        });
        d.settle();
        assert!(
            d.has("Branch label HEAD"),
            "HEAD label should be visible in submodule: {:?}",
            d.visible_labels()
        );
    });
}

#[test]
fn e2e_a_branch_deleted_while_another_is_hidden_leaves_the_graph_whole() {
    run_isolated(
        "e2e_a_branch_deleted_while_another_is_hidden_leaves_the_graph_whole",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "topic", "topic.txt");
            commit_on_branch(&repo, "hidden", "hidden.txt");
            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
            d.run_until("the branch to be hidden", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| !r.rows.iter().any(|row| row.subject == "hidden work"))
            });

            // Deleted elsewhere (a terminal, another tool): the graph is read on the refs there are now.
            git(&repo, &["branch", "-q", "-D", "topic"]);
            d.app.refresh_state();
            d.run_until("the deleted branch to be gone", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branches.iter().all(|b| b.name != "topic"))
            });
            let subjects: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .map(|r| r.subject.clone())
                .collect();
            assert!(
                subjects.contains(&"second".to_string()) && subjects.contains(&"base".to_string()),
                "{subjects:?}"
            );
            assert!(
                !subjects.contains(&"hidden work".to_string()),
                "still hidden: {subjects:?}"
            );

            // A branch made since is shown, the hidden one deleted is forgotten.
            commit_on_branch(&repo, "fresh", "fresh.txt");
            git(&repo, &["branch", "-q", "-D", "hidden"]);
            d.app.refresh_state();
            d.run_until("the new branch", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.iter().any(|row| row.subject == "fresh work"))
            });
            assert!(
                d.app.muted_branches.is_empty(),
                "{:?}",
                d.app.muted_branches
            );
            assert!(d.app.sidebar_state.muted_branches.is_empty());
        },
    );
}

#[test]
fn e2e_a_hidden_branch_renamed_stays_hidden() {
    run_isolated("e2e_a_hidden_branch_renamed_stays_hidden", |area| {
        let repo = fixture_repo(area);
        commit_on_branch(&repo, "hidden", "hidden.txt");
        let mut d = Driver::open(&repo);
        let ctx = d.ctx.clone();
        d.app
            .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
        d.run_until("the branch to be hidden", |app| {
            !app.is_refreshing && app.muted_branches.contains("hidden")
        });

        d.context_click_label("Local branch hidden");
        d.click_label("✏ Rename Branch...");
        d.type_text("renamed");
        d.click_label("Rename Branch");
        d.run_until("the rename", |app| {
            !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.branches.iter().any(|b| b.name == "renamed"))
        });
        assert!(
            d.app.muted_branches.contains("renamed") && !d.app.muted_branches.contains("hidden")
        );
        let rows = &d.app.repo_state.as_ref().unwrap().rows;
        assert!(
            !rows.iter().any(|r| r.subject == "hidden work"),
            "still hidden in the graph"
        );
    });
}

#[test]
fn e2e_a_branch_created_at_a_commit_takes_the_changes_git_would_refuse_along() {
    run_isolated(
        "e2e_a_branch_created_at_a_commit_takes_the_changes_git_would_refuse_along",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("lines.txt"), "1\n2\n3\n4\n5\n").expect("write lines");
            git(&repo, &["add", "lines.txt"]);
            git(&repo, &["commit", "-qm", "five lines"]);
            let five = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            fs::write(repo.join("lines.txt"), "one\n2\n3\n4\n5\n").expect("change the first line");
            git(&repo, &["add", "lines.txt"]);
            git(&repo, &["commit", "-qm", "first line"]);
            // The last line changed here, the first one differs between the commits: git refuses.
            fs::write(repo.join("lines.txt"), "one\n2\n3\n4\nmine\n")
                .expect("change the last line");
            let mut d = Driver::open(&repo);

            d.context_click_label("five lines");
            d.click_label("+ Create Branch Here...");
            d.type_text("feature/carried");
            d.click_label("Create & Checkout");
            d.run_until("the branch to be checked out", |app| {
                app.prompt_modal.is_none()
                    && !app.is_refreshing
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref())
                        == Some("feature/carried")
            });
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]).trim(), five);
            assert_eq!(
                fs::read_to_string(repo.join("lines.txt")).unwrap(),
                "1\n2\n3\n4\nmine\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
            assert!(git_stdout(&repo, &["stash", "list"]).is_empty());
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|(m, _)| m.clone())
                .unwrap_or_default();
            assert!(status.contains("stashed and applied again"), "{status}");
        },
    );
}

#[test]
fn e2e_with_checkout_autostash_off_git_refuses_as_it_would() {
    run_isolated(
        "e2e_with_checkout_autostash_off_git_refuses_as_it_would",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nmine\n").expect("change a.txt");
            let mut d = Driver::open(&repo);
            d.app.config.checkout_autostash = false;

            d.context_click_label("base");
            d.click_label("+ Create Branch Here...");
            d.type_text("refused");
            d.click_label("Create & Checkout");
            d.run_until("git to refuse", |app| {
                app.local_jobs_pending == 0
                    && app
                        .status_message
                        .as_ref()
                        .is_some_and(|(m, _)| m.contains("would be overwritten"))
            });
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "main"
            );
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "one\ntwo\nmine\n"
            );
        },
    );
}

#[test]
fn e2e_branches_with_slashes_sit_in_folders_that_close_and_hide_together() {
    run_isolated(
        "e2e_branches_with_slashes_sit_in_folders_that_close_and_hide_together",
        |area| {
            let repo = fixture_repo(area);
            for name in ["fix/one", "fix/ui/two", "fix/ui/three"] {
                git(&repo, &["branch", name]);
            }
            let mut d = Driver::open(&repo);
            d.settle();
            assert!(d.target("Branch folder fix").is_some());
            assert!(d.target("Branch folder fix/ui").is_some());
            assert!(d.target("Local branch fix/ui/two").is_some());
            // The rows show the last part of the name.
            assert!(d.texts.iter().any(|hit| hit.text == "two"));

            d.click_label("Branch folder fix/ui");
            assert!(d.target("Local branch fix/ui/two").is_none(), "closed");
            assert!(
                d.target("Local branch fix/one").is_some(),
                "its parent stays open"
            );
            d.click_label("Branch folder fix");
            assert!(d.target("Branch folder fix/ui").is_none());
            d.click_label("Branch folder fix");
            d.click_label("Branch folder fix/ui");
            assert!(
                d.target("Local branch fix/ui/three").is_some(),
                "open again"
            );

            let ctx = d.ctx.clone();
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::ToggleMuteBranchFolder {
                    folder: "fix/ui".to_string(),
                    branches: vec!["fix/ui/two".to_string(), "fix/ui/three".to_string()],
                },
            );
            let hidden: HashSet<String> = ["fix/ui/two", "fix/ui/three"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            assert_eq!(d.app.muted_branches, hidden);
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::ToggleMuteBranchFolder {
                    folder: "fix/ui".to_string(),
                    branches: vec!["fix/ui/two".to_string(), "fix/ui/three".to_string()],
                },
            );
            assert!(d.app.muted_branches.is_empty(), "all hidden: shown again");
        },
    );
}

#[test]
fn e2e_settings_turn_auto_prune_and_checkout_autostash_off() {
    run_isolated(
        "e2e_settings_turn_auto_prune_and_checkout_autostash_off",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert!(
                d.app.config.fetch_auto_prune && d.app.config.checkout_autostash,
                "on by default"
            );

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("General");
            d.click_label("Checkout with autostash");
            assert!(!d.app.config.checkout_autostash);
            d.click_label("🔍 Filter settings...");
            d.type_text("prune");
            d.click_label("Auto-Prune");
            assert!(!d.app.config.fetch_auto_prune);
            assert!(!d.app.config.checkout_autostash);
            assert!(
                d.app.config.pull_autostash,
                "the pull's autostash is another setting"
            );
        },
    );
}

#[test]
fn e2e_what_a_repository_hides_comes_back_with_it_in_another_tab_and_after_a_restart() {
    run_isolated(
        "e2e_what_a_repository_hides_comes_back_with_it_in_another_tab_and_after_a_restart",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "hidden", "hidden.txt");
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(
                &other,
                &["commit", "-q", "--allow-empty", "-m", "other base"],
            );
            let other = canonical_path(&other).expect("canonicalize second repository");
            let shows = |subject: &'static str| {
                move |app: &CtrlGitApp| {
                    app.repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.iter().any(|row| row.subject == subject))
                }
            };

            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
            d.run_until("the branch to be hidden", |app| {
                !app.is_refreshing && !shows("hidden work")(app)
            });
            // The app's own spelling of the folder: on Windows it can differ from the fixture's.
            let root = d.app.repo_root.clone();
            assert_eq!(d.app.config.graph_hidden_refs[&root].branches, ["hidden"]);

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository", |app| {
                !app.is_refreshing && shows("other base")(app)
            });
            assert!(
                d.app.muted_branches.is_empty(),
                "the other repository hides nothing"
            );

            // Back from the cache: still hidden, and the banner says so.
            d.app.open_repository(root.clone());
            assert!(d.app.muted_branches.contains("hidden"));
            d.run_until("the first repository", |app| {
                !app.is_refreshing && shows("second")(app)
            });
            assert!(!shows("hidden work")(&d.app));
            d.settle();
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.contains("Elements hidden in graph: 1 branch(es)"))
            );

            // Shown again and saved: a restart shows it.
            d.click_label("👁 Show All (Unmute All)");
            d.run_until("everything shown", |app| {
                !app.is_refreshing && shows("hidden work")(app)
            });
            assert!(!d.app.config.graph_hidden_refs.contains_key(&root));

            // Hidden again, then a restart with the saved configuration.
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
            d.run_until("hidden again", |app| {
                !app.is_refreshing && !shows("hidden work")(app)
            });
            let config = d.app.config.clone();
            let mut d = Driver::open_with_config(&repo, config);
            d.run_until("the restart", |app| {
                !app.is_refreshing && shows("second")(app)
            });
            assert!(d.app.muted_branches.contains("hidden"));
            assert!(!shows("hidden work")(&d.app), "hidden from the first read");
        },
    );
}

#[test]
fn e2e_a_returning_repository_whose_cache_hid_other_refs_is_read_again() {
    run_isolated(
        "e2e_a_returning_repository_whose_cache_hid_other_refs_is_read_again",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "hidden", "hidden.txt");
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(
                &other,
                &["commit", "-q", "--allow-empty", "-m", "other base"],
            );
            let other = canonical_path(&other).expect("canonicalize second repository");

            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();
            let ctx = d.ctx.clone();
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
            d.run_until("the branch to be hidden", |app| {
                !app.is_refreshing && app.muted_branches.contains("hidden")
            });
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository", |app| !app.is_refreshing);
            // Unhidden meanwhile (another window, the file edited): the cached rows lack its commits.
            d.app.config.graph_hidden_refs.remove(&root);
            d.app.open_repository(root);
            d.run_until("the first repository read again", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.iter().any(|row| row.subject == "hidden work"))
            });
            assert!(d.app.muted_branches.is_empty());
        },
    );
}

#[test]
fn e2e_a_renamed_remote_keeps_its_hidden_branches_hidden() {
    run_isolated(
        "e2e_a_renamed_remote_keeps_its_hidden_branches_hidden",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.muted_branches = ["origin/topic", "origin/fix/a", "main"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            d.app.after_local_job(JobFollowUp::RenameRemote {
                old: "origin".to_string(),
                new: "upstream".to_string(),
            });
            let expected: HashSet<String> = ["upstream/topic", "upstream/fix/a", "main"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            assert_eq!(d.app.muted_branches, expected);
            assert_eq!(d.app.sidebar_state.muted_branches, expected);
        },
    );
}

#[test]
fn e2e_a_hidden_branch_checked_out_keeps_its_label_in_the_graph() {
    run_isolated(
        "e2e_a_hidden_branch_checked_out_keeps_its_label_in_the_graph",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "hidden", "hidden.txt");
            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
            d.run_until("the branch to be hidden", |app| {
                !app.is_refreshing && app.muted_branches.contains("hidden")
            });
            d.settle();
            let labelled = |app: &CtrlGitApp| {
                app.graph_state
                    .branches_by_hash
                    .values()
                    .any(|branches| branches.iter().any(|b| b.name == "hidden"))
            };
            assert!(!labelled(&d.app));

            d.app.checkout_branch("hidden");
            d.run_until("the checkout", |app| {
                !app.is_refreshing
                    && app.local_jobs_pending == 0
                    && current_branch_is("hidden")(app)
            });
            d.settle();
            assert!(labelled(&d.app), "the working tree's branch is labelled");
            assert!(
                d.app.muted_branches.contains("hidden"),
                "and still hidden once left"
            );
            let rows = &d.app.repo_state.as_ref().unwrap().rows;
            assert!(
                rows.iter().any(|r| r.subject == "hidden work"),
                "its commits are shown"
            );
        },
    );
}

/// The arrow keys step through the changed files in the order the list shows them, only the
/// ones its filter matches, and keep the one stepped to in view in the list as in the stream.
#[test]
fn e2e_compare_arrow_keys_follow_the_list_and_keep_it_in_view() {
    run_isolated(
        "e2e_compare_arrow_keys_follow_the_list_and_keep_it_in_view",
        |area| {
            let repo = fixture_repo(area);
            for i in 0..60 {
                fs::write(repo.join(format!("many_{i:02}.txt")), format!("file {i}\n"))
                    .expect("write many file");
            }
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "many files"]);
            fs::write(repo.join("a.txt"), "edited\n").expect("edit a.txt");
            let mut d = Driver::open(&repo);
            d.click_label("Compare");
            d.run_until("the changed files", |app| {
                !app.compare_files_loading && !app.compare_files.is_empty()
            });
            d.settle();
            assert_eq!(d.app.compare_files.len(), 61);
            d.click_label("Path View");
            let selected =
                |app: &CtrlGitApp| app.compare_selected_file.as_ref().map(|f| f.path.clone());
            assert_eq!(selected(&d.app).as_deref(), Some("dir/b.txt"));

            for _ in 0..45 {
                d.key(Key::ArrowDown, Modifiers::NONE);
            }
            d.settle();
            assert_eq!(selected(&d.app).as_deref(), Some("many_44.txt"));
            assert!(
                d.has("many_44.txt"),
                "the file stepped to is in view in the list: {:?}",
                d.visible_labels()
            );
            assert!(!d.has("many_00.txt"), "the list scrolled to it");
            d.key(Key::ArrowUp, Modifiers::NONE);
            assert_eq!(selected(&d.app).as_deref(), Some("many_43.txt"));

            // Filtered, only the files listed are stepped through.
            d.click_label("Filter files...");
            d.type_text("many_5");
            d.key(Key::Escape, Modifiers::NONE);
            d.click(pos2(200.0, 400.0));
            d.key(Key::ArrowDown, Modifiers::NONE);
            assert_eq!(
                selected(&d.app).as_deref(),
                Some("many_50.txt"),
                "the nearest file listed"
            );
            for _ in 0..9 {
                d.key(Key::ArrowDown, Modifiers::NONE);
            }
            assert_eq!(selected(&d.app).as_deref(), Some("many_59.txt"));
            d.key(Key::ArrowDown, Modifiers::NONE);
            assert_eq!(
                selected(&d.app).as_deref(),
                Some("many_50.txt"),
                "wraps around within the list"
            );
        },
    );
}

/// A revision typed in Compare is compared once it is entered, not at every key; one that
/// doesn't exist says why in place of the files.
#[test]
fn e2e_compare_runs_a_typed_revision_once_entered_and_shows_why_it_failed() {
    run_isolated(
        "e2e_compare_runs_a_typed_revision_once_entered_and_shows_why_it_failed",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            open_compare(&mut d);
            let epoch = d.app.compare_epoch;
            d.click_label("HEAD~1");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("nope");
            d.type_text("x");
            assert_eq!(d.app.compare_epoch, epoch, "typing does not compare");
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the comparison to fail", |app| {
                !app.compare_files_loading && app.compare_error.is_some()
            });
            assert_eq!(
                d.app.compare_epoch,
                epoch + 1,
                "compared once: {:?}",
                d.app.compare_last_key
            );
            assert!(
                d.has("Could not compare 'nopex' with 'HEAD'"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("No differences between 'nopex' and 'HEAD'"));

            // Picked with the keyboard from the list.
            d.click_label("nopex");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("mai");
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(d.app.compare_base, "main");
            wait_for_compare(&mut d);
            assert!(d.app.compare_error.is_none());
        },
    );
}

/// The Compare tab edits the working-tree copy of a changed file in place of the stream:
/// saved with Ctrl+S, left with Esc back to the stream at that file.
#[test]
fn e2e_compare_edit_mode_edits_the_file_in_place_of_the_stream() {
    run_isolated(
        "e2e_compare_edit_mode_edits_the_file_in_place_of_the_stream",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_compare(&mut d);
            d.click_label("a.txt");
            d.click_label("Edit File (Ctrl+S saves)");
            assert_eq!(d.app.compare_editing.as_deref(), Some("a.txt"));
            assert_eq!(
                d.app.active_tab,
                AppTab::Compare,
                "the edit mode stays in the Compare tab"
            );
            assert!(d.has("Editing"), "{:?}", d.visible_labels());

            let editor = d
                .app
                .editors
                .get_mut("a.txt")
                .expect("a.txt open for editing");
            editor.text.push_str("three\n");
            d.settle();
            assert!(d.has("Editing ●"));
            d.click_label("Save (Ctrl+S)");
            d.run_until("the file to be saved", |app| {
                !app.editors.get("a.txt").is_some_and(|e| e.is_dirty())
            });
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "one\ntwo\nthree\n"
            );

            d.click_label("Next File (Alt+Down)");
            assert_eq!(
                d.app.compare_editing.as_deref(),
                Some("dir/c.txt"),
                "steps to the next file, still editing"
            );
            d.click(pos2(200.0, 400.0));
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.compare_editing, None);
            assert_eq!(
                d.app
                    .compare_selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("dir/c.txt")
            );
            assert!(d.has("Collapse All Files"), "the stream is back");
        },
    );
}

/// Stashes picked together with Ctrl+click and Shift+click are dropped together, after one
/// confirmation, from the last one (dropping one renumbers the ones after it).
#[test]
fn e2e_sidebar_picked_stashes_are_dropped_together() {
    run_isolated("e2e_sidebar_picked_stashes_are_dropped_together", |area| {
        let repo = fixture_repo(area);
        for name in ["first", "second", "third"] {
            fs::write(repo.join("a.txt"), format!("{name}\n")).expect("edit a.txt");
            git(&repo, &["stash", "push", "-q", "-m", name]);
        }
        fs::write(repo.join("a.txt"), "local\n").expect("edit a.txt");
        let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
        d.run_until("the stashes", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.stashes.len() == 3)
        });
        d.settle();

        let row = |d: &Driver, r: &str| d.target(&format!("Stash {r}")).expect("stash row");
        let first = row(&d, "stash@{0}");
        d.click(first);
        let last = row(&d, "stash@{1}");
        d.shift_click(last);
        assert_eq!(
            d.app.sidebar_state.picks.names.len(),
            2,
            "a run from the one clicked"
        );
        d.ctrl_click(row(&d, "stash@{0}"));
        assert_eq!(d.app.sidebar_state.picks.names, ["stash@{1}"]);
        d.ctrl_click(row(&d, "stash@{2}"));
        let mut picked = d.app.sidebar_state.picks.names.clone();
        picked.sort();
        assert_eq!(picked, ["stash@{1}", "stash@{2}"]);

        d.context_click_label("Stash stash@{2}");
        assert!(d.has("2 stashes picked"), "{:?}", d.visible_labels());
        d.key(Key::Escape, Modifiers::NONE);
        d.key(Key::Delete, Modifiers::NONE);
        assert!(matches!(
            &d.app.prompt_modal,
            Some(PromptModal::DestructiveConfirm { action: DestructiveAction::DropStashes { stash_refs } })
                if stash_refs == &["stash@{1}", "stash@{2}"]
        ));
        d.click_label("Drop stashes");
        d.run_until("the stashes to be dropped", |app| {
            app.prompt_modal.is_none()
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.stashes.len() == 1)
        });
        assert!(
            git_stdout(&repo, &["stash", "list"]).contains("third"),
            "the one not picked is kept"
        );
        assert!(d.app.sidebar_state.picks.is_empty());
    });
}

/// A stash shown in the inspector is named, with what can be done with it, and so is the
/// diff of one of its files.
#[test]
fn e2e_a_stash_and_its_files_are_named_where_they_are_shown() {
    run_isolated(
        "e2e_a_stash_and_its_files_are_named_where_they_are_shown",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "named stash"]);
            fs::write(repo.join("a.txt"), "one\ntwo\nlocal\n").expect("edit a.txt");
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.click_label("Stash stash@{0}");
            d.run_until("the stash's details", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|c| c.subject.contains("named stash"))
            });
            d.settle();
            assert!(
                d.count_text("stash@{0}") >= 1,
                "the inspector's title: {:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Apply") && d.has("Drop stash@{0}..."),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("Saved on"));
            assert!(
                !d.has("Merge of"),
                "its index snapshot is not a merge parent"
            );

            d.click_label("b.txt");
            d.run_until("the diff", |app| app.inspector_state.diff_content.is_some());
            d.settle();
            let context = d
                .app
                .diff_context()
                .expect("the diff names where it comes from");
            assert_eq!(context.1, "stash@{0}");
        },
    );
}

/// *Working Tree* in Compare's To field compares a revision with the files on disk, uncommitted
/// changes included; saving one from the edit mode reads its diff again.
#[test]
fn e2e_compare_with_the_working_tree() {
    run_isolated("e2e_compare_with_the_working_tree", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        open_compare(&mut d);
        d.click_label("HEAD");
        d.key(Key::A, Modifiers::COMMAND);
        d.type_text("work");
        d.key(Key::ArrowDown, Modifiers::NONE);
        d.key(Key::Enter, Modifiers::NONE);
        assert_eq!(d.app.compare_target, ctrlgit_core::ops::WORKING_TREE);
        wait_for_compare(&mut d);
        let paths: Vec<&str> = d
            .app
            .compare_files
            .iter()
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(
            paths,
            ["a.txt", "dir/b.txt", "dir/c.txt"],
            "HEAD~1 to the files on disk"
        );
        assert!(d.app.compare_diff_cache["dir/b.txt"].contains("+bee changed"));

        d.click_label("b.txt");
        d.click_label("Edit File (Ctrl+S saves)");
        d.app
            .editors
            .get_mut("dir/b.txt")
            .expect("open for editing")
            .text = "bee saved\n".into();
        d.settle();
        d.click_label("Save (Ctrl+S)");
        d.key(Key::Escape, Modifiers::NONE);
        d.key(Key::Escape, Modifiers::NONE);
        d.run_until("the saved file's diff", |app| {
            app.compare_diff_cache
                .get("dir/b.txt")
                .is_some_and(|diff| diff.contains("+bee saved"))
        });
    });
}

/// Files are listed, streamed and stepped through in the order people read names: `f2` before
/// `f10`, as the tree shows them.
#[test]
fn e2e_files_go_in_natural_order_everywhere() {
    run_isolated("e2e_files_go_in_natural_order_everywhere", |area| {
        let repo = fixture_repo(area);
        for name in ["f10.txt", "f2.txt", "f1.txt"] {
            fs::write(repo.join(name), "x\n").expect("write file");
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "numbered"]);
        fs::write(repo.join("a.txt"), "local\n").expect("edit a.txt");
        let mut d = Driver::open(&repo);
        open_compare(&mut d);
        let paths: Vec<&str> = d
            .app
            .compare_files
            .iter()
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(paths, ["dir/b.txt", "f1.txt", "f2.txt", "f10.txt"]);
        d.click_label("f1.txt");
        d.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(
            d.app
                .compare_selected_file
                .as_ref()
                .map(|f| f.path.as_str()),
            Some("f2.txt")
        );
        d.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(
            d.app
                .compare_selected_file
                .as_ref()
                .map(|f| f.path.as_str()),
            Some("f10.txt")
        );
    });
}

/// `labels` in the order they read on screen, left to right, leaving out the ones not shown.
fn on_screen_order<'a>(d: &Driver, labels: &[&'a str]) -> Vec<&'a str> {
    let mut found: Vec<(f32, &str)> = labels
        .iter()
        .filter_map(|&label| Some((d.widget_matches(label).first()?.center.x, label)))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, label)| label).collect()
}

/// What the diff, the file view and Compare share has the same name and comes in the same order,
/// with the file steps on the left of the file and the change steps among the diff's controls.
#[test]
fn e2e_the_file_bars_show_the_same_actions_in_the_same_order() {
    run_isolated(
        "e2e_the_file_bars_show_the_same_actions_in_the_same_order",
        |area| {
            const ORDER: &[&str] = &[
                "Previous File (Alt+Up)",
                "Next File (Alt+Down)",
                "Reveal in File Manager (Open in Folder)",
                "Filter Graph by this File",
                "File History",
                "Edit File (Ctrl+S saves)",
                "Toggle Git Blame",
                "Find (Ctrl+F)",
                "Show Leading/Trailing Whitespace Differences",
                "Show Full File",
                "Word Wrap (Alt+Z)",
                "Previous Change (Shift+F7)",
                "Next Change (F7)",
                "Unified Diff",
                "Side-by-Side Diff",
            ];
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            open_unstaged_diff(&mut d, "dir/b.txt", "+");
            assert_eq!(on_screen_order(&d, ORDER), ORDER, "the diff has them all");
            d.key(Key::Escape, Modifiers::NONE);

            d.app.open_editor_file("a.txt".into());
            d.settle();
            let file: Vec<&str> = ORDER
                .iter()
                .copied()
                .filter(|label| {
                    !label.contains("Change")
                        && !label.contains("Diff")
                        && !label.contains("Full")
                        && !label.contains("Whitespace")
                })
                .collect();
            assert_eq!(on_screen_order(&d, ORDER), file, "the file view");
            d.app.editor_file_path = None;
            d.app.editor_file_content = None;
            d.settle();

            open_compare(&mut d);
            let compare: Vec<&str> = ORDER
                .iter()
                .copied()
                .filter(|label| {
                    !["File History", "Toggle Git Blame", "Find (Ctrl+F)"].contains(label)
                })
                .collect();
            assert_eq!(on_screen_order(&d, ORDER), compare, "Compare");
        },
    );
}

/// In Compare the chevrons change file and the arrows change change, as in the diff, and the
/// arrows go on through the stream from file to file.
#[test]
fn e2e_compare_steps_through_changes_from_file_to_file() {
    run_isolated(
        "e2e_compare_steps_through_changes_from_file_to_file",
        |area| {
            let repo = fixture_repo(area);
            let lines = |edit: &[usize]| {
                (0..120)
                    .map(|n| {
                        if edit.contains(&n) {
                            format!("line {n} changed\n")
                        } else {
                            format!("line {n}\n")
                        }
                    })
                    .collect::<String>()
            };
            fs::write(repo.join("big.txt"), lines(&[])).expect("write big.txt");
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "big"]);
            fs::write(repo.join("big.txt"), lines(&[10, 60, 110])).expect("edit big.txt");
            fs::write(repo.join("dir/b.txt"), "bee changed again\n").expect("edit dir/b.txt");

            let mut d = Driver::open(&repo);
            open_compare(&mut d);
            d.app.compare_base = "HEAD".to_string();
            d.app.compare_target = ctrlgit_core::ops::WORKING_TREE.to_string();
            d.run_until("HEAD compared", |app| {
                !app.compare_files_loading && app.compare_files.len() == 2
            });
            d.settle();
            let paths: Vec<String> = d.app.compare_files.iter().map(|f| f.path.clone()).collect();
            assert_eq!(paths, ["big.txt", "dir/b.txt"]);

            let selected = d.app.compare_selected_file.clone();
            let active = |d: &Driver| d.app.compare_stream.active_change;
            let mut seen = Vec::new();
            for _ in 0..5 {
                let before = active(&d);
                d.click_label("Next Change (F7)");
                // A file not read or drawn yet is stepped into once it is: git can take a while.
                d.run_until("a change stepped to", |app| {
                    app.compare_stream.active_change.is_some()
                        && app.compare_stream.active_change != before
                });
                seen.push(active(&d).expect("a change stepped to"));
            }
            assert_eq!(
                seen,
                [(0, 0), (0, 1), (0, 2), (1, 0), (0, 0)],
                "on to the next file, and around"
            );
            assert_eq!(
                d.app.compare_selected_file, selected,
                "stepping through changes leaves the file selected"
            );

            d.key(Key::F7, Modifiers::SHIFT);
            d.settle();
            assert_eq!(
                active(&d),
                Some((1, 0)),
                "Shift+F7 goes back, around the start"
            );
            d.key(Key::F7, Modifiers::NONE);
            d.settle();
            assert_eq!(active(&d), Some((0, 0)), "F7 goes forward");

            // A file collapsed is passed over, and with all of them there is nothing to step to.
            d.app.compare_collapsed_files.insert("big.txt".to_string());
            d.settle();
            d.key(Key::F7, Modifiers::NONE);
            d.settle();
            assert_eq!(active(&d), Some((1, 0)));
            d.click_label("Collapse All Files");
            d.settle();
            d.click_label("Next Change (F7)");
            d.settle();
            assert_eq!(active(&d), Some((1, 0)), "dimmed: nothing happened");
            d.click_label("Expand All Files");
            d.settle();

            // The chevrons still go from file to file.
            d.click_label("Next File (Alt+Down)");
            d.settle();
            assert_eq!(
                d.app
                    .compare_selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("dir/b.txt")
            );
        },
    );
}

/// A file shown as a whole, its blame or its history has no changes to step through and no diff
/// style: those controls stay where they are, dimmed, and F7 leaves the hidden diff alone.
#[test]
fn e2e_the_diff_controls_stay_in_place_and_rest_while_the_file_is_shown() {
    run_isolated(
        "e2e_the_diff_controls_stay_in_place_and_rest_while_the_file_is_shown",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "dir/b.txt", "+");
            let controls = [
                "Unified Diff",
                "Next Change (F7)",
                "Show Full File",
                "Find (Ctrl+F)",
            ];
            let x_of = |d: &Driver| controls.map(|label| d.widget_matches(label)[0].center.x);
            let before = x_of(&d);

            d.click_label("Edit File (Ctrl+S saves)");
            d.settle();
            assert!(d.app.diff_file_mode);
            assert!(d.has("Editing"), "{:?}", d.visible_labels());
            assert_eq!(x_of(&d), before);

            let mode = d.app.inspector_state.diff_mode;
            let step = d.app.inspector_state.diff_selection.active_change;
            d.click_label("Unified Diff");
            d.click_label("Next Change (F7)");
            d.click_label("Find (Ctrl+F)");
            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(d.app.inspector_state.diff_mode, mode);
            assert_eq!(d.app.inspector_state.diff_selection.change_step, None);
            assert_eq!(d.app.inspector_state.diff_selection.active_change, step);
            assert!(!d.app.inspector_state.diff_selection.view.find.open);

            // Editing saves from the bar too.
            d.app.editors.get_mut("dir/b.txt").expect("the editor").text =
                "from the bar\n".to_string();
            d.settle();
            assert!(d.has("Editing ●"), "{:?}", d.visible_labels());
            d.click_label("Save (Ctrl+S)");
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "from the bar\n"
            );
        },
    );
}

/// The bar's Find opens the same search as Ctrl+F.
#[test]
fn e2e_the_find_button_opens_the_search_of_the_view() {
    run_isolated("e2e_the_find_button_opens_the_search_of_the_view", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        open_unstaged_diff(&mut d, "dir/b.txt", "+");
        d.click_label("Find (Ctrl+F)");
        d.settle();
        assert!(d.app.inspector_state.diff_selection.view.find.open);
        d.key(Key::Escape, Modifiers::NONE);
        d.key(Key::Escape, Modifiers::NONE);

        d.app.open_editor_file("a.txt".into());
        d.settle();
        d.click_label("Find (Ctrl+F)");
        d.settle();
        assert!(d.app.editor_view.find.open);
    });
}

/// Tree or Path is chosen in any list or in Settings, and stays after a restart.
#[test]
fn e2e_the_file_list_view_is_a_setting_kept_after_a_restart() {
    run_isolated(
        "e2e_the_file_list_view_is_a_setting_kept_after_a_restart",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert_eq!(d.toggled("Tree View"), Some(true));
            d.click_label("Path View");
            assert!(!d.app.config.files_tree_view);
            assert!(!d.app.inspector_state.tree_mode);
            assert!(
                !ctrlgit_core::config::load_config().files_tree_view,
                "saved"
            );

            let mut restarted =
                Driver::open_with_config(&repo, ctrlgit_core::config::load_config());
            assert_eq!(restarted.toggled("Path View"), Some(true));

            // Settings changes it too, and the lists follow.
            restarted.key(Key::Comma, Modifiers::CTRL);
            restarted.click_label("🔍 Filter settings...");
            restarted.type_text("tree");
            restarted.settle();
            restarted.click_label("Tree");
            assert!(restarted.app.config.files_tree_view);
            restarted.key(Key::Escape, Modifiers::NONE);
            restarted.settle();
            assert!(restarted.app.inspector_state.tree_mode);
            assert!(ctrlgit_core::config::load_config().files_tree_view, "saved");
        },
    );
}

/// The Files tab folds with one button, as the other lists do, and typing in its filter moves
/// nothing: the ✕ is inside the field.
#[test]
fn e2e_the_files_filter_row_keeps_its_buttons_in_place() {
    run_isolated(
        "e2e_the_files_filter_row_keeps_its_buttons_in_place",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Files");
            d.run_until("the repository files", |app| {
                app.sidebar_state.expanded_folders.contains("dir")
            });
            d.settle();
            // The inspector's own tree has one as well: the sidebar's is the leftmost.
            let leftmost = |d: &Driver, label: &str| {
                d.widget_matches(label)
                    .iter()
                    .map(|w| w.center.x)
                    .min_by(f32::total_cmp)
            };
            let fold = leftmost(&d, "Collapse All Folders").expect("the fold button");
            let reload = leftmost(&d, "Reload Files").expect("the reload button");
            assert!(fold < reload);
            assert!(reload < d.app.config.sidebar_width, "inside the sidebar");

            d.click_label("Filter files...");
            d.type_text("h");
            d.settle();
            assert_eq!(d.app.sidebar_state.files_filter, "h");
            assert_eq!(
                leftmost(&d, "Reload Files"),
                Some(reload),
                "typing moves nothing"
            );
            d.click_label("Clear filter");
            d.settle();
            assert!(d.app.sidebar_state.files_filter.is_empty());

            // One button, whichever folders are open.
            d.step(vec![egui::Event::PointerMoved(pos2(fold, 0.0))]);
            let y = d
                .widgets
                .iter()
                .find(|w| w.label == "Reload Files")
                .expect("reload")
                .center
                .y;
            d.click(pos2(fold, y));
            d.settle();
            assert!(d.app.sidebar_state.expanded_folders.is_empty());
            assert_eq!(
                leftmost(&d, "Expand All Folders"),
                Some(fold),
                "in the same place"
            );
            d.click(pos2(fold, y));
            d.settle();
            assert!(d.app.sidebar_state.expanded_folders.contains("dir"));
        },
    );
}

#[test]
fn e2e_each_repository_keeps_its_own_searches_drafts_and_comparison() {
    run_isolated(
        "e2e_each_repository_keeps_its_own_searches_drafts_and_comparison",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            fs::write(other.join("o.txt"), "other\n").expect("write o.txt");
            git(&other, &["add", "-A"]);
            git(&other, &["commit", "-qm", "other base"]);
            let other = canonical_path(&other).expect("canonicalize second repository");

            let mut d = Driver::open(&repo);
            d.run_until("the first repository to load", |app| !app.is_refreshing);
            d.app.search_query = "ciao".to_string();
            d.app.graph_search_open = true;
            d.app.sidebar_state.refs_filter = "feat".to_string();
            d.app.sidebar_state.files_filter = "src".to_string();
            d.app.sidebar_state.repos_filter = "work".to_string();
            d.app.inspector_state.commit_message = "summary of the first".to_string();
            d.app.inspector_state.commit_description = "body of the first".to_string();
            d.app.inspector_state.signoff = true;
            d.app.compare_base = "first-base".to_string();
            d.app.compare_files_filter = "lib".to_string();
            d.app.reflog_state.filter = "reset".to_string();
            d.app.reflog_state.selected_ref = "main".to_string();
            d.app
                .file_encodings
                .insert("a.txt".to_string(), "windows-1252".to_string());
            d.app.editor_view.find.query = "needle".to_string();
            d.app.active_tab = AppTab::Compare;

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository to load", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 1)
            });
            assert_eq!(d.app.search_query, "", "the search stayed behind");
            assert!(!d.app.graph_search_open);
            assert_eq!(d.app.sidebar_state.refs_filter, "");
            assert_eq!(d.app.sidebar_state.files_filter, "");
            assert_eq!(
                d.app.sidebar_state.repos_filter, "work",
                "it lists every repository"
            );
            assert_eq!(
                d.app.inspector_state.commit_message, "",
                "the draft stayed behind"
            );
            assert_eq!(d.app.inspector_state.commit_description, "");
            assert!(!d.app.inspector_state.signoff);
            assert_eq!(
                d.app.compare_base, "HEAD~1",
                "the other repository's refs stayed behind"
            );
            assert_eq!(d.app.compare_files_filter, "");
            assert_eq!(d.app.reflog_state.filter, "");
            assert_eq!(d.app.reflog_state.selected_ref, "HEAD");
            assert!(
                d.app.file_encodings.is_empty(),
                "paths are relative to a repository"
            );
            assert_eq!(d.app.editor_view.find.query, "");
            assert_eq!(d.app.active_tab, AppTab::Graph);

            d.app.search_query = "hello".to_string();
            d.app.graph_search_open = true;
            d.app.inspector_state.commit_message = "summary of the second".to_string();

            d.app.open_repository(repo.to_string_lossy().into_owned());
            assert_eq!(d.app.search_query, "ciao", "its own search is back");
            assert!(d.app.graph_search_open);
            assert_eq!(d.app.sidebar_state.refs_filter, "feat");
            assert_eq!(d.app.sidebar_state.files_filter, "src");
            assert_eq!(d.app.inspector_state.commit_message, "summary of the first");
            assert_eq!(
                d.app.inspector_state.commit_description,
                "body of the first"
            );
            assert!(d.app.inspector_state.signoff);
            assert_eq!(d.app.compare_base, "first-base");
            assert_eq!(d.app.compare_files_filter, "lib");
            assert_eq!(d.app.reflog_state.filter, "reset");
            assert_eq!(d.app.reflog_state.selected_ref, "main");
            assert_eq!(
                d.app.file_encodings.get("a.txt").map(String::as_str),
                Some("windows-1252")
            );
            assert_eq!(d.app.active_tab, AppTab::Compare);

            d.app.open_repository(other.to_string_lossy().into_owned());
            assert_eq!(d.app.search_query, "hello");
            assert_eq!(
                d.app.inspector_state.commit_message,
                "summary of the second"
            );
        },
    );
}

#[test]
fn e2e_a_repository_left_filtered_is_read_filtered_on_the_way_back() {
    run_isolated(
        "e2e_a_repository_left_filtered_is_read_filtered_on_the_way_back",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            fs::write(other.join("o.txt"), "other\n").expect("write o.txt");
            git(&other, &["add", "-A"]);
            git(&other, &["commit", "-qm", "other base"]);
            let other = canonical_path(&other).expect("canonicalize second repository");

            let mut d = Driver::open(&repo);
            d.run_until("the first repository to load", |app| !app.is_refreshing);
            let everything = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .len();
            let subject = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .iter()
                .find(|row| row.hash != "WORKTREE")
                .expect("a commit")
                .subject
                .clone();
            d.app.search_query = subject.clone();
            d.app.graph_search_open = true;
            d.app.graph_search_filter = true;
            d.app.refresh_state();
            d.run_until("the filtered history", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.len() < everything)
            });
            let filtered = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .len();

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository to load", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 1)
            });
            assert!(
                !d.app.graph_filter_active(),
                "the second one is not filtered"
            );

            d.app.open_repository(repo.to_string_lossy().into_owned());
            d.run_until("the first repository again, filtered", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.len() == filtered)
            });
            assert!(d.app.graph_filter_active());
        },
    );
}

/// Wherever the window is when a merge stops on a conflict, it ends up in the merge tool with
/// the conflicts panel beside it.
#[test]
fn e2e_a_conflict_from_a_terminal_opens_the_merge_tool_from_any_view() {
    run_isolated(
        "e2e_a_conflict_from_a_terminal_opens_the_merge_tool_from_any_view",
        |area| {
            type Prepare = fn(&mut CtrlGitApp);
            let views: [(&str, Prepare); 5] = [
                ("the graph", |_| {}),
                ("Compare", |app| app.active_tab = AppTab::Compare),
                ("Reflog", |app| app.active_tab = AppTab::Reflog),
                ("a file", |app| {
                    app.editor_file_path = Some("conflict.txt".to_string())
                }),
                ("no right panel", |app| app.config.show_inspector = false),
            ];
            for (index, (name, prepare)) in views.into_iter().enumerate() {
                let place = area.join(index.to_string());
                fs::create_dir_all(&place).expect("create folder");
                let repo = merge_conflict_repo(&place);
                git(&repo, &["merge", "--abort"]);
                fs::write(
                    repo.join("untracked.txt"),
                    "a change for the driver to wait for\n",
                )
                .expect("write");
                let mut d = Driver::open(&repo);
                d.run_until("the repository to load", |app| !app.is_refreshing);
                prepare(&mut d.app);
                d.settle();
                assert!(
                    !git_output_ok(&repo, &["merge", "incoming"]),
                    "the merge stops at a conflict"
                );
                d.app.refresh_state();
                d.run_until("the merge tool", |app| {
                    app.inspector_state.conflict_editor.is_some()
                });
                d.settle();
                assert_eq!(d.app.active_tab, AppTab::Graph, "from {name}");
                assert!(d.app.config.show_inspector, "from {name}");
                assert!(
                    d.has("Merge Conflicts"),
                    "the conflicts panel, from {name}: {:?}",
                    d.visible_labels()
                );
            }
        },
    );
}

/// The merge tool does not wait for the repository to be read again.
#[test]
fn e2e_a_merge_stopped_on_a_conflict_opens_the_merge_tool_before_any_refresh() {
    run_isolated(
        "e2e_a_merge_stopped_on_a_conflict_opens_the_merge_tool_before_any_refresh",
        |area| {
            let repo = merge_conflict_repo(area);
            git(&repo, &["merge", "--abort"]);
            fs::write(
                repo.join("untracked.txt"),
                "a change for the driver to wait for\n",
            )
            .expect("write");
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| !app.is_refreshing);
            d.app
                .git_actions
                .insert(d.app.repo_root.clone(), "Merge".into());
            let merge = git_output_ok(&repo, &["merge", "incoming"]);
            assert!(!merge, "the merge stops at a conflict");
            d.app
                .git_action_tx
                .send((
                    repo.to_string_lossy().into_owned(),
                    "Merge".to_string(),
                    Err("CONFLICT (content): Merge conflict in conflict.txt".to_string()),
                ))
                .expect("send the outcome");
            d.step(Vec::new());
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "open on the frame the merge came back, the repository not read yet"
            );
            d.run_until("the panel around it", in_merge_with_conflicts);
            d.settle();
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the refresh leaves it open"
            );
            assert!(d.has("Merge Conflicts"));
        },
    );
}

/// A refresh read before the rebase stopped lists no conflict: landing after the merge tool
/// opened, it must not close it for the next refresh to open it again.
#[test]
fn e2e_a_refresh_read_before_a_rebase_stopped_leaves_the_merge_tool_open() {
    run_isolated(
        "e2e_a_refresh_read_before_a_rebase_stopped_leaves_the_merge_tool_open",
        |area| {
            let repo = area.join("rebase");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f.txt"), "base\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            fs::write(repo.join("f.txt"), "feature\n").unwrap();
            git(&repo, &["commit", "-qam", "feature change"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("f.txt"), "main\n").unwrap();
            git(&repo, &["commit", "-qam", "main change"]);
            git(&repo, &["checkout", "-q", "feature"]);
            fs::write(
                repo.join("untracked.txt"),
                "a change for the driver to wait for\n",
            )
            .unwrap();
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| {
                !app.is_refreshing && app.repo_state.is_some()
            });
            d.settle();

            // The refresh in flight when the rebase runs: its answer is held back until after.
            let root = d.app.repo_root.clone();
            let (limit, config) = (d.app.commit_limit, d.app.config.clone());
            let stale =
                ctrlgit_core::repo::refresh_repo_state(&root, limit, None, None, &config, None)
                    .expect("refresh");
            d.app.is_refreshing = true;
            let epoch = d.app.refresh_epoch;

            d.app.queue_local_job("Rebasing onto 'main'", None, |root| {
                rebase(root, "main", None)
                    .map(|_| "Rebased".to_string())
                    .map_err(|e| format!("Rebase failed: {e}"))
            });
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some()
            });

            d.app
                .refresh_tx
                .send((epoch, root, Some(stale), false))
                .expect("send the refresh");
            d.step(Vec::new());
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the old refresh leaves it open"
            );

            d.run_until("the panel around it", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
            });
            d.settle();
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the new refresh leaves it open"
            );
            assert!(d.has("Rebase Conflicts"), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn e2e_the_merge_tool_steps_through_the_conflicted_files() {
    run_isolated(
        "e2e_the_merge_tool_steps_through_the_conflicted_files",
        |area| {
            let repo = area.join("two-files");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("a.txt"), "base\n").unwrap();
            fs::write(repo.join("b.txt"), "base\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", "incoming"]);
            fs::write(repo.join("a.txt"), "incoming\n").unwrap();
            fs::write(repo.join("b.txt"), "incoming\n").unwrap();
            git(&repo, &["commit", "-qam", "incoming"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("a.txt"), "current\n").unwrap();
            fs::write(repo.join("b.txt"), "current\n").unwrap();
            git(&repo, &["commit", "-qam", "current"]);
            assert!(!git_output_ok(&repo, &["merge", "incoming"]));
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open(&repo);
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            d.settle();
            assert!(d.has("file 1 of 2"), "{:?}", d.visible_labels());
            d.click_label("Next conflicted file (Alt+Down)");
            d.settle();
            assert_eq!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .map(|e| e.path.as_str()),
                Some("b.txt")
            );
            assert!(d.has("file 2 of 2"), "{:?}", d.visible_labels());
        },
    );
}

/// Whether `path` is staged in `repo`.
fn is_staged(repo: &Path, path: &str) -> bool {
    git_stdout(repo, &["diff", "--cached", "--name-only"])
        .lines()
        .any(|line| line == path)
}

/// A local job waits for the Git action running in its repository instead of running beside
/// it: two git commands that write would collide on `index.lock`.
#[test]
fn e2e_a_local_job_waits_for_the_write_running_in_its_repository() {
    run_isolated(
        "e2e_a_local_job_waits_for_the_write_running_in_its_repository",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            // A write of CtrlGit's in progress (a pull, a push): it holds the repository.
            let lock = d.app.repo_work.locks.of(&d.app.repo_root);
            let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
            let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
            let holder = std::thread::spawn(move || {
                let _writing = repo_work::hold(&lock);
                held_tx.send(()).unwrap();
                let _ = release_rx.recv();
            });
            held_rx.recv().unwrap();

            let file = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.working.unstaged.iter().find(|f| f.path == "dir/b.txt"))
                .cloned()
                .expect("dir/b.txt changed");
            d.app.queue_local_job("Staging", None, move |root| {
                ctrlgit_core::ops::stage_files(root, std::slice::from_ref(&file.path))
                    .map(|_| "Staged".to_string())
                    .map_err(|e| e.to_string())
            });
            for _ in 0..20 {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!is_staged(&repo, "dir/b.txt"), "the job waits");
            assert_eq!(d.app.local_jobs_pending, 1);
            assert!(
                !d.app.offer_stale_lock_removal(),
                "no lock is offered for removal while CtrlGit writes"
            );

            release_tx.send(()).unwrap();
            holder.join().unwrap();
            d.run_until("the job to run", |app| app.local_jobs_pending == 0);
            assert!(is_staged(&repo, "dir/b.txt"));
        },
    );
}

/// Cancel stops the Git action running in the repository, with what it started, at once.
#[test]
fn e2e_cancel_stops_the_git_action_running() {
    run_isolated("e2e_cancel_stops_the_git_action_running", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let started = std::time::Instant::now();
        d.app.run_git_action_async("Fetch", |root| {
            ctrlgit_core::git_exec(&root, &["-c", "alias.wait=!sleep 30", "wait"])
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        d.settle();
        assert!(d.has("Fetch…"), "{:?}", d.visible_labels());
        // Not again while it runs: one action at a time per repository.
        d.app.run_git_action_async("Push", |_| Ok(()));
        assert_eq!(status_text(&d.app), "A Git operation is already running");
        d.click_label("Cancel");
        d.run_until("the action to stop", |app| !app.git_action_running());
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "stopped, not waited for: {:?}",
            started.elapsed()
        );
        assert_eq!(status_text(&d.app), "Fetch cancelled");

        // What runs after it is not cancelled.
        d.app.run_git_action_async("Fetch", |root| {
            ctrlgit_core::git_exec(&root, &["status"])
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        d.run_until("the next action", |app| {
            !app.git_action_running() && !app.is_refreshing
        });
        assert!(
            status_text(&d.app).contains("Fetch completed"),
            "{}",
            status_text(&d.app)
        );
    });
}

/// A panic in a background job still ends it, as an error: the app doesn't wait for it forever,
/// and the next action and job run.
#[test]
fn e2e_a_panic_in_a_background_job_is_reported_and_work_goes_on() {
    run_isolated(
        "e2e_a_panic_in_a_background_job_is_reported_and_work_goes_on",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app
                .run_git_action_async("Push", |_| panic!("a bug in the push"));
            // The outcome shows once the refresh after the action lands.
            d.run_until("the action to end", |app| {
                !app.git_action_running() && !app.is_refreshing
            });
            let status = status_text(&d.app);
            assert!(status.contains("internal error"), "{status}");
            assert!(status.contains("a bug in the push"), "{status}");

            d.app
                .queue_local_job("Staging", None, |_| panic!("a bug in the job"));
            d.app
                .queue_local_job("Staging", None, |_| Ok("the next job ran".into()));
            d.run_until("both jobs", |app| app.local_jobs_pending == 0);
            assert!(
                status_text(&d.app).contains("the next job ran"),
                "{}",
                status_text(&d.app)
            );
        },
    );
}

/// A refresh that started while a local job ran read the repository before it finished: its
/// answer is dropped, and a new refresh reads the result.
#[test]
fn e2e_a_refresh_started_before_a_local_job_finished_is_not_shown() {
    run_isolated(
        "e2e_a_refresh_started_before_a_local_job_finished_is_not_shown",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| !app.is_refreshing);
            d.app.refresh_incremental();
            let stale = d.app.refresh_epoch;
            assert!(d.app.is_refreshing);
            d.app.queue_local_job("Staging", None, |root| {
                ctrlgit_core::ops::stage_files(root, &["dir/b.txt".to_string()])
                    .map(|_| "Staged".to_string())
                    .map_err(|e| e.to_string())
            });
            d.run_until("the job", |app| app.local_jobs_pending == 0);
            assert_ne!(
                d.app.refresh_epoch, stale,
                "the refresh in flight is dropped"
            );
            d.run_until("the new refresh", |app| !app.is_refreshing);
            assert!(
                d.app.repo_state.as_ref().is_some_and(|r| r
                    .working
                    .staged
                    .iter()
                    .any(|f| f.path == "dir/b.txt")),
                "the state shown is the one after the job"
            );
        },
    );
}

/// The edit mode of Compare says why a file can't be edited without reading it again on every
/// frame: what it says changes after a refresh, not with the file alone.
#[test]
fn e2e_compare_edit_mode_reads_a_file_it_cannot_edit_once() {
    run_isolated(
        "e2e_compare_edit_mode_reads_a_file_it_cannot_edit_once",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_compare(&mut d);
            d.click_label("a.txt");
            fs::write(repo.join("a.txt"), b"\xff\xfe not utf-8\n").unwrap();
            d.click_label("Edit File (Ctrl+S saves)");
            assert_eq!(d.app.compare_editing.as_deref(), Some("a.txt"));
            let says = |d: &Driver, what: &str| d.visible_labels().iter().any(|l| l.contains(what));
            assert!(says(&d, "is not UTF-8 text"), "{:?}", d.visible_labels());

            // Only the file on disk changes: the frames don't read it again.
            fs::write(repo.join("a.txt"), vec![b'x'; 3 << 20]).unwrap();
            for _ in 0..3 {
                d.step(Vec::new());
            }
            assert!(says(&d, "is not UTF-8 text"), "{:?}", d.visible_labels());

            // A refresh looks again.
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle();
            assert!(
                says(&d, "too large to edit here"),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

/// Holding ↓ through the graph reads the details of the commit it stops at, without a read
/// per commit passed running at the same time.
#[test]
fn e2e_holding_an_arrow_key_reads_one_commit_at_a_time() {
    run_isolated(
        "e2e_holding_an_arrow_key_reads_one_commit_at_a_time",
        |area| {
            let repo = fixture_repo(area);
            for n in 0..60 {
                git(
                    &repo,
                    &["commit", "-q", "--allow-empty", "-m", &format!("step {n}")],
                );
            }
            let mut d = Driver::open(&repo);
            d.click_label("step 59");
            for _ in 0..50 {
                d.key(Key::ArrowDown, Modifiers::NONE);
                assert!(
                    d.app.detail_reader.busy() <= 2,
                    "one read and one waiting at most"
                );
            }
            let last = d.app.selected_hashes.iter().next().cloned().unwrap();
            d.run_until("the details of the commit it stopped at", move |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == last)
            });
            assert_eq!(
                d.app.commit_detail.as_ref().map(|c| c.subject.as_str()),
                Some("step 9")
            );
        },
    );
}
