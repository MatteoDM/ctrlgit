//! Exploratory e2e tests of reviewer area4 (review 2026-11-26).

use super::*;

fn fake_parent_of(d: &mut Driver, area: &Path) -> String {
    let parent = area.join("parent-repo");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    let parent = canonical_path(&parent)
        .unwrap()
        .to_string_lossy()
        .to_string();
    d.app.repo_state.as_mut().unwrap().parent_repo = Some(ctrlgit_core::types::RepoInfo {
        root: parent.clone(),
        name: "parent-repo".into(),
    });
    parent
}

fn drop_focus(d: &mut Driver) {
    if let Some(id) = d.ctx.memory(|m| m.focused()) {
        d.ctx.memory_mut(|m| m.surrender_focus(id));
    }
}

/// In a submodule (parent_repo set), the merge tool open on a conflict: the mouse's back button
/// closes what is on screen first, as it does for a diff and the file view ("one step back per
/// click", review 2026-11-25, M11). `view_to_close` in `shortcuts.rs` counts a diff
/// (`diff_content`) and the file view, not the merge tool, whose `diff_content` is `None`: the
/// back button goes straight to the parent repository.
#[test]
fn area4_back_in_a_submodules_merge_tool_closes_it_before_going_to_the_parent() {
    run_isolated!(
        "area4_back_in_a_submodules_merge_tool_closes_it_before_going_to_the_parent",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            let root = d.app.repo_root.clone();
            let _parent = fake_parent_of(&mut d, area);
            d.click_label("C conflict.txt");
            assert!(d.app.inspector_state.conflict_editor.is_some());
            d.settle_until_still();
            drop_focus(&mut d);
            let at = d.viewport.to_pos2() * 0.5;
            d.click_with(at, PointerButton::Extra1);
            for _ in 0..20 {
                d.settle();
            }
            d.settle_until_still();
            assert_eq!(
                d.app.repo_root,
                root,
                "the back button left the submodule with its merge tool open (prompt: {:?})",
                d.app.prompt_modal.is_some()
            );
            assert!(
                d.app.inspector_state.conflict_editor.is_none(),
                "the merge tool closes first"
            );
        }
    );
}

/// The same with Alt+←, nothing focused.
#[test]
fn area4_alt_left_in_a_submodules_merge_tool_closes_it_before_going_to_the_parent() {
    run_isolated!(
        "area4_alt_left_in_a_submodules_merge_tool_closes_it_before_going_to_the_parent",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            let root = d.app.repo_root.clone();
            let _parent = fake_parent_of(&mut d, area);
            d.click_label("C conflict.txt");
            assert!(d.app.inspector_state.conflict_editor.is_some());
            d.settle_until_still();
            drop_focus(&mut d);
            d.key(Key::ArrowLeft, Modifiers::ALT);
            for _ in 0..20 {
                d.settle();
            }
            d.settle_until_still();
            assert_eq!(
                d.app.repo_root, root,
                "Alt+← left the submodule with its merge tool open"
            );
        }
    );
}

fn docs_repo(area: &Path) -> (PathBuf, String) {
    let repo = area.join("docs-repo");
    fs::create_dir_all(repo.join("docs")).expect("create docs");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("README.md"), "# Readme\n\n[the guide](docs/GUIDE.md)\n").unwrap();
    fs::write(repo.join("docs/GUIDE.md"), "# Guide\n\nSteps.\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "docs"]);
    let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    fs::write(repo.join("notes.txt"), "draft\n").unwrap();
    (canonical_path(&repo).expect("canonicalize"), head)
}

/// A link of a commit's preview followed (its file read on a worker), then a click on a row of
/// the commit's files before the read answers: the diff clicked stays on screen. The check of
/// `receive_revision_read` (review 2026-11-25, M14) is made only for Previous / Next File
/// (`mark`); a link's read (`mark: None`) opens the file view over the diff clicked since.
#[test]
fn area4_a_row_clicked_while_a_links_file_is_read_keeps_its_diff() {
    run_isolated!(
        "area4_a_row_clicked_while_a_links_file_is_read_keeps_its_diff",
        |area| {
            let (repo, head) = docs_repo(area);
            let mut d = Driver::open(&repo);
            d.app.select_commit_in_graph(head.clone());
            let h = head.clone();
            d.run_until("the commit's files", move |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == h)
            });
            d.settle_until_still();
            // A link to the guide followed from the README's preview at that commit.
            d.app
                .open_file_at("docs/GUIDE.md".into(), Some(head.clone()), true, None, None);
            assert!(d.app.editor_revision_read.is_some(), "a read pending");
            // Then the README's row clicked, before any frame takes the answer.
            let file = d
                .app
                .commit_detail
                .as_ref()
                .unwrap()
                .files
                .iter()
                .find(|f| f.path == "README.md")
                .cloned()
                .unwrap();
            d.app.inspector_state.selected_file = Some(file.clone());
            let source = d.app.commit_detail.as_ref().unwrap().diff_source_for(&file);
            d.app.request_file_diff(source, &file, true);
            for _ in 0..30 {
                d.settle();
            }
            d.settle_until_still();
            assert!(
                d.app.editor_file_path.is_none()
                    && d.app
                        .inspector_state
                        .selected_file
                        .as_ref()
                        .is_some_and(|f| f.path == "README.md"),
                "the README's diff clicked is on screen; file view: {:?}",
                d.app.editor_file_path
            );
        }
    );
}
