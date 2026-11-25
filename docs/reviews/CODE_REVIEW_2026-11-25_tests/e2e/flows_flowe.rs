//! Exploratory tests of the review of 2026-11-25 (reviewer `flowe`): the Markdown preview in
//! use — its eye, the way back, README HTML and images.

#[allow(unused_imports)]
use super::*;

/// A repository whose README links to a guide changed by the second commit. Each link is a
/// paragraph of its own, so the tests find it by its text.
fn flowe_repo(area: &Path, name: &str) -> (PathBuf, String, String) {
    let repo = area.join(name);
    fs::create_dir_all(repo.join("docs")).expect("create docs");
    fs::create_dir_all(repo.join("assets")).expect("create assets");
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
    image::RgbImage::from_pixel(4, 2, image::Rgb([40, 120, 220]))
        .save(repo.join("assets/logo.png"))
        .expect("write logo.png");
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

fn eye() -> String {
    crate::toolbar::markdown_toggle_label()
}

fn read_shown(d: &mut Driver, what: &str) {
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

/// The diff of `path` in the commit `hash`, opened by a click on its row.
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

/// CHANGELOG [Unreleased]: "`Alt+←` and the mouse's back button go back to that diff too,
/// after the links followed". From a commit's README diff, the eye, a link followed, Alt+←
/// back to the README, then Alt+← again: the README's diff.
#[test]
fn flowe_alt_left_goes_back_to_the_diff_after_the_links_followed() {
    run_isolated!(
        "flowe_alt_left_goes_back_to_the_diff_after_the_links_followed",
        |area| {
            let (repo, _first, head) = flowe_repo(area, "r");
            let mut d = Driver::open(&repo);
            commit_file_diff(&mut d, &head, "README.md");
            d.click_label(&eye());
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
            d.settle_until_still();
            assert!(
                d.app.editor_file_path.is_none()
                    && d.app
                        .inspector_state
                        .selected_file
                        .as_ref()
                        .is_some_and(|f| f.path == "README.md"),
                "the second Alt+← goes back to the README's diff: file view {:?}, selected {:?}",
                d.app.editor_file_path,
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.clone())
            );
        }
    );
}

/// The way back of an earlier visit to the file view (a link followed from **Files**) is kept
/// while a diff hides the file view: Alt+← from a diff's preview then goes to that old file,
/// not back to the diff the preview was opened from.
#[test]
fn flowe_alt_left_from_a_diffs_preview_ignores_an_older_way_back() {
    run_isolated!(
        "flowe_alt_left_from_a_diffs_preview_ignores_an_older_way_back",
        |area| {
            let (repo, first, _head) = flowe_repo(area, "r");
            let mut d = Driver::open(&repo);
            // From Files: the working tree's README, a link to the guide.
            d.app.open_markdown_preview("README.md".into(), None);
            read_shown(&mut d, "the README read");
            d.click_label("the guide");
            d.run_until("the guide", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            read_shown(&mut d, "the guide read");
            assert_eq!(d.app.preview_back.len(), 1);
            // Then a commit's README diff, and its preview by the eye.
            commit_file_diff(&mut d, &first, "README.md");
            d.click_label(&eye());
            d.run_until("the first README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
                    && app.editor_revision.as_deref() == Some(first.as_str())
            });
            read_shown(&mut d, "the first README read");
            // Back: to the diff the eye opened it from.
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.settle_until_still();
            assert!(
                d.app.editor_file_path.is_none()
                    && d.app
                        .inspector_state
                        .selected_file
                        .as_ref()
                        .is_some_and(|f| f.path == "README.md"),
                "Alt+← goes back to the diff: file view {:?} at {:?}, back {:?}",
                d.app.editor_file_path,
                d.app.editor_revision,
                d.app.preview_back
            );
        }
    );
}

/// A Markdown image in the working tree that is a symbolic link to a file outside the
/// repository: the preview reads and shows that file (GitHub shows no image there).
#[cfg(unix)]
#[test]
fn flowe_an_image_symlinked_outside_the_repository_is_not_read() {
    run_isolated!(
        "flowe_an_image_symlinked_outside_the_repository_is_not_read",
        |area| {
            let outside = area.join("outside");
            fs::create_dir_all(&outside).unwrap();
            image::RgbImage::from_pixel(6, 3, image::Rgb([200, 10, 10]))
                .save(outside.join("private.png"))
                .unwrap();
            let repo = area.join("sym");
            fs::create_dir_all(repo.join("assets")).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            std::os::unix::fs::symlink(outside.join("private.png"), repo.join("assets/x.png"))
                .unwrap();
            std::os::unix::fs::symlink("../../outside/private.png", repo.join("assets/y.png"))
                .unwrap();
            fs::write(
                repo.join("README.md"),
                "# Sym\n\n![absolute](assets/x.png)\n\n<img src=\"assets/y.png\" width=40>\n",
            )
            .unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "sym"]);
            fs::write(repo.join("notes.txt"), "draft\n").unwrap();
            let repo = canonical_path(&repo).unwrap();
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("README.md".into(), None);
            read_shown(&mut d, "the README read");
            let root = d.app.repo_root.clone();
            let state = |app: &CtrlGitApp, url: &str| match app.markdown.images.state(
                &crate::markdown::Source {
                    root: &root,
                    rev: None,
                    path: "README.md",
                },
                url,
            ) {
                None => "none",
                Some(crate::markdown::images::ImageState::Loading) => "loading",
                Some(crate::markdown::images::ImageState::Ready { .. }) => "ready",
                Some(crate::markdown::images::ImageState::Failed(_)) => "failed",
            };
            d.run_until("both images settled", |app| {
                ["assets/x.png", "assets/y.png"]
                    .iter()
                    .all(|u| matches!(state(app, u), "ready" | "failed"))
            });
            let shown: Vec<_> = ["assets/x.png", "assets/y.png"]
                .iter()
                .map(|u| (u.to_string(), state(&d.app, u)))
                .collect();
            assert!(
                shown.iter().all(|(_, s)| *s == "failed"),
                "images outside the repository read through a symlink: {shown:?}"
            );
        }
    );
}

