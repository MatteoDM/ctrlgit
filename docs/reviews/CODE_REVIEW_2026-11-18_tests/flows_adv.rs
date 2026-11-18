//! Review 2026-11-18, adversarial pass (`adv`): what the other thirteen reviewers did not report.

use super::*;

/// The fixture with two more tracked files at the root, `m.txt` and `z.txt`, both edited and
/// not staged.
fn three_changes_repo(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    fs::write(repo.join("m.txt"), "m\n").unwrap();
    fs::write(repo.join("z.txt"), "z\n").unwrap();
    git(&repo, &["add", "m.txt", "z.txt"]);
    git(&repo, &["commit", "-qm", "m and z"]);
    fs::write(repo.join("m.txt"), "m edited\n").unwrap();
    fs::write(repo.join("z.txt"), "z edited\n").unwrap();
    repo
}

fn unstaged_paths(app: &CtrlGitApp) -> Vec<String> {
    app.repo_state
        .as_ref()
        .map(|r| r.working.unstaged.iter().map(|f| f.path.clone()).collect())
        .unwrap_or_default()
}

fn staged_paths(app: &CtrlGitApp) -> Vec<String> {
    app.repo_state
        .as_ref()
        .map(|r| r.working.staged.iter().map(|f| f.path.clone()).collect())
        .unwrap_or_default()
}

/// Opens the menu of `z.txt` in the unstaged list, then a file that sorts before it is edited
/// by another program and the app reads the new status.
fn menu_on_z_then_a_changes(d: &mut Driver, repo: &Path) {
    d.click_label("Changes");
    d.run_until("three unstaged files", |app| unstaged_paths(app).len() == 3);
    d.settle_until_still();
    d.context_click_label("z.txt");
    assert!(d.has("Stage File"), "{:?}", d.visible_labels());
    fs::write(repo.join("a.txt"), "edited by another program\n").unwrap();
    d.app.refresh_state();
    d.run_until("a.txt listed", |app| unstaged_paths(app).len() == 4);
    d.settle_until_still();
}

// ADV1: the open menu of a changed file belongs to the row's position: after a status refresh
// adds a file above, its entries act on another file.
#[test]
fn adv_a_changed_file_menu_stages_its_file_when_the_list_changes_under_it() {
    run_isolated!(
        "adv_a_changed_file_menu_stages_its_file_when_the_list_changes_under_it",
        |area| {
            let repo = three_changes_repo(area);
            let mut d = Driver::open(&repo);
            menu_on_z_then_a_changes(&mut d, &repo);
            if !d.has("Stage File") {
                eprintln!("the menu closed when the list changed");
                return;
            }
            d.click_label("Stage File");
            d.run_until("a staged file", |app| !staged_paths(app).is_empty());
            assert_eq!(
                staged_paths(&d.app),
                vec!["z.txt".to_string()],
                "the menu opened on z.txt staged another file"
            );
        }
    );
}

// ADV1, the destructive entry: Discard Changes… from the menu opened on z.txt.
#[test]
fn adv_a_changed_file_menu_discards_its_file_when_the_list_changes_under_it() {
    run_isolated!(
        "adv_a_changed_file_menu_discards_its_file_when_the_list_changes_under_it",
        |area| {
            let repo = three_changes_repo(area);
            let mut d = Driver::open(&repo);
            menu_on_z_then_a_changes(&mut d, &repo);
            if !d.has("Discard Changes...") {
                eprintln!("the menu closed when the list changed");
                return;
            }
            d.click_label("Discard Changes...");
            d.settle();
            let asked: Vec<String> = d
                .texts
                .iter()
                .filter(|t| t.text.contains(".txt"))
                .map(|t| t.text.clone())
                .collect();
            eprintln!("the question: {asked:?}");
            d.click_label("Discard changes");
            d.run_until("a file restored", |app| unstaged_paths(app).len() == 3);
            assert_eq!(
                fs::read_to_string(repo.join("m.txt")).unwrap(),
                "m edited\n",
                "the menu opened on z.txt discarded the edit of m.txt"
            );
            assert_eq!(fs::read_to_string(repo.join("z.txt")).unwrap(), "z\n");
        }
    );
}

const CTRL: Modifiers = Modifiers {
    alt: false,
    ctrl: true,
    shift: false,
    mac_cmd: false,
    command: true,
};

