//! Review 2026-11-16, user flows (d): exploratory tests, removed after the review.

use super::*;

/// Notes of the walk, kept beside the review (a child's output is shown only when it fails).
macro_rules! note {
    ($($arg:tt)*) => {{
        use std::io::Write;
        let line = format!($($arg)*);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("/tmp/claude-1000/-home-headless-Work-ctrlgit/0f788a76-78f7-4bb4-8b08-b2a581e43c7c/scratchpad/notes.txt")
        {
            let _ = writeln!(file, "{line}");
        }
        eprintln!("{line}");
    }};
}
use crate::inspector::file_tree;
use crate::modals::command_palette::{PaletteCommand, PaletteMode, PickKind};

#[allow(dead_code)]
fn status(d: &Driver) -> String {
    d.app
        .status_message
        .as_ref()
        .map(|(m, _)| m.clone())
        .unwrap_or_default()
}

fn commit_file(repo: &Path, file: &str, text: &str, message: &str) {
    if let Some(parent) = repo.join(file).parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(repo.join(file), text).unwrap();
    git(repo, &["add", "--", file]);
    git(repo, &["commit", "-qm", message]);
}

fn palette_with(d: &mut Driver, query: &str) {
    d.key(
        Key::P,
        Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        },
    );
    assert!(d.app.command_palette.is_open, "{:?}", d.visible_labels());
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

/// Every checkbox of Clean Up: merged, gone (merged and not), the current branch, a branch in
/// another worktree, main as main line, a branch merged into HEAD but ahead of its upstream.
#[test]
fn flows_d_clean_up_every_kind_of_branch() {
    run_isolated!("flows_d_clean_up_every_kind_of_branch", |area| {
        let (origin, me) = origin_and_clone(area, "me");
        git(&me, &["checkout", "-q", "-b", "develop"]);
        commit_file(&me, "d.txt", "d\n", "develop work");
        git(&me, &["branch", "merged", "main"]);
        // ahead: pushed, then one more commit not pushed, merged into develop.
        git(&me, &["checkout", "-q", "-b", "ahead", "main"]);
        commit_file(&me, "ah1.txt", "1\n", "ahead one");
        git(&me, &["push", "-q", "-u", "origin", "ahead"]);
        commit_file(&me, "ah2.txt", "2\n", "ahead two");
        // gone_merged: pushed, merged, deleted on the remote.
        git(&me, &["checkout", "-q", "-b", "gone_merged", "main"]);
        commit_file(&me, "gm.txt", "gm\n", "gone merged");
        git(&me, &["push", "-q", "-u", "origin", "gone_merged"]);
        // gone_unmerged: pushed, deleted on the remote, not merged.
        git(&me, &["checkout", "-q", "-b", "gone_unmerged", "main"]);
        commit_file(&me, "gu.txt", "gu\n", "gone unmerged");
        git(&me, &["push", "-q", "-u", "origin", "gone_unmerged"]);
        git(&me, &["checkout", "-q", "develop"]);
        git(
            &me,
            &["merge", "-q", "--no-ff", "-m", "merge ahead", "ahead"],
        );
        git(
            &me,
            &[
                "merge",
                "-q",
                "--no-ff",
                "-m",
                "merge gone_merged",
                "gone_merged",
            ],
        );
        git(&origin, &["branch", "-D", "gone_merged", "gone_unmerged"]);
        git(&me, &["fetch", "-q", "--prune"]);
        git(&me, &["branch", "wt", "main"]);
        let wt_dir = area.join("wt");
        git(
            &me,
            &["worktree", "add", "-q", wt_dir.to_str().unwrap(), "wt"],
        );
        fs::write(me.join("scratch.txt"), "a change\n").unwrap();
        let before = local_branches(&me);
        let mut d = Driver::open(&me);

        d.context_click_label("LOCAL section");
        d.click_label(crate::sidebar::CLEAN_UP_BRANCHES);
        d.run_until("the clean-up dialog", |app| {
            matches!(app.prompt_modal, Some(PromptModal::CleanUpBranches(_)))
        });
        d.settle_until_still();
        let labels = d.visible_labels();
        note!("DIALOG: {labels:?}");
        assert_eq!(d.dialog_title().as_deref(), Some("Clean Up Branches"));
        for name in ["merged", "ahead", "gone_merged", "gone_unmerged", "main"] {
            assert!(d.has(name), "{name} missing: {labels:?}");
        }
        assert!(
            d.has_text_starting_with("Kept, checked out in another worktree: wt"),
            "{labels:?}"
        );
        assert_eq!(d.toggled("merged"), Some(true));
        assert_eq!(d.toggled("main"), Some(false), "main line unticked");
        assert_eq!(d.toggled("gone_unmerged"), Some(false));
        let used = d.exercise_window("Clean Up Branches", &[]);
        note!("exercised {used} controls");
        assert!(used >= 5);
        // Back to what it was after the exercise: each checkbox clicked twice.
        assert_eq!(d.toggled("merged"), Some(true));

        // Esc cancels.
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(d.app.prompt_modal.is_none());
        assert_eq!(local_branches(&me), before);

        // Open again, delete what is ticked.
        d.app
            .execute_palette_command(PaletteCommand::CleanUpBranches);
        d.run_until("the clean-up dialog again", |app| {
            matches!(app.prompt_modal, Some(PromptModal::CleanUpBranches(_)))
        });
        d.settle_until_still();
        let delete = d
            .visible_labels()
            .into_iter()
            .find(|l| l.starts_with("Delete ") && l.contains("Branch"))
            .expect("delete button");
        note!("BUTTON: {delete}");
        d.click_label(&delete);
        d.run_until("the clean-up to run", |app| app.local_jobs_pending == 0);
        d.settle_until_still();
        let after = local_branches(&me);
        note!("AFTER: {after:?}; status: {}", status(&d));
        assert!(after.contains(&"develop".to_string()));
        assert!(after.contains(&"main".to_string()));
        assert!(after.contains(&"wt".to_string()));
        assert!(after.contains(&"gone_unmerged".to_string()));
        assert!(!after.contains(&"merged".to_string()));
        assert!(!after.contains(&"gone_merged".to_string()));
        // 'ahead' was ticked as merged into develop: did git delete it, and what was said?
        let st = status(&d);
        if after.contains(&"ahead".to_string()) {
            assert!(st.contains("ahead"), "ahead kept but not said: {st}");
        }
        // The sidebar follows.
        d.run_until("the sidebar to lose the branches", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.branches.iter().any(|b| b.name == "merged"))
        });
    });
}

