//! Review 2026-11-16, adversarial pass: exploratory tests, removed after the review.

use super::*;
use crate::modals::command_palette::PaletteCommand;

/// Esc in *Search Code* closes the window; the diff open behind it must stay.
#[test]
fn flows_e_esc_in_search_code_keeps_the_diff_behind_it() {
    run_isolated!(
        "flows_e_esc_in_search_code_keeps_the_diff_behind_it",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("b.txt");
            d.run_until("the diff of b.txt", |app| {
                app.inspector_state.selected_file.is_some()
                    && app.inspector_state.diff_content.is_some()
            });
            d.app.execute_palette_command(PaletteCommand::SearchCode);
            d.settle_until_still();
            assert!(
                d.window("Search Code").is_some(),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle_until_still();
            assert!(d.app.code_search.is_none(), "Esc closes the window");
            assert!(
                d.app.inspector_state.selected_file.is_some(),
                "the diff behind the window was closed by the same Esc"
            );
        }
    );
}

/// Esc in *Range-Diff* closes the window; the graph search open behind it must stay.
#[test]
fn flows_e_esc_in_range_diff_keeps_the_graph_search_behind_it() {
    run_isolated!(
        "flows_e_esc_in_range_diff_keeps_the_graph_search_behind_it",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.key(Key::F, Modifiers::CTRL);
            d.settle();
            assert!(d.app.graph_search_open);
            d.app
                .execute_palette_command(PaletteCommand::RangeDiffPrevious);
            d.settle_until_still();
            assert!(d.window("Range-Diff").is_some(), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle_until_still();
            assert!(d.app.range_diff.is_none(), "Esc closes the window");
            assert!(
                d.app.graph_search_open,
                "the graph search behind the window was closed by the same Esc"
            );
        }
    );
}

fn wheel_down(d: &mut Driver, over: Pos2, times: usize) {
    d.step(vec![Event::PointerMoved(over)]);
    for _ in 0..times {
        d.step(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -400.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]);
    }
    d.settle_until_still();
}

/// Two versions of a branch whose two commits both changed, each with an interdiff of ~180
/// lines: `old` and `new` since `main`.
fn two_changed_pairs(repo: &Path) {
    let lines = |prefix: &str, every_tenth: Option<&str>| -> String {
        (1..=200)
            .map(|i| match every_tenth {
                Some(other) if i % 10 == 1 => format!("{other} {i}\n"),
                _ => format!("{prefix} {i}\n"),
            })
            .collect()
    };
    git(repo, &["checkout", "-qb", "old"]);
    fs::write(repo.join("f.txt"), lines("a", None)).unwrap();
    git(repo, &["add", "f.txt"]);
    git(repo, &["commit", "-qm", "first change"]);
    fs::write(repo.join("g.txt"), lines("g", None)).unwrap();
    git(repo, &["add", "g.txt"]);
    git(repo, &["commit", "-qm", "second change"]);
    git(repo, &["checkout", "-q", "main"]);
    git(repo, &["checkout", "-qb", "new"]);
    fs::write(repo.join("f.txt"), lines("a", Some("B"))).unwrap();
    git(repo, &["add", "f.txt"]);
    git(repo, &["commit", "-qm", "first change"]);
    fs::write(repo.join("g.txt"), lines("g", Some("H"))).unwrap();
    git(repo, &["add", "g.txt"]);
    git(repo, &["commit", "-qm", "second change"]);
}

/// Picking another pair in *Range-Diff* shows its interdiff from the top, not from where the
/// previous pair's interdiff was scrolled to.
#[test]
fn flows_e_range_diff_another_pair_starts_at_the_top_of_its_interdiff() {
    run_isolated!(
        "flows_e_range_diff_another_pair_starts_at_the_top_of_its_interdiff",
        |area| {
            let repo = fixture_repo(area);
            two_changed_pairs(&repo);
            let mut d = Driver::open(&repo);
            d.app
                .open_range_diff("old".into(), "new".into(), "main".into());
            d.run_until("the comparison", |app| {
                app.range_diff
                    .as_ref()
                    .is_some_and(|r| matches!(r.window.pairs, Some(Ok(_))))
            });
            d.settle_until_still();
            let pairs = match &d.app.range_diff.as_ref().unwrap().window.pairs {
                Some(Ok(pairs)) => pairs.clone(),
                other => panic!("{other:?}"),
            };
            assert_eq!(pairs.len(), 2, "{pairs:?}");
            assert!(
                pairs
                    .iter()
                    .all(|p| p.kind == ctrlgit_core::ops::RangeDiffKind::Changed),
                "{pairs:?}"
            );
            assert_eq!(d.app.range_diff.as_ref().unwrap().window.selected, Some(0));
            let (rect, _) = d.window("Range-Diff").expect("the window");
            // A line only the second pair's interdiff has, near its top.
            let g_line = pairs[1]
                .interdiff
                .lines()
                .find(|l| l.contains("g.txt"))
                .map(|l| crate::theme::expand_tabs(l).into_owned())
                .expect("a line naming g.txt");
            let f_line = pairs[0]
                .interdiff
                .lines()
                .find(|l| l.contains("f.txt"))
                .map(|l| crate::theme::expand_tabs(l).into_owned())
                .expect("a line naming f.txt");
            assert!(d.has(&f_line), "the first pair's interdiff starts at its top: {:?}", d.visible_labels());
            // Scroll the interdiff of the first pair down.
            wheel_down(&mut d, pos2(rect.right() - 120.0, rect.center().y + 80.0), 12);
            assert!(!d.has(&f_line), "scrolled: its top is out of view: {:?}", d.visible_labels());
            // Pick the second pair.
            d.click_label(&format!("Changed: {}", pairs[1].subject));
            d.settle_until_still();
            assert_eq!(d.app.range_diff.as_ref().unwrap().window.selected, Some(1));
            assert!(
                d.has(&g_line),
                "the interdiff of the pair just picked is shown from its top; visible: {:?}",
                d.visible_labels()
            );
        }
    );
}

