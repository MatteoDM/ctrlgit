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

/// Compare's file list brings a file, or every file of a folder, back as either side of the
/// comparison has it: one file at once, several after a confirmation that names them.
#[test]
fn e2e_compare_restores_a_file_and_a_folder_as_either_side_has_them() {
    run_isolated!(
        "e2e_compare_restores_a_file_and_a_folder_as_either_side_has_them",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(repo.join("top")).expect("top");
            fs::create_dir_all(repo.join("dir")).expect("dir");
            git(&repo, &["init", "-q", "-b", "main"]);
            for (key, value) in [
                ("user.name", "T"),
                ("user.email", "t@example.invalid"),
                ("core.autocrlf", "false"),
            ] {
                git(&repo, &["config", key, value]);
            }
            fs::write(repo.join("top/a.txt"), "a1\n").unwrap();
            fs::write(repo.join("dir/b.txt"), "b1\n").unwrap();
            fs::write(repo.join("dir/c.txt"), "c1\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "first"]);
            fs::write(repo.join("top/a.txt"), "a2\n").unwrap();
            fs::write(repo.join("dir/b.txt"), "b2\n").unwrap();
            fs::write(repo.join("dir/new.txt"), "new\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "second"]);
            fs::write(repo.join("scratch.txt"), "untracked\n").unwrap();

            let mut d = Driver::open(&repo);
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            open_compare(&mut d);

            // One file, with nothing uncommitted: restored at once, staged.
            d.context_click_label("a.txt");
            assert!(d.has("Restore as in 'HEAD'"), "{:?}", d.visible_labels());
            d.click_label("Restore as in 'HEAD~1'");
            d.run_until("the restore", |app| app.local_jobs_pending == 0);
            d.settle();
            assert!(
                d.app.prompt_modal.is_none(),
                "one clean file is not asked about"
            );
            assert_eq!(fs::read_to_string(repo.join("top/a.txt")).unwrap(), "a1\n");

            // A folder: its files of the comparison, after a confirmation.
            d.context_click_label("dir");
            d.click_label("Restore Folder as in 'HEAD~1' (2 files)");
            assert!(matches!(
                &d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::RestoreFiles { paths, .. }
                }) if paths.len() == 2
            ));
            d.click_label("Cancel");
            d.settle();
            assert_eq!(fs::read_to_string(repo.join("dir/b.txt")).unwrap(), "b2\n");
            d.context_click_label("dir");
            d.click_label("Restore Folder as in 'HEAD~1' (2 files)");
            d.click_label("Restore files");
            d.run_until("the restore", |app| app.local_jobs_pending == 0);
            assert_eq!(fs::read_to_string(repo.join("dir/b.txt")).unwrap(), "b1\n");
            assert!(
                !repo.join("dir/new.txt").exists(),
                "HEAD~1 has no dir/new.txt"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/c.txt")).unwrap(),
                "c1\n",
                "a file not in the comparison is left alone"
            );
        }
    );
}

/// A folder with a renamed file: the menu and the confirmation count the same files, a rename
/// once (its two names are both restored), and the confirmation names it by both (review
/// 2026-11-16, B38).
#[test]
fn e2e_restoring_a_folder_with_a_rename_counts_it_once() {
    run_isolated!(
        "e2e_restoring_a_folder_with_a_rename_counts_it_once",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(repo.join("dir")).expect("dir");
            git(&repo, &["init", "-q", "-b", "main"]);
            for (key, value) in [
                ("user.name", "T"),
                ("user.email", "t@example.invalid"),
                ("core.autocrlf", "false"),
            ] {
                git(&repo, &["config", key, value]);
            }
            let long = "a line long enough for git to see the rename\n".repeat(20);
            fs::write(repo.join("dir/old.txt"), &long).unwrap();
            fs::write(repo.join("dir/c.txt"), "c1\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "first"]);
            git(&repo, &["mv", "dir/old.txt", "dir/renamed.txt"]);
            fs::write(repo.join("dir/c.txt"), "c2\n").unwrap();
            fs::write(repo.join("dir/new.txt"), "new\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "second"]);
            fs::write(repo.join("scratch.txt"), "untracked\n").unwrap();

            let mut d = Driver::open(&repo);
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            open_compare(&mut d);
            assert!(
                d.app
                    .compare_files
                    .iter()
                    .any(|f| f.old_path.as_deref() == Some("dir/old.txt")),
                "{:?}",
                d.app.compare_files
            );

            // The renamed file alone: one file, by both its names.
            d.context_click_label("renamed.txt");
            d.click_label("Restore as in 'HEAD~1'");
            assert!(
                d.has_text_starting_with("Bring 'dir/old.txt → dir/renamed.txt' back as "),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Cancel");
            d.settle();

            d.context_click_label("dir");
            d.click_label("Restore Folder as in 'HEAD~1' (3 files)");
            assert!(
                d.has_text_starting_with("Bring 3 files back as "),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("dir/old.txt → dir/renamed.txt")),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Restore files");
            d.run_until("the restore", |app| app.local_jobs_pending == 0);
            assert_eq!(fs::read_to_string(repo.join("dir/old.txt")).unwrap(), long);
            assert!(!repo.join("dir/renamed.txt").exists());
            assert!(!repo.join("dir/new.txt").exists());
            assert_eq!(fs::read_to_string(repo.join("dir/c.txt")).unwrap(), "c1\n");
        }
    );
}

/// A file the status does not show, an ignored `.env` that a commit once had: restoring it asks
/// first, since its content is in no commit (review 2026-11-16, A6).
#[test]
fn e2e_restoring_an_ignored_file_asks_first() {
    run_isolated!("e2e_restoring_an_ignored_file_asks_first", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("app.env"), "SECRET=old\n").unwrap();
        git(&repo, &["add", "app.env"]);
        git(&repo, &["commit", "-qm", "env"]);
        let old = head_hash(&repo);
        git(&repo, &["rm", "-q", "--cached", "app.env"]);
        fs::write(repo.join(".gitignore"), "*.env\n").unwrap();
        git(&repo, &["add", ".gitignore"]);
        git(&repo, &["commit", "-qm", "ignore env"]);
        fs::write(repo.join("app.env"), "SECRET=mine\n").unwrap();
        let mut d = Driver::open(&repo);

        d.app
            .restore_file_version(old.clone(), "app.env".to_string(), false);
        d.run_until("the question", |app| {
            matches!(
                app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::RestoreFile { .. }
                })
            )
        });
        assert_eq!(
            fs::read_to_string(repo.join("app.env")).unwrap(),
            "SECRET=mine\n",
            "nothing replaced before the answer"
        );
        // A file with nothing uncommitted is restored at once.
        d.app.prompt_modal = None;
        d.app.restore_file_version(old, "a.txt".to_string(), false);
        d.settle_until_still();
        assert!(d.app.prompt_modal.is_none());
    });
}