/// Palette Pick mode: typing filters, nothing matching + Enter does nothing, Esc leaves
/// without running; an unavailable command says why and stays open.
#[test]
fn flows_d_palette_pick_mode_esc_and_typing() {
    run_isolated!("flows_d_palette_pick_mode_esc_and_typing", |area| {
        let (_origin, me) = origin_and_clone(area, "me");
        git(&me, &["checkout", "-q", "-b", "topic"]);
        commit_file(&me, "t.txt", "t\n", "topic work");
        git(&me, &["push", "-q", "origin", "topic"]);
        git(&me, &["checkout", "-q", "main"]);
        fs::write(me.join("scratch.txt"), "x\n").unwrap();
        let mut d = Driver::open(&me);
        d.run_until("remote branches", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.remote_branches.iter().any(|b| b.name == "origin/topic"))
        });
        open_commit(&mut d, "base");
        let selected = d.app.commit_detail.as_ref().map(|c| c.hash.clone());

        // The palette, typed: Set Upstream for main.
        palette_with(&mut d, "set upstream");
        note!(
            "PALETTE query {:?} rows {:?}",
            d.app.command_palette.query,
            d.app
                .command_palette
                .matching_commands
                .iter()
                .take(4)
                .map(|r| (r.command.title(), r.unavailable))
                .collect::<Vec<_>>()
        );
        let first_row = d.app.command_palette.matching_commands.first().map(|r| r.command);
        let unset_first = first_row == Some(PaletteCommand::UnsetUpstream);
        note!("'set upstream' typed: first row is Unset Upstream: {unset_first}");
        d.key(Key::Escape, Modifiers::NONE);
        d.app.execute_palette_command(PaletteCommand::SetUpstream);
        d.settle();
        note!(
            "AFTER ENTER open {} mode {:?} notice {:?} status {}",
            d.app.command_palette.is_open,
            d.app.command_palette.mode,
            d.app.command_palette.notice,
            status(&d)
        );
        assert_eq!(d.app.command_palette.mode, PaletteMode::Pick);
        assert_eq!(d.app.command_palette.pick_kind, Some(PickKind::SetUpstream));
        assert!(
            d.has("Upstream of 'main' (nothing is pushed)"),
            "{:?}",
            d.visible_labels()
        );
        d.type_text("zzzz");
        d.settle();
        assert!(
            d.app.command_palette.matching_picks.is_empty(),
            "{:?}",
            d.visible_labels()
        );
        d.key(Key::Enter, Modifiers::NONE);
        d.settle();
        d.run_until("nothing to run", |app| app.local_jobs_pending == 0);
        assert_eq!(
            git_stdout(&me, &["rev-parse", "--abbrev-ref", "main@{upstream}"]).trim(),
            "origin/main"
        );
        // Esc leaves.
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(!d.app.command_palette.is_open);
        assert_eq!(
            d.app.commit_detail.as_ref().map(|c| c.hash.clone()),
            selected,
            "Esc of the palette also cleared the commit shown"
        );
        assert_eq!(
            git_stdout(&me, &["rev-parse", "--abbrev-ref", "main@{upstream}"]).trim(),
            "origin/main"
        );

        // Typing a part and Enter picks the match.
        d.app.execute_palette_command(PaletteCommand::SetUpstream);
        d.settle();
        d.type_text("topic");
        d.settle();
        d.key(Key::Enter, Modifiers::NONE);
        d.run_until("main to track origin/topic", |app| {
            app.repo_state.as_ref().is_some_and(|r| {
                r.branches.iter().any(|b| {
                    b.name == "main"
                        && b.upstream
                            .as_ref()
                            .is_some_and(|u| u.name == "origin/topic")
                })
            })
        });
        assert_eq!(
            git_stdout(&me, &["rev-parse", "--abbrev-ref", "main@{upstream}"]).trim(),
            "origin/topic"
        );

        // Unavailable command: its reason, palette stays open.
        d.app.execute_palette_command(PaletteCommand::UnsetUpstream);
        d.run_until("unset", |app| {
            app.local_jobs_pending == 0
                && app.repo_state.as_ref().is_some_and(|r| {
                    r.branches
                        .iter()
                        .any(|b| b.name == "main" && b.upstream.is_none())
                })
        });
        palette_with(&mut d, "unset upstream");
        note!("UNAVAILABLE: {:?}", d.visible_labels());
        d.key(Key::Enter, Modifiers::NONE);
        d.settle();
        assert!(
            d.app.command_palette.is_open,
            "an unavailable command closes the palette"
        );
        assert!(
            d.has_text_starting_with("The current branch has no upstream"),
            "reason not said: {:?}",
            d.visible_labels()
        );
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(!d.app.command_palette.is_open);
        assert!(!unset_first, "typing 'set upstream' and Enter runs Unset Upstream");
    });
}

