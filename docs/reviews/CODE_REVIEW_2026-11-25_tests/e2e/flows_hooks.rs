//! Exploratory tests of the review of 2026-11-25 (reviewer `hooks`).

#[allow(unused_imports)]
use super::*;

fn hook(repo: &Path, name: &str, body: &str) {
    let path = repo.join(".git/hooks").join(name);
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

fn open(repo: &Path) -> Driver {
    let mut d = Driver::open_trusted(repo);
    d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
    d
}

fn clean_drop_fixture(area: &Path) -> PathBuf {
    let repo = super::rewrite::drop_fixture(area);
    git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
    fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
    repo
}

/// A drop stopped by `prepare-commit-msg` says *Drop Stopped by a Hook*, its step's changes as
/// *Staged Files*, the bar *stopped by a hook*. Another repository's tab, and back: the panel
/// should still say so (nothing changed in the repository).
#[test]
fn e2e_flows_hooks_the_hook_stop_survives_a_tab_switch() {
    run_isolated!(
        "e2e_flows_hooks_the_hook_stop_survives_a_tab_switch",
        |area| {
            let repo = clean_drop_fixture(area);
            hook(
                &repo,
                "prepare-commit-msg",
                "git symbolic-ref -q HEAD >/dev/null || { echo 'GEN: no branch name' >&2; exit 1; }",
            );
            let other = area.join("other");
            fs::create_dir_all(&other).unwrap();
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "T"]);
            git(&other, &["config", "user.email", "t@example.invalid"]);
            fs::write(other.join("x.txt"), "x\n").unwrap();
            git(&other, &["add", "x.txt"]);
            git(&other, &["commit", "-qm", "x"]);

            let mut d = open(&repo);
            d.settle();
            super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
            d.key(Key::Delete, Modifiers::NONE);
            d.run_until("the question", super::rewrite::drop_asked);
            d.settle_until_still();
            d.click_label("Drop Commit");
            d.run_until("the drop to stop", |app| {
                idle(app) && app.inspector_state.hook_stop.is_some()
            });
            d.settle();
            assert!(d.has("Drop Stopped by a Hook"), "{:?}", d.visible_labels());

            let other = canonical_path(&other)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            d.app.open_repository(other);
            d.settle();
            d.run_until("the other repository", idle);
            d.app.switch_to_repo_tab(0);
            d.settle();
            d.run_until("back", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_some())
            });
            d.settle();
            d.app.show_working_changes();
            d.settle();
            let labels = d.visible_labels();
            let shows = |text: &str| labels.iter().any(|l| l.contains(text));
            assert!(
                shows("Drop Stopped by a Hook")
                    && !shows("Resolved Files")
                    && !shows("all conflicts resolved"),
                "after a tab switch the panel forgets the hook: {labels:?}"
            );
        }
    );
}

/// `pre-rebase` refuses rebasing `topic` onto `main` (it guards published branches). The user
/// checks out `release` in a terminal; the note above the graph still offers *Retry without
/// hooks*, which should not rebase a branch that was never asked for.
#[test]
fn e2e_flows_hooks_a_rebase_retry_never_rebases_a_branch_checked_out_since() {
    run_isolated!(
        "e2e_flows_hooks_a_rebase_retry_never_rebases_a_branch_checked_out_since",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "release", "HEAD~1"]);
            fs::write(repo.join("r.txt"), "r\n").expect("write r.txt");
            git(&repo, &["add", "r.txt"]);
            git(&repo, &["commit", "-qm", "release work"]);
            git(&repo, &["checkout", "-q", "-b", "topic", "main~1"]);
            fs::write(repo.join("t.txt"), "t\n").expect("write t.txt");
            git(&repo, &["add", "t.txt"]);
            git(&repo, &["commit", "-qm", "topic work"]);
            hook(
                &repo,
                "pre-rebase",
                "echo 'never rebase a published branch' >&2\nexit 1",
            );
            fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
            let release = git_stdout(&repo, &["rev-parse", "release"])
                .trim()
                .to_string();
            let mut d = open(&repo);
            d.settle();
            d.app.handle_branch_action(
                &d.ctx.clone(),
                BranchAction::RebaseCurrentOnto("main".into()),
            );
            d.run_until("the rebase to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(d.has("The 'pre-rebase' hook stopped the rebase"));
            // In a terminal.
            git(&repo, &["checkout", "-q", "release"]);
            d.app.refresh_state();
            d.run_until("the refresh", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branch.as_deref() == Some("release"))
            });
            d.settle();
            if d.has("Retry without hooks") {
                d.click_label("Retry without hooks");
                d.run_until("the retry", |app| idle(app) && app.hook_notice.is_none());
            }
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "release"]).trim(),
                release,
                "Retry without hooks rebased 'release', a branch never asked to rebase, with the pre-rebase hook off: {}",
                status_text(&d.app)
            );
        }
    );
}
