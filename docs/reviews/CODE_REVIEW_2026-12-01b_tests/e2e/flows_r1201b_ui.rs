//! Review 2026-12-01b, user flows B (reviewer r1201b_ui): exploratory tests.

use super::*;

/// A parent repository with submodule `deps/lib` (tracked file `lib.txt`, "v1\n").
fn parent_with_submodule(area: &Path) -> PathBuf {
    for (key, value) in [
        ("protocol.file.allow", "always"),
        ("user.name", "R1201b"),
        ("user.email", "r1201b@example.invalid"),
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
    git(&parent, &["commit", "-qm", "add submodule"]);
    canonical_path(&parent).unwrap()
}

/// A submodule deinitialized (its clone left in `.git/modules`), then a file of the user's saved
/// in its folder under the name of one it tracks: *Initialize and Open This Submodule* runs `git
/// submodule update --init`, which checks the submodule out over it. The user's text is gone,
/// with no question and nothing in the bin; the status bar says only "Initialized".
#[test]
fn finding_initialize_and_open_writes_over_a_users_file_named_like_a_tracked_one() {
    run_isolated!(
        "finding_initialize_and_open_writes_over_a_users_file_named_like_a_tracked_one",
        |area| {
            let parent = parent_with_submodule(area);
            git(&parent, &["submodule", "deinit", "-q", "-f", "deps/lib"]);
            assert!(parent.join(".git/modules/deps/lib").is_dir());
            fs::write(parent.join("deps/lib/lib.txt"), "my own notes\n").unwrap();
            fs::write(parent.join("change.txt"), "a change\n").unwrap();
            let mut d = Driver::open(&parent);
            d.run_until("the submodule, not checked out", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.submodules
                        .iter()
                        .any(|s| s.path == "deps/lib" && !s.initialized)
                })
            });
            d.settle();
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E256} Initialize and Open This Submodule");
            d.run_until("the submodule checked out", |_| {
                parent.join("deps/lib/.git").exists()
            });
            d.settle();
            // No question was asked, and the user's text was replaced by the tracked one.
            assert_eq!(d.dialog_title(), None);
            assert_eq!(
                fs::read_to_string(parent.join("deps/lib/lib.txt")).unwrap(),
                "v1\n",
                "the user's lib.txt was written over"
            );
        }
    );
}

/// The arrow of a changes section, focused with the keyboard: Space closes it and Enter opens it
/// again, and neither stages the file shown (Space's shortcut stays out while a widget has the
/// keyboard).
#[test]
fn held_a_focused_section_arrow_toggles_with_space_and_enter() {
    run_isolated!(
        "held_a_focused_section_arrow_toggles_with_space_and_enter",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open_with(&repo, |app| app.inspector_state.tree_mode = false);
            d.run_until("an unstaged file", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.unstaged.is_empty())
            });
            d.settle();
            d.click_label("b.txt");
            d.settle();
            let rows = d.count_text("b.txt");
            let id = egui::Id::unique(crate::inspector::UNSTAGED_SECTION).with("disclosure");
            d.ctx.memory_mut(|m| m.request_focus(id));
            d.step(Vec::new());
            d.key(Key::Space, Modifiers::NONE);
            for _ in 0..30 {
                d.step(Vec::new());
            }
            d.settle();
            assert_eq!(
                d.ctx.data_mut(|data| data
                    .get_persisted::<bool>(egui::Id::unique(crate::inspector::UNSTAGED_SECTION))),
                Some(false),
                "Space closed Unstaged"
            );
            assert!(d.count_text("b.txt") < rows, "its rows went");
            assert!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"])
                    .trim()
                    .is_empty(),
                "Space staged nothing"
            );
            d.ctx.memory_mut(|m| m.request_focus(id));
            d.step(Vec::new());
            d.key(Key::Enter, Modifiers::NONE);
            for _ in 0..30 {
                d.step(Vec::new());
            }
            d.settle();
            assert_eq!(d.count_text("b.txt"), rows, "Enter opened it again");
        }
    );
}

/// Unstaged closed in one repository stays closed after switching to another tab and back.
#[test]
fn held_a_closed_section_stays_closed_across_a_repository_switch() {
    run_isolated!(
        "held_a_closed_section_stays_closed_across_a_repository_switch",
        |area| {
            let repo = fixture_repo(area);
            let other_area = area.join("other");
            fs::create_dir_all(&other_area).unwrap();
            let other = fixture_repo(&other_area);
            let mut d = Driver::open_with(&repo, |app| app.inspector_state.tree_mode = false);
            d.settle();
            let id = egui::Id::unique(crate::inspector::UNSTAGED_SECTION);
            let title = d
                .texts
                .iter()
                .find(|t| t.text.starts_with("Unstaged Files"))
                .map(|t| t.center)
                .expect("Unstaged title");
            d.click(title);
            for _ in 0..30 {
                d.step(Vec::new());
            }
            d.settle();
            assert_eq!(d.ctx.data_mut(|m| m.get_persisted::<bool>(id)), Some(false));
            d.app.open_repository(other.display().to_string());
            d.settle();
            d.app.switch_to_repo_tab(0);
            d.settle();
            assert_eq!(d.ctx.data_mut(|m| m.get_persisted::<bool>(id)), Some(false));
            assert!(!d.has("b.txt"), "{:?}", d.visible_labels());
        }
    );
}
