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

/// Waits until the preview's document is read (on a thread, `markdown::Markdown::doc`) and the
/// view has stopped moving: drawn, and at the heading a link went to.
fn markdown_shown(d: &mut Driver, what: &str) {
    d.run_until(what, |app| {
        app.editor_file_content
            .as_ref()
            .is_some_and(|text| app.markdown.has_doc(text))
    });
    d.settle_until_still();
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
            // The eye is lit while the preview is on; a click turns it off to the source, and
            // on again. No other button for the source.
            let preview = preview_label();
            assert_eq!(d.toggled(&preview), Some(true));
            assert!(!d.has(&crate::keys::Shortcut::MarkdownPreview.hint("Source")));
            d.click_label(&preview);
            assert!(!d.app.editor_preview);
            assert_eq!(d.toggled(&preview), Some(false));
            assert!(d.has_text_starting_with("# Demo Readme"), "the source");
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
            // The document is read on a thread: under load ("Reading the Markdown…") its link
            // was not drawn yet (review 2026-11-18, W8).
            markdown_shown(&mut d, "README.md at the first commit, read");
            d.click_label("the guide");
            d.run_until("the guide at the first commit", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            // The guide is read on a thread too, and the view goes to its heading once drawn:
            // under load `settle` ended first (the heading not at the top, most runs).
            markdown_shown(&mut d, "the guide read");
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
            markdown_shown(&mut d, "the README read again");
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

/// Matteo, 2026-11-23: the eye that opens the preview from a diff turns it off again, in the
/// same place, back to that diff. The file view had an eye and a *Source* button of its own,
/// and the eye moved there from the diff's bar.
#[test]
fn e2e_the_eye_turns_the_preview_on_and_off_in_the_same_place() {
    run_isolated!(
        "e2e_the_eye_turns_the_preview_on_and_off_in_the_same_place",
        |area| {
            let (repo, _first) = docs_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            // A README changed in the working tree too.
            fs::write(
                repo.join("README.md"),
                "# Demo Readme\n\n[the guide](docs/GUIDE.md)\n",
            )
            .unwrap();
            let mut d = Driver::open(&repo);
            let eye = preview_label();

            // The guide's diff in the last commit: the eye is off, beside the close button.
            d.app.select_commit_in_graph(head.clone());
            d.run_until("the last commit's files", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
            });
            d.settle();
            d.click_label("GUIDE.md");
            d.run_until("the guide's diff", |app| {
                app.inspector_state.diff_content.is_some() && !app.diff_loading
            });
            d.settle_until_still();
            assert_eq!(d.toggled(&eye), Some(false), "{:?}", d.visible_labels());
            let off_at = d.target(&eye).expect("the eye in the diff's bar");

            // On: the preview of the guide at that commit, the eye lit where it was.
            d.click_label(&eye);
            d.run_until("the guide's preview", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
                    && app.editor_revision.as_deref() == Some(head.as_str())
            });
            markdown_shown(&mut d, "the guide read");
            assert!(d.app.markdown_preview_visible());
            assert_eq!(d.toggled(&eye), Some(true));
            let on_at = d.target(&eye).expect("the eye in the file view's bar");
            assert!(
                (on_at - off_at).length() < 1.0,
                "the eye stays under the pointer: {off_at:?} in the diff, {on_at:?} in the preview"
            );
            assert!(
                !d.has(&crate::keys::Shortcut::MarkdownPreview.hint("Source")),
                "no second button for the source"
            );

            // Off: back to the same diff, the eye off again.
            d.click_label(&eye);
            d.run_until("the guide's diff again", |app| {
                app.inspector_state.diff_content.is_some() && !app.diff_loading
            });
            d.settle_until_still();
            assert_eq!(d.app.editor_file_path, None);
            assert_eq!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("docs/GUIDE.md")
            );
            assert!(
                matches!(&d.app.active_diff_source, Some(DiffSource::Commit { hash, .. }) if *hash == head),
                "{:?}",
                d.app.active_diff_source
            );
            assert_eq!(d.toggled(&eye), Some(false));
            assert!(
                !d.app.editor_preview,
                "the next Markdown file opens as its source"
            );

            // Ctrl+Shift+V does the same, both ways.
            d.key(Key::V, Modifiers::CTRL | Modifiers::SHIFT);
            d.run_until("the preview by the shortcut", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            markdown_shown(&mut d, "the guide read again");
            assert!(d.app.markdown_preview_visible());
            d.key(Key::V, Modifiers::CTRL | Modifiers::SHIFT);
            d.settle_until_still();
            assert_eq!(d.app.editor_file_path, None, "the shortcut closes it too");
            assert!(d.app.inspector_state.selected_file.is_some());

            // The working tree's README from its row's menu entry: off goes to its diff of the
            // unstaged changes, as a click on the row shows.
            let readme = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.working.unstaged.iter().find(|f| f.path == "README.md"))
                .cloned()
                .expect("README.md among the unstaged changes");
            d.app.inspector_state.selected_file = None;
            d.app.preview_file_change(&readme, true, Some(false));
            markdown_shown(&mut d, "the README read");
            assert!(d.app.markdown_preview_visible());
            d.click_label(&eye);
            d.run_until("the README's diff", |app| {
                app.inspector_state.diff_content.is_some() && !app.diff_loading
            });
            assert!(matches!(
                d.app.active_diff_source,
                Some(DiffSource::Unstaged)
            ));
            assert!(d.app.inspector_state.is_working_tree && !d.app.inspector_state.is_staged);

            // A link followed from that preview leads away from the diff: the eye then shows
            // the source of the file the link opened.
            d.click_label(&eye);
            markdown_shown(&mut d, "the README read again");
            d.click_label("the guide");
            d.run_until("the guide", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            markdown_shown(&mut d, "the working tree's guide read");
            d.click_label(&eye);
            d.settle_until_still();
            assert_eq!(d.app.editor_file_path.as_deref(), Some("docs/GUIDE.md"));
            assert!(!d.app.editor_preview);
            assert!(d.app.inspector_state.selected_file.is_none());
            assert!(
                d.has_text_starting_with("# New Guide"),
                "the guide's source"
            );
        }
    );
}

/// The review of the eye (2026-11-24): the way back follows what changed while the preview was
/// on. After Previous / Next File the lit eye turned the preview on again instead of off; a
/// preview opened from the Staged list went back to the unstaged diff; a commit selected since,
/// or a file staged since, led back to a diff the inspector no longer shows.
#[test]
fn e2e_the_eyes_way_back_follows_what_changed_meanwhile() {
    run_isolated!(
        "e2e_the_eyes_way_back_follows_what_changed_meanwhile",
        |area| {
            let (repo, first) = docs_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            // README partly staged: in both lists.
            fs::write(repo.join("README.md"), "# Staged Readme\n").unwrap();
            git(&repo, &["add", "README.md"]);
            fs::write(repo.join("README.md"), "# Unstaged Readme\n").unwrap();
            let mut d = Driver::open(&repo);
            let eye = preview_label();
            let diff_shown =
                |app: &CtrlGitApp| app.inspector_state.diff_content.is_some() && !app.diff_loading;

            // The first commit's README, its preview from the diff, then Previous File: the
            // preview of the file before it, the eye lit; a click shows its source.
            d.app.select_commit_in_graph(first.clone());
            d.run_until("the first commit's files", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == first)
            });
            d.settle();
            d.click_label("README.md");
            d.run_until("the README's diff", diff_shown);
            d.settle_until_still();
            d.click_label(&eye);
            d.run_until("the README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            markdown_shown(&mut d, "the README read");
            // The file view steps to the files as that commit has them (review 2026-11-25, M14:
            // the working tree's were shown). Folders first: the guide is before the README.
            d.app.step_inspector_file(false);
            d.run_until("the guide in the file view", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
                    && app.editor_revision_read.is_none()
                    && app.editor_file_content.is_some()
            });
            markdown_shown(&mut d, "the guide read");
            assert_eq!(d.app.editor_revision.as_deref(), Some(first.as_str()));
            assert!(d.app.markdown_preview_visible(), "the preview stays on");
            assert_eq!(d.toggled(&eye), Some(true));
            d.click_label(&eye);
            d.settle_until_still();
            assert!(
                !d.app.editor_preview && !d.app.markdown_preview_visible(),
                "the lit eye turns the preview off after Previous File"
            );
            assert_eq!(d.app.editor_file_path.as_deref(), Some("docs/GUIDE.md"));
            assert!(
                d.has_text_starting_with("# Old Guide"),
                "the guide's source, as the first commit has it: {:?}",
                d.visible_labels()
            );

            // A commit's preview, then another commit selected: the eye shows the source, not
            // the first commit's diff under the other commit's files.
            d.app.editor_file_path = None;
            d.app.select_commit_in_graph(head.clone());
            d.run_until("the last commit's files", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
            });
            d.settle();
            d.click_label("GUIDE.md");
            d.run_until("the guide's diff", diff_shown);
            d.settle_until_still();
            d.click_label(&eye);
            d.run_until("the guide's preview", |app| {
                app.editor_revision.as_deref() == Some(head.as_str())
            });
            markdown_shown(&mut d, "the new guide read");
            d.app.select_commit_in_graph(first.clone());
            d.run_until("the first commit selected", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == first)
            });
            d.settle_until_still();
            if d.app.editor_file_path.is_some() {
                d.app.toggle_markdown_preview();
                d.settle_until_still();
                assert!(
                    d.app.inspector_state.selected_file.is_none()
                        || !matches!(&d.app.active_diff_source, Some(DiffSource::Commit { hash, .. }) if *hash == head),
                    "no diff of the other commit: {:?}",
                    d.app.active_diff_source
                );
            }

            // The working tree: from the Staged list's menu, back to the staged diff.
            let staged = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.working.staged.iter().find(|f| f.path == "README.md"))
                .cloned()
                .expect("README.md staged");
            d.app.editor_file_path = None;
            d.app.commit_detail = None;
            d.app.multi_commit_detail = None;
            d.app.inspector_state.selected_file = None;
            d.app.preview_file_change(&staged, true, Some(true));
            markdown_shown(&mut d, "the working tree's README read");
            d.app.toggle_markdown_preview();
            d.run_until("the staged diff", diff_shown);
            assert!(
                matches!(d.app.active_diff_source, Some(DiffSource::Staged)),
                "{:?}",
                d.app.active_diff_source
            );
            assert!(d.app.inspector_state.is_staged);

            // From the Unstaged list, then all of it staged meanwhile: back to the staged diff,
            // the one its row now shows.
            let unstaged = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.working.unstaged.iter().find(|f| f.path == "README.md"))
                .cloned()
                .expect("README.md unstaged");
            d.app.inspector_state.selected_file = None;
            d.app.preview_file_change(&unstaged, true, Some(false));
            markdown_shown(&mut d, "the working tree's README read again");
            git(&repo, &["add", "README.md"]);
            d.app.refresh_state();
            d.run_until("README.md only staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.unstaged.iter().any(|f| f.path == "README.md"))
            });
            d.app.toggle_markdown_preview();
            d.run_until("the staged diff again", diff_shown);
            assert!(
                matches!(d.app.active_diff_source, Some(DiffSource::Staged)),
                "{:?}",
                d.app.active_diff_source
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

// ---------------------------------------------------------------------------------------------
// Review 2026-11-18, phase 9: the preview in use.
// ---------------------------------------------------------------------------------------------

/// A repository with `files` committed, and a change in the working tree the driver waits for.
fn md_repo(area: &Path, files: &[(&str, String)]) -> PathBuf {
    let repo = area.join("md-repo");
    fs::create_dir_all(&repo).expect("create repo");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    for (path, text) in files {
        fs::write(repo.join(path), text).expect("write file");
    }
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "docs"]);
    fs::write(repo.join("notes.txt"), "draft\n").expect("write notes.txt");
    canonical_path(&repo).expect("canonicalize")
}

