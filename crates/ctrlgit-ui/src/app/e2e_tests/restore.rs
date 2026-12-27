//! A file brought back as a commit or a branch has it, and a version of a file saved elsewhere:
//! the menus of a commit's files, of a file's history and of Changes, and the palette.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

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
                    action: DestructiveAction::RestoreFile { .. },
                    ..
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
                    action: DestructiveAction::RestoreFiles { paths, .. },
                    ..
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
                    action: DestructiveAction::RestoreFile { .. },
                    ..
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

/// A second repository beside the first, trusted, for a switch while a restore runs.
fn trusted_second_repo(area: &Path) -> (PathBuf, CtrlGitConfig) {
    let root = area.join("b");
    fs::create_dir_all(&root).unwrap();
    let b = fixture_repo(&root);
    let key = ctrlgit_core::trust::trust_key(b.to_str().unwrap()).unwrap();
    let config = CtrlGitConfig {
        trusted_repositories: vec![key],
        ..test_config()
    };
    (b, config)
}

fn shows(app: &CtrlGitApp, repo: &Path) -> bool {
    Path::new(&app.repo_root) == repo && app.repo_state.is_some() && !app.is_refreshing
}

/// `a.txt` (committed) replaced by a folder that holds a repository: Restore of `a.txt` is
/// refused (code review 2026-11-26, R1).
fn folder_with_a_repository_at_a(repo: &Path) {
    fs::remove_file(repo.join("a.txt")).unwrap();
    fs::create_dir(repo.join("a.txt")).unwrap();
    git(&repo.join("a.txt"), &["init", "-q"]);
    fs::write(repo.join("a.txt/inner.txt"), "inner\n").unwrap();
}

fn restore_of(rev: String, path: &str) -> DestructiveAction {
    DestructiveAction::RestoreFile {
        rev,
        path: path.into(),
        remove_if_absent: false,
        also: Vec::new(),
        marked: None,
        known: vec![path.into()],
    }
}

/// Code review 2026-11-26, counter-review of the merge of phase 9: a Restore refused (a
/// repository where the file goes) is said in its repository, and also once another one is
/// shown: it ended as a message, and a message of a repository no longer shown is never said.
#[test]
fn e2e_a_restore_refused_is_said_also_after_a_switch() {
    run_isolated!(
        "e2e_a_restore_refused_is_said_also_after_a_switch",
        |area| {
            let a = fixture_repo(area);
            folder_with_a_repository_at_a(&a);
            let head = git_stdout(&a, &["rev-parse", "HEAD"]).trim().to_string();
            let (b, config) = trusted_second_repo(area);

            let mut d = Driver::open_with_config(&a, config);
            d.settle();
            d.app
                .queue_destructive(restore_of(head.clone(), "a.txt"), None);
            d.run_until("the restore", jobs_and_their_refresh_done);
            let here = status_text(&d.app);
            assert!(here.contains("Nothing was restored"), "{here}");

            d.app.queue_destructive(restore_of(head, "a.txt"), None);
            d.app.open_repository_now(b.to_string_lossy().into_owned());
            d.run_until("B and the restore", |app| {
                shows(app, &b) && jobs_and_their_refresh_done(app)
            });
            d.settle();
            let said = status_text(&d.app);
            assert!(a.join("a.txt/inner.txt").exists());
            assert!(
                said.contains("Nothing was restored"),
                "the refusal of the Restore in A was not said: \"{said}\""
            );
        }
    );
}

/// The same for a Restore stopped after the bin took the file (git cannot write its
/// `index.lock`): the status says the file is in the bin, after a switch too.
#[cfg(unix)]
#[test]
fn e2e_a_restore_stopped_after_the_bin_is_said_after_a_switch() {
    run_isolated!(
        "e2e_a_restore_stopped_after_the_bin_is_said_after_a_switch",
        |area| {
            use std::os::unix::fs::PermissionsExt;
            let a = fixture_repo(area);
            let head = git_stdout(&a, &["rev-parse", "HEAD"]).trim().to_string();
            let (b, config) = trusted_second_repo(area);
            let mut d = Driver::open_with_config(&a, config);
            d.settle_until_still();
            let git_dir = a.join(".git");
            fs::set_permissions(&git_dir, fs::Permissions::from_mode(0o555)).unwrap();
            d.app.queue_destructive(restore_of(head, "dir/b.txt"), None);
            d.app.open_repository_now(b.to_string_lossy().into_owned());
            d.run_until("B and the restore", |app| {
                shows(app, &b) && jobs_and_their_refresh_done(app)
            });
            d.settle();
            fs::set_permissions(&git_dir, fs::Permissions::from_mode(0o755)).unwrap();
            let said = status_text(&d.app);
            assert!(
                said.contains("Trash"),
                "the file of A went to the bin and nothing said so: \"{said}\""
            );
        }
    );
}

