//! Exploratory tests of the review of 2026-11-25 (reviewer `flowb`): flow B, push. Each test
//! uses the dialogs as a user would (open, change, fail, cancel, close, reopen, switch tab) and
//! checks the remote with git after each step.

#[allow(unused_imports)]
use super::*;
use crate::modals::command_palette::PaletteCommand;

/// Writes the hook `name` of the repository (or bare remote) at `git_dir`.
fn hook_in(git_dir: &Path, name: &str, body: &str) {
    let dir = git_dir.join("hooks");
    fs::create_dir_all(&dir).expect("hooks dir");
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make executable");
    }
}

fn idle(app: &CtrlGitApp) -> bool {
    !app.git_action_running()
        && !app.is_refreshing
        && app.local_jobs_pending == 0
        && !app.auto_fetch_running
}

/// Opens `repo` trusted (its hooks run), its first background fetch put off.
fn open_quiet(repo: &Path) -> Driver {
    let key = ctrlgit_core::trust::trust_key(repo.to_str().expect("UTF-8 path")).expect("repo");
    let config = CtrlGitConfig {
        trusted_repositories: vec![key],
        ..test_config()
    };
    let mut d = Driver::open_with_config(repo, config);
    d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
    d
}

fn modal_is_replace(app: &CtrlGitApp) -> bool {
    matches!(app.prompt_modal, Some(PromptModal::ReplaceRemote { .. }))
}

fn modal_is_rejected(app: &CtrlGitApp) -> bool {
    matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
}

fn log_of(repo: &Path, rev: &str) -> String {
    git_stdout(repo, &["log", "--format=%s", rev])
}

/// The window titled `title` is whole: its title centred over it (the title bar spans it) and
/// every text it added inside its width.
fn assert_dialog_whole(d: &Driver, title: &str, step: &str) {
    assert_dialog_whole_since(d, title, step, &[]);
}

/// [`assert_dialog_whole`], looking only at the texts not in `before` (drawn behind it).
fn assert_dialog_whole_since(d: &Driver, title: &str, step: &str, before: &[TextHit]) {
    let (rect, _) = d
        .window(title)
        .unwrap_or_else(|| panic!("no `{title}` {step}: {:?}", d.visible_labels()));
    d.assert_window_on_screen(title, step);
    let heading = d
        .texts
        .iter()
        .find(|t| t.text == title)
        .unwrap_or_else(|| panic!("`{title}` title not drawn {step}"));
    assert!(
        (rect.center().x - heading.center.x).abs() < 3.0,
        "`{title}` {step}: title at {} not centred over the window {:?}",
        heading.center.x,
        rect.x_range()
    );
    let outside: Vec<String> = d
        .texts
        .iter()
        .filter(|t| rect.contains(t.center))
        .filter(|t| {
            !before
                .iter()
                .any(|b| b.text == t.text && (b.rect.min - t.rect.min).length() < 1.0)
        })
        .filter(|t| t.rect.left() < rect.left() - 0.5 || t.rect.right() > rect.right() + 0.5)
        .map(|t| format!("`{}` {:?}", t.text, t.rect.x_range()))
        .collect();
    assert!(
        outside.is_empty(),
        "`{title}` {step}: text past the window {:?}: {outside:?}",
        rect.x_range()
    );
}

/// `feature`, two commits pushed, then squashed here: rewritten after it was pushed.
fn squashed_feature(area: &Path) -> (PathBuf, PathBuf) {
    let (origin, me) = origin_and_clone(area, "me");
    git(&me, &["switch", "-q", "-c", "feature"]);
    for n in 1..=2 {
        fs::write(me.join(format!("w{n}.txt")), "wip\n").expect("write");
        git(&me, &["add", "."]);
        git(&me, &["commit", "-qm", &format!("wip {n}")]);
    }
    git(&me, &["push", "-q", "-u", "origin", "feature"]);
    git(&me, &["reset", "-q", "--soft", "main"]);
    git(&me, &["commit", "-qm", "feature squashed"]);
    fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
    (origin, me)
}