/// A new search in *Search Code* lists its lines from the first one, which is selected and
/// previewed, not from where the previous list was scrolled to.
#[test]
fn flows_e_search_code_a_new_search_lists_from_its_first_line() {
    run_isolated!(
        "flows_e_search_code_a_new_search_lists_from_its_first_line",
        |area| {
            let repo = fixture_repo(area);
            let text: String = (1..=300).map(|i| format!("alpha {i}\n")).collect();
            fs::write(repo.join("many.txt"), text).unwrap();
            git(&repo, &["add", "many.txt"]);
            git(&repo, &["commit", "-qm", "many lines"]);
            let mut d = Driver::open(&repo);
            d.app.execute_palette_command(PaletteCommand::SearchCode);
            d.settle_until_still();
            let (rect, _) = d.window("Search Code").expect("the window");
            d.type_text("alpha");
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the first search", |app| {
                app.code_search
                    .as_ref()
                    .is_some_and(|s| !s.modal.searching && s.modal.hits.len() == 300)
            });
            d.settle_until_still();
            assert!(d.has("many.txt:1"), "{:?}", d.visible_labels());
            // Scroll the list down.
            wheel_down(&mut d, pos2(rect.left() + 120.0, rect.center().y + 80.0), 12);
            assert!(!d.has("many.txt:1"), "scrolled: {:?}", d.visible_labels());
            // Another search: the field has the keyboard again (M25), so typing goes in it.
            d.app.code_search.as_mut().unwrap().modal.query = "alpha 2".into();
            d.settle();
            assert!(d.app.repaint.memory(|m| m.focused().is_some()), "the field has the keyboard");
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the second search", |app| {
                app.code_search
                    .as_ref()
                    .is_some_and(|s| !s.modal.searching && s.modal.hits.len() == 111)
            });
            d.settle_until_still();
            let modal = &d.app.code_search.as_ref().unwrap().modal;
            assert_eq!(modal.selected, Some(0), "the first line is selected");
            assert!(
                d.has("many.txt:2"),
                "the first line found, selected and previewed, is in view; visible: {:?}",
                d.visible_labels()
            );
        }
    );
}

/// *Preview Conflicts…* reads the merge and the rebase on a thread; its answer must not take
/// the place of a dialog opened meanwhile, with what was typed in it.
#[test]
fn flows_e_conflict_preview_answer_does_not_replace_an_open_dialog() {
    run_isolated!(
        "flows_e_conflict_preview_answer_does_not_replace_an_open_dialog",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "feature", "HEAD~1"]);
            let mut d = Driver::open(&repo);
            d.run_until("git to be checked", |app| {
                app.git_check.installation.is_some()
            });
            assert!(
                d.app.conflict_preview_unavailable().is_none(),
                "{:?}",
                d.app.conflict_preview_unavailable()
            );
            d.app.open_conflict_preview("feature".into());
            assert!(d.app.prompt_modal.is_none());
            // Before the answer comes: another dialog, with a name typed in it.
            d.app.prompt_modal = Some(PromptModal::CreateBranch {
                at: "HEAD".to_string(),
                name: "typed-name".to_string(),
            });
            d.run_until("the preview to be read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                matches!(&d.app.prompt_modal, Some(PromptModal::CreateBranch { name, .. }) if name == "typed-name"),
                "the dialog open was replaced by the preview's answer: {:?}",
                d.app.prompt_modal.as_ref().map(|m| format!("{m:?}").chars().take(80).collect::<String>())
            );
        }
    );
}
