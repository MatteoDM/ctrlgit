//! Sections and folders that open and close: the arrow and the title open and close them the
//! way the sidebar's sections do, with a hand over them (`crate::disclosure`).

use super::*;

/// The leftmost text drawn on the last frame that is `title` ("Unstaged Files (1)").
fn title_hit(d: &Driver, title: &str) -> TextHit {
    d.texts
        .iter()
        .filter(|hit| hit.text == title && hit.clip.contains(hit.center))
        .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .cloned()
        .unwrap_or_else(|| panic!("no `{title}`; visible: {:?}", d.visible_labels()))
}

/// Where the arrow of the section titled `title` is: just left of its text, as the sidebar's.
fn section_arrow(d: &Driver, title: &str) -> Pos2 {
    let hit = title_hit(d, title);
    let spacing = d.ctx.global_style().spacing.clone();
    pos2(
        hit.rect.left() - spacing.icon_spacing - spacing.icon_width / 2.0,
        hit.center.y,
    )
}

/// Whether the changes panel's section kept under `id` is open.
fn section_open(d: &Driver, id: &str) -> Option<bool> {
    let id = crate::inspector::section_id(&d.ctx, id, &d.app.repo_root);
    d.ctx.data_mut(|data| data.get_persisted::<bool>(id))
}

/// Where egui's arrow of a folder row (a `CollapsingState` header) named `name` is, the
/// folder's icon 20 points before its name: the toggle button, `indent` wide, before the row.
fn folder_arrow(d: &Driver, name: &str) -> Pos2 {
    let hit = title_hit(d, name);
    let spacing = d.ctx.global_style().spacing.clone();
    pos2(
        hit.rect.left() - 20.0 - spacing.item_spacing.x - spacing.indent / 2.0,
        hit.center.y,
    )
}

/// Clicks at `pos` and lets the opening or closing finish.
fn click_and_wait(d: &mut Driver, pos: Pos2) {
    d.click(pos);
    for _ in 0..30 {
        d.step(Vec::new());
    }
    d.settle();
}

/// A click on a section's arrow closes it (its rows go), and a click on its title opens it
/// again; the hand shows over both.
fn closes_and_opens(d: &mut Driver, title: &str, row: &str) {
    let rows = d.count_text(row);
    assert!(rows > 0, "`{row}` is listed under `{title}`");
    let arrow = section_arrow(d, title);
    hover(d, arrow);
    assert_eq!(
        d.cursor,
        egui::CursorIcon::PointingHand,
        "a hand over the arrow of `{title}`"
    );
    click_and_wait(d, arrow);
    assert_eq!(
        d.count_text(row),
        rows - 1,
        "a click on the arrow of `{title}` closes it: `{row}` is no longer listed"
    );
    let text = title_hit(d, title).center;
    hover(d, text);
    assert_eq!(
        d.cursor,
        egui::CursorIcon::PointingHand,
        "a hand over the title `{title}`"
    );
    click_and_wait(d, text);
    assert_eq!(
        d.count_text(row),
        rows,
        "a click on the title `{title}` opens it again"
    );
}