/// Replace the Remote Branch: opened from the toolbar, closed with Esc, opened again from the
/// palette, closed by a switch to another repository tab and opened once more after coming back;
/// nothing reaches the remote until its button, and the toolbar says Push after it.
#[test]
fn flowb_replace_dialog_survives_close_reopen_and_tab_switch() {
    run_isolated!(
        "flowb_replace_dialog_survives_close_reopen_and_tab_switch",
        |area| {
            let (origin, me) = squashed_feature(area);
            let other_area = area.join("second");
            fs::create_dir_all(&other_area).expect("dir");
            let other = fixture_repo(&other_area);
            let mut d = Driver::open(&me);
            d.settle();
            d.click_label("Force Push ↑1");
            d.settle();
            assert!(modal_is_replace(&d.app));
            assert_dialog_whole(&d, "Replace the Remote Branch", "when it opens");
            assert_eq!(
                d.exercise_window("Replace the Remote Branch", &[]),
                0,
                "no choice to change"
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(log_of(&origin, "feature"), "wip 2\nwip 1\nbase\n");

            d.app.execute_palette_command(PaletteCommand::Push);
            d.settle();
            assert!(modal_is_replace(&d.app), "the palette's Push asks the same");
            assert_dialog_whole(&d, "Replace the Remote Branch", "from the palette");

            // A dialog blocks the tab bar and Ctrl+Tab (by design): closed, another tab, back.
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            d.app.open_repository(other.display().to_string());
            d.run_until("the other repository", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branch.as_deref() == Some("main"))
                    && !app.is_refreshing
            });
            d.settle();
            assert!(!d.has("Force Push ↑1"), "{:?}", d.visible_labels());
            d.app.open_repository(me.display().to_string());
            d.run_until("back with the rewrite known", |app| {
                app.rewritten_here().is_some() && !app.is_refreshing
            });
            d.settle();
            assert_eq!(log_of(&origin, "feature"), "wip 2\nwip 1\nbase\n");
            d.click_label("Force Push ↑1");
            d.settle();
            assert!(modal_is_replace(&d.app));
            assert_dialog_whole(&d, "Replace the Remote Branch", "after the tab switch");
            d.click_label("Force Push (with lease)");
            d.run_until("the force push", |app| {
                idle(app) && app.prompt_modal.is_none()
            });
            assert_eq!(log_of(&origin, "feature"), "feature squashed\nbase\n");
            d.run_until("the plain Push", |app| app.rewritten_here().is_none());
            d.settle();
            assert!(d.has("Push"), "{:?}", d.visible_labels());
            assert!(!d.has("Force Push ↑1") && !d.has("Force Push"));

            // A fetch changes nothing of it.
            d.app.execute_palette_command(PaletteCommand::Fetch);
            d.run_until("the fetch", idle);
            d.settle();
            assert!(
                d.has("Push") && !d.has("Force Push"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// Compare… opens the range-diff of the two versions, then the push still asks to replace.
#[test]
fn flowb_compare_shows_the_two_versions_then_push_again() {
    run_isolated!(
        "flowb_compare_shows_the_two_versions_then_push_again",
        |area| {
            let (origin, me) = squashed_feature(area);
            let mut d = Driver::open(&me);
            d.settle();
            d.click_label("Force Push ↑1");
            d.settle();
            d.click_label("Compare…");
            d.run_until("the range-diff", |app| {
                app.range_diff
                    .as_ref()
                    .is_some_and(|r| !r.window.reading && r.window.pairs.is_some())
            });
            d.settle();
            let range = d.app.range_diff.as_ref().expect("open");
            assert_eq!(range.window.old, "origin/feature");
            assert_eq!(range.window.new, "feature");
            let pairs = range.window.pairs.clone().expect("read");
            assert!(pairs.is_ok(), "{pairs:?}");
            assert!(!pairs.unwrap().is_empty(), "the commits compared");
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(log_of(&origin, "feature"), "wip 2\nwip 1\nbase\n");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            d.app.range_diff = None;
            d.settle();
            d.click_label("Force Push ↑1");
            d.settle();
            assert!(modal_is_replace(&d.app));
        }
    );
}

/// The remote gone (its folder moved away): the force push fails and says so, the toolbar still
/// offers to replace it, and once it is back the replace works.
#[test]
fn flowb_replace_with_the_remote_gone_fails_and_works_once_it_is_back() {
    run_isolated!(
        "flowb_replace_with_the_remote_gone_fails_and_works_once_it_is_back",
        |area| {
            let (origin, me) = squashed_feature(area);
            let mut d = Driver::open(&me);
            d.settle();
            d.click_label("Force Push ↑1");
            d.settle();
            let away = area.join("origin-away.git");
            fs::rename(&origin, &away).expect("move the remote away");
            d.click_label("Force Push (with lease)");
            d.run_until("the failure", |app| idle(app) && app.prompt_modal.is_none());
            d.settle();
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Force push failed") || status.contains("failed"),
                "{status}"
            );
            assert!(d.has("Force Push ↑1"), "{:?}", d.visible_labels());
            fs::rename(&away, &origin).expect("bring it back");
            d.click_label("Force Push ↑1");
            d.settle();
            d.click_label("Force Push (with lease)");
            d.run_until("the force push", |app| {
                idle(app) && app.prompt_modal.is_none()
            });
            assert_eq!(log_of(&origin, "feature"), "feature squashed\nbase\n");
        }
    );
}

/// The dialog opened after a refused push (the amend not yet known as a rewrite: the remote
/// branch was not fetched), then a colleague pushes before the click: the lease refuses, nothing
/// of theirs is lost, and the next push names their commit and offers to integrate it.
#[test]
fn flowb_a_colleague_pushing_while_the_dialog_is_open_is_never_overwritten() {
    run_isolated!(
        "flowb_a_colleague_pushing_while_the_dialog_is_open_is_never_overwritten",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(
                &other,
                &["config", "user.email", "colleague@example.invalid"],
            );
            fs::write(me.join("a.txt"), "amended\n").expect("write");
            git(&me, &["commit", "-qa", "--amend", "--no-edit"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
            let mut d = Driver::open(&me);
            d.settle();
            d.click_label("Force Push ↑1");
            d.settle();
            assert!(modal_is_replace(&d.app));
            // The colleague pushes now, the dialog still open.
            fs::write(other.join("theirs.txt"), "theirs\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague work"]);
            git(&other, &["push", "-q", "origin", "main"]);
            d.click_label("Force Push (with lease)");
            d.run_until("the stale lease", |app| {
                idle(app) && app.prompt_modal.is_none()
            });
            assert_eq!(
                log_of(&origin, "main"),
                "colleague work\nbase\n",
                "nothing lost"
            );
            let status = status_text(&d.app);
            assert!(
                status.contains("changed since it was last fetched"),
                "{status}"
            );
            d.run_until("the toolbar not offering to replace", |app| {
                app.rewritten_here().is_none() && !app.is_refreshing
            });
            d.settle();
            assert!(!d.has("Force Push ↑1"), "{:?}", d.visible_labels());
            d.click_label("Push ↑1");
            d.run_until("the rejection", modal_is_rejected);
            d.settle();
            assert!(d.has("Integrate and Replace"), "{:?}", d.visible_labels());
            assert_dialog_whole(&d, "Push Rejected", "with a colleague's commit");
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|l| l.ends_with("colleague work — other")),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// Amend after a colleague changed the same line on the remote: Integrate and Replace stops on
/// a conflict; aborted, the branch is the amended one again and the next push asks the same;
/// integrated again, resolved and continued in the app, the push replaces the remote with the
/// colleague's change on top.
#[test]
fn flowb_integrate_conflict_abort_then_again_continue_and_push() {
    run_isolated!(
        "flowb_integrate_conflict_abort_then_again_continue_and_push",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(
                &other,
                &["config", "user.email", "colleague@example.invalid"],
            );
            fs::write(other.join("a.txt"), "theirs\n").expect("write");
            git(&other, &["commit", "-qam", "colleague edit"]);
            git(&other, &["push", "-q", "origin", "main"]);
            git(&me, &["fetch", "-q"]);
            fs::write(me.join("a.txt"), "amended\n").expect("write");
            git(&me, &["commit", "-qa", "--amend", "--no-edit"]);
            let amended = head_hash(&me);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");

            let mut d = open_quiet(&me);
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the rejection", modal_is_rejected);
            d.settle();
            d.click_label("Integrate and Replace");
            d.run_until("the conflict", |app| {
                idle(app) && status_text(app).starts_with("Integrating stopped on a conflict")
            });
            assert_eq!(log_of(&origin, "main"), "colleague edit\nbase\n");
            d.run_until("the cherry-pick seen", |app| {
                idle(app) && app.repo_state.as_ref().is_some_and(|r| r.operation.is_some())
            });
            d.app
                .execute_palette_command(PaletteCommand::AbortOperation);
            d.settle();
            eprintln!("DEBUG abort {:?} {:?}", d.dialog_title(), d.visible_labels());
            if d.app.prompt_modal.is_some() {
                let labels = d.visible_labels();
                let confirm = labels
                    .iter()
                    .find(|l| l.as_str() == "Abort cherry-pick")
                    .cloned()
                    .unwrap_or_else(|| panic!("{labels:?}"));
                d.click_label(&confirm);
            }
            d.run_until("the cherry-pick aborted", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none() && r.working.conflicts.is_empty())
            });
            assert_eq!(head_hash(&me), amended, "back to the amended commit");
            d.settle();
            let labels = d.visible_labels();
            assert!(
                !labels.iter().any(|l| l.contains("Integrating stopped")),
                "the stop is not said any more after the abort: {labels:?}"
            );
            d.click_label("Push ↑1");
            d.run_until("the rejection again", modal_is_rejected);
            d.settle();
            d.click_label("Integrate and Replace");
            d.run_until("the conflict again", |app| {
                idle(app) && status_text(app).starts_with("Integrating stopped on a conflict")
            });
            fs::write(me.join("a.txt"), "both\n").expect("write");
            git(&me, &["add", "a.txt"]);
            d.run_until("resolved seen", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.is_empty() && r.operation.is_some())
            });
            d.app
                .execute_palette_command(PaletteCommand::ContinueOperation);
            d.run_until("the cherry-pick continued", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert!(
                !has_unmerged_files(&me),
                "{}",
                git_stdout(&me, &["status", "--short"])
            );
            d.settle();
            d.click_label("Push ↑2");
            d.run_until("the replace question", modal_is_replace);
            d.settle();
            d.click_label("Force Push (with lease)");
            d.run_until("the force push", |app| {
                idle(app) && app.prompt_modal.is_none()
            });
            assert_eq!(log_of(&origin, "main"), "colleague edit\nbase\n");
            assert_eq!(git_stdout(&origin, &["show", "main:a.txt"]), "both\n");
            assert_eq!(
                git_stdout(&origin, &["rev-parse", "main"]),
                git_stdout(&me, &["rev-parse", "main"])
            );
        }
    );
}

/// Integrate and Replace stopped on a conflict, the colleague's commit skipped: the next push
/// must not offer to replace the remote as if their work were safe — it would delete it.
#[test]
fn flowb_integrate_conflict_skipped_never_deletes_the_colleagues_commit_silently() {
    run_isolated!(
        "flowb_integrate_conflict_skipped_never_deletes_the_colleagues_commit_silently",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(
                &other,
                &["config", "user.email", "colleague@example.invalid"],
            );
            fs::write(other.join("a.txt"), "theirs\n").expect("write");
            git(&other, &["commit", "-qam", "colleague edit"]);
            git(&other, &["push", "-q", "origin", "main"]);
            git(&me, &["fetch", "-q"]);
            fs::write(me.join("a.txt"), "amended\n").expect("write");
            git(&me, &["commit", "-qa", "--amend", "--no-edit"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");

            let mut d = open_quiet(&me);
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the rejection", modal_is_rejected);
            d.settle();
            d.click_label("Integrate and Replace");
            d.run_until("the conflict", |app| {
                idle(app) && status_text(app).starts_with("Integrating stopped on a conflict")
            });
            d.run_until("the cherry-pick seen", |app| {
                idle(app) && app.repo_state.as_ref().is_some_and(|r| r.operation.is_some())
            });
            d.app.execute_palette_command(PaletteCommand::SkipCommit);
            d.settle();
            eprintln!("DEBUG skip {:?} {:?}", d.dialog_title(), d.visible_labels());
            if d.app.prompt_modal.is_some() {
                let labels = d.visible_labels();
                let confirm = labels
                    .iter()
                    .find(|l| l.as_str() == "Skip commit")
                    .cloned()
                    .unwrap_or_else(|| panic!("{labels:?}"));
                d.click_label(&confirm);
            }
            d.run_until("the skip", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            d.settle();
            // The toolbar must not turn into Force Push: the colleague's commit is not on the
            // branch.
            assert!(!d.has("Force Push ↑1"), "{:?}", d.visible_labels());
            d.click_label("Push ↑1");
            d.run_until("an answer", |app| {
                idle(app) && (modal_is_rejected(app) || modal_is_replace(app))
            });
            assert!(
                modal_is_rejected(&d.app),
                "their commit is still to integrate or pull, never replaced as yours"
            );
            assert_eq!(log_of(&origin, "main"), "colleague edit\nbase\n");
        }
    );
}

/// Push Rejected for someone else's commit: their authors named, the force push confirmation
/// says which commit it deletes, the lease refuses it, and the toolbar shows both counts.
#[test]
fn flowb_push_rejected_names_the_authors_and_the_lease_keeps_their_commit() {
    run_isolated!(
        "flowb_push_rejected_names_the_authors_and_the_lease_keeps_their_commit",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(
                &other,
                &["config", "user.email", "colleague@example.invalid"],
            );
            fs::write(other.join("theirs.txt"), "theirs\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague work"]);
            git(&other, &["push", "-q", "origin", "main"]);
            fs::write(me.join("mine.txt"), "mine\n").expect("write");
            git(&me, &["add", "mine.txt"]);
            git(&me, &["commit", "-qm", "my work"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");

            let mut d = Driver::open(&me);
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the rejection", modal_is_rejected);
            d.settle();
            assert_dialog_whole(&d, "Push Rejected", "when it opens");
            let labels = d.visible_labels();
            assert!(
                labels.iter().any(|l| l.ends_with("colleague work — other")),
                "{labels:?}"
            );
            assert!(!d.has("Integrate and Replace"), "nothing rewritten here");
            d.click_label("Force Push…");
            d.settle();
            let reason = match &d.app.prompt_modal {
                Some(PromptModal::ForcePushConfirm { reason, .. }) => reason.clone(),
                _ => panic!("no confirmation"),
            };
            assert!(reason.contains("'colleague work' by other"), "{reason}");
            assert_dialog_whole(&d, "Confirm Force Push", "from Push Rejected");
            d.click_label("Force with Lease (Safe)");
            d.run_until("the refusal", |app| idle(app) && app.prompt_modal.is_none());
            assert_eq!(log_of(&origin, "main"), "colleague work\nbase\n");
            let status = status_text(&d.app);
            assert!(status.starts_with("Force push failed"), "{status}");
            d.settle();
            assert!(d.has("Push ↑1"), "{:?}", d.visible_labels());
        }
    );
}

/// Force Push… from the Repository menu on a rewritten branch: its confirmation says what it
/// replaces; Force with Lease replaces it, and the toolbar says Push.
#[test]
fn flowb_force_push_from_the_repository_menu() {
    run_isolated!("flowb_force_push_from_the_repository_menu", |area| {
        let (origin, me) = squashed_feature(area);
        let mut d = Driver::open(&me);
        d.settle();
        d.click_label("Repository");
        d.settle();
        d.click_label("Force Push…");
        d.settle();
        let reason = match &d.app.prompt_modal {
            Some(PromptModal::ForcePushConfirm { reason, .. }) => reason.clone(),
            other => panic!("no confirmation: {:?}", other.as_ref().map(|_| ())),
        };
        assert!(
            reason.starts_with("Replaces 'origin/feature' with 'feature'"),
            "{reason}"
        );
        assert_dialog_whole(&d, "Confirm Force Push", "from the menu");
        d.click_label("Force with Lease (Safe)");
        d.run_until("the force push", |app| {
            idle(app) && app.prompt_modal.is_none()
        });
        assert_eq!(log_of(&origin, "feature"), "feature squashed\nbase\n");
        d.run_until("the plain Push", |app| {
            app.rewritten_here().is_none() && !app.is_refreshing
        });
        d.settle();
        assert!(
            d.has("Push") && !d.has("Force Push ↑1"),
            "{:?}",
            d.visible_labels()
        );
    });
}

/// A fork: `main` pulls from `origin` and pushes to `fork` (`branch.main.pushRemote`). An amend
/// of the commit pushed to the fork: the refused push offers to replace `fork/main`, and the
/// force push confirmation from the menu names `fork/main` — the branch it really replaces —
/// not the upstream `origin/main`, which it does not touch.
#[test]
fn flowb_a_forks_push_remote_is_the_one_named_and_replaced() {
    run_isolated!(
        "flowb_a_forks_push_remote_is_the_one_named_and_replaced",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let fork = area.join("fork.git");
            git(
                area,
                &[
                    "clone",
                    "-q",
                    "--bare",
                    origin.to_str().unwrap(),
                    "fork.git",
                ],
            );
            git(&me, &["remote", "add", "fork", fork.to_str().unwrap()]);
            git(&me, &["config", "branch.main.pushRemote", "fork"]);
            fs::write(me.join("mine.txt"), "mine\n").expect("write");
            git(&me, &["add", "mine.txt"]);
            git(&me, &["commit", "-qm", "my work"]);
            git(&me, &["push", "-q"]);
            git(&me, &["fetch", "-q", "fork"]);
            assert_eq!(log_of(&fork, "main"), "my work\nbase\n");
            fs::write(me.join("mine.txt"), "mine, amended\n").expect("write");
            git(&me, &["commit", "-qa", "--amend", "--no-edit"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");

            let mut d = Driver::open(&me);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::ForcePush);
            d.settle();
            let reason = match &d.app.prompt_modal {
                Some(PromptModal::ForcePushConfirm { reason, .. }) => reason.clone(),
                other => panic!("no confirmation: {:?}", other.as_ref().map(|_| ())),
            };
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            d.click_label("Push ↑1");
            d.run_until("the replace question", |app| {
                idle(app) && (modal_is_replace(app) || modal_is_rejected(app))
            });
            match &d.app.prompt_modal {
                Some(PromptModal::ReplaceRemote { refusal, .. }) => {
                    assert_eq!(refusal.remote_branch, "fork/main")
                }
                _ => panic!("not Replace the Remote Branch"),
            }
            d.settle();
            d.click_label("Force Push (with lease)");
            d.run_until("the force push", |app| {
                idle(app) && app.prompt_modal.is_none()
            });
            assert_eq!(log_of(&fork, "main"), "my work\nbase\n");
            assert_eq!(
                git_stdout(&fork, &["show", "main:mine.txt"]),
                "mine, amended\n"
            );
            assert_eq!(log_of(&origin, "main"), "base\n", "the upstream untouched");
            assert!(
                reason.starts_with("Replaces 'fork/main' with 'main'"),
                "the confirmation names what it replaces: {reason}"
            );
        }
    );
}

/// Undo of the last commit, already pushed: the toolbar offers Force Push (nothing to send),
/// its dialog says so, and committing again makes it Force Push ↑1.
#[test]
fn flowb_undo_of_a_pushed_commit_offers_to_replace_it() {
    run_isolated!(
        "flowb_undo_of_a_pushed_commit_offers_to_replace_it",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            fs::write(me.join("mine.txt"), "mine\n").expect("write");
            git(&me, &["add", "mine.txt"]);
            git(&me, &["commit", "-qm", "my work"]);
            git(&me, &["push", "-q"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
            let mut d = Driver::open(&me);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::Undo);
            d.settle();
            if d.app.prompt_modal.is_some() {
                panic!("undo asked: {:?}", d.visible_labels());
            }
            d.run_until("the undo", |app| {
                idle(app) && app.rewritten_here().is_some()
            });
            d.settle();
            assert_eq!(log_of(&me, "main"), "base\n");
            assert!(d.has("Force Push"), "{:?}", d.visible_labels());
            d.click_label("Force Push");
            d.settle();
            assert!(modal_is_replace(&d.app));
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|l| l.starts_with("Arrives: 0 commit(s)")),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(log_of(&origin, "main"), "my work\nbase\n");
        }
    );
}

/// Force pushing cancelled from the toolbar while a slow `pre-push` hook runs: nothing reaches
/// the remote, the status says it was cancelled, and the toolbar still offers to replace it.
#[test]
fn flowb_a_force_push_cancelled_while_it_runs() {
    run_isolated!("flowb_a_force_push_cancelled_while_it_runs", |area| {
        let (origin, me) = squashed_feature(area);
        hook_in(&me.join(".git"), "pre-push", "sleep 20");
        let mut d = open_quiet(&me);
        d.settle();
        d.click_label("Force Push ↑1");
        d.settle();
        d.click_label("Force Push (with lease)");
        d.run_until("the push running", |app| app.local_jobs_pending > 0);
        d.settle();
        std::thread::sleep(Duration::from_millis(500));
        d.settle();
        d.click_label("Cancel");
        d.run_until("the cancel", |app| idle(app));
        d.settle();
        let status = status_text(&d.app);
        assert!(status.to_lowercase().contains("cancel"), "{status}");
        assert_eq!(log_of(&origin, "feature"), "wip 2\nwip 1\nbase\n");
        assert!(d.has("Force Push ↑1"), "{:?}", d.visible_labels());
        assert!(d.app.hook_notice.is_none(), "a cancel is no hook refusal");
    });
}

/// The dialogs of a force push with long names (a branch, a submodule path): whole, the title
/// bar over them.
#[test]
fn flowb_push_dialogs_with_long_names_stay_whole() {
    run_isolated!("flowb_push_dialogs_with_long_names_stay_whole", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        d.settle();
        let long = "feature/JIRA-12345-refactor-the-authentication-flow-for-sso-and-mfa-users";
        let mine = ctrlgit_core::ops::RemoteOnlyCommit {
            id: "a".repeat(40),
            summary: "A very long commit summary that goes on and on about the refactor".into(),
            author: "Matteo Dal Molin".into(),
            mine: true,
            had: true,
            reapplied: false,
            merge: false,
        };
        let refusal = ctrlgit_core::ops::PushRefusal {
            branch: long.into(),
            remote_branch: format!("origin/{long}"),
            tip: "a".repeat(40),
            remote_only: vec![mine],
            more: false,
            ahead: 3,
        };
        let pull = (PullMode::Merge, PullOptions::default());
        let dialogs = [
            (
                "Replace the Remote Branch",
                PromptModal::ReplaceRemote {
                    root: d.app.repo_root.clone(),
                    refusal: refusal.clone(),
                    pull,
                },
            ),
            (
                "Confirm Force Push",
                PromptModal::ForcePushConfirm {
                    branch: long.into(),
                    reason: format!(
                        "Replaces 'origin/{long}' with '{long}': the commits only it has are deleted."
                    ),
                    replace: None,
                },
            ),
            (
                "Submodule Commits Not Pushed",
                PromptModal::SubmodulesNotPushed {
                    root: d.app.repo_root.clone(),
                    request: PushRequest::Current,
                    submodules: vec![ctrlgit_core::types::UnpushedSubmodule {
                        path: "third_party/vendor/very-long-library-name-for-the-renderer".into(),
                        commits: vec!["b".repeat(40), "c".repeat(40)],
                        branch: Some(long.into()),
                        remote: Some("origin".into()),
                    }],
                },
            ),
        ];
        for size in [16.0, *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end()] {
            d.app.config.ui_font_size = size;
            crate::theme::set_ui_font_size(&d.ctx, size);
            for (title, modal) in dialogs.clone() {
                d.settle();
                let before = d.texts.clone();
                d.app.prompt_modal = Some(modal);
                d.settle();
                assert_dialog_whole_since(&d, title, &format!("at {size} px"), &before);
                d.app.prompt_modal = None;
                d.settle();
            }
        }
    });
}

/// A push refused while the user went to another repository's tab (a slow `pre-push`): the
/// answer comes there, says which repository it was about, opens no dialog there and shows no
/// mark of its own; back in the first one, Push asks as it should.
#[test]
fn flowb_a_refusal_that_arrives_in_another_tab_opens_nothing_there() {
    run_isolated!(
        "flowb_a_refusal_that_arrives_in_another_tab_opens_nothing_there",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(&other, &["config", "user.email", "colleague@example.invalid"]);
            fs::write(other.join("theirs.txt"), "theirs\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague work"]);
            git(&other, &["push", "-q", "origin", "main"]);
            fs::write(me.join("mine.txt"), "mine\n").expect("write");
            git(&me, &["add", "mine.txt"]);
            git(&me, &["commit", "-qm", "my work"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
            hook_in(&me.join(".git"), "pre-push", "sleep 3");
            let second_area = area.join("second");
            fs::create_dir_all(&second_area).expect("dir");
            let second = fixture_repo(&second_area);

            let mut d = open_quiet(&me);
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the push running", |app| app.git_action_running());
            d.app.open_repository(second.display().to_string());
            d.run_until("the other tab", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branch.as_deref() == Some("main") && r.changes > 0)
                    && !app.is_refreshing
            });
            let mut seen: Vec<String> = Vec::new();
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while std::time::Instant::now() < deadline {
                d.step(Vec::new());
                let now = status_text(&d.app);
                if seen.last() != Some(&now) {
                    seen.push(now);
                }
                if d.app.git_actions.is_empty() && idle(&d.app) && seen.len() > 1 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            for _ in 0..100 {
                d.step(Vec::new());
                let now = status_text(&d.app);
                if seen.last() != Some(&now) {
                    seen.push(now);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            eprintln!("DEBUG statuses {seen:?}");
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "{:?}", d.dialog_title());
            let status = status_text(&d.app);
            assert!(status.contains("in me"), "{status}");
            assert!(!status.contains('\u{1}'), "the explanation's mark shown: {status:?}");
            assert_eq!(log_of(&origin, "main"), "colleague work\nbase\n");
            d.app.open_repository(me.display().to_string());
            d.run_until("back", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branch.as_deref() == Some("main") && r.changes > 0)
                    && app.repo_root.ends_with("me")
                    && !app.is_refreshing
            });
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the rejection", |app| idle(app) && modal_is_rejected(app));
            d.settle();
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|l| l.ends_with("colleague work — other")),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// A rewritten parent that also records a submodule commit no remote has: Force Push ↑1 →
/// Replace → the submodule question → Push Submodules First pushes the submodule, then
/// replaces the parent's remote branch with the lease the user saw.
#[test]
fn flowb_replace_asks_about_submodule_commits_and_pushes_them_first() {
    run_isolated!(
        "flowb_replace_asks_about_submodule_commits_and_pushes_them_first",
        |area| {
            let f = submodule_fixture(area);
            let mut d = Driver::open(&f.parent);
            d.settle();
            d.click_label("Force Push ↑1");
            d.settle();
            assert!(modal_is_replace(&d.app), "{:?}", d.visible_labels());
            d.click_label("Force Push (with lease)");
            d.run_until("the submodule question", |app| {
                idle(app) && matches!(app.prompt_modal, Some(PromptModal::SubmodulesNotPushed { .. }))
            });
            d.settle();
            assert_dialog_whole(&d, "Submodule Commits Not Pushed", "after Replace");
            assert!(!f.parent_replaced() && !f.lib_pushed());
            d.click_label("Push Submodules First");
            d.run_until("both pushed", |app| idle(app) && f.parent_replaced());
            assert!(f.lib_pushed());
            let status = status_text(&d.app);
            assert!(status.contains("Replaced 'origin/main' with 'main'"), "{status}");
        }
    );
}

/// The same, the submodule's remote refusing (a `pre-receive` hook there): the parent is not
/// pushed and the status says the submodule's push failed; Push Anyway then replaces the parent
/// alone; Cancel pushes nothing.
#[test]
fn flowb_replace_with_a_submodule_remote_that_refuses() {
    run_isolated!(
        "flowb_replace_with_a_submodule_remote_that_refuses",
        |area| {
            let f = submodule_fixture(area);
            hook_in(&f.lib_remote, "pre-receive", "echo 'lib is frozen' >&2\nexit 1");
            let mut d = Driver::open(&f.parent);
            d.settle();
            let asked = |app: &CtrlGitApp| {
                idle(app) && matches!(app.prompt_modal, Some(PromptModal::SubmodulesNotPushed { .. }))
            };
            d.click_label("Force Push ↑1");
            d.settle();
            d.click_label("Force Push (with lease)");
            d.run_until("the submodule question", asked);
            d.settle();
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert!(!f.parent_replaced() && !f.lib_pushed(), "Cancel pushes nothing");

            d.click_label("Force Push ↑1");
            d.settle();
            d.click_label("Force Push (with lease)");
            d.run_until("the submodule question again", asked);
            d.settle();
            d.click_label("Push Submodules First");
            d.run_until("the refusal", |app| idle(app) && app.prompt_modal.is_none());
            let status = status_text(&d.app);
            assert!(!f.parent_replaced() && !f.lib_pushed(), "{status}");
            assert!(status.contains("submodule"), "{status}");
            assert!(d.app.hook_notice.is_none(), "not this repository's hook: {status}");
            d.settle();
            assert!(d.has("Force Push ↑1"), "{:?}", d.visible_labels());

            d.click_label("Force Push ↑1");
            d.settle();
            d.click_label("Force Push (with lease)");
            d.run_until("the submodule question a third time", asked);
            d.settle();
            d.click_label("Push Anyway");
            d.run_until("the parent replaced", |app| idle(app) && f.parent_replaced());
            assert!(!f.lib_pushed());
        }
    );
}

struct SubFixture {
    lib_remote: PathBuf,
    parent_remote: PathBuf,
    parent: PathBuf,
    commit: String,
}

impl SubFixture {
    fn parent_replaced(&self) -> bool {
        git_stdout(&self.parent_remote, &["rev-parse", "main"]).trim() == head_hash(&self.parent)
    }

    fn lib_pushed(&self) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(&self.lib_remote)
            .args(["cat-file", "-e", &format!("{}^{{commit}}", self.commit)])
            .status()
            .is_ok_and(|status| status.success())
    }
}