fn open_preview(d: &mut Driver, path: &str) {
    d.app.open_markdown_preview(path.into(), None);
    d.run_until("the preview", |app| app.markdown.kept_docs() >= 1);
    d.settle_until_still();
}

fn preview_label() -> String {
    crate::toolbar::markdown_toggle_label()
}

/// The preview on screen as drawn: the heading without its `#`, the switch saying so.
fn shows_preview(d: &Driver, heading: &str) -> bool {
    d.has(heading)
        && !d.has_text_starting_with(&format!("# {heading}"))
        && d.toggled(&preview_label()) == Some(true)
}

fn wheel(delta: Vec2, modifiers: Modifiers) -> Event {
    Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        modifiers,
        source: egui::MouseWheelSource::Wheel,
    }
}

/// Review 2026-11-18, M12: a file of a commit read for the preview, whose answer comes after
/// another repository was opened (a slow read: an antivirus scanning the object, a large blob),
/// was shown in that other repository's file view. The read is held here until the switch.
#[test]
fn e2e_a_commits_file_read_for_the_preview_stays_in_its_repository() {
    run_isolated!(
        "e2e_a_commits_file_read_for_the_preview_stays_in_its_repository",
        |area| {
            let repo = md_repo(area, &[("README.md", "# Readme A\n\nIn A.\n".into())]);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let other = area.join("other");
            fs::create_dir_all(&other).unwrap();
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            fs::write(other.join("B.md"), "# B\n").unwrap();
            git(&other, &["add", "-A"]);
            git(&other, &["commit", "-qm", "b"]);
            fs::write(other.join("notes.txt"), "draft\n").unwrap();
            let other = canonical_path(&other).unwrap();
            let mut d = Driver::open(&repo);
            d.app
                .open_markdown_preview("README.md".into(), Some(head.clone()));
            // The read's answer, held: it arrives once the other repository is open.
            let (answer, held) = crossbeam_channel::bounded(1);
            d.app
                .editor_revision_read
                .as_mut()
                .expect("the commit's file is being read")
                .answer = held;
            d.app.open_repository(other.display().to_string());
            d.run_until("the other repository", |app| {
                app.repo_root == other.display().to_string()
                    && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            let _ = answer.send(Ok(super::super::markdown_view::RevisionFile::Text(
                "# Readme A\n\nIn A.\n".into(),
                ctrlgit_core::encoding::UTF8,
                false,
            )));
            d.settle_until_still();
            assert_eq!(
                d.app.editor_file_path,
                None,
                "the other repository shows A's README at {} ({:?})",
                &head[..7],
                d.app.editor_revision
            );
            assert!(!d.has("Readme A"), "{:?}", d.visible_labels());
        }
    );
}

/// Review 2026-11-18, M13: from the editor, blame or history, *Preview* (the button, the
/// palette, Ctrl+Shift+V) turned only the hidden switch off and took a second click; the
/// palette said the preview was on while the source showed.
#[test]
fn e2e_preview_from_the_editor_or_blame_shows_the_preview_at_the_first_click() {
    run_isolated!(
        "e2e_preview_from_the_editor_or_blame_shows_the_preview_at_the_first_click",
        |area| {
            let repo = md_repo(
                area,
                &[("README.md", "# Flow Readme\n\nThe text.\n".into())],
            );
            let mut d = Driver::open(&repo);
            open_preview(&mut d, "README.md");
            assert!(shows_preview(&d, "Flow Readme"), "{:?}", d.visible_labels());

            d.click_label(&crate::toolbar::edit_file_label());
            d.settle_until_still();
            assert!(d.app.editor_edit_mode, "editing");
            assert_eq!(d.toggled(&preview_label()), Some(false));
            let context = d.app.palette_context();
            assert_eq!(
                PaletteCommand::ToggleMarkdownPreview.state(&context),
                Some(false),
                "the palette says what the view shows"
            );
            d.click_label(&preview_label());
            d.settle_until_still();
            assert!(
                shows_preview(&d, "Flow Readme"),
                "one click on Preview from the editor (editing {}, switch {})",
                d.app.editor_edit_mode,
                d.app.editor_preview
            );

            // From blame, by the palette and by the shortcut.
            for by_palette in [true, false] {
                d.app.editor_blame_active = true;
                d.settle_until_still();
                assert!(!d.app.markdown_preview_visible());
                if by_palette {
                    d.app
                        .execute_palette_command(PaletteCommand::ToggleMarkdownPreview);
                } else {
                    d.key(Key::V, Modifiers::CTRL | Modifiers::SHIFT);
                }
                d.settle_until_still();
                assert!(
                    d.app.markdown_preview_visible() && !d.app.editor_blame_active,
                    "from blame by the {}",
                    if by_palette { "palette" } else { "shortcut" }
                );
            }
        }
    );
}

/// The colours of the text shapes of one frame of the preview whose text is `wanted`.
fn preview_colors(
    ctx: &egui::Context,
    md: &mut crate::markdown::Markdown,
    text: &std::sync::Arc<str>,
    wanted: &str,
) -> Vec<egui::Color32> {
    let root = std::env::temp_dir().to_str().unwrap().to_string();
    let source = crate::markdown::Source {
        root: &root,
        rev: None,
        path: "README.md",
    };
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let _ = md.show(ui, text, &source);
    });
    output.textures_delta.clear();
    let mut colors = Vec::new();
    for clipped in &output.shapes {
        if let Shape::Text(shape) = &clipped.shape
            && shape.galley.job.text == wanted
        {
            colors.extend(shape.galley.job.sections.iter().map(|s| s.format.color));
        }
    }
    colors
}

/// Review 2026-11-18, M15: the preview kept its laid-out blocks by width, text size and image
/// state, not by theme: after a theme change its text kept the old theme's colours (dark text
/// on a dark background going from a light theme to a dark one) until the width changed.
#[test]
fn e2e_the_preview_takes_the_new_theme_colours_at_once() {
    // In a process of its own: the theme's colours are the whole process's.
    run_isolated!(
        "e2e_the_preview_takes_the_new_theme_colours_at_once",
        |_| {
            let ctx = egui::Context::default();
            crate::theme::apply_theme(&ctx, &crate::theme::DARK_PLUS);
            let mut md = crate::markdown::Markdown::default();
            let text: std::sync::Arc<str> = "Hello theme world\n".into();
            let deadline = std::time::Instant::now() + Duration::from_secs(20);
            while md.kept_docs() == 0 && std::time::Instant::now() < deadline {
                let _ = preview_colors(&ctx, &mut md, &text, "Hello theme world");
                std::thread::sleep(Duration::from_millis(5));
            }
            let dark = preview_colors(&ctx, &mut md, &text, "Hello theme world");
            let dark_text = crate::theme::text_primary();
            let light = crate::theme::resolve_theme("github-light", &Default::default());
            crate::theme::apply_theme(&ctx, &light);
            let after = preview_colors(&ctx, &mut md, &text, "Hello theme world");
            let light_text = crate::theme::text_primary();
            assert_eq!(
                dark,
                vec![dark_text],
                "drawn in the dark theme's colour first"
            );
            assert_ne!(dark_text, light_text);
            assert_eq!(
                after,
                vec![light_text],
                "and in the light theme's on the next frame"
            );
        }
    );
}

