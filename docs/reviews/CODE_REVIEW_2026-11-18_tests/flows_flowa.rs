//! Review 2026-11-18, user flows (flowa): the Markdown preview, its Mermaid diagrams and the
//! Material file icons, used as a user uses them. Exploratory tests, removed after the review.

use super::*;
use crate::modals::command_palette::PaletteCommand;

const SIZES: [Vec2; 3] = [vec2(1280.0, 820.0), vec2(800.0, 500.0), vec2(640.0, 420.0)];

fn preview_label() -> String {
    crate::keys::Shortcut::MarkdownPreview.hint("Preview")
}

fn source_label() -> String {
    crate::keys::Shortcut::MarkdownPreview.hint("Source")
}

/// A repository with `files` committed, and an untracked `scratch.txt` the driver waits for.
fn md_repo(area: &Path, name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let repo = area.join(name);
    fs::create_dir_all(&repo).expect("create repo");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    for (path, bytes) in files {
        let full = repo.join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("mkdir");
        }
        fs::write(full, bytes).expect("write file");
    }
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "docs"]);
    fs::write(repo.join("scratch.txt"), "draft\n").expect("write scratch.txt");
    canonical_path(&repo).expect("canonicalize")
}

fn readme() -> Vec<u8> {
    "# Flow Readme\n\nThe first paragraph.\n\n[the other page](OTHER.md)\n\n## Usage\n\nUse it.\n"
        .into()
}

/// The leftmost drawn text `label` (the Files sidebar's, before the inspector's).
fn leftmost(d: &Driver, label: &str) -> Option<Pos2> {
    d.texts
        .iter()
        .filter(|hit| hit.text == label && hit.clip.contains(hit.center))
        .map(|hit| hit.center)
        .min_by(|a, b| a.x.total_cmp(&b.x))
}

fn open_files_sidebar(d: &mut Driver) {
    if !d.has("README.md") || d.app.sidebar_state.repo_files.is_empty() {
        d.click_label("Files");
    }
    d.run_until("the repository files", |app| {
        !app.sidebar_state.repo_files.is_empty()
    });
    d.settle();
}

fn click_in_files(d: &mut Driver, name: &str) {
    let pos = leftmost(d, name)
        .unwrap_or_else(|| panic!("no `{name}` in Files; visible: {:?}", d.visible_labels()));
    d.click(pos);
    d.run_until("the file to open", |app| {
        app.editor_file_path
            .as_deref()
            .is_some_and(|p| p.ends_with(name))
            && app.editor_file_content.is_some()
    });
    d.settle_until_still();
}

/// The preview is on screen as drawn: its heading without the `#`, the switch saying so.
fn shows_preview(d: &Driver, heading: &str) -> bool {
    d.has(heading)
        && !d.has_text_starting_with(&format!("# {heading}"))
        && d.toggled(&preview_label()) == Some(true)
        && d.toggled(&source_label()) == Some(false)
}

fn shows_source(d: &Driver, heading: &str) -> bool {
    d.has_text_starting_with(&format!("# {heading}"))
        && d.toggled(&preview_label()) == Some(false)
        && d.toggled(&source_label()) == Some(true)
}

/// The file view is whole: its header's controls inside the window, nothing drawn over
/// anything else or squeezed.
fn assert_whole(d: &Driver, step: &str) {
    let viewport = Rect::from_min_size(Pos2::ZERO, d.viewport);
    for label in [
        preview_label(),
        source_label(),
        "Close Editor (Esc)".to_string(),
    ] {
        let found = d.widget_matches(&label);
        assert!(
            found.len() == 1 && viewport.contains_rect(found[0].rect),
            "after {step}: `{label}` is not drawn whole inside the window ({:?}); visible: {:?}",
            found.iter().map(|w| w.rect).collect::<Vec<_>>(),
            d.visible_labels()
        );
    }
    let problems = view_problems(d);
    assert!(problems.is_empty(), "after {step}: {problems:#?}");
}

/// The layout problems; below the app's minimum window (800x500) only those under the top bar,
/// which is not made for it.
fn view_problems(d: &Driver) -> Vec<String> {
    if d.viewport.x < 800.0 || d.viewport.y < 500.0 {
        text_problems(
            d.texts.iter().filter(|t| t.rect.top() > TOOLBAR_HEIGHT),
            &d.inputs,
        )
    } else {
        d.layout_problems()
    }
}

fn wait_preview(d: &mut Driver) {
    d.run_until("the preview to be read", |app| {
        app.markdown.kept_docs() >= 1
    });
    d.settle_until_still();
}

// ---------------------------------------------------------------------------------------------
// 1. The switch, by every way, ten times, across files, tabs and sizes.
// ---------------------------------------------------------------------------------------------