#[test]
fn e2e_the_changes_sections_open_and_close_from_their_arrow_and_title() {
    run_isolated!(
        "e2e_the_changes_sections_open_and_close_from_their_arrow_and_title",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("edit a.txt");
            git(&repo, &["add", "a.txt"]);
            git(&repo, &["update-index", "--assume-unchanged", "dir/c.txt"]);
            let mut d = Driver::open_with(&repo, |app| app.inspector_state.tree_mode = false);
            d.run_until("a staged and an unstaged file", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    !r.working.staged.is_empty()
                        && !r.working.unstaged.is_empty()
                        && !r.working.assume_unchanged.is_empty()
                })
            });
            d.settle();

            closes_and_opens(&mut d, "Unstaged Files (1)", "b.txt");
            closes_and_opens(&mut d, "Staged Files (1)", "a.txt");
            closes_and_opens(&mut d, "Locally Ignored Files (1)", "dir/c.txt");

            // A section's button acts and leaves it open: what it says after shows.
            d.click_label("Stage all");
            d.run_until("everything staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.is_empty())
            });
            d.settle();
            assert!(
                git_stdout(&repo, &["diff", "--name-only"])
                    .trim()
                    .is_empty()
            );
            assert_eq!(
                section_open(&d, crate::inspector::UNSTAGED_SECTION),
                Some(true)
            );
            assert!(
                d.has("Every change is staged"),
                "Unstaged stays open after Stage all: {:?}",
                d.visible_labels()
            );

            // Closed, a section keeps its buttons, and they still act.
            let arrow = section_arrow(&d, "Staged Files (2)");
            click_and_wait(&mut d, arrow);
            assert_eq!(
                section_open(&d, crate::inspector::STAGED_SECTION),
                Some(false)
            );
            d.click_label("Unstage all");
            d.run_until("everything unstaged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.is_empty())
            });
            assert!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"])
                    .trim()
                    .is_empty()
            );
        }
    );
}

#[test]
fn e2e_a_section_closed_opens_again_for_the_file_the_keyboard_steps_to() {
    run_isolated!(
        "e2e_a_section_closed_opens_again_for_the_file_the_keyboard_steps_to",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("edit a.txt");
            git(&repo, &["add", "a.txt"]);
            let mut d = Driver::open_with(&repo, |app| app.inspector_state.tree_mode = false);
            d.run_until("a staged and an unstaged file", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty() && !r.working.unstaged.is_empty())
            });
            d.settle();
            d.click_label("b.txt");
            d.settle();
            let rows = d.count_text("a.txt");
            let arrow = section_arrow(&d, "Staged Files (1)");
            click_and_wait(&mut d, arrow);
            assert_eq!(d.count_text("a.txt"), rows - 1, "Staged closed");
            assert_eq!(
                section_open(&d, crate::inspector::STAGED_SECTION),
                Some(false)
            );

            // ↓ from the last unstaged file goes to the staged one: its section opens.
            d.key(egui::Key::ArrowDown, egui::Modifiers::NONE);
            for _ in 0..30 {
                d.step(Vec::new());
            }
            d.settle();
            assert_eq!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("a.txt")
            );
            assert_eq!(
                section_open(&d, crate::inspector::STAGED_SECTION),
                Some(true),
                "Staged opened for it"
            );
            assert!(d.count_text("a.txt") >= rows, "and its row shows");
        }
    );
}

#[test]
fn e2e_a_folder_of_the_changes_tree_closes_from_its_arrow() {
    run_isolated!(
        "e2e_a_folder_of_the_changes_tree_closes_from_its_arrow",
        |area| {
            let mut d = Driver::open_with(&fixture_repo(area), |app| {
                app.inspector_state.tree_mode = true
            });
            d.settle();
            let rows = d.count_text("b.txt");
            assert!(rows > 0, "dir/b.txt listed under its folder");

            let arrow = folder_arrow(&d, "dir");
            hover(&mut d, arrow);
            assert_eq!(
                d.cursor,
                egui::CursorIcon::PointingHand,
                "a hand over the arrow"
            );
            click_and_wait(&mut d, arrow);
            assert_eq!(
                d.count_text("b.txt"),
                rows - 1,
                "the arrow closes the folder"
            );
            assert!(!d.app.inspector_state.unstaged_folders.is_open("dir"));

            click_and_wait(&mut d, arrow);
            assert_eq!(d.count_text("b.txt"), rows, "and opens it again");

            // The row itself opens and closes it too, as before.
            let name = title_hit(&d, "dir").center;
            click_and_wait(&mut d, name);
            assert_eq!(d.count_text("b.txt"), rows - 1);
            click_and_wait(&mut d, name);
            assert_eq!(d.count_text("b.txt"), rows);
        }
    );
}

