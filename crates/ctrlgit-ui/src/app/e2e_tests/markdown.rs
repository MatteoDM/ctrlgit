//! The Markdown preview: its switch, its links at the revision being read, and what it never
//! opens or fetches.

use super::*;

/// A repository whose README links to a guide changed by the second commit: the first commit
/// has the old guide. Each link is a paragraph of its own, so the tests find it by its text.
fn docs_repo(area: &Path) -> (PathBuf, String) {
    let repo = area.join("docs-repo");
    fs::create_dir_all(repo.join("docs")).expect("create docs");
    fs::create_dir_all(repo.join("assets")).expect("create assets");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(
        repo.join("README.md"),
        "# Demo Readme\n\n\
         [the guide](docs/GUIDE.md#installation)\n\n\
         [a local file](file:///etc/passwd)\n\n\
         [the website](https://example.com/page)\n\n\
         [a missing page](docs/MISSING.md)\n\n\
         [down below](#the-end)\n\n\
         ![remote badge](https://example.com/badge.svg)\n\n\
         ![the logo](assets/logo.png)\n\n\
         ```mermaid\nflowchart TD\n    A --> B\n```\n\n\
         ## The End\n\nDone.\n",
    )
    .expect("write README.md");
    fs::write(
        repo.join("docs/GUIDE.md"),
        format!(
            "# Old Guide\n\nThe old words.\n\n{}## Installation\n\nOld steps.\n\n{}",
            "Filler line.\n\n".repeat(60),
            "More filler.\n\n".repeat(60)
        ),
    )
    .expect("write GUIDE.md");
    image::RgbImage::from_pixel(4, 2, image::Rgb([40, 120, 220]))
        .save(repo.join("assets/logo.png"))
        .expect("write logo.png");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "docs"]);
    let first = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    fs::write(
        repo.join("docs/GUIDE.md"),
        "# New Guide\n\nThe new words.\n\n## Installation\n\nNew steps.\n",
    )
    .expect("rewrite GUIDE.md");
    git(&repo, &["commit", "-qam", "new guide"]);
    // A change in the working tree, which the driver waits for.
    fs::write(repo.join("notes.txt"), "draft\n").expect("write notes.txt");
    (
        canonical_path(&repo).expect("canonicalize docs repository"),
        first,
    )
}

fn status(app: &CtrlGitApp) -> String {
    app.status_message
        .as_ref()
        .map_or(String::new(), |(text, _)| text.clone())
}