/// Restore This Version of files whose names have spaces, unicode, a leading dash and brackets.
#[test]
fn flows_d_restore_awkward_names() {
    run_isolated!("flows_d_restore_awkward_names", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "T"]);
        git(&repo, &["config", "user.email", "t@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        let names = ["my file.txt", "ünï cödé.txt", "-dash.txt", "[x].txt"];
        for name in names {
            fs::write(repo.join(name), "old\n").unwrap();
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "base"]);
        for name in names {
            fs::write(repo.join(name), "new\n").unwrap();
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "second"]);
        fs::write(repo.join("scratch.txt"), "x\n").unwrap();
        let repo = canonical_path(&repo).unwrap();
        let mut d = Driver::open(&repo);
        open_commit(&mut d, "base");
        for name in names {
            d.context_click_label(name);
            d.click_label(file_tree::RESTORE_VERSION);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "{name}: asked");
            d.run_until("the restore", |app| app.local_jobs_pending == 0);
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join(name)).unwrap(),
                "old\n",
                "{name}: status {}",
                status(&d)
            );
            assert!(
                git_stdout(&repo, &["diff", "--cached", "--name-only", "-z"])
                    .split('\0')
                    .any(|p| p == name),
                "{name} not staged"
            );
        }
    });
}

/// Lost commits: a branch deleted with -D that was never checked out, a dropped stash with
/// untracked files; brought back with Create Branch and Restore to Stash List.
#[test]
fn flows_d_lost_commits_brought_back() {
    run_isolated!("flows_d_lost_commits_brought_back", |area| {
        let repo = fixture_repo(area);
        // A commit on a branch never checked out, then the branch deleted with -D.
        let tree = git_stdout(&repo, &["rev-parse", "HEAD^{tree}"]).trim().to_string();
        let lost = git_stdout(
            &repo,
            &["commit-tree", &tree, "-p", "HEAD", "-m", "lost work on side"],
        )
        .trim()
        .to_string();
        git(&repo, &["update-ref", "refs/heads/side", &lost]);
        git(&repo, &["branch", "-D", "side"]);
        // A stash with an untracked file, dropped.
        fs::write(repo.join("untracked.txt"), "u\n").unwrap();
        git(&repo, &["stash", "push", "-q", "-u", "-m", "with untracked"]);
        let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"]).trim().to_string();
        git(&repo, &["stash", "drop", "-q"]);
        fs::write(repo.join("a.txt"), "changed\n").unwrap();
        let mut d = Driver::open(&repo);

        palette_with(&mut d, "find lost commits");
        d.key(Key::Enter, Modifiers::NONE);
        assert_eq!(d.app.active_tab, AppTab::Reflog);
        d.run_until("the search", |app| {
            app.reflog_state.lost.is_none() && app.reflog_state.entries.len() >= 2
        });
        d.settle_until_still();
        let labels = d.visible_labels();
        note!("LOST: {labels:?}");
        let hashes: Vec<String> = d
            .app
            .reflog_state
            .entries
            .iter()
            .map(|e| e.full_hash.clone())
            .collect();
        assert!(hashes.contains(&lost), "{hashes:?}");
        assert!(hashes.contains(&stash), "{hashes:?}");
        assert!(d.has("lost work on side"));

        // Create Branch at this Entry.
        d.context_click_label("lost work on side");
        d.click_label("Create Branch at this Entry...");
        d.settle();
        assert!(
            matches!(d.app.prompt_modal, Some(PromptModal::CreateBranch { .. })),
            "{:?}",
            d.visible_labels()
        );
        d.type_text("rescued");
        d.key(Key::Enter, Modifiers::NONE);
        d.run_until("the branch", |app| {
            app.local_jobs_pending == 0
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.branches.iter().any(|b| b.name == "rescued"))
        });
        assert_eq!(
            git_stdout(&repo, &["rev-parse", "rescued"]).trim(),
            lost.as_str()
        );
        d.settle_until_still();
        note!("AFTER BRANCH: tab {:?} {:?}", d.app.active_tab, d.visible_labels());
        let still_listed = d
            .app
            .reflog_state
            .entries
            .iter()
            .any(|e| e.full_hash == lost);
        note!("rescued still listed as lost: {still_listed}");
        // Back to the list of lost commits.
        if d.app.active_tab != AppTab::Reflog {
            d.app.active_tab = AppTab::Reflog;
            d.settle_until_still();
        }
        let still_listed = d
            .app
            .reflog_state
            .entries
            .iter()
            .any(|e| e.full_hash == lost);

        // The stash.
        d.context_click_label("On main: with untracked");
        d.click_label(crate::app::reflog_view::RESTORE_STASH);
        d.run_until("the stash back", |app| app.local_jobs_pending == 0);
        assert_eq!(git_stdout(&repo, &["rev-parse", "stash@{0}"]).trim(), stash);
        assert_eq!(
            git_stdout(&repo, &["stash", "list", "--format=%gs"]).trim(),
            "On main: with untracked"
        );
        git(&repo, &["checkout", "--", "a.txt"]);
        git(&repo, &["stash", "pop", "-q"]);
        assert!(repo.join("untracked.txt").exists());
        assert!(
            !still_listed,
            "a commit on a branch now is still listed as lost"
        );
    });
}