/// A parent with the submodule `deps/lib`, `main` pushed with a commit "work"; then that commit
/// amended here to also record a new submodule commit that no remote has.
fn submodule_fixture(area: &Path) -> SubFixture {
    git(area, &["config", "--global", "protocol.file.allow", "always"]);
    git(area, &["config", "--global", "user.name", "flowb"]);
    git(area, &["config", "--global", "user.email", "flowb@example.invalid"]);
    git(area, &["config", "--global", "core.autocrlf", "false"]);
    let seed = area.join("seed");
    fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    fs::write(seed.join("lib.txt"), "v1\n").unwrap();
    git(&seed, &["add", "lib.txt"]);
    git(&seed, &["commit", "-qm", "lib v1"]);
    let lib_remote = area.join("lib.git");
    git(area, &["clone", "-q", "--bare", "seed", "lib.git"]);
    let parent_remote = area.join("parent.git");
    git(area, &["init", "-q", "--bare", "-b", "main", "parent.git"]);
    let parent = area.join("pushing");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    git(&parent, &["remote", "add", "origin", parent_remote.to_str().unwrap()]);
    fs::write(parent.join("README.md"), "# parent\n").unwrap();
    git(&parent, &["add", "README.md"]);
    git(&parent, &["commit", "-qm", "parent"]);
    git(&parent, &["submodule", "add", "-q", lib_remote.to_str().unwrap(), "deps/lib"]);
    git(&parent, &["commit", "-qm", "add lib"]);
    fs::write(parent.join("work.txt"), "work\n").unwrap();
    git(&parent, &["add", "work.txt"]);
    git(&parent, &["commit", "-qm", "work"]);
    git(&parent, &["push", "-q", "-u", "origin", "main"]);
    let sub = parent.join("deps/lib");
    fs::write(sub.join("lib.txt"), "v2\n").unwrap();
    git(&sub, &["commit", "-qam", "lib v2"]);
    let commit = head_hash(&sub);
    git(&parent, &["add", "deps/lib"]);
    git(&parent, &["commit", "-q", "--amend", "--no-edit"]);
    fs::write(parent.join("scratch.txt"), "a change\n").unwrap();
    SubFixture {
        lib_remote,
        parent_remote,
        parent: canonical_path(&parent).expect("canonical"),
        commit,
    }
}

