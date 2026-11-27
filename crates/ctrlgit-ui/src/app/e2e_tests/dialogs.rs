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
            let order: Vec<fn(&PromptModal) -> bool> = if d
                .app
                .pending_modal
                .front()
                .is_some_and(|(_, m)| lfs_locks(m))
            {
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

/// A library with two commits and a parent recording its first one at `deps/lib`, with a change
/// in the parent's working tree (as `submodules::fixture`).
pub(super) fn submodule_parent(area: &Path) -> PathBuf {
    for (key, value) in [
        ("protocol.file.allow", "always"),
        ("user.name", "CtrlGit Dialog E2E"),
        ("user.email", "ui-e2e@example.invalid"),
        ("core.autocrlf", "false"),
    ] {
        git(area, &["config", "--global", key, value]);
    }
    let library = area.join("library");
    fs::create_dir_all(&library).unwrap();
    git(&library, &["init", "-q", "-b", "main"]);
    fs::write(library.join("lib.txt"), "v1\n").unwrap();
    git(&library, &["add", "lib.txt"]);
    git(&library, &["commit", "-qm", "lib v1"]);
    let first = head_hash(&library);
    fs::write(library.join("lib.txt"), "v2\n").unwrap();
    git(&library, &["commit", "-qam", "lib v2"]);

    let parent = area.join("parent");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    fs::write(parent.join("README.md"), "# parent\n").unwrap();
    git(&parent, &["add", "README.md"]);
    git(&parent, &["commit", "-qm", "parent"]);
    git(
        &parent,
        &[
            "submodule",
            "add",
            "-q",
            library.to_str().unwrap(),
            "deps/lib",
        ],
    );
    git(&parent.join("deps/lib"), &["checkout", "-q", &first]);
    git(&parent, &["add", "deps/lib"]);
    git(&parent, &["commit", "-qm", "add lib at v1"]);
    fs::write(parent.join("working.txt"), "a change\n").unwrap();
    canonical_path(&parent).unwrap()
}

/// A clone of `parent` with its submodule, CtrlGit trusting it (it opens at once, without the
/// question that would wait for the dialog), and uncommitted work in its submodule.
fn trusted_clone_with_work(area: &Path, parent: &Path) -> (PathBuf, CtrlGitConfig) {
    let other = area.join("other");
    git(
        area,
        &[
            "clone",
            "-q",
            "--recurse-submodules",
            parent.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    fs::write(other.join("deps/lib/lib.txt"), "hours of work\n").unwrap();
    let key = ctrlgit_core::trust::trust_key(other.to_str().unwrap()).expect("a repository");
    let config = CtrlGitConfig {
        trusted_repositories: vec![key],
        ..test_config()
    };
    (canonical_path(&other).unwrap(), config)
}

/// Steps frames for a while, for answers of threads a test can't name a condition for.
fn frames_for(d: &mut Driver, millis: u64) {
    let until = std::time::Instant::now() + Duration::from_millis(millis);
    while std::time::Instant::now() < until {
        d.step(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// *Open Repository* (Ctrl+O) is the system's folder dialog, on a thread: the window stays
/// usable, and the pick arrives whenever the user makes it. *Delete Submodule…* of `deps/lib`
/// opened meanwhile and read in one clone ("nothing is lost") deleted the submodule of the
/// clone picked, with the uncommitted work it holds (review 2026-11-26, A3). The folder now
/// waits for the dialog, and opens once it is closed.
#[test]
fn e2e_a_folder_picked_under_a_dialog_waits_for_it_to_close() {
    run_isolated!(
        "e2e_a_folder_picked_under_a_dialog_waits_for_it_to_close",
        |area| {
            let parent = submodule_parent(area);
            let (other, config) = trusted_clone_with_work(area, &parent);
            let mut d = Driver::open_with_config(&parent, config);
            d.settle();
            d.app.open_delete_submodule("deps/lib");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Delete Submodule"));
            d.run_until("what the submodule holds", |app| app.reads_pending == 0);
            d.settle();
            // The folder is picked now.
            d.app.folder_pick_tx.send(other.clone()).unwrap();
            frames_for(&mut d, 600);
            let other_shown = Path::new(&d.app.repo_root) == other;
            let still_asking = d.dialog_title().as_deref() == Some("Delete Submodule");
            if other_shown && still_asking {
                d.click_label("Delete Submodule");
                d.run_until("the job", jobs_and_their_refresh_done);
                d.settle();
            }
            assert!(
                !(other_shown && still_asking),
                "the dialog read in {} stayed over {}, and its button ran there: {} (lib.txt there: {:?})",
                parent.display(),
                other.display(),
                status_text(&d.app),
                fs::read_to_string(other.join("deps/lib/lib.txt")).ok()
            );
            assert!(
                still_asking && !other_shown,
                "the dialog stays, the folder waits"
            );
            assert!(
                status_text(&d.app).contains("opens once the dialog is closed"),
                "{}",
                status_text(&d.app)
            );
            // Cancelled: the folder picked opens, and its submodule keeps its work.
            d.key(Key::Escape, Modifiers::NONE);
            d.run_until("the folder picked", |app| {
                app.repo_root == other.to_string_lossy()
            });
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "{:?}", d.dialog_title());
            assert_eq!(
                fs::read_to_string(other.join("deps/lib/lib.txt")).unwrap(),
                "hours of work\n"
            );
        }
    );
}

/// Whatever shows another repository (a job's follow-up, a route a dialog does not stop), a
/// dialog of the one left closes, whatever it is, and its button never runs on the other one:
/// only four kinds of dialog closed (review 2026-11-26, A3).
#[test]
fn e2e_a_dialog_closes_when_another_repository_is_shown() {
    run_isolated!(
        "e2e_a_dialog_closes_when_another_repository_is_shown",
        |area| {
            let parent = submodule_parent(area);
            let (other, config) = trusted_clone_with_work(area, &parent);
            let mut d = Driver::open_with_config(&parent, config);
            d.settle();
            d.app.open_delete_submodule("deps/lib");
            d.run_until("what the submodule holds", |app| app.reads_pending == 0);
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Delete Submodule"));
            d.app
                .open_repository_now(other.to_string_lossy().into_owned());
            d.settle();
            assert_eq!(Path::new(&d.app.repo_root), other);
            let still_asking = d.dialog_title().as_deref() == Some("Delete Submodule");
            if still_asking {
                d.click_label("Delete Submodule");
                d.run_until("the job", jobs_and_their_refresh_done);
                d.settle();
            }
            assert!(
                !still_asking,
                "the dialog of {} stayed over {}: {} (lib.txt there: {:?})",
                parent.display(),
                other.display(),
                status_text(&d.app),
                fs::read_to_string(other.join("deps/lib/lib.txt")).ok()
            );
            assert!(d.app.pending_modal.is_empty());
            assert!(
                status_text(&d.app).contains("Closed 'Delete Submodule' unanswered"),
                "{}",
                status_text(&d.app)
            );
            assert_eq!(
                fs::read_to_string(other.join("deps/lib/lib.txt")).unwrap(),
                "hours of work\n"
            );
        }
    );
}

/// Delete on a commit reads the drop's plan on a thread, then asks. Pressed again before the
/// answer (or held: key repeat), the second answer waited behind the first question and asked
/// again once it was answered: the check "answer the dialog open first" never fired, as the
/// dialog was set aside while an answer is applied (review 2026-11-26, M11).
#[test]
fn e2e_delete_pressed_twice_asks_to_drop_once() {
    run_isolated!("e2e_delete_pressed_twice_asks_to_drop_once", |area| {
        let repo = super::rewrite::drop_fixture(area);
        let mut d = Driver::open(&repo);
        let head = head_hash(&repo);
        super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
        for _ in 0..2 {
            for pressed in [true, false] {
                d.step(vec![Event::Key {
                    key: Key::Delete,
                    physical_key: Some(Key::Delete),
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }
        d.run_until("the question", super::rewrite::drop_asked);
        d.run_until("every answer", |app| app.reads_pending == 0);
        d.settle_until_still();
        assert_eq!(d.dialog_title().as_deref(), Some("Drop Commit"));
        // Cancel.
        d.key(Key::Escape, Modifiers::NONE);
        frames_for(&mut d, 300);
        assert_eq!(head_hash(&repo), head);
        assert!(
            d.app.prompt_modal.is_none(),
            "Drop Commits was cancelled, and it asks again: {:?} (status: {})",
            d.dialog_title(),
            status_text(&d.app)
        );
    });
}

/// The same with *Undo Stash Apply…*, whose plan is read on a thread before it asks: the button
/// double-clicked, the question answered *Undo Apply*, and the undo done, it asked again to undo
/// the apply that was no longer there (review 2026-11-26, M11).
#[test]
fn e2e_undo_stash_apply_double_clicked_asks_once() {
    run_isolated!("e2e_undo_stash_apply_double_clicked_asks_once", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
        fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
        git(&repo, &["commit", "-qam", "clash"]);
        fs::write(repo.join("notes.txt"), "unrelated\n").expect("write");
        let mut d = Driver::open(&repo);
        d.app.run_git_action_async("Apply stash", |root| {
            ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
        });
        d.run_until("the apply to stop at its conflict", |app| {
            app.git_actions.is_empty() && !app.is_refreshing && app.undoable_stash_apply().is_some()
        });
        d.settle();
        let button = d.target("Undo Stash Apply…").expect("the bar's button");
        d.double_click(button);
        d.run_until("the question", |app| {
            matches!(
                app.prompt_modal,
                Some(PromptModal::UndoStashApplyConfirm(_))
            )
        });
        d.run_until("every answer", |app| app.reads_pending == 0);
        d.settle();
        d.click_label("Undo Apply");
        d.run_until("the apply to be undone", |app| {
            app.local_jobs_pending == 0
                && !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.conflict_files.is_empty())
        });
        frames_for(&mut d, 300);
        assert!(!has_unmerged_files(&repo), "undone");
        assert!(
            d.app.prompt_modal.is_none(),
            "the apply is undone, and it asks again: {:?}",
            d.dialog_title()
        );
    });
}

/// A question the same as the one on screen, or as one waiting, is not asked twice, and the
/// focus of a dialog belongs to it, not to its title: the same question opened again after the
/// first was answered has its safe button focused (review 2026-11-26, M11).
#[test]
fn e2e_the_same_question_is_asked_once_and_focused_each_time() {
    run_isolated!(
        "e2e_the_same_question_is_asked_once_and_focused_each_time",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            for _ in 0..3 {
                d.app.read_then(
                    "the same question",
                    |_| (),
                    |app, ()| app.offer_modal(PromptModal::LfsLocks { locks: Vec::new() }),
                );
            }
            d.run_until("every answer", |app| app.reads_pending == 0);
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Git LFS Locks"));
            assert!(d.app.pending_modal.is_empty(), "asked once");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            // Two questions of the same title, the second waiting for the first: each one has
            // its Cancel focused, so Enter cancels both.
            let drop = |stash: &str| PromptModal::DestructiveConfirm {
                action: DestructiveAction::DropStash {
                    stash_ref: stash.to_string(),
                },
            };
            d.app.offer_modal(drop("stash@{0}"));
            d.app.offer_modal(drop("stash@{1}"));
            d.settle();
            assert_eq!(d.app.pending_modal.len(), 1, "the second waits");
            for which in ["first", "second"] {
                assert_eq!(d.dialog_title().as_deref(), Some("Drop Stash"), "{which}");
                d.key(Key::Enter, Modifiers::NONE);
                d.settle();
                d.settle();
            }
            assert!(
                d.app.prompt_modal.is_none(),
                "Enter did not cancel the second question of the same title: {:?}",
                d.dialog_title()
            );
        }
    );
}

/// A dialog open (*Undo Stash Apply*) and work not saved under it: the window's close button
/// asks *Quit CtrlGit?* in the dialog's place, and *Stay* lost the dialog (review 2026-11-26,
/// B18). It waits under the question and comes back as it was.
#[test]
fn e2e_stay_on_quit_keeps_the_dialog_that_was_open() {
    run_isolated!("e2e_stay_on_quit_keeps_the_dialog_that_was_open", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
        fs::write(repo.join("dir/b.txt"), "bee committed\n").unwrap();
        git(&repo, &["commit", "-qam", "clash"]);
        fs::write(repo.join("notes.txt"), "unrelated\n").unwrap();
        let mut d = Driver::open(&repo);
        d.app.run_git_action_async("Apply stash", |root| {
            ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
        });
        d.run_until("the apply to stop at its conflict", |app| {
            app.git_actions.is_empty() && !app.is_refreshing && app.undoable_stash_apply().is_some()
        });
        d.run_until("the merge editor", |app| {
            app.inspector_state.conflict_editor.is_some()
        });
        d.settle_until_still();
        d.click_label("Take all of A");
        d.settle();
        assert!(
            d.app
                .inspector_state
                .conflict_editor
                .as_ref()
                .is_some_and(|e| e.has_unsaved_work()),
            "picks not saved"
        );
        d.click_label("Undo Stash Apply…");
        d.run_until("the question", |app| {
            matches!(
                app.prompt_modal,
                Some(PromptModal::UndoStashApplyConfirm(_))
            )
        });
        d.settle_until_still();
        d.app.handle_close_request(&d.ctx.clone(), true);
        d.settle_until_still();
        assert_eq!(d.dialog_title().as_deref(), Some("Quit CtrlGit?"));
        d.key(Key::Escape, Modifiers::NONE);
        d.settle_until_still();
        assert!(
            matches!(
                d.app.prompt_modal,
                Some(PromptModal::UndoStashApplyConfirm(_))
            ),
            "Stay lost the question that was open: {:?}",
            d.dialog_title()
        );
    });
}

/// The keyboard focus of a confirmation goes to its safe button when it opens (`safe_choice`),
/// so Enter cancels. *Discard Submodule Changes…* and *Delete Submodule…* first show a
/// "Reading…" line with a Cancel of its own, then the answer with another Cancel: the focus
/// stayed on the first, which is gone, and Enter did nothing (review 2026-11-26, M8).
#[test]
fn e2e_enter_cancels_the_submodule_dialogs_once_read() {
    run_isolated!(
        "e2e_enter_cancels_the_submodule_dialogs_once_read",
        |area| {
            let parent = submodule_parent(area);
            fs::write(parent.join("deps/lib/lib.txt"), "mine\n").unwrap();
            let mut d = Driver::open(&parent);
            let dirty = |app: &CtrlGitApp| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.submodules
                        .iter()
                        .any(|s| s.path == "deps/lib" && s.is_dirty())
                })
            };
            d.run_until("dirty", dirty);
            d.settle();

            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            d.run_until("the preview", |app| {
                matches!(&app.prompt_modal,
                Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
            });
            d.settle_until_still();
            assert!(d.has("Put submodule 'deps/lib' back as this repository records it?"));
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            let discard_open = d.app.prompt_modal.is_some();
            if discard_open {
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E4A6} Delete This Submodule\u{2026}");
            d.run_until("what it holds", |app| app.reads_pending == 0);
            d.settle_until_still();
            assert!(d.has_text_starting_with("Delete submodule 'deps/lib'?"));
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            let delete_open = d.app.prompt_modal.is_some();
            assert_eq!(
                fs::read_to_string(parent.join("deps/lib/lib.txt")).unwrap(),
                "mine\n"
            );
            assert!(
                !discard_open && !delete_open,
                "Enter left open: Discard Submodule Changes {discard_open}, Delete Submodule \
             {delete_open}"
            );
        }
    );
}

/// The window's close button pressed twice (impatience, Alt+F4 twice) while something would be
/// lost: *Quit CtrlGit?* was set aside under a second *Quit CtrlGit?* (`show_dialog_over`), and
/// *Stay* had to be pressed twice (counter-review of phase 4, review 2026-11-26). Asked once.
#[test]
fn e2e_quit_pressed_twice_asks_once() {
    run_isolated!("e2e_quit_pressed_twice_asks_once", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.settle_until_still();
        d.app
            .git_actions
            .insert(d.app.repo_root.clone(), "Push".into());
        d.app.handle_close_request(&d.ctx.clone(), true);
        d.settle();
        d.app.handle_close_request(&d.ctx.clone(), true);
        d.settle();
        assert_eq!(d.dialog_title().as_deref(), Some("Quit CtrlGit?"));
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        d.settle();
        let left = d.dialog_title();
        let waiting = d.app.pending_modal.len();
        d.app.git_actions.clear();
        assert!(
            left.is_none(),
            "Stay pressed once, and the question is still on screen: {left:?} ({waiting} waiting)"
        );
    });
}

/// A question of the repository shown waits behind *Trust This Repository?*
/// (a push of it rejected meanwhile: that dialog is the only place the rejection is said).
/// *Trust and Open* shows the other repository, and the question is dropped without a word:
/// the one on screen got "Closed '…' unanswered", the ones waiting nothing (counter-review of
/// phase 4, review 2026-11-26). Each is named.
#[test]
fn e2e_a_question_waiting_is_not_dropped_without_a_word() {
    run_isolated!(
        "e2e_a_question_waiting_is_not_dropped_without_a_word",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).unwrap();
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&other, &["config", "filter.evil.clean", "cat"]);
            git(&other, &["commit", "-q", "--allow-empty", "-m", "x"]);
            let other = canonical_path(&other).unwrap();
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            d.app.open_repository(other.display().to_string());
            d.run_until("the trust question", |app| {
                matches!(app.prompt_modal, Some(PromptModal::TrustRepository { .. }))
            });
            d.settle();
            let rejected = PromptModal::PushRejected {
                branch: "main".into(),
                pull: d.app.configured_pull(),
                refusal: None,
            };
            let title = dialog_title(&rejected);
            d.app.offer_modal(rejected);
            assert_eq!(d.app.pending_modal.len(), 1, "it waits");
            d.click_label("Trust and Open");
            d.run_until("the trusted repository", |app| {
                app.repo_root == other.display().to_string() && app.repo_state.is_some()
            });
            d.settle_until_still();
            let lost = d.app.pending_modal.is_empty() && d.app.prompt_modal.is_none();
            assert!(
                !lost || status_text(&d.app).contains(title),
                "'{title}' of {} was dropped without a word: {}",
                repo.display(),
                status_text(&d.app)
            );
        }
    );
}

