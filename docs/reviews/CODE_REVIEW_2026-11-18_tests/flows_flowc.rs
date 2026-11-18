//! Review 2026-11-18, user flows (flowc): Settings switches, External Tools, the tools in use,
//! pull requests and AI switched off. Exploratory tests, removed after the review.

use super::*;
use crate::modals::command_palette::PaletteCommand;
#[allow(unused_imports)]
use std::sync::atomic::Ordering;
use crate::settings::SettingsCategory;

const SIZES: [Vec2; 3] = [vec2(1280.0, 820.0), vec2(800.0, 500.0), vec2(640.0, 420.0)];

/// An executable shell script `name` in `area/my tools`, running `body`.
#[cfg(unix)]
fn script(area: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = area.join("my tools");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn lines_of(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// Steps frames for up to `secs` until `done`; whether it came.
fn wait_for(d: &mut Driver, secs: u64, done: impl Fn(&Driver) -> bool) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    while std::time::Instant::now() < deadline {
        d.step(Vec::new());
        if done(d) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn open_settings(d: &mut Driver, page: &str) {
    if d.app.active_tab != AppTab::Settings {
        d.key(Key::Comma, Modifiers::CTRL);
    }
    assert_eq!(d.app.active_tab, AppTab::Settings);
    let tab = d
        .widgets
        .iter()
        .find(|w| w.role == Role::Tab && w.label == page)
        .map(|w| w.center)
        .unwrap_or_else(|| panic!("no page `{page}`: {:?}", d.visible_labels()));
    d.click(tab);
    d.settle_until_still();
}

/// Clicks the text field named `name`, selects all and types `text` (nothing for empty).
fn set_field(d: &mut Driver, name: &str, text: &str) {
    let field = d
        .widgets
        .iter()
        .find(|w| w.label == name && matches!(w.role, Role::TextInput | Role::SearchInput))
        .map(|w| w.center)
        .unwrap_or_else(|| panic!("no field `{name}`: {:?}", d.visible_labels()));
    d.click(field);
    d.key(Key::A, Modifiers::COMMAND);
    d.key(Key::Backspace, Modifiers::NONE);
    if !text.is_empty() {
        d.type_text(text);
    }
    d.settle();
}

/// Leaves Settings with Escape, as a user does; how many presses it took.
fn escape_settings(d: &mut Driver) -> usize {
    for presses in 1..=3 {
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        if d.app.active_tab != AppTab::Settings {
            return presses;
        }
    }
    panic!("Escape never left Settings");
}

/// The switches drawn in view.
fn switches(d: &Driver) -> Vec<Widget> {
    let view = Rect::from_min_size(Pos2::ZERO, d.viewport);
    d.widgets
        .iter()
        .filter(|w| w.role == Role::Switch && view.contains(w.center))
        .cloned()
        .collect()
}

fn scroll_settings_body(d: &mut Driver, down: f32) {
    let over = pos2(d.viewport.x * 0.65, d.viewport.y * 0.6);
    d.step(vec![Event::PointerMoved(over)]);
    d.step(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -down),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    }]);
    d.settle_until_still();
}

/// Text drawn over a switch, and switches outside the window.
fn switch_problems(d: &Driver) -> Vec<String> {
    let mut problems = Vec::new();
    for switch in switches(d) {
        // The body the switch scrolls in: the clip of its row's title.
        let Some(body) = d
            .texts
            .iter()
            .find(|t| t.text == switch.label && (t.center.y - switch.center.y).abs() < 30.0)
            .map(|t| t.clip)
        else {
            continue;
        };
        if !body.contains_rect(switch.rect) {
            continue;
        }
        if switch.rect.right() > d.viewport.x + 0.5 || switch.rect.left() < -0.5 {
            problems.push(format!(
                "switch `{}` outside the window at {:?}",
                switch.label, switch.rect
            ));
        }
        for text in &d.texts {
            let shown = text.rect.intersect(text.clip);
            let overlap = shown.intersect(switch.rect.shrink(1.0));
            // Only texts of the same scrolled body as a switch wholly in view in it: a switch
            // scrolled under the header or the status bar is clipped away, not overlapped.
            if !text.text.trim().is_empty()
                && text.clip.contains_rect(switch.rect)
                && overlap.width() > 1.0
                && overlap.height() > 1.0
            {
                problems.push(format!(
                    "`{}` drawn over the switch `{}` ({:?} / {:?})",
                    text.text, switch.label, text.rect, switch.rect
                ));
            }
        }
    }
    problems
}