/// Code review 2026-11-26, R2 and the merge of phase 9: a file of the user's where the
/// revision has a folder (`dir`, after a commit removed `dir/`); Restore of `dir/c.txt` names
/// `dir` in its question and says after where it went, with the bin on and off.
#[test]
fn e2e_restore_names_the_file_where_its_folder_goes() {
    run_isolated!("e2e_restore_names_the_file_where_its_folder_goes", |area| {
        for bin in [true, false] {
            let repo = area.join(format!("bin_{bin}"));
            fs::create_dir_all(&repo).unwrap();
            let a = fixture_repo(&repo);
            let second = git_stdout(&a, &["rev-parse", "HEAD"]).trim().to_string();
            git(&a, &["rm", "-r", "-q", "-f", "dir"]);
            git(&a, &["commit", "-qm", "no dir"]);
            fs::write(a.join("dir"), "mine, no commit holds it\n").unwrap();
            let config = CtrlGitConfig {
                discard_to_trash: bin,
                ..test_config()
            };
            let mut d = Driver::open_with_config(&a, config);
            d.settle_until_still();
            d.app
                .restore_file_version(second.clone(), "dir/c.txt".into(), false);
            d.run_until("the question", |app| app.prompt_modal.is_some());
            d.settle();
            let Some(PromptModal::DestructiveConfirm { action, .. }) = d.app.prompt_modal.clone()
            else {
                panic!("no question");
            };
            let (question, button) = crate::app::prompt_modal::destructive_question(&action);
            assert!(
                question.contains("It also replaces 'dir'"),
                "bin {bin}: the question does not name 'dir': {question}"
            );
            d.click_label(button);
            d.run_until("the restore", jobs_and_their_refresh_done);
            let said = status_text(&d.app);
            assert!(a.join("dir/c.txt").exists(), "bin {bin}: {said}");
            // The bin's name is the system's ("Recycle Bin" on Windows).
            let after = if bin {
                format!("'dir' went to the {}", ctrlgit_core::trash::bin_name())
            } else {
                "it replaced 'dir'".to_string()
            };
            assert!(said.contains(&after), "bin {bin}: {said}");
        }
    });
}

/// Answers the restore's question shown and waits for the job; returns the question.
fn confirm_restore(d: &mut Driver) -> String {
    d.run_until("the question", |app| app.prompt_modal.is_some());
    d.settle();
    let Some(PromptModal::DestructiveConfirm { action, .. }) = d.app.prompt_modal.clone() else {
        panic!("no question");
    };
    let (question, button) = crate::app::prompt_modal::destructive_question(&action);
    d.click_label(button);
    d.run_until("the restore", jobs_and_their_refresh_done);
    question
}

/// The counter-review of the fixes above: a Restore refused on a file in conflict was taken
/// for a stop on conflicts ("Stopped on 1 conflicted file … then continue, or abort", the merge
/// tool opened) once it ended as an error. With the bin on, the question reads the restore first
/// (0.33 plan, phase 8) and says the refusal before the click, its button off; with it off, the
/// job says it.
#[test]
fn e2e_a_restore_refused_on_a_conflicted_file_says_so() {
    run_isolated!(
        "e2e_a_restore_refused_on_a_conflicted_file_says_so",
        |area| {
            for bin in [false, true] {
                restore_refused_on_a_conflicted_file(&area.join(format!("bin-{bin}")), bin);
            }
        }
    );
}