/// A README's HTML header with an image asking for 100 000 px, a `<picture>` and badges: the
/// page lays out inside the column, and the text after it is still on screen.
#[test]
fn flowe_a_readme_header_with_a_huge_image_stays_in_the_column() {
    run_isolated!(
        "flowe_a_readme_header_with_a_huge_image_stays_in_the_column",
        |area| {
            let (repo, _first, _head) = flowe_repo(area, "r");
            fs::write(
                repo.join("README.md"),
                "<p align=\"center\">\n  <img src=\"assets/logo.png\" width=\"100000\" alt=\"Huge logo\">\n</p>\n\n\
                 <h1 align=\"center\">Project Title</h1>\n\n\
                 <p align=\"center\">\n  <a href=\"https://example.com/ci\"><img src=\"https://img.shields.io/badge/ci-passing-green\" alt=\"CI badge\"></a>\n  <a href=\"https://example.com/lic\"><img src=\"https://img.shields.io/badge/license-MIT-blue\" alt=\"License badge\"></a>\n</p>\n\n\
                 <picture>\n  <source media=\"(prefers-color-scheme: dark)\" srcset=\"assets/logo.png\">\n  <img alt=\"Picture logo\" src=\"assets/logo.png\" width=\"120\">\n</picture>\n\n\
                 <details>\n<summary>More details</summary>\n\nHidden text.\n\n</details>\n\n\
                 After the header.\n",
            )
            .unwrap();
            let mut d = Driver::open(&repo);
            d.app.open_markdown_preview("README.md".into(), None);
            read_shown(&mut d, "the README read");
            d.run_until("the images read", |app| app.markdown.images.len() >= 1);
            for _ in 0..20 {
                d.settle();
            }
            d.settle_until_still();
            assert!(d.has("Project Title"), "{:?}", d.visible_labels());
            assert!(d.has("CI badge") || d.has_text_starting_with("CI badge"));
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:?}");
            // The text after: End brings it into view.
            if !d.has("After the header.") {
                d.click(d.text_center("Project Title").unwrap());
                d.key(Key::End, Modifiers::NONE);
                d.settle_until_still();
            }
            assert!(d.has("After the header."), "{:?}", d.visible_labels());
        }
    );
}

