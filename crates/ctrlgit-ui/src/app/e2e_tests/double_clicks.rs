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
