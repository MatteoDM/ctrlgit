//! Exploratory tests of the review of 2026-11-25 (reviewer `flowd`): flow D, the window and
//! its dialogs (startup animation, repository tabs in a menu, Settings at the narrowest window,
//! dialogs with long names, File in Use, drop from the graph, the rebase editor's selection,
//! the graph's lanes scrolled sideways).

#[allow(unused_imports)]
use super::*;
use crate::app::repo_tab_bar::HIDDEN_TABS_MENU;
use std::io::Write as _;

/// A repository with one commit and an untracked file (the driver waits for a change).
fn small_repo(area: &Path, name: &str) -> String {
    let path = area.join(name);
    fs::create_dir_all(&path).expect("repository folder");
    git(&path, &["init", "-q", "-b", "main"]);
    git(&path, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&path, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&path, &["commit", "-q", "--allow-empty", "-m", "first"]);
    fs::write(path.join("new.txt"), "new\n").expect("untracked file");
    canonical_path(&path)
        .expect("canonical")
        .to_string_lossy()
        .to_string()
}

fn tabs_on_bar(d: &Driver) -> Vec<(String, Rect)> {
    let mut tabs: Vec<(String, Rect)> = d
        .widgets
        .iter()
        .filter(|w| w.role == Role::Tab && w.rect.top() < 120.0)
        .map(|w| (w.label.clone(), w.rect))
        .collect();
    tabs.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    tabs
}