/// A table of `columns` columns, `rows` rows, with a heading above and a paragraph below.
fn wide_table(columns: usize, rows: usize) -> String {
    let mut text = String::from("# Wide Table\n\nAbove the table.\n\n|");
    for c in 0..columns {
        text.push_str(&format!(" Column{c:02} |"));
    }
    text.push_str("\n|");
    text.push_str(&"---|".repeat(columns));
    for r in 0..rows {
        text.push_str("\n|");
        for c in 0..columns {
            text.push_str(&format!(" r{r}cell{c:02}value |"));
        }
    }
    text.push_str("\n\nBelow the table.\n");
    text
}

/// Review 2026-11-18, M16: a table wider than the text column was squeezed until its cells
/// held a few letters a row, and at a small window its last columns were past the edge, out
/// of reach. Its columns now keep a readable width and the table scrolls sideways (the wheel
/// with Shift, a trackpad, the bar of its last row), all its rows together.
#[test]
fn e2e_a_wide_tables_columns_stay_readable_and_scroll_into_view() {
    run_isolated!(
        "e2e_a_wide_tables_columns_stay_readable_and_scroll_into_view",
        |area| {
            let repo = md_repo(area, &[("TABLE.md", wide_table(24, 3))]);
            // The toolbar has no Editor button (`NO_EDITOR`): with one it wraps at 800 px, and
            // the text below the table is out of view (review 2026-11-18, W8).
            let mut d = Driver::open(&repo);
            open_preview(&mut d, "TABLE.md");
            for size in [vec2(1280.0, 820.0), vec2(800.0, 500.0)] {
                d.viewport = size;
                d.settle_until_still();
                let viewport = Rect::from_min_size(Pos2::ZERO, d.viewport);
                let first = d
                    .texts
                    .iter()
                    .find(|t| t.text == "r0cell00value")
                    .unwrap_or_else(|| panic!("{size:?}: {:?}", d.visible_labels()))
                    .clone();
                assert_eq!(
                    first.rows.len(),
                    1,
                    "{size:?}: a cell's text on one row, not squeezed: {:?}",
                    first.rows
                );
                let fully_shown = |d: &Driver, label: &str| {
                    d.texts.iter().any(|t| {
                        t.text == label
                            && t.rect.intersect(t.clip).intersect(viewport).width()
                                >= t.rect.width() - 1.0
                    })
                };
                assert!(
                    !fully_shown(&d, "r0cell23value"),
                    "{size:?}: wider than the view"
                );
                // Shift and the wheel over the first row, until the last column shows.
                d.step(vec![Event::PointerMoved(first.center)]);
                for _ in 0..80 {
                    if fully_shown(&d, "r0cell23value") {
                        break;
                    }
                    d.step(vec![wheel(vec2(0.0, -100.0), Modifiers::SHIFT)]);
                    d.settle();
                }
                assert!(
                    fully_shown(&d, "r0cell23value"),
                    "{size:?}: the last column reached; visible: {:?}",
                    d.visible_labels()
                );
                // The table's other rows went with it; the text around it did not move.
                assert!(
                    fully_shown(&d, "r2cell23value"),
                    "{size:?}: the last row too"
                );
                assert!(fully_shown(&d, "Column23"), "{size:?}: the header too");
                // The text below did not move sideways. In the smallest window it is under the
                // view, with the type's room between blocks: End brings it up, Home back.
                let below_shown = fully_shown(&d, "Below the table.");
                if !below_shown {
                    d.key(Key::End, Modifiers::NONE);
                    d.settle_until_still();
                }
                assert!(fully_shown(&d, "Below the table."), "{size:?}");
                assert!(
                    fully_shown(&d, "r2cell23value"),
                    "{size:?}: the table still scrolled to its end"
                );
                if !below_shown {
                    d.key(Key::Home, Modifiers::NONE);
                    d.settle_until_still();
                }
                // And back to the first column.
                for _ in 0..80 {
                    if fully_shown(&d, "r0cell00value") {
                        break;
                    }
                    d.step(vec![wheel(vec2(0.0, 100.0), Modifiers::SHIFT)]);
                    d.settle();
                }
                assert!(
                    fully_shown(&d, "r2cell00value"),
                    "{size:?}: back to the start"
                );
            }
        }
    );
}

/// Review 2026-11-18, M17: the preview did not scroll with the keyboard (Page Down, the
/// arrows, End): egui's scroll area has no keys and the preview added none. They are the
/// preview's while the pointer is over it or it was clicked last; the arrows no longer step
/// to another changed file there.
#[test]
fn e2e_the_preview_scrolls_with_page_keys_arrows_home_and_end() {
    run_isolated!(
        "e2e_the_preview_scrolls_with_page_keys_arrows_home_and_end",
        |area| {
            let mut text = String::from("# Long Page\n\nIntro paragraph to click on.\n\n");
            for i in 0..120 {
                text.push_str(&format!("Paragraph number {i} of the page.\n\n"));
            }
            text.push_str("THE LAST LINE\n");
            let repo = md_repo(area, &[("LONG.md", text)]);
            let mut d = Driver::open(&repo);
            open_preview(&mut d, "LONG.md");
            let intro = d
                .texts
                .iter()
                .find(|t| t.text.starts_with("Intro paragraph"))
                .map(|t| t.rect.right_center() + vec2(20.0, 0.0))
                .expect("intro");
            d.click(intro);
            d.settle_until_still();
            let offset = |d: &Driver| d.app.markdown.view.scroll_offset();
            assert_eq!(offset(&d), 0.0);
            let mut moved = Vec::new();
            let mut last = 0.0;
            for key in [Key::PageDown, Key::ArrowDown, Key::PageDown, Key::ArrowUp] {
                d.key(key, Modifiers::NONE);
                d.settle_until_still();
                moved.push((key, offset(&d) - last));
                last = offset(&d);
            }
            assert!(
                moved[0].1 > 100.0 && moved[1].1 > 5.0 && moved[2].1 > 100.0 && moved[3].1 < -5.0,
                "how far each key scrolled: {moved:?}"
            );
            assert_eq!(
                d.app.editor_file_path.as_deref(),
                Some("LONG.md"),
                "the arrows scrolled the preview, they did not step to a changed file"
            );
            d.key(Key::End, Modifiers::NONE);
            d.settle_until_still();
            assert!(d.has("THE LAST LINE"), "End: {:?}", d.visible_labels());
            d.key(Key::Home, Modifiers::NONE);
            d.settle_until_still();
            assert_eq!(offset(&d), 0.0, "Home");
            assert!(d.has("Long Page"));
            // The pointer elsewhere and a click outside: the keys are not the preview's.
            d.click(pos2(5.0, d.viewport.y - 5.0));
            d.step(vec![Event::PointerMoved(pos2(5.0, d.viewport.y - 5.0))]);
            d.settle_until_still();
            d.key(Key::PageDown, Modifiers::NONE);
            d.settle_until_still();
            assert_eq!(
                offset(&d),
                0.0,
                "Page Down with the preview neither hovered nor clicked"
            );
        }
    );
}

/// Review 2026-11-18, B19: the *Copy* of a code block and of a diagram was narrower than its
/// text and the button's padding, and the label broke in two: "Cop / y".
#[test]
fn e2e_the_copy_button_of_a_code_block_and_a_diagram_holds_its_label() {
    run_isolated!(
        "e2e_the_copy_button_of_a_code_block_and_a_diagram_holds_its_label",
        |area| {
            let repo = md_repo(
                area,
                &[(
                    "README.md",
                    "# Copy Buttons\n\n```rust\nfn main() {}\n```\n\nBetween.\n\n```mermaid\nflowchart LR\n    A --> B\n```\n\nAfter.\n"
                        .into(),
                )],
            );
            let mut d = Driver::open_with(&repo, |app| app.markdown.diagrams = true);
            d.app.config.markdown_mermaid_diagrams = true;
            open_preview(&mut d, "README.md");
            d.run_until("the diagram", |app| !app.markdown_diagram_pending());
            d.settle_until_still();
            let code = d.text_center("fn main() {}").expect("the code block");
            let diagram = d.text_center("Between.").expect("between") + vec2(0.0, 60.0);
            for (what, at) in [("code block", code), ("diagram", diagram)] {
                d.step(vec![Event::PointerMoved(at)]);
                d.settle();
                let label = d
                    .texts
                    .iter()
                    .find(|t| t.text == "Copy")
                    .unwrap_or_else(|| panic!("{what}: no Copy; {:?}", d.visible_labels()))
                    .clone();
                assert_eq!(
                    label.rows.len(),
                    1,
                    "{what}: `Copy` on one row: {:?}",
                    label.rows
                );
                let button = d.widget_matches("Copy");
                assert_eq!(button.len(), 1, "{what}");
                assert!(
                    button[0].rect.contains_rect(label.rect),
                    "{what}: the label {:?} inside its button {:?}",
                    label.rect,
                    button[0].rect
                );
            }
        }
    );
}

