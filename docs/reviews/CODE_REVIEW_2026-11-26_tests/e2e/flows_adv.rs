//! Exploratory tests of the review of 2026-11-26 (reviewer `adv`, the adversarial pass). Each
//! test asserts what CtrlGit should do; one that fails is a finding.

#[allow(unused_imports)]
use super::*;

/// As `submodules::fixture`: a library with two commits and a parent recording its first one
/// at `deps/lib`, with a change in the parent's working tree.
struct SubFixture {
    library: PathBuf,
    parent: PathBuf,
}

fn sub_fixture(area: &Path) -> SubFixture {
    for (key, value) in [
        ("protocol.file.allow", "always"),
        ("user.name", "CtrlGit Adv E2E"),
        ("user.email", "ui-e2e@example.invalid"),
        ("core.autocrlf", "false"),
    ] {
        git(area, &["config", "--global", key, value]);
    }
    let library = area.join("library");
    fs::create_dir_all(&library).unwrap();
    git(&library, &["init", "-q", "-b", "main"]);
    fs::write(library.join("lib.txt"), "v1\n").unwrap();
    git(&library, &["add", "lib.txt"]);
    git(&library, &["commit", "-qm", "lib v1"]);
    let first = head_hash(&library);
    fs::write(library.join("lib.txt"), "v2\n").unwrap();
    git(&library, &["commit", "-qam", "lib v2"]);

    let parent = area.join("parent");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    fs::write(parent.join("README.md"), "# parent\n").unwrap();
    git(&parent, &["add", "README.md"]);
    git(&parent, &["commit", "-qm", "parent"]);
    git(
        &parent,
        &[
            "submodule",
            "add",
            "-q",
            library.to_str().unwrap(),
            "deps/lib",
        ],
    );
    git(&parent.join("deps/lib"), &["checkout", "-q", &first]);
    git(&parent, &["add", "deps/lib"]);
    git(&parent, &["commit", "-qm", "add lib at v1"]);
    fs::write(parent.join("working.txt"), "a change\n").unwrap();
    SubFixture { library, parent }
}