/// The diff of a Markdown file deleted in the working tree has the eye; a click on it only says
/// "deleted" in the status bar. The feature-completeness bar: a prerequisite said before the
/// action fails (the eye greyed out with the reason), or the preview of the version deleted.
#[test]
fn flowe_the_eye_of_a_deleted_markdown_files_diff() {
    run_isolated!("flowe_the_eye_of_a_deleted_markdown_files_diff", |area| {
        let (repo, _first, _head) = flowe_repo(area, "r");
        fs::remove_file(repo.join("README.md")).unwrap();
        let mut d = Driver::open(&repo);
        let readme = d
            .app
            .repo_state
            .as_ref()
            .and_then(|r| r.working.unstaged.iter().find(|f| f.path == "README.md"))
            .cloned()
            .expect("README.md deleted");
        d.app.inspector_state.is_working_tree = true;
        d.app.inspector_state.is_staged = false;
        d.app.inspector_state.selected_file = Some(readme.clone());
        d.app.request_file_diff(DiffSource::Unstaged, &readme, true);
        d.run_until("the deletion's diff", diff_shown);
        d.settle_until_still();
        // The eye is a plain button, never greyed out.
        assert_eq!(d.toggled(&eye()), Some(false), "{:?}", d.visible_labels());
        d.click_label(&eye());
        d.settle_until_still();
        assert!(
            d.app.markdown_preview_visible(),
            "the eye is offered for a deleted file and shows nothing; status {:?}",
            d.app.status_message.as_ref().map(|(t, _)| t.clone())
        );
    });
}

/// Previous / Next File from the preview of a commit's README: the next file is shown as the
/// working tree has it, while the commit's list marks it as the commit's.
#[test]
fn flowe_next_file_from_a_commits_preview_shows_the_commits_version() {
    run_isolated!(
        "flowe_next_file_from_a_commits_preview_shows_the_commits_version",
        |area| {
            let (repo, first, _head) = flowe_repo(area, "r");
            let mut d = Driver::open(&repo);
            commit_file_diff(&mut d, &first, "README.md");
            d.click_label(&eye());
            d.run_until("the README's preview", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            read_shown(&mut d, "the README read");
            assert_eq!(d.app.editor_revision.as_deref(), Some(first.as_str()));
            for _ in 0..3 {
                if d.app.editor_file_path.as_deref() == Some("docs/GUIDE.md") {
                    break;
                }
                d.app.step_inspector_file(false);
                d.settle();
            }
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
            assert!(
                d.has("Old Guide") && !d.has("New Guide"),
                "the guide as the selected commit has it (revision {:?}): {:?}",
                d.app.editor_revision,
                d.visible_labels()
            );
        }
    );
}

/// The mouse's back button on the preview opened from a diff: back to that diff.
#[test]
fn flowe_the_mouse_back_button_goes_back_to_the_diff() {
    run_isolated!("flowe_the_mouse_back_button_goes_back_to_the_diff", |area| {
        let (repo, _first, head) = flowe_repo(area, "r");
        let mut d = Driver::open(&repo);
        commit_file_diff(&mut d, &head, "README.md");
        d.click_label(&eye());
        d.run_until("the README's preview", |app| {
            app.editor_file_path.as_deref() == Some("README.md")
        });
        read_shown(&mut d, "the README read");
        let at = d.text_center("Some text, changed.").expect("the text");
        // One click of the back button: pressed, then released.
        d.click_with(at, PointerButton::Extra1);
        for _ in 0..30 {
            d.settle();
        }
        d.settle_until_still();
        assert!(
            d.app.editor_file_path.is_none()
                && d
                    .app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|f| f.path == "README.md")
                && d.app.inspector_state.diff_content.is_some(),
            "one back click lands on the README's diff: file view {:?}, selected {:?}, diff {}",
            d.app.editor_file_path,
            d.app.inspector_state.selected_file.as_ref().map(|f| f.path.clone()),
            d.app.inspector_state.diff_content.is_some()
        );
    });
}