/// One more frame, and of each text drawn in it that contains `needle`: the zoom its galley
/// was laid out at. With them, the zoom the frame was drawn at.
fn galley_zooms(d: &mut Driver, needle: &str) -> (Vec<f32>, f32) {
    fn walk(shape: &Shape, needle: &str, out: &mut Vec<f32>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, needle, out)),
            Shape::Text(text) if text.galley.text().contains(needle) => {
                out.push(text.galley.pixels_per_point);
            }
            _ => {}
        }
    }
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, d.viewport)),
        focused: true,
        time: Some(d.clock),
        ..Default::default()
    };
    d.clock += 1.0 / 60.0;
    let app = &mut d.app;
    let frame = &mut d.frame;
    let mut output = d.ctx.run_ui(input, |ui| {
        eframe::App::logic(app, ui.ctx(), frame);
        eframe::App::ui(app, ui, frame);
    });
    output.textures_delta.clear();
    let mut zooms = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, needle, &mut zooms);
    }
    (zooms, output.pixels_per_point)
}

/// Review 2026-11-18, B23: with the text column at its widest (a wide window) a zoom step
/// changed nothing the preview's layouts were kept by, and its text stayed laid out at the old
/// zoom: drawn from the old zoom's glyphs, blurred.
#[test]
fn e2e_the_preview_lays_its_text_out_again_at_the_new_zoom() {
    run_isolated!(
        "e2e_the_preview_lays_its_text_out_again_at_the_new_zoom",
        |area| {
            let text: String = (0..12)
                .map(|i| format!("Paragraph number {i} of the document.\n\n"))
                .collect();
            let repo = md_repo(area, &[("README.md", format!("# Title\n\n{text}"))]);
            let mut d = Driver::open(&repo);
            d.viewport = vec2(2400.0, 1200.0);
            d.settle();
            open_preview(&mut d, "README.md");
            let (before, zoom_before) = galley_zooms(&mut d, "Paragraph number");
            assert!(
                !before.is_empty(),
                "the preview shows: {:?}",
                d.visible_labels()
            );
            assert!(
                before.iter().all(|z| *z == zoom_before),
                "{before:?} at {zoom_before}"
            );

            d.key(Key::Equals, Modifiers::CTRL);
            d.settle_until_still();
            let (after, zoom_after) = galley_zooms(&mut d, "Paragraph number");
            assert_ne!(zoom_before, zoom_after, "Ctrl+= zooms in");
            assert!(!after.is_empty());
            assert!(
                after.iter().all(|z| *z == zoom_after),
                "after the zoom step to {zoom_after} the preview draws text laid out at {after:?}"
            );
        }
    );
}

// Review 2026-11-25, phase 9: the way back, Previous / Next File, a deleted file's eye, the View
// menu's tick, and images that are symbolic links. From the review's exploratory tests
// (`flows_flowe.rs`, `flows_markdown.rs`).

/// A repository whose README links to a guide changed by the second commit, the README's text
/// changed by it too. Each link is a paragraph of its own, so the tests find it by its text.
fn back_repo(area: &Path) -> (PathBuf, String, String) {
    let repo = area.join("back-repo");
    fs::create_dir_all(repo.join("docs")).expect("create docs");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(
        repo.join("README.md"),
        "# Demo Readme\n\n[the guide](docs/GUIDE.md)\n\nSome text.\n",
    )
    .expect("write README.md");
    fs::write(
        repo.join("docs/GUIDE.md"),
        "# Old Guide\n\n[back home](../README.md)\n\nOld steps.\n",
    )
    .expect("write GUIDE.md");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "first docs commit"]);
    let first = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    fs::write(
        repo.join("README.md"),
        "# Demo Readme\n\n[the guide](docs/GUIDE.md)\n\nSome text, changed.\n",
    )
    .expect("rewrite README.md");
    fs::write(
        repo.join("docs/GUIDE.md"),
        "# New Guide\n\n[back home](../README.md)\n\nNew steps.\n",
    )
    .expect("rewrite GUIDE.md");
    git(&repo, &["commit", "-qam", "second guide commit"]);
    let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    fs::write(repo.join("notes.txt"), "draft\n").expect("write notes.txt");
    (canonical_path(&repo).expect("canonicalize"), first, head)
}

/// Waits until the file view's text is read (a file of a commit, on a worker) and drawn.
pub(super) fn read_shown(d: &mut Driver, what: &str) {
    d.run_until(what, |app| {
        app.editor_revision_read.is_none()
            && app
                .editor_file_content
                .as_ref()
                .is_some_and(|text| app.markdown.has_doc(text))
    });
    d.settle_until_still();
}

fn diff_shown(app: &CtrlGitApp) -> bool {
    app.inspector_state.diff_content.is_some() && !app.diff_loading
}

/// The diff of `path_label` in the commit `hash`, opened by a click on its row.
fn commit_file_diff(d: &mut Driver, hash: &str, path_label: &str) {
    d.app.select_commit_in_graph(hash.to_string());
    let hash = hash.to_string();
    d.run_until("the commit's files", move |app| {
        app.commit_detail.as_ref().is_some_and(|c| c.hash == hash)
    });
    d.settle();
    d.click_label(path_label);
    d.run_until("the file's diff", diff_shown);
    d.settle_until_still();
}

/// The diff of `path` is on screen, not the file view.
fn back_at_diff_of(app: &CtrlGitApp, path: &str) -> bool {
    app.editor_file_path.is_none()
        && app
            .inspector_state
            .selected_file
            .as_ref()
            .is_some_and(|f| f.path == path)
        && app.inspector_state.diff_content.is_some()
}