fn restore_refused_on_a_conflicted_file(area: &Path, bin: bool) {
    fs::create_dir_all(area).unwrap();
    let a = fixture_repo(area);
    let head = git_stdout(&a, &["rev-parse", "HEAD"]).trim().to_string();
    git(&a, &["checkout", "-qb", "other"]);
    fs::write(a.join("a.txt"), "theirs\n").unwrap();
    git(&a, &["commit", "-qam", "theirs"]);
    git(&a, &["checkout", "-q", "-"]);
    fs::write(a.join("a.txt"), "ours\n").unwrap();
    git(&a, &["commit", "-qam", "ours"]);
    assert!(
        !git_output_ok(&a, &["merge", "-q", "other"]),
        "the merge stops on a conflict"
    );
    let config = CtrlGitConfig {
        discard_to_trash: bin,
        ..test_config()
    };
    let mut d = Driver::open_with_config(&a, config);
    d.settle_until_still();
    d.app.restore_file_version(head, "a.txt".into(), false);
    if bin {
        d.run_until("the restore's read", |app| {
            matches!(
                &app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    read: crate::app::prompt_modal::GuardRead::Read(_),
                    ..
                })
            )
        });
        d.settle();
        let drawn = d.visible_labels().join("\n");
        assert!(drawn.contains("'a.txt' is in conflict"), "{drawn}");
        d.click_label("Restore file");
        d.settle();
        assert!(d.app.prompt_modal.is_some(), "the button is off");
        assert_eq!(d.app.local_jobs_pending, 0, "nothing queued");
        d.click_label("Cancel");
        d.settle();
        let said = status_text(&d.app);
        assert!(!said.contains("Stopped on"), "{said}");
    } else {
        confirm_restore(&mut d);
        let said = status_text(&d.app);
        assert!(said.contains("is in conflict"), "{said}");
        assert!(!said.contains("Stopped on"), "{said}");
    }
}

/// The counter-review of the fixes above: the file in the way was named only when the list on
/// screen did not show the restored file, and a folder where a deleted file goes, or a file
/// where its folder goes, shows exactly as ` D` of that file.
#[test]
fn e2e_restore_names_what_is_in_the_way_of_a_file_the_list_shows() {
    run_isolated!(
        "e2e_restore_names_what_is_in_the_way_of_a_file_the_list_shows",
        |area| {
            let a = fixture_repo(area);
            let head = git_stdout(&a, &["rev-parse", "HEAD"]).trim().to_string();
            // A tracked file become a folder: ` D a.txt`.
            fs::remove_file(a.join("a.txt")).unwrap();
            fs::create_dir(a.join("a.txt")).unwrap();
            fs::write(a.join("a.txt/inner.txt"), "inner\n").unwrap();
            // A tracked folder become a file: ` D dir/c.txt` and the others of `dir/`.
            fs::remove_dir_all(a.join("dir")).unwrap();
            fs::write(a.join("dir"), "mine\n").unwrap();
            let mut d = Driver::open(&a);
            d.settle_until_still();

            d.app
                .restore_file_version(head.clone(), "a.txt".into(), false);
            let question = confirm_restore(&mut d);
            assert!(question.contains("'a.txt/inner.txt'"), "{question}");

            d.app.restore_file_version(head, "dir/c.txt".into(), false);
            let question = confirm_restore(&mut d);
            assert!(question.contains("'dir'"), "{question}");
        }
    );
}