/// Amend + a colleague's commit on the old version (fetched); Integrate and Replace, but a
/// second colleague pushes between the dialog and the click: the commits are re-applied, the
/// lease refuses, nothing of theirs is lost; Push again names only the new commit and integrates
/// it, and the remote ends with both on top of the amended commit.
#[test]
fn flowb_integrate_refused_by_a_newer_push_then_pushed_again() {
    run_isolated!(
        "flowb_integrate_refused_by_a_newer_push_then_pushed_again",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(&other, &["config", "user.email", "colleague@example.invalid"]);
            fs::write(other.join("one.txt"), "1\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague one"]);
            git(&other, &["push", "-q", "origin", "main"]);
            git(&me, &["fetch", "-q"]);
            fs::write(me.join("a.txt"), "amended\n").expect("write");
            git(&me, &["commit", "-qa", "--amend", "--no-edit"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");

            let mut d = open_quiet(&me);
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the rejection", |app| idle(app) && modal_is_rejected(app));
            d.settle();
            fs::write(other.join("two.txt"), "2\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague two"]);
            git(&other, &["push", "-q", "origin", "main"]);
            d.click_label("Integrate and Replace");
            d.run_until("the stale lease", |app| idle(app) && app.prompt_modal.is_none());
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Their commits are re-applied on 'main'")
                    && status.contains("changed since it was last fetched"),
                "{status}"
            );
            assert_eq!(log_of(&origin, "main"), "colleague two\ncolleague one\nbase\n");
            d.settle();
            let labels = d.visible_labels();
            let push = labels
                .iter()
                .find(|l| l.starts_with("Push ↑") || l.starts_with("Force Push"))
                .cloned()
                .unwrap_or_else(|| panic!("{labels:?}"));
            d.click_label(&push);
            d.run_until("the next question", |app| {
                idle(app) && (modal_is_rejected(app) || modal_is_replace(app))
            });
            d.settle();
            assert!(modal_is_rejected(&d.app), "the new commit is someone else's");
            assert!(d.has("Integrate and Replace"), "{:?}", d.visible_labels());
            let labels = d.visible_labels();
            assert!(
                labels.iter().any(|l| l.contains("colleague two — other")),
                "{labels:?}"
            );
            d.click_label("Integrate and Replace");
            d.run_until("the integration", |app| idle(app) && app.prompt_modal.is_none());
            let status = status_text(&d.app);
            assert!(status.starts_with("Re-applied 1 commit(s)"), "{status}");
            assert_eq!(
                log_of(&origin, "main"),
                "colleague two\ncolleague one\nbase\n",
                "both of theirs kept, once each"
            );
            assert_eq!(git_stdout(&origin, &["show", "main~2:a.txt"]), "amended\n");
        }
    );
}