#[test]
fn e2e_a_folder_of_a_commits_tree_closes_from_its_arrow() {
    run_isolated!(
        "e2e_a_folder_of_a_commits_tree_closes_from_its_arrow",
        |area| {
            let repo = fixture_repo(area);
            let short = git_stdout(&repo, &["rev-parse", "--short", "HEAD"]);
            let mut d = Driver::open_with(&repo, |app| app.inspector_state.tree_mode = true);
            let row = d
                .commit_row(short.trim(), "second")
                .expect("the commit's row");
            d.click(row);
            d.run_until("the commit's files", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|c| c.files.len() == 2)
            });
            d.settle();
            let rows = d.count_text("c.txt");
            assert!(rows > 0, "dir/c.txt listed under its folder");

            let arrow = folder_arrow(&d, "dir");
            hover(&mut d, arrow);
            assert_eq!(
                d.cursor,
                egui::CursorIcon::PointingHand,
                "a hand over the arrow"
            );
            click_and_wait(&mut d, arrow);
            assert_eq!(
                d.count_text("c.txt"),
                rows - 1,
                "the arrow closes the folder"
            );
            click_and_wait(&mut d, arrow);
            assert_eq!(d.count_text("c.txt"), rows, "and opens it again");
        }
    );
}

#[test]
fn e2e_the_sections_of_a_merge_in_conflict_open_and_close() {
    run_isolated!(
        "e2e_the_sections_of_a_merge_in_conflict_open_and_close",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge in conflict", in_merge_with_conflicts);
            d.settle();
            closes_and_opens(&mut d, "Conflicted Files (1)", "conflict.txt");
        }
    );
}

#[test]
fn e2e_the_conflicts_of_a_stash_pop_open_and_close() {
    run_isolated!("e2e_the_conflicts_of_a_stash_pop_open_and_close", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "-q"]);
        fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("edit dir/b.txt");
        git(&repo, &["commit", "-qam", "third"]);
        let pop = Command::new("git")
            .args(["stash", "pop"])
            .current_dir(&repo)
            .output()
            .expect("pop the stash");
        assert!(!pop.status.success(), "the pop stops at a conflict");
        let mut d = Driver::open(&repo);
        d.run_until("the conflict", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.conflicts.is_empty())
        });
        d.settle_until_still();
        closes_and_opens(&mut d, "Conflicts (1)", "b.txt");
    });
}

#[test]
fn e2e_a_hand_over_the_arrows_of_the_sidebar_and_of_compare() {
    run_isolated!(
        "e2e_a_hand_over_the_arrows_of_the_sidebar_and_of_compare",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();

            // The sidebar's sections: egui's arrow, left of the title.
            let title = d
                .widget_matches("LOCAL section")
                .first()
                .map(|w| w.rect)
                .expect("the LOCAL section");
            let spacing = d.ctx.global_style().spacing.clone();
            let arrow = pos2(
                title.left() - spacing.item_spacing.x - spacing.indent / 2.0,
                title.center().y,
            );
            hover(&mut d, arrow);
            assert_eq!(
                d.cursor,
                egui::CursorIcon::PointingHand,
                "a hand over LOCAL's arrow"
            );
            let open = d.app.sidebar_state.branches_open;
            click_and_wait(&mut d, arrow);
            assert_eq!(
                d.app.sidebar_state.branches_open, !open,
                "the arrow toggles LOCAL"
            );

            // A category of the Repositories view: its whole row.
            d.app
                .config
                .ensure_repo_in_group(&repo.to_string_lossy(), None);
            d.app.sidebar_state.show_repo_manager = true;
            d.settle();
            let group = d
                .app
                .config
                .repo_groups
                .first()
                .map(|g| g.name.clone())
                .expect("a category");
            // The lowest: the category's row, under the view's own title.
            let row = d
                .texts
                .iter()
                .filter(|hit| hit.text == group && hit.clip.contains(hit.center))
                .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
                .map(|hit| hit.center)
                .expect("the category's row");
            hover(&mut d, row);
            assert_eq!(
                d.cursor,
                egui::CursorIcon::PointingHand,
                "a hand over a category"
            );
            d.app.sidebar_state.show_repo_manager = false;
            d.settle();

            // A file's header in Compare: the whole header opens and closes it.
            open_compare(&mut d);
            // The rightmost `a.txt`: the header, right of the list of files.
            let header = d
                .texts
                .iter()
                .filter(|hit| hit.text == "a.txt" && hit.clip.contains(hit.center))
                .max_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
                .map(|hit| hit.center)
                .expect("a.txt's header");
            hover(&mut d, header);
            assert_eq!(
                d.cursor,
                egui::CursorIcon::PointingHand,
                "a hand over a file's header"
            );
        }
    );
}