/// CHANGELOG: "`Alt+←` and the mouse's back button go back to that diff too, after the links
/// followed". From a commit's README diff: the eye, a link followed, Alt+← back to the README,
/// Alt+← again back to the README's diff (review 2026-11-25, M12).
#[test]
fn e2e_alt_left_goes_back_to_the_diff_after_the_links_followed() {
    run_isolated!(
        "e2e_alt_left_goes_back_to_the_diff_after_the_links_followed",
        |area| {
            let (repo, _first, head) = back_repo(area);
            let mut d = Driver::open(&repo);
            commit_file_diff(&mut d, &head, "README.md");
            d.click_label(&preview_label());
            d.run_until("the README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "the README read");
            d.click_label("the guide");
            d.run_until("the guide", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            read_shown(&mut d, "the guide read");
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("back to the README", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "the README read again");
            assert_eq!(d.app.editor_revision.as_deref(), Some(head.as_str()));
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("the README's diff", diff_shown);
            d.settle_until_still();
            assert!(
                back_at_diff_of(&d.app, "README.md"),
                "the second Alt+← goes back to the README's diff: file view {:?}, selected {:?}",
                d.app.editor_file_path,
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| &f.path)
            );
        }
    );
}

/// The same from the working tree's diff, the link read from the disk.
#[test]
fn e2e_alt_left_after_a_link_goes_back_to_the_working_trees_diff() {
    run_isolated!(
        "e2e_alt_left_after_a_link_goes_back_to_the_working_trees_diff",
        |area| {
            let (repo, _first, _head) = back_repo(area);
            fs::write(
                repo.join("README.md"),
                "# Demo Readme\n\n[the guide](docs/GUIDE.md)\n\nSome text.\n\nMore words.\n",
            )
            .unwrap();
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "README.md", "More words");
            d.click_label(&preview_label());
            d.run_until("the README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            markdown_shown(&mut d, "README read");
            d.click_label("the guide");
            d.run_until("the guide", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            markdown_shown(&mut d, "guide read");
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("back to the README", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            markdown_shown(&mut d, "README read again");
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("the README's diff", diff_shown);
            d.settle_until_still();
            assert!(
                back_at_diff_of(&d.app, "README.md")
                    && matches!(d.app.active_diff_source, Some(DiffSource::Unstaged)),
                "Alt+← after the link goes back to the README's diff: editor {:?}, selected {:?}, diff source {:?}",
                d.app.editor_file_path,
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| &f.path),
                d.app.active_diff_source
            );
        }
    );
}

/// The way back of an earlier visit to the file view (a link followed from **Files**), kept
/// while a diff hid the file view, took Alt+← from a diff's preview to that old file instead of
/// the diff (review 2026-11-25, M13).
#[test]
fn e2e_alt_left_from_a_diffs_preview_ignores_an_older_way_back() {
    run_isolated!(
        "e2e_alt_left_from_a_diffs_preview_ignores_an_older_way_back",
        |area| {
            let (repo, first, _head) = back_repo(area);
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("README.md".into(), None);
            read_shown(&mut d, "the README read");
            d.click_label("the guide");
            d.run_until("the guide", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            read_shown(&mut d, "the guide read");
            assert_eq!(d.app.preview_back.len(), 1);
            commit_file_diff(&mut d, &first, "README.md");
            d.click_label(&preview_label());
            d.run_until("the first README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
                    && app.editor_revision.as_deref() == Some(first.as_str())
            });
            read_shown(&mut d, "the first README read");
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.settle_until_still();
            assert!(
                back_at_diff_of(&d.app, "README.md"),
                "Alt+← goes back to the diff: file view {:?} at {:?}, back {:?}",
                d.app.editor_file_path,
                d.app.editor_revision,
                d.app.preview_back
            );
        }
    );
}

/// One click of the mouse's back button (pressed, then released) on a diff's preview: back to
/// that diff, not past it (review 2026-11-25, M11).
#[test]
fn e2e_the_mouse_back_button_goes_back_to_the_diff() {
    run_isolated!("e2e_the_mouse_back_button_goes_back_to_the_diff", |area| {
        let (repo, _first, head) = back_repo(area);
        let mut d = Driver::open(&repo);
        commit_file_diff(&mut d, &head, "README.md");
        d.click_label(&preview_label());
        d.run_until("the README's preview", |app| {
            app.editor_file_path.as_deref() == Some("README.md")
        });
        read_shown(&mut d, "the README read");
        let at = d.text_center("Some text, changed.").expect("the text");
        d.click_with(at, PointerButton::Extra1);
        for _ in 0..30 {
            d.settle();
        }
        d.settle_until_still();
        assert!(
            back_at_diff_of(&d.app, "README.md"),
            "one back click lands on the README's diff: file view {:?}, selected {:?}, diff {}",
            d.app.editor_file_path,
            d.app
                .inspector_state
                .selected_file
                .as_ref()
                .map(|f| &f.path),
            d.app.inspector_state.diff_content.is_some()
        );
    });
}

/// One click of the mouse's back button goes back one link, as Alt+← does (review 2026-11-25,
/// M11).
#[test]
fn e2e_one_mouse_back_click_goes_back_one_link() {
    run_isolated!("e2e_one_mouse_back_click_goes_back_one_link", |area| {
        let (repo, _first, _head) = back_repo(area);
        let mut d = Driver::open(&repo);
        d.app.open_markdown_preview("README.md".into(), None);
        read_shown(&mut d, "the README read");
        d.click_label("the guide");
        d.run_until("the guide", |app| {
            app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
        });
        read_shown(&mut d, "the guide read");
        d.click_label("back home");
        d.run_until("the README again", |app| {
            app.editor_file_path.as_deref() == Some("README.md")
        });
        read_shown(&mut d, "the README read again");
        assert_eq!(d.app.preview_back.len(), 2);
        let at = d.text_center("Some text, changed.").expect("the text");
        d.click_with(at, PointerButton::Extra1);
        d.settle_until_still();
        assert_eq!(
            d.app.editor_file_path.as_deref(),
            Some("docs/GUIDE.md"),
            "one back click: the guide, the page before (way back left {:?})",
            d.app.preview_back
        );
    });
}

/// Out of Settings, one click of the back button shows the graph tab as it was: the diff open
/// there stays (review 2026-11-25, M11).
#[test]
fn e2e_one_mouse_back_click_out_of_settings_keeps_the_diff() {
    run_isolated!(
        "e2e_one_mouse_back_click_out_of_settings_keeps_the_diff",
        |area| {
            let (repo, _first, head) = back_repo(area);
            let mut d = Driver::open(&repo);
            commit_file_diff(&mut d, &head, "README.md");
            d.app.active_tab = AppTab::Settings;
            d.settle_until_still();
            let at = d.viewport.to_pos2() * 0.5;
            d.click_with(at, PointerButton::Extra1);
            d.settle_until_still();
            assert_eq!(d.app.active_tab, AppTab::Graph);
            assert!(
                back_at_diff_of(&d.app, "README.md"),
                "the diff is still open: selected {:?}",
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| &f.path)
            );
        }
    );
}

/// Previous / Next File from the preview of a commit's README: the next file as that commit
/// has it, "at" it, its row marked; the working tree's was shown (review 2026-11-25, M14).
#[test]
fn e2e_next_file_from_a_commits_preview_shows_the_commits_version() {
    run_isolated!(
        "e2e_next_file_from_a_commits_preview_shows_the_commits_version",
        |area| {
            let (repo, first, _head) = back_repo(area);
            let mut d = Driver::open(&repo);
            commit_file_diff(&mut d, &first, "README.md");
            d.click_label(&preview_label());
            d.run_until("the README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "the README read");
            assert_eq!(d.app.editor_revision.as_deref(), Some(first.as_str()));
            // Folders first: the file before README.md is docs/GUIDE.md.
            d.app.step_inspector_file(false);
            d.run_until("the guide in the file view", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
                    && app.editor_file_content.is_some()
            });
            read_shown(&mut d, "the guide read");
            assert!(
                d.app
                    .commit_detail
                    .as_ref()
                    .is_some_and(|c| c.hash == first),
                "the first commit still selected"
            );
            assert_eq!(d.app.editor_revision.as_deref(), Some(first.as_str()));
            assert!(
                d.has("Old Guide") && !d.has("New Guide"),
                "the guide as the selected commit has it (revision {:?}): {:?}",
                d.app.editor_revision,
                d.visible_labels()
            );
            assert!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|f| f.path == "docs/GUIDE.md"),
                "its row marked: {:?}",
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| &f.path)
            );
            // Next File: back to the README, as that commit has it.
            d.app.step_inspector_file(true);
            d.run_until("the README again", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "the README read again");
            assert_eq!(d.app.editor_revision.as_deref(), Some(first.as_str()));
            assert!(d.has("Some text."), "{:?}", d.visible_labels());
        }
    );
}

/// The eye on the diff of a Markdown file deleted in the working tree shows the version
/// deleted, as the last commit has it; it said only "deleted" in the status bar (review
/// 2026-11-25, B12). The eye again goes back to the deletion's diff.
#[test]
fn e2e_the_eye_of_a_deleted_markdown_files_diff_shows_the_version_deleted() {
    run_isolated!(
        "e2e_the_eye_of_a_deleted_markdown_files_diff_shows_the_version_deleted",
        |area| {
            let (repo, _first, head) = back_repo(area);
            fs::remove_file(repo.join("README.md")).unwrap();
            let mut d = Driver::open(&repo);
            let readme = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.working.unstaged.iter().find(|f| f.path == "README.md"))
                .cloned()
                .expect("README.md deleted");
            assert!(readme.status.contains('D'), "{readme:?}");
            d.app.inspector_state.is_working_tree = true;
            d.app.inspector_state.is_staged = false;
            d.app.inspector_state.selected_file = Some(readme.clone());
            d.app.request_file_diff(DiffSource::Unstaged, &readme, true);
            d.run_until("the deletion's diff", diff_shown);
            d.settle_until_still();
            assert_eq!(d.toggled(&preview_label()), Some(false));
            d.click_label(&preview_label());
            d.run_until("the deleted README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "the deleted README read");
            assert!(
                d.app.markdown_preview_visible(),
                "the preview of the version deleted; status {:?}",
                status(&d.app)
            );
            assert_eq!(d.app.editor_revision.as_deref(), Some(head.as_str()));
            assert!(d.has("Some text, changed."), "{:?}", d.visible_labels());
            d.click_label(&preview_label());
            d.run_until("the deletion's diff", diff_shown);
            d.settle_until_still();
            assert!(back_at_diff_of(&d.app, "README.md"));
            assert!(matches!(
                d.app.active_diff_source,
                Some(DiffSource::Unstaged)
            ));
        }
    );
}

/// *View → Markdown Preview* is ticked while the preview is on screen; the row of the change it
/// was opened from stays marked in the commit's list (review 2026-11-25, B13).
#[test]
fn e2e_the_view_menu_ticks_the_markdown_preview_and_its_row_stays_marked() {
    run_isolated!(
        "e2e_the_view_menu_ticks_the_markdown_preview_and_its_row_stays_marked",
        |area| {
            let (repo, _first, head) = back_repo(area);
            let mut d = Driver::open(&repo);
            commit_file_diff(&mut d, &head, "README.md");
            d.click_label("View");
            assert_eq!(d.toggled("Markdown Preview"), Some(false));
            assert!(
                d.has(&crate::keys::Shortcut::MarkdownPreview.label()),
                "the entry shows its keys: {:?}",
                d.visible_labels()
            );
            d.click_label("Markdown Preview");
            d.run_until("the README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "the README read");
            assert!(d.app.markdown_preview_visible());
            assert!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|f| f.path == "README.md"),
                "the README's row stays marked: {:?}",
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| &f.path)
            );
            // A refresh reads no diff over the preview.
            d.app.refresh_state();
            for _ in 0..10 {
                d.settle();
            }
            d.settle_until_still();
            assert!(d.app.markdown_preview_visible(), "still the preview");
            d.click_label("View");
            assert_eq!(d.toggled("Markdown Preview"), Some(true));
            d.click_label("Markdown Preview");
            d.run_until("the README's diff", diff_shown);
            d.settle_until_still();
            assert!(back_at_diff_of(&d.app, "README.md"));
            d.click_label("View");
            assert_eq!(d.toggled("Markdown Preview"), Some(false));
            d.key(Key::Escape, Modifiers::NONE);
        }
    );
}

/// Whether the preview of `doc` has read `url`, and how: "ready", "failed", "loading", "none".
pub(super) fn image_state(app: &CtrlGitApp, doc: &str, url: &str) -> &'static str {
    let source = crate::markdown::Source {
        root: &app.repo_root,
        rev: None,
        path: doc,
    };
    match app.markdown.images.state(&source, url) {
        None => "none",
        Some(crate::markdown::images::ImageState::Loading) => "loading",
        Some(crate::markdown::images::ImageState::Ready { .. }) => "ready",
        Some(crate::markdown::images::ImageState::Failed(_)) => "failed",
    }
}

