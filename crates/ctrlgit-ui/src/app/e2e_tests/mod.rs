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
/// The external editor of the app a test opens: one no machine has, so the toolbar is the same
/// with VS Code installed or not (`code`, the default, put an *Editor* button in it that wrapped
/// the bar at 800 px on a machine that has it; review 2026-11-18, W8). A test about the editor
/// sets one of its own.
const NO_EDITOR: &str = "no-such-editor-for-ctrlgit-tests";

/// The settings a test opens the app with: the defaults, with [`NO_EDITOR`], and the merge tool
/// beside the sidebar and the inspector (`ctrlgit.conflicts.fillWindow` off), since the tests of
/// the conflicts panel click in it while a file is open; `merge_tool_window.rs` tests the default,
/// the tool filling the window, with [`fill_window_config`].
fn test_config() -> CtrlGitConfig {
    CtrlGitConfig {
        editor_command: NO_EDITOR.into(),
        conflicts_fill_window: false,
        ..CtrlGitConfig::default()
    }
}

/// [`Driver::only_refreshes_asked_for`], before the driver.
fn only_refreshes_asked_for(app: &mut CtrlGitApp) {
    app._watcher_handle = None;
    (app.watcher_tx, app.watcher_rx) = crossbeam_channel::unbounded();
    app.last_periodic_refresh = std::time::Instant::now() + Duration::from_secs(3600);
}

/// [`test_config`] with the merge tool filling the window, as it does by default.
fn fill_window_config() -> CtrlGitConfig {
    CtrlGitConfig {
        conflicts_fill_window: CtrlGitConfig::default().conflicts_fill_window,
        ..test_config()
    }
}

/// Runs `body` in a child process whose config directory is a throwaway folder. The app writes
/// its configuration on several actions, and those writes must never reach the real one:
/// `run_isolated!("e2e_name", |area| { ... })`, with the name of the test it is in. The macro
/// adds the module the test is in, which the child needs to run that test alone.
macro_rules! run_isolated {
    ($test_name:expr, $body:expr $(,)?) => {
        $crate::app::e2e_tests::run_isolated_in(module_path!(), $test_name, $body)
    };
}

#[path = "../../../../ctrlgit-core/tests/common/held_shell.rs"]
mod held_shell;

fn run_isolated_in(module: &str, test_name: &str, body: impl FnOnce(&Path)) {
    run_isolated_with(module, test_name, &[], body);
}

