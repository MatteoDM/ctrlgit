//! The Compare tab.

use super::*;

#[test]
fn e2e_compare_lists_changed_files_and_filters_them() {
    run_isolated!("e2e_compare_lists_changed_files_and_filters_them", |area| {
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
    run_isolated!(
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
    run_isolated!("e2e_compare_flat_rows_select_files", |area| {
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
    run_isolated!(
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
            // Folders first, as the tree lists them.
            assert_eq!(selected(&d.app).as_deref(), Some("dir/ws.txt"));
            d.click_label(&crate::keys::Shortcut::NextFile.hint("Next File"));
            assert_eq!(selected(&d.app).as_deref(), Some("a.txt"));
            d.settle();
            d.click_label(&crate::keys::Shortcut::NextFile.hint("Next File"));
            assert_eq!(
                selected(&d.app).as_deref(),
                Some("dir/ws.txt"),
                "wraps around to the first file"
            );
            d.settle();
            d.click_label(&crate::keys::Shortcut::PreviousFile.hint("Previous File"));
            assert_eq!(
                selected(&d.app).as_deref(),
                Some("a.txt"),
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
            assert!(
                d.has("Copy Relative Path") && d.has("Copy Full Path"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Go to Diff");
            assert_eq!(selected(&d.app).as_deref(), Some("dir/ws.txt"));
            d.context_click_label("dir");
            assert!(d.has("Copy Relative Path"), "{:?}", d.visible_labels());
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
    run_isolated!(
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
    run_isolated!(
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
    run_isolated!(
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
            d.click_label(&crate::keys::Shortcut::WordWrap.hint("Word Wrap"));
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
    run_isolated!("e2e_compare_of_many_files_reads_what_is_in_view", |area| {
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
fn e2e_previous_comes_before_next_in_the_diff_and_compare_headers() {
    run_isolated!(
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
                x_of(
                    &d,
                    &crate::keys::Shortcut::PreviousChange.hint("Previous Change")
                ) < x_of(&d, &crate::keys::Shortcut::NextChange.hint("Next Change")),
                "the diff header: Previous before Next"
            );
            d.app.inspector_state.selected_file = None;
            d.settle();
            open_compare(&mut d);
            assert!(
                x_of(
                    &d,
                    &crate::keys::Shortcut::PreviousFile.hint("Previous File")
                ) < x_of(&d, &crate::keys::Shortcut::NextFile.hint("Next File")),
                "the Compare bar"
            );
        },
    );
}

#[test]
fn e2e_compare_shows_images_as_previews_and_opens_one_in_the_image_diff() {
    run_isolated!(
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
    run_isolated!(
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
    run_isolated!(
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
    run_isolated!(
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
fn e2e_file_view_and_compare_view_built_in_editor_and_context_menus() {
    run_isolated!(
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
                d.has(&crate::toolbar::edit_file_label()),
                "{:?}",
                d.visible_labels()
            );

            d.click_label(&crate::toolbar::edit_file_label());
            assert!(d.app.editor_edit_mode);
            assert!(d.has("Editing"), "{:?}", d.visible_labels());

            // Modify content in built-in editor and save via toolbar button
            if let Some(ed) = d.app.editors.get_mut("a.txt") {
                ed.text = "edited from file view\n".to_string();
            }
            d.settle();
            let save = crate::keys::Shortcut::Save.hint("Save");
            assert!(d.has(&save), "{:?}", d.visible_labels());
            d.click_label(&save);
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "edited from file view\n"
            );

            // 2. Open Compare View and use right-click "Edit in CtrlGit": it edits in the tab itself
            open_compare(&mut d);
            d.context_click_label("a.txt");
            assert!(d.has("Edit in CtrlGit"), "{:?}", d.visible_labels());
            // The file bar's button and the menu's entry, one name.
            assert_eq!(
                d.widget_matches(crate::labels::REVEAL_IN_FILE_MANAGER)
                    .len(),
                2,
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("Filter Graph by 'a.txt'"), "{:?}", d.visible_labels());

            d.click_label("Edit in CtrlGit");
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

#[test]
fn e2e_an_arrow_key_in_compare_steps_one_file() {
    // The window's shortcut handler and the Compare view both stepped on the same key: every
    // press skipped a file.
    run_isolated!("e2e_an_arrow_key_in_compare_steps_one_file", |area| {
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

/// The arrow keys step through the changed files in the order the list shows them, only the
/// ones its filter matches, and keep the one stepped to in view in the list as in the stream.
#[test]
fn e2e_compare_arrow_keys_follow_the_list_and_keep_it_in_view() {
    run_isolated!(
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
    run_isolated!(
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
    run_isolated!(
        "e2e_compare_edit_mode_edits_the_file_in_place_of_the_stream",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_compare(&mut d);
            d.click_label("a.txt");
            d.click_label(&crate::toolbar::edit_file_label());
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
            d.click_label(&crate::keys::Shortcut::Save.hint("Save"));
            d.run_until("the file to be saved", |app| {
                !app.editors.get("a.txt").is_some_and(|e| e.is_dirty())
            });
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "one\ntwo\nthree\n"
            );

            d.click_label(&crate::keys::Shortcut::NextFile.hint("Next File"));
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

/// *Working Tree* in Compare's To field compares a revision with the files on disk, uncommitted
/// changes included; saving one from the edit mode reads its diff again.
#[test]
fn e2e_compare_with_the_working_tree() {
    run_isolated!("e2e_compare_with_the_working_tree", |area| {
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
            ["dir/b.txt", "dir/c.txt", "a.txt"],
            "HEAD~1 to the files on disk, folders first"
        );
        assert!(d.app.compare_diff_cache["dir/b.txt"].contains("+bee changed"));

        d.click_label("b.txt");
        d.click_label(&crate::toolbar::edit_file_label());
        d.app
            .editors
            .get_mut("dir/b.txt")
            .expect("open for editing")
            .text = "bee saved\n".into();
        d.settle();
        d.click_label(&crate::keys::Shortcut::Save.hint("Save"));
        d.key(Key::Escape, Modifiers::NONE);
        d.key(Key::Escape, Modifiers::NONE);
        d.run_until("the saved file's diff", |app| {
            app.compare_diff_cache
                .get("dir/b.txt")
                .is_some_and(|diff| diff.contains("+bee saved"))
        });
    });
}

/// In Compare the chevrons change file and the arrows change change, as in the diff, and the
/// arrows go on through the stream from file to file.
#[test]
fn e2e_compare_steps_through_changes_from_file_to_file() {
    run_isolated!(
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
            // Folders first: dir/b.txt (one change), then big.txt (three).
            assert_eq!(paths, ["dir/b.txt", "big.txt"]);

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
                [(0, 0), (1, 0), (1, 1), (1, 2), (0, 0)],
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
                Some((1, 2)),
                "Shift+F7 goes back, around the start"
            );
            d.key(Key::F7, Modifiers::NONE);
            d.settle();
            assert_eq!(active(&d), Some((0, 0)), "F7 goes forward");

            // A file collapsed is passed over, and with all of them there is nothing to step to.
            d.app
                .compare_collapsed_files
                .insert("dir/b.txt".to_string());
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
            d.click_label(&crate::keys::Shortcut::NextFile.hint("Next File"));
            d.settle();
            assert_eq!(
                d.app
                    .compare_selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("big.txt")
            );
        },
    );
}

/// The edit mode of Compare says why a file can't be edited without reading it again on every
/// frame: what it says changes after a refresh, not with the file alone.
#[test]
fn e2e_compare_edit_mode_reads_a_file_it_cannot_edit_once() {
    run_isolated!(
        "e2e_compare_edit_mode_reads_a_file_it_cannot_edit_once",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_compare(&mut d);
            d.click_label("a.txt");
            fs::write(repo.join("a.txt"), b"\xff\xfe not utf-8\n").unwrap();
            d.click_label(&crate::toolbar::edit_file_label());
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

#[test]
fn e2e_compare_shows_the_changes_of_whole_files_in_the_middle() {
    run_isolated!(
        "e2e_compare_shows_the_changes_of_whole_files_in_the_middle",
        |area| {
            // With the whole files, Compare opened on the first file's first line and a file
            // clicked in the list showed its first line, the changes far below out of view.
            let repo = fixture_repo(area);
            let alpha: String = (1..=300).map(|i| format!("alpha line {i}\n")).collect();
            let beta: String = (1..=300).map(|i| format!("beta line {i}\n")).collect();
            fs::write(repo.join("alpha.txt"), &alpha).expect("write alpha");
            fs::write(repo.join("beta.txt"), &beta).expect("write beta");
            git(&repo, &["add", "alpha.txt", "beta.txt"]);
            git(&repo, &["commit", "-qm", "long files"]);
            fs::write(
                repo.join("alpha.txt"),
                alpha.replace("alpha line 200\n", "alpha line 200 edited\n"),
            )
            .expect("edit alpha");
            fs::write(
                repo.join("beta.txt"),
                beta.replace("beta line 250\n", "beta line 250 edited\n"),
            )
            .expect("edit beta");
            git(
                &repo,
                &[
                    "commit",
                    "-qm",
                    "edits far down",
                    "--",
                    "alpha.txt",
                    "beta.txt",
                ],
            );
            let mut d = Driver::open(&repo);
            d.app.config.flow_diff_collapse_unchanged = false;
            d.app.apply_diff_context_setting();
            open_compare(&mut d);
            for _ in 0..5 {
                d.settle();
            }
            let place = place_in_view(&d, "alpha line 200 edited")
                .expect("the first file's change is in view");
            assert!(
                (0.3..=0.7).contains(&place),
                "in the middle of the view: {place}"
            );

            d.click_label("beta.txt");
            for _ in 0..5 {
                d.settle();
            }
            let place = place_in_view(&d, "beta line 250 edited")
                .expect("the clicked file's change is in view");
            assert!(
                (0.3..=0.7).contains(&place),
                "in the middle of the view: {place}"
            );

            // Back to a file drawn already: its change too, not its first line.
            d.click_label("alpha.txt");
            for _ in 0..5 {
                d.settle();
            }
            let place = place_in_view(&d, "alpha line 200 edited")
                .expect("the file clicked again shows its change");
            assert!(
                (0.3..=0.7).contains(&place),
                "in the middle of the view: {place}"
            );
        },
    );
}

/// Show Full File, and back, on the change stepped to: it stays the one in the middle. The whole
/// files opened on the file's first change, and the changes only on the same offset, another
/// part of the stream.
#[test]
fn e2e_compare_keeps_the_change_stepped_to_through_the_whole_file() {
    run_isolated!(
        "e2e_compare_keeps_the_change_stepped_to_through_the_whole_file",
        |area| {
            let repo = fixture_repo(area);
            let original: String = (1..=600).map(|i| format!("gamma line {i}\n")).collect();
            fs::write(repo.join("gamma.txt"), &original).expect("write gamma");
            git(&repo, &["add", "gamma.txt"]);
            git(&repo, &["commit", "-qm", "long file"]);
            let edited = original
                .replace("gamma line 100\n", "gamma line 100 edited\n")
                .replace("gamma line 300\n", "gamma line 300 edited\n")
                .replace("gamma line 500\n", "gamma line 500 edited\n");
            fs::write(repo.join("gamma.txt"), edited).expect("edit gamma");
            git(&repo, &["commit", "-qm", "three edits", "--", "gamma.txt"]);
            let mut d = Driver::open(&repo);
            open_compare(&mut d);
            d.click_label("gamma.txt");
            // Compare reads each file's diff on a thread, again when the whole files are
            // turned on or off, and `settle` does not wait for it: under load five frames
            // ended before the diff came (the change was not in view, one run in four).
            let diff_shown = |d: &mut Driver| {
                d.run_until("gamma's diff read", |app| {
                    app.compare_diff_cache.contains_key("gamma.txt")
                        && app.compare_diff_pending.is_empty()
                });
                d.settle_until_still();
            };
            diff_shown(&mut d);
            let file = d.app.compare_index["gamma.txt"];
            let step_to = |d: &mut Driver, block: usize| {
                for _ in 0..10 {
                    if d.app.compare_stream.active_change == Some((file, block)) {
                        return;
                    }
                    d.click_label("Next Change (F7)");
                    d.settle();
                }
                panic!(
                    "never reached change {block}: {:?}",
                    d.app.compare_stream.active_change
                );
            };
            step_to(&mut d, 1);
            let in_middle = |d: &Driver, what: &str| {
                let place = place_in_view(d, "gamma line 300 edited")
                    .unwrap_or_else(|| panic!("the change stepped to is in view {what}"));
                assert!(
                    (0.3..=0.7).contains(&place),
                    "in the middle of the view {what}: {place}"
                );
            };
            in_middle(&d, "before");

            d.click_label("Show Full File");
            diff_shown(&mut d);
            assert!(!d.app.config.flow_diff_collapse_unchanged);
            assert_eq!(d.app.compare_stream.active_change, Some((file, 1)));
            in_middle(&d, "with the whole file");

            d.click_label("Show Changes Only");
            diff_shown(&mut d);
            assert_eq!(d.app.compare_stream.active_change, Some((file, 1)));
            in_middle(&d, "with the changes only again");
        },
    );
}

/// The text of a Compare diff is selected and copied as in the diff view: a drag selects
/// inside one file, Ctrl+C copies the code without line numbers or +/- signs, Ctrl+A takes the
/// whole diff under the pointer, and a selection started in another file replaces the first.
#[test]
fn e2e_compare_selects_and_copies_the_text_of_a_diff() {
    run_isolated!(
        "e2e_compare_selects_and_copies_the_text_of_a_diff",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("code.txt"), "alpha one\nbeta two\ngamma three\n")
                .expect("write code.txt");
            git(&repo, &["add", "code.txt"]);
            git(&repo, &["commit", "-qm", "code"]);
            fs::write(repo.join("code.txt"), "alpha one\nbeta TWO\ngamma three\n")
                .expect("edit code.txt");
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("edit a.txt");
            git(&repo, &["add", "code.txt", "a.txt"]);
            git(&repo, &["commit", "-qm", "edits"]);

            let mut d = Driver::open(&repo);
            d.app.config.diff_style = diff_style_of(DiffMode::Unified).into();
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            open_compare(&mut d);
            let rect_of = |d: &Driver, text: &str| {
                d.texts
                    .iter()
                    .find(|hit| hit.text == text)
                    .map(|hit| hit.rect)
                    .unwrap_or_else(|| panic!("no `{text}` drawn: {:?}", d.visible_labels()))
            };

            // A drag from the start of a line to the end of another, then Ctrl+C.
            let from = rect_of(&d, "alpha one");
            let to = rect_of(&d, "beta TWO");
            d.drag(
                pos2(from.left() + 1.0, from.center().y),
                pos2(to.right() + 2.0, to.center().y),
            );
            d.settle();
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(
                d.copied.as_deref(),
                Some("alpha one\nbeta two\nbeta TWO"),
                "the code of the lines, as the diff view copies it"
            );

            // Ctrl+A over the diff selects all of it, and only it.
            d.step(vec![Event::PointerMoved(to.center())]);
            d.key(Key::A, Modifiers::COMMAND);
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(
                d.copied.as_deref(),
                Some("alpha one\nbeta two\nbeta TWO\ngamma three")
            );

            // A selection in another file's diff takes the place of the first.
            let three = rect_of(&d, "three");
            d.double_click(three.center());
            d.settle();
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(d.copied.as_deref(), Some("three"));
            let held = d
                .app
                .compare_stream
                .selection
                .as_ref()
                .map(|(path, _)| path.as_str());
            assert_eq!(held, Some("a.txt"));

            // Esc drops it, as in the diff view.
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.compare_stream.selection.is_none());
            assert_eq!(d.app.active_tab, AppTab::Compare);

            // Side by side, on the new side.
            d.app.config.diff_style = diff_style_of(DiffMode::SideBySide).into();
            d.settle();
            let added = rect_of(&d, "beta TWO");
            d.double_click(pos2(added.right() - 4.0, added.center().y));
            d.settle();
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(d.copied.as_deref(), Some("TWO"));
        },
    );
}

/// Compare's edit mode opens at the line of the diff at the top of the view, and the stream
/// comes back with the line the editor had at its top there.
#[test]
fn e2e_compare_edit_mode_keeps_the_line_at_the_top() {
    run_isolated!("e2e_compare_edit_mode_keeps_the_line_at_the_top", |area| {
        edit_mode_goes_back_to_the_editor_s_line(area, |d| {
            d.click_label("Back to the Comparison (Esc)");
        });
    },);
}

/// `Esc` leaves the edit mode as *Back to the Comparison (Esc)* does: the stream at the line the
/// editor had at its top (0.34 plan, phase 5: `Esc` left the stream where it was before).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn compare_edit_file__esc_goes_back_to_the_line_the_editor_had_at_its_top() {
    run_isolated!(
        "compare_edit_file__esc_goes_back_to_the_line_the_editor_had_at_its_top",
        |area| {
            edit_mode_goes_back_to_the_editor_s_line(area, |d| {
                // The editor opens with the keyboard: the first Esc leaves the text, the next
                // one the edit mode.
                for _ in 0..2 {
                    if d.app.compare_editing.is_some() {
                        d.key(Key::Escape, Modifiers::NONE);
                        d.settle_until_still();
                    }
                }
            });
        },
    );
}

/// A long file scrolled in Compare, edited, scrolled further in the editor, and left with
/// `leave`: the stream shows the line the editor had at its top.
fn edit_mode_goes_back_to_the_editor_s_line(area: &Path, leave: impl Fn(&mut Driver)) {
    let repo = fixture_repo(area);
    let text: String = (1..=300).map(|l| format!("line {l:04}\n")).collect();
    fs::write(repo.join("long.txt"), &text).expect("write long.txt");
    git(&repo, &["add", "long.txt"]);
    git(&repo, &["commit", "-qm", "long"]);
    fs::write(
        repo.join("long.txt"),
        text.replace("line 0151\n", "line 0151 changed\n"),
    )
    .expect("edit long.txt");
    // Only long.txt: the fixture's edit of dir/b.txt stays in the working tree.
    git(&repo, &["add", "long.txt"]);
    git(&repo, &["commit", "-qm", "change"]);

    let mut d = Driver::open(&repo);
    d.app.config.flow_diff_collapse_unchanged = false;
    d.app.config.diff_style = diff_style_of(DiffMode::Unified).into();
    d.app.compare_base = "HEAD~1".into();
    d.app.compare_target = "HEAD".into();
    open_compare(&mut d);
    let wheel = |d: &mut Driver, delta: Vec2| {
        d.step(vec![Event::PointerMoved(pos2(700.0, 500.0))]);
        let delta = d.pixels_for_points(delta);
        d.step(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]);
        d.settle_until_still();
    };
    d.click_label("long.txt");
    d.settle_until_still();
    wheel(&mut d, vec2(0.0, -2000.0));
    let seen = d
        .app
        .compare_spot_in_view("long.txt")
        .expect("long.txt in view");
    assert!(seen.line > 30, "{seen:?}");

    d.click_label(&crate::toolbar::edit_file_label());
    d.settle_until_still();
    assert_eq!(d.app.compare_editing.as_deref(), Some("long.txt"));
    let editing = d.app.editors["long.txt"]
        .spot()
        .expect("the editor's scroll");
    assert_eq!(editing.line, seen.line, "{editing:?} against {seen:?}");
    assert!(
        (editing.into - seen.into).abs() < 1.0,
        "{editing:?} against {seen:?}"
    );

    wheel(&mut d, vec2(0.0, -1000.0));
    let left = d.app.editors["long.txt"]
        .spot()
        .expect("the editor's scroll");
    assert!(left.line > editing.line, "{left:?}");
    leave(&mut d);
    d.settle_until_still();
    assert_eq!(d.app.compare_editing, None);
    let back = d
        .app
        .compare_spot_in_view("long.txt")
        .expect("long.txt in view");
    assert_eq!(
        back.line, left.line,
        "{back:?} against the editor's {left:?}"
    );
}

/// Review 2026-11-18, M22: Ctrl+C in Compare copies the text selected in a diff, also once that
/// diff has scrolled out of view (the stream copies it once a frame, from the layout it keeps).
#[test]
fn e2e_inspector_compare_copies_a_selection_scrolled_out_of_view() {
    run_isolated!(
        "e2e_inspector_compare_copies_a_selection_scrolled_out_of_view",
        |area| {
            let repo = fixture_repo(area);
            let big: String = (1..=400).map(|l| format!("row {l}\n")).collect();
            fs::write(repo.join("a.txt"), "one\ntwo\n").expect("write a.txt");
            fs::write(repo.join("big.txt"), &big).expect("write big.txt");
            git(&repo, &["add", "a.txt", "big.txt"]);
            git(&repo, &["commit", "-qm", "base"]);
            fs::write(repo.join("a.txt"), "one\nTWO\n").expect("edit a.txt");
            fs::write(repo.join("big.txt"), big.replace("row", "ROW")).expect("edit big.txt");
            git(&repo, &["add", "a.txt", "big.txt"]);
            git(&repo, &["commit", "-qm", "edits"]);

            let mut d = Driver::open(&repo);
            d.app.config.diff_style = diff_style_of(DiffMode::Unified).into();
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            open_compare(&mut d);
            let two = d
                .texts
                .iter()
                .find(|hit| hit.text == "TWO")
                .map(|hit| hit.rect)
                .unwrap_or_else(|| panic!("no TWO drawn: {:?}", d.visible_labels()));
            d.double_click(two.center());
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(d.copied.as_deref(), Some("TWO"), "copied while in view");

            // The stream scrolled down to big.txt's rows: a.txt is no longer drawn.
            d.step(vec![Event::PointerMoved(two.center())]);
            d.step(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -3000.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }]);
            d.settle_until_still();
            let a = d
                .app
                .compare_files
                .iter()
                .position(|f| f.path == "a.txt")
                .expect("a.txt compared");
            assert!(
                !d.app.compare_stream.shown.contains(&a),
                "a.txt scrolled out of view: {:?}",
                d.app.compare_stream.shown
            );
            assert_eq!(
                d.app
                    .compare_stream
                    .selection
                    .as_ref()
                    .map(|(path, _)| path.as_str()),
                Some("a.txt"),
                "the selection is kept"
            );
            d.copied = None;
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(
                d.copied.as_deref(),
                Some("TWO"),
                "Ctrl+C copies the selection kept, wherever the view is"
            );
        }
    );
}