#[test]
fn e2e_markdown_preview_switches_and_follows_links_at_the_same_revision() {
    run_isolated!(
        "e2e_markdown_preview_switches_and_follows_links_at_the_same_revision",
        |area| {
            let (repo, first) = docs_repo(area);
            let mut d = Driver::open(&repo);
            let _ = crate::external::take_opened();

            // The working tree's README, from its source to its preview with Ctrl+Shift+V.
            d.app.open_editor_file("README.md".into());
            d.settle();
            assert!(!d.app.editor_preview);
            assert!(
                d.has_text_starting_with("# Demo Readme"),
                "the source first"
            );
            d.key(Key::V, Modifiers::CTRL | Modifiers::SHIFT);
            d.run_until("the preview to be read", |app| {
                app.markdown.kept_docs() == 1
            });
            d.settle();
            assert!(d.app.editor_preview);
            assert!(d.has("Demo Readme"), "the heading without its #");
            assert!(!d.has_text_starting_with("# Demo Readme"));
            // The switch says which is on, and its Source button goes back.
            let source = crate::keys::Shortcut::MarkdownPreview.hint("Source");
            let preview = crate::keys::Shortcut::MarkdownPreview.hint("Preview");
            assert_eq!(d.toggled(&preview), Some(true));
            d.click_label(&source);
            assert!(!d.app.editor_preview);
            d.click_label(&preview);
            assert!(d.app.editor_preview);

            // The same README as the first commit has it: its link opens the guide of that
            // commit, at its heading, not the working tree's.
            d.app
                .open_markdown_preview("README.md".into(), Some(first.clone()));
            d.run_until("README.md at the first commit", |app| {
                app.editor_revision.as_deref() == Some(first.as_str())
            });
            d.settle();
            assert!(
                d.has(&format!("at {}", &first[..7])),
                "the revision is named"
            );
            d.click_label("the guide");
            d.run_until("the guide at the first commit", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            d.settle();
            assert_eq!(d.app.editor_revision.as_deref(), Some(first.as_str()));
            assert!(d.app.editor_preview, "a Markdown link opens in the preview");
            assert!(
                d.app
                    .editor_file_content
                    .as_deref()
                    .is_some_and(|text| text.contains("Old steps")),
                "the guide as the first commit has it"
            );
            assert!(
                d.has("Installation") && !d.has("Old Guide"),
                "the heading at the top"
            );
            assert_eq!(
                d.app.markdown.view.top_block(),
                Some(62),
                "the view starts at #installation"
            );

            // Back (Alt+←) to the README, still at the first commit.
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("back to the README", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            d.settle();
            assert_eq!(d.app.editor_revision.as_deref(), Some(first.as_str()));

            // A link to a file the commit doesn't have says so and stays, read in process: no
            // `git show` fails in the console for it.
            let before_missing = last_git_command_id();
            d.click_label("a missing page");
            d.run_until("the missing page reported", |app| {
                status(app).contains("does not exist")
            });
            assert_eq!(
                status(&d.app),
                format!("docs/MISSING.md does not exist at {}", &first[..7])
            );
            assert_eq!(d.app.editor_file_path.as_deref(), Some("README.md"));
            assert_eq!(
                git_commands_since(&repo, before_missing),
                Vec::<String>::new()
            );

            // An anchor of this document scrolls to its heading.
            d.click_label("down below");
            d.settle();
            assert!(d.has("The End"));

            // A refused scheme opens nothing and says why; a web page goes to the browser.
            d.click_label("a local file");
            assert!(
                status(&d.app).starts_with("file: links are not opened"),
                "{}",
                status(&d.app)
            );
            assert_eq!(d.app.editor_file_path.as_deref(), Some("README.md"));
            assert!(crate::external::take_opened().is_empty(), "nothing opened");
            d.click_label("the website");
            assert_eq!(
                crate::external::take_opened(),
                ["https://example.com/page".to_string()]
            );
        }
    );
}

#[test]
fn e2e_markdown_preview_shows_repository_images_and_never_fetches_remote_ones() {
    run_isolated!(
        "e2e_markdown_preview_shows_repository_images_and_never_fetches_remote_ones",
        |area| {
            let (repo, _) = docs_repo(area);
            let mut d = Driver::open(&repo);
            let _ = crate::external::take_opened();
            d.app.open_markdown_preview("README.md".into(), None);
            d.run_until("the preview to be read", |app| {
                app.markdown.kept_docs() == 1
            });
            // The view's height allows every block of the short README.
            d.run_until("the repository's image to be read", |app| {
                app.markdown.images.len() == 1
                    && matches!(
                        app.markdown.images.state(
                            &crate::markdown::Source {
                                root: &app.repo_root,
                                rev: None,
                                path: "README.md",
                            },
                            "assets/logo.png",
                        ),
                        Some(crate::markdown::images::ImageState::Ready { .. })
                    )
            });
            d.settle();
            // The remote one is its alt text, asked of no one.
            assert!(d.has("remote badge"), "{:?}", d.visible_labels());
            assert_eq!(
                d.app.markdown.images.len(),
                1,
                "only the repository's image"
            );
            assert!(crate::external::take_opened().is_empty());
            // The Mermaid block becomes its diagram, drawn in the background.
            d.run_until("the diagram to be drawn", |app| {
                app.markdown.view.shown.end > 0 && !app.markdown_diagram_pending()
            });
            d.settle();
            assert_eq!(d.app.markdown.mermaid.len(), 1);
            assert!(
                !d.has_text_starting_with("flowchart TD"),
                "drawn, not its code"
            );

            // The header's switch shows it as code for the session; the setting stays.
            d.click_label("Show Mermaid Diagrams as Code");
            assert!(!d.app.markdown.diagrams);
            assert!(d.app.config.markdown_mermaid_diagrams);
            d.settle();
            assert!(d.has_text_starting_with("flowchart TD"));
            // The setting turned off then on again is the default once more.
            d.app.config.markdown_mermaid_diagrams = false;
            d.settle();
            d.app.config.markdown_mermaid_diagrams = true;
            d.settle();
            assert!(d.app.markdown.diagrams);
        }
    );
}

#[test]
fn e2e_markdown_preview_from_the_palette_and_a_commits_file_menu() {
    run_isolated!(
        "e2e_markdown_preview_from_the_palette_and_a_commits_file_menu",
        |area| {
            let (repo, first) = docs_repo(area);
            let mut d = Driver::open(&repo);

            // Not a Markdown file: the palette says why.
            let context = d.app.palette_context();
            assert_eq!(
                PaletteCommand::ToggleMarkdownPreview.unavailable(&context),
                Some("Open a Markdown file (.md) first")
            );
            d.app.open_editor_file("README.md".into());
            d.settle();
            let context = d.app.palette_context();
            assert_eq!(
                PaletteCommand::ToggleMarkdownPreview.unavailable(&context),
                None
            );
            assert_eq!(
                PaletteCommand::ToggleMarkdownPreview.state(&context),
                Some(false)
            );
            d.app
                .execute_palette_command(PaletteCommand::ToggleMarkdownPreview);
            assert!(d.app.editor_preview);
            d.app
                .execute_palette_command(PaletteCommand::ToggleMarkdownPreview);
            assert!(!d.app.editor_preview);
            d.app.editor_file_path = None;
            d.app.editor_file_content = None;
            d.settle();

            // The first commit's files: its guide's menu opens it at that commit.
            d.app.select_commit_in_graph(first.clone());
            d.run_until("the first commit's files", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == first)
            });
            d.settle();
            d.context_click_label("GUIDE.md");
            d.click_label(crate::markdown::PREVIEW_ENTRY);
            d.run_until("the guide at the first commit", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
                    && app.editor_revision.as_deref() == Some(first.as_str())
            });
            assert!(d.app.editor_preview);
            assert!(
                d.app
                    .editor_file_content
                    .as_deref()
                    .is_some_and(|text| text.contains("Old steps"))
            );
        }
    );
}