/// [`run_isolated_in`], with `variables` for the child: what the child wrote, and `None` in it.
fn run_isolated_with(
    module: &str,
    test_name: &str,
    variables: &[(&str, String)],
    body: impl FnOnce(&Path),
) -> Option<String> {
    if std::env::var(CHILD_TEST_ENV).as_deref() == Ok(test_name) {
        let area = PathBuf::from(std::env::var_os(CHILD_AREA_ENV).expect("isolated test area"));
        body(&area);
        return None;
    }
    held_shell::hold();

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
    // The path libtest knows the test by: the module without the crate's name.
    let module = module.split_once("::").map_or("", |(_, rest)| rest);
    let test_path = format!("{module}::{test_name}");
    // The hosting and AI CLIs are looked for only here, where a test puts its stand-ins
    // (`cli_folder`): the ones installed on the machine are never started. The real `gh` kept
    // writing in the area's `.local/state/gh` after the test had ended, and the cleanup below
    // failed with "Directory not empty" (review 2026-11-18, B20).
    fs::create_dir_all(cli_folder(&area)).expect("create the CLI folder");
    // Git's automatic maintenance outlives the command that starts it: since git 2.47 a commit,
    // a merge, a rebase, an `am`, a fetch end with `git maintenance run --auto --detach`. Under
    // load it took `.git/objects/maintenance.lock` after the test had ended, while the cleanup
    // below removed the area, which then failed with "Directory not empty". Off in the global
    // configuration of the child's `HOME`, for the test's git commands and the app's alike.
    fs::write(area.join(".gitconfig"), "[maintenance]\n\tauto = false\n")
        .expect("write the test's global git configuration");
    let mut child = Command::new(std::env::current_exe().expect("test executable"));
    // No AI key of the machine: a test that reaches an AI's API sets its own, for a stand-in.
    for key in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "GEMINI_API_KEY",
        "GOOGLE_API_KEY",
        "AI_API_KEY",
    ] {
        child.env_remove(key);
    }
    // Nor the repository of whoever runs the tests: git sets `GIT_DIR` for a hook and for `rebase
    // --exec` in a linked worktree, and every git of the test, the app's too, would write there.
    for name in ctrlgit_core::launch_env::REPOSITORY_VARIABLES {
        child.env_remove(name);
    }
    // No git configuration of the machine or of whoever runs the tests: the area's `.gitconfig`
    // is the global one even when `GIT_CONFIG_GLOBAL` names another file, and the system's is not
    // read. The runners of GitHub Actions install Git LFS with `git lfs install --system`, and its
    // `filter.lfs.process` made a test's `git add` start the test's stand-in `git-lfs`, which
    // speaks no filter protocol (phase 1d of the 0.34 plan). A test that needs a system file
    // names it (`GIT_CONFIG_SYSTEM`) and removes `GIT_CONFIG_NOSYSTEM`.
    child
        .env_remove("GIT_CONFIG")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_CONFIG_SYSTEM");
    let output = child
        // An ignored test that was asked for is the child's to run too.
        .args(["--exact", &test_path, "--nocapture", "--include-ignored"])
        .env("XDG_CONFIG_HOME", &area)
        .env("HOME", &area)
        .env("GIT_CONFIG_GLOBAL", area.join(".gitconfig"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(ctrlgit_core::config::CONFIG_DIR_ENV, area.join("ctrlgit"))
        .env(ctrlgit_core::ssh::SSH_DIR_ENV, area.join(".ssh"))
        .env(ctrlgit_core::forge::CLI_PATH_ENV, cli_folder(&area))
        // The tests' stand-in for the system's bin, removed with the area (B21).
        .env(ctrlgit_core::trash::STAND_IN_DIR_ENV, area.join("trash"))
        .env(CHILD_AREA_ENV, &area)
        .env(CHILD_TEST_ENV, test_name)
        .envs(variables.iter().map(|(name, value)| (name, value)))
        .output()
        .expect("run isolated app test");
    let cleanup = remove_area(&area);
    assert!(
        output.status.success(),
        "isolated test `{test_name}` failed:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    // A path or a name that matches no test runs nothing and still succeeds.
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("running 1 test"),
        "isolated test `{test_path}` ran no test (is the name in `run_isolated!` the test's?):
{stdout}"
    );
    if let Err(error) = cleanup {
        panic!(
            "remove isolated test area: {error}; a process the test started may still be writing \
             there: {:?}",
            files_left(&area)
        );
    }
    Some(format!(
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    ))
}

/// Deletes the area of a test that has ended. On Windows the folder a shell of the terminal drawer
/// ran in is still held for a few milliseconds after the shell is stopped, as the window closes
/// (measured, every time): that refusal alone (`ERROR_SHARING_VIOLATION`) is waited for, up to ten
/// seconds.
fn remove_area(area: &Path) -> std::io::Result<()> {
    const IN_USE: i32 = 32;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match fs::remove_dir_all(area) {
            Err(error)
                if cfg!(windows)
                    && error.raw_os_error() == Some(IN_USE)
                    && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

/// The folder a program still runs in goes once the program ends; any other failure is said at once.
#[cfg(windows)]
#[test]
fn the_area_of_a_test_is_removed_once_nothing_runs_in_it() {
    let area = std::env::temp_dir().join(format!("cg_e2e_held_{}", std::process::id()));
    fs::create_dir_all(&area).unwrap();
    let mut held = Command::new("ping")
        .args(["-n", "2", "127.0.0.1"])
        .current_dir(&area)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // It holds the folder from when it runs, a moment after it was started.
    let mut said = held.stdout.take().unwrap();
    std::io::Read::read_exact(&mut said, &mut [0]).unwrap();
    let refused = fs::remove_dir_all(&area).expect_err("held");
    assert_eq!(refused.raw_os_error(), Some(32));
    remove_area(&area).expect("removed");
    assert!(!area.exists());
    held.wait().unwrap();
    let start = Instant::now();
    remove_area(&area).expect_err("nothing there");
    assert!(start.elapsed() < Duration::from_secs(5));
}

/// Up to 20 paths under `dir`, relative to it: what a failed cleanup left behind.
fn files_left(dir: &Path) -> Vec<String> {
    let mut left = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            left.push(
                path.strip_prefix(dir)
                    .unwrap_or(&path)
                    .display()
                    .to_string(),
            );
            if left.len() == 20 {
                return left;
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(path);
            }
        }
    }
    left
}

/// The only folder an isolated test's app looks in for `gh`, `glab`, `claude` and the other CLIs
/// (`CTRLGIT_CLI_PATH`): empty unless the test puts a stand-in there.
fn cli_folder(area: &Path) -> PathBuf {
    area.join("cli")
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

/// An icon drawn on the last frame: its glyph and where. A Material file or folder icon
/// (`file_icons`) is a picture, not a glyph: its glyph is `\0` and `file_icon` names it.
#[derive(Clone, Debug)]
struct IconHit {
    glyph: char,
    center: Pos2,
    file_icon: Option<&'static str>,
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
    /// A row stretched to the wrap width: a label wrapped in a justified layout (as in a menu)
    /// has every row epaint justifies spread across the width, a pixel or more between letters,
    /// and a row broken early comes out letter-spaced. epaint's rule: justified, a finite wrap
    /// width, and a row that is not the last and does not end with a newline of the text.
    stretched: bool,
    /// The color of its first words.
    color: egui::Color32,
}

fn collect_texts(shape: &Shape, clip: Rect, out: &mut Vec<TextHit>, icons: &mut Vec<IconHit>) {
    match shape {
        // Icons are glyphs of the icon font (Private Use Area), not text to read or click: they
        // go apart, for the tests of what is drawn only on hover.
        Shape::Text(text)
            if !text.galley.job.text.is_empty()
                && text
                    .galley
                    .job
                    .text
                    .chars()
                    .all(|c| ('\u{E000}'..='\u{F8FF}').contains(&c)) =>
        {
            if clip.intersects(text.visual_bounding_rect()) {
                icons.extend(text.galley.job.text.chars().map(|glyph| IconHit {
                    glyph,
                    center: text.visual_bounding_rect().center(),
                    file_icon: None,
                }));
            }
        }
        // A Material file or folder icon: a glyph of the font atlas no font has (`file_icons`).
        Shape::Text(text)
            if text.galley.job.text.chars().count() == 1
                && text
                    .galley
                    .job
                    .text
                    .chars()
                    .next()
                    .and_then(crate::file_icons::drawn_icon)
                    .is_some() =>
        {
            if clip.intersects(text.visual_bounding_rect()) {
                icons.push(IconHit {
                    glyph: '\0',
                    center: text.visual_bounding_rect().center(),
                    file_icon: text
                        .galley
                        .job
                        .text
                        .chars()
                        .next()
                        .and_then(crate::file_icons::drawn_icon),
                });
            }
        }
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
                stretched: text.galley.job.justify
                    && text.galley.job.wrap.max_width.is_finite()
                    && text
                        .galley
                        .rows
                        .iter()
                        .rev()
                        .skip(1)
                        .any(|row| !row.ends_with_newline),
                color: text
                    .override_text_color
                    .or(text.galley.job.sections.first().map(|s| s.format.color))
                    .filter(|color| *color != egui::Color32::PLACEHOLDER)
                    .unwrap_or(text.fallback_color),
            })
        }
        Shape::Vec(shapes) => {
            for shape in shapes {
                collect_texts(shape, clip, out, icons);
            }
        }
        _ => {}
    }
}

/// Problems among `texts`: pairs drawn over each other, and texts squeezed one or two
/// characters per row.
fn text_problems<'a>(texts: impl Iterator<Item = &'a TextHit>, inputs: &[Rect]) -> Vec<String> {
    let visible: Vec<(&TextHit, Rect)> = texts
        .filter_map(|t| visible_part(t).map(|r| (t, r)))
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
        // A label wrapped in a justified layout: its wrapped rows are stretched to the width,
        // letter by letter when one holds one or two long words (a worktree's path in the
        // branch drop menu's note, seen in the real window on 2026-12-05).
        if text.stretched {
            problems.push(format!(
                "`{}` is wrapped in a justified layout: its rows are spread across the width at {rect:?}",
                text.text
            ));
        }
        if rows.len() >= 3 && rows[..rows.len() - 1].iter().all(|&chars| chars <= 2) {
            problems.push(format!(
                "`{}` is squeezed into one or two characters per row at {rect:?}",
                text.text
            ));
        }
    }
    for (i, (a, ra)) in visible.iter().enumerate() {
        for (b, rb) in &visible[i + 1..] {
            problems.extend(overlap_problem((a, *ra), (b, *rb)));
        }
    }
    problems
}