/// Images of the working tree that are symbolic links: out of the repository (absolute,
/// relative, through a linked folder) they are not read; to a file inside they are shown, as
/// Matteo chose (review 2026-11-25, M10). The preview read and showed a file outside.
#[cfg(unix)]
#[test]
fn e2e_an_image_symlinked_out_of_the_repository_is_not_read() {
    run_isolated!(
        "e2e_an_image_symlinked_out_of_the_repository_is_not_read",
        |area| {
            let outside = area.join("outside");
            fs::create_dir_all(&outside).unwrap();
            image::RgbImage::from_pixel(6, 3, image::Rgb([200, 10, 10]))
                .save(outside.join("private.png"))
                .unwrap();
            let repo = area.join("sym");
            fs::create_dir_all(repo.join("assets")).unwrap();
            fs::create_dir_all(repo.join("brand")).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            image::RgbImage::from_pixel(4, 2, image::Rgb([40, 120, 220]))
                .save(repo.join("brand/logo.png"))
                .unwrap();
            use std::os::unix::fs::symlink as link;
            link(outside.join("private.png"), repo.join("assets/x.png")).unwrap();
            link("../../outside/private.png", repo.join("assets/y.png")).unwrap();
            link(&outside, repo.join("assets/out")).unwrap();
            link("../brand/logo.png", repo.join("assets/logo.png")).unwrap();
            fs::write(
                repo.join("README.md"),
                "# Sym\n\n![absolute](assets/x.png)\n\n<img src=\"assets/y.png\" width=40>\n\n\
                 ![folder](assets/out/private.png)\n\n![inside](assets/logo.png)\n",
            )
            .unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "sym"]);
            fs::write(repo.join("notes.txt"), "draft\n").unwrap();
            let repo = canonical_path(&repo).unwrap();
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("README.md".into(), None);
            read_shown(&mut d, "the README read");
            let urls = [
                "assets/x.png",
                "assets/y.png",
                "assets/out/private.png",
                "assets/logo.png",
            ];
            d.run_until("the images settled", |app| {
                urls.iter()
                    .all(|u| matches!(image_state(app, "README.md", u), "ready" | "failed"))
            });
            let shown: Vec<_> = urls
                .iter()
                .map(|u| (*u, image_state(&d.app, "README.md", u)))
                .collect();
            assert_eq!(
                shown,
                vec![
                    ("assets/x.png", "failed"),
                    ("assets/y.png", "failed"),
                    ("assets/out/private.png", "failed"),
                    ("assets/logo.png", "ready"),
                ],
                "only the link inside the repository is read"
            );
        }
    );
}

/// A link of the preview to a Markdown file that is a symbolic link out of the repository is
/// not opened (review 2026-11-25, M10).
#[cfg(unix)]
#[test]
fn e2e_a_link_to_a_markdown_file_symlinked_out_of_the_repository_is_not_opened() {
    run_isolated!(
        "e2e_a_link_to_a_markdown_file_symlinked_out_of_the_repository_is_not_opened",
        |area| {
            let (repo, _first, _head) = back_repo(area);
            fs::write(area.join("private.md"), "# Private Notes\n").unwrap();
            std::os::unix::fs::symlink(area.join("private.md"), repo.join("docs/NOTES.md"))
                .unwrap();
            fs::write(
                repo.join("README.md"),
                "# Demo Readme\n\n[the notes](docs/NOTES.md)\n\nSome text.\n",
            )
            .unwrap();
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("README.md".into(), None);
            read_shown(&mut d, "the README read");
            d.click_label("the notes");
            d.settle_until_still();
            assert_eq!(d.app.editor_file_path.as_deref(), Some("README.md"));
            assert!(
                status(&d.app).contains("out of the repository"),
                "{:?}",
                status(&d.app)
            );
            assert!(!d.has("Private Notes"));
        }
    );
}

/// An SVG declaring `height="3e38"`: its own size was the image's block height, and two of them
/// added up to infinity in the view's positions, NaN after End (a panic in a debug build;
/// review 2026-11-25, M16).
#[test]
fn e2e_an_svg_declaring_a_huge_height_keeps_the_view_finite() {
    run_isolated!(
        "e2e_an_svg_declaring_a_huge_height_keeps_the_view_finite",
        |area| {
            let (repo, _first, _head) = back_repo(area);
            fs::write(
                repo.join("tall.svg"),
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="3e38"><rect width="1" height="1" fill="red"/></svg>"#,
            )
            .unwrap();
            fs::write(
                repo.join("TALL.md"),
                "# Tall\n\n![a](tall.svg)\n\nmiddle\n\n![b](./tall.svg?x)\n\nThe end words.\n",
            )
            .unwrap();
            let mut d = Driver::open(&repo);
            // The app asks the GPU for 8192 at least (`apps/ctrlgit/src/main.rs`).
            d.step_with(Vec::new(), |raw| raw.max_texture_side = Some(8192));
            d.app.open_markdown_preview("TALL.md".into(), None);
            markdown_shown(&mut d, "TALL read");
            d.run_until("the SVG drawn", |app| {
                image_state(app, "TALL.md", "tall.svg") == "ready"
            });
            d.settle_until_still();
            let at = d.text_center("Tall").expect("heading");
            d.step(vec![Event::PointerMoved(at)]);
            d.key(Key::End, Modifiers::NONE);
            d.settle_until_still();
            let offset = d.app.markdown.view.scroll_offset();
            assert!(offset.is_finite(), "the view's offset is {offset}");
            assert!(
                d.has("The end words."),
                "End shows the end of the document: {:?}",
                d.visible_labels()
            );
        }
    );
}

/// The alt text of an image of the repository not shown (missing, or still loading) was painted
/// whole, every frame, outside the 64 KB a block shows: a 2 MB `alt` was laid out in one line
/// (review 2026-11-25, M17).
#[test]
fn e2e_a_huge_alt_text_is_cut_like_a_block() {
    run_isolated!("e2e_a_huge_alt_text_is_cut_like_a_block", |area| {
        let (repo, _first, _head) = back_repo(area);
        let alt = |n: usize| "word ".repeat(n / 5);
        fs::write(
            repo.join("SMALL.md"),
            format!(
                "# Small\n\n<img src=\"missing.png\" alt=\"{}\">\n",
                alt(60_000)
            ),
        )
        .unwrap();
        fs::write(
            repo.join("HUGE.md"),
            format!(
                "# Huge\n\n<img src=\"missing.png\" alt=\"{}\">\n",
                alt(2_000_000)
            ),
        )
        .unwrap();
        let mut d = Driver::open(&repo);
        let frame = |d: &mut Driver, file: &str| {
            d.app.open_markdown_preview(file.into(), None);
            markdown_shown(d, "read");
            d.run_until("the image answered", |app| {
                image_state(app, file, "missing.png") == "failed"
            });
            d.settle_until_still();
            // A frame that lays the view out again: the text size changes the layout key.
            let started = std::time::Instant::now();
            d.key(Key::Plus, Modifiers::COMMAND);
            d.step(Vec::new());
            let took = started.elapsed();
            d.key(Key::Minus, Modifiers::COMMAND);
            d.settle_until_still();
            took
        };
        let small = frame(&mut d, "SMALL.md");
        let huge = frame(&mut d, "HUGE.md");
        eprintln!("60 KB alt: {small:?}, 2 MB alt: {huge:?}");
        assert!(
            huge < small * 4 + Duration::from_millis(200),
            "a 2 MB alt took {huge:?} to draw, 60 KB {small:?}"
        );
        let ctx = d.ctx.clone();
        let text = d.app.editor_file_content.clone().expect("HUGE.md");
        let block = d.app.markdown.doc(&ctx, &text).expect("read");
        let alt_len = block
            .blocks
            .iter()
            .find_map(|b| match &b.kind {
                crate::markdown::parse::Kind::Image { alt, .. } => Some(alt.len()),
                _ => None,
            })
            .expect("the image's block");
        assert!(
            alt_len <= crate::markdown::parse::MAX_ALT_BYTES + 4,
            "{alt_len}"
        );
    });
}

// The counter-review of phase 9: what the row marked under a diff's preview must not do, and
// the paths around the way back that held.

fn changed_docs_repo(area: &Path) -> PathBuf {
    let (repo, _first, _head) = back_repo(area);
    fs::write(
        repo.join("README.md"),
        "# Demo Readme\n\n[the guide](docs/GUIDE.md)\n\nSome text.\n\nMore words.\n",
    )
    .unwrap();
    fs::write(
        repo.join("docs/GUIDE.md"),
        "# New Guide\n\n[back home](../README.md)\n\nNew steps, edited.\n",
    )
    .unwrap();
    repo
}

fn preview_from_unstaged_diff(d: &mut Driver) {
    open_unstaged_diff(d, "README.md", "More words");
    d.settle_until_still();
    d.click_label(&preview_label());
    d.run_until("the README's preview", |app| {
        app.editor_file_path.as_deref() == Some("README.md")
    });
    markdown_shown(d, "README read");
    assert!(d.app.markdown_preview_visible());
}

fn marked(app: &CtrlGitApp) -> Option<String> {
    app.inspector_state
        .selected_file
        .as_ref()
        .map(|f| f.path.clone())
}

/// One Esc closes a diff's preview: the row's mark took the first one (counter-review of review
/// 2026-11-25, phase 9, B13).
#[test]
fn e2e_one_esc_closes_a_diffs_preview_and_its_rows_mark() {
    run_isolated!(
        "e2e_one_esc_closes_a_diffs_preview_and_its_rows_mark",
        |area| {
            let repo = changed_docs_repo(area);
            let mut d = Driver::open(&repo);
            preview_from_unstaged_diff(&mut d);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle_until_still();
            assert!(
                d.app.editor_file_path.is_none(),
                "one Esc leaves the preview (as before the change): file view {:?}, selected {:?}",
                d.app.editor_file_path,
                marked(&d.app)
            );
        }
    );
}