/// The screen tests of 2026-12-01: with the bin on, a Restore moved the file's own version to
/// the bin first (a changed file, one marked Skip Worktree), and the status bar said only
/// *Restored 'a.txt' as … has it*, never where the version it replaced went. It says so, with
/// many files too; with the bin off it says nothing of a bin.
#[test]
fn e2e_a_restore_says_the_version_it_replaced_is_in_the_bin() {
    run_isolated!(
        "e2e_a_restore_says_the_version_it_replaced_is_in_the_bin",
        |area| {
            let bin_name = ctrlgit_core::trash::bin_name();
            for bin in [true, false] {
                let folder = area.join(format!("bin_{bin}"));
                fs::create_dir_all(&folder).unwrap();
                let repo = fixture_repo(&folder);
                let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                    .trim()
                    .to_string();
                // `base` has another version of `a.txt` than the index: git restores it.
                git(&repo, &["update-index", "--skip-worktree", "a.txt"]);
                fs::write(repo.join("a.txt"), "my local settings\n").unwrap();
                let config = CtrlGitConfig {
                    discard_to_trash: bin,
                    ..test_config()
                };
                let mut d = Driver::open_with_config(&repo, config);
                d.settle_until_still();

                for path in ["a.txt", "dir/b.txt"] {
                    d.app.status_message = None;
                    d.app
                        .restore_file_version(base.clone(), path.to_string(), false);
                    // Both are asked about: `dir/b.txt` is changed, `a.txt` marked Skip
                    // Worktree.
                    confirm_restore(&mut d);
                    let said = status_text(&d.app);
                    assert!(said.starts_with(&format!("Restored '{path}'")), "{said}");
                    assert_eq!(
                        said.contains(bin_name),
                        bin,
                        "bin {bin}, {path}: \"{said}\""
                    );
                }
                assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "one\n");
                assert_eq!(fs::read_to_string(repo.join("dir/b.txt")).unwrap(), "bee\n");

                // Many files at once.
                fs::write(repo.join("a.txt"), "mine again\n").unwrap();
                fs::write(repo.join("dir/b.txt"), "bee again\n").unwrap();
                d.settle_until_still();
                let files: Vec<FileChange> = ["a.txt", "dir/b.txt"]
                    .into_iter()
                    .map(|path| FileChange {
                        path: path.to_string(),
                        status: "M".to_string(),
                        old_path: None,
                    })
                    .collect();
                let head = head_hash(&repo);
                d.app.restore_files_version(head, &files);
                confirm_restore(&mut d);
                let said = status_text(&d.app);
                assert!(said.starts_with("Restored 2 files"), "{said}");
                assert_eq!(said.contains(bin_name), bin, "bin {bin}: \"{said}\"");
            }
        }
    );
}

/// Waits for what a restore of `path` does, and checks it asks first: the question names the
/// file and its mark (`mark`). Cancelled, or answered with `answer`; returns the question.
fn the_restore_asks(d: &mut Driver, path: &str, mark: &str, answer: &str) -> String {
    d.run_until("the question or the restore", |app| {
        app.prompt_modal.is_some() || status_text(app).contains("Restored")
    });
    d.settle();
    let Some(PromptModal::DestructiveConfirm {
        action: action @ DestructiveAction::RestoreFile { .. },
        ..
    }) = d.app.prompt_modal.clone()
    else {
        panic!("restored without a question: \"{}\"", status_text(&d.app));
    };
    let (question, _) = crate::app::prompt_modal::destructive_question(&action);
    assert!(
        question.contains(&format!("'{path}'")) && question.contains(mark),
        "{question}"
    );
    d.click_label(answer);
    d.run_until("the answer", jobs_and_their_refresh_done);
    question
}

/// The roadmap's *Trovati dalla fase 4*, first point: a file marked *Skip Worktree* or *Assume
/// Unchanged* and changed on disk shows in no `git status`, so its restore asked nothing and
/// replaced the local version (into the bin with it on, lost with it off). Every way in asks
/// first, naming the file and its mark: the menu of a commit's file, the palette's version
/// shown and its *Take File Shown from Branch…*. From a branch with another version git takes
/// the mark off.
#[test]
fn e2e_restoring_a_file_marked_skip_worktree_or_assume_unchanged_asks_first() {
    run_isolated!(
        "e2e_restoring_a_file_marked_skip_worktree_or_assume_unchanged_asks_first",
        |area| {
            for (mark, flag, tag) in [
                ("Skip Worktree", "--skip-worktree", "S "),
                ("Assume Unchanged", "--assume-unchanged", "h "),
            ] {
                let folder = area.join(&flag[2..]);
                fs::create_dir_all(&folder).unwrap();
                let repo = fixture_repo(&folder);
                commit_on_branch(&repo, "topic", "a.txt");
                git(&repo, &["update-index", flag, "a.txt"]);
                let local = "my local settings\n";
                fs::write(repo.join("a.txt"), local).unwrap();
                assert_eq!(git_stdout(&repo, &["status", "--porcelain", "a.txt"]), "");
                let mut d = Driver::open(&repo);
                d.settle_until_still();

                // The menu of the file in a commit.
                open_commit(&mut d, "base");
                d.context_click_label("a.txt");
                d.click_label(file_tree::RESTORE_VERSION);
                the_restore_asks(&mut d, "a.txt", mark, "Cancel");
                assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), local);

                // The palette, for the version on screen.
                d.click_label("a.txt");
                d.run_until("the file of the commit", |app| {
                    app.inspector_state
                        .selected_file
                        .as_ref()
                        .is_some_and(|file| file.path == "a.txt")
                });
                palette_with(&mut d, "restore version shown");
                d.key(Key::Enter, Modifiers::NONE);
                the_restore_asks(&mut d, "a.txt", mark, "Cancel");
                assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), local);

                // Take File from Branch, answered.
                palette_with(&mut d, "take file shown");
                d.key(Key::Enter, Modifiers::NONE);
                assert_eq!(
                    d.app.command_palette.pick_kind,
                    Some(PickKind::TakeFileFrom)
                );
                d.type_text("topic");
                d.settle();
                d.key(Key::Enter, Modifiers::NONE);
                let question = the_restore_asks(&mut d, "a.txt", mark, "Restore file");
                assert!(question.contains("replaced all the same"), "{question}");
                assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "topic\n");
                let marks = git_stdout(&repo, &["ls-files", "-v", "a.txt"]);
                assert!(!marks.starts_with(tag), "{mark}: {marks}");
                assert!(staged_names(&repo).lines().any(|name| name == "a.txt"));
            }
        }
    );
}