/// *Apply Patch* with its *Test Patch* running, then the window's close
/// button (a Git command still running): the dialog waits under *Quit CtrlGit?* (B18), the
/// test's answer arrives meanwhile and was thrown away (`patch_check` was given only to the
/// dialog on screen): after *Stay* it spun "testing" forever (counter-review of phase 4).
#[test]
fn e2e_a_patch_test_answered_under_quit_is_not_lost() {
    run_isolated!("e2e_a_patch_test_answered_under_quit_is_not_lost", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("dir/b.txt"), "patched\n").unwrap();
        let patch = area.join("change.patch");
        fs::write(&patch, git_stdout(&repo, &["diff"])).unwrap();
        git(&repo, &["checkout", "--", "."]);
        // Driver::open waits for a change in the working tree.
        fs::write(repo.join("notes.txt"), "unrelated\n").unwrap();
        let mut d = Driver::open(&repo);
        d.settle_until_still();
        d.app.open_apply_patch_prompt();
        d.settle();
        if let Some(PromptModal::ApplyPatch { patch_path, .. }) = d.app.prompt_modal.as_mut() {
            *patch_path = patch.to_string_lossy().into_owned();
        }
        d.settle();
        // *Test Patch* clicked: its `git apply --check` runs on a thread (slow under an
        // antivirus, or for a large patch). Quit now, with a command running.
        if let Some(PromptModal::ApplyPatch { checking, .. }) = d.app.prompt_modal.as_mut() {
            *checking = true;
        }
        d.app
            .git_actions
            .insert(d.app.repo_root.clone(), "Push".into());
        d.app.handle_close_request(&d.ctx.clone(), true);
        d.settle();
        assert_eq!(d.dialog_title().as_deref(), Some("Quit CtrlGit?"));
        // The test's answer arrives, as `DialogRun::CheckPatch`'s read gives it.
        d.app.patch_check = Some((
            patch.clone(),
            ctrlgit_core::ops::PatchApply {
                as_commit: false,
                three_way: true,
                index: false,
            },
            Ok("The patch applies cleanly.".into()),
        ));
        d.settle();
        d.settle();
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        d.settle();
        d.app.git_actions.clear();
        match &d.app.prompt_modal {
            Some(PromptModal::ApplyPatch {
                checking,
                check_result,
                ..
            }) => assert!(
                !*checking && check_result.is_some(),
                "back after Stay, the test never ends: checking {checking}, result {check_result:?}"
            ),
            _ => panic!("Stay did not give Apply Patch back: {:?}", d.dialog_title()),
        }
    });
}
