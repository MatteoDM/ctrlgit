//! Rebase, reset, revert, cherry-pick, reword, bisect, undo and redo.

use super::*;

#[test]
fn e2e_cherry_pick_without_prompt_applies_right_away() {
    run_isolated!(
        "e2e_cherry_pick_without_prompt_applies_right_away",
        |area| {
            let repo = fixture_repo(area);
            // The working-tree edit comes along; the cherry-pick runs with --autostash.
            git(&repo, &["switch", "-q", "-c", "side", "HEAD~1"]);
            let mut d = Driver::open(&repo);
            let second = git_stdout(&repo, &["rev-parse", "main"]).trim().to_string();

            d.app.open_cherry_pick_editor(std::slice::from_ref(&second));
            d.settle();
            assert!(d.app.rebase_editor.is_some(), "prompted by default");
            d.app.rebase_editor = None;

            d.app.config.cherry_pick_prompt_confirmation = false;
            d.app.open_cherry_pick_editor(std::slice::from_ref(&second));
            d.settle();
            assert!(
                d.app.rebase_editor.is_none(),
                "no editor when the prompt is off"
            );
            d.run_until("the cherry-pick", |app| {
                !app.git_action_running() && app.local_jobs_pending == 0
            });
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).expect("read a.txt"),
                "one\ntwo\n"
            );
        },
    );
}

#[test]
fn e2e_amend_starts_from_the_last_message_and_warns_when_pushed() {
    run_isolated!(
        "e2e_amend_starts_from_the_last_message_and_warns_when_pushed",
        |area| {
            // Amend used to start from an empty box, and whatever was typed replaced the message.
            let repo = fixture_repo(area);
            git(
                &repo,
                &["commit", "-q", "--amend", "-m", "second\n\nWhy it changed"],
            );
            git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
            let warning = "The last commit is already pushed: amending it will need a force push.";
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.click_label("Amend");
            d.settle();
            assert_eq!(d.app.inspector_state.commit_message, "second");
            assert_eq!(d.app.inspector_state.commit_description, "Why it changed");
            assert!(d.has(warning), "no warning that the commit is pushed");

            d.click_label("Amend");
            d.settle();
            assert_eq!(d.app.inspector_state.commit_message, "");
            assert_eq!(d.app.inspector_state.commit_description, "");
            assert!(!d.has(warning));
        },
    );
}

#[test]
fn e2e_graph_soft_reset_moves_the_branch_and_keeps_changes_staged() {
    run_isolated!(
        "e2e_graph_soft_reset_moves_the_branch_and_keeps_changes_staged",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);

            d.context_click_label("base");
            d.click_label("\u{E038} Reset 'main' to Here");
            d.click_label("Soft Reset (Keep Changes Staged)");
            d.run_until("the reset changes to show as staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.len() == 2)
            });
            assert_eq!(head_hash(&repo), base);
            let staged = git_stdout(&repo, &["diff", "--cached", "--name-only"]);
            assert!(
                staged.lines().any(|l| l == "a.txt") && staged.lines().any(|l| l == "dir/c.txt")
            );
        },
    );
}

#[test]
fn e2e_hard_reset_is_cancelled_and_then_confirmed() {
    run_isolated!("e2e_hard_reset_is_cancelled_and_then_confirmed", |area| {
        let repo = fixture_repo(area);
        let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
            .trim()
            .to_string();
        let second = head_hash(&repo);
        let mut d = Driver::open(&repo);

        d.context_click_label("base");
        d.click_label("\u{E038} Reset 'main' to Here");
        d.click_label("Hard Reset (Discard Changes)…");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::DestructiveConfirm {
                action: DestructiveAction::HardReset { .. },
                ..
            })
        ));
        d.click_label("Cancel");
        assert_eq!(head_hash(&repo), second);

        d.context_click_label("base");
        d.click_label("\u{E038} Reset 'main' to Here");
        d.click_label("Hard Reset (Discard Changes)…");
        d.click_label("Hard Reset");
        d.run_until("the reset to finish", |app| {
            app.prompt_modal.is_none() && app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
        });
        assert_eq!(head_hash(&repo), base);
        assert_eq!(git_stdout(&repo, &["status", "--porcelain"]).trim(), "");
    });
}

/// What the tests' bin holds: the content of each file moved there, sorted.
fn binned_contents() -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|operation| fs::read_dir(operation.path()).into_iter().flatten())
        .flatten()
        .map(|item| fs::read_to_string(item.path()).unwrap_or_default())
        .collect();
    found.sort();
    found
}

/// Opens the Hard Reset's confirmation to `hash` and waits for the guard's read: the
/// confirmation, as the graph and the reflog open it (`request_destructive`).
fn ask_hard_reset(d: &mut Driver, hash: &str) -> prompt_modal::GuardPreview {
    d.app.request_destructive(DestructiveAction::HardReset {
        hash: hash.to_string(),
    });
    d.settle();
    match d.app.prompt_modal.clone() {
        Some(PromptModal::DestructiveConfirm {
            action: DestructiveAction::HardReset { .. },
            read: GuardRead::Read(Ok(read)),
        }) => read,
        other => panic!("the reset's question, read: {other:?}"),
    }
}

/// The Hard Reset's question reads the working tree's guard (the restructuring's residues, phase
/// 2b): it opens with its text, its button off while the read is on its way; once read it names
/// every file the reset throws away and says they go to the bin, and that Undo puts the commits
/// back but not those changes. Cancel touches nothing; confirmed, the files are in the bin and the
/// branch at the commit.
#[test]
fn e2e_hard_reset_confirmation_waits_for_the_guard_and_names_what_goes_to_the_bin() {
    run_isolated!(
        "e2e_hard_reset_confirmation_waits_for_the_guard_and_names_what_goes_to_the_bin",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let second = head_hash(&repo);
            fs::write(repo.join("new.txt"), "staged as new\n").expect("write new.txt");
            git(&repo, &["add", "new.txt"]);
            let bin = ctrlgit_core::trash::bin_name();
            let mut d = Driver::open(&repo);

            // While the read is on its way (one whose answer never comes), the button is off.
            d.app.prompt_modal = Some(PromptModal::DestructiveConfirm {
                action: DestructiveAction::HardReset { hash: base.clone() },
                read: GuardRead::Reading(u64::MAX),
            });
            d.settle();
            assert!(
                d.has("Checking what the reset throws away\u{2026}"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.enabled("Hard Reset"), Some(false));
            d.click_label("Hard Reset");
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "the click went through");
            d.click_label("Cancel");
            d.settle();
            assert_eq!(head_hash(&repo), second);

            // From the graph's menu: read, the files named, the button on.
            d.context_click_label("base");
            d.click_label("\u{E038} Reset 'main' to Here");
            d.click_label("Hard Reset (Discard Changes)…");
            d.settle();
            let Some(PromptModal::DestructiveConfirm {
                read: GuardRead::Read(Ok(read)),
                ..
            }) = d.app.prompt_modal.clone()
            else {
                panic!("not read: {:?}", d.app.prompt_modal);
            };
            assert_eq!(read.preview.lost, ["dir/b.txt", "new.txt"], "{read:?}");
            let labels = d.visible_labels();
            assert!(
                labels.iter().any(|label| label.contains(&format!(
                    "Thrown away, as no commit holds them (2 files). They go to the {bin} first"
                )) && label.contains("\n    dir/b.txt")
                    && label.contains("\n    new.txt")),
                "{labels:?}"
            );
            assert!(
                labels.iter().any(|label| label
                    .contains("Undo puts those commits back, not the changes thrown away.")),
                "{labels:?}"
            );
            assert_eq!(d.enabled("Hard Reset"), Some(true));
            d.exercise_window("Hard Reset", &[]);

            // Cancel touches nothing.
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(head_hash(&repo), second);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).ok().as_deref(),
                Some("bee changed\n")
            );
            assert!(binned_contents().is_empty());

            // Confirmed: the files in the bin, the branch at the commit.
            ask_hard_reset(&mut d, &base);
            d.click_label("Hard Reset");
            d.run_until("the reset and its refresh", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(
                status.starts_with(&format!("Reset (hard) to {}", &base[..7]))
                    && status.contains(bin),
                "{status}"
            );
            assert_eq!(head_hash(&repo), base);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).ok().as_deref(),
                Some("bee\n")
            );
            assert!(!repo.join("new.txt").exists());
            assert_eq!(binned_contents(), ["bee changed\n", "staged as new\n"]);
        }
    );
}

/// The reflog's *Hard Reset* opens the same question as the graph's: read, the file named, the
/// reset as asked (counter-review of phase 2b: only the graph's entry had an e2e).
#[test]
fn e2e_hard_reset_from_the_reflog_asks_the_same_question() {
    run_isolated!(
        "e2e_hard_reset_from_the_reflog_asks_the_same_question",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.click_label("Reflog");
            d.settle();
            d.context_click_label("base");
            d.click_label("Reset 'main' to This Entry");
            d.click_label("Hard Reset (Discard Changes)…");
            d.settle();
            let Some(PromptModal::DestructiveConfirm {
                action: DestructiveAction::HardReset { hash },
                read: GuardRead::Read(Ok(read)),
            }) = d.app.prompt_modal.clone()
            else {
                panic!("the reset's question, read: {:?}", d.app.prompt_modal);
            };
            assert_eq!(hash, base);
            assert_eq!(read.preview.lost, ["dir/b.txt"]);
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("\n    dir/b.txt")),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Hard Reset");
            d.run_until("the reset", jobs_and_their_refresh_done);
            assert_eq!(head_hash(&repo), base);
            assert_eq!(binned_contents(), ["bee changed\n"]);
        }
    );
}

/// A repository where the commit has a file refuses the reset (the bin does not take
/// repositories): the question says so once read and its button stays off; nothing is touched.
/// With the repository moved away, the same question reads nothing to refuse.
#[test]
fn e2e_hard_reset_confirmation_is_off_for_a_repository_in_its_way() {
    run_isolated!(
        "e2e_hard_reset_confirmation_is_off_for_a_repository_in_its_way",
        |area| {
            let repo = fixture_repo(area);
            // A commit with a file `nested`, then `nested/` a repository of its own where it was.
            fs::write(repo.join("nested"), "a file of the commit\n").expect("write nested");
            git(&repo, &["add", "nested"]);
            git(&repo, &["commit", "-qm", "with nested"]);
            let with_nested = head_hash(&repo);
            git(&repo, &["rm", "-q", "nested"]);
            git(&repo, &["commit", "-qm", "nested gone"]);
            let head = head_hash(&repo);
            let nested = repo.join("nested");
            fs::create_dir_all(&nested).expect("a folder");
            git(&nested, &["init", "-q", "-b", "main"]);
            fs::write(nested.join("own.txt"), "its own\n").expect("a file");
            let mut d = Driver::open(&repo);

            let read = ask_hard_reset(&mut d, &with_nested);
            let refusal = read.preview.refusal.clone().unwrap_or_default();
            assert!(
                refusal.starts_with("Nothing was reset: 'nested/' is a Git repository"),
                "{refusal}"
            );
            // The question says what stops the reset; "Nothing was reset" is for after one.
            let labels = d.visible_labels();
            assert!(
                labels.iter().any(|label| label.starts_with(
                    "The reset can't run: 'nested/' is a Git repository in the reset's way"
                )),
                "{labels:?}"
            );
            assert!(
                !labels
                    .iter()
                    .any(|label| label.contains("Nothing was reset")),
                "{labels:?}"
            );
            assert_eq!(d.enabled("Hard Reset"), Some(false));
            d.click_label("Hard Reset");
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "the click went through");
            d.click_label("Cancel");
            d.settle();
            assert_eq!(head_hash(&repo), head);
            assert_eq!(
                fs::read_to_string(nested.join("own.txt")).ok().as_deref(),
                Some("its own\n")
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).ok().as_deref(),
                Some("bee changed\n"),
                "nothing touched"
            );

            fs::remove_dir_all(&nested).expect("move the repository away");
            let read = ask_hard_reset(&mut d, &with_nested);
            assert_eq!(read.preview.refusal, None);
            assert_eq!(d.enabled("Hard Reset"), Some(true));
        }
    );
}

/// With the Hard Reset's confirmation turned off nothing is asked, and nothing is thrown away
/// unasked: a reset that would lose uncommitted work is refused, the status bar saying what and
/// how to go on (Matteo, 2026-12-05); one that loses nothing runs.
#[test]
fn e2e_hard_reset_without_its_confirmation_refuses_to_throw_work_away() {
    run_isolated!(
        "e2e_hard_reset_without_its_confirmation_refuses_to_throw_work_away",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let second = head_hash(&repo);
            let mut d = Driver::open_with(&repo, |app| app.config.confirm_hard_reset = false);

            d.app
                .request_destructive(DestructiveAction::HardReset { hash: base.clone() });
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "nothing is asked");
            d.run_until("the refusal", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(
                status.starts_with(
                    "Reset failed: Nothing was reset: it would throw away 'dir/b.txt'"
                ) && status.contains("the Hard Reset confirmation is off")
                    && status.contains("Settings → Confirmations → Hard Reset"),
                "{status}"
            );
            assert!(super::super::is_failure_status(&status), "{status}");
            assert_eq!(head_hash(&repo), second);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).ok().as_deref(),
                Some("bee changed\n")
            );
            assert!(binned_contents().is_empty());

            // Nothing uncommitted: the reset runs, unasked.
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            d.app
                .request_destructive(DestructiveAction::HardReset { hash: base.clone() });
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            d.run_until("the reset", jobs_and_their_refresh_done);
            assert_eq!(head_hash(&repo), base);
            assert!(binned_contents().is_empty());
        }
    );
}

