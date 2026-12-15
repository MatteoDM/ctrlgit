//! A bin that would not keep what an action throws away, said before the click: the questions of
//! a restore, *Undo Stash Apply*, *Discard Submodule Changes*, *Deinitialize Submodule* and
//! *Delete Submodule* say why nothing can run instead of promising the bin, and their button
//! stays off (Windows verification of 2026-12-02, section 9; the 0.33 plan, phase 8). The tests'
//! bin refuses what is under the test's repository (`trash::refuse_under_for_tests`), as Windows'
//! bin refuses what it would not keep.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;
use crate::inspector::file_tree;

/// What every question says when the bin refuses, the first words of `ops::bin_read`'s refusal.
fn bin_refusal() -> String {
    format!(
        "This can't run with the {}",
        ctrlgit_core::trash::bin_name()
    )
}

/// The promise the questions make with the bin on, which a refusal takes out.
const BIN_PROMISE: &str = "where you can restore them";

/// *Restore This Version* of `dir/b.txt` (changed, not committed) from the commit `base`: with
/// the bin refusing, the question reads it first, says why the restore can't run without
/// promising the bin, and its button stays off; *Cancel* leaves the file as it was.
#[test]
fn changes_restore_file__e2e_a_bin_that_would_not_keep_the_file_is_said_before_the_click() {
    run_isolated!(
        "changes_restore_file__e2e_a_bin_that_would_not_keep_the_file_is_said_before_the_click",
        |area| {
            let repo = fixture_repo(area);
            ctrlgit_core::trash::refuse_under_for_tests(&repo);
            let mut d = Driver::open(&repo);
            d.click_label("base");
            d.run_until("the commit detail", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.subject == "base")
            });
            d.settle();
            d.context_click_label("b.txt");
            d.click_label(file_tree::RESTORE_VERSION);
            d.run_until("the restore's read", |app| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::DestructiveConfirm {
                        action: DestructiveAction::RestoreFile { .. },
                        read: super::super::prompt_modal::GuardRead::Read(_),
                    })
                )
            });
            d.settle();
            let drawn = d.visible_labels().join("\n");
            assert!(drawn.contains(&bin_refusal()), "{drawn}");
            assert!(!drawn.contains(BIN_PROMISE), "{drawn}");
            d.click_label("Restore file");
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "the button is off");
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read"),
                "bee changed\n"
            );
        }
    );
}

/// *Undo Stash Apply…* of a stash applied in conflict: with the bin refusing, its question says
/// why the undo can't run without promising the bin, and *Undo Apply* stays off.
#[test]
fn stash_undo_apply__e2e_a_bin_that_would_not_keep_the_files_is_said_before_the_click() {
    run_isolated!(
        "stash_undo_apply__e2e_a_bin_that_would_not_keep_the_files_is_said_before_the_click",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
            fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
            git(&repo, &["commit", "-qam", "clash"]);
            // A change of its own: the driver opens a repository once it shows one.
            fs::write(repo.join("notes.txt"), "unrelated\n").expect("write");
            ctrlgit_core::trash::refuse_under_for_tests(&repo);
            let mut d = Driver::open(&repo);
            d.app.run_git_action_async("Apply stash", |root| {
                ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
            });
            d.run_until("the apply to stop at its conflict", |app| {
                app.git_actions.is_empty()
                    && !app.is_refreshing
                    && app.undoable_stash_apply().is_some()
            });
            d.settle();
            d.click_label("Undo Stash Apply…");
            d.run_until("the question", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::UndoStashApplyConfirm(..))
                )
            });
            d.settle();
            let drawn = d.visible_labels().join("\n");
            assert!(drawn.contains(&bin_refusal()), "{drawn}");
            assert!(!drawn.contains(BIN_PROMISE), "{drawn}");
            d.click_label("Undo Apply");
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "the button is off");
            assert!(has_unmerged_files(&repo), "nothing undone");
            d.click_label("Keep changes");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
        }
    );
}

/// A parent recording `deps/lib`, a clone of a library, with uncommitted work in it
/// (`lib.txt` changed, `notes.txt` untracked) and a change of its own, and the bin refusing what
/// is under it. Its canonical path.
fn parent_with_refused_work(area: &Path) -> PathBuf {
    for (key, value) in [
        ("protocol.file.allow", "always"),
        ("user.name", "CtrlGit Bin E2E"),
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
    git(&parent, &["commit", "-qm", "add lib"]);
    let sub = parent.join("deps/lib");
    fs::write(sub.join("lib.txt"), "MY LOCAL WORK\n").unwrap();
    fs::write(sub.join("notes.txt"), "untracked\n").unwrap();
    fs::write(parent.join("working.txt"), "a change\n").unwrap();
    let parent = canonical_path(&parent).unwrap();
    ctrlgit_core::trash::refuse_under_for_tests(&parent);
    parent
}

/// The parent of [`parent_with_refused_work`] opened, its submodule listed.
fn open_parent(parent: &Path) -> Driver {
    let mut d = Driver::open(parent);
    d.run_until("the submodule", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|repo| repo.submodules.iter().any(|s| s.path == "deps/lib"))
    });
    d.settle();
    d
}