/// Ctrl+W closes a diff's preview and its row's mark: left marked, the next refresh opened the
/// diff unasked (counter-review of phase 9, B13).
#[test]
fn e2e_a_diffs_preview_closed_leaves_no_diff_to_reopen() {
    run_isolated!(
        "e2e_a_diffs_preview_closed_leaves_no_diff_to_reopen",
        |area| {
            let repo = changed_docs_repo(area);
            let mut d = Driver::open(&repo);
            preview_from_unstaged_diff(&mut d);
            d.key(Key::W, Modifiers::COMMAND);
            d.settle_until_still();
            assert!(d.app.editor_file_path.is_none());
            d.app.refresh_state();
            for _ in 0..20 {
                d.settle();
            }
            d.settle_until_still();
            assert!(
                d.app.inspector_state.diff_content.is_none(),
                "closed with Ctrl+W, the README's diff opened by itself on the next refresh (selected {:?})",
                marked(&d.app)
            );
        }
    );
}

/// Space on a diff's preview stages nothing: the row only marked was staged, and the next
/// file's diff shown (counter-review of phase 9, B13).
#[test]
fn e2e_space_on_a_diffs_preview_stages_nothing() {
    run_isolated!("e2e_space_on_a_diffs_preview_stages_nothing", |area| {
        let repo = changed_docs_repo(area);
        let mut d = Driver::open(&repo);
        preview_from_unstaged_diff(&mut d);
        d.key(Key::Space, Modifiers::NONE);
        for _ in 0..20 {
            d.settle();
        }
        d.settle_until_still();
        let staged = git_stdout(&repo, &["diff", "--cached", "--name-only"]);
        assert!(
            staged.trim().is_empty(),
            "Space on the preview staged {staged:?}"
        );
    });
}

/// The eye on a deletion staged with `git rm` shows the version deleted, `HEAD`'s (B12).
#[test]
fn e2e_the_eye_of_a_staged_deletion_shows_the_version_deleted() {
    run_isolated!(
        "e2e_the_eye_of_a_staged_deletion_shows_the_version_deleted",
        |area| {
            let (repo, _first, head) = back_repo(area);
            git(&repo, &["rm", "-q", "README.md"]);
            let mut d = Driver::open(&repo);
            let readme = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.working.staged.iter().find(|f| f.path == "README.md"))
                .cloned()
                .expect("README.md staged deletion");
            d.app.inspector_state.is_working_tree = true;
            d.app.inspector_state.is_staged = true;
            d.app.inspector_state.selected_file = Some(readme.clone());
            d.app.request_file_diff(DiffSource::Staged, &readme, true);
            d.run_until("the deletion's diff", diff_shown);
            d.settle_until_still();
            d.click_label(&preview_label());
            d.settle_until_still();
            for _ in 0..20 {
                d.settle();
            }
            assert_eq!(d.app.editor_revision.as_deref(), Some(head.as_str()));
        }
    );
}

fn fake_parent(d: &mut Driver, area: &Path) -> String {
    let parent = area.join("parent-repo");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    let parent = canonical_path(&parent)
        .unwrap()
        .to_string_lossy()
        .to_string();
    d.app.repo_state.as_mut().unwrap().parent_repo = Some(ctrlgit_core::types::RepoInfo {
        root: parent.clone(),
        name: "parent-repo".into(),
    });
    parent
}

/// In a "submodule" (parent_repo set): mouse back on a diff closes the diff only; again goes to
/// the parent.
#[test]
fn e2e_back_in_a_submodule_closes_the_diff_before_going_to_the_parent() {
    run_isolated!(
        "e2e_back_in_a_submodule_closes_the_diff_before_going_to_the_parent",
        |area| {
            let repo = changed_docs_repo(area);
            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();
            let parent = fake_parent(&mut d, area);
            open_unstaged_diff(&mut d, "README.md", "More words");
            d.settle_until_still();
            let at = d.viewport.to_pos2() * 0.5;
            d.click_with(at, PointerButton::Extra1);
            d.settle_until_still();
            assert_eq!(d.app.repo_root, root, "still in the submodule");
            assert!(d.app.inspector_state.diff_content.is_none(), "diff closed");
            // Alt+← from a preview opened from the diff: back to the diff, then closed, then parent.
            open_unstaged_diff(&mut d, "README.md", "More words");
            d.settle_until_still();
            d.click_label(&preview_label());
            d.run_until("preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            markdown_shown(&mut d, "README read");
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.settle_until_still();
            assert_eq!(d.app.repo_root, root);
            assert!(back_at_diff_of(&d.app, "README.md"));
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.settle_until_still();
            assert_eq!(d.app.repo_root, root);
            assert!(d.app.inspector_state.diff_content.is_none());
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.settle_until_still();
            for _ in 0..10 {
                d.settle();
            }
            assert_eq!(d.app.repo_root, parent, "nothing open: to the parent");
        }
    );
}

/// M14: a commit that deletes a file; stepping to it from the commit's README preview shows the
/// version deleted (the parent's).
#[test]
fn e2e_next_file_to_a_file_the_commit_deletes_shows_the_version_deleted() {
    run_isolated!(
        "e2e_next_file_to_a_file_the_commit_deletes_shows_the_version_deleted",
        |area| {
            let repo = area.join("del-repo");
            fs::create_dir_all(&repo).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "x"]);
            git(&repo, &["config", "user.email", "x@example.invalid"]);
            fs::write(repo.join("README.md"), "# Readme\n\nOne.\n").unwrap();
            fs::write(repo.join("gone.md"), "# Gone Doc\n\nBye.\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "one"]);
            let first = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            fs::write(repo.join("README.md"), "# Readme\n\nTwo.\n").unwrap();
            git(&repo, &["rm", "-q", "gone.md"]);
            git(&repo, &["commit", "-qam", "two"]);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            fs::write(repo.join("notes.txt"), "draft\n").unwrap();
            let repo = canonical_path(&repo).unwrap();
            let mut d = Driver::open(&repo);
            commit_file_diff(&mut d, &head, "README.md");
            d.click_label(&preview_label());
            d.run_until("preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "readme read");
            // Three quick steps, no wait in between, then wait.
            d.app.step_inspector_file(true);
            d.app.step_inspector_file(true);
            d.app.step_inspector_file(true);
            for _ in 0..30 {
                d.settle();
            }
            d.settle_until_still();
            assert_eq!(
                d.app.editor_file_path,
                marked(&d.app),
                "the file shown is the row marked"
            );
            for _ in 0..2 {
                if d.app.editor_file_path.as_deref() == Some("gone.md") {
                    break;
                }
                d.app.step_inspector_file(true);
                d.run_until("stepped", |app| app.editor_revision_read.is_none());
                d.settle_until_still();
            }
            assert_eq!(d.app.editor_file_path.as_deref(), Some("gone.md"));
            assert_eq!(d.app.editor_revision.as_deref(), Some(first.as_str()));
            read_shown(&mut d, "gone read");
            assert!(d.has("Gone Doc"), "{:?}", d.visible_labels());
        }
    );
}

/// A Markdown file that is a symbolic link out of the repository is not read for its preview:
/// *Open Markdown Preview* and the eye showed it (counter-review of phase 9, M10).
#[cfg(unix)]
#[test]
fn e2e_a_markdown_file_symlinked_out_of_the_repository_is_not_read() {
    run_isolated!(
        "e2e_a_markdown_file_symlinked_out_of_the_repository_is_not_read",
        |area| {
            let (repo, _first, _head) = back_repo(area);
            fs::write(area.join("private.md"), "# Private Notes\n").unwrap();
            std::os::unix::fs::symlink(area.join("private.md"), repo.join("NOTES.md")).unwrap();
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("NOTES.md".into(), None);
            for _ in 0..20 {
                d.settle();
            }
            d.settle_until_still();
            assert!(
                !d.has("Private Notes"),
                "the preview shows a file outside the repository"
            );
        }
    );
}

/// A step's read still pending when a row of the list is clicked: the diff clicked stays.
#[test]
fn e2e_a_row_clicked_while_a_step_is_read_keeps_its_diff() {
    run_isolated!(
        "e2e_a_row_clicked_while_a_step_is_read_keeps_its_diff",
        |area| {
            let (repo, first, _head) = back_repo(area);
            let mut d = Driver::open(&repo);
            commit_file_diff(&mut d, &first, "README.md");
            d.click_label(&preview_label());
            d.run_until("preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "readme read");
            d.app.step_inspector_file(false);
            assert!(d.app.editor_revision_read.is_some(), "a read pending");
            // What a click on README.md's row does (`InspectorAction::SelectFile`), before the
            // read's answer is taken.
            let file = d
                .app
                .commit_detail
                .as_ref()
                .unwrap()
                .files
                .iter()
                .find(|f| f.path == "README.md")
                .cloned()
                .unwrap();
            d.app.inspector_state.selected_file = Some(file.clone());
            let source = d.app.commit_detail.as_ref().unwrap().diff_source_for(&file);
            d.app.request_file_diff(source, &file, true);
            for _ in 0..30 {
                d.settle();
            }
            d.settle_until_still();
            assert!(
                back_at_diff_of(&d.app, "README.md")
                    || (marked(&d.app).as_deref() == Some("README.md")
                        && !d.app.file_view_on_screen()),
                "the README's diff clicked is on screen"
            );
        }
    );
}

/// No widget of the dialog has the keyboard focus (a click on its text takes it from the safe
/// button), so Alt+← is not stopped by a focused widget, only by the dialog being there.
fn no_focus(d: &mut Driver) {
    if let Some(id) = d.ctx.memory(|m| m.focused()) {
        d.ctx.memory_mut(|m| m.surrender_focus(id));
    }
}

/// Behind a dialog the back keys reach nothing: the mouse's back button and Alt+← closed the
/// diff under a dialog left open (code review 2026-11-25, merge of phases 7–9: the back keys
/// rewritten by phase 9 did not stop behind a dialog as phase 7 made every other key do).
#[test]
fn e2e_the_back_keys_reach_nothing_behind_a_dialog() {
    run_isolated!("e2e_the_back_keys_reach_nothing_behind_a_dialog", |area| {
        let (repo, _first, head) = back_repo(area);
        let mut d = Driver::open(&repo);
        commit_file_diff(&mut d, &head, "README.md");
        d.app.prompt_modal = Some(PromptModal::LfsLocks { locks: Vec::new() });
        d.settle_until_still();
        let at = d.viewport.to_pos2() * 0.5;
        d.click_with(at, PointerButton::Extra1);
        for _ in 0..10 {
            d.settle();
        }
        assert!(d.app.prompt_modal.is_some(), "the dialog stays");
        assert!(
            back_at_diff_of(&d.app, "README.md"),
            "the mouse's back button leaves the diff behind the dialog open"
        );
        no_focus(&mut d);
        d.key(Key::ArrowLeft, Modifiers::ALT);
        for _ in 0..10 {
            d.settle();
        }
        assert!(d.app.prompt_modal.is_some(), "the dialog stays");
        assert!(
            back_at_diff_of(&d.app, "README.md"),
            "Alt+← leaves the diff behind the dialog open"
        );
    });
}

/// In a submodule opened in CtrlGit, with a dialog open and nothing else: the back keys do not
/// open the parent repository, where the dialog's action would have run (code review
/// 2026-11-25, merge of phases 7–9).
#[test]
fn e2e_the_back_keys_stay_in_a_submodule_while_a_dialog_is_open() {
    run_isolated!(
        "e2e_the_back_keys_stay_in_a_submodule_while_a_dialog_is_open",
        |area| {
            let repo = changed_docs_repo(area);
            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();
            let parent = fake_parent(&mut d, area);
            d.app.prompt_modal = Some(PromptModal::LfsLocks { locks: Vec::new() });
            d.settle_until_still();
            let at = d.viewport.to_pos2() * 0.5;
            d.click_with(at, PointerButton::Extra1);
            for _ in 0..10 {
                d.settle();
            }
            assert_eq!(d.app.repo_root, root, "the mouse's back button: still here");
            no_focus(&mut d);
            d.key(Key::ArrowLeft, Modifiers::ALT);
            for _ in 0..10 {
                d.settle();
            }
            assert_eq!(d.app.repo_root, root, "Alt+←: still here");
            assert!(d.app.prompt_modal.is_some(), "the dialog stays");
            // Nothing was asked for behind the dialog: once it is closed, no opening of the
            // parent started then (its trust check, its read) goes on by itself.
            d.app.prompt_modal = None;
            d.settle_until_still();
            for _ in 0..50 {
                d.settle();
                std::thread::sleep(Duration::from_millis(5));
            }
            d.settle_until_still();
            assert_eq!(d.app.repo_root, root, "closing the dialog leaves us here");
            assert!(d.app.prompt_modal.is_none(), "and asks nothing");
            // With the dialog closed, the same key goes to the parent, as before.
            d.key(Key::ArrowLeft, Modifiers::ALT);
            for _ in 0..10 {
                d.settle();
            }
            assert_eq!(d.app.repo_root, parent, "nothing on top: to the parent");
        }
    );
}

/// Previous / Next File in the file view of a commit, onto a submodule's row: its diff, as a
/// click on the row shows it, not "does not exist at <commit>" with the file before still shown
/// under the submodule's row marked (code review 2026-11-25, merge of phases 7–9).
#[test]
fn e2e_next_file_from_a_commits_preview_onto_a_submodule_shows_its_diff() {
    run_isolated!(
        "e2e_next_file_from_a_commits_preview_onto_a_submodule_shows_its_diff",
        |area| {
            let (repo, first, _head) = back_repo(area);
            // A commit with the README and a submodule's commit (a gitlink).
            fs::write(
                repo.join("README.md"),
                "# Demo Readme\n\n[the guide](docs/GUIDE.md)\n\nWith a submodule.\n",
            )
            .expect("rewrite README.md");
            git(&repo, &["add", "README.md"]);
            git(
                &repo,
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    &format!("160000,{first},vendor"),
                ],
            );
            git(&repo, &["commit", "-qm", "add a submodule"]);
            let with_sub = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let mut d = Driver::open(&repo);
            commit_file_diff(&mut d, &with_sub, "README.md");
            d.click_label(&preview_label());
            d.run_until("the README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "the README read");
            // README.md, then vendor.
            d.app.step_inspector_file(true);
            d.run_until("the submodule's diff", |app| {
                app.editor_revision_read.is_none()
                    && app.editor_file_path.is_none()
                    && diff_shown(app)
            });
            d.settle_until_still();
            assert!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|f| f.path == "vendor"),
                "the submodule's row: {:?}",
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| &f.path)
            );
            let status = status_text(&d.app);
            assert!(
                !status.contains("does not exist"),
                "no false \"does not exist\": {status}"
            );
        }
    );
}