/// One click of the mouse's back button goes back one link, as Alt+← does.
#[test]
fn flowe_one_mouse_back_click_goes_back_one_link() {
    run_isolated!("flowe_one_mouse_back_click_goes_back_one_link", |area| {
        let (repo, _first, _head) = flowe_repo(area, "r");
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

/// Two commits compared: the eye on the README's diff opens the README as the newer one has
/// it; the eye again goes back to that comparison's diff.
#[test]
fn flowe_the_eye_in_a_comparison_of_two_commits() {
    run_isolated!("flowe_the_eye_in_a_comparison_of_two_commits", |area| {
        let (repo, first, head) = flowe_repo(area, "r");
        let mut d = Driver::open(&repo);
        d.settle_until_still();
        let top = d
            .commit_row(&head[..7], "second guide commit")
            .expect("the newest commit");
        d.click(top);
        let other = d
            .commit_row(&first[..7], "first docs commit")
            .expect("the first commit");
        d.ctrl_click(other);
        d.run_until("the comparison's files", |app| {
            app.multi_commit_detail
                .as_ref()
                .is_some_and(|md| !md.loading && !md.files.is_empty())
        });
        d.settle_until_still();
        d.click_label("README.md");
        d.run_until("the README's diff", diff_shown);
        d.settle_until_still();
        d.click_label(&eye());
        d.run_until("the README's preview", |app| {
            app.editor_file_path.as_deref() == Some("README.md")
        });
        read_shown(&mut d, "the README read");
        assert_eq!(d.app.editor_revision.as_deref(), Some(head.as_str()));
        assert!(d.has("Some text, changed."), "{:?}", d.visible_labels());
        d.click_label(&eye());
        d.run_until("the comparison's diff again", diff_shown);
        d.settle_until_still();
        assert!(
            matches!(&d.app.active_diff_source, Some(DiffSource::Compare { .. })),
            "{:?}",
            d.app.active_diff_source
        );
        assert_eq!(d.toggled(&eye()), Some(false));
    });
}

/// Another repository opened beside, with a README whose image has the same path; back in the
/// first one, its README shows its own image.
#[test]
fn flowe_images_of_another_repository_with_the_same_path_are_not_shown() {
    run_isolated!(
        "flowe_images_of_another_repository_with_the_same_path_are_not_shown",
        |area| {
            let (a, _, _) = flowe_repo(area, "a");
            let (b, _, _) = flowe_repo(area, "b");
            image::RgbImage::from_pixel(9, 9, image::Rgb([250, 0, 0]))
                .save(b.join("assets/logo.png"))
                .unwrap();
            for repo in [&a, &b] {
                fs::write(
                    repo.join("README.md"),
                    "# Image Readme\n\n![the logo](assets/logo.png)\n",
                )
                .unwrap();
            }
            let size_shown = |d: &Driver| {
                let root = d.app.repo_root.clone();
                match d.app.markdown.images.state(
                    &crate::markdown::Source {
                        root: &root,
                        rev: None,
                        path: "README.md",
                    },
                    "assets/logo.png",
                ) {
                    Some(crate::markdown::images::ImageState::Ready { size, .. }) => Some(*size),
                    _ => None,
                }
            };
            let mut d = Driver::open(&a);
            d.app.open_markdown_preview("README.md".into(), None);
            read_shown(&mut d, "A's README");
            d.run_until("A's logo", |app| app.markdown.images.len() == 1);
            for _ in 0..10 {
                d.settle();
            }
            assert_eq!(size_shown(&d), Some(vec2(4.0, 2.0)));
            d.app.open_repository(b.display().to_string());
            d.run_until("B open", |app| {
                app.repo_root == b.display().to_string()
                    && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            d.settle_until_still();
            assert_eq!(d.app.editor_file_path, None, "B starts without A's file");
            d.app.open_markdown_preview("README.md".into(), None);
            read_shown(&mut d, "B's README");
            for _ in 0..20 {
                d.settle();
            }
            d.settle_until_still();
            assert_eq!(size_shown(&d), Some(vec2(9.0, 9.0)), "B's own logo");
            // Back to A's tab.
            let a_tab = d
                .app
                .open_repo_tabs
                .iter()
                .position(|t| *t == a.display().to_string());
            if let Some(index) = a_tab {
                d.app.switch_to_repo_tab(index);
                d.run_until("A again", |app| app.repo_root == a.display().to_string());
                d.settle_until_still();
                d.app.open_markdown_preview("README.md".into(), None);
                read_shown(&mut d, "A's README again");
                for _ in 0..20 {
                    d.settle();
                }
                d.settle_until_still();
                assert_eq!(size_shown(&d), Some(vec2(4.0, 2.0)), "A's own logo again");
            }
        }
    );
}