/// Integrate and Replace cancelled from the toolbar during its force push (a slow `pre-push`):
/// the status says their commits are re-applied and nothing was pushed, the remote is as it
/// was, and the next push offers to replace it.
#[test]
fn flowb_integrate_cancelled_during_its_push() {
    run_isolated!("flowb_integrate_cancelled_during_its_push", |area| {
        let (origin, me) = origin_and_clone(area, "me");
        let other = clone_of(area, &origin, "other");
        git(&other, &["config", "user.email", "colleague@example.invalid"]);
        fs::write(other.join("one.txt"), "1\n").expect("write");
        git(&other, &["add", "."]);
        git(&other, &["commit", "-qm", "colleague one"]);
        git(&other, &["push", "-q", "origin", "main"]);
        git(&me, &["fetch", "-q"]);
        fs::write(me.join("a.txt"), "amended\n").expect("write");
        git(&me, &["commit", "-qa", "--amend", "--no-edit"]);
        fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
        let mut d = open_quiet(&me);
        d.settle();
        d.click_label("Push ↑1");
        d.run_until("the rejection", |app| idle(app) && modal_is_rejected(app));
        d.settle();
        hook_in(&me.join(".git"), "pre-push", "sleep 20");
        d.click_label("Integrate and Replace");
        d.run_until("the cherry-pick made", |_| {
            git_stdout(&me, &["log", "-1", "--format=%s", "main"]).trim() == "colleague one"
        });
        std::thread::sleep(Duration::from_millis(500));
        d.settle();
        d.click_label("Cancel");
        d.run_until("the cancel", idle);
        d.settle();
        let status = status_text(&d.app);
        eprintln!("DEBUG cancelled integrate: {status}");
        assert_eq!(log_of(&origin, "main"), "colleague one\nbase\n");
        assert!(status.to_lowercase().contains("cancel"), "{status}");
        assert!(
            status.contains("re-applied"),
            "the cancel says their commits are re-applied here: {status}"
        );
        assert!(d.app.hook_notice.is_none(), "a cancel is no hook refusal");
        fs::remove_file(me.join(".git/hooks/pre-push")).expect("hook");
        d.settle();
        let labels = d.visible_labels();
        let push = labels
            .iter()
            .find(|l| l.starts_with("Push ↑") || l.starts_with("Force Push"))
            .cloned()
            .unwrap_or_else(|| panic!("{labels:?}"));
        d.click_label(&push);
        d.run_until("the replace question", |app| {
            idle(app) && (modal_is_rejected(app) || modal_is_replace(app))
        });
        assert!(modal_is_replace(&d.app), "re-applied: replacing loses nothing");
    });
}