/// The part of `text` in view: none for blank text or text clipped away.
fn visible_part(text: &TextHit) -> Option<Rect> {
    let rect = text.rect.intersect(text.clip);
    (!text.text.trim().is_empty() && rect.width() > 0.5 && rect.height() > 0.5).then_some(rect)
}

/// Two texts drawn over each other, said as [`text_problems`] says it.
fn overlap_problem((a, ra): (&TextHit, Rect), (b, rb): (&TextHit, Rect)) -> Option<String> {
    let overlap = ra.intersect(rb);
    (overlap.width() > 2.0 && overlap.height() > 2.0)
        .then(|| format!("`{}` {ra:?} overlaps `{}` {rb:?}", a.text, b.text))
}

/// A widget exposed through AccessKit: its accessible name, role, centre and toggle state.
#[derive(Clone)]
struct Widget {
    label: String,
    role: Role,
    center: Pos2,
    /// Where it is drawn (a window's node covers the whole window).
    rect: Rect,
    toggled: Option<Toggled>,
    /// Drawn but off (`add_enabled(false, …)`): a click on it does nothing.
    disabled: bool,
}

/// Feeds real input events through the same `logic` + `ui` path eframe uses, and finds
/// widgets through the AccessKit tree, so icon-only buttons are reachable by name.
struct Driver {
    ctx: egui::Context,
    frame: eframe::Frame,
    app: CtrlGitApp,
    widgets: Vec<Widget>,
    texts: Vec<TextHit>,
    /// The icons drawn on the last frame.
    icons: Vec<IconHit>,
    /// Text fields, whose text scrolls inside them when longer than the field.
    inputs: Vec<Rect>,
    /// Scroll bars, where each takes the pointer: they have no name, so they are not `widgets`.
    scroll_bars: Vec<Rect>,
    /// Window size; the layout audit varies it.
    viewport: Vec2,
    /// The shapes of the last frame, kept where a test looks at more than its texts (`Some`).
    shapes: Option<Vec<egui::epaint::ClippedShape>>,
    /// Also turn each frame into triangles, as the window does before drawing (benchmarks).
    tessellate: bool,
    /// The time egui is given, in seconds: a frame is 1/60 s and every click starts a second
    /// after what came before it, so two `click`s on one spot are two clicks. Only
    /// `double_click` is a double click.
    clock: f64,
    /// The text the app last put on the clipboard (Ctrl+C, a Copy menu entry).
    copied: Option<String>,
    /// Whether the app asked the window to close (*File → Quit*, Ctrl+Q).
    close_asked: bool,
    /// The pointer's shape the last frame asked for.
    cursor: egui::CursorIcon,
}

/// Whether a read the app started on a thread is still running: those `Driver::settle` waits
/// for.
fn reading_in_background(app: &CtrlGitApp) -> bool {
    app.reads_pending > 0
        || app.signature_in_flight
        // The lines of the graph, as the row of the changes comes or goes: the frames after it.
        || app.graph_state.lines_are_laid_out_again()
        || app.editor_revision_read.is_some()
        || app.detail_reader.busy() + app.diff_reader.busy() > 0
        || crate::inspector::lfs_reads::IN_FLIGHT.load(std::sync::atomic::Ordering::SeqCst) > 0
}

impl Driver {
    fn open(repo: &Path) -> Self {
        Self::open_with(repo, |_| {})
    }

    /// Opens a repository whose own hooks or settings run commands, trusted beforehand
    /// (`trust.rs`): otherwise it would wait for the user to trust it.
    fn open_trusted(repo: &Path) -> Self {
        let key = ctrlgit_core::trust::trust_key(repo.to_str().expect("UTF-8 path"))
            .expect("a repository");
        let config = CtrlGitConfig {
            trusted_repositories: vec![key],
            ..test_config()
        };
        Self::open_with_config(repo, config)
    }

    /// Opens the repository with `config`, as the app does at startup with the saved one. The
    /// default editor (`code`) is replaced by [`NO_EDITOR`], as in [`test_config`].
    fn open_with_config(repo: &Path, config: CtrlGitConfig) -> Self {
        Self::opened_with_config(repo, config, false).0
    }

    /// [`Self::open_with_config`], with the `refresh_epoch` of the read that opened the
    /// repository: what a test compares with to tell whether the history was read again since.
    /// Taken once the driver is back it can be too late: the graph asks for a page as soon as it
    /// draws the first rows, and on a loaded machine that page, and the read again it may ask
    /// for, come back while the driver waits for the rest. From the start the refreshes are only those
    /// the app asks for ([`Self::only_refreshes_asked_for`]).
    fn open_with_config_and_its_read(repo: &Path, config: CtrlGitConfig) -> (Self, u64) {
        let (driver, refresh_epoch, _) = Self::opened_with_config(repo, config, true);
        (driver, refresh_epoch)
    }

    /// [`Self::open_with_config_and_its_read`], with the `graph_rows_epoch` the rows of that read
    /// are shown with: one more for each page appended to them since, as for any read again.
    fn open_with_config_and_its_rows(repo: &Path, config: CtrlGitConfig) -> (Self, u64, u64) {
        Self::opened_with_config(repo, config, true)
    }

    fn opened_with_config(
        repo: &Path,
        mut config: CtrlGitConfig,
        counted: bool,
    ) -> (Self, u64, u64) {
        if config.editor_command == CtrlGitConfig::default().editor_command {
            config.editor_command = NO_EDITOR.into();
        }
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        // One app only: it saves the settings as it opens a repository it was asked for.
        let mut app = CtrlGitApp::started(&ctx, Some(repo.to_path_buf()), config);
        if counted {
            only_refreshes_asked_for(&mut app);
        }
        // The read started, or, when the look at the repository's commands outlasted
        // `started`'s wait, the next one: the open waits for the look, then reads. The rows
        // are shown one epoch past the open's (applying the read), which comes with the
        // read when it is still to come.
        let later = u64::from(!app.is_refreshing);
        let refresh_epoch = app.refresh_epoch + later;
        let graph_rows_epoch = app.graph_rows_epoch + 1 + later;
        (Self::opened(ctx, app), refresh_epoch, graph_rows_epoch)
    }