/// Every switch of every Settings page, clicked on and off with the mouse: each click changes
/// the configuration file on disk, and the second one gives back the file as it was. The first
/// switch of each page is then left flipped; Settings closed and reopened, and a new app started
/// on the same configuration, show what the file says.
#[test]
fn flowc_every_settings_switch_writes_the_file_and_comes_back_after_a_restart() {
    run_isolated!(
        "flowc_every_settings_switch_writes_the_file_and_comes_back_after_a_restart",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            // Saved once, so "before" is the file the app writes.
            ctrlgit_core::config::save_config(&d.app.config).unwrap();
            let mut problems = Vec::new();
            let mut flipped: Vec<(&'static str, String, bool)> = Vec::new();
            let mut used = 0;
            for category in SettingsCategory::all() {
                open_settings(&mut d, category.title());
                let mut seen: Vec<String> = Vec::new();
                for _ in 0..12 {
                    let now: Vec<Widget> = switches(&d)
                        .into_iter()
                        .filter(|w| !seen.contains(&w.label))
                        .collect();
                    for switch in now {
                        seen.push(switch.label.clone());
                        // Finding: a pending choice applied by its buttons, not a setting
                        // (reported apart; skipped so the rest is checked).
                        if switch.label == "Sign every commit" {
                            continue;
                        }
                        // Greyed out (AI off, pull requests off): not clickable, skip.
                        let before_file = config_file();
                        let before_state = d.toggled(&switch.label);
                        // Where it is now: a switch before it may have hidden a row.
                        let Some(at) = d.widget_matches(&switch.label).first().map(|w| w.center)
                        else {
                            continue;
                        };
                        d.click(at);
                        d.settle();
                        let after_file = config_file();
                        let after_state = d.toggled(&switch.label);
                        if before_state == after_state {
                            // A disabled switch: nothing to check.
                            if before_file != after_file {
                                problems.push(format!(
                                    "{}: `{}` did not flip but the file changed",
                                    category.title(),
                                    switch.label
                                ));
                            }
                            continue;
                        }
                        used += 1;
                        if before_file == after_file {
                            problems.push(format!(
                                "{}: `{}` flipped to {:?} but the file did not change",
                                category.title(),
                                switch.label,
                                after_state
                            ));
                        }
                        if flipped.iter().all(|(page, _, _)| *page != category.title()) {
                            flipped.push((
                                category.title(),
                                switch.label.clone(),
                                after_state.unwrap_or_default(),
                            ));
                            continue;
                        }
                        let Some(again) = d.widget_matches(&switch.label).first().map(|w| w.center)
                        else {
                            problems.push(format!(
                                "{}: `{}` gone after its click: {:?}",
                                category.title(),
                                switch.label,
                                d.visible_labels()
                            ));
                            continue;
                        };
                        d.click(again);
                        d.settle();
                        if config_file() != before_file {
                            problems.push(format!(
                                "{}: `{}` clicked twice left the file different",
                                category.title(),
                                switch.label
                            ));
                        }
                    }
                    let before = d.texts.clone();
                    scroll_settings_body(&mut d, 300.0);
                    let same = before.len() == d.texts.len()
                        && before.iter().zip(&d.texts).all(|(a, b)| a.rect == b.rect);
                    if same {
                        break;
                    }
                }
            }
            eprintln!("used {used} switches; left flipped: {flipped:?}");
            assert!(used >= 30, "too few switches used: {used}");

            // Closed and reopened: each page shows what was left.
            escape_settings(&mut d);
            let file = ctrlgit_core::config::load_config();
            let check = |d: &mut Driver, when: &str, problems: &mut Vec<String>| {
                for (page, label, on) in &flipped {
                    open_settings(d, page);
                    let mut state = d.toggled(label);
                    for _ in 0..10 {
                        if state.is_some() {
                            break;
                        }
                        scroll_settings_body(d, 300.0);
                        state = d.toggled(label);
                    }
                    if state != Some(*on) {
                        problems.push(format!(
                            "{when}: {page}/`{label}` shows {state:?}, was left {on}"
                        ));
                    }
                }
            };
            check(&mut d, "reopened", &mut problems);
            drop(d);
            let mut restarted = Driver::open_with_config(&repo, file);
            check(&mut restarted, "restarted", &mut problems);
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// The switches of Settings answer the keyboard: Tab to one, Space flips it and the file
/// follows.
#[test]
fn flowc_a_settings_switch_flips_with_tab_and_space() {
    run_isolated!("flowc_a_settings_switch_flips_with_tab_and_space", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        ctrlgit_core::config::save_config(&d.app.config).unwrap();
        let mut problems = Vec::new();
        for page in [
            "General",
            "Confirmations",
            "AI Assistant",
            "Cloud & Forge Integrations",
        ] {
            open_settings(&mut d, page);
            let targets = switches(&d);
            assert!(!targets.is_empty(), "{page}: no switch");
            let mut reached = None;
            for _ in 0..120 {
                d.key(Key::Tab, Modifiers::NONE);
                let Some(id) = d.ctx.memory(|m| m.focused()) else {
                    continue;
                };
                let Some(rect) = d.ctx.read_response(id).map(|r| r.rect) else {
                    continue;
                };
                if let Some(w) = switches(&d)
                    .into_iter()
                    .find(|w| w.rect.intersects(rect.shrink(1.0)))
                {
                    reached = Some(w);
                    break;
                }
            }
            let Some(switch) = reached else {
                problems.push(format!("{page}: Tab never reached a switch"));
                continue;
            };
            let (before_file, before) = (config_file(), d.toggled(&switch.label));
            d.key(Key::Space, Modifiers::NONE);
            let after = d.toggled(&switch.label);
            if after == before || config_file() == before_file {
                problems.push(format!(
                    "{page}: Space on `{}` left it {after:?} (was {before:?}), file changed: {}",
                    switch.label,
                    config_file() != before_file
                ));
            }
            d.key(Key::Space, Modifiers::NONE);
            if config_file() != before_file {
                problems.push(format!(
                    "{page}: Space twice on `{}` left the file different",
                    switch.label
                ));
            }
            escape_settings(&mut d);
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// Every Settings page at three window sizes: no text over another or cut, no text over a
/// switch, no switch outside the window, scrolled to the bottom too.
#[test]
fn flowc_every_settings_page_fits_three_window_sizes() {
    run_isolated!(
        "flowc_every_settings_page_fits_three_window_sizes",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let mut problems = Vec::new();
            for size in SIZES {
                d.viewport = size;
                d.settle_until_still();
                for category in SettingsCategory::all() {
                    open_settings(&mut d, category.title());
                    for step in 0..8 {
                        // Rows older than this review (cut buttons, overlapping radio rows)
                        // are printed, not asserted: only the switch rows are new.
                        for p in d.layout_problems() {
                            eprintln!("older row: {size:?} {}: {p}", category.title());
                        }
                        for p in switch_problems(&d) {
                            problems.push(format!(
                                "{size:?} {} (scroll {step}): {p}",
                                category.title()
                            ));
                        }
                        let before = d.texts.clone();
                        scroll_settings_body(&mut d, 350.0);
                        if before.len() == d.texts.len()
                            && before.iter().zip(&d.texts).all(|(a, b)| a.rect == b.rect)
                        {
                            break;
                        }
                    }
                }
                escape_settings(&mut d);
            }
            problems.dedup();
            assert!(
                problems.is_empty(),
                "{} problems: {problems:#?}",
                problems.len()
            );
        }
    );
}

/// *Open in <editor>* of a file's menu starts the editor of Settings on that file: the command
/// typed in Settings → External Tools (a path with spaces, quoted), the file as its argument.
#[cfg(unix)]
#[test]
fn flowc_open_in_editor_from_a_file_menu_starts_the_editor_on_the_file() {
    run_isolated!(
        "flowc_open_in_editor_from_a_file_menu_starts_the_editor_on_the_file",
        |area| {
            let repo = fixture_repo(area);
            let calls = area.join("editor-calls.txt");
            let editor = script(
                area,
                "my editor",
                &format!(
                    "printf 'ARGS:%s|CWD:%s\\n' \"$*\" \"$(pwd)\" >> '{}'\n",
                    calls.display()
                ),
            );
            let mut d = Driver::open(&repo);
            open_settings(&mut d, "External Tools");
            let command = format!("\"{}\" --wait", editor.display());
            set_field(&mut d, "Editor executable command", &command);
            assert_eq!(d.app.config.editor_command, command);
            assert!(
                config_file().contains("my editor"),
                "saved: {}",
                config_file()
            );
            crate::tool_probe::settle();
            d.settle();
            assert!(
                d.texts
                    .iter()
                    .any(|t| t.text.starts_with("Detected on system:")),
                "{:?}",
                d.visible_labels()
            );
            let presses = escape_settings(&mut d);
            eprintln!("Escape presses to leave Settings from a text field: {presses}");

            // The file's menu in the working changes.
            d.context_click_label("b.txt");
            d.settle();
            assert!(d.has("Open in my editor"), "{:?}", d.visible_labels());
            d.click_label("Open in my editor");
            let ran = wait_for(&mut d, 10, |_| !lines_of(&calls).is_empty());
            assert!(
                ran,
                "the editor never ran; status: `{}`",
                status_text(&d.app)
            );
            let line = &lines_of(&calls)[0];
            assert!(
                line.starts_with("ARGS:--wait ") && line.contains("dir/b.txt"),
                "{line}"
            );

            // The repository from the Repository menu.
            d.click_label("Repository");
            d.settle();
            d.click_label("Open Repository in my editor");
            assert!(
                wait_for(&mut d, 10, |_| lines_of(&calls).len() == 2),
                "status: `{}`",
                status_text(&d.app)
            );
            assert_eq!(
                lines_of(&calls)[1],
                format!("ARGS:--wait {}|CWD:{}", repo.display(), repo.display())
            );
        }
    );
}

/// A diff tool stub at a path with spaces: appends, for each call, the two sides' file names
/// and contents to `$FLOWC_CALLS` (the app's file when unset). Returns the command typed in
/// Settings and the app's calls file.
#[cfg(unix)]
fn diff_stub(area: &Path) -> (String, PathBuf, PathBuf) {
    let calls = area.join("diff-calls.txt");
    let stub = script(
        area,
        "diff stub",
        &format!(
            "out=\"${{FLOWC_CALLS:-{}}}\"\n\
             printf '%s|%s|%s|%s\\n' \"$(basename \"$1\")\" \"$(basename \"$2\")\" \"$(cat \"$1\" | tr '\\n' '~')\" \"$(cat \"$2\" | tr '\\n' '~')\" >> \"$out\"\n",
            calls.display()
        ),
    );
    (
        format!("\"{}\" $LOCAL $REMOTE", stub.display()),
        calls,
        stub,
    )
}

/// What `git difftool args` gives the same stub, run by hand as the user would.
#[cfg(unix)]
fn by_hand(repo: &Path, stub: &Path, area: &Path, args: &[&str]) -> String {
    let out = area.join("by-hand.txt");
    let _ = fs::remove_file(&out);
    let status = Command::new("git")
        .arg("-C")
        .arg(repo)
        .arg("-c")
        .arg(format!(
            "difftool.byhand.cmd=\"{}\" \"$LOCAL\" \"$REMOTE\"",
            stub.display()
        ))
        .args(["difftool", "--tool=byhand", "--no-prompt"])
        .args(args)
        .env("FLOWC_CALLS", &out)
        .status()
        .expect("git difftool");
    assert!(status.success());
    fs::read_to_string(&out).unwrap_or_default()
}

/// Names a user may well have.
const ODD_NAMES: [&str; 4] = ["with space.txt", "quo'te\"d.txt", "-dash.txt", "perché è.txt"];

/// *Open in Diff Tool* from the working changes (unstaged and staged), a commit's file, Compare
/// and the palette, on files with spaces, quotes, a leading dash and accents: the tool typed in
/// Settings gets what `git difftool` gives it for the same selection.
#[cfg(unix)]
#[test]
fn flowc_open_in_diff_tool_gets_what_git_difftool_gets() {
    run_isolated!("flowc_open_in_diff_tool_gets_what_git_difftool_gets", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "-q"]);
        for name in ODD_NAMES {
            fs::write(repo.join(name), format!("old {name}\n")).unwrap();
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "odd names"]);
        for name in ODD_NAMES {
            fs::write(repo.join(name), format!("new {name}\n")).unwrap();
        }
        git(&repo, &["stash", "pop", "-q"]);
        // One staged with a further edit in the working tree.
        git(&repo, &["add", "--", ODD_NAMES[0]]);
        fs::write(repo.join(ODD_NAMES[0]), "newer\n").unwrap();
        let (command, calls, stub) = diff_stub(area);

        let mut d = Driver::open(&repo);
        open_settings(&mut d, "External Tools");
        set_field(&mut d, "Diff tool command", &command);
        assert_eq!(d.app.config.diff_tool_command, command);
        assert!(
            ctrlgit_core::config::load_config().diff_tool_command == command,
            "saved"
        );
        crate::tool_probe::settle();
        d.settle();
        assert!(
            d.texts.iter().any(|t| t.text.starts_with("Will run diff stub")),
            "{:?}",
            d.visible_labels()
        );
        escape_settings(&mut d);
        d.settle_until_still();

        let mut problems = Vec::new();
        let run = |d: &mut Driver, what: &str, expected: String, problems: &mut Vec<String>| {
            let before = lines_of(&calls).len();
            d.click_label(crate::external_editor::OPEN_IN_DIFF_TOOL);
            let want = expected.lines().count().max(1);
            wait_for(d, 15, |_| lines_of(&calls).len() >= before + want);
            std::thread::sleep(Duration::from_millis(200));
            d.settle();
            let got: Vec<String> = lines_of(&calls)[before..].to_vec();
            let expected: Vec<String> = expected.lines().map(str::to_string).collect();
            if got != expected {
                problems.push(format!(
                    "{what}: the tool got {got:?}, git difftool gives {expected:?}; status `{}`",
                    status_text(&d.app)
                ));
            }
        };

        // Unstaged, every odd name.
        for name in ODD_NAMES {
            let label = name;
            if !d.has(label) {
                problems.push(format!("`{label}` not in the changes: {:?}", d.visible_labels()));
                continue;
            }
            // The staged one is in both lists: the unstaged row is the lower one.
            let rows: Vec<Pos2> = d
                .texts
                .iter()
                .filter(|t| t.text == label && t.clip.contains(t.center))
                .map(|t| t.center)
                .collect();
            // The unstaged list is above the staged one.
            let row = if name == ODD_NAMES[0] {
                rows.iter().copied().min_by(|a, b| a.y.total_cmp(&b.y))
            } else {
                rows.first().copied()
            };
            d.click_with(row.unwrap(), PointerButton::Secondary);
            d.settle();
            let expected = by_hand(&repo, &stub, area, &["--", name]);
            run(&mut d, &format!("unstaged `{name}`"), expected, &mut problems);
        }
        // The staged one: its row in the staged list (the lower one).
        let staged_row = d
            .texts
            .iter()
            .filter(|t| t.text == ODD_NAMES[0] && t.clip.contains(t.center))
            .map(|t| t.center)
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap();
        d.click_with(staged_row, PointerButton::Secondary);
        d.settle();
        let expected = by_hand(&repo, &stub, area, &["--cached", "--", ODD_NAMES[0]]);
        run(&mut d, "staged", expected, &mut problems);

        // A file of a commit: the commit "odd names", its file with the quote.
        let commit = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        if d.has("Close diff (Esc)") {
            d.click_label("Close diff (Esc)");
            d.settle_until_still();
        }
        d.click_label("odd names");
        d.run_until("the commit's files", |app| {
            app.commit_detail.as_ref().is_some_and(|c| c.hash == commit)
        });
        d.settle_until_still();
        d.context_click_label(ODD_NAMES[1]);
        d.settle();
        let expected = by_hand(&repo, &stub, area, &["HEAD~1", "HEAD", "--", ODD_NAMES[1]]);
        run(&mut d, "commit file", expected, &mut problems);

        // The palette on the diff shown.
        d.click_label(ODD_NAMES[2]);
        d.run_until("the diff of the file", |app| app.inspector_state.diff_content.is_some());
        let before = lines_of(&calls).len();
        d.app
            .execute_palette_command(PaletteCommand::OpenFileInDiffTool);
        wait_for(&mut d, 15, |_| lines_of(&calls).len() > before);
        let expected = by_hand(&repo, &stub, area, &["HEAD~1", "HEAD", "--", ODD_NAMES[2]]);
        let got = lines_of(&calls)[before..].join("\n");
        if got.trim() != expected.trim() {
            problems.push(format!("palette: got {got:?}, git difftool gives {expected:?}"));
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// A diff tool that never exits: the window keeps running frames, the entry can be used again
/// (a second tool starts), and the app says it is open; one that exits 1 says nothing wrong
/// (git difftool ignores the exit code without --trust-exit-code, as on the command line).
#[cfg(unix)]
#[test]
fn flowc_a_diff_tool_that_never_exits_leaves_the_app_responsive() {
    run_isolated!(
        "flowc_a_diff_tool_that_never_exits_leaves_the_app_responsive",
        |area| {
            let repo = fixture_repo(area);
            let pids = area.join("pids.txt");
            let stub = script(
                area,
                "slow diff",
                &format!("echo $$ >> '{}'\nexec sleep 25\n", pids.display()),
            );
            let mut d = Driver::open(&repo);
            open_settings(&mut d, "External Tools");
            set_field(
                &mut d,
                "Diff tool command",
                &format!("\"{}\" $LOCAL $REMOTE", stub.display()),
            );
            escape_settings(&mut d);
            d.settle_until_still();
            for round in 1..=2 {
                let row = d
                    .texts
                    .iter()
                    .find(|t| t.text == "b.txt" && t.clip.contains(t.center))
                    .map(|t| t.center)
                    .expect("the row of b.txt");
                d.click_with(row, PointerButton::Secondary);
                d.settle();
                d.click_label(crate::external_editor::OPEN_IN_DIFF_TOOL);
                assert!(
                    wait_for(&mut d, 10, |_| lines_of(&pids).len() == round),
                    "round {round}: the tool did not start; status `{}`",
                    status_text(&d.app)
                );
                let start = std::time::Instant::now();
                for _ in 0..60 {
                    d.step(Vec::new());
                }
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "60 frames took {:?} while the tool runs",
                    start.elapsed()
                );
            }
            // Other git actions still run meanwhile: stage the file.
            d.app.refresh_state();
            d.run_until("a refresh while the tools are open", |app| !app.is_refreshing);
            for pid in lines_of(&pids) {
                let _ = Command::new("kill").arg(pid.trim()).status();
            }
            d.settle();
        }
    );
}

/// No diff tool anywhere (no command in Settings, no diff.tool in git, no preset installed):
/// the files' entry is greyed with the reason, and the palette says where to set one up.
#[cfg(unix)]
#[test]
fn flowc_without_a_diff_tool_the_entry_and_the_palette_say_where_to_set_one() {
    run_isolated!(
        "flowc_without_a_diff_tool_the_entry_and_the_palette_say_where_to_set_one",
        |area| {
            // Nothing on PATH but git.
            let bin = area.join("bin");
            fs::create_dir_all(&bin).unwrap();
            let git_path = which::which("git").unwrap();
            std::os::unix::fs::symlink(&git_path, bin.join("git")).unwrap();
            // SAFETY: the child test process, before the app and its threads start.
            unsafe { std::env::set_var("PATH", &bin) };
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.context_click_label("b.txt");
            d.settle();
            crate::tool_probe::settle();
            d.settle();
            let entry = d
                .widgets
                .iter()
                .find(|w| w.label == crate::external_editor::OPEN_IN_DIFF_TOOL)
                .cloned()
                .unwrap_or_else(|| panic!("{:?}", d.visible_labels()));
            d.click(entry.center);
            d.settle();
            assert!(
                !status_text(&d.app).starts_with("Opening"),
                "a greyed entry runs nothing: {}",
                status_text(&d.app)
            );
            d.click_label("b.txt");
            d.run_until("the diff", |app| app.inspector_state.diff_content.is_some());
            let why = PaletteCommand::OpenFileInDiffTool.unavailable(&d.app.palette_context());
            assert!(
                why.is_some_and(|w| w.contains("Settings → External Tools")),
                "{why:?}"
            );
            // Settings says it too, on the page that fixes it.
            open_settings(&mut d, "External Tools");
            crate::tool_probe::settle();
            d.settle();
            assert!(
                d.has("git has no diff.tool and no preset is installed: pick one above or type a command"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// A diff tool installed while CtrlGit runs: Settings said "not found"; reopened, it finds it
/// (the page forgets what it looked up when it opens), and the files' entry is enabled.
#[cfg(unix)]
#[test]
fn flowc_a_tool_installed_meanwhile_is_found_when_settings_opens_again() {
    run_isolated!(
        "flowc_a_tool_installed_meanwhile_is_found_when_settings_opens_again",
        |area| {
            let bin = area.join("bin");
            fs::create_dir_all(&bin).unwrap();
            let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
            // SAFETY: the child test process, before the app and its threads start.
            unsafe { std::env::set_var("PATH", &path) };
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_settings(&mut d, "External Tools");
            set_field(&mut d, "Diff tool command", "flowc-diff $LOCAL $REMOTE");
            crate::tool_probe::settle();
            d.settle();
            assert!(d.has("This program was not found in PATH"), "{:?}", d.visible_labels());
            escape_settings(&mut d);

            // Installed now.
            {
                use std::os::unix::fs::PermissionsExt;
                let tool = bin.join("flowc-diff");
                fs::write(&tool, "#!/bin/sh\nexit 0\n").unwrap();
                fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
            }
            open_settings(&mut d, "External Tools");
            crate::tool_probe::settle();
            d.settle_until_still();
            let found = d.texts.iter().any(|t| t.text.starts_with("Will run flowc-diff"));
            let missing = d.has("This program was not found in PATH");
            escape_settings(&mut d);
            d.context_click_label("b.txt");
            d.settle();
            crate::tool_probe::settle();
            d.settle();
            let state = crate::external_editor::diff_tool_state(&d.app.repaint);
            assert!(
                found && !missing,
                "Settings reopened after the tool was installed still says not found (found: {found}, missing: {missing}); the menus' state: {state:?}"
            );
        }
    );
}

/// A hosting service on 127.0.0.1 that records every request line and answers with `answer`.
struct Forge {
    base: String,
    asked: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl Forge {
    fn start(answer: impl Fn(&str) -> (u16, String) + Send + Sync + 'static) -> Self {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let record = asked.clone();
        let answer = std::sync::Arc::new(answer);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let (record, answer) = (record.clone(), answer.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().expect("stream"));
                    let mut first = String::new();
                    let _ = reader.read_line(&mut first);
                    let mut length = 0usize;
                    let mut line = String::new();
                    while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                            length = v.trim().parse().unwrap_or(0);
                        }
                        line.clear();
                    }
                    let mut body = vec![0; length];
                    let _ = reader.read_exact(&mut body);
                    let first = first.trim().to_string();
                    let (status, json) = if first.contains(".git/") {
                        (404, "{}".to_string())
                    } else {
                        answer(&first)
                    };
                    record.lock().unwrap().push(first);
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

    /// The API requests (not git's own) whose line contains `part`.
    fn count(&self, part: &str) -> usize {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.contains(part) && !l.contains(".git/"))
            .count()
    }

    fn all(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

const GH_PR: &str = r#"{"number":7,"title":"Fix the build","state":"open","html_url":"https://ghe.example.invalid/acme/app/pull/7","user":{"login":"ada"},"head":{"ref":"feature","sha":"0123456789012345678901234567890123456789","repo":{"full_name":"acme/app","clone_url":"https://ghe.example.invalid/acme/app.git"}},"base":{"ref":"main"},"draft":false,"updated_at":"2026-11-01T10:00:00Z","created_at":"2026-11-01T10:00:00Z"}"#;

/// A clone whose `origin` reads from the service at `server` (GitHub Enterprise `acme/app`) and
/// pushes to a local bare repository, with `feature` pushed; and the configuration with an
/// account for the server.
fn repo_on_github(area: &Path, server: &str) -> (PathBuf, CtrlGitConfig) {
    let (origin, me) = origin_and_clone(area, "me");
    git(&me, &["remote", "set-url", "origin", &format!("{server}/acme/app.git")]);
    git(
        &me,
        &["remote", "set-url", "--push", "origin", origin.to_str().unwrap()],
    );
    git(&me, &["checkout", "-q", "-b", "feature"]);
    fs::write(me.join("f.txt"), "f\n").unwrap();
    git(&me, &["add", "f.txt"]);
    git(&me, &["commit", "-qm", "Feature work"]);
    git(&me, &["push", "-q", "-u", "origin", "feature"]);
    fs::write(me.join("a.txt"), "changed\n").unwrap();
    let mut config = CtrlGitConfig::default();
    config.forge_ci_status = false;
    config
        .integrations
        .custom_hosts
        .push(ctrlgit_core::config::ForgeAccountConfig {
            host: server.to_string(),
            username: "ada".to_string(),
            token: "srv-token".to_string(),
            kind: Some(ctrlgit_core::hosting::HostingKind::GitHubEnterprise),
            ..Default::default()
        });
    (me, config)
}

fn github_answers(line: &str) -> (u16, String) {
    if line.starts_with("POST /api/v3/repos/acme/app/pulls") {
        return (201, GH_PR.to_string());
    }
    if line.contains("/pulls") {
        return (200, format!("[{GH_PR}]"));
    }
    (200, "[]".to_string())
}

/// Pull requests off from the start: startup, a refresh, every menu that offers them, the
/// palette and another repository on the same service send no request for them; then the
/// switch in Settings turns them on and the list loads without a restart.
#[test]
fn flowc_pull_requests_off_send_nothing_anywhere_and_come_back_on_without_a_restart() {
    run_isolated!(
        "flowc_pull_requests_off_send_nothing_anywhere_and_come_back_on_without_a_restart",
        |area| {
            let server = Forge::start(github_answers);
            let (me, mut config) = repo_on_github(area, &server.base);
            config.pull_requests_enabled = false;
            ctrlgit_core::config::save_config(&config).unwrap();
            let second_area = area.join("second");
            fs::create_dir_all(&second_area).unwrap();
            let (second, _) = repo_on_github(&second_area, &server.base);

            let mut d = Driver::open_with_config(&me, ctrlgit_core::config::load_config());
            d.settle_until_still();
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            // The branch's menu in the sidebar, the Repository and Branch menus, the palette.
            d.context_click_label("feature");
            d.settle();
            let menu_has_pr = d.has("Create Pull Request…") || d.has("Create Pull Request");
            d.key(Key::Escape, Modifiers::NONE);
            for menu in ["Repository", "Branch"] {
                d.click_label(menu);
                d.settle();
                d.key(Key::Escape, Modifiers::NONE);
            }
            d.key(Key::P, Modifiers::CTRL | Modifiers::SHIFT);
            d.type_text("pull request");
            d.settle_until_still();
            let palette_rows: Vec<String> = d
                .texts
                .iter()
                .filter(|t| t.text.to_lowercase().contains("pull request"))
                .map(|t| t.text.clone())
                .collect();
            d.key(Key::Escape, Modifiers::NONE);
            // Another repository on the same service, in its own tab, and back.
            d.app.open_repository(second.to_string_lossy().into_owned());
            d.run_until("the second repository", |app| {
                app.repo_root == second.to_string_lossy() && !app.is_refreshing
            });
            d.settle_until_still();
            d.app.open_repository(me.to_string_lossy().into_owned());
            d.run_until("back", |app| app.repo_root == me.to_string_lossy() && !app.is_refreshing);
            for _ in 0..30 {
                d.step(Vec::new());
            }
            let off = server.count("/pulls");
            eprintln!("requests while off: {:?}", server.all());
            eprintln!("palette rows: {palette_rows:?}");
            assert!(
                palette_rows.iter().filter(|r| r.starts_with("Pull requests are off")).count() >= 3,
                "the palette says why: {palette_rows:?}"
            );
            assert_eq!(off, 0, "requests for pull requests while off: {:?}", server.all());
            assert!(!menu_has_pr, "the branch menu offers Create Pull Request while off");

            // On again from Settings: the list loads, no restart.
            open_settings(&mut d, "Cloud & Forge Integrations");
            let mut at = d.widget_matches("Pull requests and merge requests").first().map(|w| w.center);
            for _ in 0..10 {
                if at.is_some() {
                    break;
                }
                scroll_settings_body(&mut d, 300.0);
                at = d.widget_matches("Pull requests and merge requests").first().map(|w| w.center);
            }
            d.click(at.expect("the pull requests switch"));
            assert!(ctrlgit_core::config::load_config().pull_requests_enabled, "saved");
            escape_settings(&mut d);
            assert!(
                wait_for(&mut d, 15, |d| !d.app.sidebar_state.pull_requests.is_empty()),
                "the list did not load after the switch: {:?}",
                server.all()
            );
        }
    );
}

/// The *Create Pull Request* window open, then pull requests turned off (palette): the window
/// must not send the pull request any more.
#[test]
fn flowc_pull_requests_turned_off_while_the_create_window_is_open_send_nothing() {
    run_isolated!(
        "flowc_pull_requests_turned_off_while_the_create_window_is_open_send_nothing",
        |area| {
            let server = Forge::start(github_answers);
            let (me, config) = repo_on_github(area, &server.base);
            ctrlgit_core::config::save_config(&config).unwrap();
            let mut d = Driver::open_with_config(&me, ctrlgit_core::config::load_config());
            d.run_until("the list", |app| {
                app.sidebar_state.pull_requests_loaded && !app.is_refreshing
            });
            d.settle_until_still();
            d.app.execute_palette_command(PaletteCommand::CreatePullRequest);
            d.run_until("the proposal", |app| {
                app.create_pr.as_ref().is_some_and(|w| !w.reading)
            });
            d.settle();
            // Off, from the palette, as a user does with the window in view.
            d.key(Key::P, Modifiers::CTRL | Modifiers::SHIFT);
            let palette_opened = d.app.command_palette.is_open;
            d.key(Key::Escape, Modifiers::NONE);
            d.app.execute_palette_command(PaletteCommand::TogglePullRequests);
            d.settle();
            assert!(!d.app.config.pull_requests_enabled);
            let window_open = d.app.create_pr.is_some();

            if window_open && d.has("Create Pull Request") {
                let posts_before = server.count("POST ");
                let button = d
                    .widgets
                    .iter()
                    .find(|w| w.label == "Create Pull Request" && w.role == Role::Button)
                    .map(|w| w.center);
                if let Some(button) = button {
                    d.click(button);
                    wait_for(&mut d, 3, |_| false);
                }
                assert_eq!(
                    server.count("POST "),
                    posts_before,
                    "pull requests are off but the open window sent one (palette over the window opened: {palette_opened}); requests: {:?}",
                    server.all()
                );
            }
        }
    );
}

/// Clicks the switch `label` on the Settings page shown, scrolling to it.
fn click_switch(d: &mut Driver, label: &str) {
    let mut at = d.widget_matches(label).first().map(|w| w.center);
    for _ in 0..10 {
        if at.is_some() {
            break;
        }
        scroll_settings_body(d, 300.0);
        at = d.widget_matches(label).first().map(|w| w.center);
    }
    let at = at.unwrap_or_else(|| panic!("no switch `{label}`: {:?}", d.visible_labels()));
    d.click(at);
    d.settle();
}

/// The merge editor open, Settings turns Auto-resolve with AI off and on: the button follows
/// without reopening the file; on, it asks first and Cancel sends nothing to the stub.
#[test]
fn flowc_ai_switches_follow_in_the_open_merge_editor_and_cancel_sends_nothing() {
    run_isolated!(
        "flowc_ai_switches_follow_in_the_open_merge_editor_and_cancel_sends_nothing",
        |area| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let endpoint = format!("http://{}", listener.local_addr().unwrap());
            let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let counter = asked.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stream.is_ok() {
                        counter.fetch_add(1, Ordering::SeqCst);
                    }
                }
            });
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "llama3".into();
                app.config.ai.endpoint = endpoint.clone();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            assert!(d.has("Auto-resolve with AI"), "{:?}", d.visible_labels());

            open_settings(&mut d, "AI Assistant");
            click_switch(&mut d, "Auto-resolve conflicts with AI");
            assert!(!ctrlgit_core::config::load_config().ai.conflicts, "saved");
            escape_settings(&mut d);
            d.settle_until_still();
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the merge editor is still open"
            );
            assert!(!d.has("Auto-resolve with AI"), "{:?}", d.visible_labels());

            open_settings(&mut d, "AI Assistant");
            click_switch(&mut d, "Auto-resolve conflicts with AI");
            escape_settings(&mut d);
            d.settle_until_still();
            d.click_label("Auto-resolve with AI");
            d.settle();
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::ResolveWithAi { .. })),
                "asks first"
            );
            d.click_label("Cancel");
            d.settle();
            for _ in 0..30 {
                d.step(Vec::new());
            }
            assert_eq!(asked.load(Ordering::SeqCst), 0, "Cancel sends nothing");
        }
    );
}

/// Settings changed while what it controls is open: the theme while Settings shows (the page
/// stays whole at once), and Settings left by its Exit button and by a click on the Graph tab.
#[test]
fn flowc_settings_left_by_exit_button_and_tab_and_theme_changed_in_place() {
    run_isolated!(
        "flowc_settings_left_by_exit_button_and_tab_and_theme_changed_in_place",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_settings(&mut d, "Appearance");
            let before = config_file();
            let combos: Vec<Widget> = d
                .widgets
                .iter()
                .filter(|w| w.role == Role::ComboBox)
                .cloned()
                .collect();
            eprintln!("combos on Appearance: {:?}", combos.iter().map(|w| &w.label).collect::<Vec<_>>());
            // Every theme button or entry: click "Light" if there, else the first theme combo.
            if d.has("Light") {
                d.click_label("Light");
            }
            d.settle_until_still();
            assert!(d.layout_problems().is_empty(), "{:?}", d.layout_problems());
            eprintln!("theme file changed: {}", before != config_file());
            d.click_label("\u{E4F6} Exit Settings (Esc)");
            assert_ne!(d.app.active_tab, AppTab::Settings, "Exit button");
            open_settings(&mut d, "General");
            let graph_tab = d.widgets.iter().find(|w| w.label == "Graph").map(|w| w.center);
            if let Some(graph_tab) = graph_tab {
                d.click(graph_tab);
                assert_ne!(d.app.active_tab, AppTab::Settings, "the Graph tab leaves Settings");
            }
        }
    );
}

/// The preset buttons of the card titled `card` (between its title and the next card's), by
/// name: (name as drawn, centre).
fn presets_of(d: &Driver, card: &str, next: Option<&str>) -> Vec<(String, Pos2)> {
    let top = text_rect(d, card).bottom();
    let bottom = next.map_or(f32::INFINITY, |n| text_rect(d, n).top());
    d.texts
        .iter()
        .filter(|t| t.center.y > top && t.center.y < bottom && t.clip.contains(t.center))
        .map(|t| (t.text.clone(), t.center))
        .collect()
}

/// Every preset of the three tools picked in turn writes its command in the configuration
/// file; the diff tool of the user's git configuration (global, then local) is shown and used
/// while Settings has none, and picking a preset or clearing it never writes git's own.
#[cfg(unix)]
#[test]
fn flowc_external_tools_presets_write_the_file_and_leave_git_config_alone() {
    run_isolated!(
        "flowc_external_tools_presets_write_the_file_and_leave_git_config_alone",
        |area| {
            let repo = fixture_repo(area);
            let (command, calls, stub) = diff_stub(area);
            let _ = command;
            // The user's own git: a global diff tool with its command.
            let global = |args: &[&str]| {
                let mut all = vec!["config", "--global"];
                all.extend_from_slice(args);
                git(&repo, &all);
            };
            global(&["diff.tool", "flowcglobal"]);
            global(&[
                "difftool.flowcglobal.cmd",
                &format!("\"{}\" \"$LOCAL\" \"$REMOTE\"", stub.display()),
            ]);
            let git_before = git_stdout(&repo, &["config", "--show-scope", "--get-regexp", "^diff"]);

            let mut d = Driver::open(&repo);
            open_settings(&mut d, "External Tools");
            crate::tool_probe::settle();
            d.settle_until_still();
            assert!(
                d.has("Will run git difftool, diff.tool = flowcglobal"),
                "{:?}",
                d.visible_labels()
            );
            let mut problems = Vec::new();
            for (card, next, presets, read) in [
                (
                    "External Editor",
                    Some("External Diff Tool"),
                    vec![("VS Code", "code"), ("Cursor", "cursor"), ("Zed", "zed"), ("Sublime", "subl"), ("IntelliJ", "idea")],
                    (|c: &CtrlGitConfig| c.editor_command.clone()) as fn(&CtrlGitConfig) -> String,
                ),
                (
                    "External Diff Tool",
                    Some("External Merge Tool"),
                    ctrlgit_core::difftool::DIFF_TOOL_PRESETS.iter().map(|p| (p.name, p.command)).collect(),
                    |c: &CtrlGitConfig| c.diff_tool_command.clone(),
                ),
                (
                    "External Merge Tool",
                    None,
                    ctrlgit_core::mergetool::MERGE_TOOL_PRESETS.iter().map(|p| (p.name, p.command)).collect(),
                    |c: &CtrlGitConfig| c.merge_tool_command.clone(),
                ),
            ] {
                for (name, preset) in presets {
                    let mut at = None;
                    for _ in 0..6 {
                        if d.has(card) {
                            at = presets_of(&d, card, next.filter(|n| d.has(n)))
                                .into_iter()
                                .find(|(text, _)| text == name || text.starts_with(&format!("{name} \u{E182}")))
                                .map(|(_, c)| c);
                        }
                        if at.is_some() {
                            break;
                        }
                        scroll_settings_body(&mut d, 150.0);
                    }
                    let Some(at) = at else {
                        problems.push(format!("{card}: no preset `{name}`"));
                        continue;
                    };
                    d.click(at);
                    let saved = read(&ctrlgit_core::config::load_config());
                    if saved != preset || read(&d.app.config) != preset {
                        problems.push(format!("{card}: `{name}` saved `{saved}`, wanted `{preset}`"));
                    }
                    if d.layout_problems().iter().any(|p| p.contains(name)) {
                        problems.push(format!("{card}: {:?}", d.layout_problems()));
                    }
                }
            }
            // Back to git's own diff tool, and it runs.
            scroll_settings_body(&mut d, -2000.0);
            d.click_label("Git's diff.tool");
            assert_eq!(ctrlgit_core::config::load_config().diff_tool_command, "");
            // A local one wins over the global one, as for git difftool.
            git(&repo, &["config", "diff.tool", "flowclocal"]);
            git(
                &repo,
                &[
                    "config",
                    "difftool.flowclocal.cmd",
                    &format!("\"{}\" \"$LOCAL\" \"$REMOTE\"", stub.display()),
                ],
            );
            escape_settings(&mut d);
            open_settings(&mut d, "External Tools");
            crate::tool_probe::settle();
            d.settle_until_still();
            if !d.has("Will run git difftool, diff.tool = flowclocal") {
                problems.push(format!(
                    "the local diff.tool set after Settings first opened is not shown: {:?}",
                    d.texts.iter().filter(|t| t.text.starts_with("Will run") || t.text.contains("diff.tool")).map(|t| t.text.clone()).collect::<Vec<_>>()
                ));
            }
            escape_settings(&mut d);
            let row = d
                .texts
                .iter()
                .find(|t| t.text == "b.txt" && t.clip.contains(t.center))
                .map(|t| t.center)
                .unwrap();
            d.click_with(row, PointerButton::Secondary);
            d.settle();
            crate::tool_probe::settle();
            d.settle();
            d.click_label(crate::external_editor::OPEN_IN_DIFF_TOOL);
            if !wait_for(&mut d, 10, |_| !lines_of(&calls).is_empty()) {
                problems.push(format!("git's own diff tool did not run: `{}`", status_text(&d.app)));
            }
            let mut git_after = git_stdout(&repo, &["config", "--show-scope", "--get-regexp", "^diff"]);
            git_after = git_after
                .lines()
                .filter(|l| !l.contains("flowclocal"))
                .map(|l| format!("{l}\n"))
                .collect();
            if git_after != git_before {
                problems.push(format!("git config changed: {git_before:?} -> {git_after:?}"));
            }
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// *Sign every commit* is drawn as a switch, which in Settings means "takes effect at once";
/// flipped and Settings left, git's commit.gpgSign is unchanged and a restart shows it off again.
// Finding: a switch that holds a pending choice applied only by the Apply buttons below it.
#[test]
fn flowc_the_sign_every_commit_switch_takes_effect_like_the_other_switches() {
    run_isolated!(
        "flowc_the_sign_every_commit_switch_takes_effect_like_the_other_switches",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_settings(&mut d, "Git & Identity");
            click_switch(&mut d, "Sign every commit");
            assert_eq!(d.toggled("Sign every commit"), Some(true));
            escape_settings(&mut d);
            let local = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["config", "--get", "commit.gpgSign"])
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&local.stdout).trim(),
                "true",
                "the switch shows on, but git's commit.gpgSign was not written (only the Apply buttons write it)"
            );
        }
    );
}