/// RESTOREFILE-3 of the search for lost work: from a comparison, what stands where a file goes is in
/// none of its lists, and with the bin off it goes for good.
#[test]
fn changes_restore_file__e2e_a_folder_restored_names_what_stands_where_a_file_goes() {
    run_isolated!(
        "changes_restore_file__e2e_a_folder_restored_names_what_stands_where_a_file_goes",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "."]);
            fs::write(repo.join("dir/a.txt"), "one\n").unwrap();
            fs::write(repo.join("dir/c.txt"), "one\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "one"]);
            fs::write(repo.join("dir/a.txt"), "two\n").unwrap();
            fs::write(repo.join("dir/c.txt"), "two\n").unwrap();
            git(&repo, &["commit", "-qam", "two"]);
            fs::remove_file(repo.join("dir/a.txt")).unwrap();
            fs::create_dir(repo.join("dir/a.txt")).unwrap();
            fs::write(repo.join("dir/a.txt/notes.md"), "my notes\n").unwrap();

            let config = CtrlGitConfig {
                discard_to_trash: false,
                ..test_config()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            open_compare(&mut d);
            d.context_click_label("dir");
            d.click_label("Restore Folder as in 'HEAD~1' (2 files)");
            d.run_until("the question", |app| app.prompt_modal.is_some());
            d.settle();
            let asked = d.visible_labels().join("\n");
            assert!(
                asked.contains("It also replaces 'dir/a.txt/notes.md'"),
                "{asked}"
            );
            d.click_label("Cancel");
            d.settle();
            assert!(repo.join("dir/a.txt/notes.md").exists());
        }
    );
}

/// RESTOREFILE-6: a clean file is restored unasked, and one saved while that waits is not written over.
#[test]
fn changes_restore_file__e2e_a_file_saved_while_the_restore_waits_is_kept() {
    run_isolated!(
        "changes_restore_file__e2e_a_file_saved_while_the_restore_waits_is_kept",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            let (go, wait) = std::sync::mpsc::channel::<()>();
            d.app.queue_local_job("Something slow", None, move |_| {
                let _ = wait.recv();
                Ok("Done".into())
            });
            d.app.restore_file_version(base, "a.txt".into(), false);
            d.run_until("the restore behind it", |app| app.local_jobs_pending == 2);
            assert!(d.app.prompt_modal.is_none(), "a clean file asks nothing");
            fs::write(repo.join("a.txt"), "saved while it waited\n").unwrap();
            go.send(()).unwrap();
            d.run_until("both", |app| app.local_jobs_pending == 0);
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "saved while it waited\n"
            );
            let said = d.app.status_message.clone().map(|(said, _)| said);
            assert!(
                said.as_ref()
                    .is_some_and(|said| said.contains("'a.txt' has uncommitted changes now")),
                "{said:?}"
            );
        }
    );
}