/// Steps frames for a while, for answers of threads the test can't name a condition for.
fn frames_for(d: &mut Driver, millis: u64) {
    let until = std::time::Instant::now() + Duration::from_millis(millis);
    while std::time::Instant::now() < until {
        d.step(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// *Open Repository* (Ctrl+O) is the system's folder dialog, on a thread: the window stays
/// usable, and the pick arrives whenever the user makes it. A dialog opened meanwhile asks
/// about the repository shown; the pick must not put another repository under it (a folder
/// dropped is refused for this very reason: "Close the dialog first"). Here *Delete
/// Submodule…* of `deps/lib` read in one clone ("nothing is lost") then deletes the submodule
/// of the clone picked, with the uncommitted work it holds.
#[test]
fn adv_a_folder_picked_under_a_dialog_does_not_hand_it_another_repository() {
    run_isolated!(
        "adv_a_folder_picked_under_a_dialog_does_not_hand_it_another_repository",
        |area| {
            let f = sub_fixture(area);
            let other = area.join("other");
            git(
                area,
                &[
                    "clone",
                    "-q",
                    "--recurse-submodules",
                    f.parent.to_str().unwrap(),
                    other.to_str().unwrap(),
                ],
            );
            fs::write(other.join("deps/lib/lib.txt"), "hours of work\n").unwrap();
            // A repository CtrlGit already knows (trusted, or looked at this session: one with
            // a tab): it opens at once. One it does not know waits for the dialog to close.
            let key =
                ctrlgit_core::trust::trust_key(other.to_str().unwrap()).expect("a repository");
            let config = CtrlGitConfig {
                trusted_repositories: vec![key],
                ..test_config()
            };
            let mut d = Driver::open_with_config(&f.parent, config);
            d.settle();
            // Ctrl+O: the folder dialog is open, in its own window. Then, in CtrlGit:
            d.app.open_delete_submodule("deps/lib");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Delete Submodule"));
            d.run_until("what the submodule holds", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                !d.has_text_starting_with(&format!(
                    "{} Its uncommitted work is lost",
                    Codicon::Warning.glyph()
                )),
                "the submodule of the repository shown is clean"
            );
            // The folder is picked now.
            d.app.folder_pick_tx.send(other.clone()).unwrap();
            frames_for(&mut d, 1500);
            let other_shown = Path::new(&d.app.repo_root) == other.canonicalize().unwrap();
            let still_asking = d.dialog_title().as_deref() == Some("Delete Submodule");
            if other_shown && still_asking {
                d.click_label("Delete Submodule");
                d.run_until("the job", jobs_and_their_refresh_done);
                d.settle();
            }
            assert!(
                !(other_shown && still_asking),
                "the dialog read in {} stayed over {}, and its button ran there: {} (lib.txt there: {:?})",
                f.parent.display(),
                other.display(),
                status_text(&d.app),
                fs::read_to_string(other.join("deps/lib/lib.txt")).ok()
            );
        }
    );
}

/// Delete on a commit reads the drop's plan on a thread, then asks. On a large repository the
/// read takes a moment and nothing shows meanwhile: Delete pressed again (or held: key repeat)
/// starts another read. The second answer is meant to be dropped ("answer the dialog open
/// first"); instead it waits behind the first question and asks again once that is answered.
#[test]
fn adv_delete_pressed_twice_asks_to_drop_once() {
    run_isolated!("adv_delete_pressed_twice_asks_to_drop_once", |area| {
        let repo = super::rewrite::drop_fixture(area);
        let mut d = Driver::open(&repo);
        let head = head_hash(&repo);
        super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
        for _ in 0..2 {
            for pressed in [true, false] {
                d.step(vec![Event::Key {
                    key: Key::Delete,
                    physical_key: Some(Key::Delete),
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }
        assert_eq!(
            d.app.reads_pending, 2,
            "setup: the first plan was read before the second Delete"
        );
        d.run_until("the question", super::rewrite::drop_asked);
        d.run_until("both answers", |app| app.reads_pending == 0);
        d.settle_until_still();
        assert_eq!(d.dialog_title().as_deref(), Some("Drop Commit"));
        // Cancel.
        d.key(Key::Escape, Modifiers::NONE);
        frames_for(&mut d, 300);
        assert_eq!(head_hash(&repo), head);
        assert!(
            d.app.prompt_modal.is_none(),
            "Drop Commits was cancelled, and it asks again: {:?} (status: {})",
            d.dialog_title(),
            status_text(&d.app)
        );
    });
}

/// The same with *Undo Stash Apply…*, whose plan is read on a thread before it asks (new in
/// this range): the button double-clicked, the question answered *Undo Apply*, and the undo
/// done, it asks again to undo the apply that is no longer there.
#[test]
fn adv_undo_stash_apply_double_clicked_asks_once() {
    run_isolated!("adv_undo_stash_apply_double_clicked_asks_once", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
        fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
        git(&repo, &["commit", "-qam", "clash"]);
        fs::write(repo.join("notes.txt"), "unrelated\n").expect("write");
        let mut d = Driver::open(&repo);
        d.app.run_git_action_async("Apply stash", |root| {
            ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
        });
        d.run_until("the apply to stop at its conflict", |app| {
            app.git_actions.is_empty() && !app.is_refreshing && app.undoable_stash_apply().is_some()
        });
        d.settle();
        let button = d.target("Undo Stash Apply…").expect("the bar's button");
        d.double_click(button);
        d.run_until("the question", |app| {
            matches!(
                app.prompt_modal,
                Some(PromptModal::UndoStashApplyConfirm(_))
            )
        });
        d.run_until("every answer", |app| app.reads_pending == 0);
        d.settle();
        d.click_label("Undo Apply");
        d.run_until("the apply to be undone", |app| {
            app.local_jobs_pending == 0
                && !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.conflict_files.is_empty())
        });
        frames_for(&mut d, 300);
        assert!(!has_unmerged_files(&repo), "undone");
        assert!(
            d.app.prompt_modal.is_none(),
            "the apply is undone, and it asks again: {:?}",
            d.dialog_title()
        );
    });
}
