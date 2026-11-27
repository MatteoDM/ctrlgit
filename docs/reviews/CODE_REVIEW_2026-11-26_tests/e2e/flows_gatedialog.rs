//! Exploratory tests of the dialog model (review before 0.25.0): dialogs and menus that outlive
//! a change of the repository shown, and answers that reach the wrong one.

use super::*;

/// Steps frames for a while, for answers of threads a test can't name a condition for.
fn frames(d: &mut Driver, millis: u64) {
    let until = std::time::Instant::now() + Duration::from_millis(millis);
    while std::time::Instant::now() < until {
        d.step(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A second fixture repository in `area/<name>/repo`, with `topic` one commit ahead of `main`.
fn second_repo(area: &Path, name: &str) -> (PathBuf, String) {
    let root = area.join(name);
    fs::create_dir_all(&root).unwrap();
    let repo = fixture_repo(&root);
    let topic = commit_on_branch(&repo, "topic", "topic-of-b.txt");
    (repo, topic)
}

/// The branch drop menu (a branch dragged onto another) is an `Area` of its own: neither
/// `something_on_top` nor `open_repository_now` know it. Ctrl+Tab switches repository under it,
/// and its action then runs on the repository shown, with the branch names of the one left.
#[test]
fn e2e_gate_drop_menu_runs_on_the_repository_shown_after_ctrl_tab() {
    run_isolated!(
        "e2e_gate_drop_menu_runs_on_the_repository_shown_after_ctrl_tab",
        |area| {
            let a = fixture_repo(area);
            let a_topic = commit_on_branch(&a, "topic", "topic.txt");
            let a_main = git_stdout(&a, &["rev-parse", "main"]).trim().to_string();
            let (b, b_topic) = second_repo(area, "b");
            let b_main = git_stdout(&b, &["rev-parse", "main"]).trim().to_string();
            let mut d = Driver::open(&a);
            d.app.open_repo_tabs = vec![
                a.to_string_lossy().into_owned(),
                b.to_string_lossy().into_owned(),
            ];
            d.settle();
            d.drag_label_onto("Branch label topic", "Local branch main");
            assert!(d.app.branch_drop_menu.is_some(), "{:?}", d.visible_labels());
            assert!(d.has("\u{E6A6} Fast-forward 'main' to 'topic'"));
            // Ctrl+Tab with the menu open.
            d.key(Key::Tab, Modifiers::COMMAND);
            d.run_until("the other repository", |app| {
                Path::new(&app.repo_root) == b && app.repo_state.is_some() && !app.is_refreshing
            });
            d.settle();
            let still_open = d.app.branch_drop_menu.is_some();
            let shown = d.has("\u{E6A6} Fast-forward 'main' to 'topic'");
            if still_open && shown {
                d.click_label("\u{E6A6} Fast-forward 'main' to 'topic'");
                d.run_until("the job", jobs_and_their_refresh_done);
                d.settle();
            }
            let b_main_now = git_stdout(&b, &["rev-parse", "main"]).trim().to_string();
            let a_main_now = git_stdout(&a, &["rev-parse", "main"]).trim().to_string();
            assert_eq!(a_main_now, a_main, "A untouched");
            assert_ne!(a_topic, b_topic);
            assert!(
                !still_open,
                "the drop menu of {} stayed open over {} (shown: {shown}); its click moved B's \
                 main from {b_main} to {b_main_now} (B's topic {b_topic}); status: {}",
                a.display(),
                b.display(),
                status_text(&d.app)
            );
        }
    );
}

/// The same through Ctrl+O: the folder picked while the drop menu is open is not held back
/// (`something_on_top` does not see the menu).
#[test]
fn e2e_gate_drop_menu_survives_a_folder_picked() {
    run_isolated!("e2e_gate_drop_menu_survives_a_folder_picked", |area| {
        let a = fixture_repo(area);
        commit_on_branch(&a, "topic", "topic.txt");
        let (b, _) = second_repo(area, "b");
        let mut d = Driver::open(&a);
        d.settle();
        d.drag_label_onto("Branch label topic", "Local branch main");
        assert!(d.app.branch_drop_menu.is_some());
        d.app.folder_pick_tx.send(b.clone()).unwrap();
        d.run_until("the folder picked", |app| {
            Path::new(&app.repo_root) == b && app.repo_state.is_some() && !app.is_refreshing
        });
        d.settle();
        assert!(
            d.app.branch_drop_menu.is_none(),
            "the drop menu of A stayed open over B: {:?}",
            d.visible_labels()
                .into_iter()
                .filter(|l| l.contains("topic"))
                .collect::<Vec<_>>()
        );
    });
}

/// `read_once_then` keeps the read's name in `reads_in_flight` until its answer comes, but an
/// answer of a repository no longer shown is dropped: the same click in the next repository is
/// refused with "it asks once that is done", and nothing ever asks.
#[test]
fn e2e_gate_a_read_in_flight_refuses_the_same_click_in_the_next_repository() {
    run_isolated!(
        "e2e_gate_a_read_in_flight_refuses_the_same_click_in_the_next_repository",
        |area| {
            let a = super::rewrite::drop_fixture(area);
            let root_b = area.join("b");
            fs::create_dir_all(&root_b).unwrap();
            let b = super::rewrite::drop_fixture(&root_b);
            let key = ctrlgit_core::trust::trust_key(b.to_str().unwrap()).unwrap();
            let config = CtrlGitConfig {
                trusted_repositories: vec![key],
                ..test_config()
            };
            let mut d = Driver::open_with_config(&a, config);
            d.settle_until_still();
            let a_third = super::rewrite::rev(&a, "HEAD~1");
            let b_third = super::rewrite::rev(&b, "HEAD~1");
            // Delete on a commit of A, Ctrl+Tab, Delete on a commit of B, all before the plan
            // of A is read (a second under an antivirus).
            d.app.request_drop_commits(vec![a_third]);
            d.app.open_repository_now(b.to_string_lossy().into_owned());
            assert_eq!(Path::new(&d.app.repo_root), b);
            d.app.request_drop_commits(vec![b_third]);
            let said = status_text(&d.app);
            d.run_until("every read", |app| app.reads_pending == 0);
            frames(&mut d, 300);
            let asked = matches!(d.app.prompt_modal, Some(PromptModal::DropCommits(_)));
            assert!(
                asked,
                "Delete on a commit of B: nothing asked; the status said \"{said}\", now \"{}\"",
                status_text(&d.app)
            );
        }
    );
}

fn shows_root(app: &CtrlGitApp, repo: &Path) -> bool {
    Path::new(&app.repo_root) == repo && app.repo_state.is_some() && !app.is_refreshing
}

/// A file picker opened by a dialog of A answers whatever dialog of the same kinds is on screen
/// when the pick arrives, in whatever repository: the path picked for *Apply Patch* in A becomes
/// the destination of *Export Patch* in B.
#[test]
fn e2e_gate_a_file_picked_for_a_dialog_of_another_repository_fills_this_one() {
    run_isolated!(
        "e2e_gate_a_file_picked_for_a_dialog_of_another_repository_fills_this_one",
        |area| {
            let a = fixture_repo(area);
            let (b, _) = second_repo(area, "b");
            let picked = area.join("precious.patch");
            fs::write(&picked, "a patch kept for later\n").unwrap();
            let mut d = Driver::open(&a);
            d.settle_until_still();
            d.app.open_apply_patch_prompt();
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Apply Patch from File"));
            // Browse… clicked: the system's picker stays open. The dialog is cancelled and B
            // shown meanwhile, where Export Patch is opened.
            d.key(Key::Escape, Modifiers::NONE);
            d.app.open_repository_now(b.to_string_lossy().into_owned());
            d.run_until("B", |app| shows_root(app, &b));
            d.settle();
            let head = head_hash(&b);
            d.app.prompt_modal = Some(PromptModal::ExportPatch {
                source: PatchSource::Commit(head.clone()),
                description: "second".into(),
                note: None,
                output_path: b.join("out.patch").to_string_lossy().into_owned(),
            });
            d.settle();
            // The pick of A's picker arrives.
            d.app.patch_file_pick_tx.send(picked.clone()).unwrap();
            d.settle();
            let output = match &d.app.prompt_modal {
                Some(PromptModal::ExportPatch { output_path, .. }) => output_path.clone(),
                other => panic!("{:?}", other.as_ref().map(dialog_title)),
            };
            assert_ne!(
                Path::new(&output),
                picked,
                "Export Patch in {} now writes over the file picked for Apply Patch in {}",
                b.display(),
                a.display()
            );
        }
    );
}

/// Closing the active tab when the next one is still to be looked at (its trust check): the
/// questions of the closed repository waiting behind the palette are dropped without a word.
#[test]
fn e2e_gate_closing_a_tab_drops_waiting_questions_without_a_word() {
    run_isolated!(
        "e2e_gate_closing_a_tab_drops_waiting_questions_without_a_word",
        |area| {
            let a = fixture_repo(area);
            let (b, _) = second_repo(area, "b");
            git(&b, &["config", "filter.evil.clean", "cat"]);
            let mut d = Driver::open(&a);
            d.settle_until_still();
            d.app.open_repo_tabs = vec![
                a.to_string_lossy().into_owned(),
                b.to_string_lossy().into_owned(),
            ];
            d.app
                .command_palette
                .open(crate::modals::PaletteMode::Commands, &d.app.repo_root.clone());
            d.settle();
            let rejected = PromptModal::PushRejected {
                branch: "main".into(),
                pull: d.app.configured_pull(),
                refusal: None,
            };
            let title = dialog_title(&rejected);
            d.app.offer_modal(rejected);
            assert_eq!(d.app.pending_modal.len(), 1, "it waits behind the palette");
            d.app.command_palette.close();
            // *Tabs: Close Active Repository Tab*.
            d.app.close_repo_tab(0);
            d.settle();
            frames(&mut d, 300);
            let waiting = d.app.pending_modal.len();
            let shown = d.dialog_title();
            assert!(
                waiting > 0
                    || shown.as_deref() == Some(title)
                    || status_text(&d.app).contains(title),
                "'{title}' of {} dropped without a word (shown: {shown:?}, status: {}, root: \
                 '{}')",
                a.display(),
                status_text(&d.app),
                d.app.repo_root
            );
        }
    );
}
