//! Two clicks on one spot are a double click only on one thing: a first click that opens a repository, or an
//! entry that closes its menu, leaves another row under the pointer, and the second one checked its branch out.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Frames until `ready`, all at `time` by the clock of the window.
fn wait_at(d: &mut Driver, time: f64, what: &str, ready: impl Fn(&CtrlGitApp) -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        d.clock = time;
        d.step(Vec::new());
        if ready(&d.app) {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A click at `pos`, and a second one there 120 ms later by the clock of the window, drawn as it is once
/// `ready` in between, however long that takes.
fn double_click_across(d: &mut Driver, pos: Pos2, what: &str, ready: impl Fn(&CtrlGitApp) -> bool) {
    d.clock += 1.0;
    d.step(vec![Event::PointerMoved(pos)]);
    d.step(vec![press(pos, true)]);
    d.step(vec![press(pos, false)]);
    let first = d.clock;
    wait_at(d, first, what, ready);
    for _ in 0..5 {
        d.clock = first + 0.05;
        d.step(Vec::new());
    }
    d.clock = first + 0.12;
    d.step(vec![press(pos, true)]);
    d.step(vec![press(pos, false)]);
    d.settle_until_still();
}

/// A repository on `main` with one commit and a file not added, in `<area>/<name>`.
fn repository(area: &Path, name: &str) -> PathBuf {
    let repo = area.join(name);
    fs::create_dir_all(&repo).expect("create the repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    fs::write(repo.join("a.txt"), "a\n").expect("write");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "first"]);
    fs::write(repo.join("w.txt"), "w\n").expect("write");
    repo
}

/// Branches enough to be under the pointer wherever the row clicked was.
fn many_branches(repo: &Path) {
    for n in 0..40 {
        git(repo, &["branch", &format!("b{n:02}")]);
    }
}

/// Time for a checkout the clicks may have started, then the branch checked out.
fn branch_after(d: &mut Driver, repo: &Path) -> String {
    for _ in 0..30 {
        d.step(Vec::new());
        std::thread::sleep(Duration::from_millis(10));
    }
    d.run_until("the end of any action", |app| {
        !app.is_refreshing && app.local_jobs_pending == 0 && !app.git_action_running()
    });
    checked_out(repo)
}

/// The row of `name` in the *Repositories* view, opened.
fn row_of_the_repository(d: &mut Driver, name: &str) -> Pos2 {
    d.app.sidebar_state.show_repo_manager = true;
    d.settle();
    let sidebar = d.app.config.sidebar_width.clamp(140.0, 600.0);
    (d.texts.iter())
        .filter(|hit| hit.text == name && hit.center.x < sidebar)
        .filter(|hit| hit.center.y > TOOLBAR_HEIGHT)
        .max_by(|a, b| a.center.y.total_cmp(&b.center.y))
        .map(|hit| hit.center)
        .expect("the repository's row")
}

fn checked_out(repo: &Path) -> String {
    git_stdout(repo, &["rev-parse", "--abbrev-ref", "HEAD"])
        .trim()
        .to_string()
}

fn shows(app: &CtrlGitApp, name: &str) -> bool {
    app.repo_root.ends_with(name)
        && !app.is_refreshing
        && (app.repo_state.as_ref()).is_some_and(|repo| repo.root.ends_with(name))
}

/// The branch row the second click falls on, for the test to be worth something.
fn branch_row_at(d: &Driver, pos: Pos2) -> bool {
    let of_a_branch = |text: &str| {
        text.len() == 3 && text.starts_with('b') && text[1..].bytes().all(|b| b.is_ascii_digit())
    };
    d.texts
        .iter()
        .any(|hit| of_a_branch(&hit.text) && (hit.center.y - pos.y).abs() < 14.0)
}

#[test]
fn submodule_open__a_double_click_checks_out_nothing_in_the_submodule() {
    run_isolated!(
        "submodule_open__a_double_click_checks_out_nothing_in_the_submodule",
        |area| {
            git(
                area,
                &["config", "--global", "protocol.file.allow", "always"],
            );
            let lib = repository(area, "lib");
            let top = repository(area, "top");
            git(
                &top,
                &[
                    "submodule",
                    "--quiet",
                    "add",
                    lib.to_str().expect("a UTF-8 path"),
                    "sub",
                ],
            );
            git(&top, &["commit", "-qm", "sub"]);
            many_branches(&top.join("sub"));
            let mut d = Driver::open(&top);
            d.settle();
            let row = d.target("Submodule sub").expect("the submodule's row");
            double_click_across(&mut d, row, "the submodule", |app| shows(app, "sub"));
            assert!(branch_row_at(&d, row), "{:?}", d.visible_labels());
            assert_eq!(checked_out(&top.join("sub")), "main");
        }
    );
}

#[test]
fn repo_repositories_view__a_double_click_checks_out_nothing_in_the_repository() {
    run_isolated!(
        "repo_repositories_view__a_double_click_checks_out_nothing_in_the_repository",
        |area| {
            let first = repository(area, "aaa");
            let mut d = Driver::open(&first);
            d.settle();
            for n in 0..12 {
                let name = format!("r{n:02}");
                let other = repository(area, &name);
                many_branches(&other);
                d.app.open_repository(other.to_string_lossy().to_string());
                d.run_until("the other repository", |app| shows(app, &name));
                d.settle();
            }
            d.app.sidebar_state.show_repo_manager = true;
            d.settle();
            let sidebar = d.app.config.sidebar_width.clamp(140.0, 600.0);
            // The lowest row, of a repository not shown: the branches are below the sidebar's titles.
            let (name, row) = d
                .texts
                .iter()
                .filter(|hit| hit.text.starts_with('r') && hit.text.len() == 3)
                .filter(|hit| hit.center.x < sidebar && hit.center.y > TOOLBAR_HEIGHT)
                .filter(|hit| hit.text != "r11")
                .max_by(|a, b| a.center.y.total_cmp(&b.center.y))
                .map(|hit| (hit.text.clone(), hit.center))
                .expect("a repository's row");
            double_click_across(&mut d, row, &name, |app| shows(app, &name));
            assert!(branch_row_at(&d, row), "{:?}", d.visible_labels());
            assert_eq!(checked_out(&area.join(&name)), "main");
        }
    );
}

#[test]
fn branch_checkout__a_double_click_on_a_menu_entry_is_not_one_on_the_row_under_it() {
    run_isolated!(
        "branch_checkout__a_double_click_on_a_menu_entry_is_not_one_on_the_row_under_it",
        |area| {
            let repo = repository(area, "aaa");
            many_branches(&repo);
            let mut d = Driver::open(&repo);
            d.settle();
            let sidebar = d.app.config.sidebar_width;
            let row = d
                .texts
                .iter()
                .find(|hit| hit.text == "b03" && hit.center.x < sidebar)
                .map(|hit| hit.center)
                .expect("the branch's row");
            d.click_with(row, PointerButton::Secondary);
            d.settle();
            let entry = d
                .widgets
                .iter()
                .find(|widget| widget.role == Role::Button && widget.label.contains("Copy"))
                .map(|widget| pos2(row.x + 8.0, widget.center.y))
                .expect("an entry that copies");
            double_click_across(&mut d, entry, "the menu to close", |_| true);
            assert!(branch_row_at(&d, entry), "{:?}", d.visible_labels());
            assert_eq!(checked_out(&repo), "main");
        }
    );
}

/// A double click on a branch right after the click on its repository's tab is one: egui took the three for a
/// triple click, and nothing was checked out.
#[test]
fn branch_checkout__a_double_click_right_after_a_change_of_tab_checks_the_branch_out() {
    run_isolated!(
        "branch_checkout__a_double_click_right_after_a_change_of_tab_checks_the_branch_out",
        |area| {
            let other = repository(area, "aaa");
            let repo = repository(area, "bbb");
            many_branches(&repo);
            let mut d = Driver::open(&repo);
            d.settle();
            d.app.open_repository(other.to_string_lossy().to_string());
            d.run_until("the other repository", |app| shows(app, "aaa"));
            d.settle();
            let tab = d
                .texts
                .iter()
                .find(|hit| hit.text.contains("bbb") && hit.center.y < 200.0)
                .map(|hit| hit.center)
                .expect("the tab");
            d.clock += 1.0;
            let first = d.clock;
            d.step(vec![Event::PointerMoved(tab)]);
            d.step(vec![press(tab, true)]);
            d.step(vec![press(tab, false)]);
            wait_at(&mut d, first + 0.06, "the repository of the tab", |app| {
                shows(app, "bbb")
            });
            let row = d
                .texts
                .iter()
                .find(|hit| hit.text == "b03")
                .map(|hit| hit.center)
                .expect("the branch's row");
            d.clock = first + 0.1;
            d.step(vec![Event::PointerMoved(row)]);
            for pressed in [true, false, true, false] {
                d.step(vec![press(row, pressed)]);
            }
            d.run_until("the checkout", |app| {
                (app.repo_state.as_ref()).is_some_and(|repo| repo.branch.as_deref() == Some("b03"))
            });
            assert_eq!(checked_out(&repo), "b03");
        }
    );
}

/// The row of the repository already shown only closes the view: the same repository, on its branches.
#[test]
fn repo_repositories_view__a_double_click_on_the_repository_shown_checks_out_nothing() {
    run_isolated!(
        "repo_repositories_view__a_double_click_on_the_repository_shown_checks_out_nothing",
        |area| {
            let mut d = Driver::open(&repository(area, "aaa"));
            d.settle();
            for n in 0..12 {
                let name = format!("r{n:02}");
                let other = repository(area, &name);
                many_branches(&other);
                d.app.open_repository(other.to_string_lossy().to_string());
                d.run_until("the other repository", |app| shows(app, &name));
                d.settle();
            }
            let repo = area.join("r08");
            d.app.open_repository(repo.to_string_lossy().to_string());
            d.run_until("r08", |app| shows(app, "r08"));
            let row = row_of_the_repository(&mut d, "r08");
            double_click_across(&mut d, row, "the view to close", |app| {
                !app.sidebar_state.show_repo_manager
            });
            assert!(branch_row_at(&d, row), "{:?}", d.visible_labels());
            assert_eq!(branch_after(&mut d, &repo), "main");
        }
    );
}

/// A repository whose commands are still looked at is not shown yet: the branches under the pointer are those of
/// the one before.
#[test]
fn repo_repositories_view__a_double_click_checks_out_nothing_in_the_repository_left() {
    run_isolated!(
        "repo_repositories_view__a_double_click_checks_out_nothing_in_the_repository_left",
        |area| {
            let repo = repository(area, "aaa");
            many_branches(&repo);
            let mut d = Driver::open(&repo);
            d.settle();
            for n in 0..12 {
                let other = repository(area, &format!("r{n:02}"));
                // A command of its own, to be asked about.
                git(&other, &["config", "core.fsmonitor", "/bin/true"]);
                d.app.config.list_opened_repo(&other.to_string_lossy());
            }
            let row = row_of_the_repository(&mut d, "r03");
            d.clock += 1.0;
            d.step(vec![Event::PointerMoved(row)]);
            d.step(vec![press(row, true)]);
            d.step(vec![press(row, false)]);
            // The answer held back, as on a slow disk.
            let look = d.app.trust_check.take();
            assert!(look.is_some(), "its commands are looked at");
            for _ in 0..4 {
                d.step(Vec::new());
            }
            assert!(d.app.repo_root.ends_with("aaa"));
            assert!(branch_row_at(&d, row), "{:?}", d.visible_labels());
            d.step(vec![press(row, true)]);
            d.step(vec![press(row, false)]);
            d.app.trust_check = look;
            assert_eq!(branch_after(&mut d, &repo), "main");
        }
    );
}

/// A section closed at the bottom of a sidebar scrolled to its end: the rows above come down.
#[test]
fn branch_checkout__a_double_click_that_moves_the_rows_checks_out_nothing() {
    run_isolated!(
        "branch_checkout__a_double_click_that_moves_the_rows_checks_out_nothing",
        |area| {
            let repo = repository(area, "aaa");
            many_branches(&repo);
            for n in 0..10 {
                git(&repo, &["tag", &format!("v{n:02}"), "main"]);
            }
            let mut d = Driver::open(&repo);
            d.app.sidebar_state.branches_open = true;
            d.app.sidebar_state.tags_open = true;
            d.settle();
            d.step(vec![Event::PointerMoved(pos2(100.0, 400.0))]);
            for _ in 0..200 {
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -50.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Modifiers::NONE,
                }]);
            }
            d.settle_until_still();
            let header = (d.widgets.iter())
                .find(|widget| widget.label == "TAGS section")
                .map(|widget| widget.center)
                .expect("the section's title");
            double_click_across(&mut d, header, "the rows", |_| true);
            assert_eq!(branch_after(&mut d, &repo), "main");
        }
    );
}

