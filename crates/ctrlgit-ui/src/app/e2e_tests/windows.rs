//! Every dialog survives its own controls: opened from the palette, each combo box and
//! checkbox is used in turn, and the dialog must still be whole after each one
//! (`Driver::exercise_window`). The class of bug it is for: a call that closes the wrong
//! container, which folded the Create Pull Request window down to its title bar.

use super::*;
use crate::modals::command_palette::PaletteCommand;

/// Opens the dialog of `command`, uses its controls, closes it. Returns the dialog's title and
/// how many controls it used, or `None` when the command opened no dialog here.
fn exercise_dialog(d: &mut Driver, command: PaletteCommand) -> Option<(String, usize)> {
    d.app.execute_palette_command(command);
    d.settle_until_still();
    let title = d.dialog_title()?;
    let used = d.exercise_window(&title, &[]);
    d.key(Key::Escape, Modifiers::NONE);
    d.settle();
    // A dialog that keeps Escape for its own list (an open combo box) is closed for it.
    d.app.prompt_modal = None;
    d.app.clone_repo_modal.close();
    d.app.large_repo.sparse_window = None;
    d.settle();
    Some((title, used))
}

#[test]
fn e2e_every_dialog_stays_whole_while_its_controls_are_used() {
    run_isolated!(
        "e2e_every_dialog_stays_whole_while_its_controls_are_used",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            git(&me, &["checkout", "-q", "-b", "feature"]);
            fs::write(me.join("f.txt"), "f\n").unwrap();
            git(&me, &["add", "f.txt"]);
            git(&me, &["commit", "-qm", "feature"]);
            git(&me, &["push", "-q", "-u", "origin", "feature"]);
            fs::write(me.join("a.txt"), "changed\n").unwrap();
            let mut d = Driver::open(&me);
            d.run_until("the health of the repository", |app| {
                app.repo_health().is_some()
            });
            let mut seen = Vec::new();
            for command in [
                PaletteCommand::CreateBranch,
                PaletteCommand::CreateTag,
                PaletteCommand::StashSave,
                PaletteCommand::PushTo,
                PaletteCommand::PullFrom,
                PaletteCommand::AddWorktree,
                PaletteCommand::AddRemote,
                PaletteCommand::AddSubmodule,
                PaletteCommand::ExportArchive,
                PaletteCommand::ExportWorkingPatch,
                PaletteCommand::RenameCurrentBranch,
                PaletteCommand::CleanUpBranches,
                PaletteCommand::ChooseSparseFolders,
                PaletteCommand::CloneRepo,
                PaletteCommand::InitRepo,
            ] {
                if let Some(found) = exercise_dialog(&mut d, command) {
                    seen.push(found);
                }
            }
            let used: usize = seen.iter().map(|(_, n)| n).sum();
            assert!(
                seen.len() >= 8 && used >= 10,
                "too few dialogs or controls were used, the test checks little: {seen:?}"
            );
        }
    );
}

/// Review 2026-11-18, M28: *Create Pull Request* at a high zoom in a small window went past the
/// bottom of the screen, its buttons with it, and `exercise_window` didn't see it: it checked
/// that a window stays whole, not that it stays on the screen. A dialog past an edge now fails
/// it; one inside passes.
#[test]
fn e2e_a_dialog_past_an_edge_of_the_screen_fails_the_window_check() {
    run_isolated!(
        "e2e_a_dialog_past_an_edge_of_the_screen_fails_the_window_check",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let screen = d.ctx.content_rect();
            let dialog = |rect: Rect| Widget {
                label: "Fake Dialog".to_string(),
                role: Role::Window,
                center: rect.center(),
                rect,
                toggled: None,
                disabled: false,
            };
            let inside =
                Rect::from_min_size(screen.center() - vec2(200.0, 150.0), vec2(400.0, 300.0));
            d.widgets.push(dialog(inside));
            d.assert_window_on_screen("Fake Dialog", "inside");
            d.widgets.pop();

            for (edge, rect) in [
                ("bottom", inside.translate(vec2(0.0, screen.height() / 2.0))),
                ("right", inside.translate(vec2(screen.width() / 2.0, 0.0))),
                ("top", inside.translate(vec2(0.0, -screen.height() / 2.0))),
                ("left", inside.translate(vec2(-screen.width() / 2.0, 0.0))),
            ] {
                d.widgets.push(dialog(rect));
                let check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    d.assert_window_on_screen("Fake Dialog", "moved")
                }));
                let message = check
                    .expect_err(edge)
                    .downcast::<String>()
                    .map(|message| *message)
                    .unwrap_or_default();
                assert!(
                    message.contains(&format!("past the {edge} edge")),
                    "{message}"
                );
                d.widgets.pop();
            }
        }
    );
}