/// The commit box: template with comments and CRLF, ↑ in the description, amend with
/// co-authors twice.
#[test]
fn flows_d_commit_box_template_crlf_arrows_amend_coauthors() {
    run_isolated!(
        "flows_d_commit_box_template_crlf_arrows_amend_coauthors",
        |area| {
            let repo = fixture_repo(area);
            fs::write(
                repo.join(".git/gitmessage"),
                "# Comment first\r\nPROJ-: \r\n\r\n# between\r\nWhy:\r\n\r\n\r\n",
            )
            .unwrap();
            git(&repo, &["config", "commit.template", ".git/gitmessage"]);
            git(
                &repo,
                &[
                    "-c",
                    "user.name=Ada Lovelace",
                    "-c",
                    "user.email=ada@example.com",
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "by ada",
                ],
            );
            let mut d = Driver::open_trusted(&repo);
            d.click_label("Changes");
            d.run_until("the template", |app| {
                app.inspector_state.commit_message == "PROJ-:"
            });
            assert_eq!(d.app.inspector_state.commit_description, "Why:");

            // Amend from the untouched template: the last message.
            d.click_label("Amend");
            d.run_until("the last message", |app| {
                app.inspector_state.commit_message == "by ada"
            });
            // Co-author twice: added once.
            for _ in 0..2 {
                d.app.execute_palette_command(PaletteCommand::AddCoAuthor);
                d.run_until("authors", |app| app.command_palette.is_open);
                d.settle();
                note!("PICK: {:?}", d.visible_labels());
                d.type_text("ada");
                d.key(Key::Enter, Modifiers::NONE);
                d.settle();
            }
            note!("DESC: {:?}", d.app.inspector_state.commit_description);
            assert!(!d.app.command_palette.is_open);
            // Leave amend: what was written before comes back?
            d.click_label("Amend");
            d.settle();
            note!(
                "AFTER AMEND OFF: {:?} / {:?}",
                d.app.inspector_state.commit_message, d.app.inspector_state.commit_description
            );
        }
    );
}