fn wheel(d: &mut Driver, at: Pos2, dy: f32) {
    d.step(vec![
        Event::PointerMoved(at),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, dy),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        },
    ]);
    for _ in 0..30 {
        d.step(Vec::new());
    }
}

/// The fixture with `n` more tracked files at the root, `f00.txt`…, all edited.
fn many_changes_repo(area: &Path, n: usize) -> PathBuf {
    let repo = fixture_repo(area);
    for i in 0..n {
        fs::write(repo.join(format!("f{i:02}.txt")), "x\n").unwrap();
    }
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "many"]);
    for i in 0..n {
        fs::write(repo.join(format!("f{i:02}.txt")), "edited\n").unwrap();
    }
    repo
}

/// The file the open menu of a changed file names (its *Filter Graph by '…'* entry).
fn menu_file(d: &Driver) -> Option<String> {
    d.texts
        .iter()
        .chain(std::iter::empty())
        .map(|t| t.text.as_str())
        .chain(d.widgets.iter().map(|w| w.label.as_str()))
        .find_map(|t| t.strip_prefix("Filter Graph by '"))
        .map(|t| t.trim_end_matches('\'').to_string())
}

// Held (passes): the list scrolled with the wheel while a file's menu is open.
#[test]
fn adv_a_changed_file_menu_stays_on_its_file_when_the_list_scrolls() {
    run_isolated!(
        "adv_a_changed_file_menu_stays_on_its_file_when_the_list_scrolls",
        |area| {
            let repo = many_changes_repo(area, 80);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.settle_until_still();
            d.run_until("the unstaged files", |app| unstaged_paths(app).len() >= 80);
            d.settle_until_still();
            let mut wrong = Vec::new();
            let mut seen = Vec::new();
            let row = d.text_center("f10.txt").expect("f10.txt in view");
            for dy in [-22.0_f32, -44.0, -66.0, -88.0, -110.0, -132.0, -198.0] {
                d.click_with(row, PointerButton::Secondary);
                assert_eq!(menu_file(&d).as_deref(), Some("f10.txt"), "{:?}", d.visible_labels());
                // The pointer on the list, two rows above the menu's corner, and the wheel turned.
                let at = pos2(row.x - 20.0, row.y - 40.0);
                wheel(&mut d, at, dy);
                let now = menu_file(&d);
                let moved = d.text_center("f10.txt").map(|p| p.y - row.y);
                seen.push(format!("wheel {dy}: menu names {now:?}, f10.txt moved by {moved:?}"));
                if let Some(file) = now
                    && file != "f10.txt"
                {
                    wrong.push((dy, file));
                }
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
                wheel(&mut d, at, 10_000.0);
                d.settle_until_still();
            }
            assert!(
                wrong.is_empty(),
                "the menu opened on f10.txt became another file's after the wheel: {wrong:?}"
            );
            // ADV_SHOW=1 prints what each wheel step did (a passing child prints nothing).
            assert!(std::env::var_os("ADV_SHOW").is_none(), "{seen:#?}");
        }
    );
}