/// Replace the Remote Branch → Pull (the old version merged back), then the toolbar: a plain
/// Push of the merge, no Force Push, and the push goes through.
#[test]
fn flowb_pull_from_replace_then_the_toolbar_pushes_plainly() {
    run_isolated!(
        "flowb_pull_from_replace_then_the_toolbar_pushes_plainly",
        |area| {
            let (origin, me) = squashed_feature(area);
            let mut d = Driver::open(&me);
            d.settle();
            d.click_label("Force Push ↑1");
            d.settle();
            d.click_label("Pull");
            d.run_until("the pull", |app| idle(app) && app.prompt_modal.is_none());
            d.run_until("the plain push", |app| {
                idle(app) && app.rewritten_here().is_none()
            });
            d.settle();
            let status = status_text(&d.app);
            assert!(status.starts_with("Pulled"), "{status}");
            let labels = d.visible_labels();
            assert!(
                labels.iter().any(|l| l.starts_with("Push ↑")),
                "{labels:?}"
            );
            assert!(!labels.iter().any(|l| l.starts_with("Force Push")), "{labels:?}");
            let push = labels
                .iter()
                .find(|l| l.starts_with("Push ↑"))
                .cloned()
                .unwrap();
            d.click_label(&push);
            d.run_until("the push", |app| idle(app) && app.prompt_modal.is_none());
            assert_eq!(
                git_stdout(&origin, &["rev-parse", "feature"]),
                git_stdout(&me, &["rev-parse", "feature"])
            );
        }
    );
}