/// Release review of 2026-12-06, I1: a version only the staging area holds, its file on disk
/// edited back to what `HEAD` has, was thrown away by the reset unnamed: no diff against `HEAD`
/// sees it, so the question said "Nothing uncommitted is thrown away" and the reset ran with its
/// confirmation off. Now the reset without a question refuses it, naming it, and the question
/// names it as lost for good.
#[test]
fn e2e_hard_reset_names_a_staged_version_whose_file_is_back_at_head() {
    run_isolated!(
        "e2e_hard_reset_names_a_staged_version_whose_file_is_back_at_head",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let second = head_hash(&repo);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            fs::write(repo.join("a.txt"), "staged work\n").expect("edit a.txt");
            git(&repo, &["add", "a.txt"]);
            // The file on disk back to what `HEAD` has; the staging area alone holds the work.
            fs::write(repo.join("a.txt"), "one\ntwo\n").expect("edit a.txt back");
            let mut d = Driver::open_with(&repo, |app| app.config.confirm_hard_reset = false);

            d.app
                .request_destructive(DestructiveAction::HardReset { hash: base.clone() });
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "nothing is asked");
            d.run_until("the refusal", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Reset failed: Nothing was reset: it would throw away 'a.txt'")
                    && status.contains("the Hard Reset confirmation is off"),
                "{status}"
            );
            assert_eq!(head_hash(&repo), second);
            assert_eq!(git_stdout(&repo, &["show", ":a.txt"]), "staged work\n");

            d.app.config.confirm_hard_reset = true;
            let read = ask_hard_reset(&mut d, &base);
            assert!(read.preview.lost.is_empty(), "{:?}", read.preview);
            assert_eq!(read.preview.lost_staged, ["a.txt"]);
            d.settle();
            assert!(
                d.texts.iter().any(|hit| hit.text.contains(
                    "the staged version of 'a.txt', which no commit and no file on disk holds"
                )),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                !d.texts
                    .iter()
                    .any(|hit| hit.text.contains("Nothing uncommitted")),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Hard Reset");
            d.run_until("the reset", jobs_and_their_refresh_done);
            assert_eq!(head_hash(&repo), base);
            assert_eq!(git_stdout(&repo, &["show", ":a.txt"]), "one\n");
        }
    );
}

/// A file changed after the question, which it did not name, stops the reset before anything is
/// touched ("changed since the question"); asked again, it is named and goes.
#[test]
fn e2e_hard_reset_refuses_what_changed_since_its_question() {
    run_isolated!(
        "e2e_hard_reset_refuses_what_changed_since_its_question",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let second = head_hash(&repo);
            let mut d = Driver::open(&repo);

            let read = ask_hard_reset(&mut d, &base);
            assert_eq!(read.preview.lost, ["dir/b.txt"]);
            fs::write(repo.join("a.txt"), "one\ntwo\nsaved after the question\n").expect("edit");
            d.click_label("Hard Reset");
            d.run_until("the reset to stop", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(
                status.starts_with(
                    "Reset failed: Nothing was reset: the working tree changed since the question."
                ) && status.contains("'a.txt'"),
                "{status}"
            );
            assert_eq!(head_hash(&repo), second);
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).ok().as_deref(),
                Some("one\ntwo\nsaved after the question\n")
            );
            assert!(binned_contents().is_empty());

            let read = ask_hard_reset(&mut d, &base);
            assert_eq!(read.preview.lost, ["a.txt", "dir/b.txt"]);
            d.click_label("Hard Reset");
            d.run_until("the reset", jobs_and_their_refresh_done);
            assert_eq!(head_hash(&repo), base);
            assert_eq!(binned_contents().len(), 2);
        }
    );
}

#[test]
fn e2e_rebase_local_branch_onto_remote_branch_via_dnd() {
    run_isolated!(
        "e2e_rebase_local_branch_onto_remote_branch_via_dnd",
        |area| {
            let bare = area.join("origin.git");
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "Rebase DND"]);
            git(
                &repo,
                &["config", "user.email", "rebase-dnd@example.invalid"],
            );

            fs::write(repo.join("base.txt"), "base commit A\n").expect("write base");
            git(&repo, &["add", "base.txt"]);
            git(&repo, &["commit", "-qm", "commit A"]);

            let bare_str = bare.to_str().unwrap();
            git(&repo, &["remote", "add", "origin", bare_str]);
            git(&repo, &["push", "-u", "origin", "main"]);

            // Create commit B on main and push to origin
            fs::write(repo.join("b.txt"), "commit B on main\n").expect("write b");
            git(&repo, &["add", "b.txt"]);
            git(&repo, &["commit", "-qm", "commit B"]);
            git(&repo, &["push", "origin", "main"]);

            // Create local branch feature based on commit A (HEAD~1)
            git(&repo, &["checkout", "-q", "HEAD~1", "-b", "feature"]);
            fs::write(repo.join("feat.txt"), "feat commit C\n").expect("write feat");
            git(&repo, &["add", "feat.txt"]);
            git(&repo, &["commit", "-qm", "commit C"]);

            // Switch to a third branch so feature is NOT active
            git(&repo, &["checkout", "-qb", "other"]);
            fs::write(repo.join("wip.txt"), "wip\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("origin remotes are loaded", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remote_branches.iter().any(|rb| rb.name == "origin/main"))
            });
            d.settle();

            // Drag local branch feature onto remote branch origin/main
            d.drag_label_onto("Local branch feature", "Remote branch origin/main");
            let menu = d
                .app
                .branch_drop_menu
                .as_ref()
                .expect("drop menu must open for local onto remote");
            assert_eq!(
                (menu.source.as_str(), menu.target.as_str()),
                ("feature", "origin/main")
            );

            // They have diverged: rebase, merge and the force push are offered, not the plain
            // push git would refuse.
            assert!(d.has("\u{E026} Rebase 'feature' onto 'origin/main'"));
            assert!(d.has("\u{E280} Merge 'origin/main' into 'feature'"));
            assert!(d.has("\u{E4E0} Force Push 'feature' to 'origin/main'…"));
            assert!(!d.has("\u{E4C0} Push 'feature' to 'origin/main'"));

            // Click Rebase
            d.click_label("\u{E026} Rebase 'feature' onto 'origin/main'");
            d.run_until("rebase job to complete", |app| {
                app.branch_drop_menu.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });

            // Verify feature has been rebased onto origin/main
            let feature_log = git_stdout(&repo, &["log", "--oneline", "feature", "-3"]);
            assert!(
                feature_log.contains("commit C"),
                "feature commit must be kept"
            );
            assert!(
                feature_log.contains("commit B"),
                "commit B from origin/main must be in feature history"
            );
            assert!(
                feature_log.contains("commit A"),
                "base commit A must be in feature history"
            );
        },
    );
}

#[test]
fn e2e_toolbar_undo_then_redo_restores_the_commit() {
    run_isolated!("e2e_toolbar_undo_then_redo_restores_the_commit", |area| {
        let repo = fixture_repo(area);
        let second = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
            .trim()
            .to_string();
        let mut d = Driver::open(&repo);
        assert!(!d.app.redo_available, "Redo starts disabled");
        assert!(
            d.has("Redo") && d.has("Branch") && d.has("Publish"),
            "{:?}",
            d.visible_labels()
        );
        assert!(
            d.widget_matches("Open in Terminal")
                .iter()
                .any(|w| w.center.y < TOOLBAR_HEIGHT + 60.0),
            "Open in Terminal sits in the toolbar"
        );

        // Both run on the Git worker, off the UI thread.
        d.click_label("Undo");
        d.run_until("the undo", |app| app.local_jobs_pending == 0);
        assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]).trim(), base);
        assert!(d.app.redo_available);
        d.click_label("Redo");
        d.run_until("the redo", |app| app.local_jobs_pending == 0);
        assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]).trim(), second);
        assert!(!d.app.redo_available);
    });
}

#[test]
fn e2e_ctrl_z_while_typing_does_not_undo_a_commit() {
    run_isolated!("e2e_ctrl_z_while_typing_does_not_undo_a_commit", |area| {
        // Ctrl+Z in the commit message undoes the typing, as in every text field. It used to
        // also run Undo, which reset the branch to before its last commit.
        let repo = fixture_repo(area);
        let reflog = git_stdout(&repo, &["reflog", "--format=%H %gs"]);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.click_label(&crate::inspector::commit_message_hint());
        d.type_text("Fix typo");
        for (key, modifiers) in [
            (Key::Z, Modifiers::COMMAND),
            (Key::Y, Modifiers::COMMAND),
            (Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
        ] {
            d.key(key, modifiers);
            d.settle();
            d.run_until("no Git job to be left", |app| app.local_jobs_pending == 0);
            assert_eq!(
                git_stdout(&repo, &["reflog", "--format=%H %gs"]),
                reflog,
                "{modifiers:?}+{key:?} in the message box moved HEAD"
            );
        }
    });
}

#[test]
fn e2e_graph_rewords_an_older_commit_through_a_rebase() {
    run_isolated!(
        "e2e_graph_rewords_an_older_commit_through_a_rebase",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.context_click_label("base");
            d.click_label("\u{E3B4} Edit commit message...");
            // What the rewrite involves is read in the background; the button waits for it.
            d.run_until("what the rewrite involves", |app| {
                !matches!(
                    app.prompt_modal,
                    Some(PromptModal::RewordCommit {
                        impact: RewordScope::Reading,
                        ..
                    })
                )
            });
            match d.app.prompt_modal.as_mut() {
                Some(PromptModal::RewordCommit {
                    message, impact, ..
                }) => {
                    assert_eq!(message, "base", "the full message is loaded");
                    let RewordScope::Older(Some(found)) = impact else {
                        panic!("an older commit: {impact:?}");
                    };
                    assert_eq!(found.commits_after, 1, "one commit is replayed");
                    *message = "base, reworded".into();
                }
                other => panic!("expected the reword dialog, got {}", other.is_some()),
            }
            // The dialog grows by the lines that took the spinner's place, a frame later.
            d.settle();
            assert!(d.has("Rewrite Commit"));
            d.click_label("Rewrite Commit");
            d.run_until("the history to be rewritten", |app| {
                app.prompt_modal.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
                "base, reworded"
            );
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "second"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read b"),
                "bee changed\n",
                "the uncommitted change is kept"
            );
        },
    );
}

#[test]
fn e2e_rebase_stop_lets_the_replayed_commit_message_be_edited() {
    run_isolated!(
        "e2e_rebase_stop_lets_the_replayed_commit_message_be_edited",
        |area| {
            let repo = area.join("rebase");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f.txt"), "base\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            fs::write(repo.join("f.txt"), "feature\n").unwrap();
            git(&repo, &["commit", "-qam", "feature change"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("f.txt"), "main\n").unwrap();
            git(&repo, &["commit", "-qam", "main change"]);
            git(&repo, &["checkout", "-q", "feature"]);
            let rebase = Command::new("git")
                .args(["rebase", "main"])
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(!rebase.status.success(), "the rebase stops at a conflict");
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.operation.as_deref() == Some("rebase") && r.operation_detail.is_some()
                })
            });
            d.settle();
            assert!(
                d.has("Rebase Conflicts") && d.has("Rebasing feature onto main"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.starts_with("Message of commit ")),
                "the panel names the commit being replayed"
            );
            assert_eq!(d.app.inspector_state.operation_summary, "feature change");

            d.click_label("C f.txt");
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("the conflict to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.app.inspector_state.operation_summary = "feature change, rebased on main".into();
            d.click_label("Continue Rebase");
            d.run_until("the rebase to finish", |app| {
                !app.git_action_running()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "feature change, rebased on main"
            );
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "feature"
            );
        },
    );
}

/// A whole bisect from the graph: start it on a commit that worked, answer Good / Bad on each
/// commit it checks out, see the first bad commit, finish and land on it in the graph.
#[test]
fn e2e_bisect_finds_the_commit_that_broke_it() {
    run_isolated!("e2e_bisect_finds_the_commit_that_broke_it", |area| {
        use ctrlgit_core::bisect::BisectPhase;
        let repo = area.join("bisect");
        fs::create_dir_all(&repo).expect("create repository");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        for i in 1..=8 {
            let state = if i < 6 { "works" } else { "broken" };
            fs::write(repo.join("state.txt"), format!("{state}\n{i}\n")).unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", &format!("step {i}")]);
        }
        let culprit = git_stdout(&repo, &["rev-parse", "HEAD~2"])
            .trim()
            .to_string(); // step 6
        // An untracked file: the app opens on a repository with changes, and it does not stop
        // git from checking out the commits to test.
        fs::write(repo.join("notes.txt"), "notes\n").unwrap();
        let repo = canonical_path(&repo).expect("canonicalize");

        let mut d = Driver::open(&repo);
        d.context_click_label("step 1");
        d.click_label("\u{EA64} Git Bisect");
        d.click_label("Start Bisect: It Worked Here");
        d.run_until("the first commit to test", |app| {
            app.bisect_view
                .as_ref()
                .is_some_and(|v| matches!(v.phase, BisectPhase::Testing { .. }))
        });
        d.settle();
        assert!(d.app.bisect_open, "the bisect view replaces the graph");
        assert!(d.has("TEST THIS COMMIT"), "{:?}", d.visible_labels());
        assert!(d.layout_problems().is_empty(), "{:?}", d.layout_problems());

        let mut answers = 0;
        loop {
            let view = d.app.bisect_view.clone().expect("bisect view");
            if let BisectPhase::Found { hash } = &view.phase {
                assert_eq!(hash, &culprit);
                break;
            }
            let tested = view.current.expect("a commit to test").hash;
            let broken = fs::read_to_string(repo.join("state.txt"))
                .unwrap()
                .starts_with("broken");
            d.click_label(if broken {
                "\u{E4F6} Bad"
            } else {
                "\u{E182} Good"
            });
            d.run_until("the next answer to be read", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app.bisect_view.as_ref().is_some_and(|v| {
                        matches!(v.phase, BisectPhase::Found { .. })
                            || v.current.as_ref().is_some_and(|c| c.hash != tested)
                    })
            });
            d.settle();
            answers += 1;
            assert!(answers <= 4, "8 commits take at most 3-4 answers");
        }
        assert!(d.has("FIRST BAD COMMIT"), "{:?}", d.visible_labels());
        assert!(
            d.app.selected_hashes.contains(&culprit),
            "the inspector shows the culprit"
        );

        d.click_label("Finish and Show in Graph");
        d.run_until("the bisect to end", |app| {
            app.local_jobs_pending == 0
                && !app.is_refreshing
                && app.repo_state.as_ref().is_some_and(|r| r.bisect.is_none())
        });
        d.settle();
        assert!(!d.app.bisect_open);
        assert_eq!(
            git_stdout(&repo, &["branch", "--show-current"]).trim(),
            "main"
        );
        assert!(
            d.app.selected_hashes.contains(&culprit),
            "the culprit is selected in the graph"
        );
        assert!(!d.has("Bisect"), "the Bisect tab is gone");
    });
}