/// What is a double click still is: both clicks in one slow frame, the pointer back from outside the window, and
/// on a label whose list opens under the pointer between the two.
#[test]
fn branch_checkout__a_double_click_on_one_branch_checks_it_out() {
    run_isolated!(
        "branch_checkout__a_double_click_on_one_branch_checks_it_out",
        |area| {
            let repo = repository(area, "aaa");
            many_branches(&repo);
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "second"]);
            for name in ["topic", "topic2"] {
                git(&repo, &["branch", name]);
            }
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "third"]);
            let mut d = Driver::open(&repo);
            d.settle();
            let row_of = |d: &Driver, name: &str| {
                let sidebar = d.app.config.sidebar_width;
                (d.texts.iter())
                    .find(|hit| hit.text == name && hit.center.x < sidebar)
                    .map(|hit| hit.center)
                    .expect("the branch's row")
            };
            let clicks = |pos| [true, false, true, false].map(|pressed| press(pos, pressed));
            let row = row_of(&d, "b03");
            d.clock += 1.0;
            let mut frame = vec![Event::PointerMoved(row)];
            frame.extend(clicks(row));
            d.step(frame);
            assert_eq!(branch_after(&mut d, &repo), "b03", "in one frame");

            // Again so on one clicked before, and with the first release in a frame of its own.
            let row = row_of(&d, "b04");
            d.click(row);
            d.clock += 1.0;
            d.step(vec![Event::PointerMoved(row)]);
            d.step(clicks(row).to_vec());
            assert_eq!(branch_after(&mut d, &repo), "b04", "in one frame, again");
            let row = row_of(&d, "b06");
            d.clock += 1.0;
            d.step(vec![Event::PointerMoved(row)]);
            d.step(clicks(row)[..3].to_vec());
            d.step(vec![press(row, false)]);
            assert_eq!(branch_after(&mut d, &repo), "b06", "in two frames");

            let row = row_of(&d, "b05");
            d.clock += 1.0;
            d.step(vec![Event::PointerGone]);
            for click in clicks(row) {
                d.step(vec![click]);
            }
            assert_eq!(branch_after(&mut d, &repo), "b05", "from outside");

            d.settle();
            let label = d.target("Branch label topic").expect("the label");
            d.clock += 1.0;
            // The list of the labels opens under the pointer first: 50 ms, less than a hand takes.
            for _ in 0..3 {
                d.step(vec![Event::PointerMoved(label)]);
            }
            d.step(vec![press(label, true)]);
            for click in clicks(label).into_iter().skip(1) {
                for _ in 0..3 {
                    d.step(Vec::new());
                }
                d.step(vec![click]);
            }
            let on = branch_after(&mut d, &repo);
            assert!(on.starts_with("topic"), "on a label: {on}");
        }
    );
}