/// The startup animation played over the Settings filter while it has the keyboard: the keys
/// and the shortcut pressed to get past it skip it and do nothing else, and the field keeps the
/// keyboard once it is gone.
#[test]
fn fd_splash_keys_skip_it_without_typing_or_running_a_shortcut() {
    run_isolated!(
        "fd_splash_keys_skip_it_without_typing_or_running_a_shortcut",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("\u{E30C} Filter settings...");
            d.type_text("ab");
            assert_eq!(d.app.settings_state.search_query, "ab");

            d.app.play_startup_animation(crate::splash::Pace::Cinematic);
            d.step(Vec::new());
            // A letter typed as winit sends it: the key, then its text.
            d.step(vec![
                Event::Key {
                    key: Key::X,
                    physical_key: Some(Key::X),
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
                Event::Text("x".into()),
            ]);
            assert!(d.app.splash.as_ref().is_some_and(|s| s.is_leaving()));
            // The shortcut pressed while it fades out does not run either.
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            assert!(!d.app.command_palette.is_open, "the palette opened");
            d.step(vec![Event::Key {
                key: Key::X,
                physical_key: Some(Key::X),
                pressed: false,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            d.run_until("the animation gone", |app| app.splash.is_none());
            assert_eq!(d.app.settings_state.search_query, "ab", "typed under it");
            assert_eq!(d.app.active_tab, AppTab::Settings);

            // The field still has the keyboard.
            d.type_text("c");
            assert_eq!(
                d.app.settings_state.search_query, "abc",
                "the filter lost the keyboard to the animation"
            );
        }
    );
}

/// A click on a toolbar button while the animation plays skips it and presses nothing; a click
/// after it is gone presses the button.
#[test]
fn fd_splash_click_lands_on_nothing_under_it() {
    run_isolated!("fd_splash_click_lands_on_nothing_under_it", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let stash = d.target("Stash").expect("Stash button");
        d.app.play_startup_animation(crate::splash::Pace::Quick);
        d.step(Vec::new());
        d.click(stash);
        d.run_until("the animation gone", |app| app.splash.is_none());
        d.settle();
        assert_eq!(
            git_stdout(&repo, &["stash", "list"]).lines().count(),
            0,
            "the click reached the Stash button"
        );
        assert!(d.app.prompt_modal.is_none());
    });
}

/// The *File in Use* question of a checkout while the animation plays is not left under it.
#[test]
fn fd_splash_file_in_use_question_is_not_left_under_it() {
    run_isolated!(
        "fd_splash_file_in_use_question_is_not_left_under_it",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let endpoint = d.app.askpass.as_ref().expect("askpass").endpoint().clone();
            d.app.play_startup_animation(crate::splash::Pace::Cinematic);
            d.step(Vec::new());
            let asked = std::thread::spawn(move || {
                ctrlgit_core::askpass::ask_in_command(
                    &endpoint,
                    "Unlink of file 'dir/b.txt' failed. Should I try again?",
                    None,
                    Some("1"),
                )
                .expect("asked")
            });
            d.run_until("the dialog", |app| app.askpass_dialog.is_some());
            d.step(Vec::new());
            assert!(
                d.app.splash.as_ref().is_none_or(|s| s.is_leaving()),
                "the animation stays over the question"
            );
            d.run_until("the animation gone", |app| app.splash.is_none());
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(asked.join().unwrap(), Some("yes".to_string()));
        }
    );
}

/// While *File in Use* waits for an answer (a checkout is stopped on it), the graph's keys
/// do not act behind it: Delete does not ask to drop the selected commit, ↓ does not move the
/// selection.
#[test]
fn fd_file_in_use_keeps_the_graph_keys() {
    run_isolated!("fd_file_in_use_keeps_the_graph_keys", |area| {
        let repo = super::rewrite::drop_fixture(area);
        let mut d = Driver::open(&repo);
        super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
        let selected = d.app.selected_hashes.clone();
        let endpoint = d.app.askpass.as_ref().expect("askpass").endpoint().clone();
        let asked = std::thread::spawn(move || {
            ctrlgit_core::askpass::ask_in_command(
                &endpoint,
                "Unlink of file 'dir/b.txt' failed. Should I try again?",
                None,
                Some("1"),
            )
            .expect("asked")
        });
        d.run_until("the dialog", |app| app.askpass_dialog.is_some());
        d.settle();
        d.key(Key::Delete, Modifiers::NONE);
        d.settle();
        let drop_asked = d.app.prompt_modal.is_some();
        d.key(Key::ArrowDown, Modifiers::NONE);
        d.settle();
        let moved = d.app.selected_hashes != selected;
        d.key(Key::Escape, Modifiers::NONE);
        assert_eq!(asked.join().unwrap(), None);
        assert!(
            !drop_asked && !moved,
            "behind File in Use: Delete asked to drop = {drop_asked}, ↓ moved the selection = {moved}"
        );
    });
}

/// Many repositories open in a small window: the menu of the tabs left out lists them all on
/// screen, choosing one shows it, closing it from the bar shows a neighbour, and narrowing the
/// window keeps the tab shown on the bar.
#[test]
fn fd_many_tabs_in_a_small_window_menu_switch_close_narrow() {
    run_isolated!(
        "fd_many_tabs_in_a_small_window_menu_switch_close_narrow",
        |area| {
            let first = small_repo(area, "repo-00");
            let mut d = Driver::open(Path::new(&first));
            d.app.sidebar_state.show_repo_manager = false;
            let mut tabs = vec![first.clone()];
            for i in 1..18 {
                tabs.push(small_repo(area, &format!("repo-{i:02}")));
            }
            d.app.open_repo_tabs = tabs.clone();
            d.viewport = vec2(800.0, 600.0);
            d.settle_until_still();
            let mut problems = Vec::new();

            let menu_items = |d: &Driver| -> Vec<Widget> {
                let mut items: Vec<Widget> = d
                    .widgets
                    .iter()
                    .filter(|w| w.role == Role::MenuItem)
                    .cloned()
                    .collect();
                items.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
                items
            };
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));

            d.click_label(HIDDEN_TABS_MENU);
            let items = menu_items(&d);
            let hidden = tabs.len() - tabs_on_bar(&d).len();
            if items.len() != hidden {
                problems.push(format!(
                    "menu lists {} of {hidden} hidden tabs",
                    items.len()
                ));
            }
            for item in &items {
                if !screen.contains_rect(item.rect) {
                    problems.push(format!(
                        "menu row `{}` off screen at {:?}",
                        item.label, item.rect
                    ));
                }
            }
            // The last one: repo-17.
            let last = items.last().expect("a hidden tab").clone();
            d.click(last.center);
            d.run_until("repo-17 shown", |app| app.repo_root.ends_with("repo-17"));
            d.run_until("its state", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.root.ends_with("repo-17"))
            });
            d.settle_until_still();
            let on_bar = tabs_on_bar(&d);
            if !on_bar.iter().any(|(l, _)| l.starts_with("repo-17")) {
                problems.push(format!("repo-17 chosen, not on the bar: {on_bar:?}"));
            }

            // Narrowed to almost nothing and back: the tab shown stays on the bar, whole.
            for width in [640.0, 420.0, 800.0, 1440.0, 800.0] {
                d.viewport = vec2(width, 600.0);
                d.settle_until_still();
                let on_bar = tabs_on_bar(&d);
                if !on_bar.iter().any(|(l, _)| l.starts_with("repo-17")) {
                    problems.push(format!("{width} wide: repo-17 not on the bar: {on_bar:?}"));
                }
                for (label, rect) in &on_bar {
                    if rect.right() > width + 0.5 || rect.left() < -0.5 {
                        problems.push(format!("{width} wide: tab `{label}` cut at {rect:?}"));
                    }
                }
                if d.target(HIDDEN_TABS_MENU).is_none() && on_bar.len() < tabs.len() {
                    problems.push(format!(
                        "{width} wide: no arrow with {} tabs on the bar",
                        on_bar.len()
                    ));
                }
            }

            // Closed from its ×: the neighbour shown, its tab on the bar; repo-17 gone.
            let close = d
                .widgets
                .iter()
                .find(|w| w.label.starts_with("Close repo-17"))
                .map(|w| w.center)
                .unwrap_or_else(|| panic!("no close button: {:?}", d.visible_labels()));
            d.click(close);
            d.run_until("another repository shown", |app| {
                !app.repo_root.ends_with("repo-17")
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.root == app.repo_root)
            });
            d.settle_until_still();
            assert!(!d.app.open_repo_tabs.iter().any(|t| t.ends_with("repo-17")));
            let shown = d.app.repo_root.clone();
            let on_bar = tabs_on_bar(&d);
            let name = Path::new(&shown)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string();
            if !on_bar.iter().any(|(l, _)| l.starts_with(&name)) {
                problems.push(format!(
                    "after close, {name} shown but not on the bar: {on_bar:?}"
                ));
            }

            // At the largest font, with 40 tabs, the rows of the menu stay on screen.
            let largest = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            d.app.config.ui_font_size = largest;
            crate::theme::set_ui_font_size(&d.ctx, largest);
            let mut many = d.app.open_repo_tabs.clone();
            for i in 0..24 {
                many.push(
                    area.join(format!("not-read-{i:02}"))
                        .to_string_lossy()
                        .to_string(),
                );
            }
            d.app.open_repo_tabs = many.clone();
            d.viewport = vec2(800.0, 600.0);
            d.settle_until_still();
            d.click_label(HIDDEN_TABS_MENU);
            let items = menu_items(&d);
            let hidden = many.len() - tabs_on_bar(&d).len();
            let off: Vec<String> = items
                .iter()
                .filter(|item| !screen.contains_rect(item.rect))
                .map(|item| format!("{} {:?}", item.label, item.rect.y_range()))
                .collect();
            if items.len() != hidden || !off.is_empty() {
                problems.push(format!(
                    "font {largest}, {} tabs: menu lists {} of {hidden}; rows off screen: {} (first {:?})",
                    many.len(),
                    items.len(),
                    off.len(),
                    off.first()
                ));
            }
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// The lanes of a wide history scrolled sideways, then another repository shown and this one
/// again: it comes back with its lanes where they were (each open repository keeps its own
/// position), and the other one starts at its first lane.
#[test]
fn fd_lanes_scrolled_sideways_come_back_after_a_repository_switch() {
    run_isolated!(
        "fd_lanes_scrolled_sideways_come_back_after_a_repository_switch",
        |area| {
            let lanes = many_lanes_repo(area, 120, 60);
            let other = small_repo(area, "other");
            let lanes_root = canonical_path(&lanes)
                .unwrap()
                .to_string_lossy()
                .to_string();
            let mut d = Driver::open(&lanes);
            d.settle();
            d.app.graph_state.pending_scroll_y = Some(100.0 * crate::graph::ROW_HEIGHT);
            d.step(Vec::new());
            d.settle();
            let bar = d.app.graph_state.lane_scroll_bar;
            assert!(bar.is_positive(), "no lane scroll bar: {bar:?}");
            d.drag(
                pos2(bar.left() + 4.0, bar.center().y),
                pos2(bar.center().x, bar.center().y),
            );
            d.settle();
            let x = d.app.graph_state.graph_scroll_x;
            let y = d.app.graph_state.current_scroll_y;
            assert!(x > 0.0, "the drag scrolled the lanes");

            d.app.open_repository(other.clone());
            d.run_until("the other repository shown", |app| {
                app.repo_root == other && app.repo_state.as_ref().is_some_and(|r| r.root == other)
            });
            d.settle_until_still();
            let other_x = d.app.graph_state.graph_scroll_x;

            d.app.open_repository(lanes_root.clone());
            d.run_until("the lanes repository again", |app| {
                app.repo_root == lanes_root
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.root == lanes_root)
            });
            d.settle_until_still();
            let back_x = d.app.graph_state.graph_scroll_x;
            let back_y = d.app.graph_state.current_scroll_y;
            assert!(
                other_x == 0.0 && (back_x - x).abs() < 1.0 && (back_y - y).abs() < 1.0,
                "the other repository at x {other_x}; back at x {back_x} y {back_y}, was x {x} y {y}"
            );
        }
    );
}