/// A cherry-pick begun during a bisect and stopped: no answer and no end until it is continued or
/// aborted, each entry off with the reason; then the bisect goes on to its end, and the branch is
/// where it was.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn bisect_mark__e2e_off_with_the_reason_while_a_cherry_pick_is_stopped() {
    run_isolated!(
        "bisect_mark__e2e_off_with_the_reason_while_a_cherry_pick_is_stopped",
        |area| {
            use ctrlgit_core::bisect::BisectPhase;
            const WHY: &str = "A cherry-pick is in progress: Continue or Abort it first, then go on with the bisect";
            const GOOD: &str = "\u{E182} Good";
            const BAD: &str = "\u{E4F6} Bad";
            for go_on in [false, true] {
                let repo = area.join(format!("bisect-{go_on}"));
                fs::create_dir_all(&repo).expect("create repository");
                let commit = |file: &str, text: &str, message: &str| {
                    fs::write(repo.join(file), text).unwrap();
                    git(&repo, &["add", "-A"]);
                    git(&repo, &["commit", "-qm", message]);
                };
                git(&repo, &["init", "-q", "-b", "main"]);
                git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
                git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
                git(&repo, &["config", "core.autocrlf", "false"]);
                commit("a.txt", "base\n", "root");
                git(&repo, &["checkout", "-qb", "fix"]);
                commit("a.txt", "fix\n", "fix the build");
                git(&repo, &["checkout", "-q", "main"]);
                commit("a.txt", "main\n", "main edits a");
                for i in 1..=8 {
                    let state = if i < 6 { "works" } else { "broken" };
                    commit(
                        "state.txt",
                        &format!("{state}\n{i}\n"),
                        &format!("step {i}"),
                    );
                }
                fs::write(repo.join("notes.txt"), "notes\n").unwrap();
                let repo = canonical_path(&repo).expect("canonicalize");
                let main = git_stdout(&repo, &["rev-parse", "main"]);

                let mut d = Driver::open(&repo);
                d.context_click_label("step 1");
                d.click_label("\u{EA64} Git Bisect");
                d.click_label("Start Bisect: It Worked Here");
                let testing = |app: &CtrlGitApp| {
                    jobs_and_their_refresh_done(app)
                        && app
                            .bisect_view
                            .as_ref()
                            .is_some_and(|v| matches!(v.phase, BisectPhase::Testing { .. }))
                };
                d.run_until("the first commit to test", testing);
                d.settle();
                for entry in ["Stop Bisect", GOOD, BAD, "Skip"] {
                    assert_eq!(d.enabled(entry), Some(true), "{entry}");
                }

                d.click_label("Graph");
                d.settle();
                d.context_click_label("fix the build");
                d.click_label("\u{E830} Cherry-Pick 1 commit(s)...");
                d.target("Start Cherry-Pick").expect("the editor is shown");
                d.click_label("Start Cherry-Pick");
                d.run_until("the conflict", |app| {
                    jobs_and_their_refresh_done(app)
                        && app
                            .repo_state
                            .as_ref()
                            .is_some_and(|r| r.operation_detail.is_some())
                });
                fs::write(repo.join("a.txt"), "solved\n").unwrap();
                git(&repo, &["add", "a.txt"]);
                d.app.refresh_state();
                d.run_until("the resolution", |app| {
                    jobs_and_their_refresh_done(app)
                        && app
                            .repo_state
                            .as_ref()
                            .is_some_and(|r| r.working.conflicts.is_empty())
                });
                d.settle();
                let head = head_hash(&repo);
                let log = fs::read_to_string(repo.join(".git/BISECT_LOG")).unwrap();

                // The view: the buttons, and a key, which says why.
                d.app.bisect_open = true;
                d.settle();
                for entry in ["Stop Bisect", GOOD, BAD, "Skip"] {
                    assert_eq!(d.enabled(entry), Some(false), "{entry}");
                }
                for entry in ["Stop Bisect", GOOD] {
                    let at = d.target(entry).unwrap();
                    hover_for_the_tooltip(&mut d, at);
                    assert!(d.has(WHY), "{entry}: {:?}", d.visible_labels());
                }
                for key in [Key::G, Key::B, Key::S] {
                    d.app.set_status("");
                    d.key(key, Modifiers::NONE);
                    d.settle();
                    assert_eq!(
                        status_text(&d.app),
                        format!("Bisect failed: {WHY}. Nothing was changed.")
                    );
                }
                // A commit of the list.
                let tested = d.app.bisect_view.as_ref().unwrap().current.clone().unwrap();
                d.context_click_label(&format!("{} {}", tested.short, tested.subject));
                assert_eq!(d.enabled("Mark as Bad"), Some(false));
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
                // The graph's bar and menu.
                d.app.bisect_open = false;
                d.settle();
                assert_eq!(d.enabled("Open Bisect"), Some(true));
                assert_eq!(d.enabled("Stop"), Some(false));
                d.context_click_label("step 2");
                d.click_label("\u{EA64} Git Bisect");
                for entry in ["Mark as Good", "Mark as Bad", "Stop Bisect"] {
                    assert_eq!(d.enabled(entry), Some(false), "{entry}");
                }
                d.key(Key::Escape, Modifiers::NONE);
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
                // The palette.
                use crate::modals::command_palette::PaletteCommand;
                let context = d.app.palette_context();
                for command in [
                    PaletteCommand::BisectGood,
                    PaletteCommand::BisectBad,
                    PaletteCommand::BisectSkip,
                    PaletteCommand::BisectStop,
                ] {
                    assert_eq!(
                        command.unavailable(&context),
                        Some("Finish or abort the operation in progress first")
                    );
                }
                assert_eq!(head_hash(&repo), head);
                assert_eq!(
                    fs::read_to_string(repo.join(".git/BISECT_LOG")).unwrap(),
                    log
                );

                // Out of the cherry-pick, the bisect goes on and ends.
                if go_on {
                    d.click_label("Continue Cherry-pick");
                } else {
                    d.click_label("Abort");
                    d.click_label("Abort cherry-pick");
                }
                // *Continue* itself over too: a refresh may see the end of the rebase before it.
                d.run_until("the cherry-pick over", |app| {
                    jobs_and_their_refresh_done(app)
                        && !app.git_action_running()
                        && app
                            .repo_state
                            .as_ref()
                            .is_some_and(|r| r.operation.is_none())
                });
                d.app.bisect_open = true;
                d.settle();
                for _ in 0..6 {
                    let phase = d.app.bisect_view.as_ref().map(|v| v.phase.clone());
                    if let Some(BisectPhase::Found { hash }) = phase {
                        let found = git_stdout(&repo, &["log", "-1", "--format=%s", &hash]);
                        assert_eq!(found.trim(), "step 6");
                        break;
                    }
                    let broken = fs::read_to_string(repo.join("state.txt"))
                        .unwrap()
                        .starts_with("broken");
                    let answer = if broken { BAD } else { GOOD };
                    assert_eq!(d.enabled(answer), Some(true));
                    d.click_label(answer);
                    d.run_until("the answer", |app| {
                        jobs_and_their_refresh_done(app) && app.bisect_view.is_some()
                    });
                    d.settle_until_still();
                }
                d.click_label("Finish");
                d.run_until("the bisect to end", |app| {
                    jobs_and_their_refresh_done(app)
                        && app.repo_state.as_ref().is_some_and(|r| r.bisect.is_none())
                });
                // The commit picked during the bisect, when it was continued, is on no branch.
                let status = status_text(&d.app);
                assert!(status.starts_with("Bisect finished"), "{status}");
                assert_eq!(
                    git_stdout(&repo, &["branch", "--show-current"]).trim(),
                    "main"
                );
                assert_eq!(git_stdout(&repo, &["rev-parse", "main"]), main);
            }
        }
    );
}

/// The good commit still to pick from the list, with a merge stopped: its button is off too, and a
/// click says why.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn bisect_mark__e2e_the_pick_of_the_list_is_off_while_a_merge_is_stopped() {
    run_isolated!(
        "bisect_mark__e2e_the_pick_of_the_list_is_off_while_a_merge_is_stopped",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "."]);
            git(&repo, &["checkout", "-qb", "side"]);
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "of side"]);
            git(&repo, &["checkout", "-q", "main"]);
            for i in 1..=3 {
                let step = format!("step {i}");
                git(&repo, &["commit", "-q", "--allow-empty", "-m", &step]);
            }
            git(&repo, &["bisect", "start", "HEAD"]);
            // The window opens on a repository with a change.
            fs::write(repo.join("notes.txt"), "notes\n").unwrap();
            let mut d = Driver::open(&repo);
            d.app.bisect_open = true;
            d.run_until("the list", |app| {
                jobs_and_their_refresh_done(app) && app.bisect_view.is_some()
            });
            d.settle();
            let good = git_stdout(&repo, &["rev-parse", "--short", "HEAD~2"]);
            let pick = format!("Mark {} good", good.trim());
            assert_eq!(d.enabled(&pick), Some(true), "{:?}", d.visible_labels());
            git(&repo, &["merge", "-q", "--no-commit", "--no-ff", "side"]);
            d.app.refresh_state();
            d.run_until("the merge", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_some())
            });
            d.settle();
            assert_eq!(d.enabled(&pick), Some(false));
            let at = d.target(&pick).unwrap();
            d.click(at);
            d.settle();
            let why =
                "A merge is in progress: Continue or Abort it first, then go on with the bisect";
            assert_eq!(
                status_text(&d.app),
                format!("Bisect failed: {why}. Nothing was changed.")
            );
            assert!(repo.join(".git/MERGE_HEAD").exists());
            git(&repo, &["merge", "--abort"]);
            d.app.refresh_state();
            d.run_until("the merge aborted", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            d.settle();
            d.click_label(&pick);
            d.run_until("a commit to test", |app| {
                jobs_and_their_refresh_done(app)
                    && app.bisect_view.as_ref().is_some_and(|v| !v.good.is_empty())
            });
        }
    );
}

/// Started on a broken commit, the bisect asks for a good one among its ancestors; Stop ends it
/// and the graph is back.
#[test]
fn e2e_bisect_started_on_a_bad_commit_asks_for_a_good_one() {
    run_isolated!(
        "e2e_bisect_started_on_a_bad_commit_asks_for_a_good_one",
        |area| {
            use ctrlgit_core::bisect::BisectPhase;
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "--short", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.context_click_label("second");
            d.click_label("\u{EA64} Git Bisect");
            d.click_label("Start Bisect: It's Broken Here");
            d.run_until("the bisect to ask for a good commit", |app| {
                app.bisect_view
                    .as_ref()
                    .is_some_and(|v| v.phase == BisectPhase::NeedGood)
            });
            d.settle();
            assert!(
                d.has("Pick a commit where it still worked"),
                "{:?}",
                d.visible_labels()
            );

            d.click_label(&format!("Mark {base} good"));
            d.run_until("the search to begin", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .bisect_view
                        .as_ref()
                        .is_some_and(|v| v.phase != BisectPhase::NeedGood)
            });
            d.settle();
            // One commit between: the bad one is the first bad commit.
            assert!(d.has("FIRST BAD COMMIT"), "{:?}", d.visible_labels());

            d.click_label("Graph");
            assert!(!d.app.bisect_open);
            assert!(d.has("Bisect in progress"), "the graph says a bisect runs");
            d.click_label("Stop");
            d.run_until("the bisect to end", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app.repo_state.as_ref().is_some_and(|r| r.bisect.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "main"
            );
        },
    );
}

#[test]
fn e2e_rebase_in_progress_shows_a_bar_to_resolve_or_abort_it() {
    run_isolated!(
        "e2e_rebase_in_progress_shows_a_bar_to_resolve_or_abort_it",
        |area| {
            let repo = area.join("rebase");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f.txt"), "base\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", LONG_BRANCH]);
            fs::write(repo.join("f.txt"), "feature\n").unwrap();
            git(&repo, &["commit", "-qam", "feature change"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("f.txt"), "main\n").unwrap();
            git(&repo, &["commit", "-qam", "main change"]);
            git(&repo, &["checkout", "-q", LONG_BRANCH]);
            let rebase = Command::new("git")
                .args(["rebase", "main"])
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(!rebase.status.success(), "the rebase stops at a conflict");
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.operation.as_deref() == Some("rebase") && r.operation_detail.is_some()
                })
            });
            d.settle();
            assert!(d.has("Rebase in progress"), "{:?}", d.visible_labels());
            // HEAD is detached while rebasing: the top bar names the branch being rebased.
            assert!(
                d.texts
                    .iter()
                    .any(|t| t.rect.bottom() < 30.0 && t.text.starts_with("fix/GEN-5908")),
                "the rebased branch, shortened, in the top bar"
            );
            assert!(d.layout_problems().is_empty(), "{:?}", d.layout_problems());

            d.click_label("Abort");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::AbortOperationConfirm { ref operation, .. }) if operation == "rebase"
            ));
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.prompt_modal.is_none());

            d.click_label("Resolve Conflicts (1)");
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the next conflict opens"
            );
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("the conflict to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            assert!(!d.has("Resolve Conflicts (1)"));
            assert!(
                d.has("Continue Rebase"),
                "the panel with the message and the button that finishes"
            );
            d.click_label("Continue Rebase…");
            d.run_until("the rebase to finish from the banner button", |app| {
                !app.git_action_running()
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
        },
    );
}

#[test]
fn e2e_a_rebase_stopped_by_a_hook_continues_without_hooks() {
    run_isolated!(
        "e2e_a_rebase_stopped_by_a_hook_continues_without_hooks",
        |area| {
            // Hooks run as with git, so a prepare-commit-msg hook that needs a branch name stops a
            // rebase (detached HEAD) with no conflict to resolve; the panel offers to go on once
            // without them.
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "topic", "HEAD~1"]);
            fs::write(repo.join("t.txt"), "t\n").expect("write t.txt");
            git(&repo, &["add", "t.txt"]);
            git(&repo, &["commit", "-qm", "topic work"]);
            let hook = repo.join(".git/hooks/prepare-commit-msg");
            fs::write(&hook, "#!/bin/sh\ngit symbolic-ref -q HEAD >/dev/null || { echo 'No branch name' >&2; exit 1; }\n")
            .expect("write hook");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&hook, fs::Permissions::from_mode(0o755))
                    .expect("make hook executable");
            }
            assert!(
                !Command::new("git")
                    .args(["rebase", "main"])
                    .current_dir(&repo)
                    .output()
                    .unwrap()
                    .status
                    .success()
            );

            let mut d = Driver::open_trusted(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
            });
            d.settle();
            assert!(d.has("Continue without hooks"), "{:?}", d.visible_labels());
            d.click_label("Continue without hooks");
            d.run_until("the rebase to finish", |app| {
                !app.git_action_running()
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "topic work"
            );
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
                "second"
            );
        },
    );
}