// ADV2: the commit message box keeps its undo history from one repository to the next.
#[test]
fn adv_undo_in_the_commit_message_stays_in_its_repository() {
    run_isolated!(
        "adv_undo_in_the_commit_message_stays_in_its_repository",
        |area| {
            let repo = fixture_repo(area);
            let other_area = area.join("b");
            fs::create_dir_all(&other_area).unwrap();
            let other = fixture_repo(&other_area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.settle();
            d.app.inspector_state.focus_message = true;
            d.settle();
            d.type_text("Secret message of repository A");
            for _ in 0..150 {
                d.step(Vec::new());
            }
            assert_eq!(
                d.app.inspector_state.commit_message,
                "Secret message of repository A"
            );
            d.app.open_repository(other.display().to_string());
            let wanted = other.display().to_string();
            d.run_until("the other repository", move |app| {
                app.repo_root == wanted
                    && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            d.settle_until_still();
            if !d.app.selected_hashes.contains("WORKTREE") {
                d.click_label("Changes");
                d.settle();
            }
            assert_eq!(d.app.inspector_state.commit_message, "");
            d.app.inspector_state.focus_message = true;
            d.settle();
            d.type_text("B");
            d.settle();
            assert_eq!(d.app.inspector_state.commit_message, "B");
            d.key(Key::Z, CTRL);
            d.settle();
            let after_one = d.app.inspector_state.commit_message.clone();
            d.key(Key::Z, CTRL);
            d.settle();
            let after_two = d.app.inspector_state.commit_message.clone();
            eprintln!("after one undo: {after_one:?}; after two: {after_two:?}");
            assert!(
                !after_one.contains("repository A") && !after_two.contains("repository A"),
                "Ctrl+Z in repository B's message brought back repository A's: {after_one:?}, {after_two:?}"
            );
        }
    );
}

// ADV3: Esc with a dialog open over Settings closes Settings and leaves the dialog open.
#[test]
fn adv_esc_in_a_dialog_over_settings_leaves_settings_open() {
    run_isolated!(
        "adv_esc_in_a_dialog_over_settings_leaves_settings_open",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.key(Key::Comma, CTRL);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Settings);
            // The palette, as from any tab: Ctrl+Shift+P, "create branch", Enter.
            d.key(
                Key::P,
                Modifiers {
                    shift: true,
                    ..CTRL
                },
            );
            assert!(d.app.command_palette.is_open, "the palette opens in Settings");
            d.type_text("create branch");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "the dialog opens over Settings");
            d.type_text("typed");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            eprintln!(
                "after Esc: dialog open {}, tab {:?}",
                d.app.prompt_modal.is_some(),
                d.app.active_tab
            );
            assert!(d.app.prompt_modal.is_none(), "Esc closes the dialog");
            assert_eq!(
                d.app.active_tab,
                AppTab::Settings,
                "Esc in the dialog left Settings open behind it"
            );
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
    let output = d.ctx.run_ui(input, |ui| {
        eframe::App::logic(app, ui.ctx(), frame);
        eframe::App::ui(app, ui, frame);
    });
    let mut zooms = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, needle, &mut zooms);
    }
    (zooms, output.pixels_per_point)
}

// ADV4: the preview keeps its laid-out text across a zoom step when its column is at its
// widest (a wide window): the text is drawn from glyphs of the old zoom.
#[test]
fn adv_the_preview_lays_its_text_out_again_at_the_new_zoom() {
    run_isolated!(
        "adv_the_preview_lays_its_text_out_again_at_the_new_zoom",
        |area| {
            let repo = fixture_repo(area);
            let text: String = (0..12)
                .map(|i| format!("Paragraph number {i} of the document.\n\n"))
                .collect();
            fs::write(repo.join("README.md"), format!("# Title\n\n{text}")).unwrap();
            let mut d = Driver::open(&repo);
            d.viewport = vec2(2400.0, 1200.0);
            d.settle();
            d.app.open_markdown_preview("README.md".into(), None);
            d.settle_until_still();
            let (before, zoom_before) = galley_zooms(&mut d, "Paragraph number");
            assert!(!before.is_empty(), "the preview shows: {:?}", d.visible_labels());
            assert!(before.iter().all(|z| *z == zoom_before), "{before:?} at {zoom_before}");

            d.key(Key::Equals, CTRL);
            d.settle_until_still();
            let (after, zoom_after) = galley_zooms(&mut d, "Paragraph number");
            eprintln!("zoom {zoom_before} -> {zoom_after}; texts laid out at {after:?}");
            assert_ne!(zoom_before, zoom_after, "Ctrl+= zooms in");
            assert!(!after.is_empty());
            assert!(
                after.iter().all(|z| *z == zoom_after),
                "after the zoom step to {zoom_after} the preview draws text laid out at {after:?}"
            );
        }
    );
}

// ADV5: M38 of the previous review was closed for three dialogs (`offer_modal`); the reword
// dialog, opened by the answer of a background read, still replaces the dialog opened meanwhile.
#[test]
fn adv_the_reword_dialog_waits_for_the_dialog_opened_meanwhile() {
    run_isolated!(
        "adv_the_reword_dialog_waits_for_the_dialog_opened_meanwhile",
        |area| {
            let repo = fixture_repo(area);
            let head = head_hash(&repo);
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            // *Edit commit message…* reads the message on a thread; before the answer is taken
            // (a second where starting git is slow) another dialog opens and is typed in.
            d.app.open_reword_prompt(head);
            d.app
                .execute_palette_command(crate::modals::PaletteCommand::CreateBranch);
            d.type_text("my-branch");
            d.settle();
            let title = d.dialog_title();
            eprintln!("the dialog on screen: {title:?}");
            assert!(
                matches!(
                    &d.app.prompt_modal,
                    Some(PromptModal::CreateBranch { name, .. }) if name == "my-branch"
                ),
                "the Create Branch dialog and its text were replaced by {title:?}"
            );
        }
    );
}
