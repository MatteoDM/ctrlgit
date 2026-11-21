//! What every dialog does the same way: it keeps the pointer and the keys to itself, its safe
//! answer has the keyboard, Enter submits only from a field, and a name git would refuse is
//! said while it is typed.

use super::*;

fn branches(repo: &Path) -> Vec<String> {
    git_stdout(repo, &["branch", "--format=%(refname:short)"])
        .lines()
        .map(str::to_string)
        .collect()
}

/// While a dialog asks, the window behind it does not answer: a click on the toolbar's Stash
/// used to stash the working tree under an open "Create Branch".
#[test]
fn e2e_nothing_behind_a_dialog_answers_a_click() {
    run_isolated!("e2e_nothing_behind_a_dialog_answers_a_click", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let stash = d.target("Stash").expect("the toolbar's Stash button");

        d.click_label("Branch");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::CreateBranch { .. })
        ));
        d.click(stash);
        d.settle();
        assert!(
            d.app.prompt_modal.is_some(),
            "a click outside the dialog leaves it open"
        );
        assert_eq!(
            git_stdout(&repo, &["stash", "list"]).trim(),
            "",
            "the Stash button behind the dialog did not run"
        );
        assert_eq!(
            fs::read_to_string(repo.join("dir/b.txt")).expect("read dir/b.txt"),
            "bee changed\n"
        );

        // Once the dialog is gone the button answers again.
        d.key(Key::Escape, Modifiers::NONE);
        assert!(d.app.prompt_modal.is_none());
        d.click_label("Stash");
        d.run_until("the working tree to be stashed", |app| {
            app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
        });
    });
}

/// Enter belongs to what has the keyboard: on the Cancel button reached with Tab it cancels.
/// It used to create the branch as well, behind the button.
#[test]
fn e2e_enter_on_a_dialogs_cancel_button_cancels() {
    run_isolated!("e2e_enter_on_a_dialogs_cancel_button_cancels", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);

        d.click_label("Branch");
        d.type_text("from-the-keyboard");
        d.key(Key::Tab, Modifiers::NONE);
        d.key(Key::Enter, Modifiers::NONE);
        d.settle();
        assert!(d.app.prompt_modal.is_none(), "Enter on Cancel closes");
        assert_eq!(branches(&repo), ["main"], "and creates nothing");

        // From the field itself Enter still creates the branch.
        d.click_label("Branch");
        d.type_text("from-the-field");
        d.key(Key::Enter, Modifiers::NONE);
        d.run_until("the branch to be created", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.branch.as_deref() == Some("from-the-field"))
        });
    });
}

/// A name git would refuse is said under the field while the text is still there to fix, and
/// neither Enter nor the button sends it. It used to close the dialog, fail in the status bar
/// and lose what was typed.
#[test]
fn e2e_a_branch_name_git_would_refuse_is_said_while_typing() {
    run_isolated!(
        "e2e_a_branch_name_git_would_refuse_is_said_while_typing",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.click_label("Branch");
            d.type_text("my feature");
            assert!(
                d.has("A name can't contain spaces: use \"-\" or \"_\""),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(
                matches!(
                    &d.app.prompt_modal,
                    Some(PromptModal::CreateBranch { name, .. }) if name == "my feature"
                ),
                "the dialog stays open with the name as typed"
            );
            assert_eq!(branches(&repo), ["main"]);

            // Fixed in place: the refused Enter left the keyboard in the field.
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("my-feature");
            assert!(
                matches!(
                    &d.app.prompt_modal,
                    Some(PromptModal::CreateBranch { name, .. }) if name == "my-feature"
                ),
                "the field still has the keyboard"
            );
            assert!(!d.has("A name can't contain spaces: use \"-\" or \"_\""));
            d.click_label("Create & Checkout");
            d.run_until("the branch to be created", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branch.as_deref() == Some("my-feature"))
            });
        }
    );
}

/// A confirmation opens with its safe answer holding the keyboard: Enter keeps the work.
#[test]
fn e2e_enter_on_a_confirmation_gives_the_safe_answer() {
    run_isolated!(
        "e2e_enter_on_a_confirmation_gives_the_safe_answer",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");

            d.click_label("Discard");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::DiscardUnstaged(_)
                })
            ));
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "Enter answers Cancel");
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read dir/b.txt"),
                "bee changed\n",
                "the change is kept"
            );

            // Confirming still discards.
            d.click_label("Discard");
            d.click_label("Discard unstaged changes");
            d.run_until("the change to be discarded", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read dir/b.txt"),
                "bee\n"
            );
        }
    );
}