#[test]
fn e2e_a_plan_made_before_the_branch_changed_is_not_applied() {
    run_isolated!(
        "e2e_a_plan_made_before_the_branch_changed_is_not_applied",
        |area| {
            // The todo is the plan: a commit made after it was read would be dropped by git, and
            // the status bar said "completed" (docs/reviews/CODE_REVIEW_2026-11.md, 5.1).
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            d.app.selected_hashes = [head.clone()].into_iter().collect();
            d.context_click_label("second");
            d.click_label("\u{E026} Interactive rebase from here...");
            d.target("Start Rebase").expect("the editor is shown");
            fs::write(repo.join("late.txt"), "late\n").expect("write late.txt");
            git(&repo, &["add", "late.txt"]);
            git(&repo, &["commit", "-qm", "late commit"]);
            d.app.refresh_state();
            d.settle_until_still();
            d.click_label("Start Rebase");
            d.run_until("the rebase to be refused", |app| {
                app.rebase_editor.is_none() && app.local_jobs_pending == 0
            });
            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s"]),
                "late commit\nsecond\nbase\n"
            );
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|(text, _)| text.clone())
                .unwrap_or_default();
            assert!(status.contains("not in the plan"), "{status}");
            assert!(is_failure_status(&status), "{status}");

            // An interactive cherry-pick goes where the editor says, or nowhere.
            d.app.selected_hashes = [head].into_iter().collect();
            d.context_click_label("second");
            d.click_label("\u{E830} Cherry-Pick 1 commit(s)...");
            d.target("Start Cherry-Pick")
                .expect("the cherry-pick editor is shown");
            git(&repo, &["checkout", "-q", "-b", "elsewhere", "HEAD~2"]);
            d.app.refresh_state();
            d.run_until("the checkout to show", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branch.as_deref() == Some("elsewhere"))
            });
            d.click_label("Start Cherry-Pick");
            d.settle();
            assert!(d.app.rebase_editor.is_none());
            assert_eq!(git_stdout(&repo, &["log", "--format=%s"]), "base\n");
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|(text, _)| text.clone())
                .unwrap_or_default();
            assert!(status.starts_with("Cannot cherry-pick"), "{status}");
        },
    );
}

#[test]
fn e2e_a_cherry_pick_left_empty_by_its_resolution_is_skipped() {
    run_isolated!(
        "e2e_a_cherry_pick_left_empty_by_its_resolution_is_skipped",
        |area| {
            let repo = cherry_pick_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the cherry-pick to be detected", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.operation.as_deref() == Some("cherry-pick") && r.operation_detail.is_some()
                })
            });
            // Resolved by keeping the current side: nothing is left of the picked commit.
            fs::write(repo.join("f.txt"), "main\n").expect("keep main's line");
            git(&repo, &["add", "f.txt"]);
            d.app.refresh_state();
            d.run_until("the conflict to be resolved", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.is_empty())
            });
            d.settle();
            d.click_label("Continue Cherry-pick");
            d.run_until("continue to fail", |app| {
                !app.git_action_running() && !app.is_refreshing
            });
            assert!(
                status_text(&d.app).contains("skip this commit"),
                "{}",
                status_text(&d.app)
            );

            let commit = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.operation_detail.as_ref())
                .and_then(|o| o.commit.clone());
            let label = format!("Skip commit {}", commit.expect("the stopped commit"));
            d.settle();
            d.click_label(&label);
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::SkipCommitConfirm { .. })
            ));
            d.settle();
            d.click_label("Skip commit");
            d.run_until("the cherry-pick to finish", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-2", "--format=%s"]).trim(),
                "add g\nmain change"
            );
            assert_eq!(
                fs::read_to_string(repo.join("f.txt")).expect("read f"),
                "main\n"
            );
        },
    );
}

/// Started on a commit that worked, the bisect asks for a bad one: the pick button says so,
/// in red, and marks the commit bad.
#[test]
fn e2e_bisect_started_on_a_good_commit_asks_for_a_bad_one() {
    run_isolated!(
        "e2e_bisect_started_on_a_good_commit_asks_for_a_bad_one",
        |area| {
            use ctrlgit_core::bisect::BisectPhase;
            let repo = fixture_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "--short", "HEAD"])
                .trim()
                .to_string();
            // Only a good commit marked, as `git bisect start; git bisect good` in a terminal leaves it.
            git(&repo, &["bisect", "start"]);
            git(&repo, &["bisect", "good", "HEAD~1"]);
            let mut d = Driver::open(&repo);
            d.run_until("the bisect", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.bisect.is_some())
            });
            d.settle();
            d.click_label("Bisect");
            d.run_until("the bisect to ask for a bad commit", |app| {
                app.bisect_view
                    .as_ref()
                    .is_some_and(|v| v.phase == BisectPhase::NeedBad)
            });
            d.settle();
            assert!(d.has("Mark Bad"), "{:?}", d.visible_labels());
            assert!(!d.has("Mark Good"), "the pick marks the missing bad commit");

            d.click_label(&format!("Mark {head} bad"));
            d.run_until("the first bad commit", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .bisect_view
                        .as_ref()
                        .is_some_and(|v| matches!(v.phase, BisectPhase::Found { .. }))
            });
            let bad = git_stdout(&repo, &["rev-parse", "refs/bisect/bad"])
                .trim()
                .to_string();
            assert_eq!(bad, head_hash(&repo), "the picked commit is the bad one");
        },
    );
}

#[test]
fn e2e_reverting_a_merge_asks_which_parent_to_keep() {
    // docs/reviews/GIT_SEMANTICS_AUDIT.md, 15: git refuses to revert a merge without `-m`.
    run_isolated!("e2e_reverting_a_merge_asks_which_parent_to_keep", |area| {
        // The uncommitted change to dir/b.txt comes along: no commit here touches it.
        let repo = fixture_repo(area);
        git(&repo, &["checkout", "-qb", "topic", "HEAD~1"]);
        fs::write(repo.join("topic.txt"), "topic\n").unwrap();
        git(&repo, &["add", "topic.txt"]);
        git(&repo, &["commit", "-qm", "topic work"]);
        git(&repo, &["checkout", "-q", "main"]);
        git(
            &repo,
            &["merge", "-q", "--no-ff", "-m", "Merge topic", "topic"],
        );
        let mut d = Driver::open(&repo);

        d.context_click_label("Merge topic");
        d.click_label("\u{E08A} Revert 1 commit(s)...");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::ReplayMerge {
                revert: true,
                mainline: 1,
                ..
            })
        ));
        d.settle();
        assert!(
            d.visible_labels()
                .iter()
                .any(|label| label.starts_with("Parent 1:")
                    && label.contains("second")
                    && label.ends_with("the branch it was merged into")),
            "{:?}",
            d.visible_labels()
        );
        assert!(
            d.visible_labels()
                .iter()
                .any(|label| label.starts_with("Parent 2:") && label.contains("topic"))
        );
        d.click_label("Revert (parent 1)");
        // A local job: it is queued, not a git action.
        d.run_until("the revert", |app| {
            app.prompt_modal.is_none() && app.local_jobs_pending == 0 && !app.git_action_running()
        });

        assert!(
            !repo.join("topic.txt").exists(),
            "what the merge brought is gone"
        );
        assert_eq!(
            git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
            "Revert \"Merge topic\""
        );
    });
}

#[test]
fn e2e_instant_squash_and_autosquash() {
    run_isolated!("e2e_instant_squash_and_autosquash", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Squash E2E"]);
        git(
            &repo,
            &["config", "user.email", "squash-e2e@example.invalid"],
        );
        git(&repo, &["config", "commit.gpgsign", "false"]);

        fs::write(repo.join("file1.txt"), "line 1\n").unwrap();
        git(&repo, &["add", "file1.txt"]);
        git(&repo, &["commit", "-m", "feat: initial commit"]);

        fs::write(repo.join("file2.txt"), "line 2\n").unwrap();
        git(&repo, &["add", "file2.txt"]);
        git(&repo, &["commit", "-m", "feat: base feature"]);

        fs::write(repo.join("file3.txt"), "line 3\n").unwrap();
        git(&repo, &["add", "file3.txt"]);
        git(&repo, &["commit", "-m", "feat: added secondary part"]);

        let log = Command::new("git")
            .args(["log", "--format=%H %s"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let log_str = String::from_utf8_lossy(&log.stdout);
        let lines: Vec<&str> = log_str.lines().collect();
        assert_eq!(lines.len(), 3);

        let hash_top = lines[0].split_whitespace().next().unwrap();
        let hash_mid = lines[1].split_whitespace().next().unwrap();

        // 1. Instant squash top into mid
        let repo_str = repo.to_str().unwrap();
        let outcome = ctrlgit_core::interactive_rebase::instant_squash_or_fixup(
            repo_str, hash_top, hash_mid, false,
        )
        .unwrap();
        assert_eq!(
            outcome,
            ctrlgit_core::interactive_rebase::RebaseOutcome::Finished { moved: Vec::new() }
        );

        let log_after = Command::new("git")
            .args(["log", "--format=%s"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let log_after_str = String::from_utf8_lossy(&log_after.stdout);
        let subjects: Vec<&str> = log_after_str.lines().collect();
        assert_eq!(subjects.len(), 2);
        assert!(subjects[0].contains("base feature"));

        // 2. Create fixup commit
        fs::write(repo.join("file2.txt"), "line 2 modified\n").unwrap();
        git(&repo, &["add", "file2.txt"]);
        let new_head = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let new_head_str = String::from_utf8_lossy(&new_head.stdout).trim().to_string();

        let fixup_res = ctrlgit_core::ops::create_fixup_commit(repo_str, &new_head_str).unwrap();
        assert!(!fixup_res.contains("error"));

        let log_fixup = Command::new("git")
            .args(["log", "-n", "1", "--format=%s"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let log_fixup_str = String::from_utf8_lossy(&log_fixup.stdout);
        assert!(log_fixup_str.starts_with("fixup!"));
    });
}

/// What a click reads with git (the plan of a rebase, a commit message, the reflog) is read on
/// a thread: the click returns at once, and the dialog or list comes with the answer
/// (docs/reviews/CODE_REVIEW_2026-11.md, 2.8).
#[test]
fn e2e_clicks_read_git_on_a_thread() {
    run_isolated!("e2e_clicks_read_git_on_a_thread", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.settle();
        let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        let older = git_stdout(&repo, &["rev-parse", "HEAD~1"])
            .trim()
            .to_string();

        d.app
            .open_branch_rebase_editor(std::slice::from_ref(&older), false);
        assert!(
            d.app.rebase_editor.is_none() && d.app.reads_pending == 1,
            "the rebase plan is read on a thread"
        );
        d.settle();
        assert_eq!(d.app.reads_pending, 0);
        assert_eq!(
            d.app.rebase_editor.as_ref().map(|editor| editor.rows.len()),
            Some(2),
            "the editor opens with the plan"
        );
        d.app.rebase_editor = None;

        d.app.open_reword_prompt(head.clone());
        assert!(
            d.app.prompt_modal.is_none(),
            "the message is read on a thread"
        );
        d.settle();
        assert!(
            matches!(
                &d.app.prompt_modal,
                Some(PromptModal::RewordCommit { message, .. }) if message == "second"
            ),
            "the reword dialog opens with the message"
        );
        d.app.prompt_modal = None;

        d.app.inspector_state.amend = true;
        d.app.amend_toggled(true);
        assert!(d.app.inspector_state.commit_message.is_empty());
        d.settle();
        assert_eq!(d.app.inspector_state.commit_message, "second");

        d.app.active_tab = AppTab::Reflog;
        d.app.load_reflog_if_needed();
        assert!(
            d.app.reflog_state.entries.is_empty() && d.app.reads_pending == 1,
            "the reflog is read on a thread"
        );
        d.settle();
        assert!(
            !d.app.reflog_state.entries.is_empty(),
            "the reflog is listed"
        );
    });
}

#[test]
fn e2e_a_commit_dropped_on_another_is_squashed_or_fixed_up_only_when_chosen() {
    run_isolated!(
        "e2e_a_commit_dropped_on_another_is_squashed_or_fixed_up_only_when_chosen",
        |area| {
            let repo = fixture_repo(area);
            let commit = |file: &str, subject: &str| {
                git(&repo, &["stash", "-q"]);
                fs::write(repo.join(file), format!("{subject}\n")).expect("write");
                git(&repo, &["add", "--", file]);
                git(&repo, &["commit", "-qm", subject]);
                git(&repo, &["stash", "pop", "-q"]);
                head_hash(&repo)
            };
            let second = head_hash(&repo);
            let third = commit("third.txt", "third");
            let mut d = Driver::open(&repo);
            let drop_on_second = |d: &mut Driver, source: &str| {
                d.app.prompt_modal = Some(PromptModal::CommitDropAction {
                    source_hash: source.to_string(),
                    source_summary: "source".to_string(),
                    target_hash: second.clone(),
                    target_summary: "second".to_string(),
                });
                d.settle();
            };
            let subjects = |repo: &Path| git_stdout(repo, &["log", "--format=%s"]);

            drop_on_second(&mut d, &third);
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(subjects(&repo), "third\nsecond\nbase\n");

            drop_on_second(&mut d, &third);
            d.click_label("\u{E2DE} Fixup (Keep Target Message)");
            d.run_until("the fixup", |app| {
                app.local_jobs_pending == 0 && status_text(app).starts_with("Fixed up")
            });
            assert_eq!(subjects(&repo), "second\nbase\n");
            assert_eq!(
                git_stdout(&repo, &["show", "HEAD:third.txt"]),
                "third\n",
                "the fixed-up commit's change is in the target"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read b.txt"),
                "bee changed\n",
                "the uncommitted change survives the rebase"
            );

            let second = head_hash(&repo);
            let fourth = commit("fourth.txt", "fourth");
            d.run_until("the new commit", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.head.as_deref() == Some(fourth.as_str()))
            });
            d.app.prompt_modal = Some(PromptModal::CommitDropAction {
                source_hash: fourth,
                source_summary: "fourth".to_string(),
                target_hash: second,
                target_summary: "second".to_string(),
            });
            d.settle();
            d.click_label("\u{E466} Squash (Combine Messages)");
            d.run_until("the squash", |app| {
                app.local_jobs_pending == 0 && status_text(app).starts_with("Squashed")
            });
            assert_eq!(git_stdout(&repo, &["rev-list", "--count", "HEAD"]), "2\n");
            let message = git_stdout(&repo, &["log", "-1", "--format=%B"]);
            assert!(
                message.contains("second") && message.contains("fourth"),
                "{message}"
            );
            assert_eq!(git_stdout(&repo, &["show", "HEAD:fourth.txt"]), "fourth\n");
        },
    );
}

#[test]
fn e2e_a_squash_commit_is_created_only_when_confirmed() {
    run_isolated!(
        "e2e_a_squash_commit_is_created_only_when_confirmed",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            git(&repo, &["add", "dir/b.txt"]);
            let second = head_hash(&repo);
            let mut d = Driver::open(&repo);
            let open_dialog = |d: &mut Driver| {
                d.app.prompt_modal = Some(PromptModal::CreateSquashCommit {
                    target: base.clone(),
                    message: String::new(),
                });
                d.settle();
            };

            open_dialog(&mut d);
            d.type_text("b changed for base");
            d.click_label("Cancel");
            d.settle();
            assert_eq!(head_hash(&repo), second);

            open_dialog(&mut d);
            d.type_text("b changed for base");
            d.click_label("Commit Squash");
            d.run_until("the squash commit", |app| {
                app.local_jobs_pending == 0 && status_text(app).starts_with("Created squash commit")
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%B"]).trim(),
                "squash! base\n\nb changed for base"
            );
            assert_eq!(git_stdout(&repo, &["status", "--porcelain"]), "");
        }
    );
}

/// A rebase moves the branches stacked on the commits it replays,
/// and says which; `rebase.updateRefs` set to false in Settings keeps them where they are.
#[test]
fn e2e_a_rebase_moves_the_stacked_branches_unless_settings_say_no() {
    run_isolated!(
        "e2e_a_rebase_moves_the_stacked_branches_unless_settings_say_no",
        |area| {
            use crate::modals::command_palette::PaletteCommand;
            let repo = fixture_repo(area);
            git(&repo, &["stash", "-q"]);
            let commit = |file: &str, message: &str| {
                fs::write(repo.join(file), format!("{message}\n")).expect("write a file");
                git(&repo, &["add", "--", file]);
                git(&repo, &["commit", "-qm", message]);
            };
            git(&repo, &["checkout", "-q", "-b", "part1"]);
            commit("p1.txt", "p1");
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            commit("p2.txt", "p2");
            git(&repo, &["checkout", "-q", "main"]);
            commit("m.txt", "main moved");
            git(&repo, &["checkout", "-q", "feature"]);
            // Untracked: the rebase goes on with it, and Driver::open has a change to wait for.
            fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
            let mut d = Driver::open(&repo);
            let on_main = |repo: &Path, branch: &str| {
                git_output_ok(repo, &["merge-base", "--is-ancestor", "main", branch])
            };

            d.app
                .execute_palette_command(PaletteCommand::RebaseCurrentOnto);
            d.settle();
            d.type_text("main");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the rebase", |app| {
                status_text(app).starts_with("Rebased onto 'main'")
            });
            assert!(on_main(&repo, "feature"));
            assert!(on_main(&repo, "part1"), "the stacked branch moved too");
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "feature~1"]),
                git_stdout(&repo, &["rev-parse", "part1"])
            );
            assert!(
                status_text(&d.app).contains("'part1', stacked on its commits, moved with them."),
                "{}",
                status_text(&d.app)
            );

            // rebase.updateRefs=false, chosen in Settings: the next rebase leaves it.
            d.app
                .execute_palette_command(PaletteCommand::OpenIdentitySettings);
            d.app.settings_state.search_query = "updateRefs".into();
            d.run_until("rebase.updateRefs read for the card", |app| {
                app.settings_state.git_config.is_some()
            });
            d.settle();
            assert!(
                d.has("Stacked Branches on Rebase (rebase.updateRefs)"),
                "{:?}",
                d.visible_labels()
            );
            let this_repository_false = d
                .widget_matches("false")
                .into_iter()
                .filter(|widget| widget.role == Role::RadioButton)
                .min_by(|a, b| a.center.y.total_cmp(&b.center.y))
                .expect("the repository's false")
                .center;
            d.click(this_repository_false);
            // Never a git reading the file while the job's writes it: Windows can refuse it.
            d.run_until("rebase.updateRefs written by its job", |app| {
                app.settings_state.feedback_message.is_some()
            });
            assert_eq!(
                git_stdout(
                    &repo,
                    &["config", "--local", "--default=", "rebase.updateRefs"],
                )
                .trim(),
                "false"
            );
            let part1 = git_stdout(&repo, &["rev-parse", "part1"]);
            git(&repo, &["checkout", "-q", "main"]);
            commit("m2.txt", "main moved again");
            git(&repo, &["checkout", "-q", "feature"]);
            d.app.execute_palette_command(PaletteCommand::ShowGraph);
            d.app.refresh_state();
            d.settle();
            d.app
                .execute_palette_command(PaletteCommand::RebaseCurrentOnto);
            d.settle();
            d.type_text("main");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the second rebase", |app| {
                status_text(app).starts_with("Rebased onto 'main'")
                    && !status_text(app).contains("part1")
            });
            assert!(on_main(&repo, "feature"));
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "part1"]),
                part1,
                "left where it was"
            );
        }
    );
}