/// A push of `main` refused while the user checked out `feature` (queued behind the slow
/// `pre-push`): Push Rejected opens about `main`, and its Force Push… → Force (--force) says
/// "Branch: 'main'". What git pushes must be `main`, or nothing — never `feature`, whose remote
/// branch has a colleague's commit nobody asked to delete.
#[test]
fn flowb_a_force_push_from_push_rejected_after_a_checkout_pushes_the_branch_it_names() {
    run_isolated!(
        "flowb_a_force_push_from_push_rejected_after_a_checkout_pushes_the_branch_it_names",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(&other, &["config", "user.email", "colleague@example.invalid"]);
            // `feature` on the remote with a colleague's commit the local `feature` lacks.
            git(&me, &["switch", "-q", "-c", "feature"]);
            fs::write(me.join("f.txt"), "f\n").expect("write");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "feature work"]);
            git(&me, &["push", "-q", "-u", "origin", "feature"]);
            git(&other, &["fetch", "-q"]);
            git(&other, &["switch", "-q", "feature"]);
            fs::write(other.join("theirs-f.txt"), "t\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague on feature"]);
            git(&other, &["push", "-q", "origin", "feature"]);
            // `main`: a colleague's commit there too, and one of mine to push.
            git(&other, &["switch", "-q", "main"]);
            fs::write(other.join("theirs-m.txt"), "t\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague on main"]);
            git(&other, &["push", "-q", "origin", "main"]);
            git(&me, &["switch", "-q", "main"]);
            git(&me, &["fetch", "-q"]);
            fs::write(me.join("mine.txt"), "mine\n").expect("write");
            git(&me, &["add", "mine.txt"]);
            git(&me, &["commit", "-qm", "my work"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
            hook_in(&me.join(".git"), "pre-push", "sleep 2");

            let mut d = open_quiet(&me);
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the push running", |app| app.git_action_running());
            // While it runs, the user checks out `feature` (queued behind the push).
            d.app.checkout_branch("feature");
            d.run_until("Push Rejected", |app| modal_is_rejected(app));
            d.run_until("the checkout done", |app| {
                app.local_jobs_pending == 0 && !app.git_action_running()
            });
            d.settle();
            let current = git_stdout(&me, &["symbolic-ref", "--short", "HEAD"]);
            eprintln!("DEBUG checked out now: {current}");
            assert!(
                modal_is_rejected(&d.app),
                "{:?}",
                d.dialog_title()
            );
            d.click_label("Force Push…");
            d.settle();
            assert!(d.has("Branch: 'main'"), "{:?}", d.visible_labels());
            d.click_label("Force (--force)");
            d.run_until("the force push", |app| idle(app) && app.prompt_modal.is_none());
            eprintln!("DEBUG status: {}", status_text(&d.app));
            assert_eq!(
                log_of(&origin, "feature"),
                "colleague on feature\nfeature work\nbase\n",
                "the colleague's commit on 'feature' was deleted by a force push confirmed for 'main'"
            );
        }
    );
}