/// Compare: a folder with a renamed file, a file with local changes and one with staged
/// changes, restored as the older side has them.
#[test]
fn flows_d_compare_restore_folder_with_rename_and_changes() {
    run_isolated!(
        "flows_d_compare_restore_folder_with_rename_and_changes",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(repo.join("dir")).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            for (k, v) in [
                ("user.name", "T"),
                ("user.email", "t@example.invalid"),
                ("core.autocrlf", "false"),
            ] {
                git(&repo, &["config", k, v]);
            }
            fs::write(
                repo.join("dir/old name.txt"),
                "a long enough file\nto be found\nas a rename\nby git\n",
            )
            .unwrap();
            fs::write(repo.join("dir/b.txt"), "b1\n").unwrap();
            fs::write(repo.join("dir/c.txt"), "c1\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "first"]);
            git(&repo, &["mv", "dir/old name.txt", "dir/new name.txt"]);
            fs::write(repo.join("dir/b.txt"), "b2\n").unwrap();
            fs::write(repo.join("dir/c.txt"), "c2\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "second"]);
            // Local: b unstaged edit, c staged edit.
            fs::write(repo.join("dir/b.txt"), "b local\n").unwrap();
            fs::write(repo.join("dir/c.txt"), "c staged\n").unwrap();
            git(&repo, &["add", "dir/c.txt"]);
            let repo = canonical_path(&repo).unwrap();

            let mut d = Driver::open(&repo);
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            open_compare(&mut d);
            d.settle_until_still();
            note!("COMPARE: {:?}", d.visible_labels());
            d.context_click_label("dir");
            let entry = d
                .visible_labels()
                .into_iter()
                .find(|l| l.starts_with("Restore Folder as in 'HEAD~1'"))
                .expect("restore folder entry");
            note!("ENTRY: {entry}");
            d.click_label(&entry);
            d.settle();
            note!("CONFIRM: {:?}", d.visible_labels());
            let Some(PromptModal::DestructiveConfirm {
                action: DestructiveAction::RestoreFiles { paths, .. },
            }) = &d.app.prompt_modal
            else {
                panic!("not asked: {:?}", d.app.prompt_modal.is_some());
            };
            note!("PATHS: {paths:?}");
            d.click_label("Restore files");
            d.run_until("the restore", |app| app.local_jobs_pending == 0);
            d.settle_until_still();
            note!("STATUS: {}", status(&d));
            assert_eq!(fs::read_to_string(repo.join("dir/b.txt")).unwrap(), "b1\n");
            assert_eq!(fs::read_to_string(repo.join("dir/c.txt")).unwrap(), "c1\n");
            assert!(repo.join("dir/old name.txt").exists(), "old name not back");
            assert!(!repo.join("dir/new name.txt").exists(), "new name left");
            let st = git_stdout(&repo, &["status", "--porcelain"]);
            note!("GIT STATUS:\n{st}");
            assert!(!st.lines().any(|l| l.starts_with(" M") || l.starts_with("MM")), "{st}");
        }
    );
}

/// Restore during a merge stopped at a conflict: a clean file from a commit is restored, the
/// conflicted file is refused with a reason.
#[test]
fn flows_d_restore_during_a_merge() {
    run_isolated!("flows_d_restore_during_a_merge", |area| {
        let repo = merge_conflict_repo(area);
        let files = git_stdout(&repo, &["ls-files"]);
        note!("FILES: {files}");
        let mut d = Driver::open(&repo);
        d.run_until("the merge", in_merge_with_conflicts);
        d.settle_until_still();
        let subjects = git_stdout(&repo, &["log", "--format=%s", "--all"]);
        note!("SUBJECTS: {subjects}");
        let base = git_stdout(&repo, &["rev-parse", "HEAD~1"]).trim().to_string();
        d.app.select_commit(base.clone());
        d.run_until("the commit detail", |app| {
            app.commit_detail.as_ref().is_some_and(|c| c.hash == base)
        });
        d.settle_until_still();
        note!("COMMIT: {:?}", d.visible_labels());
        d.context_click_label("conflict.txt");
        d.click_label(file_tree::RESTORE_VERSION);
        d.settle();
        note!("ASK: {:?} {:?}", d.app.prompt_modal.is_some(), d.visible_labels());
        if d.app.prompt_modal.is_some() {
            d.click_label("Restore file");
        }
        d.run_until("the restore", |app| app.local_jobs_pending == 0);
        d.settle();
        let st = status(&d);
        note!("STATUS: {st}");
        assert!(st.contains("in conflict"), "{st}");
        assert!(has_unmerged_files(&repo), "the conflict is still there");
        assert!(git_output_ok(&repo, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]));
    });
}