/// `fixture_repo` with two more commits, "third" (`third.txt`) and "fourth" (`fourth.txt`), and
/// its unstaged edit of `dir/b.txt`.
pub(super) fn drop_fixture(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    for name in ["third", "fourth"] {
        fs::write(repo.join(format!("{name}.txt")), format!("{name}\n")).expect("write");
        git(&repo, &["add", &format!("{name}.txt")]);
        git(&repo, &["commit", "-qm", name]);
    }
    repo
}

pub(super) fn rev(repo: &Path, rev: &str) -> String {
    git_stdout(repo, &["rev-parse", rev]).trim().to_string()
}

pub(super) fn subjects(repo: &Path) -> String {
    git_stdout(repo, &["log", "--format=%s"])
        .trim()
        .replace('\n', " ")
}

pub(super) fn drop_asked(app: &CtrlGitApp) -> bool {
    matches!(app.prompt_modal, Some(PromptModal::DropCommits(_)))
}

/// Selects the commits of `revs` in the graph by clicking their rows (Ctrl+click after the
/// first).
pub(super) fn select_rows(d: &mut Driver, repo: &Path, revs: &[(&str, &str)]) {
    for (index, (revision, subject)) in revs.iter().enumerate() {
        let hash = rev(repo, revision);
        let row = d
            .commit_row(&hash[..7], subject)
            .unwrap_or_else(|| panic!("no row for {subject}: {:?}", d.visible_labels()));
        if index == 0 {
            d.click(row);
        } else {
            d.ctrl_click(row);
        }
        d.settle();
    }
    assert_eq!(d.app.selected_hashes.len(), revs.len());
}

#[test]
fn e2e_commits_dropped_from_the_commit_menu_ask_first_and_undo_puts_them_back() {
    run_isolated!(
        "e2e_commits_dropped_from_the_commit_menu_ask_first_and_undo_puts_them_back",
        |area| {
            let repo = drop_fixture(area);
            let tip = rev(&repo, "HEAD");
            let second = rev(&repo, "HEAD~2");
            let mut d = Driver::open(&repo);
            select_rows(&mut d, &repo, &[("HEAD~2", "second"), ("HEAD", "fourth")]);

            // Not contiguous: "third" between them stays.
            let before = d.texts.clone();
            d.context_click_label("second");
            d.click_label("\u{E4A6} Drop 2 Commits...");
            d.run_until("the question", drop_asked);
            d.settle_until_still();
            assert_eq!(d.dialog_title().as_deref(), Some("Drop Commits"));
            assert!(
                d.has_text_starting_with(&format!("{}  second", &second[..7])),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has_text_starting_with("The 1 commit(s) after them are replayed"));
            assert!(
                d.has_text_starting_with("Your uncommitted changes are put aside"),
                "the unstaged edit is said"
            );
            assert!(d.has("Undo puts them back on 'main'."));
            d.assert_window_on_screen("Drop Commits", "when it opens");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "Esc cancels");
            d.key(Key::Delete, Modifiers::NONE);
            d.run_until("the question again", drop_asked);
            d.settle_until_still();
            assert_eq!(d.overlay_problems(&before), Vec::<String>::new());

            // Cancel keeps everything.
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(rev(&repo, "HEAD"), tip);

            // Delete asks the same question for the same selection.
            d.key(Key::Delete, Modifiers::NONE);
            d.run_until("the question again", drop_asked);
            d.click_label("Drop 2 Commits");
            d.run_until("the drop", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.head.as_deref() != Some(tip.as_str()))
            });
            assert_eq!(subjects(&repo), "third base");
            assert!(
                status_text(&d.app).starts_with("Dropped 2 commits from 'main'"),
                "{}",
                status_text(&d.app)
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n",
                "the uncommitted edit came back"
            );

            d.click_label("Undo");
            d.run_until("the undo", |app| app.local_jobs_pending == 0);
            assert_eq!(rev(&repo, "HEAD"), tip, "{}", status_text(&d.app));
            assert!(status_text(&d.app).starts_with("Undid the drop"));
            assert_eq!(subjects(&repo), "fourth third second base");
        }
    );
}

#[test]
fn e2e_review_in_the_rebase_editor_starts_with_the_commits_set_to_drop() {
    run_isolated!(
        "e2e_review_in_the_rebase_editor_starts_with_the_commits_set_to_drop",
        |area| {
            let repo = drop_fixture(area);
            let third = rev(&repo, "HEAD~1");
            let mut d = Driver::open(&repo);
            select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
            d.key(Key::Delete, Modifiers::NONE);
            d.run_until("the question", drop_asked);
            d.settle_until_still();
            assert_eq!(d.dialog_title().as_deref(), Some("Drop Commit"));
            d.click_label("Review in Rebase Editor...");
            d.run_until("the editor", |app| app.rebase_editor.is_some());
            d.settle_until_still();
            let editor = d.app.rebase_editor.as_ref().unwrap();
            let dropped: Vec<String> = editor
                .steps()
                .into_iter()
                .filter(|step| step.action == ctrlgit_core::RebaseAction::Drop)
                .map(|step| step.hash)
                .collect();
            assert_eq!(dropped, [third]);
            assert!(
                d.has("1 commit will be dropped"),
                "{:?}",
                d.visible_labels()
            );

            // Delete in the editor drops the row selected too: "fourth", the newest.
            d.key(Key::ArrowUp, Modifiers::NONE);
            d.key(Key::Delete, Modifiers::NONE);
            d.settle();
            assert!(
                d.has("2 commits will be dropped"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Start Rebase");
            d.run_until("the rebase", |app| {
                app.rebase_editor.is_none() && app.local_jobs_pending == 0
            });
            assert_eq!(subjects(&repo), "second base");
        }
    );
}

#[test]
fn e2e_delete_drops_commits_only_when_the_graph_has_the_keys() {
    run_isolated!(
        "e2e_delete_drops_commits_only_when_the_graph_has_the_keys",
        |area| {
            let repo = drop_fixture(area);
            let mut d = Driver::open(&repo);
            select_rows(&mut d, &repo, &[("HEAD", "fourth")]);

            // Typing in the graph's search: Delete is the field's.
            d.key(Key::F, Modifiers::COMMAND);
            d.settle();
            d.type_text("fo");
            d.key(Key::Delete, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "not while typing");
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // The palette open: its keys.
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            assert!(d.app.command_palette.is_open);
            d.key(Key::Delete, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "not under the palette");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // The working-tree row is not a commit.
            d.app.selected_hashes = ["WORKTREE".to_string()].into_iter().collect();
            d.key(Key::Delete, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "nothing to drop");

            // A commit selected and the graph's keys: asked.
            select_rows(&mut d, &repo, &[("HEAD", "fourth")]);
            d.key(Key::Delete, Modifiers::NONE);
            d.run_until("the question", drop_asked);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "Esc cancels");
            assert_eq!(subjects(&repo), "fourth third second base");
        }
    );
}

#[test]
fn e2e_the_palette_drops_the_selected_commits_and_says_why_it_cannot() {
    run_isolated!(
        "e2e_the_palette_drops_the_selected_commits_and_says_why_it_cannot",
        |area| {
            let repo = drop_fixture(area);
            let elsewhere = commit_on_branch(&repo, "side", "side.txt");
            let mut d = Driver::open(&repo);
            let command = crate::modals::command_palette::PaletteCommand::DropSelectedCommits;
            d.app.selected_hashes.clear();
            assert_eq!(
                command.unavailable(&d.app.palette_context()),
                Some("Select the commits to drop in the graph first")
            );
            d.app.selected_hashes = [elsewhere].into_iter().collect();
            d.settle();
            assert_eq!(
                command.unavailable(&d.app.palette_context()),
                Some("A selected commit is not on the branch checked out")
            );
            d.app.selected_hashes = ["WORKTREE".to_string()].into_iter().collect();
            assert!(command.unavailable(&d.app.palette_context()).is_some());

            select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
            assert_eq!(command.unavailable(&d.app.palette_context()), None);
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            d.type_text("drop selected commits");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the question", drop_asked);
            d.click_label("Drop Commit");
            d.run_until("the drop", |app| app.local_jobs_pending == 0);
            assert_eq!(subjects(&repo), "fourth second base");
        }
    );
}

#[test]
fn e2e_a_drop_stopped_by_a_conflict_says_so_in_the_operation_panel() {
    run_isolated!(
        "e2e_a_drop_stopped_by_a_conflict_says_so_in_the_operation_panel",
        |area| {
            let repo = fixture_repo(area);
            for (content, subject) in [("1\n", "one"), ("2\n", "two"), ("3\n", "three")] {
                fs::write(repo.join("f.txt"), content).expect("write");
                git(&repo, &["add", "f.txt"]);
                git(&repo, &["commit", "-qm", subject]);
            }
            let mut d = Driver::open(&repo);
            select_rows(&mut d, &repo, &[("HEAD~1", "two")]);
            d.key(Key::Delete, Modifiers::NONE);
            d.run_until("the question", drop_asked);
            d.click_label("Drop Commit");
            d.run_until("the drop to stop", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
            });
            assert!(
                status_text(&d.app).contains("conflict"),
                "{}",
                status_text(&d.app)
            );
            d.settle_until_still();
            assert!(d.has("Drop Conflicts"), "{:?}", d.visible_labels());
            git(&repo, &["rebase", "--abort"]);
        }
    );
}

