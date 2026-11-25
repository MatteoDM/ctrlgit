//! Exploratory tests of the review of 2026-11-25 (reviewer `adv`, the adversarial pass). Each
//! test asserts what CtrlGit should do; one that fails is a finding.

#[allow(unused_imports)]
use super::*;

/// `drop_fixture` with two stashes, the working tree left with a change.
fn repo_with_stashes(area: &Path) -> PathBuf {
    let repo = super::rewrite::drop_fixture(area);
    for name in ["first", "second"] {
        fs::write(repo.join("a.txt"), format!("{name}\n")).expect("edit a.txt");
        git(&repo, &["stash", "push", "-q", "-m", name]);
    }
    fs::write(repo.join("a.txt"), "local\n").expect("edit a.txt");
    repo
}

/// Opens the rebase editor on the last two commits, as the graph's menu does.
fn open_rebase_editor(d: &mut Driver, repo: &Path) {
    let hash = super::rewrite::rev(repo, "HEAD~1");
    d.app.open_branch_rebase_editor_with(&[hash], None, false);
    d.run_until("the editor", |app| app.rebase_editor.is_some());
    d.settle_until_still();
}

/// Clicks the action box of the row set to Reword.
fn open_action_list(d: &mut Driver) {
    let label = ctrlgit_core::RebaseAction::Reword.label();
    let at = d
        .text_center(label)
        .unwrap_or_else(|| panic!("no `{label}`: {:?}", d.visible_labels()));
    d.click(at);
    d.settle();
}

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

/// Delete in the rebase editor marks the row *drop* (new in this range). Stashes picked in the
/// sidebar earlier are not its business.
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

/// The same with *Confirm before dropping a stash* off: nothing asks.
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
            let repo = super::rewrite::drop_fixture(area);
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
        }
    );
}

/// Delete with the action list of a row open is the list's, not the row's.
#[test]
fn adv_delete_with_the_action_list_open_does_not_mark_the_row() {
    run_isolated!(
        "adv_delete_with_the_action_list_open_does_not_mark_the_row",
        |area| {
            let repo = super::rewrite::drop_fixture(area);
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
            let before: Vec<_> = d
                .app
                .rebase_editor
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .map(|r| r.action)
                .collect();
            d.key(Key::Delete, Modifiers::NONE);
            d.settle();
            let after: Vec<_> = d
                .app
                .rebase_editor
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .map(|r| r.action)
                .collect();
            assert_eq!(before, after, "Delete under the open list changed a row");
        }
    );
}

/// Ctrl+Z while **Drop Commits** asks: the question is about the history as it is, and an
/// Undo under it rewrites that history.
#[test]
fn adv_ctrl_z_under_the_drop_question_undoes_nothing() {
    run_isolated!("adv_ctrl_z_under_the_drop_question_undoes_nothing", |area| {
        let repo = super::rewrite::drop_fixture(area);
        let mut d = Driver::open(&repo);
        let head = head_hash(&repo);
        super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
        d.key(Key::Delete, Modifiers::NONE);
        d.run_until("the question", super::rewrite::drop_asked);
        d.settle_until_still();
        d.key(Key::Z, Modifiers::CTRL);
        d.settle();
        d.run_until("the jobs", jobs_and_their_refresh_done);
        d.settle();
        assert_eq!(
            head_hash(&repo),
            head,
            "Ctrl+Z under the Drop Commits question undid the last commit: {}",
            status_text(&d.app)
        );
    });
}