#[test]
fn flowa_the_preview_switch_round_trips_by_button_palette_and_shortcut_at_every_size() {
    run_isolated!(
        "flowa_the_preview_switch_round_trips_by_button_palette_and_shortcut_at_every_size",
        |area| {
            let repo = md_repo(
                area,
                "docs-a",
                &[
                    ("README.md", readme()),
                    ("OTHER.md", "# Other Page\n\nOther words.\n".into()),
                    ("notes.txt", "plain notes\n".into()),
                ],
            );
            let mut d = Driver::open(&repo);
            for size in SIZES {
                d.viewport = size;
                d.settle();
                open_files_sidebar(&mut d);
                click_in_files(&mut d, "README.md");
                if d.app.editor_preview {
                    wait_preview(&mut d);
                    assert!(shows_preview(&d, "Flow Readme"), "{size:?}");
                } else {
                    assert!(shows_source(&d, "Flow Readme"), "{size:?}");
                }
                for round in 0..10 {
                    let was = d.app.editor_preview;
                    match round % 3 {
                        0 => {
                            let label = if was { source_label() } else { preview_label() };
                            d.click_label(&label);
                        }
                        1 => {
                            d.app
                                .execute_palette_command(PaletteCommand::ToggleMarkdownPreview);
                            d.settle();
                        }
                        _ => {
                            d.key(Key::V, Modifiers::CTRL | Modifiers::SHIFT);
                        }
                    }
                    if !was {
                        wait_preview(&mut d);
                        assert!(
                            shows_preview(&d, "Flow Readme"),
                            "{size:?} round {round}: {:?}",
                            d.visible_labels()
                        );
                    } else {
                        d.settle_until_still();
                        assert!(shows_source(&d, "Flow Readme"), "{size:?} round {round}");
                    }
                    assert_whole(&d, &format!("{size:?} round {round}"));
                }
                // Leave it on the preview, then visit other files.
                if !d.app.editor_preview {
                    d.click_label(&preview_label());
                    wait_preview(&mut d);
                }
                if d.app.config.files_tree_view || leftmost(&d, "OTHER.md").is_some() {
                    click_in_files(&mut d, "OTHER.md");
                    wait_preview(&mut d);
                    assert!(shows_preview(&d, "Other Page"), "another .md: the preview");
                    assert_whole(&d, "another .md");
                }
                click_in_files(&mut d, "notes.txt");
                assert!(d.has("plain notes"), "a text file shows its text");
                assert!(
                    !d.has(&preview_label()),
                    "no Markdown switch for a text file"
                );
                click_in_files(&mut d, "README.md");
                wait_preview(&mut d);
                assert!(shows_preview(&d, "Flow Readme"), "back to the README");
                assert_whole(&d, "back to the README");
                // Closed and opened again.
                d.click_label("Close Editor (Esc)");
                assert!(d.app.editor_file_path.is_none());
                open_files_sidebar(&mut d);
                click_in_files(&mut d, "README.md");
                wait_preview(&mut d);
                assert!(shows_preview(&d, "Flow Readme"), "reopened");
            }

            // Another repository in a second tab, and back.
            let other = md_repo(area, "docs-b", &[("GUIDE.md", "# Guide B\n".into())]);
            d.viewport = SIZES[0];
            d.app.open_repository(other.display().to_string());
            d.run_until("the second repository", |app| {
                app.repo_root == other.display().to_string()
                    && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "GUIDE.md");
            wait_preview(&mut d);
            assert!(shows_preview(&d, "Guide B"), "the second tab's file");
            assert_whole(&d, "second tab");
            d.app.switch_to_repo_tab(0);
            d.run_until("the first repository", |app| {
                app.repo_root == repo.display().to_string()
                    && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "README.md");
            wait_preview(&mut d);
            assert!(shows_preview(&d, "Flow Readme"), "back in the first tab");
            assert_whole(&d, "first tab again");
        }
    );
}

// Finding: from the edit mode (or blame, or history) the *Preview* button needs two clicks:
// the first only turns off the hidden `editor_preview` flag.
#[test]
fn flowa_preview_clicked_while_editing_shows_the_preview_at_the_first_click() {
    run_isolated!(
        "flowa_preview_clicked_while_editing_shows_the_preview_at_the_first_click",
        |area| {
            let repo = md_repo(area, "docs", &[("README.md", readme())]);
            let mut d = Driver::open(&repo);
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "README.md");
            if !d.app.editor_preview {
                d.click_label(&preview_label());
            }
            wait_preview(&mut d);
            assert!(shows_preview(&d, "Flow Readme"));
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle_until_still();
            assert!(d.app.editor_edit_mode, "editing");
            assert_eq!(d.toggled(&preview_label()), Some(false));
            // The palette says the preview is on while the editor shows the source.
            let context = d.app.palette_context();
            let palette_state = PaletteCommand::ToggleMarkdownPreview.state(&context);
            d.click_label(&preview_label());
            d.settle_until_still();
            assert!(
                shows_preview(&d, "Flow Readme"),
                "one click on Preview from the edit mode shows the preview (editing: {}, preview flag: {}, palette said {palette_state:?})",
                d.app.editor_edit_mode,
                d.app.editor_preview
            );
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 2. Every construct, at every size, scrolled to the end.
// ---------------------------------------------------------------------------------------------

fn every_construct() -> String {
    let mut text = String::from(
        "# Every Construct\n\nIntro paragraph with **bold**, *italic*, `code` and ~~strike~~.\n\n",
    );
    text.push_str("## Lists\n\n- one\n  - nested two\n    - nested three\n- four\n\n1. first\n2. second\n\n- [ ] task open\n- [x] task done\n\n");
    text.push_str("## Wide Table\n\n|");
    for c in 0..24 {
        text.push_str(&format!(" Column{c:02} |"));
    }
    text.push_str("\n|");
    for _ in 0..24 {
        text.push_str("---|");
    }
    text.push_str("\n|");
    for c in 0..24 {
        text.push_str(&format!(" cell{c:02}value |"));
    }
    text.push_str("\n\n## Code\n\n```rust\n");
    text.push_str(&format!(
        "fn main() {{ let x = \"{}\"; }}\n",
        "y".repeat(400)
    ));
    for i in 0..60 {
        text.push_str(&format!("    let line_{i} = {i};\n"));
    }
    text.push_str("```\n\n```\nno language here\n```\n\n");
    text.push_str("> A quote\n>\n> > nested quote\n\n");
    text.push_str("![the logo](logo.png)\n\n![a missing picture](missing.png)\n\n![outside](../outside.png)\n\n![remote](https://example.com/x.png)\n\n");
    text.push_str("<div align=\"center\"><b>html block</b></div>\n\n");
    text.push_str("A footnote here.[^1]\n\n[^1]: The footnote text.\n\n");
    text.push_str(&format!(
        "Long word: {}\n\n",
        "Supercalifragilistic".repeat(12)
    ));
    for i in 0..40 {
        text.push_str(&format!("Filler paragraph number {i}.\n\n"));
    }
    text.push_str("THE LAST LINE\n");
    text
}

/// Scrolls the preview down with the wheel until `done` or it no longer moves.
fn wheel_down_until(d: &mut Driver, at: Pos2, done: impl Fn(&Driver) -> bool) -> bool {
    d.step(vec![Event::PointerMoved(at)]);
    for _ in 0..200 {
        if done(d) {
            return true;
        }
        let before = d.app.markdown.view.top_block();
        d.step(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -300.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]);
        for _ in 0..6 {
            d.step(Vec::new());
        }
        if d.app.markdown.view.top_block() == before && done(d) {
            return true;
        }
    }
    done(d)
}

/// Wheels the preview up until its first heading shows.
fn wheel_to_top(d: &mut Driver) {
    let at = pos2(d.viewport.x * 0.7, d.viewport.y * 0.6);
    d.step(vec![Event::PointerMoved(at)]);
    for _ in 0..100 {
        if d.has("Every Construct") {
            break;
        }
        d.step(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, 3000.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]);
        for _ in 0..10 {
            d.step(Vec::new());
        }
    }
    d.settle_until_still();
}

/// The rect of the preview's body: below the header, right of the sidebar (where the heading
/// is drawn), to the window's right edge.
fn preview_point(d: &Driver) -> Pos2 {
    let viewport = Rect::from_min_size(Pos2::ZERO, d.viewport);
    let heading = d
        .texts
        .iter()
        .find(|hit| hit.text == "Every Construct")
        .map(|hit| hit.rect)
        .unwrap_or_else(|| {
            panic!(
                "no heading at {:?} (preview {}, top block {:?}, docs {}); visible: {:?}",
                d.viewport,
                d.app.editor_preview,
                d.app.markdown.view.top_block(),
                d.app.markdown.kept_docs(),
                d.visible_labels()
            )
        });
    pos2(
        heading.left() + 40.0,
        (heading.bottom() + viewport.bottom()) / 2.0,
    )
}

#[test]
fn flowa_every_construct_is_drawn_and_reachable_at_every_size() {
    run_isolated!(
        "flowa_every_construct_is_drawn_and_reachable_at_every_size",
        |area| {
            fs::write(area.join("outside.png"), png((4, 4), [200, 0, 0])).unwrap();
            let repo = md_repo(
                area,
                "docs",
                &[
                    ("EVERY.md", every_construct().into_bytes()),
                    ("logo.png", png((6, 3), [20, 120, 220])),
                ],
            );
            let mut d = Driver::open(&repo);
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "EVERY.md");
            if !d.app.editor_preview {
                d.click_label(&preview_label());
            }
            let mut failures = Vec::new();
            for size in SIZES {
                d.viewport = size;
                wait_preview(&mut d);
                wheel_to_top(&mut d);
                assert_whole(&d, &format!("{size:?} top"));
                let at = preview_point(&d);
                let mut seen_last_cell = false;
                let mut problems = Vec::new();
                let reached = wheel_down_until(&mut d, at, |d| d.has("THE LAST LINE"));
                // Walk again from the top, collecting what each screen shows.
                wheel_to_top(&mut d);
                d.step(vec![Event::PointerMoved(at)]);
                for _ in 0..80 {
                    d.settle();
                    let viewport = Rect::from_min_size(Pos2::ZERO, d.viewport);
                    if let Some(cell) = d.texts.iter().find(|t| t.text == "cell23value") {
                        let visible = cell.rect.intersect(cell.clip).intersect(viewport);
                        if visible.width() >= cell.rect.width() - 1.0 {
                            seen_last_cell = true;
                        }
                    }
                    // A code block's *Copy* covers its first line while hovered, on purpose.
                    for problem in view_problems(&d)
                        .into_iter()
                        .filter(|p| !p.contains("overlaps `Copy`"))
                    {
                        if !problems.contains(&problem) {
                            problems.push(problem);
                        }
                    }
                    if d.has("THE LAST LINE") {
                        break;
                    }
                    d.step(vec![Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, -200.0),
                        phase: egui::TouchPhase::Move,
                        modifiers: Modifiers::NONE,
                        source: egui::MouseWheelSource::Wheel,
                    }]);
                }
                if !reached {
                    failures.push(format!("{size:?}: the wheel never reaches THE LAST LINE"));
                }
                if !seen_last_cell {
                    failures.push(format!(
                        "{size:?}: the 24th column of the wide table is never fully on screen"
                    ));
                }
                if !problems.is_empty() {
                    failures.push(format!("{size:?}: {problems:#?}"));
                }
            }
            // The window resized while the preview is open: still whole.
            d.viewport = vec2(1280.0, 820.0);
            d.settle_until_still();
            d.viewport = vec2(700.0, 450.0);
            d.settle_until_still();
            assert_whole(&d, "resized");
            assert!(failures.is_empty(), "{failures:#?}");
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 3. Links: a script is opened as text, never run.
// ---------------------------------------------------------------------------------------------

#[test]
fn flowa_links_to_scripts_and_folders_open_nothing_that_runs() {
    run_isolated!(
        "flowa_links_to_scripts_and_folders_open_nothing_that_runs",
        |area| {
            let marker = area.join("RAN");
            let script = format!("#!/bin/sh\ntouch '{}'\n", marker.display());
            let repo = md_repo(
                area,
                "docs",
                &[
                    (
                        "README.md",
                        "# Links Page\n\n[run the script](tools/run.sh)\n\n[a windows script](tools/run.bat)\n\n[the folder](tools/)\n\n[the guide](docs/GUIDE.md#second)\n\n[no such](docs/NOPE.md)\n\n[web](https://example.com/a)\n\n[mail](mailto:a@example.invalid)\n\n[js](javascript:alert(1))\n"
                            .into(),
                    ),
                    ("tools/run.sh", script.clone().into_bytes()),
                    ("tools/run.bat", b"@echo off\r\ncalc.exe\r\n".to_vec()),
                    (
                        "docs/GUIDE.md",
                        format!("# Guide Top\n\n{}## Second\n\nSecond part.\n", "Fill.\n\n".repeat(80))
                            .into_bytes(),
                    ),
                ],
            );
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(repo.join("tools/run.sh"), fs::Permissions::from_mode(0o755))
                    .unwrap();
            }
            let mut d = Driver::open(&repo);
            let _ = crate::external::take_opened();
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "README.md");
            if !d.app.editor_preview {
                d.click_label(&preview_label());
            }
            wait_preview(&mut d);

            d.click_label("run the script");
            d.settle_until_still();
            assert_eq!(d.app.editor_file_path.as_deref(), Some("tools/run.sh"));
            assert!(d.has_text_starting_with("#!/bin/sh"), "its text");
            assert!(!marker.exists(), "never run");
            assert!(crate::external::take_opened().is_empty());
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("back", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            wait_preview(&mut d);
            assert!(shows_preview(&d, "Links Page"), "back to the preview");
            assert_whole(&d, "back from the script");

            d.click_label("a windows script");
            d.settle_until_still();
            assert_eq!(d.app.editor_file_path.as_deref(), Some("tools/run.bat"));
            assert!(crate::external::take_opened().is_empty());
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("back", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            wait_preview(&mut d);

            d.click_label("the folder");
            d.settle();
            assert!(
                status_text(&d.app).contains("is a folder"),
                "{}",
                status_text(&d.app)
            );
            assert_eq!(d.app.editor_file_path.as_deref(), Some("README.md"));

            d.click_label("the guide");
            d.run_until("the guide", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            wait_preview(&mut d);
            assert!(d.has("Second") && !d.has("Guide Top"), "at its anchor");
            assert_whole(&d, "the guide");
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("back", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            wait_preview(&mut d);

            d.click_label("no such");
            d.settle();
            assert!(status_text(&d.app).contains("does not exist"));
            d.click_label("web");
            assert_eq!(
                crate::external::take_opened(),
                ["https://example.com/a".to_string()]
            );
            d.click_label("mail");
            assert_eq!(
                crate::external::take_opened(),
                ["mailto:a@example.invalid".to_string()]
            );
            d.click_label("js");
            assert!(crate::external::take_opened().is_empty());
            assert!(!marker.exists());
            assert_whole(&d, "after every link");
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 4. Mermaid.
// ---------------------------------------------------------------------------------------------

const KINDS: [(&str, &str); 10] = [
    (
        "flowchart",
        "flowchart TD\n    A[Open] --> B{Repo?}\n    B -->|Yes| C[Read]\n",
    ),
    (
        "sequence",
        "sequenceDiagram\n    Alice->>Bob: push\n    Bob-->>Alice: done\n",
    ),
    (
        "class",
        "classDiagram\n    class Repo {\n        +open()\n    }\n    Repo <|-- Bare\n",
    ),
    (
        "state",
        "stateDiagram-v2\n    [*] --> Clean\n    Clean --> Dirty: edit\n",
    ),
    ("er", "erDiagram\n    REPO ||--o{ BRANCH : has\n"),
    (
        "gantt",
        "gantt\n    dateFormat YYYY-MM-DD\n    section A\n    Task :a1, 2026-11-01, 3d\n",
    ),
    (
        "pie",
        "pie title Pets\n    \"Dogs\" : 386\n    \"Cats\" : 85\n",
    ),
    (
        "gitgraph",
        "gitGraph\n    commit\n    branch dev\n    checkout dev\n    commit\n    checkout main\n    merge dev\n",
    ),
    (
        "journey",
        "journey\n    title My day\n    section Work\n      Code: 5: Me\n",
    ),
    (
        "timeline",
        "timeline\n    title History\n    2024 : One\n    2025 : Two\n",
    ),
];

fn diagrams_doc(extra: &str) -> String {
    let mut text = String::from("# Diagrams Page\n\n");
    for (name, source) in KINDS {
        text.push_str(&format!("## Kind {name}\n\n```mermaid\n{source}```\n\n"));
    }
    text.push_str("## Broken\n\n```mermaid\nflowchart TD\n    A --> B -->\n    C[unclosed\n```\n\nAfter the broken one.\n\n");
    text.push_str(extra);
    text.push_str("\nTHE LAST LINE\n");
    text
}

/// Steps until no diagram on screen is shown as its code (but the broken one).
fn wait_diagrams_in_view(d: &mut Driver) {
    let pending = |d: &Driver| -> Vec<String> {
        d.texts
            .iter()
            .filter(|t| t.monospace && t.clip.intersects(t.rect))
            .filter(|t| !t.text.contains("unclosed"))
            .filter(|t| {
                KINDS.iter().any(|(_, src)| {
                    t.text.starts_with(src.lines().next().unwrap())
                }) || t.text.starts_with("flowchart LR")
            })
            .map(|t| t.text.lines().take(2).collect::<Vec<_>>().join(" / "))
            .collect()
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        d.step(Vec::new());
        let left = pending(d);
        if left.is_empty() {
            return;
        }
        if std::time::Instant::now() > deadline {
            panic!(
                "diagrams on screen still shown as code after 30 s: {left:?} (cache {}, drawing {})",
                d.app.markdown.mermaid.len(),
                d.app.markdown.mermaid.drawing()
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn flowa_every_supported_mermaid_kind_is_drawn_and_a_broken_one_says_why() {
    run_isolated!(
        "flowa_every_supported_mermaid_kind_is_drawn_and_a_broken_one_says_why",
        |area| {
            let mut extra = String::new();
            for i in 0..20 {
                extra.push_str(&format!(
                    "Twenty {i}\n\n```mermaid\nflowchart LR\n    N{i}a --> N{i}b\n```\n\n"
                ));
            }
            let repo = md_repo(
                area,
                "docs",
                &[("DIAGRAMS.md", diagrams_doc(&extra).into_bytes())],
            );
            let mut d = Driver::open(&repo);
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "DIAGRAMS.md");
            if !d.app.editor_preview {
                d.click_label(&preview_label());
            }
            wait_preview(&mut d);
            // Walk down the document, waiting for each diagram on screen to be drawn.
            let at = {
                let h = d
                    .texts
                    .iter()
                    .find(|t| t.text == "Diagrams Page")
                    .expect("heading")
                    .rect;
                pos2(h.left() + 40.0, h.bottom() + 120.0)
            };
            d.step(vec![Event::PointerMoved(at)]);
            let mut failed = Vec::new();
            for _ in 0..200 {
                wait_diagrams_in_view(&mut d);
                d.settle();
                for t in &d.texts {
                    if t.text.starts_with("Diagram not drawn") && !failed.contains(&t.text) {
                        failed.push(t.text.clone());
                    }
                }
                let problems = d.layout_problems();
                assert!(problems.is_empty(), "{problems:#?}");
                if d.has("THE LAST LINE") {
                    break;
                }
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -250.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
            }
            assert!(d.has("THE LAST LINE"), "the end is reached");
            assert_eq!(
                failed.len(),
                1,
                "only the broken diagram says it is not drawn: {failed:#?}"
            );
            assert!(d.app.markdown.mermaid.len() <= 32, "bounded");

            // Light theme and zoom while diagrams are shown, then back to the top.
            let drawn_before = d.app.markdown.mermaid.len();
            d.app.config.ui_theme = "github-light".to_string();
            d.settle();
            d.app.execute_palette_command(PaletteCommand::ZoomIn);
            wait_diagrams_in_view(&mut d);
            d.settle_until_still();
            assert!(crate::theme::theme_is_light());
            assert!(
                d.app.markdown.mermaid.len() <= 32,
                "bounded after the theme: {drawn_before}"
            );
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "after theme and zoom: {problems:#?}");
            d.app.execute_palette_command(PaletteCommand::ActualSize);
            d.settle_until_still();
        }
    );
}

// Finding: a Mermaid diagram wider than the GPU's largest texture is uploaded as such (only its
// pixel count is bounded): egui's debug assertion here, a fatal wgpu validation error in release.
#[test]
fn flowa_a_very_wide_diagram_fits_the_largest_texture() {
    run_isolated!(
        "flowa_a_very_wide_diagram_fits_the_largest_texture",
        |area| {
            let mut chain = String::from("flowchart LR\n");
            for i in 0..80 {
                chain.push_str(&format!(
                    "    S{i}[Stage number {i}] --> S{}[Stage number {}]\n",
                    i + 1,
                    i + 1
                ));
            }
            let doc = format!("# Wide Diagram\n\n```mermaid\n{chain}```\n\nAfter it.\n");
            let repo = md_repo(area, "docs", &[("WIDE.md", doc.into_bytes())]);
            let mut d = Driver::open(&repo);
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "WIDE.md");
            if !d.app.editor_preview {
                d.click_label(&preview_label());
            }
            wait_preview(&mut d);
            d.run_until("the diagram drawn", |app| {
                !app.markdown.mermaid.is_empty() && !app.markdown.mermaid.drawing()
            });
            d.settle_until_still();
            assert!(d.has("After it."));
            assert_whole(&d, "a wide diagram");
        }
    );
}

// Finding: an SVG image of the repository is rasterized at the size it declares: MAX_SIDE
// (2048) bounds only raster images, so `<svg width="20000">` makes a texture 20000 px wide
// (and `width="100000" height="100000"` a 40 GB pixmap).
#[test]
fn flowa_a_huge_svg_image_is_bounded_like_a_raster_one() {
    run_isolated!(
        "flowa_a_huge_svg_image_is_bounded_like_a_raster_one",
        |area| {
            let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"20000\" height=\"20\"><rect width=\"20000\" height=\"20\" fill=\"red\"/></svg>";
            let repo = md_repo(
                area,
                "docs",
                &[
                    (
                        "README.md",
                        "# Svg Page\n\n![wide](wide.svg)\n\nAfter the image.\n".into(),
                    ),
                    ("wide.svg", svg.into()),
                ],
            );
            let mut d = Driver::open(&repo);
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "README.md");
            if !d.app.editor_preview {
                d.click_label(&preview_label());
            }
            wait_preview(&mut d);
            d.run_until("the image read", |app| {
                app.markdown
                    .images
                    .state(
                        &crate::markdown::Source {
                            root: &app.repo_root,
                            rev: None,
                            path: "README.md",
                        },
                        "wide.svg",
                    )
                    .is_some()
            });
            d.settle_until_still();
            assert!(d.has("After the image."));
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 5. Under the preview: the file changes, is deleted, is huge or binary; edits and saves.
// ---------------------------------------------------------------------------------------------

// Finding: the file view never reads the file again: a preview (or source) shown while the
// file changes on disk keeps the old text after a refresh.
#[test]
fn flowa_the_preview_follows_the_file_changed_on_disk_after_a_refresh() {
    run_isolated!(
        "flowa_the_preview_follows_the_file_changed_on_disk_after_a_refresh",
        |area| {
            let repo = md_repo(area, "docs", &[("README.md", readme())]);
            let mut d = Driver::open(&repo);
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "README.md");
            if !d.app.editor_preview {
                d.click_label(&preview_label());
            }
            wait_preview(&mut d);
            fs::write(repo.join("README.md"), "# Changed Title\n\nNew body.\n").unwrap();
            d.app.execute_palette_command(PaletteCommand::Refresh);
            d.run_until("the refresh", |app| !app.is_refreshing);
            for _ in 0..30 {
                d.settle();
            }
            d.settle_until_still();
            let shows_new = d.has("Changed Title");
            fs::remove_file(repo.join("README.md")).unwrap();
            d.app.execute_palette_command(PaletteCommand::Refresh);
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle_until_still();
            let still_old = d.has("Flow Readme");
            assert!(
                shows_new && !still_old,
                "changed on disk then refreshed: the preview shows the new text ({shows_new}); deleted: still shows the old one ({still_old})"
            );
        }
    );
}

#[test]
fn flowa_a_large_and_a_binary_markdown_file_preview_without_breaking() {
    run_isolated!(
        "flowa_a_large_and_a_binary_markdown_file_preview_without_breaking",
        |area| {
            let mut big = String::from("# Big File\n\n");
            while big.len() < 5 << 20 {
                big.push_str("A paragraph of the big file, with some words in it to wrap.\n\n");
            }
            big.push_str("THE LAST LINE\n");
            let mut binary = b"# Bin\n".to_vec();
            binary.extend((0..4096u32).map(|i| (i * 7 % 256) as u8));
            let repo = md_repo(
                area,
                "docs",
                &[("BIG.md", big.into_bytes()), ("BINARY.md", binary)],
            );
            let mut d = Driver::open(&repo);
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "BIG.md");
            if !d.app.editor_preview {
                d.click_label(&preview_label());
            }
            let started = std::time::Instant::now();
            wait_preview(&mut d);
            eprintln!("BIG.md (5 MB) preview read in {:?}", started.elapsed());
            assert!(d.has("Big File"));
            assert_whole(&d, "5 MB");
            // End of the document with the wheel: how many frames.
            let h = d.texts.iter().find(|t| t.text == "Big File").unwrap().rect;
            let at = pos2(h.left() + 40.0, h.bottom() + 100.0);
            d.step(vec![Event::PointerMoved(at)]);
            let frame = std::time::Instant::now();
            d.step(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -2000.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }]);
            eprintln!(
                "one scroll frame of the 5 MB preview: {:?}",
                frame.elapsed()
            );
            click_in_files(&mut d, "BINARY.md");
            wait_preview(&mut d);
            assert_whole(&d, "a binary .md");
        }
    );
}

/// A click in the editor's text, as a user does before typing.
fn focus_editor(d: &mut Driver) {
    let pos = d
        .texts
        .iter()
        .rev()
        .find(|t| t.text.contains("Use it.") && t.clip.contains(t.center))
        .map(|t| t.rect.center())
        .unwrap_or_else(|| panic!("no editor text; visible: {:?}", d.visible_labels()));
    d.click(pos);
}

#[test]
fn flowa_saved_edits_show_in_the_preview_and_unsaved_ones_survive_the_switch() {
    run_isolated!(
        "flowa_saved_edits_show_in_the_preview_and_unsaved_ones_survive_the_switch",
        |area| {
            let repo = md_repo(area, "docs", &[("README.md", readme())]);
            let mut d = Driver::open(&repo);
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "README.md");
            if d.app.editor_preview {
                d.click_label(&source_label());
            }
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle_until_still();
            assert!(d.app.editor_edit_mode);
            // Type at the end of the file and save with Ctrl+S.
            focus_editor(&mut d);
            d.key(Key::End, Modifiers::CTRL | Modifiers::COMMAND);
            d.type_text("\nSaved Addition\n");
            assert!(
                d.app.editors.get("README.md").is_some_and(|e| e.is_dirty()),
                "typed into the editor; visible: {:?}",
                d.visible_labels()
            );
            d.key(Key::S, Modifiers::CTRL | Modifiers::COMMAND);
            d.run_until("saved", |app| {
                !app.editors.get("README.md").is_some_and(|e| e.is_dirty())
            });
            assert!(
                fs::read_to_string(repo.join("README.md"))
                    .unwrap()
                    .contains("Saved Addition")
            );
            d.click_label(&preview_label());
            d.settle_until_still();
            if !shows_preview(&d, "Flow Readme") {
                // The two-click finding above.
                d.click_label(&preview_label());
            }
            wait_preview(&mut d);
            let h = d
                .texts
                .iter()
                .find(|t| t.text == "Flow Readme")
                .unwrap()
                .rect;
            let at = pos2(h.left() + 40.0, h.bottom() + 100.0);
            assert!(
                wheel_down_until(&mut d, at, |d| d.has("Saved Addition")),
                "the saved text in the preview"
            );

            // Unsaved edits, then Preview and back to the editor.
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle_until_still();
            focus_editor(&mut d);
            d.key(Key::End, Modifiers::CTRL | Modifiers::COMMAND);
            d.type_text("\nUnsaved Words\n");
            assert!(d.app.editors.get("README.md").is_some_and(|e| e.is_dirty()));
            d.click_label(&preview_label());
            d.settle_until_still();
            if !shows_preview(&d, "Flow Readme") {
                d.click_label(&preview_label());
            }
            wait_preview(&mut d);
            assert_whole(&d, "preview with unsaved edits");
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle_until_still();
            assert!(
                d.app
                    .editors
                    .get("README.md")
                    .is_some_and(|e| e.is_dirty() && e.text.contains("Unsaved Words")),
                "the unsaved words are still in the editor"
            );
            assert!(
                !fs::read_to_string(repo.join("README.md"))
                    .unwrap()
                    .contains("Unsaved Words")
            );
        }
    );
}

// Finding: a read of a commit's file for the preview, answered after the user switched to
// another repository, opens that file in the other repository's file view.
#[test]
fn flowa_a_commits_file_read_for_the_preview_stays_in_its_repository() {
    run_isolated!(
        "flowa_a_commits_file_read_for_the_preview_stays_in_its_repository",
        |area| {
            let repo = md_repo(area, "docs-a", &[("README.md", readme())]);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let other = md_repo(area, "docs-b", &[("B.md", "# B\n".into())]);
            let mut d = Driver::open(&repo);
            // The commit's README in its preview, then at once the other repository (a slow
            // read: an antivirus scanning the object, a large blob).
            d.app
                .open_markdown_preview("README.md".into(), Some(head.clone()));
            d.app.open_repository(other.display().to_string());
            d.run_until("the second repository", |app| {
                app.repo_root == other.display().to_string()
                    && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            d.settle_until_still();
            assert_eq!(
                d.app.editor_file_path,
                None,
                "repository B shows A's README at {} (revision {:?})",
                &head[..7],
                d.app.editor_revision
            );
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 6. Keyboard.
// ---------------------------------------------------------------------------------------------

// Finding: the preview does not scroll with the keyboard (Page Down, arrows, End): egui's
// ScrollArea has no keys and the preview adds none.
#[test]
fn flowa_the_preview_scrolls_with_page_keys_and_arrows() {
    run_isolated!(
        "flowa_the_preview_scrolls_with_page_keys_and_arrows",
        |area| {
            let repo = md_repo(
                area,
                "docs",
                &[("EVERY.md", every_construct().into_bytes())],
            );
            let mut d = Driver::open(&repo);
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "EVERY.md");
            if !d.app.editor_preview {
                d.click_label(&preview_label());
            }
            wait_preview(&mut d);
            // Click on the body (plain text) so the view has the focus, as a user does.
            let intro = d
                .texts
                .iter()
                .find(|t| t.text.starts_with("Intro paragraph"))
                .map(|t| t.rect.right_center() + vec2(20.0, 0.0))
                .expect("intro");
            d.click(intro);
            let top = d.app.markdown.view.top_block();
            let mut moved = Vec::new();
            for key in [Key::PageDown, Key::ArrowDown, Key::End] {
                d.key(key, Modifiers::NONE);
                d.settle_until_still();
                moved.push((key, d.app.markdown.view.top_block() != top));
            }
            // Ctrl+F in the preview: what it does.
            d.key(Key::F, Modifiers::CTRL | Modifiers::COMMAND);
            d.settle_until_still();
            eprintln!(
                "after Ctrl+F: find open = {:?}",
                d.visible_labels()
                    .iter()
                    .filter(|l| l.contains("Find"))
                    .collect::<Vec<_>>()
            );
            assert!(
                moved.iter().all(|(_, m)| *m),
                "keys that scroll the preview: {moved:?}"
            );
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 7. File icons.
// ---------------------------------------------------------------------------------------------

#[test]
fn flowa_file_icons_by_type_everywhere_and_rows_keep_their_height() {
    run_isolated!(
        "flowa_file_icons_by_type_everywhere_and_rows_keep_their_height",
        |area| {
            let files: Vec<(&str, Vec<u8>)> = vec![
                ("src/lib.rs", b"pub fn a() {}\n".to_vec()),
                ("test/a_test.py", b"x = 1\n".to_vec()),
                ("docs/Guide.MD", b"# G\n".to_vec()),
                (".github/workflows/ci.yml", b"on: push\n".to_vec()),
                ("node_modules/pkg/index.js", b"1\n".to_vec()),
                ("weird.zzzunknown", b"?\n".to_vec()),
                ("NOEXT", b"x\n".to_vec()),
                ("archive.tar.gz", b"x\n".to_vec()),
                ("types.d.ts", b"x\n".to_vec()),
                ("MAIN.RS", b"fn main() {}\n".to_vec()),
                ("package.json", b"{}\n".to_vec()),
            ];
            let repo = md_repo(area, "icons", &files);
            // Each a working change too.
            for (path, _) in &files {
                let full = repo.join(path);
                let mut text = fs::read(&full).unwrap();
                text.extend_from_slice(b"changed\n");
                fs::write(full, text).unwrap();
            }
            let mut d = Driver::open_with(&repo, |app| app.config.files_tree_view = true);
            open_files_sidebar(&mut d);
            for folder in ["src", "test", "docs", ".github", "node_modules"] {
                if !d.app.sidebar_state.expanded_folders.contains(folder) {
                    d.app
                        .sidebar_state
                        .expanded_folders
                        .insert(folder.to_string());
                }
            }
            d.settle_until_still();
            let expect = [
                ("src", "folder-src-open"),
                ("test", "folder-test-open"),
                ("docs", "folder-docs-open"),
                (".github", "folder-github-open"),
                ("node_modules", "folder-node-open"),
                ("lib.rs", "rust"),
                ("a_test.py", "python"),
                ("Guide.MD", "markdown"),
                ("weird.zzzunknown", "file"),
                ("NOEXT", "file"),
                ("types.d.ts", "typescript-def"),
                ("MAIN.RS", "rust"),
                ("package.json", "nodejs"),
            ];
            let mut wrong = Vec::new();
            for (label, icon) in expect {
                let got = d.file_icon_of(label);
                if got != Some(icon) {
                    wrong.push(format!("Files: {label} -> {got:?}, expected {icon}"));
                }
            }
            eprintln!("archive.tar.gz -> {:?}", d.file_icon_of("archive.tar.gz"));
            // Rows keep one height: the centers of the sidebar's file names are evenly spaced.
            let names = [
                "archive.tar.gz",
                "MAIN.RS",
                "NOEXT",
                "package.json",
                "types.d.ts",
                "weird.zzzunknown",
            ];
            let mut ys: Vec<f32> = names
                .iter()
                .filter_map(|n| leftmost(&d, n))
                .map(|p| p.y)
                .collect();
            ys.sort_by(f32::total_cmp);
            let gaps: Vec<f32> = ys.windows(2).map(|w| w[1] - w[0]).collect();
            eprintln!("row gaps in Files: {gaps:?}");
            assert!(
                gaps.windows(2).all(|w| (w[0] - w[1]).abs() < 0.6),
                "rows of one height: {gaps:?}"
            );
            assert!(d.layout_problems().is_empty(), "{:#?}", d.layout_problems());
            // Closed folders.
            d.app.sidebar_state.expanded_folders.remove("src");
            d.settle();
            if d.file_icon_of("src") != Some("folder-src") {
                wrong.push(format!("closed src -> {:?}", d.file_icon_of("src")));
            }

            // The working changes list.
            d.click_label("Changes");
            d.settle_until_still();
            for (label, icon) in [
                ("lib.rs", "rust"),
                ("MAIN.RS", "rust"),
                ("package.json", "nodejs"),
            ] {
                let got = d.file_icon_of(label);
                if got != Some(icon) {
                    wrong.push(format!("Changes: {label} -> {got:?}"));
                }
            }
            assert!(d.layout_problems().is_empty(), "{:#?}", d.layout_problems());

            // A light theme: the light variants, rows still whole.
            d.app.config.ui_theme = "github-light".to_string();
            d.settle_until_still();
            assert!(crate::theme::theme_is_light());
            assert!(
                d.layout_problems().is_empty(),
                "light: {:#?}",
                d.layout_problems()
            );
            let toml_light = d
                .icons
                .iter()
                .filter_map(|i| i.file_icon)
                .collect::<Vec<_>>();
            eprintln!("light icons drawn: {toml_light:?}");

            // The commit's files.
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            d.app.select_commit_in_graph(head.clone());
            d.run_until("the commit's files", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
            });
            d.settle_until_still();
            for (label, icon) in [("lib.rs", "rust"), ("package.json", "nodejs")] {
                let got = d.file_icon_of(label);
                if got != Some(icon) {
                    wrong.push(format!("commit files: {label} -> {got:?}"));
                }
            }
            assert!(wrong.is_empty(), "{wrong:#?}");
        }
    );
}

/// How long each diagram kind takes to draw, alone (a diagnostic, debug build).
#[test]
fn flowa_each_mermaid_kind_is_drawn_within_its_time_limit() {
    let ctx = egui::Context::default();
    let mut slow = Vec::new();
    for (name, source) in KINDS
        .iter()
        .copied()
        .chain([("broken", "flowchart TD\n    A --> B -->\n    C[unclosed\n")])
    {
        let mut cache = crate::markdown::mermaid::MermaidCache::default();
        let started = std::time::Instant::now();
        let outcome = loop {
            ctx.run_ui(RawInput::default(), |_| {}).textures_delta.clear();
            match cache.request(&ctx, source) {
                crate::markdown::mermaid::DiagramState::Drawing => {}
                crate::markdown::mermaid::DiagramState::Ready { size, .. } => {
                    break format!("drawn {size:?}");
                }
                crate::markdown::mermaid::DiagramState::Failed(reason) => {
                    break format!("failed: {reason}");
                }
            }
            if started.elapsed() > Duration::from_secs(60) {
                break "still drawing after 60 s".to_string();
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let took = started.elapsed();
        eprintln!("{name}: {outcome} in {took:?}");
        if took > Duration::from_secs(6) || (name != "broken" && !outcome.starts_with("drawn")) {
            slow.push(format!("{name}: {outcome} in {took:?}"));
        }
    }
    assert!(slow.is_empty(), "{slow:#?}");
}

// Finding: Ctrl+F over the preview opens the find bar of the hidden source view: what is typed
// is searched in the source, and the preview neither scrolls to nor marks the match.
#[test]
fn flowa_find_in_the_preview_finds_what_the_preview_shows() {
    run_isolated!(
        "flowa_find_in_the_preview_finds_what_the_preview_shows",
        |area| {
            let repo = md_repo(area, "docs", &[("EVERY.md", every_construct().into_bytes())]);
            let mut d = Driver::open(&repo);
            open_files_sidebar(&mut d);
            click_in_files(&mut d, "EVERY.md");
            if !d.app.editor_preview {
                d.click_label(&preview_label());
            }
            wait_preview(&mut d);
            assert_eq!(
                d.widget_matches("Find (Ctrl+F)").first().map(|w| w.role),
                Some(Role::Button)
            );
            d.key(Key::F, Modifiers::CTRL | Modifiers::COMMAND);
            d.settle_until_still();
            let bar = d.has("Find in Selection");
            d.type_text("THE LAST LINE");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle_until_still();
            assert!(
                !bar || (shows_preview(&d, "Every Construct") || d.has("THE LAST LINE")) && d.has("THE LAST LINE"),
                "the find bar opened over the preview ({bar}) but its match is not shown: preview {}, top block {:?}; visible: {:?}",
                d.app.editor_preview,
                d.app.markdown.view.top_block(),
                d.visible_labels()
            );
        }
    );
}