/// Code review of 2026-11-25, M7: a stash applied in conflict leaves files unmerged and no
/// operation in progress. The palette does not offer *Git: Drop Selected Commits…*, and
/// `Delete` is refused before the question (git would refuse the drop after it).
#[test]
fn e2e_drop_is_not_offered_while_a_stash_apply_left_conflicts() {
    run_isolated!(
        "e2e_drop_is_not_offered_while_a_stash_apply_left_conflicts",
        |area| {
            let repo = drop_fixture(area);
            git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
            fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
            git(&repo, &["commit", "-qam", "clash"]);
            let applied = Command::new("git")
                .args(["stash", "apply"])
                .current_dir(&repo)
                .output()
                .expect("git stash apply");
            assert!(!applied.status.success(), "the apply conflicts");
            let head = rev(&repo, "HEAD");
            let mut d = Driver::open(&repo);
            d.run_until("the conflict to be read", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.conflict_files.is_empty())
            });
            // The merge tool holds the middle: the commit is selected as a graph click does.
            d.app.selected_hashes = [rev(&repo, "HEAD~2")].into_iter().collect();
            d.settle();
            let said = crate::modals::command_palette::PaletteCommand::DropSelectedCommits
                .unavailable(&d.app.palette_context());
            assert_eq!(said, Some("Resolve or undo the conflicts first"));

            d.app.request_drop_commits(vec![rev(&repo, "HEAD~2")]);
            d.run_until("the refusal", |app| {
                !app.git_action_running()
                    && status_text(app).contains("resolve or undo the conflicts first")
            });
            d.settle();
            assert!(!drop_asked(&d.app), "asked although git refuses the drop");
            assert_eq!(rev(&repo, "HEAD"), head);
        }
    );
}

// The rebase editor's keys while a dialog, a menu or the sidebar's picks are on screen (review
// 2026-11-25, A10, M26, M28): the editor's keys are its own only when nothing is on top of it,
// and the keys that close something on top reach nothing behind it.

/// A repository with one commit and an untracked file, beside the one shown.
fn other_repo(area: &Path, name: &str) -> String {
    let path = area.join(name);
    fs::create_dir_all(&path).expect("repository folder");
    git(&path, &["init", "-q", "-b", "main"]);
    git(&path, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&path, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&path, &["commit", "-q", "--allow-empty", "-m", "first"]);
    fs::write(path.join("new.txt"), "new\n").expect("untracked file");
    canonical_path(&path)
        .expect("canonical")
        .to_string_lossy()
        .to_string()
}

/// `drop_fixture` with two stashes, the working tree left with a change.
fn repo_with_stashes(area: &Path) -> PathBuf {
    let repo = drop_fixture(area);
    for name in ["first", "second"] {
        fs::write(repo.join("a.txt"), format!("{name}\n")).expect("edit a.txt");
        git(&repo, &["stash", "push", "-q", "-m", name]);
    }
    fs::write(repo.join("a.txt"), "local\n").expect("edit a.txt");
    repo
}

/// Opens the rebase editor on the last two commits, as the graph's menu does.
fn open_rebase_editor(d: &mut Driver, repo: &Path) {
    let hash = rev(repo, "HEAD~1");
    d.app.open_branch_rebase_editor_with(&[hash], None, false);
    d.run_until("the editor", |app| app.rebase_editor.is_some());
    d.settle_until_still();
}

/// Clicks the action box of the row set to Reword: its list opens.
fn open_action_list(d: &mut Driver) {
    let label = ctrlgit_core::RebaseAction::Reword.label();
    let at = d
        .text_center(label)
        .unwrap_or_else(|| panic!("no `{label}`: {:?}", d.visible_labels()));
    d.click(at);
    d.settle();
}

/// Picks both stashes in the sidebar (click, Shift+click).
fn pick_both_stashes(d: &mut Driver) {
    d.run_until("the stashes", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| r.stashes.len() == 2)
    });
    d.settle();
    let row = |d: &Driver, r: &str| d.target(&format!("Stash {r}")).expect("stash row");
    let first = row(d, "stash@{0}");
    d.click(first);
    let last = row(d, "stash@{1}");
    d.shift_click(last);
    assert_eq!(d.app.sidebar_state.picks.names.len(), 2);
}

/// The rebase editor with a plan changed, another repository's tab chosen: *Leave This
/// Repository?* asks, and its Escape (*Stay (Esc)*) only closes the question: the editor and
/// its plan stay, ready to start.
#[test]
fn fd_stay_with_escape_keeps_the_rebase_editor() {
    run_isolated!("fd_stay_with_escape_keeps_the_rebase_editor", |area| {
        let repo = drop_fixture(area);
        let other = other_repo(area, "other");
        let mut d = Driver::open(&repo);
        let root = d.app.repo_root.clone();
        d.app.open_repo_tabs = vec![root.clone(), other.clone()];
        select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
        d.key(Key::Delete, Modifiers::NONE);
        d.run_until("the question", drop_asked);
        d.settle_until_still();
        d.click_label("Review in Rebase Editor...");
        d.run_until("the editor", |app| app.rebase_editor.is_some());
        d.settle_until_still();
        d.app
            .rebase_editor
            .as_mut()
            .unwrap()
            .set_action(0, ctrlgit_core::RebaseAction::Reword);
        d.settle();
        assert!(d.app.rebase_editor.as_ref().unwrap().is_modified());

        // The other tab clicked on the bar.
        let tab = d
            .widgets
            .iter()
            .find(|w| w.role == Role::Tab && w.label.starts_with("other"))
            .map(|w| w.center)
            .unwrap_or_else(|| panic!("no tab: {:?}", d.visible_labels()));
        d.click(tab);
        d.settle_until_still();
        assert!(d.has("Leave This Repository?"), "{:?}", d.visible_labels());
        // The editor's keys wait behind the question: D marks nothing.
        let actions = |d: &Driver| -> Vec<ctrlgit_core::RebaseAction> {
            let editor = d.app.rebase_editor.as_ref().expect("the editor");
            editor.rows.iter().map(|r| r.action).collect()
        };
        let before = actions(&d);
        d.key(Key::D, Modifiers::NONE);
        d.settle();
        assert_eq!(actions(&d), before, "D behind the question marked a row");
        d.key(Key::Escape, Modifiers::NONE);
        d.settle_until_still();
        let editor = d.app.rebase_editor.as_ref().map(|e| e.is_modified());
        assert!(d.app.prompt_modal.is_none(), "the question stays");
        assert_eq!(d.app.repo_root, root, "left the repository");
        assert_eq!(
            editor,
            Some(true),
            "Stay (Esc) closed the rebase editor too (plan lost)"
        );
        // Once the question is gone the Escape is the editor's again.
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(
            d.app.rebase_editor.is_none(),
            "Esc in the editor cancels it"
        );
    });
}

/// Delete in the rebase editor marks the row *drop*. Stashes picked in the sidebar earlier are
/// not its business: nothing asks to drop them.
#[test]
fn adv_delete_in_the_rebase_editor_does_not_ask_to_drop_the_stashes_picked_earlier() {
    run_isolated!(
        "adv_delete_in_the_rebase_editor_does_not_ask_to_drop_the_stashes_picked_earlier",
        |area| {
            let repo = repo_with_stashes(area);
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            pick_both_stashes(&mut d);
            open_rebase_editor(&mut d, &repo);
            d.key(Key::Delete, Modifiers::NONE);
            d.settle();
            let editor = d.app.rebase_editor.as_ref().expect("the editor stays");
            assert_eq!(
                editor.rows[editor.selected].action,
                ctrlgit_core::RebaseAction::Drop,
                "Delete marks the row"
            );
            assert!(
                d.app.prompt_modal.is_none(),
                "Delete in the rebase editor also opened: {:?}",
                d.visible_labels()
                    .into_iter()
                    .filter(|l| l.contains("tash"))
                    .collect::<Vec<_>>()
            );
        }
    );
}

/// The same with *Confirm before dropping a stash* off: nothing is dropped.
#[test]
fn adv_delete_in_the_rebase_editor_keeps_the_stashes_picked_earlier() {
    run_isolated!(
        "adv_delete_in_the_rebase_editor_keeps_the_stashes_picked_earlier",
        |area| {
            let repo = repo_with_stashes(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.sidebar_state.stashes_open = true;
                app.config.confirm_drop_stash = false;
            });
            pick_both_stashes(&mut d);
            open_rebase_editor(&mut d, &repo);
            d.key(Key::Delete, Modifiers::NONE);
            d.settle();
            d.run_until("the jobs", jobs_and_their_refresh_done);
            d.settle_until_still();
            assert_eq!(
                git_stdout(&repo, &["stash", "list"]).lines().count(),
                2,
                "Delete in the rebase editor dropped the stashes picked in the sidebar"
            );
        }
    );
}

/// Esc with the action list of a row open closes the list (egui does), not the editor with
/// its plan.
#[test]
fn adv_escape_closes_the_action_list_not_the_rebase_editor() {
    run_isolated!(
        "adv_escape_closes_the_action_list_not_the_rebase_editor",
        |area| {
            let repo = drop_fixture(area);
            let mut d = Driver::open(&repo);
            open_rebase_editor(&mut d, &repo);
            d.app
                .rebase_editor
                .as_mut()
                .unwrap()
                .set_action(0, ctrlgit_core::RebaseAction::Reword);
            d.settle();
            open_action_list(&mut d);
            assert!(
                egui::Popup::is_any_open(&d.ctx),
                "the action list: {:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(
                d.app.rebase_editor.is_some(),
                "Esc on the open action list closed the rebase editor (plan lost)"
            );
            assert!(!egui::Popup::is_any_open(&d.ctx), "the list is closed");
        }
    );
}

/// Delete with the action list of a row open is the list's, not the row's.
#[test]
fn adv_delete_with_the_action_list_open_does_not_mark_the_row() {
    run_isolated!(
        "adv_delete_with_the_action_list_open_does_not_mark_the_row",
        |area| {
            let repo = drop_fixture(area);
            let mut d = Driver::open(&repo);
            open_rebase_editor(&mut d, &repo);
            d.app
                .rebase_editor
                .as_mut()
                .unwrap()
                .set_action(0, ctrlgit_core::RebaseAction::Reword);
            d.settle();
            open_action_list(&mut d);
            assert!(egui::Popup::is_any_open(&d.ctx));
            let actions = |d: &Driver| -> Vec<ctrlgit_core::RebaseAction> {
                let editor = d.app.rebase_editor.as_ref().unwrap();
                editor.rows.iter().map(|r| r.action).collect()
            };
            let before = actions(&d);
            for key in [Key::Delete, Key::D, Key::ArrowDown] {
                d.key(key, Modifiers::NONE);
                d.settle();
            }
            assert_eq!(
                before,
                actions(&d),
                "a key under the open list changed a row"
            );
        }
    );
}

/// Commits selected in the graph with a click and a Shift+click, one taken out with Ctrl+click,
/// dropped with Delete: the drop removes exactly them, and what stays selected is the row now
/// where the first one dropped was, alone (the commits above them, replayed in the same second,
/// are not taken for the dropped ones' new versions: review 2026-11-25, B18).
#[test]
fn fd_drop_a_shift_click_range_with_delete() {
    run_isolated!("fd_drop_a_shift_click_range_with_delete", |area| {
        let repo = drop_fixture(area);
        for name in ["fifth", "sixth"] {
            fs::write(repo.join(format!("{name}.txt")), format!("{name}\n")).expect("write");
            git(&repo, &["add", &format!("{name}.txt")]);
            git(&repo, &["commit", "-qm", name]);
        }
        let mut d = Driver::open(&repo);
        let row = |d: &Driver, r: &str, s: &str| {
            d.commit_row(&rev(&repo, r)[..7], s)
                .unwrap_or_else(|| panic!("no row {s}: {:?}", d.visible_labels()))
        };
        // sixth fifth fourth third second base: fifth, Shift to third, Ctrl takes fourth out.
        let p = row(&d, "HEAD~1", "fifth");
        d.click(p);
        let p = row(&d, "HEAD~3", "third");
        d.shift_click(p);
        assert_eq!(
            d.app.selected_hashes.len(),
            3,
            "{:?}",
            d.app.selected_hashes
        );
        let p = row(&d, "HEAD~2", "fourth");
        d.ctrl_click(p);
        assert_eq!(d.app.selected_hashes.len(), 2, "Ctrl takes fourth out");
        d.key(Key::Delete, Modifiers::NONE);
        d.run_until("the question", drop_asked);
        d.settle_until_still();
        assert_eq!(d.dialog_title().as_deref(), Some("Drop Commits"));
        d.click_label("Drop 2 Commits");
        d.run_until("the drop", |app| {
            app.local_jobs_pending == 0 && app.prompt_modal.is_none() && !app.is_refreshing
        });
        d.settle_until_still();
        assert_eq!(
            subjects(&repo),
            "sixth fourth second base",
            "{}",
            status_text(&d.app)
        );
        let named: Vec<String> = d
            .app
            .selected_hashes
            .iter()
            .map(|h| {
                git_stdout(&repo, &["log", "-1", "--format=%s", h])
                    .trim()
                    .to_string()
            })
            .collect();
        // The row now where `fifth` was: `fourth` replayed, alone. Before, `sixth` and `fourth`
        // replayed were both taken for new versions of the commits dropped.
        assert_eq!(
            named,
            ["fourth"],
            "the selection: {:?}",
            d.app.selected_hashes
        );
    });
}

/// A refresh that lands while a drop's rebase replays the commits reads them twice, the new ones
/// above the old: the selection is still followed from the rows the user dropped from, not from
/// those, and is the row now where the first commit dropped was. From the rows in between,
/// `second` was selected (Windows suite, 14/12/2026).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn rebase_drop_commits__a_refresh_in_the_middle_keeps_the_selection_in_its_place() {
    run_isolated!(
        "rebase_drop_commits__a_refresh_in_the_middle_keeps_the_selection_in_its_place",
        |area| {
            let repo = drop_fixture(area);
            for name in ["fifth", "sixth"] {
                fs::write(repo.join(format!("{name}.txt")), format!("{name}\n")).expect("write");
                git(&repo, &["add", &format!("{name}.txt")]);
                git(&repo, &["commit", "-qm", name]);
            }
            // `sixth`, replayed after `fourth`, waits for the test.
            let go = area.join("go");
            super::hooks::hook(
                &repo,
                "prepare-commit-msg",
                &format!(
                    "grep -q sixth \"$1\" || exit 0\ni=0\nwhile [ ! -e '{}' ] && [ $i -lt 300 ]; do sleep 0.1; i=$((i+1)); done",
                    go.to_str().expect("UTF-8 path").replace('\\', "/")
                ),
            );
            let mut d = super::hooks::open(&repo);
            select_rows(&mut d, &repo, &[("HEAD~1", "fifth"), ("HEAD~3", "third")]);
            d.key(Key::Delete, Modifiers::NONE);
            d.run_until("the question", drop_asked);
            d.settle_until_still();
            d.click_label("Drop 2 Commits");
            let fourths = |app: &CtrlGitApp| {
                app.repo_state.as_ref().map_or(0, |r| {
                    r.rows.iter().filter(|row| row.subject == "fourth").count()
                })
            };
            for _ in 0..200 {
                if fourths(&d.app) == 2 {
                    break;
                }
                d.app.refresh_state();
                d.run_until("a refresh in the middle", |app| !app.is_refreshing);
            }
            assert_eq!(fourths(&d.app), 2, "{}", status_text(&d.app));
            assert!(d.app.local_jobs_pending > 0, "the drop still runs");
            fs::write(&go, "").expect("let the rebase go on");
            d.run_until("the drop", |app| {
                app.local_jobs_pending == 0 && app.prompt_modal.is_none() && !app.is_refreshing
            });
            d.settle_until_still();
            assert_eq!(subjects(&repo), "sixth fourth second base");
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([rev(&repo, "HEAD~1")]),
                "`fourth` replayed, alone"
            );
            assert!(
                d.app.follow_from.rows.is_none(),
                "the rows of before are let go"
            );
        }
    );
}