/// The label of the widget that has the keyboard, found where it is drawn.
fn focused_label(d: &Driver) -> String {
    let id = d
        .ctx
        .memory(|m| m.focused())
        .expect("a widget has the keyboard");
    let rect = d.ctx.read_response(id).expect("the focused widget").rect;
    d.widgets
        .iter()
        .find(|w| (w.rect.center() - rect.center()).length() < 0.5)
        .map_or_else(|| format!("<no widget at {rect:?}>"), |w| w.label.clone())
}

/// Gives the keyboard to the title of the section kept under `section` (its arrow and title,
/// `disclosure::section_title`), then presses Tab `steps` times: the labels Tab went through.
fn tab_from_title(d: &mut Driver, section: egui::Id, steps: usize) -> (String, Vec<String>) {
    let title = section.with("disclosure");
    d.ctx.memory_mut(|m| m.request_focus(title));
    d.settle();
    let start = focused_label(d);
    let mut went = Vec::new();
    for _ in 0..steps {
        d.key(Key::Tab, Modifiers::NONE);
        went.push(focused_label(d));
    }
    (start, went)
}

/// Where the title of the section kept under `section` is drawn: the arrow, the title and the
/// room after it, up to the header's buttons.
fn title_rect(d: &Driver, section: egui::Id) -> Rect {
    d.ctx
        .read_response(section.with("disclosure"))
        .expect("the section's title")
        .rect
}

/// The one widget named `label`.
fn widget_rect(d: &Driver, label: &str) -> Rect {
    match d.widget_matches(label).as_slice() {
        [only] => only.rect,
        other => panic!(
            "{} widgets `{label}`; visible: {:?}",
            other.len(),
            d.visible_labels()
        ),
    }
}

