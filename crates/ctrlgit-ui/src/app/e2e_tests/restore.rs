//! A file brought back as a commit or a branch has it, and a version of a file saved elsewhere:
//! the menus of a commit's files, of a file's history and of Changes, and the palette.

use super::*;
use crate::inspector::file_tree;
use crate::modals::command_palette::{PaletteCommand, PaletteMode, PickKind};

/// Opens the palette with `query` typed.
fn palette_with(d: &mut Driver, query: &str) {
    d.key(
        Key::P,
        Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        },
    );
    assert!(d.app.command_palette.is_open);
    d.type_text(query);
    d.settle();
}

fn open_commit(d: &mut Driver, subject: &str) {
    d.click_label(subject);
    d.run_until("the commit detail", |app| {
        app.commit_detail
            .as_ref()
            .is_some_and(|detail| detail.subject == subject)
    });
    d.settle();
}

fn staged_names(repo: &Path) -> String {
    git_stdout(repo, &["diff", "--cached", "--name-only"])
        .trim()
        .to_string()
}

#[test]
fn e2e_a_commit_file_is_restored_or_removed_as_the_commit_had_it() {
    run_isolated!(
        "e2e_a_commit_file_is_restored_or_removed_as_the_commit_had_it",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_commit(&mut d, "base");

            // The first commit has no version before it.
            d.context_click_label("a.txt");
            assert!(
                d.has(file_tree::RESTORE_VERSION),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has(file_tree::SAVE_VERSION_AS));
            assert!(!d.has(file_tree::RESTORE_BEFORE) && !d.has(file_tree::REMOVE_AS_BEFORE));
            d.click_label(file_tree::RESTORE_VERSION);
            // Nothing uncommitted in a.txt: nothing to ask.
            assert!(d.app.prompt_modal.is_none());
            d.run_until("the restore", |app| app.local_jobs_pending == 0);
            assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "one\n");
            assert_eq!(staged_names(&repo), "a.txt");
            assert!(
                d.app
                    .commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.subject == "base"),
                "the commit stays on screen"
            );

            // A file the commit added goes back to not being there.
            d.key(Key::Escape, Modifiers::NONE);
            open_commit(&mut d, "second");
            d.context_click_label("c.txt");
            assert!(
                d.has(file_tree::REMOVE_AS_BEFORE),
                "{:?}",
                d.visible_labels()
            );
            d.click_label(file_tree::REMOVE_AS_BEFORE);
            d.run_until("the removal", |app| app.local_jobs_pending == 0);
            assert!(!repo.join("dir/c.txt").exists());
            assert!(
                git_stdout(&repo, &["status", "--porcelain"]).contains("D  dir/c.txt"),
                "{}",
                git_stdout(&repo, &["status", "--porcelain"])
            );
        }
    );
}

#[test]
fn e2e_restoring_a_file_with_uncommitted_changes_asks_first() {
    run_isolated!(
        "e2e_restoring_a_file_with_uncommitted_changes_asks_first",
        |area| {
            // dir/b.txt has a change not committed.
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_commit(&mut d, "base");

            d.context_click_label("b.txt");
            d.click_label(file_tree::RESTORE_VERSION);
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::RestoreFile { .. }
                })
            ));
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n",
                "cancel keeps the change"
            );

            d.context_click_label("b.txt");
            d.click_label(file_tree::RESTORE_VERSION);
            d.click_label("Restore file");
            d.run_until("the restore", |app| app.local_jobs_pending == 0);
            assert_eq!(fs::read_to_string(repo.join("dir/b.txt")).unwrap(), "bee\n");
            // base's version is also HEAD's: nothing left to commit in it.
            assert_eq!(
                git_stdout(&repo, &["status", "--porcelain", "dir/b.txt"]),
                ""
            );
        }
    );
}

#[test]
fn e2e_a_file_of_changes_is_taken_from_another_branch() {
    run_isolated!(
        "e2e_a_file_of_changes_is_taken_from_another_branch",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "topic", "a.txt");
            fs::write(repo.join("a.txt"), "mine\n").expect("edit a.txt");
            let mut d = Driver::open(&repo);
            d.click_label("Changes");

            d.context_click_label("a.txt");
            d.click_label(file_tree::TAKE_FROM_BRANCH);
            assert_eq!(d.app.command_palette.mode, PaletteMode::Pick);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::TakeFileFrom)
            );
            assert!(d.has("Take 'a.txt' from"), "{:?}", d.visible_labels());
            let offered: Vec<&str> = d
                .app
                .command_palette
                .pick_items
                .iter()
                .map(|item| item.value.as_str())
                .collect();
            assert_eq!(offered, ["topic"], "not the branch checked out");

            d.type_text("topic");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            // a.txt has a change of its own: asked first.
            d.click_label("Restore file");
            d.run_until("the file from 'topic'", |app| app.local_jobs_pending == 0);
            assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "topic\n");
            assert!(staged_names(&repo).lines().any(|name| name == "a.txt"));
        }
    );
}

#[test]
fn e2e_the_palette_saves_and_restores_the_version_shown() {
    run_isolated!(
        "e2e_the_palette_saves_and_restores_the_version_shown",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let context = d.app.palette_context();
            assert!(
                PaletteCommand::RestoreShownVersion
                    .unavailable(&context)
                    .is_some()
            );
            assert!(
                PaletteCommand::SaveShownVersionAs
                    .unavailable(&context)
                    .is_some()
            );

            open_commit(&mut d, "base");
            d.click_label("a.txt");
            d.run_until("the file of the commit", |app| {
                app.inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|file| file.path == "a.txt")
            });
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            assert_eq!(
                d.app.shown_file_version(),
                Some((base.clone(), "a.txt".to_string()))
            );

            let dialogs = crate::dialog::DIALOGS_REQUESTED.with(|count| count.get());
            palette_with(&mut d, "save version shown");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(
                crate::dialog::DIALOGS_REQUESTED.with(|count| count.get()),
                dialogs + 1,
                "the place is asked"
            );
            // What the dialog's answer runs.
            let saved = area.join("saved.txt");
            d.app
                .save_file_version_to(base.clone(), "a.txt".to_string(), saved.clone());
            d.run_until("the save", |app| app.local_jobs_pending == 0);
            assert_eq!(fs::read_to_string(&saved).unwrap(), "one\n");
            assert_eq!(staged_names(&repo), "", "saving changes nothing here");

            palette_with(&mut d, "restore version shown");
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the restore", |app| app.local_jobs_pending == 0);
            assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "one\n");
            assert_eq!(staged_names(&repo), "a.txt");
        }
    );
}

#[test]
fn e2e_a_version_of_the_file_history_is_restored_from_its_menu() {
    run_isolated!(
        "e2e_a_version_of_the_file_history_is_restored_from_its_menu",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nmine\n").expect("edit a.txt");
            let mut d = Driver::open(&repo);
            d.click_label("a.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("+mine"))
            });
            d.click_label("File History");
            d.run_until("the history", |app| {
                app.file_history
                    .as_ref()
                    .is_some_and(|h| matches!(&h.entries, Some(Ok(e)) if e.len() == 2))
            });
            d.settle();

            d.context_click_label("base");
            assert!(
                d.has(file_tree::SAVE_VERSION_AS),
                "{:?}",
                d.visible_labels()
            );
            d.click_label(file_tree::RESTORE_VERSION);
            d.click_label("Restore file");
            d.run_until("the restore", |app| app.local_jobs_pending == 0);
            assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "one\n");
            assert_eq!(staged_names(&repo), "a.txt");
        }
    );
}