/// A branch `name` with a commit of its own on `main~3`, committed `minutes` from now: above the
/// other commits in the rows, which are by date.
fn branch_dated(repo: &Path, name: &str, minutes: u64) {
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("a clock")
        .as_secs()
        + minutes * 60;
    let made = std::process::Command::new("git")
        .args(["commit-tree", "-p", "main~3", "-m", name, "main~3^{tree}"])
        .env("GIT_COMMITTER_DATE", format!("@{at} +0000"))
        .current_dir(repo)
        .output()
        .expect("commit-tree");
    assert!(made.status.success(), "{made:?}");
    let id = String::from_utf8_lossy(&made.stdout).trim().to_string();
    git(repo, &["branch", name, &id]);
}

/// `main` with the branches `dated` ([`branch_dated`]), its rebase onto another branch stopped at
/// a conflict and read by the app.
fn rebase_stopped_with_branches(area: &Path, dated: &[(&str, u64)]) -> (PathBuf, Driver) {
    let repo = drop_fixture(area);
    git(&repo, &["checkout", "-q", "--", "."]);
    let commit = |file: &str, text: &str, subject: &str| {
        fs::write(repo.join(file), text).expect("write");
        git(&repo, &["add", file]);
        git(&repo, &["commit", "-qm", subject]);
    };
    for (name, minutes) in dated {
        branch_dated(&repo, name, *minutes);
    }
    git(&repo, &["checkout", "-q", "-b", "onto", "main~3"]);
    commit("clash.txt", "theirs\n", "onto work");
    git(&repo, &["checkout", "-q", "main"]);
    commit("clash.txt", "ours\n", "clash");
    // A change of the working tree, for `Driver::open`.
    fs::write(repo.join("new.txt"), "new\n").expect("write");
    let mut d = super::hooks::open(&repo);
    let rebase = std::process::Command::new("git")
        .args(["rebase", "onto"])
        .current_dir(&repo)
        .output()
        .expect("rebase");
    assert!(!rebase.status.success(), "it stops at the conflict");
    d.app.refresh_state();
    d.run_until("the rebase stopped", |app| {
        !app.is_refreshing
            && app
                .repo_state
                .as_ref()
                .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
    });
    d.settle();
    (repo, d)
}

/// The hashes of the graph's rows.
fn rows_shown(d: &Driver) -> Vec<String> {
    d.app.repo_state.as_ref().map_or_else(Vec::new, |r| {
        r.rows.iter().map(|row| row.hash.clone()).collect()
    })
}

/// Deletes the branch `name` as a terminal does, and has the app read it.
fn delete_branch_and_read(d: &mut Driver, repo: &Path, name: &str) {
    git(repo, &["branch", "-qD", name]);
    d.app.refresh_state();
    d.run_until("the branch gone", |app| {
        !app.is_refreshing
            && app
                .repo_state
                .as_ref()
                .is_some_and(|r| !r.branches.iter().any(|b| b.name == name))
    });
}

/// While a rebase is stopped, a selection made since is followed from the rows it was made in,
/// not from those of before the rebase.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_select_commit__a_selection_made_while_a_rebase_is_stopped_goes_to_the_next_row() {
    run_isolated!(
        "graph_select_commit__a_selection_made_while_a_rebase_is_stopped_goes_to_the_next_row",
        |area| {
            let (repo, mut d) = rebase_stopped_with_branches(area, &[("side", 40)]);
            // A commit that came since, above it: its row is one lower than before the rebase.
            branch_dated(&repo, "newer", 60);
            d.app.refresh_state();
            d.run_until("the new branch", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branches.iter().any(|b| b.name == "newer"))
            });
            let side = rev(&repo, "side");
            let rows = rows_shown(&d);
            let at = rows.iter().position(|hash| *hash == side).expect("its row");
            assert_eq!(rows[at - 1], rev(&repo, "newer"), "{rows:?}");
            d.app.selected_hashes = HashSet::from([side]);
            delete_branch_and_read(&mut d, &repo, "side");
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([rows[at + 1].clone()]),
                "the row after it: {rows:?}"
            );
        }
    );
}

/// While a rebase is stopped, two selected commits go one after the other, each with an action of
/// its own: the second gives the selection to its own row, not to the first one's.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_select_commit__two_deletions_apart_while_a_rebase_is_stopped_keep_no_place() {
    run_isolated!(
        "graph_select_commit__two_deletions_apart_while_a_rebase_is_stopped_keep_no_place",
        |area| {
            let branches = [("high", 60), ("middle", 50), ("low", 40)];
            let (repo, mut d) = rebase_stopped_with_branches(area, &branches);
            let [high, middle, low] = branches.map(|(name, _)| rev(&repo, name));
            let rows = rows_shown(&d);
            let at = rows.iter().position(|hash| *hash == low).expect("its row");
            assert_eq!(rows[at - 2..at], [high.clone(), middle], "{rows:?}");
            d.app.selected_hashes = HashSet::from([high, low.clone()]);
            delete_branch_and_read(&mut d, &repo, "high");
            assert_eq!(d.app.selected_hashes, HashSet::from([low]));
            delete_branch_and_read(&mut d, &repo, "low");
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([rows[at + 1].clone()]),
                "the row after the second: {rows:?}"
            );
        }
    );
}

/// A stage while a rebase is stopped leaves the history where it is: the rows stay the ones shown, the
/// commit selected with them, and once the rebase goes on it is followed to its new version.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_select_commit__a_stage_in_a_stopped_rebase_still_follows_the_commit() {
    run_isolated!(
        "graph_select_commit__a_stage_in_a_stopped_rebase_still_follows_the_commit",
        |area| {
            let (repo, mut d) = rebase_stopped_with_branches(area, &[]);
            // Not replayed yet: the one it stopped at.
            let clash = rev(&repo, "main");
            d.app.select_commit(clash.clone());
            d.settle();
            let rows = d.app.repo_state.as_ref().expect("read").rows.clone();
            for text in ["half\n", "both\n"] {
                fs::write(repo.join("clash.txt"), text).expect("resolve");
                git(&repo, &["add", "clash.txt"]);
                d.app.refresh_state();
                d.run_until("the stage read", |app| {
                    !app.is_refreshing && !app.pending_full_refresh
                });
                assert_eq!(d.app.selected_hashes, HashSet::from([clash.clone()]));
                let now = &d.app.repo_state.as_ref().expect("read").rows;
                assert!(now.same_history(&rows), "the rows shown");
            }
            let ended = std::process::Command::new("git")
                .args(["-c", "core.editor=true", "rebase", "--continue"])
                .current_dir(&repo)
                .output()
                .expect("rebase");
            assert!(ended.status.success(), "{ended:?}");
            d.app.refresh_state();
            d.run_until("the rebase over", |app| {
                let repo = app.repo_state.as_ref();
                !app.is_refreshing && repo.is_some_and(|repo| repo.operation.is_none())
            });
            let new = rev(&repo, "main");
            assert_ne!(new, clash);
            assert_eq!(d.app.selected_hashes, HashSet::from([new]));
        }
    );
}

/// A commit selected while a rebase is stopped, after it was replayed, is followed to its new
/// version once the rebase ends, though the rows it was selected in already had both.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_select_commit__one_selected_while_a_rebase_is_stopped_is_followed_to_its_new_version() {
    run_isolated!(
        "graph_select_commit__one_selected_while_a_rebase_is_stopped_is_followed_to_its_new_version",
        |area| {
            let repo = drop_fixture(area);
            git(&repo, &["checkout", "-q", "--", "."]);
            let commit = |file: &str, text: &str, subject: &str| {
                fs::write(repo.join(file), text).expect("write");
                git(&repo, &["add", file]);
                git(&repo, &["commit", "-qm", subject]);
            };
            git(&repo, &["checkout", "-q", "-b", "onto", "main~3"]);
            commit("clash.txt", "theirs\n", "onto work");
            git(&repo, &["checkout", "-q", "main"]);
            commit("clash.txt", "ours\n", "clash");
            let fourth = rev(&repo, "main~1");
            commit("later.txt", "later\n", "later");
            let later = rev(&repo, "main");
            let fourth_is = |at: &str| {
                assert_eq!(
                    git_stdout(&repo, &["log", "-1", "--format=%s", at]).trim(),
                    "fourth"
                )
            };
            fourth_is("main~2");
            // A change of the working tree, for `Driver::open`.
            fs::write(repo.join("new.txt"), "new\n").expect("write");
            let mut d = super::hooks::open(&repo);
            let rebase = |args: &[&str]| {
                std::process::Command::new("git")
                    .arg("rebase")
                    .args(args)
                    .current_dir(&repo)
                    .output()
                    .expect("rebase")
                    .status
                    .success()
            };
            assert!(!rebase(&["onto"]), "it stops at the conflict");
            d.app.refresh_state();
            d.run_until("the rebase stopped", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
            });
            d.settle();
            // One replayed already, one not yet.
            d.app.selected_hashes = HashSet::from([fourth.clone(), later.clone()]);
            assert!(rebase(&["--skip"]));
            d.app.refresh_state();
            d.run_until("the rebase over", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            fourth_is("main~1");
            assert_ne!(rev(&repo, "main~1"), fourth);
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([rev(&repo, "main~1"), rev(&repo, "main")]),
                "'fourth' and 'later', replayed: {}",
                subjects(&repo)
            );
        }
    );
}

/// Esc with the Git console open over the rebase editor closes the console, and only that: the
/// editor and its plan stay (the next Esc is the editor's).
#[test]
fn e2e_escape_closes_the_console_not_the_rebase_editor_under_it() {
    run_isolated!(
        "e2e_escape_closes_the_console_not_the_rebase_editor_under_it",
        |area| {
            let repo = drop_fixture(area);
            let mut d = Driver::open(&repo);
            open_rebase_editor(&mut d, &repo);
            d.app.console_state.is_open = true;
            d.settle();
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(!d.app.console_state.is_open, "Esc closes the console");
            assert!(
                d.app.rebase_editor.is_some(),
                "the same Esc cancelled the rebase editor"
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(
                d.app.rebase_editor.is_none(),
                "the next Esc is the editor's"
            );
        }
    );
}

/// `fixture_repo` with `topic` from `main`'s "second" (commits "topic one" and "topic two") and
/// `main` moved on ("main work"): diverged. Checked out: `main`, with its unstaged edit.
fn diverged_topic(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["stash", "-q"]);
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    for name in ["topic one", "topic two"] {
        let file = format!("{}.txt", name.replace(' ', "-"));
        fs::write(repo.join(&file), format!("{name}\n")).expect("write a topic file");
        git(&repo, &["add", "--", &file]);
        git(&repo, &["commit", "-qm", name]);
    }
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("main.txt"), "main\n").expect("write main.txt");
    git(&repo, &["add", "--", "main.txt"]);
    git(&repo, &["commit", "-qm", "main work"]);
    git(&repo, &["stash", "pop", "-q"]);
    repo
}

/// *Interactive Rebase 'topic' onto 'main'…* of the drop menu, `topic` not checked out: the
/// editor opens with topic's commits main lacks and says it checks `topic` out first; Start
/// checks it out and rewrites it onto main as planned, the change of the working tree kept.
#[test]
fn e2e_a_branch_dropped_on_another_is_rebased_interactively_onto_it() {
    run_isolated!(
        "e2e_a_branch_dropped_on_another_is_rebased_interactively_onto_it",
        |area| {
            let repo = diverged_topic(area);
            let main = git_stdout(&repo, &["rev-parse", "main"]).trim().to_string();
            let mut d = Driver::open(&repo);

            d.drag_label_onto("Local branch topic", "Branch label main");
            assert!(d.app.branch_drop_menu.is_some(), "{:?}", d.visible_labels());
            assert!(d.has("\u{E026} Interactive Rebase 'main' onto 'topic'…"));
            d.click_label("\u{E026} Interactive Rebase 'topic' onto 'main'…");
            d.target("Start Rebase").expect("the editor is shown");
            assert!(
                d.has("Checks out 'topic' first."),
                "{:?}",
                d.visible_labels()
            );
            let editor = d.app.rebase_editor.as_mut().expect("the editor");
            assert_eq!(
                editor
                    .rows
                    .iter()
                    .map(|row| row.commit.subject().to_string())
                    .collect::<Vec<_>>(),
                ["topic two", "topic one"],
                "newest first"
            );
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "main",
                "nothing checked out before Start"
            );
            editor.set_action(0, ctrlgit_core::interactive_rebase::RebaseAction::Squash);
            d.settle();
            d.click_label("Start Rebase");
            d.run_until("the rebase", |app| {
                app.rebase_editor.is_none() && jobs_and_their_refresh_done(app)
            });
            let status = status_text(&d.app);
            assert!(status.contains("Interactive rebase completed"), "{status}");
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "topic"
            );
            assert_eq!(
                git_stdout(&repo, &["merge-base", "main", "topic"]).trim(),
                main
            );
            assert_eq!(
                git_stdout(&repo, &["log", "--format=%B", "main..topic"]).trim(),
                "topic one\n\ntopic two",
                "squashed, both messages kept"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read dir/b.txt"),
                "bee changed\n",
                "the change of the working tree is kept"
            );
        }
    );
}