/// Review 2026-11-18, M14: a word selected in the preview stays selected when the view scrolls a
/// paragraph or two, and Ctrl+C copies it. Each label took the frame's next id, so the selection
/// moved to the paragraph now at that number.
#[test]
fn e2e_a_selection_in_the_preview_stays_on_its_text_when_it_scrolls() {
    run_isolated!(
        "e2e_a_selection_in_the_preview_stays_on_its_text_when_it_scrolls",
        |area| {
            let repo = area.join("sel-repo");
            fs::create_dir_all(&repo).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            let text: String = (0..150).map(|i| format!("Word{i:03}\n\n")).collect();
            fs::write(repo.join("README.md"), text).unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "readme"]);
            // `Driver::open` waits for a change of the working tree.
            fs::write(repo.join("notes.txt"), "draft\n").unwrap();
            let repo = canonical_path(&repo).unwrap();
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("README.md".into(), None);
            d.run_until("the preview", |app| app.markdown.kept_docs() == 1);
            d.settle();
            let at = d
                .text_center("Word010")
                .unwrap_or_else(|| panic!("{:?}", d.visible_labels()));
            d.double_click(at);
            d.copied = None;
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(d.copied.as_deref(), Some("Word010"), "the word selected");
            d.step(vec![Event::PointerMoved(at)]);
            d.step(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -70.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }]);
            d.settle();
            assert!(d.text_center("Word010").is_some(), "still on screen");
            d.copied = None;
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(
                d.copied.as_deref(),
                Some("Word010"),
                "the same word after scrolling"
            );
        }
    );
}

/// Review 2026-11-18, M18: the file view reads its file again after a refresh when another
/// program changed it; it kept the old text until the file was opened again.
#[test]
fn e2e_the_file_view_follows_the_file_changed_on_disk_after_a_refresh() {
    run_isolated!(
        "e2e_the_file_view_follows_the_file_changed_on_disk_after_a_refresh",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("NOTES.md"), "# Old Title\n\nOld body.\n").unwrap();
            git(&repo, &["add", "NOTES.md"]);
            git(&repo, &["commit", "-qm", "notes"]);
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("NOTES.md".into(), None);
            d.run_until("the preview", |app| app.markdown.kept_docs() == 1);
            d.settle_until_still();
            assert!(d.has("Old Title"), "{:?}", d.visible_labels());
            fs::write(
                repo.join("NOTES.md"),
                "# Changed Title\n\nNew body, longer.\n",
            )
            .unwrap();
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            for _ in 0..30 {
                d.settle();
            }
            d.settle_until_still();
            assert!(d.has("Changed Title"), "{:?}", d.visible_labels());
        }
    );
}