/// The submodule's work, as it was.
fn assert_work_kept(parent: &Path) {
    let sub = parent.join("deps/lib");
    assert_eq!(
        fs::read_to_string(sub.join("lib.txt")).unwrap(),
        "MY LOCAL WORK\n"
    );
    assert!(sub.join("notes.txt").exists());
    assert!(sub.join(".git").exists(), "still checked out");
}

/// *Discard Submodule Changes…*: with the bin refusing, the dialog says why it can't run, with
/// its untracked files too, without promising the bin, and its button stays off.
#[test]
fn submodule_discard__e2e_a_bin_that_would_not_keep_the_files_is_said_before_the_click() {
    run_isolated!(
        "submodule_discard__e2e_a_bin_that_would_not_keep_the_files_is_said_before_the_click",
        |area| {
            let parent = parent_with_refused_work(area);
            let mut d = open_parent(&parent);
            d.app.open_discard_submodule("deps/lib");
            d.run_until("what the discard reads", |app| {
                matches!(&app.prompt_modal, Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
            });
            d.settle();
            for with_untracked in [false, true] {
                if with_untracked {
                    d.click_label("Also delete its 1 untracked file(s) and folder(s)");
                    d.settle();
                }
                let drawn = d.visible_labels().join("\n");
                assert!(drawn.contains(&bin_refusal()), "{drawn}");
                assert!(!drawn.contains(BIN_PROMISE), "{drawn}");
                d.click_label("Discard Submodule Changes");
                d.settle();
                assert!(d.app.prompt_modal.is_some(), "the button is off");
            }
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_work_kept(&parent);
        }
    );
}

/// *Deinitialize Submodule…* with *Force*: with the bin refusing, the dialog says why it can't
/// run, the work is no longer said to go to the bin, and its button stays off.
#[test]
fn submodule_deinit__e2e_a_bin_that_would_not_keep_the_work_is_said_before_the_click() {
    run_isolated!(
        "submodule_deinit__e2e_a_bin_that_would_not_keep_the_work_is_said_before_the_click",
        |area| {
            let parent = parent_with_refused_work(area);
            let mut d = open_parent(&parent);
            d.app.open_deinit_submodule("deps/lib");
            d.run_until("what the submodule holds", |app| {
                matches!(&app.prompt_modal, Some(PromptModal::DeinitSubmodule(form)) if form.lost.is_some())
            });
            d.settle();
            // Without Force git refuses it anyway: that is what it says.
            assert!(!d.visible_labels().join("\n").contains(&bin_refusal()));
            d.click_label("Force (--force: delete its uncommitted work too)");
            d.settle();
            let drawn = d.visible_labels().join("\n");
            let bin = ctrlgit_core::trash::bin_name();
            assert!(drawn.contains(&bin_refusal()), "{drawn}");
            assert!(
                drawn.contains(&format!(
                    "What no commit holds goes with its folder, which the {bin} would not keep"
                )),
                "{drawn}"
            );
            assert!(!drawn.contains(&format!("to the {bin} first")), "{drawn}");
            d.click_label("Deinitialize Submodule");
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "the button is off");
            d.click_label("Cancel");
            d.settle();
            assert_work_kept(&parent);
        }
    );
}

/// *Delete Submodule…*: with the bin refusing, the dialog says why it can't run, the work is no
/// longer said to go to the bin, and its button stays off, with its clone ticked or not.
#[test]
fn submodule_delete__e2e_a_bin_that_would_not_keep_the_work_is_said_before_the_click() {
    run_isolated!(
        "submodule_delete__e2e_a_bin_that_would_not_keep_the_work_is_said_before_the_click",
        |area| {
            let parent = parent_with_refused_work(area);
            let mut d = open_parent(&parent);
            d.app.open_delete_submodule("deps/lib");
            d.run_until("what the submodule holds", |app| {
                matches!(&app.prompt_modal, Some(PromptModal::DeleteSubmodule(form)) if form.lost.is_some() && form.clone.is_some())
            });
            d.settle();
            let bin = ctrlgit_core::trash::bin_name();
            for with_clone in [false, true] {
                if with_clone {
                    d.click_label("Also delete its clone (commits found only there are lost)");
                    d.settle();
                }
                let drawn = d.visible_labels().join("\n");
                assert!(drawn.contains(&bin_refusal()), "{drawn}");
                assert!(!drawn.contains(&format!("to the {bin} first")), "{drawn}");
                d.click_label("Delete Submodule");
                d.settle();
                assert!(d.app.prompt_modal.is_some(), "the button is off");
            }
            d.click_label("Cancel");
            d.settle();
            assert_work_kept(&parent);
            assert!(
                parent.join(".git/modules/deps/lib").exists(),
                "the clone stays"
            );
        }
    );
}