/// Restored tabs: the folder of the tab shown last deleted entirely.
#[test]
fn flows_d_restored_tabs_with_the_shown_one_deleted() {
    run_isolated!("flows_d_restored_tabs_with_the_shown_one_deleted", |area| {
        let repo = fixture_repo(area);
        let new_repo = |name: &str| {
            let path = area.join(name);
            fs::create_dir_all(&path).unwrap();
            git(&path, &["init", "-q", "-b", "main"]);
            canonical_path(&path).unwrap().to_string_lossy().into_owned()
        };
        let (second, third) = (new_repo("second"), new_repo("third"));
        let first = canonical_path(&repo).unwrap().to_string_lossy().into_owned();
        let mut d = Driver::open(&repo);
        d.app.open_repository(second.clone());
        d.settle();
        d.app.open_repository(third.clone());
        d.settle();
        assert_eq!(d.app.repo_root, third);
        drop(d);
        fs::remove_dir_all(&third).unwrap();
        let saved = ctrlgit_core::config::load_config();
        note!("SAVED TABS: {:?} last: {:?}", saved.open_repo_tabs, saved.last_opened_repo);
        let ctx = egui::Context::default();
        let mut app = CtrlGitApp::from_context(&ctx, None, saved);
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while app.trust_check.is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
            app.take_trust_check();
        }
        note!(
            "TABS {:?} ROOT {:?} STATUS {:?}",
            app.open_repo_tabs, app.repo_root, app.status_message
        );
        assert_eq!(app.open_repo_tabs, [first.clone(), second.clone()]);
        assert!(
            app.repo_root == first || app.repo_root == second,
            "shown: {:?}",
            app.repo_root
        );
    });
}