/// Renaming starts from the name there is, selected: typing replaces it, and the unchanged
/// name can't be sent.
#[test]
fn e2e_renaming_a_branch_starts_from_its_name() {
    run_isolated!("e2e_renaming_a_branch_starts_from_its_name", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["branch", "topic"]);
        let mut d = Driver::open(&repo);

        d.context_click_label("Local branch topic");
        d.click_label("\u{E3B4} Rename Branch...");
        assert!(
            matches!(
                &d.app.prompt_modal,
                Some(PromptModal::RenameBranch { old, new }) if old == "topic" && new == "topic"
            ),
            "the field holds the old name"
        );
        // Unchanged, there is nothing to rename to.
        d.key(Key::Enter, Modifiers::NONE);
        d.settle();
        assert!(d.app.prompt_modal.is_some());

        d.type_text("renamed");
        assert!(
            matches!(
                &d.app.prompt_modal,
                Some(PromptModal::RenameBranch { new, .. }) if new == "renamed"
            ),
            "typing replaces the selected name: {:?}",
            d.app.prompt_modal.as_ref().map(|modal| match modal {
                PromptModal::RenameBranch { new, .. } => new.clone(),
                _ => "another dialog".to_string(),
            })
        );
        d.key(Key::Enter, Modifiers::NONE);
        d.run_until("the branch to be renamed", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.branches.iter().any(|b| b.name == "renamed"))
        });
        assert_eq!(branches(&repo), ["main", "renamed"]);
    });
}

/// A name the repository already has is said in the dialog, not by git after it closed.
#[test]
fn e2e_a_branch_name_already_taken_is_said_in_the_dialog() {
    run_isolated!(
        "e2e_a_branch_name_already_taken_is_said_in_the_dialog",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "topic"]);
            git(&repo, &["tag", "v1"]);
            let mut d = Driver::open(&repo);

            d.click_label("Branch");
            d.type_text("topic");
            assert!(
                d.has("A branch named 'topic' already exists"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "the dialog stays open");
            // A tag's name is free for a branch.
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("v1");
            assert!(!d.has("A branch named 'v1' already exists"));
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the branch to be created", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branch.as_deref() == Some("v1"))
            });
        }
    );
}

/// `topic/x` next to a branch `topic` (or `topic` next to `topic/x`) is said in the dialog,
/// as git would refuse it ("cannot lock ref"), and the dialog stays open.
#[test]
fn e2e_a_branch_name_clashing_with_a_folder_of_branches_is_said_in_the_dialog() {
    run_isolated!(
        "e2e_a_branch_name_clashing_with_a_folder_of_branches_is_said_in_the_dialog",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "topic"]);
            git(&repo, &["branch", "fix/ui"]);
            let mut d = Driver::open(&repo);

            d.click_label("Branch");
            d.type_text("topic/x");
            assert!(
                d.has("A branch named 'topic' exists: git can't also have 'topic/x' below it. Rename or delete 'topic' first"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "the dialog stays open");

            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("fix");
            assert!(d.has(
                "'fix' is a folder of branches ('fix/ui'): git can't also have a branch named 'fix'"
            ));
            assert_eq!(d.layout_problems(), Vec::<String>::new());
        },
    );
}

/// Review 2026-11-18, M37: `Esc` in a dialog opened over Settings (from the palette) closes the
/// dialog, not Settings behind it.
#[test]
fn adv_esc_in_a_dialog_over_settings_leaves_settings_open() {
    run_isolated!(
        "adv_esc_in_a_dialog_over_settings_leaves_settings_open",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let ctrl = Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            };
            d.key(Key::Comma, ctrl);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Settings);
            d.key(
                Key::P,
                Modifiers {
                    shift: true,
                    ..ctrl
                },
            );
            assert!(
                d.app.command_palette.is_open,
                "the palette opens in Settings"
            );
            d.type_text("create branch");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(
                d.app.prompt_modal.is_some(),
                "the dialog opens over Settings"
            );
            d.type_text("typed");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "Esc closes the dialog");
            assert_eq!(
                d.app.active_tab,
                AppTab::Settings,
                "Esc in the dialog left Settings open behind it"
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(
                d.app.active_tab,
                AppTab::Graph,
                "a second Esc leaves Settings"
            );
        }
    );
}