/// Esc (or the close button) while a file of a commit is being read for the file view, a link
/// of the preview followed: the view stays closed when the file arrives. It reopened by itself
/// (code review 2026-11-25, closing).
#[test]
fn e2e_a_file_view_closed_while_its_file_is_read_stays_closed() {
    run_isolated!(
        "e2e_a_file_view_closed_while_its_file_is_read_stays_closed",
        |area| {
            let (repo, first, _head) = back_repo(area);
            let mut d = Driver::open(&repo);
            commit_file_diff(&mut d, &first, "README.md");
            d.click_label(&preview_label());
            d.run_until("the README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "the README read");
            // A link to the guide at that commit, read on a worker; closed before it is shown.
            d.app.open_file_at(
                "docs/GUIDE.md".into(),
                Some(first.clone()),
                true,
                None,
                None,
            );
            assert!(
                d.app.editor_revision_read.is_some(),
                "the guide is being read"
            );
            d.app.close_file_view();
            for _ in 0..40 {
                d.settle();
                std::thread::sleep(Duration::from_millis(5));
            }
            d.settle_until_still();
            assert_eq!(
                d.app.editor_file_path, None,
                "the file view stays closed (revision {:?})",
                d.app.editor_revision
            );
        }
    );
}

/// In a submodule opened in CtrlGit, `Alt+←` on Settings leaves Settings, as the mouse's back
/// button does: it opened the parent repository with Settings still shown (code review
/// 2026-11-25, phase 10).
#[test]
fn e2e_alt_left_in_a_submodules_settings_leaves_settings_first() {
    run_isolated!(
        "e2e_alt_left_in_a_submodules_settings_leaves_settings_first",
        |area| {
            let repo = changed_docs_repo(area);
            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();
            let parent = fake_parent(&mut d, area);
            d.app.active_tab = AppTab::Settings;
            d.settle_until_still();
            no_focus(&mut d);
            d.key(Key::ArrowLeft, Modifiers::ALT);
            for _ in 0..10 {
                d.settle();
            }
            assert_eq!(d.app.active_tab, AppTab::Graph, "out of Settings");
            assert_eq!(d.app.repo_root, root, "still in the submodule");
            d.key(Key::ArrowLeft, Modifiers::ALT);
            for _ in 0..10 {
                d.settle();
            }
            assert_eq!(d.app.repo_root, parent, "then to the parent");
        }
    );
}

/// A link of a commit's preview followed (its file read on a worker), then a click on a row of
/// the commit's files before the read answers: the diff clicked stays on screen. Only Previous
/// / Next File checked for a click since; a link's read opened the file view over the diff
/// clicked (review 2026-11-26, B14).
#[test]
fn e2e_a_row_clicked_while_a_links_file_is_read_keeps_its_diff() {
    run_isolated!(
        "e2e_a_row_clicked_while_a_links_file_is_read_keeps_its_diff",
        |area| {
            let (repo, first) = docs_repo(area);
            let mut d = Driver::open(&repo);
            d.app.select_commit_in_graph(first.clone());
            let h = first.clone();
            d.run_until("the commit's files", move |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == h)
            });
            d.settle_until_still();
            // A link to the guide followed from the README's preview at that commit.
            d.app.open_file_at(
                "docs/GUIDE.md".into(),
                Some(first.clone()),
                true,
                None,
                None,
            );
            assert!(d.app.editor_revision_read.is_some(), "a read pending");
            // Then the README's row clicked, before any frame takes the answer.
            let file = d
                .app
                .commit_detail
                .as_ref()
                .unwrap()
                .files
                .iter()
                .find(|f| f.path == "README.md")
                .cloned()
                .unwrap();
            d.app.inspector_state.selected_file = Some(file.clone());
            let source = d.app.commit_detail.as_ref().unwrap().diff_source_for(&file);
            d.app.request_file_diff(source, &file, true);
            for _ in 0..30 {
                d.settle();
            }
            d.settle_until_still();
            assert!(
                d.app.editor_file_path.is_none()
                    && d.app
                        .inspector_state
                        .selected_file
                        .as_ref()
                        .is_some_and(|f| f.path == "README.md"),
                "the README's diff clicked is on screen; file view: {:?}",
                d.app.editor_file_path
            );
        }
    );
}