/// Drops: a non-repository folder, a file, the `.git` folder, a bare repository, a
/// repository while Clean Up is open.
#[test]
fn flows_d_drops() {
    run_isolated!("flows_d_drops", |area| {
        let (origin, me) = origin_and_clone(area, "me");
        git(&me, &["branch", "merged"]);
        fs::write(me.join("scratch.txt"), "x\n").unwrap();
        let other = fixture_repo(area);
        let mut d = Driver::open(&me);
        let root = d.app.repo_root.clone();

        d.drop_paths(&[me.join(".git")]);
        d.settle();
        note!("DOT GIT: root {} status {}", d.app.repo_root, status(&d));
        d.drop_paths(&[origin.clone()]);
        d.settle();
        note!("BARE: root {} status {} tabs {:?}", d.app.repo_root, status(&d), d.app.open_repo_tabs);
        if d.app.repo_root != root {
            d.app.switch_to_repo_tab(0);
            d.settle();
        }

        // Clean Up open, then a repository dropped.
        d.app
            .execute_palette_command(PaletteCommand::CleanUpBranches);
        d.run_until("the clean-up dialog", |app| {
            matches!(app.prompt_modal, Some(PromptModal::CleanUpBranches(_)))
        });
        d.drop_paths(&[other.clone()]);
        d.settle_until_still();
        note!(
            "AFTER DROP: root {} modal {} status {}",
            d.app.repo_root,
            d.app.prompt_modal.is_some(),
            status(&d)
        );
    });
}

/// Small windows: Clean Up and the palette's Pick mode at 640×420.
#[test]
fn flows_d_small_windows() {
    run_isolated!("flows_d_small_windows", |area| {
        let (_origin, me) = origin_and_clone(area, "me");
        for i in 0..20 {
            git(&me, &["branch", &format!("merged-branch-with-a-long-name-{i:02}")]);
        }
        fs::write(me.join("scratch.txt"), "x\n").unwrap();
        let mut d = Driver::open(&me);
        d.viewport = vec2(640.0, 420.0);
        d.settle_until_still();
        d.app
            .execute_palette_command(PaletteCommand::CleanUpBranches);
        d.run_until("the clean-up dialog", |app| {
            matches!(app.prompt_modal, Some(PromptModal::CleanUpBranches(_)))
        });
        d.settle_until_still();
        let labels = d.visible_labels();
        note!("SMALL CLEANUP: {labels:?}");
        let (rect, _) = d.window("Clean Up Branches").expect("window");
        note!("RECT: {rect:?}");
        assert!(d.has("Delete 20 Branches"), "delete button not visible: {labels:?}");
        assert!(d.has("Cancel (Esc)"), "{labels:?}");
        let problems = d.layout_problems();
        note!("PROBLEMS: {problems:?}");
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();

        d.app.execute_palette_command(PaletteCommand::SetUpstream);
        d.settle_until_still();
        note!("SMALL PICK: {:?}", d.visible_labels());
        assert!(d.has("origin/main"), "{:?}", d.visible_labels());
        assert!(
            rect.top() >= 0.0 && rect.bottom() <= 420.0 + 0.5 && rect.right() <= 640.0 + 0.5,
            "dialog outside the window: {rect:?}"
        );
    });
}

/// The palette opened over a dialog, then Esc: only the palette closes.
#[test]
fn flows_d_palette_over_a_dialog() {
    run_isolated!("flows_d_palette_over_a_dialog", |area| {
        let (_origin, me) = origin_and_clone(area, "me");
        git(&me, &["branch", "merged"]);
        fs::write(me.join("scratch.txt"), "x\n").unwrap();
        let mut d = Driver::open(&me);
        d.app
            .execute_palette_command(PaletteCommand::CleanUpBranches);
        d.run_until("the clean-up dialog", |app| {
            matches!(app.prompt_modal, Some(PromptModal::CleanUpBranches(_)))
        });
        d.settle_until_still();
        d.key(
            Key::P,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        );
        note!("PALETTE OPEN OVER DIALOG: {}", d.app.command_palette.is_open);
        if d.app.command_palette.is_open {
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(!d.app.command_palette.is_open);
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::CleanUpBranches(_))),
                "Esc of the palette also closed the dialog under it"
            );
        }
    });
}