/// Review 2026-11-18, B24: *Edit Commit Message…* reads the message on a thread; a dialog
/// opened before the answer arrives stays with what was typed in it, and the reword dialog comes
/// once that one is closed.
#[test]
fn adv_the_reword_dialog_waits_for_the_dialog_opened_meanwhile() {
    run_isolated!(
        "adv_the_reword_dialog_waits_for_the_dialog_opened_meanwhile",
        |area| {
            let repo = fixture_repo(area);
            let head = head_hash(&repo);
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            d.app.open_reword_prompt(head.clone());
            d.app
                .execute_palette_command(crate::modals::PaletteCommand::CreateBranch);
            d.settle();
            d.type_text("my-branch");
            d.run_until("the commit message to be read", |app| {
                app.reads_pending == 0
            });
            d.settle();
            assert!(
                matches!(
                    &d.app.prompt_modal,
                    Some(PromptModal::CreateBranch { name, .. }) if name == "my-branch"
                ),
                "the Create Branch dialog and its text were replaced by {:?}",
                d.app.prompt_modal
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.run_until("the reword dialog to come next", |app| {
                matches!(&app.prompt_modal, Some(PromptModal::RewordCommit { hash, .. }) if *hash == head)
            });
        }
    );
}

/// Review 2026-11-18, B24, the guardrail: whatever a background read's answer opens, and however
/// it opens it, waits behind the dialog on screen; two such answers come one after the other.
#[test]
fn e2e_every_background_answer_waits_for_the_dialog_on_screen() {
    run_isolated!(
        "e2e_every_background_answer_waits_for_the_dialog_on_screen",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            d.app
                .execute_palette_command(crate::modals::PaletteCommand::CreateBranch);
            d.settle();
            d.type_text("kept");
            // One answer opens its dialog by hand, the other through a function that does.
            d.app.read_then(
                "first",
                |_| (),
                |app, ()| app.prompt_modal = Some(PromptModal::LfsLocks { locks: Vec::new() }),
            );
            d.app.read_then(
                "second",
                |_| (),
                |app, ()| app.request_destructive(DestructiveAction::ClearStashes),
            );
            d.run_until("both answers", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                matches!(&d.app.prompt_modal, Some(PromptModal::CreateBranch { name, .. }) if name == "kept"),
                "the dialog on screen was replaced by {:?}",
                d.dialog_title()
            );
            assert_eq!(d.app.pending_modal.len(), 2, "both wait, neither is lost");
            // The two reads run on threads of their own, so either answer can come first: they
            // open in the order they came (seen under load: the second's first, one run in six).
            let lfs_locks = |modal: &PromptModal| matches!(modal, PromptModal::LfsLocks { .. });
            let clear_stashes =
                |modal: &PromptModal| matches!(modal, PromptModal::DestructiveConfirm { .. });
            let order: Vec<fn(&PromptModal) -> bool> =
                if d.app.pending_modal.front().is_some_and(lfs_locks) {
                    vec![lfs_locks, clear_stashes]
                } else {
                    vec![clear_stashes, lfs_locks]
                };
            d.key(Key::Escape, Modifiers::NONE);
            d.run_until("the first answer's dialog", |app| {
                app.prompt_modal.as_ref().is_some_and(order[0])
            });
            d.app.prompt_modal = None;
            d.run_until("then the second's", |app| {
                app.prompt_modal.as_ref().is_some_and(order[1])
            });
        }
    );
}

/// Review 2026-11-18, B24, the guardrail for the answers taken from the channels each frame
/// (`messages.rs`): they open a dialog only through `offer_modal`, never in place of the one on
/// screen. The answers of `read_then` go through `apply_answer`, which holds the same rule.
#[test]
fn background_answers_open_dialogs_only_through_offer_modal() {
    let source = include_str!("../messages.rs");
    let direct: Vec<(usize, &str)> = source
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains("prompt_modal = Some("))
        .map(|(i, line)| (i + 1, line.trim()))
        .collect();
    assert!(
        direct.is_empty(),
        "messages.rs opens a dialog in place of the one on screen; use offer_modal: {direct:?}"
    );
}