/// *Git: Interactive Rebase Current Branch onto…* of the palette: the branch picked next, the
/// editor warning that pushed commits will need a force push, and the rebase onto it; a branch
/// that already has every commit is said in the status, with no editor.
#[test]
fn e2e_the_palette_rebases_the_current_branch_interactively_onto_a_branch() {
    run_isolated!(
        "e2e_the_palette_rebases_the_current_branch_interactively_onto_a_branch",
        |area| {
            use crate::modals::command_palette::PaletteCommand;
            let repo = diverged_topic(area);
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "topic"]);
            git(&repo, &["stash", "pop", "-q"]);
            // topic is on a remote already.
            git(&repo, &["update-ref", "refs/remotes/origin/topic", "topic"]);
            let main = git_stdout(&repo, &["rev-parse", "main"]).trim().to_string();
            let mut d = Driver::open(&repo);

            d.app
                .execute_palette_command(PaletteCommand::InteractiveRebaseCurrentOnto);
            d.settle();
            d.type_text("main");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.target("Start Rebase").expect("the editor is shown");
            assert!(
                d.has("Some of these commits are already on a remote: the branch will need a force push."),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("Checks out 'topic' first."));
            d.click_label("Start Rebase");
            d.run_until("the rebase", |app| {
                app.rebase_editor.is_none() && jobs_and_their_refresh_done(app)
            });
            assert_eq!(
                git_stdout(&repo, &["merge-base", "main", "topic"]).trim(),
                main
            );
            assert_eq!(
                git_stdout(&repo, &["log", "--reverse", "--format=%s", "main..topic"]).trim(),
                "topic one\ntopic two"
            );

            // A branch holding all of topic's commits: nothing to rebase, said before any editor.
            git(&repo, &["branch", "ahead", "topic"]);
            d.app.refresh_state();
            d.run_until("the refresh", |app| {
                !app.is_refreshing && !app.pending_full_refresh
            });
            d.settle_until_still();
            d.app
                .execute_palette_command(PaletteCommand::InteractiveRebaseCurrentOnto);
            d.settle();
            d.type_text("ahead");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the plan's answer", |app| {
                status_text(app).contains("Nothing to rebase")
            });
            assert!(d.app.rebase_editor.is_none());
        }
    );
}

/// The release review of 2026-12-06, I2: *Interactive Rebase 'a' onto 'b'…* with `a3` squashed
/// into `a2`, which conflicts with `b`: resolved in the panel and continued, the squashed commit
/// was named `# This is a combination of 2 commits.` (the panel's *Continue Rebase* ran `git -c
/// commit.cleanup=scissors rebase --continue`, which held for the squash too). Its message is the
/// one `git rebase --continue` by hand gives; changed in the panel, the stopped step's.
#[test]
fn e2e_a_conflict_before_a_squash_continued_from_the_panel_gives_gits_message() {
    run_isolated!(
        "e2e_a_conflict_before_a_squash_continued_from_the_panel_gives_gits_message",
        |area| {
            use crate::modals::command_palette::PaletteCommand;
            for (name, summary, expected) in [
                ("as_prepared", None, "a2: change l2\n\na3: add a3"),
                (
                    "changed",
                    Some("a2, reworded"),
                    "a2, reworded\n\na3: add a3",
                ),
            ] {
                let repo = area.join(name);
                fs::create_dir_all(&repo).expect("create repository");
                git(&repo, &["init", "-q", "-b", "main"]);
                git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
                git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
                git(&repo, &["config", "core.autocrlf", "false"]);
                fs::write(repo.join("f.txt"), "l1\nl2\nl3\n").unwrap();
                git(&repo, &["add", "-A"]);
                git(&repo, &["commit", "-qm", "init"]);
                git(&repo, &["switch", "-q", "-c", "b"]);
                fs::write(repo.join("f.txt"), "l1\nB2\nl3\n").unwrap();
                git(&repo, &["commit", "-qam", "b: change l2"]);
                git(&repo, &["switch", "-q", "-c", "a", "main"]);
                fs::write(repo.join("f.txt"), "l1\nA2\nl3\n").unwrap();
                git(&repo, &["commit", "-qam", "a2: change l2"]);
                fs::write(repo.join("a3.txt"), "a3\n").unwrap();
                git(&repo, &["add", "a3.txt"]);
                git(&repo, &["commit", "-qm", "a3: add a3"]);
                // A change for the driver to wait for, which the rebase leaves alone.
                fs::write(repo.join("notes.txt"), "mine\n").unwrap();
                let repo = canonical_path(&repo).expect("canonicalize");
                let mut d = Driver::open(&repo);

                d.app
                    .execute_palette_command(PaletteCommand::InteractiveRebaseCurrentOnto);
                d.settle();
                d.type_text("b");
                d.settle();
                d.key(Key::Enter, Modifiers::NONE);
                d.target("Start Rebase").expect("the editor is shown");
                let editor = d.app.rebase_editor.as_mut().expect("the editor");
                assert_eq!(
                    editor
                        .rows
                        .iter()
                        .map(|row| row.commit.subject().to_string())
                        .collect::<Vec<_>>(),
                    ["a3: add a3", "a2: change l2"],
                    "newest first"
                );
                editor.set_action(0, ctrlgit_core::interactive_rebase::RebaseAction::Squash);
                d.settle();
                d.click_label("Start Rebase");
                d.run_until("the rebase to stop on the conflict", |app| {
                    app.rebase_editor.is_none()
                        && jobs_and_their_refresh_done(app)
                        && app.repo_state.as_ref().is_some_and(|r| {
                            r.operation.as_deref() == Some("rebase") && r.operation_detail.is_some()
                        })
                });
                d.settle();
                assert_eq!(d.app.inspector_state.operation_summary, "a2: change l2");

                d.click_label("C f.txt");
                d.click_label("Take all of B");
                d.click_label("Save and mark resolved");
                d.run_until("the conflict to be resolved", |app| {
                    app.repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.is_empty())
                        && !app.is_refreshing
                });
                if let Some(summary) = summary {
                    d.app.inspector_state.operation_summary = summary.into();
                }
                d.click_label("Continue Rebase");
                d.run_until("the rebase to finish", |app| {
                    !app.git_action_running()
                        && app
                            .repo_state
                            .as_ref()
                            .is_some_and(|r| r.operation.is_none())
                });
                assert_eq!(
                    git_stdout(&repo, &["log", "--format=%B", "b..a"]).trim(),
                    expected,
                    "{name}"
                );
                assert_eq!(git_stdout(&repo, &["branch", "--show-current"]).trim(), "a");
            }
        }
    );
}

/// Review 2026-11-26, B25: with a dialog open (and no text field in it with the keys), Ctrl+Z,
/// Ctrl+Y and Ctrl+Shift+Z do not undo or redo, Ctrl+H does not open the Reflog, Ctrl+, does not
/// open Settings and Ctrl+F does not open the graph's search: they wait for the dialog, as Ctrl+P
/// does. An Undo behind a question rewrote the branch under it. Once the dialog is closed, the
/// same keys work.
#[test]
fn e2e_undo_reflog_and_settings_keys_wait_for_a_dialog() {
    run_isolated!(
        "e2e_undo_reflog_and_settings_keys_wait_for_a_dialog",
        |area| {
            let repo = fixture_repo(area);
            let reflog = || git_stdout(&repo, &["reflog", "--format=%H %gs"]);
            let mut d = Driver::open(&repo);
            let open_dialog = |d: &mut Driver| {
                d.app.prompt_modal = Some(PromptModal::LfsLocks { locks: Vec::new() });
                d.settle_until_still();
                if let Some(id) = d.ctx.memory(|m| m.focused()) {
                    d.ctx.memory_mut(|m| m.surrender_focus(id));
                }
                assert!(!d.ctx.egui_wants_keyboard_input(), "no field has the keys");
            };
            let behind_the_dialog = |d: &mut Driver, keys: &[(Key, Modifiers)]| {
                for &(key, modifiers) in keys {
                    let before = reflog();
                    d.key(key, modifiers);
                    d.settle();
                    d.run_until("no Git job to be left", |app| app.local_jobs_pending == 0);
                    assert_eq!(
                        reflog(),
                        before,
                        "{modifiers:?}+{key:?} behind the dialog moved HEAD"
                    );
                    assert_eq!(
                        d.app.active_tab,
                        AppTab::Graph,
                        "{modifiers:?}+{key:?} behind the dialog changed the view"
                    );
                    assert!(
                        !d.app.graph_search_open,
                        "{modifiers:?}+{key:?} behind the dialog opened the search"
                    );
                    assert!(d.app.prompt_modal.is_some(), "the dialog stays");
                }
            };

            // A commit to undo, behind the dialog.
            open_dialog(&mut d);
            behind_the_dialog(
                &mut d,
                &[
                    (Key::Z, Modifiers::COMMAND),
                    (Key::H, Modifiers::COMMAND),
                    (Key::Comma, Modifiers::COMMAND),
                    (Key::F, Modifiers::COMMAND),
                ],
            );

            // With the dialog answered, the keys do what they say.
            d.app.prompt_modal = None;
            d.settle_until_still();
            d.key(Key::H, Modifiers::COMMAND);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Reflog);
            d.key(Key::Comma, Modifiers::COMMAND);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Settings);
            d.key(Key::Comma, Modifiers::COMMAND);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Graph);
            let before_undo = reflog();
            d.key(Key::Z, Modifiers::COMMAND);
            d.settle();
            d.run_until("the last commit undone", |app| app.local_jobs_pending == 0);
            d.run_until("the reflog to say so", |_| reflog() != before_undo);

            // Now something to redo, behind the dialog.
            d.run_until("the refresh after the undo", |app| !app.is_refreshing);
            open_dialog(&mut d);
            behind_the_dialog(
                &mut d,
                &[
                    (Key::Y, Modifiers::COMMAND),
                    (Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
                ],
            );
            d.app.prompt_modal = None;
            d.settle_until_still();
            let before_redo = reflog();
            d.key(Key::Y, Modifiers::COMMAND);
            d.settle();
            d.run_until("the commit redone", |app| app.local_jobs_pending == 0);
            d.run_until("the reflog to say so", |_| reflog() != before_redo);
        }
    );
}

/// The last commit's reword with a stopped operation (0.34 plan, D-B): at a rebase's `edit`
/// stop the dialog names the commit the rebase stopped at and saves the message there; during a
/// merge the refusal is said in the status bar and no dialog opens.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn commit_reword__e2e_the_last_commit_is_named_at_an_edit_stop_and_refused_during_a_merge() {
    run_isolated!(
        "commit_reword__e2e_the_last_commit_is_named_at_an_edit_stop_and_refused_during_a_merge",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "--", "dir/b.txt"]);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let outcome = ctrlgit_core::interactive_rebase::run_interactive_rebase(
                repo.to_str().unwrap(),
                &ctrlgit_core::interactive_rebase::RebaseTarget::Branch { base: Some(base) },
                &[ctrlgit_core::interactive_rebase::PlanStep {
                    hash: head,
                    action: ctrlgit_core::interactive_rebase::RebaseAction::Edit,
                    message: None,
                    exec: None,
                }],
            )
            .expect("stops to edit");
            assert!(
                matches!(
                    outcome,
                    ctrlgit_core::interactive_rebase::RebaseOutcome::StoppedToEdit(_)
                ),
                "{outcome:?}"
            );
            let stopped = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            // A change for `Driver::open` to wait for; the reword leaves it.
            fs::write(repo.join("untracked.txt"), "new\n").expect("write untracked.txt");
            let mut d = Driver::open(&repo);
            d.settle();
            d.app.open_reword_prompt(stopped);
            d.run_until("the reword dialog", |app| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::RewordCommit {
                        impact: RewordScope::HeadAtEditStop,
                        ..
                    })
                )
            });
            d.settle();
            assert!(
                d.has("The rebase stopped at this commit to edit it: the new message is part of the rebase, and Abort drops it with the rest."),
                "{:?}",
                d.visible_labels()
            );
            if let Some(PromptModal::RewordCommit { message, .. }) = &mut d.app.prompt_modal {
                *message = "second, reworded at the stop".to_string();
            }
            d.click_label("Save Message");
            d.run_until("the reword", |app| {
                !app.git_action_running() && app.local_jobs_pending == 0 && !app.is_refreshing
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "second, reworded at the stop"
            );
            assert!(repo.join(".git/rebase-merge").is_dir(), "still stopped");
            drop(d);

            let merge = merge_conflict_repo(area);
            let mut d = Driver::open(&merge);
            d.settle();
            let head = git_stdout(&merge, &["rev-parse", "HEAD"])
                .trim()
                .to_string();
            d.app.open_reword_prompt(head.clone());
            d.run_until("the refusal", |app| app.reads_pending == 0);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "no dialog");
            let status = status_text(&d.app);
            assert!(status.contains("A merge is in progress"), "{status}");
            assert_eq!(git_stdout(&merge, &["rev-parse", "HEAD"]).trim(), head);
        }
    );
}

/// The commit a shallow clone's history stops at (REBASE-9 of the data loss hunt): *Edit commit
/// message...* says so before a message is typed, and a drop opens no question; the later commit
/// opens the dialog as ever.
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
#[test]
fn commit_reword__e2e_where_a_shallow_clone_stops_it_is_said_before_the_dialog() {
    run_isolated!(
        "commit_reword__e2e_where_a_shallow_clone_stops_it_is_said_before_the_dialog",
        |area| {
            let origin = fixture_repo(area);
            git(&origin, &["commit", "-qam", "third"]);
            let clone = area.join("shallow");
            let url = format!(
                "file://{}{}",
                if cfg!(windows) { "/" } else { "" },
                origin.display()
            )
            .replace('\\', "/");
            git(
                area,
                &["clone", "-q", "--depth", "2", &url, clone.to_str().unwrap()],
            );
            fs::write(clone.join("change.txt"), "a change\n").unwrap();
            let cut = git_stdout(&clone, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let last = head_hash(&clone);
            let mut d = Driver::open(&clone);
            d.settle();
            d.app.open_reword_prompt(cut.clone());
            d.run_until("the refusal", |app| {
                status_text(app).contains("Fetch Full History")
            });
            assert!(d.app.prompt_modal.is_none());
            assert!(status_text(&d.app).starts_with("Nothing was reworded: "));
            d.app.set_status("");
            d.app.request_drop_commits(vec![cut]);
            d.run_until("the drop refused", |app| {
                status_text(app).contains("Fetch Full History")
            });
            assert!(d.app.prompt_modal.is_none());
            d.app.open_reword_prompt(last);
            d.run_until("the dialog", |app| {
                matches!(app.prompt_modal, Some(PromptModal::RewordCommit { .. }))
            });
        }
    );
}