    /// Opens the repository after `setup` has changed the app's initial state, for panels that
    /// start collapsed.
    fn open_with(repo: &Path, setup: impl FnOnce(&mut CtrlGitApp)) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = CtrlGitApp::started(&ctx, Some(repo.to_path_buf()), test_config());
        setup(&mut app);
        Self::opened(ctx, app)
    }

    /// The driver of `app`, once the repository it was started with is read.
    fn opened(ctx: egui::Context, app: CtrlGitApp) -> Self {
        let mut driver = Self::around(ctx, app);
        driver.run_until("repository state with a working-tree change", |app| {
            app.repo_state.as_ref().is_some_and(|repo| repo.changes > 0)
        });
        // The editor is looked up on a thread and counts as there until it answers: the
        // toolbar and the menus are the same from the first frame the test looks at.
        if driver.app.config.editor_command == NO_EDITOR {
            driver.run_until("the editor looked up", |_| {
                !ctrlgit_core::is_editor_available(NO_EDITOR)
            });
        }
        driver
    }

    /// The app CtrlGit starts with no folder given, in the current directory, with `config` as
    /// saved (the defaults on a first start): what a launcher or a terminal starts. Nothing is
    /// waited for, so a test sees the first frames as they come.
    fn started_without_a_folder(config: CtrlGitConfig) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let app = CtrlGitApp::started(&ctx, None, config);
        Self::around(ctx, app)
    }

    /// The driver of `app`, drawn in `ctx`.
    fn around(ctx: egui::Context, app: CtrlGitApp) -> Self {
        Self {
            ctx,
            frame: eframe::Frame::_new_kittest(),
            app,
            widgets: Vec::new(),
            texts: Vec::new(),
            icons: Vec::new(),
            inputs: Vec::new(),
            scroll_bars: Vec::new(),
            viewport: VIEWPORT,
            shapes: None,
            tessellate: false,
            clock: 0.0,
            copied: None,
            close_asked: false,
            cursor: egui::CursorIcon::Default,
        }
    }

    /// The pixels a trackpad sends to scroll `points` (`crate::scroll` multiplies them): for the
    /// tests that move a view by an exact distance with a pixel wheel event.
    fn pixels_for_points(&self, points: Vec2) -> Vec2 {
        points
            / (crate::scroll::PIXEL_POINTS * self.ctx.zoom_factor() * self.app.config.scroll_speed)
    }

    fn step(&mut self, events: Vec<Event>) {
        self.step_with(events, |_| {});
    }

    /// Drags `paths` over the window for a frame, then drops them, as the system does.
    fn drop_paths(&mut self, paths: &[PathBuf]) {
        let hovered: Vec<egui::HoveredFile> = paths
            .iter()
            .map(|path| egui::HoveredFile {
                path: Some(path.clone()),
                ..Default::default()
            })
            .collect();
        self.step_with(Vec::new(), |input| input.hovered_files = hovered);
        let dropped: Vec<egui::DroppedFileHandle> = paths
            .iter()
            .map(|path| std::sync::Arc::new(DroppedPath(path.clone())) as egui::DroppedFileHandle)
            .collect();
        self.step_with(Vec::new(), |input| input.dropped_files = dropped);
    }

    fn step_with(&mut self, events: Vec<Event>, change: impl FnOnce(&mut RawInput)) {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.viewport)),
            focused: true,
            events,
            time: Some(self.clock),
            ..Default::default()
        };
        change(&mut input);
        self.clock += 1.0 / 60.0;
        let app = &mut self.app;
        let frame = &mut self.frame;
        // As eframe does before each frame.
        eframe::App::raw_input_hook(app, &self.ctx, &mut input);
        let mut output = self.ctx.run_ui(input, |ui| {
            eframe::App::logic(app, ui.ctx(), frame);
            eframe::App::ui(app, ui, frame);
        });
        output.textures_delta.clear();
        self.cursor = output.platform_output.cursor_icon;
        for command in &output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                self.copied = Some(text.clone());
            }
        }
        self.close_asked |= output
            .viewport_output
            .values()
            .flat_map(|viewport| &viewport.commands)
            .any(|command| matches!(command, egui::ViewportCommand::Close));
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
                        Role::TextInput
                            | Role::MultilineTextInput
                            | Role::SearchInput
                            | Role::PasswordInput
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
            self.scroll_bars = update
                .nodes
                .iter()
                .filter(|(_, node)| node.role() == Role::ScrollBar && !node.is_hidden())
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
                        rect: Rect::from_min_max(
                            pos2(bounds.x0 as f32, bounds.y0 as f32),
                            pos2(bounds.x1 as f32, bounds.y1 as f32),
                        ),
                        toggled: node.toggled(),
                        disabled: node.is_disabled(),
                    })
                })
                .collect();
        }

        let (mut texts, mut icons) = (Vec::new(), Vec::new());
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, clipped.clip_rect, &mut texts, &mut icons);
        }
        self.texts = texts;
        self.icons = icons;
        if let Some(shapes) = &mut self.shapes {
            *shapes = output.shapes;
        }
    }

    fn settle(&mut self) {
        self.step(Vec::new());
        self.step(Vec::new());
        // A click's reads run on a thread (`app/click_reads.rs`): their answers are part of
        // what the click does.
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        // So are Git LFS's, which a menu asks for (`inspector/lfs_reads.rs`), and a commit's file,
        // read on a thread of its own before its view opens (`open_file_at`), and the details of
        // the commit selected and the diff of the file selected (`latest.rs`): on the macOS and
        // the Windows runner a test looked before they were there. So is the check of the
        // signatures of the rows drawn: for signed commits, or when not read in process, it is a
        // `git log` started in the repository, and on Windows a folder a process runs in cannot
        // be deleted (the Windows runner, `e2e_a_repository_that_no_longer_exists_is_forgotten`).
        let reading = reading_in_background;
        loop {
            while reading(&self.app) && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(2));
                self.step(Vec::new());
            }
            // The frame that draws what came may ask for more: the blame of the file opened.
            self.step(Vec::new());
            if !reading(&self.app) || std::time::Instant::now() >= deadline {
                break;
            }
        }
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

    /// No refresh from here on but those the test asks for, for a test that counts them (`refresh_epoch`):
    /// not the periodic one, every 5 s, which a slow machine reaches in the middle of a test, nor one for
    /// what the watcher says, which the system may tell late, of the files made before the app started.
    fn only_refreshes_asked_for(&mut self) {
        only_refreshes_asked_for(&mut self.app);
        self.run_until("the refresh under way", |app| !app.is_refreshing);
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
        self.clock += 1.0;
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
        self.clock += 1.0;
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
        self.clock += 1.0;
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
        self.key_with_layout(key, key, modifiers);
    }

    /// A key as a keyboard layout other than the US one sends it: `key` is what the layout
    /// writes there without Ctrl (egui-winit's logical key), `physical` where the key is (the
    /// key left of 1 writes `\` on an Italian keyboard: `Backslash`, physical `Backtick`).
    fn key_with_layout(&mut self, key: Key, physical: Key, modifiers: Modifiers) {
        self.step(vec![Event::ModifiersChanged(modifiers)]);
        for pressed in [true, false] {
            self.step(vec![Event::Key {
                key,
                physical_key: Some(physical),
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

    fn has_text_containing(&self, part: &str) -> bool {
        self.texts.iter().any(|hit| hit.text.contains(part))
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

    /// Whether the widget labelled `label` (the first one found) is on: `None` when there is
    /// none.
    /// Whether the control with this label is on. A dialog's button that has its window's name
    /// (*Hard Reset*) is the control, not the window.
    fn enabled(&self, label: &str) -> Option<bool> {
        self.widgets
            .iter()
            .filter(|widget| widget.label == label)
            .min_by_key(|widget| widget.role == Role::Window)
            .map(|widget| !widget.disabled)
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
    /// covers the window on purpose, so only its own texts are compared with each other. A text
    /// of the status bar that only moved along it is not new: a notification ends by itself, some
    /// seconds after it came, and the branch's name moves, maybe under a menu that reaches the bar.
    fn overlay_problems(&self, before: &[TextHit]) -> Vec<String> {
        let bar = self
            .ctx
            .data(|data| data.get_temp::<Rect>(super::status_bar::status_bar_rect_id()))
            .unwrap_or(Rect::NOTHING);
        let is_new = |t: &&TextHit| {
            !before.iter().any(|b| {
                let moved = b.rect.min - t.rect.min;
                let along_the_bar = bar.contains(b.center) && moved.y.abs() < 1.0;
                b.text == t.text && (moved.length() < 1.0 || along_the_bar)
            })
        };
        text_problems(self.texts.iter().filter(is_new), &self.inputs)
    }

    /// The problems of what appeared since `before` was taken, a view that replaces another
    /// (the rebase editor in the graph's place): its own texts' problems, and its texts drawn
    /// over a text that was already there (the sidebar's, the inspector's).
    fn problems_of_what_appeared(&self, before: &[TextHit]) -> Vec<String> {
        let is_new = |t: &TextHit| {
            !before
                .iter()
                .any(|b| b.text == t.text && (b.rect.min - t.rect.min).length() < 1.0)
        };
        let (new, old): (Vec<&TextHit>, Vec<&TextHit>) = self.texts.iter().partition(|t| is_new(t));
        let mut problems = text_problems(new.iter().copied(), &self.inputs);
        for a in &new {
            let Some(ra) = visible_part(a) else { continue };
            for b in &old {
                if let Some(rb) = visible_part(b) {
                    problems.extend(overlap_problem((a, ra), (b, rb)));
                }
            }
        }
        problems
    }

    /// The Material file or folder icon drawn on the last frame closest to the left of the
    /// text `label` and on its row (the leftmost such text: the sidebar's before the inspector's).
    /// A path list draws the folders apart from the name: `label` is the name.
    fn file_icon_of(&self, label: &str) -> Option<&'static str> {
        let text = self
            .texts
            .iter()
            .filter(|hit| hit.text == label && hit.clip.contains(hit.center))
            .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))?;
        self.icons
            .iter()
            .filter(|icon| {
                (icon.center.y - text.center.y).abs() < 6.0
                    && icon.center.x < text.rect.left()
                    && icon.center.x > text.rect.left() - 120.0
            })
            .max_by(|a, b| a.center.x.total_cmp(&b.center.x))
            .and_then(|icon| icon.file_icon)
    }

    /// Whether the icon `glyph` is drawn inside `area` on the last frame.
    fn icon_in(&self, glyph: char, area: Rect) -> bool {
        self.icons
            .iter()
            .any(|icon| icon.glyph == glyph && area.contains(icon.center))
    }

    /// Clicks *Discard all* of the Unstaged list, in whichever form its header's width gives it
    /// (*Discard all*, *Discard*, the icon and *All*: the labels are measured).
    fn click_discard_all(&mut self) {
        let label = ["Discard all", "Discard", "\u{E4F6} All"]
            .into_iter()
            .find(|label| self.has(label))
            .unwrap_or_else(|| panic!("no Discard all; visible: {:?}", self.visible_labels()));
        self.click_label(label);
    }

    fn click_label(&mut self, label: &str) {
        let pos = self.target(label).unwrap_or_else(|| {
            panic!("no visible `{label}`; visible: {:?}", self.visible_labels())
        });
        self.click(pos);
    }

    /// The window titled `title` (its accessibility node covers all of it), and the widgets
    /// drawn inside it.
    fn window(&self, title: &str) -> Option<(Rect, Vec<Widget>)> {
        let rect = self
            .widgets
            .iter()
            .find(|w| w.role == Role::Window && w.label == title)?
            .rect;
        let inside = self
            .widgets
            .iter()
            .filter(|w| w.role != Role::Window && rect.contains(w.center))
            .cloned()
            .collect();
        Some((rect, inside))
    }

    /// Panics when the window titled `title` reaches past an edge of the screen: what is past
    /// it can't be seen or clicked, and a dialog taller than a small window or a high zoom
    /// (review 2026-11-18, M28) hid its buttons there.
    fn assert_window_on_screen(&self, title: &str, step: &str) {
        let Some((rect, _)) = self.window(title) else {
            panic!(
                "no window `{title}` {step}; visible: {:?}",
                self.visible_labels()
            );
        };
        let screen = self.ctx.content_rect();
        // Half a point for rounding: a window egui keeps inside the screen ends on its edge.
        let past = [
            ("left", screen.left() - rect.left()),
            ("top", screen.top() - rect.top()),
            ("right", rect.right() - screen.right()),
            ("bottom", rect.bottom() - screen.bottom()),
        ]
        .into_iter()
        .filter(|(_, by)| *by > 0.5)
        .map(|(edge, by)| format!("{by:.0} pt past the {edge} edge"))
        .collect::<Vec<_>>();
        assert!(
            past.is_empty(),
            "`{title}` leaves the screen {step}: {} (window {rect:?}, screen {screen:?})",
            past.join(", ")
        );
    }

    /// Uses every control of the window titled `title` that changes a choice without running
    /// anything (each combo box: opened and another entry picked; each checkbox and switch:
    /// ticked and unticked), and after each step checks the window is still there whole: its
    /// height and at least half of its widgets, and inside the screen. A call that closes the
    /// wrong container (`popup::close` and `Ui::close`) folds a window down to its title bar;
    /// this finds it without knowing which control does it. `skip` names controls that would
    /// run something. Returns how many controls it used.
    fn exercise_window(&mut self, title: &str, skip: &[&str]) -> usize {
        self.settle_until_still();
        let (rect, inside) = self
            .window(title)
            .unwrap_or_else(|| panic!("no window `{title}`; visible: {:?}", self.visible_labels()));
        self.assert_window_on_screen(title, "when it opens");
        let (height, count) = (rect.height(), inside.len());
        let controls: Vec<Widget> = inside
            .into_iter()
            .filter(|w| {
                matches!(
                    w.role,
                    Role::ComboBox | Role::CheckBox | Role::Switch | Role::RadioButton
                )
            })
            .filter(|w| !skip.contains(&w.label.as_str()))
            .collect();
        let used = controls.len();
        let check = |d: &Driver, step: &str| {
            let Some((now, widgets)) = d.window(title) else {
                panic!(
                    "`{title}` is gone after {step}; visible: {:?}",
                    d.visible_labels()
                )
            };
            // A section a checkbox shows or hides changes the size; folded to the title bar
            // is a fraction of it.
            assert!(
                now.height() >= height * 0.5 && widgets.len() * 2 >= count,
                "`{title}` lost its contents after {step}: {:.0} px high with {} widgets, was {height:.0} px with {count}; visible: {:?}",
                now.height(),
                widgets.len(),
                d.visible_labels()
            );
            d.assert_window_on_screen(title, &format!("after {step}"));
        };
        for control in controls {
            let step = format!("using `{}`", control.label);
            match control.role {
                Role::ComboBox => {
                    let before: Vec<(String, Pos2)> = self
                        .widgets
                        .iter()
                        .map(|w| (w.label.clone(), w.center))
                        .collect();
                    self.click(control.center);
                    self.settle();
                    // The entries of the list just opened: what was not there before it, a
                    // row (a selectable label is a button), not a tooltip or its search field.
                    let entry = self
                        .widgets
                        .iter()
                        .rev()
                        .find(|w| {
                            matches!(w.role, Role::Button | Role::ListItem | Role::MenuItem)
                                && !before
                                    .iter()
                                    .any(|(l, c)| *l == w.label && (*c - w.center).length() < 1.0)
                        })
                        .map(|w| w.center);
                    match entry {
                        Some(pos) => self.click(pos),
                        None => self.key(Key::Escape, Modifiers::NONE),
                    }
                }
                _ => {
                    self.click(control.center);
                    self.settle_until_still();
                    check(self, &step);
                    self.click(control.center);
                }
            }
            self.settle_until_still();
            check(self, &step);
        }
        used
    }

    /// The title of the one window open over the main one (a dialog), if any.
    fn dialog_title(&self) -> Option<String> {
        let windows: Vec<&Widget> = self
            .widgets
            .iter()
            .filter(|w| w.role == Role::Window)
            .collect();
        match windows.as_slice() {
            [only] => Some(only.label.clone()),
            _ => None,
        }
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

/// What `git args` prints in `dir`.
/// Every value of `key` git reads in `dir`, one per line, with the file each comes from
/// (`git config --show-origin --get-all`): empty when it is set nowhere, which is not an error.
fn git_config_origins(dir: &Path, key: &str) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["config", "--show-origin", "--get-all", key])
        .output()
        .expect("run git");
    assert!(
        output.status.success() || output.status.code() == Some(1),
        "git config --get-all {key} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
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

fn head_hash(repo: &Path) -> String {
    git_stdout(repo, &["rev-parse", "HEAD"]).trim().to_string()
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

/// The local branches of `repo`, sorted.
fn local_branches(repo: &Path) -> Vec<String> {
    git_stdout(
        repo,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )
    .lines()
    .map(str::to_string)
    .collect()
}

/// A bare `origin.git` and `name`, a clone of it with `a.txt` committed as "base" and pushed to
/// `main`; returns both, the clone canonicalized.
fn origin_and_clone(area: &Path, name: &str) -> (PathBuf, PathBuf) {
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
    let me = clone_of(area, &origin, name);
    fs::write(me.join("a.txt"), "base\n").expect("write a.txt");
    git(&me, &["add", "."]);
    git(&me, &["commit", "-qm", "base"]);
    git(&me, &["push", "-q", "-u", "origin", "main"]);
    (origin, canonical_path(&me).expect("canonical clone"))
}

/// Clones `origin` into `area/name` with a test identity.
fn clone_of(area: &Path, origin: &Path, name: &str) -> PathBuf {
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
}

/// The branches and tags `origin` has, as `git ls-remote` would list them.
fn remote_refs(origin: &Path) -> Vec<String> {
    git_stdout(
        origin,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads",
            "refs/tags",
        ],
    )
    .lines()
    .map(str::to_string)
    .collect()
}

fn current_branch_is(name: &'static str) -> impl Fn(&CtrlGitApp) -> bool {
    move |app| app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some(name)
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

/// A repository whose checked-out commit has the branch `main`, another branch and a tag.
fn repo_with_three_labels_on_head(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["branch", "topic"]);
    git(&repo, &["tag", "v1.0"]);
    repo
}

/// Why the line holding `needle` is not shown clear of the find bar searching for it (the
/// query field holds `needle` alone), or `None` when it is.
fn line_under_the_find_bar(d: &Driver, needle: &str) -> Option<String> {
    let close = d
        .widgets
        .iter()
        .find(|w| w.label == "Close (Esc)")
        .map(|w| w.rect);
    let query = d.texts.iter().find(|t| t.text == needle).map(|t| t.rect);
    let (Some(close), Some(query)) = (close, query) else {
        return Some(format!("no find bar: {:?}", d.visible_labels()));
    };
    let bar = Rect::from_min_max(
        pos2(query.left() - 6.0, close.top() - 4.0),
        pos2(close.right() + 6.0, close.bottom() + 4.0),
    );
    // The merge tool shows the line in A, B and the output: the bar is over one of them.
    let lines: Vec<Rect> = d
        .texts
        .iter()
        .filter(|t| t.text != needle && t.text.contains(needle) && t.clip.contains(t.center))
        .map(|t| t.rect)
        .collect();
    if lines.is_empty() {
        return Some(format!("the line is not shown: {:?}", d.visible_labels()));
    }
    lines
        .iter()
        .find(|line| bar.intersects(**line))
        .map(|line| format!("the line ({line:?}) is under the find bar ({bar:?})"))
}

/// Moves the pointer without clicking, as hovering does.
fn hover(d: &mut Driver, pos: Pos2) {
    d.step(vec![Event::PointerMoved(pos)]);
    d.settle();
}

/// [`hover`] until egui shows a tooltip: the pointer rests for half a second.
fn hover_for_the_tooltip(d: &mut Driver, pos: Pos2) {
    hover(d, pos);
    for _ in 0..45 {
        d.step(Vec::new());
    }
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

/// An AI endpoint that holds each request it gets until the flag returned is set, then closes the
/// connection without an answer, so the request fails. A request is still under way when the test
/// looks at it, however late the frame after the click comes on a loaded machine (an address where
/// nothing listens refuses at once, and the failure could come back before the test looked).
/// Returns the endpoint's address (`127.0.0.1:<port>`) and the flag.
fn held_ai_endpoint() -> (String, std::sync::Arc<std::sync::atomic::AtomicBool>) {
    use std::io::{BufRead, BufReader, Read};
    use std::sync::atomic::Ordering;
    let released = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = released.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let flag = flag.clone();
            std::thread::spawn(move || {
                // The whole request read first: a close with bytes unread would be a reset.
                let mut reader = BufReader::new(stream.try_clone().expect("stream"));
                let mut length = 0usize;
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let mut body = vec![0; length];
                let _ = reader.read_exact(&mut body);
                while !flag.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                drop(stream);
            });
        }
    });
    (address, released)
}

/// A merge of `incoming` into `main` stopped on conflicts in `a.txt` and `b.txt`.
fn two_file_merge_conflict_repo(area: &Path) -> PathBuf {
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
    canonical_path(&repo).expect("canonicalize")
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

/// Where `needle` is drawn in its view, from 0 (top) to 1 (bottom), if it is in view.
fn place_in_view(d: &Driver, needle: &str) -> Option<f32> {
    d.texts
        .iter()
        .filter(|hit| hit.text.contains(needle))
        .map(|hit| (hit.rect.center().y - hit.clip.top()) / hit.clip.height())
        .find(|place| (0.0..=1.0).contains(place))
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

/// The settings the benchmarks start the app with: the defaults, with nothing that goes on the
/// network. A benchmark on a clone of a real repository fetched its remotes in the background
/// three seconds after it opened, and asked the hosting service for CI statuses, pull requests
/// and avatars, while it measured frames (review 2026-11-18, B22).
fn bench_config() -> CtrlGitConfig {
    CtrlGitConfig {
        auto_fetch_interval_minutes: 0,
        forge_ci_status: false,
        pull_requests_auto_load: false,
        avatars_download: false,
        update_check: false,
        ..CtrlGitConfig::default()
    }
}

/// The benchmarks start no hosting CLI (`gh`, `glab`: an empty `CTRLGIT_CLI_PATH`), and read
/// the repositories with no user or system git configuration, so their numbers compare between
/// machines: a `diff.algorithm=histogram` in the developer's config alone makes the 100k-line
/// diff take 8 s to read instead of 60 ms. Set `CTRLGIT_BENCH_USER_CONFIG=1` to measure with
/// the developer's git configuration.
fn isolate_bench_config() {
    #[cfg(not(feature = "heap-count"))]
    eprintln!("heap use is not counted (NaN): add `--features heap-count`");
    // SAFETY: the first thing a benchmark does, before it starts the app and its threads; the
    // benchmarks are run one at a time (`--ignored` with a filter).
    unsafe { std::env::set_var(ctrlgit_core::forge::CLI_PATH_ENV, "") };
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

/// Counts the heap bytes the test binary holds, so the benchmarks can tell what a view keeps.
/// Only with the `heap-count` feature: a global allocator is the whole binary's, and every
/// allocation of every test would go through one counter shared by all threads.
#[cfg(feature = "heap-count")]
struct CountingAlloc;

#[cfg(feature = "heap-count")]
static LIVE_BYTES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(feature = "heap-count")]
static PEAK_BYTES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(feature = "heap-count")]
unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        let live = LIVE_BYTES.fetch_add(layout.size(), std::sync::atomic::Ordering::Relaxed);
        PEAK_BYTES.fetch_max(live + layout.size(), std::sync::atomic::Ordering::Relaxed);
        unsafe { std::alloc::System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        LIVE_BYTES.fetch_sub(layout.size(), std::sync::atomic::Ordering::Relaxed);
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        let live = LIVE_BYTES.fetch_add(new_size, std::sync::atomic::Ordering::Relaxed);
        PEAK_BYTES.fetch_max(live + new_size, std::sync::atomic::Ordering::Relaxed);
        LIVE_BYTES.fetch_sub(layout.size(), std::sync::atomic::Ordering::Relaxed);
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

#[cfg(feature = "heap-count")]
#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

/// The heap the test binary holds, in MB; NaN without the `heap-count` feature.
fn live_mb() -> f64 {
    #[cfg(feature = "heap-count")]
    return LIVE_BYTES.load(std::sync::atomic::Ordering::Relaxed) as f64 / (1024.0 * 1024.0);
    #[cfg(not(feature = "heap-count"))]
    f64::NAN
}

/// The most heap the test binary held since [`reset_peak_mb`], in MB; NaN without the
/// `heap-count` feature.
fn peak_mb() -> f64 {
    #[cfg(feature = "heap-count")]
    return PEAK_BYTES.load(std::sync::atomic::Ordering::Relaxed) as f64 / (1024.0 * 1024.0);
    #[cfg(not(feature = "heap-count"))]
    f64::NAN
}

/// Starts [`peak_mb`] again from the heap held now.
fn reset_peak_mb() {
    #[cfg(feature = "heap-count")]
    PEAK_BYTES.store(
        LIVE_BYTES.load(std::sync::atomic::Ordering::Relaxed),
        std::sync::atomic::Ordering::Relaxed,
    );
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

/// A lock file a git stopped ten minutes ago left at `lock`.
fn leave_old_lock(lock: &Path) {
    let file = fs::File::create(lock).expect("leave a lock file");
    file.set_modified(SystemTime::now() - Duration::from_secs(600))
        .expect("age it");
}

/// The local jobs queued are done and the refresh after them has been read: the status says
/// how they went, after the check of what they left (`action_check`).
fn jobs_and_their_refresh_done(app: &CtrlGitApp) -> bool {
    app.local_jobs_pending == 0 && !app.is_refreshing && app.status_after_refresh.is_none()
}

fn has_unmerged_files(repo: &Path) -> bool {
    !git_stdout(repo, &["ls-files", "--unmerged"])
        .trim()
        .is_empty()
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

/// The status bar's Terminal, not the toolbar's one that opens the system terminal. Returns
/// once the drawer has slid all the way up: its tabs are where a click finds them.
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
    // Reopened over shells already running, the drawer is still sliding up here.
    d.settle_until_still();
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

/// `labels` in the order they read on screen, left to right, leaving out the ones not shown.
fn on_screen_order<'a>(d: &Driver, labels: &[&'a str]) -> Vec<&'a str> {
    let mut found: Vec<(f32, &str)> = labels
        .iter()
        .filter_map(|&label| Some((d.widget_matches(label).first()?.center.x, label)))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, label)| label).collect()
}

/// Whether `path` is staged in `repo`.
fn is_staged(repo: &Path, path: &str) -> bool {
    git_stdout(repo, &["diff", "--cached", "--name-only"])
        .lines()
        .any(|line| line == path)
}

/// Puts a folder's modification time back, as robocopy `/DCOPY:T`, an archive or `cp -a` do.
fn set_folder_mtime(dir: &Path, at: SystemTime) {
    #[cfg(windows)]
    let folder = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        fs::OpenOptions::new()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(dir)
    };
    #[cfg(not(windows))]
    let folder = fs::File::open(dir);
    folder
        .and_then(|folder| folder.set_modified(at))
        .expect("set the folder's mtime");
}

/// [`fixture_repo`] with git's untracked cache out of date (review 2026-11-20, section 1.1)
/// and a sparse index, so the refresh times `git status`: git listed `dir/old.txt` and saved it
/// in the index, the file was renamed `dir/new.txt` and the folder's mtime put back
/// (`core.trustctime=false`, as on Windows). `git status` lists `dir/old.txt`, which is gone.
fn stale_untracked_cache_repo(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    for (key, value) in [
        ("core.untrackedCache", "true"),
        ("core.trustctime", "false"),
        ("status.showUntrackedFiles", "all"),
        ("index.sparse", "true"),
    ] {
        git(&repo, &["config", key, value]);
    }
    let folder = repo.join("dir");
    fs::write(folder.join("old.txt"), "x\n").expect("write dir/old.txt");
    let then = SystemTime::now() - Duration::from_secs(3 * 24 * 3600);
    set_folder_mtime(&folder, then);
    // Twice, with the optional locks: the cache is written into the index.
    git(&repo, &["status", "--porcelain"]);
    git(&repo, &["status", "--porcelain"]);
    fs::rename(folder.join("old.txt"), folder.join("new.txt")).expect("rename dir/old.txt");
    set_folder_mtime(&folder, then);
    let stale = git_stdout(&repo, &["status", "--porcelain", "--untracked-files=all"]);
    assert!(
        stale.contains("?? dir/old.txt") && !stale.contains("dir/new.txt"),
        "the untracked cache must be out of date for this test to mean anything: {stale}"
    );
    repo
}

/// The untracked files the app lists in the working changes.
fn untracked_listed(app: &CtrlGitApp) -> Vec<String> {
    app.repo_state
        .as_ref()
        .map(|repo| {
            repo.working
                .unstaged
                .iter()
                .filter(|file| file.status == "?")
                .map(|file| file.path.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// A file or folder dropped on the window by [`Driver::drop_paths`]: only its path is read.
#[derive(Debug)]
struct DroppedPath(PathBuf);

impl egui::DroppedFile for DroppedPath {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|error| error.to_string())
    }
}

mod autostash;
mod autostash_config;
mod bench;
mod bin_refusals;
mod branch_drag_and_drop;
mod branches;
mod budgets;
mod changes;
mod ci;
mod commit_box;
mod commit_search;
mod compare;
mod config_file;
mod conflicts;
mod dialogs;
mod diffs;
mod double_clicks;
mod external_tools;
mod file_views;
mod graph;
mod graph_jump;
mod graph_shown;
mod half_done;
mod hidden_autostash;
mod hooks;
mod jobs;
mod kept_rows;
mod large_repos;
mod layout;
mod markdown;
mod markdown_limits;
mod menus;
mod merge_tool_window;
mod names_left;
mod open_state;
mod palette;
mod perf_report;
mod pull_request_window;
mod remote_tags;
mod remotes;
mod repo_management;
mod repos;
mod restore;
mod rewrite;
mod scrolling;
mod sections;
mod settings;
mod ssh;
mod stash;
mod stop_view;
mod stopped_operation;
mod submodules;
mod switched;
mod tools;
mod unread;
mod updates;
mod window_thread;
mod windows;
mod windows_pass;
mod written_messages;