/// Review 2026-12-01b, B14: Tab went through a section's header from right to left, its
/// buttons first (*Stage all*, *Discard all*) and its title last, because the row was laid out
/// from its right edge and egui hands the keyboard on in the order widgets are laid out. Tab
/// now reads a header as the eye does, the title, then the buttons from left to right, and the
/// header looks as it did: the buttons flush right, the title in what they leave.
#[test]
fn e2e_tab_goes_through_a_sections_header_as_it_reads() {
    run_isolated!(
        "e2e_tab_goes_through_a_sections_header_as_it_reads",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "changed\n").expect("edit a.txt");
            fs::write(repo.join("staged.txt"), "staged\n").expect("write staged.txt");
            git(&repo, &["add", "staged.txt"]);
            git(&repo, &["update-index", "--assume-unchanged", "dir/c.txt"]);
            // Wide enough for the buttons' words.
            let mut d = Driver::open_with(&repo, |app| {
                app.inspector_state.tree_mode = false;
                app.config.inspector_width = 640.0;
            });
            d.run_until("the three lists", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working.unstaged.len() == 2
                        && r.working.staged.len() == 1
                        && r.working.assume_unchanged.len() == 1
                })
            });
            // Two files picked: their own buttons join the header's.
            d.app.inspector_state.selected_files = ["a.txt", "dir/b.txt"]
                .map(String::from)
                .into_iter()
                .collect();
            d.settle_until_still();

            let unstaged = crate::inspector::section_id(
                &d.ctx,
                crate::inspector::UNSTAGED_SECTION,
                &d.app.repo_root,
            );
            let staged = crate::inspector::section_id(
                &d.ctx,
                crate::inspector::STAGED_SECTION,
                &d.app.repo_root,
            );
            let ignored = crate::inspector::section_id(
                &d.ctx,
                crate::inspector::IGNORED_SECTION,
                &d.app.repo_root,
            );
            let buttons = ["Stage (2)", "Discard (2)", "Discard all", "Stage all"];
            let (start, went) = tab_from_title(&mut d, unstaged, 4);
            assert!(start.ends_with("(2)"), "{start}");
            assert_eq!(went, buttons, "Tab from the Unstaged title");
            d.key(Key::Tab, Modifiers::SHIFT);
            assert_eq!(focused_label(&d), "Discard all", "Shift+Tab goes back");
            let (start, went) = tab_from_title(&mut d, staged, 1);
            assert_eq!(start, "Staged Files (1)");
            assert_eq!(went, ["Unstage all"], "Tab from the Staged title");
            let (start, went) = tab_from_title(&mut d, ignored, 1);
            assert_eq!(start, "Locally Ignored Files (1)");
            assert_eq!(went, ["Restore all"], "Tab from the Locally Ignored title");
            d.ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            d.settle();

            // What shows is what the row laid out from the right showed: the title, then each
            // button one spacing after the one before, the last one flush right, as in the other
            // headers of the list.
            let gap = d.ctx.global_style().spacing.item_spacing.x;
            let mut left = title_rect(&d, unstaged).right();
            for label in buttons {
                let button = widget_rect(&d, label);
                assert!(
                    (button.left() - (left + gap)).abs() < 0.5,
                    "`{label}` starts at {}, one spacing after {left}",
                    button.left()
                );
                left = button.right();
            }
            let right = widget_rect(&d, "Stage all").right();
            for (section, label) in [(staged, "Unstage all"), (ignored, "Restore all")] {
                let button = widget_rect(&d, label);
                assert!(
                    (button.right() - right).abs() < 0.5,
                    "`{label}` ends at {}, `Stage all` at {right}",
                    button.right()
                );
                assert!(
                    (button.left() - (title_rect(&d, section).right() + gap)).abs() < 0.5,
                    "`{label}` starts one spacing after its title"
                );
            }
            assert_eq!(d.layout_problems(), Vec::<String>::new());

            // And the buttons still act, the title still closes and opens its section.
            d.click_label("Stage all");
            d.run_until("everything staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.is_empty())
            });
            assert!(
                git_stdout(&repo, &["diff", "--name-only"])
                    .trim()
                    .is_empty()
            );
        }
    );
}

/// The headers of the conflicts panel (`panel_kit::section_header`) are read the same way: the
/// title, then its button (review 2026-12-01b, B14).
#[test]
fn e2e_tab_goes_through_the_conflicts_panels_headers_as_they_read() {
    run_isolated!(
        "e2e_tab_goes_through_the_conflicts_panels_headers_as_they_read",
        |area| {
            let repo = merge_conflict_repo(area);
            fs::write(repo.join("resolved.txt"), "resolved\n").expect("write resolved.txt");
            git(&repo, &["add", "resolved.txt"]);
            let mut d = Driver::open(&repo);
            d.run_until("the merge in conflict", in_merge_with_conflicts);
            d.settle_until_still();
            for (title, button) in [
                ("Conflicted Files", "Mark all resolved"),
                ("Resolved Files", "Restart conflicts"),
            ] {
                let section =
                    crate::inspector::panel_kit::section_header_id(&d.ctx, &d.app.repo_root, title);
                let (start, went) = tab_from_title(&mut d, section, 1);
                assert_eq!(start, format!("{title} (1)"));
                assert_eq!(went, [button], "Tab from the title {title}");
                let gap = d.ctx.global_style().spacing.item_spacing.x;
                assert!(
                    (widget_rect(&d, button).left() - (title_rect(&d, section).right() + gap))
                        .abs()
                        < 0.5,
                    "`{button}` starts one spacing after its title"
                );
            }
        }
    );
}