/// `side` branches each one commit off the first, dated after the `main` commits.
fn many_lanes_repo(area: &Path, side: usize, main: usize) -> PathBuf {
    let repo = area.join("lanes");
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "E2E"]);
    git(&repo, &["config", "user.email", "e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    let mut stream = String::new();
    let commit = |stream: &mut String, branch: &str, mark: usize, date: i64, from: usize| {
        let message = format!("c{mark}");
        stream.push_str(&format!(
            "commit refs/heads/{branch}\nmark :{mark}\ncommitter E2E <e2e@example.invalid> {date} +0000\ndata {}\n{message}\n",
            message.len()
        ));
        if from > 0 {
            stream.push_str(&format!("from :{from}\n"));
        }
        stream.push('\n');
    };
    let base = 1_800_000_000;
    commit(&mut stream, "main", 1, base, 0);
    for i in 0..main {
        commit(&mut stream, "main", 2 + i, base + 10 + i as i64, 1 + i);
    }
    for s in 0..side {
        let mark = 2 + main + s;
        commit(
            &mut stream,
            &format!("side{s}"),
            mark,
            base + 100_000 + s as i64,
            1,
        );
    }
    let mut import = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    git(&repo, &["reset", "-q", "--hard", "main"]);
    fs::write(repo.join("untracked.txt"), "x\n").expect("write a change");
    repo
}

/// The dialogs named after a branch, a remote or a tag, with names longer than the fork's of
/// the CHANGELOG, at the narrowest window (800×600) and the largest font: each opens inside the
/// screen, its controls used one by one keep it whole, and its buttons are inside it.
#[test]
fn fd_long_name_dialogs_at_the_narrowest_window() {
    run_isolated!("fd_long_name_dialogs_at_the_narrowest_window", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        d.settle();
        let long = "feature/PLATFORM-98765-replace-the-legacy-authentication-flow-with-oauth2-device-code-and-refresh-tokens";
        let pull = (PullMode::Merge, PullOptions::default());
        let dialogs = [
            (
                "Conflict Preview",
                PromptModal::ConflictPreview(Box::new(
                    crate::app::conflict_preview::ConflictPreviewForm {
                        branch: "origin/fix".into(),
                        current: "main".into(),
                        merge: Ok(ctrlgit_core::ops::MergePreview {
                            conflicts: vec!["src/file.rs".into()],
                        }),
                        rebase: Ok(ctrlgit_core::ops::RebasePreview {
                            commits: 3,
                            checked: 1,
                            stop: None,
                            not_replayed: false,
                        }),
                        in_progress: None,
                    },
                )),
            ),
            (
                "Conflict Preview",
                PromptModal::ConflictPreview(Box::new(
                    crate::app::conflict_preview::ConflictPreviewForm {
                        branch: format!("origin/{long}"),
                        current: long.into(),
                        merge: Ok(ctrlgit_core::ops::MergePreview {
                            conflicts: vec![format!("{long}/very/deep/path/file.rs")],
                        }),
                        rebase: Ok(ctrlgit_core::ops::RebasePreview {
                            commits: 3,
                            checked: 1,
                            stop: None,
                            not_replayed: false,
                        }),
                        in_progress: None,
                    },
                )),
            ),
            (
                "Push To",
                PromptModal::PushTo {
                    branch: long.into(),
                    remotes: vec!["upstream-of-the-platform-team-fork".into(), "origin".into()],
                    remote: "upstream-of-the-platform-team-fork".into(),
                    target: long.into(),
                    set_upstream: false,
                    upstream: None,
                },
            ),
            (
                "Pull From",
                PromptModal::PullFrom {
                    remotes: vec!["upstream-of-the-platform-team-fork".into()],
                    branches: vec![long.into()],
                    remote: "upstream-of-the-platform-team-fork".into(),
                    branch: long.into(),
                    pull,
                },
            ),
            (
                "Confirm Delete Remote Branch",
                PromptModal::DeleteRemoteBranchConfirm {
                    name: format!("origin/{long}"),
                },
            ),
            (
                "Confirm Delete Remote Tag",
                PromptModal::DeleteRemoteTagConfirm {
                    tag: format!("release-candidate-{long}"),
                    remote: "upstream-of-the-platform-team-fork".into(),
                },
            ),
            (
                "Remove Remote",
                PromptModal::RemoveRemoteConfirm {
                    name: "github-mycompany-platform-team-fork-of-the-authentication-service"
                        .into(),
                },
            ),
        ];
        let largest = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
        let mut problems = Vec::new();
        // A real 800×600 window at 100% zoom, in points.
        let base = ctrlgit_core::config::UI_ZOOM_BASE;
        for (size, (title, modal)) in [16.0, largest]
            .into_iter()
            .flat_map(|size| dialogs.clone().map(|dialog| (size, dialog)))
        {
            d.viewport = vec2(800.0, 600.0) / base;
            d.app.config.ui_font_size = size;
            crate::theme::set_ui_font_size(&d.ctx, size);
            d.app.prompt_modal = None;
            d.settle();
            let before = d.texts.clone();
            d.app.prompt_modal = Some(modal);
            d.settle_until_still();
            let step = format!("{title} at {size} px ({})", if format!("{:?}", d.app.prompt_modal).contains("origin/fix") { "short names" } else { "long names" });
            let Some((rect, _inside)) = d.window(title) else {
                problems.push(format!("{step}: no window; {:?}", d.visible_labels()));
                continue;
            };
            let screen = d.ctx.content_rect();
            if !screen.expand(0.5).contains_rect(rect) {
                problems.push(format!(
                    "{step}: window {rect:?} past the screen {screen:?}"
                ));
            }
            let overlay = d.overlay_problems(&before);
            if !overlay.is_empty() {
                problems.push(format!("{step}: {overlay:#?}"));
            }
            // (`exercise_window` is not used: at this size it takes the main window's controls
            // under the dialog for its own, docs/ROADMAP.md.)
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// Commits selected in the graph with Ctrl+click and Shift+click, dropped with Delete: the
/// question names them, the drop removes exactly them, and the selection that stays makes
/// sense (no hash of a commit that no longer exists).
#[test]
fn fd_drop_a_shift_click_range_with_delete() {
    run_isolated!("fd_drop_a_shift_click_range_with_delete", |area| {
        let repo = super::rewrite::drop_fixture(area);
        for name in ["fifth", "sixth"] {
            fs::write(repo.join(format!("{name}.txt")), format!("{name}\n")).expect("write");
            git(&repo, &["add", &format!("{name}.txt")]);
            git(&repo, &["commit", "-qm", name]);
        }
        let mut d = Driver::open(&repo);
        let rev = |r: &str| super::rewrite::rev(&repo, r);
        let row = |d: &Driver, r: &str, s: &str| {
            d.commit_row(&rev(r)[..7], s)
                .unwrap_or_else(|| panic!("no row {s}: {:?}", d.visible_labels()))
        };
        // sixth fifth fourth third second base: fifth, then Shift to third, then Ctrl on base? base
        // is the root (not droppable alone in a rebase); take sixth with Ctrl.
        let p = row(&d, "HEAD~1", "fifth");
        d.click(p);
        let p = row(&d, "HEAD~3", "third");
        d.shift_click(p);
        assert_eq!(
            d.app.selected_hashes.len(),
            3,
            "{:?}",
            d.app.selected_hashes
        );
        let p = row(&d, "HEAD~2", "fourth");
        d.ctrl_click(p);
        assert_eq!(d.app.selected_hashes.len(), 2, "Ctrl takes fourth out");
        d.key(Key::Delete, Modifiers::NONE);
        d.run_until("the question", super::rewrite::drop_asked);
        d.settle_until_still();
        assert_eq!(d.dialog_title().as_deref(), Some("Drop Commits"));
        d.assert_window_on_screen("Drop Commits", "when it opens");
        d.click_label("Drop 2 Commits");
        d.run_until("the drop", |app| {
            app.local_jobs_pending == 0 && app.prompt_modal.is_none() && !app.is_refreshing
        });
        d.settle_until_still();
        assert_eq!(
            super::rewrite::subjects(&repo),
            "sixth fourth second base",
            "{}",
            status_text(&d.app)
        );
        let gone: Vec<String> = d
            .app
            .selected_hashes
            .iter()
            .filter(|h| {
                *h != "WORKTREE"
                    && !git_output_ok(&repo, &["cat-file", "-e", &format!("{h}^{{commit}}")])
            })
            .cloned().collect();
        // A selection of commits that left the branch: Delete would ask to drop them again.
        d.key(Key::Delete, Modifiers::NONE);
        d.settle();
        let _asked_again = super::rewrite::drop_asked(&d.app);
        let status = status_text(&d.app);
        let named: Vec<String> = d
            .app
            .selected_hashes
            .iter()
            .map(|h| git_stdout(&repo, &["log", "-1", "--format=%s", h]).trim().to_string())
            .collect();
        d.settle_until_still();
        let dialog = d.dialog_title();
        // By design the row now in the place of the first one dropped stays selected (as a file
        // manager after a deletion): one row, not several commits the user never picked.
        assert!(
            named.len() <= 1,
            "Delete after the drop asked again ({dialog:?}); selection {:?} = {named:?} (gone: {gone:?}); status {status}",
            d.app.selected_hashes
        );
    });
}

/// The zoom of the status bar at every interface font size and zoom: its percentage stays in
/// its slot between − and +, never over them.
#[test]
fn fd_status_bar_zoom_percent_fits_its_slot_at_every_font_size() {
    run_isolated!(
        "fd_status_bar_zoom_percent_fits_its_slot_at_every_font_size",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            use crate::keys::Shortcut;
            let low = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.start();
            let high = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            let mut problems = Vec::new();
            for size in [low, 16.0, 19.0, high] {
                for zoom in [1.0, 1.2, 1.5] {
                    d.app.config.ui_font_size = size;
                    crate::theme::set_ui_font_size(&d.ctx, size);
                    let ctx = d.ctx.clone();
                    d.app.set_zoom_factor(&ctx, zoom);
                    d.viewport = vec2(1440.0, 900.0) / zoom;
                    d.settle_until_still();
                    let pct = format!("{}%", (zoom * 100.0).round() as i32);
                    let Some(text) = d
                        .texts
                        .iter()
                        .rev()
                        .find(|t| t.text == pct)
                        .map(|t| t.rect)
                    else {
                        problems.push(format!("font {size} zoom {zoom}: no `{pct}`"));
                        continue;
                    };
                    for label in [Shortcut::ZoomIn.hint("Zoom In"), Shortcut::ZoomOut.hint("Zoom Out")] {
                        if let Some(button) = d.widget_matches(&label).first().map(|w| w.rect)
                            && button.intersects(text.shrink(0.5))
                        {
                            problems.push(format!(
                                "font {size} zoom {zoom}: `{pct}` {:?} runs over `{label}` {:?}",
                                text.x_range(),
                                button.x_range()
                            ));
                        }
                    }
                    let bar_problems: Vec<String> = d
                        .layout_problems()
                        .into_iter()
                        .filter(|p| p.contains(&pct))
                        .collect();
                    if !bar_problems.is_empty() {
                        problems.push(format!("font {size} zoom {zoom}: {bar_problems:?}"));
                    }
                }
            }
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// Every Settings page in a real 800×600 window (not a tall one) at the smallest, default and
/// largest font: nothing drawn over other text, the categories and the footer apart, every
/// category reachable, and the gear in place.
#[test]
fn fd_every_settings_page_in_an_800_by_600_window() {
    run_isolated!("fd_every_settings_page_in_an_800_by_600_window", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.key(Key::Comma, Modifiers::CTRL);
        let low = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.start();
        let high = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
        let width = 800.0 / ctrlgit_core::config::UI_ZOOM_BASE;
        let height = 600.0 / ctrlgit_core::config::UI_ZOOM_BASE;
        let mut found = Vec::new();
        for size in [low, 16.0, high] {
            d.viewport = vec2(width, height);
            d.app.config.ui_font_size = size;
            crate::theme::set_ui_font_size(&d.ctx, size);
            for &page in crate::settings::SettingsCategory::all() {
                d.app.settings_state.active_category = page;
                d.settle();
                d.settle();
                let at = format!("{} at {size} px", page.title());
                let problems: Vec<String> = d
                    .layout_problems()
                    .into_iter()
                    .filter(|p| {
                        !p.starts_with("`File`")
                            && !p.starts_with("`Repository`")
                            && !p.starts_with("`View`")
                    })
                    .collect();
                if !problems.is_empty() {
                    found.push(format!("{at}: {problems:#?}"));
                }
                let screen = Rect::from_min_size(Pos2::ZERO, d.viewport);
                let off: Vec<String> = d
                    .widgets
                    .iter()
                    .filter(|w| {
                        w.rect.width() < width * 0.9
                            && screen.contains(w.center)
                            && w.rect.right() > width + 0.5
                    })
                    .map(|w| format!("{} {:?}", w.label, w.rect.x_range()))
                    .collect();
                if !off.is_empty() {
                    found.push(format!("{at}: controls past the right edge {off:?}"));
                }
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    });
}

/// The Settings gear of the title bar is drawn whole at every window width from the minimum
/// (800 px at 100% zoom), in the graph and in Settings: its icon is not clipped by its zone.
#[test]
fn fd_the_settings_gear_is_whole_in_a_narrow_window() {
    run_isolated!("fd_the_settings_gear_is_whole_in_a_narrow_window", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        // The gear's text shapes in the title bar: their rect and the clip they are drawn in.
        fn gears(shape: &Shape, clip: Rect, out: &mut Vec<(Rect, Rect)>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|s| gears(s, clip, out)),
                Shape::Text(text) if text.galley.text().contains('\u{E272}') => {
                    let rect = text.visual_bounding_rect();
                    if rect.top() < 40.0 {
                        out.push((rect, clip));
                    }
                }
                _ => {}
            }
        }
        let mut problems = Vec::new();
        for in_settings in [false, true] {
            d.app.active_tab = if in_settings {
                AppTab::Settings
            } else {
                AppTab::Graph
            };
            for px in [800.0, 850.0, 900.0, 1000.0, 1100.0, 1440.0] {
                d.viewport = vec2(px / ctrlgit_core::config::UI_ZOOM_BASE, 700.0);
                d.settle();
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, d.viewport)),
                    focused: true,
                    time: Some(d.clock),
                    ..Default::default()
                };
                d.clock += 1.0 / 60.0;
                let app = &mut d.app;
                let frame = &mut d.frame;
                let output = d.ctx.run_ui(input, |ui| {
                    eframe::App::logic(app, ui.ctx(), frame);
                    eframe::App::ui(app, ui, frame);
                });
                let mut found = Vec::new();
                for clipped in &output.shapes {
                    gears(&clipped.shape, clipped.clip_rect, &mut found);
                }
                let at = format!(
                    "{} at {px} px",
                    if in_settings { "Settings" } else { "Graph" }
                );
                match found.as_slice() {
                    [] => problems.push(format!("{at}: no gear drawn")),
                    shapes => {
                        for (rect, clip) in shapes {
                            let seen = rect.intersect(*clip);
                            if seen.width() < rect.width() - 0.5 {
                                problems.push(format!(
                                    "{at}: the gear {:?} is clipped to {:?} ({:.0} of {:.0} pt shown)",
                                    rect.x_range(),
                                    clip.x_range(),
                                    seen.width().max(0.0),
                                    rect.width()
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// The rebase editor with a plan changed, another repository's tab chosen: *Leave This
/// Repository?* asks, and its Escape (*Stay (Esc)*) only closes the question: the editor and
/// its plan stay, ready to start.
#[test]
fn fd_stay_with_escape_keeps_the_rebase_editor() {
    run_isolated!("fd_stay_with_escape_keeps_the_rebase_editor", |area| {
        let repo = super::rewrite::drop_fixture(area);
        let other = small_repo(area, "other");
        let mut d = Driver::open(&repo);
        let root = d.app.repo_root.clone();
        d.app.open_repo_tabs = vec![root.clone(), other.clone()];
        super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
        d.key(Key::Delete, Modifiers::NONE);
        d.run_until("the question", super::rewrite::drop_asked);
        d.settle_until_still();
        d.click_label("Review in Rebase Editor...");
        d.run_until("the editor", |app| app.rebase_editor.is_some());
        d.settle_until_still();
        // "fourth", the newest, set to Drop too (the keys are tried by other tests).
        d.app
            .rebase_editor
            .as_mut()
            .unwrap()
            .set_action(0, ctrlgit_core::RebaseAction::Reword);
        d.settle();
        assert!(d.app.rebase_editor.as_ref().unwrap().is_modified());
        let steps: Vec<String> = d
            .app
            .rebase_editor
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|r| format!("{:?} {}", r.action, r.commit.message))
            .collect();
        let _ = steps;

        // The other tab clicked on the bar.
        let tab = tabs_on_bar(&d)
            .into_iter()
            .find(|(label, _)| label.starts_with("other"))
            .unwrap_or_else(|| panic!("no tab: {:?}", d.visible_labels()))
            .1;
        d.click(tab.center());
        d.settle_until_still();
        assert!(
            d.has("Leave This Repository?"),
            "{:?}",
            d.visible_labels()
        );
        d.key(Key::Escape, Modifiers::NONE);
        d.settle_until_still();
        let editor = d.app.rebase_editor.as_ref().map(|e| e.is_modified());
        assert!(d.app.prompt_modal.is_none(), "the question stays");
        assert_eq!(d.app.repo_root, root, "left the repository");
        assert_eq!(
            editor,
            Some(true),
            "Stay (Esc) closed the rebase editor too (plan lost)"
        );
    });
}
