//! Submodules and worktrees managed from their sidebar rows: the state each submodule row shows
//! (uncommitted changes, commits ahead and behind, not checked out), the row's `⋮` menu, *Edit
//! Submodule*, *Discard Submodule Changes*, *Delete Submodule*, the palette's second steps, and
//! a worktree removed with its branch.

use super::*;
use crate::modals::command_palette::{PaletteCommand, PaletteMode, PickKind};

/// A library with two commits on `main` and a parent recording its first one at `deps/lib`,
/// with a change in the parent's working tree (the driver waits for one). Local submodules are
/// allowed for every git of the test (its `HOME` is the area).
pub(super) struct Fixture {
    library: PathBuf,
    pub(super) parent: PathBuf,
    first: String,
    second: String,
}

pub(super) fn fixture(area: &Path) -> Fixture {
    git(
        area,
        &["config", "--global", "protocol.file.allow", "always"],
    );
    git(
        area,
        &["config", "--global", "user.name", "CtrlGit Submodule E2E"],
    );
    git(
        area,
        &["config", "--global", "user.email", "ui-e2e@example.invalid"],
    );
    git(area, &["config", "--global", "core.autocrlf", "false"]);
    let library = area.join("library");
    fs::create_dir_all(&library).unwrap();
    git(&library, &["init", "-q", "-b", "main"]);
    fs::write(library.join("lib.txt"), "v1\n").unwrap();
    git(&library, &["add", "lib.txt"]);
    git(&library, &["commit", "-qm", "lib v1"]);
    let first = head_hash(&library);
    fs::write(library.join("lib.txt"), "v2\n").unwrap();
    git(&library, &["commit", "-qam", "lib v2"]);
    let second = head_hash(&library);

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
    Fixture {
        library,
        parent,
        first,
        second,
    }
}

fn submodule<'a>(app: &'a CtrlGitApp, path: &str) -> Option<&'a ctrlgit_core::types::Submodule> {
    app.repo_state
        .as_ref()?
        .submodules
        .iter()
        .find(|s| s.path == path)
}

/// The part of a submodule's row left of its middle, where its two icons are.
fn row_icons_area(d: &Driver, path: &str) -> Rect {
    let row = d
        .widget_matches(&format!("Submodule {path}"))
        .first()
        .map(|w| w.rect)
        .unwrap_or_else(|| panic!("no row for {path}: {:?}", d.visible_labels()));
    Rect::from_min_max(row.min, pos2(row.min.x + 40.0, row.max.y))
}

/// The window loses the focus and gets it back, as after editing in another program: the
/// refresh that follows reads the submodules whatever their interval.
fn refocused_until(d: &mut Driver, what: &str, done: impl Fn(&CtrlGitApp) -> bool) {
    d.step_with(Vec::new(), |raw| raw.focused = false);
    d.step_with(Vec::new(), |raw| raw.focused = true);
    d.run_until(what, done);
    d.settle();
}

#[test]
fn e2e_a_submodule_row_shows_its_changes_and_its_commits_ahead_and_behind() {
    run_isolated!(
        "e2e_a_submodule_row_shows_its_changes_and_its_commits_ahead_and_behind",
        |area| {
            let f = fixture(area);
            let sub = f.parent.join("deps/lib");
            // An interval no tick of the test reaches: the read below comes from the window
            // coming back, not from the time (5 s by default, which a slow machine can reach).
            let mut config = test_config();
            config.submodules_status_interval_seconds = 3600;
            let mut d = Driver::open_with_config(&f.parent, config);
            d.settle();
            assert!(d.has("SUBMODULES"));
            let check = Codicon::Check.glyph();
            let dirty = Codicon::Refresh.glyph();
            let warning = Codicon::Warning.glyph();
            assert!(
                d.icon_in(check, row_icons_area(&d, "deps/lib")),
                "a clean submodule has its check"
            );
            assert!(d.icon_in(Codicon::Stack.glyph(), row_icons_area(&d, "deps/lib")));

            // Uncommitted work inside: not read by an idle refresh before its interval...
            fs::write(sub.join("lib.txt"), "edited\n").unwrap();
            fs::write(sub.join("new.txt"), "new\n").unwrap();
            d.app.refresh_incremental();
            d.run_until("the idle refresh", |app| !app.is_refreshing);
            d.settle();
            assert_eq!(submodule(&d.app, "deps/lib").unwrap().changes, Some(0));
            // ...but when the window comes back: the orange arrows, no commit moved.
            refocused_until(&mut d, "the submodule's changes", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.changes == Some(1))
            });
            assert!(d.icon_in(dirty, row_icons_area(&d, "deps/lib")));
            assert!(!d.icon_in(check, row_icons_area(&d, "deps/lib")));
            let s = submodule(&d.app, "deps/lib").unwrap().clone();
            assert_eq!(s.untracked, Some(1));
            let tip = crate::sidebar::submodule_tooltip(&s, true);
            assert!(tip.contains("1 changed file(s), 1 untracked"), "{tip}");

            // One commit ahead.
            git(&sub, &["checkout", "--", "lib.txt"]);
            fs::remove_file(sub.join("new.txt")).unwrap();
            git(&sub, &["checkout", "-q", &f.second]);
            refocused_until(&mut d, "one commit ahead", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.ahead == Some(1) && !s.is_dirty())
            });
            assert!(d.has("1\u{2191}"), "{:?}", d.visible_labels());
            assert!(d.icon_in(check, row_icons_area(&d, "deps/lib")));

            // Recorded at the second, checked out at the first with a commit of its own: one
            // ahead and one behind.
            git(&f.parent, &["add", "deps/lib"]);
            git(&f.parent, &["commit", "-qm", "lib v2"]);
            git(&sub, &["checkout", "-q", &f.first]);
            fs::write(sub.join("local.txt"), "local\n").unwrap();
            git(&sub, &["add", "local.txt"]);
            git(
                &sub,
                &[
                    "-c",
                    "user.name=T",
                    "-c",
                    "user.email=t@e.invalid",
                    "commit",
                    "-qm",
                    "local",
                ],
            );
            d.app.refresh_state();
            d.run_until("ahead and behind", |app| {
                submodule(app, "deps/lib")
                    .is_some_and(|s| s.ahead == Some(1) && s.behind == Some(1))
            });
            d.settle();
            assert!(d.has("1\u{2191} 1\u{2193}"), "{:?}", d.visible_labels());

            // Not checked out: a clone without its submodules.
            let clone = area.join("clone");
            git(area, &["clone", "-q", f.parent.to_str().unwrap(), "clone"]);
            fs::write(clone.join("working.txt"), "x\n").unwrap();
            let mut d = Driver::open(&clone);
            d.settle();
            assert!(d.icon_in(warning, row_icons_area(&d, "deps/lib")));
            assert!(submodule(&d.app, "deps/lib").is_some_and(|s| !s.initialized));
            assert!(d.layout_problems().is_empty(), "{:?}", d.layout_problems());

            // How often it is read is set in Settings, reached from the palette.
            d.app
                .execute_palette_command(PaletteCommand::OpenSubmodulesSettings);
            d.settle();
            assert!(d.has("Show submodule status"), "{:?}", d.visible_labels());
            assert!(d.has("Check submodules for changes every"));
        }
    );
}

#[test]
fn e2e_the_submodule_menu_button_discards_its_changes_after_saying_what_goes() {
    run_isolated!(
        "e2e_the_submodule_menu_button_discards_its_changes_after_saying_what_goes",
        |area| {
            let f = fixture(area);
            let sub = f.parent.join("deps/lib");
            git(&sub, &["checkout", "-q", &f.second]);
            fs::write(sub.join("lib.txt"), "edited\n").unwrap();
            fs::write(sub.join("scratch.txt"), "untracked\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.settle();
            d.run_until("the submodule's state", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.is_dirty() && s.is_moved())
            });
            d.settle();

            // The palette offers the discard now, and lists the submodule.
            assert_eq!(
                PaletteCommand::DiscardSubmoduleChanges.unavailable(&d.app.palette_context()),
                None
            );

            d.click_label("Submodule actions: deps/lib");
            d.settle();
            for entry in [
                "\u{E08A} Discard Submodule Changes\u{2026}",
                "\u{E094} Update deps/lib",
                "\u{E3B4} Edit deps/lib\u{2026}",
                "\u{E256} Open This Submodule",
                "\u{E4A6} Delete This Submodule\u{2026}",
            ] {
                assert!(d.has(entry), "{entry}: {:?}", d.visible_labels());
            }
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            d.settle();
            d.run_until("what would be discarded", |app| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some()
                )
            });
            d.settle();
            assert!(d.has("Put submodule 'deps/lib' back as this repository records it?"));
            assert!(d.has("    lib.txt"), "{:?}", d.visible_labels());
            assert!(d.has("    scratch.txt"));
            let short_second = &f.second[..7];
            let short_first = &f.first[..7];
            assert!(d.has_text_starting_with(&format!(
                "Its HEAD goes from {short_second} back to {short_first}"
            )));
            let untracked = "Also delete its 1 untracked file(s) and folder(s)";
            assert_eq!(
                d.toggled(untracked),
                Some(false),
                "untracked files are kept by default"
            );

            // Cancel touches nothing.
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(head_hash(&sub), f.second);

            // Again, this time with the untracked file.
            d.context_click_label("Submodule deps/lib");
            d.settle();
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            d.run_until("what would be discarded", |app| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some()
                )
            });
            d.settle();
            d.click_label(untracked);
            d.settle();
            d.click_label("Discard Submodule Changes");
            d.run_until("the submodule back at its recorded commit", |app| {
                submodule(app, "deps/lib")
                    .is_some_and(|s| !s.is_dirty() && !s.is_moved() && s.untracked == Some(0))
            });
            assert_eq!(head_hash(&sub), f.first);
            assert_eq!(fs::read_to_string(sub.join("lib.txt")).unwrap(), "v1\n");
            assert!(!sub.join("scratch.txt").exists());
            assert_eq!(
                PaletteCommand::DiscardSubmoduleChanges.unavailable(&d.app.palette_context()),
                Some("Every submodule is at its recorded commit with no uncommitted changes")
            );
        }
    );
}

/// Code review 2026-11-25, M23: the discard read the submodule again when clicked and did what
/// it found, a commit made meanwhile included (its HEAD moved off it, onto no branch). It does
/// what its dialog showed or nothing, and says to look again.
#[test]
fn e2e_discard_submodule_does_only_what_its_dialog_said() {
    run_isolated!(
        "e2e_discard_submodule_does_only_what_its_dialog_said",
        |area| {
            let f = fixture(area);
            let sub = f.parent.join("deps/lib");
            fs::write(sub.join("lib.txt"), "edited\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.run_until("the submodule's state", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.is_dirty())
            });
            d.settle();
            d.context_click_label("Submodule deps/lib");
            d.settle();
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            d.run_until("what would be discarded", |app| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some()
                )
            });
            d.settle();
            assert!(d.has("    lib.txt"), "{:?}", d.visible_labels());
            assert!(!d.has_text_starting_with("Its HEAD goes"));

            // Meanwhile, in a terminal: a commit on the submodule's detached HEAD.
            fs::write(sub.join("other.txt"), "work\n").unwrap();
            git(&sub, &["add", "other.txt"]);
            git(&sub, &["commit", "-qm", "work committed in the submodule"]);
            let committed = head_hash(&sub);
            d.click_label("Discard Submodule Changes");
            d.run_until("the discard", jobs_and_their_refresh_done);
            d.settle();
            assert_eq!(
                head_hash(&sub),
                committed,
                "the HEAD moved off a commit never shown"
            );
            assert_eq!(fs::read_to_string(sub.join("lib.txt")).unwrap(), "edited\n");
            let said = status_text(&d.app);
            assert!(
                said.contains("has changed since")
                    && said.contains("Open Discard Submodule Changes again"),
                "{said}"
            );
        }
    );
}

#[test]
fn e2e_edit_submodule_saves_its_url_branch_and_path() {
    run_isolated!("e2e_edit_submodule_saves_its_url_branch_and_path", |area| {
        let f = fixture(area);
        let mirror = area.join("mirror");
        git(
            area,
            &["clone", "-q", f.library.to_str().unwrap(), "mirror"],
        );
        let mut d = Driver::open(&f.parent);
        d.settle();

        d.context_click_label("Submodule deps/lib");
        d.settle();
        d.click_label("\u{E3B4} Edit deps/lib\u{2026}");
        d.settle();
        assert_eq!(d.dialog_title().as_deref(), Some("Edit Submodule"));
        assert!(d.has("Save Changes"));
        let short_first = &f.first[..7];
        assert!(
            d.has_text_starting_with(&format!("At the recorded commit {short_first}")),
            "{:?}",
            d.visible_labels()
        );

        // The URL field has the keys when the dialog opens: replace it.
        d.key(Key::A, Modifiers::COMMAND);
        d.type_text(mirror.to_str().unwrap());
        d.click_label("Branch to follow (blank: the remote's default)");
        d.type_text("main");
        d.click_label("Path");
        d.key(Key::A, Modifiers::COMMAND);
        d.type_text("third_party/lib");
        d.settle();
        assert!(d.has("Saved to .gitmodules (a move is staged with it): commit it to share it."));
        d.click_label("Save Changes");
        d.run_until("the submodule moved, with its URL and branch", |app| {
            submodule(app, "third_party/lib").is_some_and(|s| {
                s.url == mirror.to_str().unwrap() && s.branch.as_deref() == Some("main")
            })
        });
        let gitmodules = fs::read_to_string(f.parent.join(".gitmodules")).unwrap();
        assert!(
            gitmodules.contains("path = third_party/lib"),
            "{gitmodules}"
        );
        assert!(gitmodules.contains("branch = main"), "{gitmodules}");
        assert!(f.parent.join("third_party/lib/lib.txt").exists());
        assert_eq!(
            git_stdout(
                &f.parent.join("third_party/lib"),
                &["remote", "get-url", "origin"]
            )
            .trim(),
            mirror.to_str().unwrap()
        );

        // An empty URL or a path taken can't be saved, and say why.
        d.app.open_edit_submodule("third_party/lib");
        d.settle();
        d.key(Key::A, Modifiers::COMMAND);
        d.key(Key::Delete, Modifiers::NONE);
        d.settle();
        assert!(d.has("The URL can't be empty"), "{:?}", d.visible_labels());
        d.click_label("Close");
        d.settle();
        assert!(d.app.prompt_modal.is_none());
    });
}

#[test]
fn e2e_a_submodule_not_checked_out_is_initialized_from_the_palette_and_edit() {
    run_isolated!(
        "e2e_a_submodule_not_checked_out_is_initialized_from_the_palette_and_edit",
        |area| {
            let f = fixture(area);
            let clone = area.join("clone");
            git(area, &["clone", "-q", f.parent.to_str().unwrap(), "clone"]);
            fs::write(clone.join("working.txt"), "x\n").unwrap();
            let mut d = Driver::open(&clone);
            d.settle();

            d.app.execute_palette_command(PaletteCommand::EditSubmodule);
            d.settle();
            assert_eq!(d.app.command_palette.mode, PaletteMode::Pick);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::EditSubmodule)
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Edit Submodule"));
            assert!(d.has_text_starting_with(&format!(
                "{} This submodule is not checked out yet.",
                Codicon::Warning.glyph()
            )));
            d.click_label("Initialize");
            d.run_until("the submodule checked out", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.initialized && !s.is_moved())
            });
            assert_eq!(head_hash(&clone.join("deps/lib")), f.first);
        }
    );
}

#[test]
fn e2e_delete_submodule_takes_it_out_and_stages_the_change() {
    run_isolated!(
        "e2e_delete_submodule_takes_it_out_and_stages_the_change",
        |area| {
            let f = fixture(area);
            fs::write(f.parent.join("deps/lib/lib.txt"), "dirty\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.settle();
            d.run_until("the submodule's changes", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.is_dirty())
            });
            d.app
                .execute_palette_command(PaletteCommand::DeleteSubmodule);
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Delete Submodule"));
            // What it holds is read when the dialog opens, from the files.
            d.run_until("what the submodule holds", |app| app.reads_pending == 0);
            d.settle();
            let drawn = d.visible_labels().join("\n");
            assert!(
                drawn.lines().any(|line| line.starts_with(&format!(
                    "{} What no commit holds goes with its folder, ",
                    Codicon::Warning.glyph()
                )) && line
                    .contains(": 1 changed and 0 untracked file(s)")),
                "{drawn}"
            );
            assert_eq!(d.toggled("Also delete its clone"), Some(false));
            d.click_label("Delete Submodule");
            d.run_until("the submodule gone", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.submodules.is_empty())
            });
            let staged = git_stdout(&f.parent, &["diff", "--cached", "--name-status"]);
            assert!(staged.contains("D\tdeps/lib"), "{staged}");
            assert!(
                f.parent.join(".git/modules/deps/lib").is_dir(),
                "the clone is kept"
            );
        }
    );
}

/// Review 2026-11-20, section 4 (phase 6): `git submodule deinit -f` deletes a submodule's
/// folder whatever `submodule.<name>.ignore` says, and the refresh does not look inside one set
/// to `dirty`: the confirmation reads what it holds from the files when it opens, and says what
/// is lost. Before, it said nothing and the change went with the folder.
#[test]
fn e2e_deleting_a_submodule_set_to_ignore_its_changes_still_says_what_is_lost() {
    run_isolated!(
        "e2e_deleting_a_submodule_set_to_ignore_its_changes_still_says_what_is_lost",
        |area| {
            let f = fixture(area);
            git(&f.parent, &["config", "submodule.deps/lib.ignore", "dirty"]);
            fs::write(f.parent.join("deps/lib/lib.txt"), "dirty\n").unwrap();
            fs::write(f.parent.join("deps/lib/notes.txt"), "mine\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.run_until("the submodule", |app| submodule(app, "deps/lib").is_some());
            d.settle();
            assert!(
                submodule(&d.app, "deps/lib").is_some_and(|s| s.changes.is_none()),
                "the refresh does not look inside: the precondition of this test"
            );
            d.app.open_delete_submodule("deps/lib");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Delete Submodule"));
            d.run_until("what the submodule holds", |app| app.reads_pending == 0);
            d.settle();
            let drawn = d.visible_labels().join("\n");
            assert!(
                drawn.lines().any(|line| line.starts_with(&format!(
                    "{} What no commit holds goes with its folder, ",
                    Codicon::Warning.glyph()
                )) && line
                    .ends_with(": 1 changed and 1 untracked file(s).")),
                "{drawn}"
            );
            // Named, as *Discard Submodule Changes…* names them (Windows verification of
            // 2026-12-02).
            for name in ["lib.txt", "notes.txt"] {
                assert!(
                    drawn.lines().any(|line| line.trim() == name),
                    "{name}: {drawn}"
                );
            }
            d.click_label("Cancel");
            assert!(f.parent.join("deps/lib/notes.txt").is_file());
        }
    );
}

#[test]
fn e2e_a_worktree_is_removed_with_its_branch_from_its_menu_button() {
    run_isolated!(
        "e2e_a_worktree_is_removed_with_its_branch_from_its_menu_button",
        |area| {
            let repo = fixture_repo(area);
            let linked = area.join("wt-feature");
            git(
                &repo,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "-b",
                    "feature",
                    linked.to_str().unwrap(),
                ],
            );
            let mut d = Driver::open(&repo);
            d.settle();
            assert!(d.has("WORKTREES"));
            assert!(d.has("Worktree feature"), "{:?}", d.visible_labels());
            assert!(d.has_text_starting_with("feature  \u{E24A} wt-feature"));
            assert!(d.icon_in(
                Codicon::House.glyph(),
                d.widget_matches("Worktree main")[0].rect
            ));
            assert!(d.icon_in(
                Codicon::Tree.glyph(),
                d.widget_matches("Worktree feature")[0].rect
            ));

            // The one open here can't be removed from its menu.
            d.context_click_label("Worktree main");
            d.settle();
            assert!(!d.has("\u{E4A6} Remove This Worktree\u{2026}"));
            assert!(d.has("\u{E24A} Reveal in File Manager"));
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            d.click_label("Worktree actions: feature");
            d.settle();
            for entry in [
                "\u{E256} Open This Worktree",
                "\u{E3D4} Open Worktree in New Tab",
                "\u{E4A6} Remove This Worktree\u{2026}",
                "Remove Worktree and Delete 'feature'\u{2026}",
                "\u{E308} Lock This Worktree\u{2026}",
            ] {
                assert!(d.has(entry), "{entry}: {:?}", d.visible_labels());
            }
            assert!(
                !d.has("Remove Worktree and Delete 'feature' (Local & Remote)\u{2026}"),
                "no upstream, no remote deletion"
            );
            d.click_label("Remove Worktree and Delete 'feature'\u{2026}");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Remove Worktree"));
            assert_eq!(
                d.toggled("Also delete branch 'feature' (only if merged, as git branch -d)"),
                Some(true)
            );
            // Its button is off until what goes with it is read.
            d.run_until("what goes to be read", |app| {
                matches!(&app.prompt_modal, Some(PromptModal::RemoveWorktree(form)) if !form.loss.waits())
            });
            d.settle();
            d.click_label("Remove Worktree and Branch");
            d.run_until("the worktree and its branch gone", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.worktrees.len() == 1 && !r.branches.iter().any(|b| b.name == "feature")
                })
            });
            assert!(!linked.exists());
            assert_eq!(
                PaletteCommand::RemoveWorktree.unavailable(&d.app.palette_context()),
                Some("No linked worktree other than the one open")
            );
        }
    );
}

/// A submodule opened from its parent, its file edited in the editor, staged and committed,
/// with git's file system monitor on in the submodule and missing the edit, as the daemon did
/// in a submodule on Windows: `git add` did nothing there, the file stayed unstaged under
/// CtrlGit's eyes and the commit left it out. The monitor is a hook that never reports a change.
#[test]
fn e2e_a_commit_in_an_opened_submodule_is_made_there() {
    run_isolated!(
        "e2e_a_commit_in_an_opened_submodule_is_made_there",
        |area| {
            let f = fixture(area);
            let sub = f.parent.join("deps/lib");
            git(&sub, &["checkout", "-q", "-b", "work"]);
            let hook = area.join("fsmonitor-hook");
            fs::write(&hook, "#!/bin/sh\nprintf 'token\\0'\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
            }
            let hook = hook.to_string_lossy().replace('\\', "/");
            git(&sub, &["config", "core.fsmonitor", &hook]);
            // Written a while ago, as files usually are ("racy git" checks a file as new as the
            // index whatever the monitor says).
            fs::File::options()
                .write(true)
                .open(sub.join("lib.txt"))
                .and_then(|file| {
                    file.set_modified(
                        std::time::SystemTime::now() - std::time::Duration::from_secs(60),
                    )
                })
                .unwrap();
            git(&sub, &["status", "--porcelain"]);
            git(
                &sub,
                &["update-index", "--fsmonitor-valid", "--", "lib.txt"],
            );
            // The monitor's commands are the submodule's: both repositories trusted.
            let trusted = [&f.parent, &sub]
                .iter()
                .map(|repo| {
                    ctrlgit_core::trust::trust_key(repo.to_str().unwrap()).expect("a repository")
                })
                .collect();
            let mut d = Driver::open_with_config(
                &f.parent,
                CtrlGitConfig {
                    trusted_repositories: trusted,
                    ..CtrlGitConfig::default()
                },
            );
            d.settle();
            let ctx = d.ctx.clone();
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::OpenSubmodule(sub.to_string_lossy().to_string()),
            );
            d.run_until("the submodule open", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.parent_repo.is_some())
            });
            d.settle();
            fs::write(sub.join("lib.txt"), "edited in the submodule\n").unwrap();
            refocused_until(&mut d, "the change in the submodule", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.unstaged.is_empty())
            });
            d.click_label("Changes");
            d.click_label("lib.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("edited in the submodule"))
            });
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle();
            d.app.editors.get_mut("lib.txt").expect("the editor").text =
                "edited in the submodule\nand in its editor\n".into();
            d.key(Key::S, Modifiers::COMMAND);
            d.settle();
            d.click_label("Stage all");
            d.run_until("the change to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty())
            });
            d.click_label(&crate::inspector::commit_message_hint());
            d.type_text("test");
            d.click_label("Commit changes to 1 file");
            d.run_until("the commit", |app| {
                app.local_jobs_pending == 0
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.working.staged.is_empty() && r.working.unstaged.is_empty()
                    })
            });
            assert_eq!(
                git_stdout(&sub, &["log", "-1", "--format=%s"]).trim(),
                "test"
            );
            assert_eq!(
                git_stdout(&sub, &["show", "HEAD:lib.txt"]),
                "edited in the submodule\nand in its editor\n"
            );
            assert_eq!(d.app.inspector_state.commit_message, "");
        }
    );
}

/// Waits until the list and the sidebar both show `deps/lib` at `head`, and `extra` listed too.
/// The window regains focus first: a change made only inside the submodule wakes no watcher of
/// the parent.
fn listed_at(d: &mut Driver, head: &str, extra: Option<&str>) {
    refocused_until(d, "the submodule listed and read at its commit", |app| {
        app.repo_state.as_ref().is_some_and(|r| {
            let listed = |path: &str| r.working.unstaged.iter().any(|file| file.path == path);
            listed("deps/lib")
                && extra.is_none_or(listed)
                && r.submodules
                    .iter()
                    .any(|s| s.path == "deps/lib" && s.head.as_deref() == Some(head))
        })
    });
}

/// Case 42 (docs/reviews/GIT_SEMANTICS_AUDIT.md): `git restore` and `git checkout -- .` leave a
/// submodule at another commit and exit 0. Discard of the file, *Discard all* of the unstaged
/// list and the graph's *Discard all changes* put it back at the commit this repository
/// records, as git clients usually do; the question says so first, and that
/// the submodule does not go to the bin.
#[test]
fn e2e_discard_and_discard_all_put_a_submodule_at_another_commit_back() {
    run_isolated!(
        "e2e_discard_and_discard_all_put_a_submodule_at_another_commit_back",
        |area| {
            let f = fixture(area);
            let sub = f.parent.join("deps/lib");
            git(&sub, &["checkout", "-q", &f.second]);
            let mut d = Driver::open(&f.parent);
            listed_at(&mut d, &f.second, None);
            d.click_label("Changes");
            d.settle();

            // Discard of the file: the question names the submodule and what happens to it.
            d.click_label("Discard changes… deps/lib");
            d.settle();
            let note = format!(
                "Submodule 'deps/lib' goes back to the commit this repository records (not to \
                 the {}); with commits on no branch, or when going back would write over what \
                 no commit holds (an ignored file, a repository of its own) or needs a fetch \
                 first, it stays where it is, and the status bar says so.",
                ctrlgit_core::trash::bin_name()
            );
            assert!(d.has_text_starting_with(&note), "{:?}", d.visible_labels());
            d.click_label("Discard changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(status.starts_with("Discarded 1 file(s)"), "{status}");
            assert!(!super::super::is_failure_status(&status), "{status}");
            assert_eq!(head_hash(&sub), f.first);
            assert_eq!(
                git_stdout(&f.parent, &["status", "--porcelain", "--", "deps/lib"]),
                ""
            );

            // Discard all of the unstaged list, with a file of the parent.
            git(&sub, &["checkout", "-q", &f.second]);
            fs::write(f.parent.join("README.md"), "# parent, edited\n").unwrap();
            listed_at(&mut d, &f.second, Some("README.md"));
            let files = d
                .app
                .repo_state
                .as_ref()
                .map(|r| r.working.unstaged.clone())
                .unwrap_or_default();
            let count = files.len();
            d.app
                .request_destructive(DestructiveAction::DiscardUnstaged(files));
            d.settle();
            assert!(d.has_text_starting_with(&note), "{:?}", d.visible_labels());
            d.click_label("Discard unstaged changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(
                status.starts_with(&format!(
                    "Discarded the unstaged changes of {count} file(s)"
                )),
                "{status}"
            );
            assert!(!super::super::is_failure_status(&status), "{status}");
            assert_eq!(head_hash(&sub), f.first);
            assert_eq!(
                fs::read_to_string(f.parent.join("README.md")).unwrap(),
                "# parent\n"
            );

            // The graph's Discard all changes.
            git(&sub, &["checkout", "-q", &f.second]);
            fs::write(f.parent.join("README.md"), "# parent, edited\n").unwrap();
            listed_at(&mut d, &f.second, Some("README.md"));
            let action = d.app.discard_all_action();
            d.app.request_destructive(action);
            d.settle();
            assert!(d.has_text_starting_with(&note), "{:?}", d.visible_labels());
            d.click_label("Discard all changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Discarded all working tree changes"),
                "{status}"
            );
            assert!(!super::super::is_failure_status(&status), "{status}");
            assert_eq!(head_hash(&sub), f.first);
            assert_eq!(git_stdout(&f.parent, &["status", "--porcelain"]), "");
        }
    );
}

/// What Discard leaves of a submodule is said, never "Discarded": one at another commit with
/// uncommitted changes stays there (git would carry them onto the other commit or refuse), the
/// question says so first and the status bar says why after
/// (docs/reviews/GIT_SEMANTICS_AUDIT.md, 41 and 42). Alone, its Discard opens *Discard Submodule
/// Changes…* instead of asking, then failing (code review 2026-11-25, B20).
#[test]
fn e2e_a_discard_git_leaves_undone_says_so_instead_of_discarded() {
    run_isolated!(
        "e2e_a_discard_git_leaves_undone_says_so_instead_of_discarded",
        |area| {
            let f = fixture(area);
            let sub = f.parent.join("deps/lib");
            git(&sub, &["checkout", "-q", &f.second]);
            fs::write(sub.join("lib.txt"), "mine\n").unwrap();
            let mut d = Driver::open(&f.parent);
            listed_at(&mut d, &f.second, None);
            d.run_until("the change inside it read", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.changes == Some(1))
            });

            // Alone: the dialog that shows what it holds and puts it back.
            d.app
                .request_destructive(DestructiveAction::DiscardFiles(vec!["deps/lib".into()]));
            d.settle();
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::DiscardSubmodule(_))),
                "{:?}",
                d.dialog_title()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            // With a file discarded next to it: the question says it stays, the file's discard
            // is said, then the submodule, with why and what puts it back.
            fs::write(f.parent.join("README.md"), "# parent, edited\n").unwrap();
            listed_at(&mut d, &f.second, Some("README.md"));
            d.app
                .request_destructive(DestructiveAction::DiscardFiles(vec![
                    "README.md".into(),
                    "deps/lib".into(),
                ]));
            d.settle();
            assert!(
                d.has_text_starting_with(
                    "Submodule 'deps/lib' has uncommitted changes, so it stays at its commit: \
                     Discard Submodule Changes in its sidebar menu shows them and puts it back."
                ),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Discard changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            // "(in the Trash)" in between: the tests' bin is on.
            assert!(
                status.starts_with("Discarded the other changes")
                    && status.contains(
                        ", but could not put submodule 'deps/lib' back at the commit this \
                         repository records: it has uncommitted changes in 1 file."
                    ),
                "{status}"
            );
            assert!(super::super::is_failure_status(&status), "{status}");
            assert_eq!(
                fs::read_to_string(f.parent.join("README.md")).unwrap(),
                "# parent\n"
            );
            assert_eq!(head_hash(&sub), f.second);
            assert_eq!(fs::read_to_string(sub.join("lib.txt")).unwrap(), "mine\n");
        }
    );
}

/// A submodule at its recorded commit with uncommitted work inside is in the unstaged changes,
/// as `git status` lists it (` M deps/lib`, "modified content"), and its row and panel say
/// where that work goes: Stage stages nothing and says why (git's `add` would do nothing),
/// Discard opens *Discard Submodule Changes*, and the panel offers both ways on.
#[test]
fn e2e_a_submodule_with_work_inside_is_in_the_changes_and_says_what_to_do() {
    run_isolated!(
        "e2e_a_submodule_with_work_inside_is_in_the_changes_and_says_what_to_do",
        |area| {
            let f = fixture(area);
            fs::write(f.parent.join("deps/lib/lib.txt"), "edited\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("the submodule among the changes", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_work_inside_submodule("deps/lib"))
            });
            d.settle();
            assert!(d.has("Stage deps/lib"), "{:?}", d.visible_labels());

            // Stage: no git, the status says why and what to do.
            d.click_label("Stage deps/lib");
            d.settle();
            let status = status_text(&d.app);
            assert!(
                status
                    .starts_with("Nothing staged: 'deps/lib' has its changes inside the submodule"),
                "{status}"
            );
            assert!(
                git_stdout(&f.parent, &["diff", "--cached", "--name-only"])
                    .trim()
                    .is_empty()
            );

            // Stage all stages the parent's own file, and says nothing of the submodule left.
            d.click_label("Stage all");
            d.run_until("working.txt staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.iter().any(|f| f.path == "working.txt"))
            });
            d.run_until("the jobs and their check", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(!status.starts_with("Not staged"), "{status}");
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .unwrap()
                    .working
                    .is_work_inside_submodule("deps/lib")
            );

            // Discard all of a list holding only the submodule: nothing of this repository's to
            // discard, said without asking or running git.
            d.click_discard_all();
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            let status = status_text(&d.app);
            assert!(
                status
                    .starts_with("Nothing was discarded: the changes listed are inside submodules"),
                "{status}"
            );

            // Its panel: the work inside, and the ways on. The row, in the tree of the
            // changes, is its name under `deps` (the sidebar's `deps/lib` opens it). The file view
            // and blame left on from a file selected before don't hide it.
            d.app.diff_file_mode = true;
            d.app.diff_blame_active = true;
            d.click_label("lib");
            d.settle();
            assert!(
                d.has_text_starting_with(
                    "Uncommitted changes inside the submodule (modified content)"
                ),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has(&format!("{} Open Submodule", Codicon::Folder.glyph())));

            // One Discard Submodule Changes… in the diff, the panel's, and it opens the dialog. The
            // header had a second one whose click the panel undid the same frame (user report
            // 2026-11-25: "the button up there does nothing").
            let discard = format!(
                "{} Discard Submodule Changes\u{2026}",
                Codicon::Discard.glyph()
            );
            assert_eq!(
                d.widget_matches(&discard).len(),
                1,
                "{:?}",
                d.visible_labels()
            );
            d.click_label(&discard);
            d.settle();
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::DiscardSubmodule(_))),
                "the panel's button opens the submodule's dialog"
            );
            d.run_until("what the submodule holds", |app| app.reads_pending == 0);
            d.settle();
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            // Discard from the row: the submodule's own dialog, which shows what goes.
            d.click_label("Discard changes… deps/lib");
            d.settle();
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::DiscardSubmodule(_))),
                "{:?}",
                d.app.prompt_modal.is_some()
            );
            d.run_until("what the submodule holds", |app| app.reads_pending == 0);
            d.settle();
            d.click_label("Discard Submodule Changes");
            d.run_until("the submodule clean and gone from the list", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.unstaged.iter().any(|f| f.path == "deps/lib"))
            });
            assert_eq!(
                fs::read_to_string(f.parent.join("deps/lib/lib.txt")).unwrap(),
                "v1\n"
            );
        }
    );
}

/// `lib.git` and `parent.git` (bare), and `parent`, a clone with `lib.git` at `deps/lib`, both
/// pushed; then a commit in the submodule (on its `main`, or on a detached HEAD) recorded by a
/// commit of the parent, neither pushed. Returns the remotes, the parent and that commit.
struct PushFixture {
    lib_remote: PathBuf,
    parent_remote: PathBuf,
    parent: PathBuf,
    commit: String,
}

fn push_fixture(area: &Path, detached: bool) -> PushFixture {
    // The identity, `core.autocrlf` and local submodules, for every git of the test.
    let _ = fixture(area);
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
    git(
        &parent,
        &["remote", "add", "origin", parent_remote.to_str().unwrap()],
    );
    fs::write(parent.join("README.md"), "# parent\n").unwrap();
    git(&parent, &["add", "README.md"]);
    git(&parent, &["commit", "-qm", "parent"]);
    git(
        &parent,
        &[
            "submodule",
            "add",
            "-q",
            lib_remote.to_str().unwrap(),
            "deps/lib",
        ],
    );
    git(&parent, &["commit", "-qm", "add lib"]);
    git(&parent, &["push", "-q", "-u", "origin", "main"]);
    let sub = parent.join("deps/lib");
    if detached {
        git(&sub, &["checkout", "-q", "--detach"]);
    }
    fs::write(sub.join("lib.txt"), "v2\n").unwrap();
    git(&sub, &["commit", "-qam", "lib v2"]);
    let commit = head_hash(&sub);
    git(&parent, &["commit", "-qam", "lib at v2"]);
    fs::write(parent.join("working.txt"), "a change\n").unwrap();
    PushFixture {
        lib_remote,
        parent_remote,
        parent: canonical_path(&parent).expect("canonical"),
        commit,
    }
}

impl PushFixture {
    fn parent_pushed(&self) -> bool {
        git_stdout(&self.parent_remote, &["rev-parse", "main"]).trim() == head_hash(&self.parent)
    }

    fn lib_pushed(&self) -> bool {
        std::process::Command::new("git")
            .arg("-C")
            .arg(&self.lib_remote)
            .args(["cat-file", "-e", &format!("{}^{{commit}}", self.commit)])
            .status()
            .is_ok_and(|status| status.success())
    }
}

fn asking(app: &CtrlGitApp) -> bool {
    matches!(
        app.prompt_modal,
        Some(PromptModal::SubmodulesNotPushed { .. })
    )
}

#[test]
fn e2e_a_push_whose_submodule_commit_is_on_no_remote_asks_first() {
    run_isolated!(
        "e2e_a_push_whose_submodule_commit_is_on_no_remote_asks_first",
        |area| {
            let f = push_fixture(area, false);
            let mut d = Driver::open(&f.parent);
            d.click_label("Push ↑1");
            d.run_until("the question", asking);
            d.settle();
            let named = format!("deps/lib: commit {}", &f.commit[..7]);
            assert!(
                d.has("Submodule Commits Not Pushed")
                    && d.has(&named)
                    && d.has("On its branch 'main', which pushes to 'origin'.")
                    && d.has("Push Submodules First")
                    && d.has("Push Anyway"),
                "{:?}",
                d.visible_labels()
            );
            // Nothing went before the answer, and Esc keeps it so.
            assert!(!f.parent_pushed() && !f.lib_pushed());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert!(!f.parent_pushed() && !f.lib_pushed());

            d.click_label("Push ↑1");
            d.run_until("the question again", asking);
            d.settle();
            d.click_label("Push Submodules First");
            d.run_until("both pushed", |_| f.parent_pushed());
            assert!(f.lib_pushed(), "the submodule went first");
        }
    );
}

/// The question was about `main`; the user checked out another branch before answering. *Push
/// Submodules First* and *Push Anyway* pushed the branch checked out then, which nobody had asked
/// about (code review of 2026-11-25, B24): they push nothing, and say why. Back on `main`, the
/// answer pushes it.
#[test]
fn e2e_the_submodule_question_pushes_only_the_branch_it_asked_about() {
    run_isolated!(
        "e2e_the_submodule_question_pushes_only_the_branch_it_asked_about",
        |area| {
            let f = push_fixture(area, false);
            let mut d = Driver::open(&f.parent);
            let remote_branches =
                || git_stdout(&f.parent_remote, &["branch", "--format=%(refname:short)"]);
            d.click_label("Push ↑1");
            d.run_until("the question", asking);
            d.settle();
            git(&f.parent, &["switch", "-q", "-c", "elsewhere"]);
            let refused =
                "Nothing was pushed: 'main' is no longer checked out. Check it out and push again.";
            d.click_label("Push Submodules First");
            d.run_until("the refusal", |app| {
                !app.git_action_running() && status_text(app).contains(refused)
            });
            assert!(!f.parent_pushed() && !f.lib_pushed(), "nothing pushed");
            assert_eq!(remote_branches().trim(), "main");

            git(&f.parent, &["switch", "-q", "main"]);
            d.app.refresh_after_git_action();
            d.run_until("main seen checked out", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branch.as_deref() == Some("main"))
            });
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the question again", asking);
            d.settle();
            git(&f.parent, &["switch", "-q", "elsewhere"]);
            d.app.status_message = None;
            d.click_label("Push Anyway");
            d.run_until("the refusal again", |app| {
                !app.git_action_running() && status_text(app).contains(refused)
            });
            assert_eq!(
                remote_branches().trim(),
                "main",
                "'elsewhere' was not pushed"
            );
            assert!(!f.parent_pushed());

            git(&f.parent, &["switch", "-q", "main"]);
            d.app.refresh_after_git_action();
            d.run_until("main seen checked out", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branch.as_deref() == Some("main"))
            });
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the question once more", asking);
            d.settle();
            d.click_label("Push Anyway");
            d.run_until("main pushed", |_| f.parent_pushed());
            assert!(!f.lib_pushed());
        }
    );
}

#[test]
fn e2e_push_to_asks_about_a_commit_on_no_branch_and_pushes_anyway_on_request() {
    run_isolated!(
        "e2e_push_to_asks_about_a_commit_on_no_branch_and_pushes_anyway_on_request",
        |area| {
            let f = push_fixture(area, true);
            let mut d = Driver::open(&f.parent);
            d.app.execute_palette_command(PaletteCommand::PushTo);
            d.settle();
            d.click_label("Push to origin/main");
            d.run_until("the question", asking);
            d.settle();
            assert!(
                d.has("On no branch of the submodule, or on several: open the submodule and push the branch that should have it."),
                "{:?}",
                d.visible_labels()
            );
            // No branch to push: Push Submodules First does nothing.
            d.click_label("Push Submodules First");
            d.settle();
            assert!(asking(&d.app));
            d.click_label("Push Anyway");
            d.run_until("the parent pushed", |_| f.parent_pushed());
            assert!(!f.lib_pushed(), "the submodule's commit stays here");
        }
    );
}

#[test]
fn e2e_push_recurse_submodules_set_in_settings_lets_git_push_the_submodule() {
    run_isolated!(
        "e2e_push_recurse_submodules_set_in_settings_lets_git_push_the_submodule",
        |area| {
            let f = push_fixture(area, false);
            let mut d = Driver::open(&f.parent);
            d.app
                .execute_palette_command(PaletteCommand::OpenIdentitySettings);
            d.app.settings_state.search_query = "recurseSubmodules".into();
            d.run_until("push.recurseSubmodules read for the card", |app| {
                app.settings_state.git_config.is_some()
            });
            d.settle();
            assert!(
                d.has("Submodules on Push (push.recurseSubmodules)"),
                "{:?}",
                d.visible_labels()
            );
            let this_repository = d
                .widget_matches("on-demand")
                .into_iter()
                .filter(|widget| widget.role == Role::RadioButton)
                .min_by(|a, b| a.center.y.total_cmp(&b.center.y))
                .expect("the repository's on-demand")
                .center;
            d.click(this_repository);
            // Never a git reading the file while the job's writes it: Windows can refuse it.
            d.run_until("push.recurseSubmodules written by its job", |app| {
                app.settings_state.feedback_message.is_some()
            });
            assert_eq!(
                git_stdout(
                    &f.parent,
                    &["config", "--local", "--default=", "push.recurseSubmodules"],
                )
                .trim(),
                "on-demand"
            );

            // git decides now: no question, and it pushes the submodule itself.
            d.app.execute_palette_command(PaletteCommand::Push);
            d.run_until("the parent pushed", |_| f.parent_pushed());
            assert!(!asking(&d.app));
            assert!(f.lib_pushed());
        }
    );
}

#[test]
fn e2e_a_refused_submodule_push_is_never_taken_for_this_repositorys() {
    run_isolated!(
        "e2e_a_refused_submodule_push_is_never_taken_for_this_repositorys",
        |area| {
            let f = push_fixture(area, false);
            // Someone else pushed to the submodule's remote meanwhile.
            let seed = area.join("seed");
            fs::write(seed.join("other.txt"), "x\n").unwrap();
            git(&seed, &["add", "other.txt"]);
            git(&seed, &["commit", "-qm", "theirs"]);
            git(
                &seed,
                &["push", "-q", f.lib_remote.to_str().unwrap(), "main"],
            );
            let mut d = Driver::open(&f.parent);
            d.click_label("Push ↑1");
            d.run_until("the question", asking);
            d.settle();
            d.click_label("Push Submodules First");
            d.run_until("the push's answer", |app| {
                matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
                    || status_text(app).contains("failed")
            });
            d.settle();
            // Not the parent's *Push Rejected*: its Pull or Force Push would act here.
            assert!(
                !matches!(d.app.prompt_modal, Some(PromptModal::PushRejected { .. })),
                "{:?}",
                d.app.prompt_modal
            );
            let status = status_text(&d.app);
            assert!(
                status.contains("Pushing a submodule failed")
                    && status.contains("pull there first"),
                "{status}"
            );
            assert!(!f.parent_pushed() && !f.lib_pushed());
        }
    );
}

/// Three levels: a commit of `deps/lib/inner` no remote has, recorded by a commit of `deps/lib`,
/// recorded by the parent. The question names both, the deepest first and said to be recorded
/// by the one above it; *Push Submodules First* pushes `inner`, then `lib`, then the parent, where
/// git's `on-demand` would have pushed `lib` without `inner` (roadmap entry closed by phase 3 of
/// the plan after the review of 2026-11-25).
#[test]
fn e2e_push_submodules_first_names_and_pushes_the_level_below() {
    run_isolated!(
        "e2e_push_submodules_first_names_and_pushes_the_level_below",
        |area| {
            let f = push_fixture(area, false);
            // `inner.git`, added to the library and pushed there; the parent records it.
            let inner_seed = area.join("inner_seed");
            fs::create_dir_all(&inner_seed).unwrap();
            git(&inner_seed, &["init", "-q", "-b", "main"]);
            fs::write(inner_seed.join("inner.txt"), "i1\n").unwrap();
            git(&inner_seed, &["add", "inner.txt"]);
            git(&inner_seed, &["commit", "-qm", "inner i1"]);
            git(area, &["clone", "-q", "--bare", "inner_seed", "inner.git"]);
            let inner_remote = area.join("inner.git");
            let lib = f.parent.join("deps/lib");
            git(
                &lib,
                &[
                    "submodule",
                    "add",
                    "-q",
                    inner_remote.to_str().unwrap(),
                    "inner",
                ],
            );
            git(&lib, &["commit", "-qm", "add inner"]);
            git(&lib, &["push", "-q", "origin", "main"]);
            git(&f.parent, &["commit", "-qm", "lib with inner", "deps/lib"]);
            git(&f.parent, &["push", "-q", "origin", "main"]);
            // Now a commit of `inner`, recorded by `lib`, recorded by the parent: none pushed.
            let inner = lib.join("inner");
            git(&inner, &["checkout", "-q", "main"]);
            fs::write(inner.join("inner.txt"), "i2\n").unwrap();
            git(&inner, &["commit", "-qam", "inner i2"]);
            let inner_commit = head_hash(&inner);
            git(&lib, &["commit", "-qm", "inner at i2", "inner"]);
            let lib_commit = head_hash(&lib);
            git(&f.parent, &["commit", "-qm", "lib at i2", "deps/lib"]);
            let published = |remote: &Path, commit: &str| {
                std::process::Command::new("git")
                    .arg("-C")
                    .arg(remote)
                    .args(["cat-file", "-e", &format!("{commit}^{{commit}}")])
                    .status()
                    .is_ok_and(|status| status.success())
            };

            let mut d = Driver::open(&f.parent);
            d.click_label("Push ↑1");
            d.run_until("the question", asking);
            d.settle();
            let inner_named = format!("deps/lib/inner: commit {}", &inner_commit[..7]);
            let lib_named = format!("deps/lib: commit {}", &lib_commit[..7]);
            assert!(
                d.has(&inner_named)
                    && d.has(&lib_named)
                    && d.has(
                        "On its branch 'main', which pushes to 'origin'. Recorded by submodule \
                         'deps/lib', so pushed before it."
                    ),
                "{:?}",
                d.visible_labels()
            );
            assert!(!published(&inner_remote, &inner_commit));
            assert!(!published(&f.lib_remote, &lib_commit));

            d.click_label("Push Submodules First");
            d.run_until("all three pushed", |_| f.parent_pushed());
            assert!(published(&inner_remote, &inner_commit), "inner went first");
            assert!(published(&f.lib_remote, &lib_commit));
        }
    );
}

/// A pull that changes a submodule's URL in `.gitmodules` leaves git on the old one until
/// `git submodule sync`: the status bar says so after the pull, the row shows it, *Edit
/// Submodule* says which URL is which with *Sync URL* beside them, and the palette's second step
/// offers only the submodules that differ.
#[test]
fn e2e_a_pulled_submodule_url_is_said_and_synced_in_one_click() {
    run_isolated!(
        "e2e_a_pulled_submodule_url_is_said_and_synced_in_one_click",
        |area| {
            let f = fixture(area);
            let work = area.join("work");
            git(
                area,
                &[
                    "clone",
                    "-q",
                    "--recurse-submodules",
                    f.parent.to_str().unwrap(),
                    "work",
                ],
            );
            fs::write(work.join("working.txt"), "x\n").unwrap();
            let moved = area.join("moved");
            git(
                area,
                &[
                    "clone",
                    "-q",
                    "--bare",
                    f.library.to_str().unwrap(),
                    "moved",
                ],
            );
            let moved = moved.to_str().unwrap().to_string();
            let old = f.library.to_str().unwrap().to_string();
            git(
                &f.parent,
                &[
                    "config",
                    "-f",
                    ".gitmodules",
                    "submodule.deps/lib.url",
                    &moved,
                ],
            );
            git(&f.parent, &["commit", "-qam", "the library moved"]);

            let mut d = Driver::open(&work);
            d.settle();
            assert!(submodule(&d.app, "deps/lib").is_some_and(|s| s.url_drift.is_none()));
            assert!(!d.has("URL \u{2260}"));
            assert!(!d.app.palette_context().drifting_submodules);

            d.app.execute_palette_command(PaletteCommand::Pull);
            d.run_until("the new URL pulled", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.url_drift.is_some())
            });
            d.settle();
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|(text, _)| text.clone())
                .unwrap_or_default();
            assert!(
                status.contains("Submodule 'deps/lib': .gitmodules gives a new URL"),
                "{status}"
            );
            // The row: its warning and the badge.
            assert!(d.has("URL \u{2260}"), "{:?}", d.visible_labels());
            assert!(d.icon_in(Codicon::Warning.glyph(), row_icons_area(&d, "deps/lib")));
            let s = submodule(&d.app, "deps/lib").unwrap().clone();
            let tip = crate::sidebar::submodule_tooltip(&s, true);
            assert!(
                tip.contains(&format!(
                    "Git uses another URL than .gitmodules gives ({moved})"
                )) && tip.contains(&format!(
                    "submodule.deps/lib.url (what an update clones from): {old}"
                )) && tip.contains(&format!("remote 'origin' (what a fetch in it uses): {old}")),
                "{tip}"
            );

            // Edit Submodule: which is which, and Sync URL one click away.
            let before = d.texts.clone();
            d.context_click_label("Submodule deps/lib");
            d.settle();
            d.click_label("\u{E3B4} Edit deps/lib\u{2026}");
            d.settle();
            assert!(d.has_text_starting_with(&format!(
                "{} Git uses another URL than .gitmodules gives",
                Codicon::Warning.glyph()
            )));
            assert!(d.has("submodule.deps/lib.url here (clones and updates):"));
            assert!(d.has("The submodule's remote 'origin' (fetches):"));
            assert_eq!(d.overlay_problems(&before), Vec::<String>::new());
            d.click_label(&format!("{} Sync URL", Codicon::Refresh.glyph()));
            d.run_until("the URL synced", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.url_drift.is_none())
            });
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(
                git_stdout(&work, &["config", "--get", "submodule.deps/lib.url"]).trim(),
                moved
            );
            assert_eq!(
                git_stdout(&work.join("deps/lib"), &["remote", "get-url", "origin"]).trim(),
                moved
            );
            assert!(!d.has("URL \u{2260}"));
            assert!(d.icon_in(Codicon::Check.glyph(), row_icons_area(&d, "deps/lib")));

            // The palette: nothing to offer now; once a URL differs, only that submodule.
            assert!(!d.app.palette_context().drifting_submodules);
            git(
                &work,
                &[
                    "config",
                    "submodule.deps/lib.url",
                    "https://example.invalid/mirror.git",
                ],
            );
            d.app.refresh_state();
            d.run_until("the parent's URL changed by hand", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.url_drift.is_some())
            });
            d.settle();
            assert!(d.app.palette_context().drifting_submodules);
            d.app
                .execute_palette_command(PaletteCommand::SyncSubmoduleUrl);
            d.settle();
            assert_eq!(d.app.command_palette.mode, PaletteMode::Pick);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::SyncSubmoduleUrl)
            );
            assert!(
                d.has_text_starting_with("Git uses another URL than .gitmodules gives"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("synced from the palette", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.url_drift.is_none())
            });
            assert_eq!(
                git_stdout(&work, &["config", "--get", "submodule.deps/lib.url"]).trim(),
                moved
            );
        }
    );
}

/// The fixture's submodule moved to the library's second commit, with an uncommitted change
/// inside: listed as a change of the parent's (its commit) with work inside.
fn moved_with_work(f: &Fixture) -> PathBuf {
    let sub = f.parent.join("deps/lib");
    git(&sub, &["checkout", "-q", &f.second]);
    fs::write(sub.join("lib.txt"), "v3 uncommitted\n").unwrap();
    sub
}

fn moved_and_dirty(app: &CtrlGitApp) -> bool {
    submodule(app, "deps/lib").is_some_and(|s| s.is_dirty() && s.is_moved())
        && app
            .repo_state
            .as_ref()
            .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "deps/lib"))
}

/// The list of changes as paths (not the tree), where each row is found by its Stage button.
fn path_view(d: &mut Driver) {
    if d.has("Path View") {
        d.click_label("Path View");
        d.settle();
    }
}

/// Clicks the row of `path` in the list of changes (not the sidebar's row of the same name):
/// the text left of its Stage button, on its line.
fn click_change_row(d: &mut Driver, path: &str) {
    let stage = d
        .widget_matches(&format!("Stage {path}"))
        .first()
        .map(|w| w.rect)
        .unwrap_or_else(|| panic!("no row for {path}: {:?}", d.visible_labels()));
    let last = path.rsplit('/').next().unwrap_or(path);
    let at = d
        .texts
        .iter()
        .filter(|t| {
            (t.center.y - stage.center().y).abs() < 8.0
                && t.center.x < stage.min.x
                && t.text.contains(last)
        })
        .max_by(|a, b| a.center.x.total_cmp(&b.center.x))
        .map(|t| t.center)
        .unwrap_or_else(|| panic!("no text of {path} on its row"));
    d.click(at);
    d.settle();
}

/// Code review 2026-11-25, M22: a submodule at another commit with work inside shows a panel
/// above the diff of its commit. A file view left on from the row selected before hid that diff
/// and the panel (with its buttons) and tried to open the submodule's folder every frame ("Is a
/// directory"): a gitlink has no file view nor blame, and the panel's buttons work.
#[test]
fn e2e_the_panel_above_a_moved_submodules_diff_survives_a_file_view_left_on() {
    run_isolated!(
        "e2e_the_panel_above_a_moved_submodules_diff_survives_a_file_view_left_on",
        |area| {
            let f = fixture(area);
            let sub = moved_with_work(&f);
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("the moved submodule listed", moved_and_dirty);
            d.settle();
            path_view(&mut d);

            // The file view left on from the row selected before.
            click_change_row(&mut d, "working.txt");
            d.app.diff_file_mode = true;
            d.settle();
            assert!(d.app.diff_file_mode);
            click_change_row(&mut d, "deps/lib");
            d.run_until("its diff", |app| !app.diff_loading);
            d.settle();
            assert!(
                d.has_text_starting_with("It also has uncommitted changes inside"),
                "the panel shows with the file view left on: file mode {} {:?}",
                d.app.diff_file_mode,
                d.visible_labels()
            );
            assert!(!d.app.diff_file_mode && !d.app.diff_blame_active);
            assert!(
                d.app.editor_open_error.is_none() && !d.app.editors.contains_key("deps/lib"),
                "the folder was never opened as a file"
            );
            // Its Edit toggle is off: a click opens no file view.
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle();
            assert!(
                !d.app.diff_file_mode && d.app.editor_open_error.is_none(),
                "no file view of a gitlink"
            );
            assert!(d.has_text_starting_with("It also has uncommitted changes inside"));

            // Its Discard Submodule Changes… opens its dialog.
            let discard = format!(
                "{} Discard Submodule Changes\u{2026}",
                Codicon::Discard.glyph()
            );
            d.click_label(&discard);
            d.settle();
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::DiscardSubmodule(_))),
                "the panel's discard opens its dialog"
            );
            d.run_until("what would be discarded", |app| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some()
                )
            });
            d.settle();
            assert!(
                d.has_text_starting_with("Its HEAD goes from"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            // Its Open Submodule opens it in a tab.
            let tabs = d.app.open_repo_tabs.len();
            d.click_label(&format!("{} Open Submodule", Codicon::Folder.glyph()));
            d.run_until("the submodule opened", |app| {
                app.open_repo_tabs.len() > tabs
            });
            assert_eq!(
                canonical_path(Path::new(&d.app.repo_root)).unwrap(),
                canonical_path(&sub).unwrap()
            );
        }
    );
}

/// Code review 2026-11-25, M24: the diff of a submodule at another commit had the hunk buttons
/// of a file's diff, and its Discard Hunk (`git apply --reverse` of a gitlink, which exits 0 and
/// changes nothing) said "Discarded hunk" in green. A gitlink's diff has no hunk buttons (as
/// Matteo chose, 26/11): its row's Stage and Discard are its own; and a discard of such a patch
/// is refused, never said done.
#[test]
fn e2e_a_moved_submodules_diff_has_no_hunk_buttons() {
    run_isolated!("e2e_a_moved_submodules_diff_has_no_hunk_buttons", |area| {
        let f = fixture(area);
        let sub = f.parent.join("deps/lib");
        git(&sub, &["checkout", "-q", &f.second]);
        let mut d = Driver::open(&f.parent);
        d.click_label("Changes");
        d.run_until("the moved submodule listed", |app| {
            submodule(app, "deps/lib").is_some_and(|s| s.is_moved())
        });
        d.settle();
        path_view(&mut d);
        click_change_row(&mut d, "deps/lib");
        d.run_until("its diff", |app| !app.diff_loading);
        d.settle();
        assert!(
            d.has_text_starting_with("+Subproject commit")
                || d.has_text_starting_with("Subproject commit"),
            "its diff shows: {:?}",
            d.visible_labels()
        );
        for button in ["Discard Hunk", "Stage Hunk"] {
            assert!(!d.has(button), "{button}: {:?}", d.visible_labels());
        }

        // Asked for anyway: refused, the submodule where it was.
        let file = d.app.inspector_state.selected_file.clone().unwrap();
        let diff = d.app.inspector_state.diff_content.clone().unwrap();
        let hunk = ctrlgit_core::ops::PickedLines::of_hunk(
            ctrlgit_core::ops::LineAction::Discard,
            &file,
            diff,
            0,
        )
        .expect("its hunk");
        let refused = ctrlgit_core::ops::apply_picked_lines(&f.parent.to_string_lossy(), &hunk)
            .expect_err("refused")
            .to_string();
        assert!(
            refused.starts_with(
                "Nothing was discarded: 'deps/lib' is a repository recorded at a commit"
            ),
            "{refused}"
        );
        assert_eq!(head_hash(&sub), f.second);
    });
}

/// Code review 2026-11-25, B19: *Discard All Unstaged* counted a submodule listed for the work
/// inside it as one of the files it discards ("2 file(s)"), which it leaves.
#[test]
fn e2e_discard_all_unstaged_counts_no_submodule_as_a_file() {
    run_isolated!(
        "e2e_discard_all_unstaged_counts_no_submodule_as_a_file",
        |area| {
            let f = fixture(area);
            fs::write(f.parent.join("deps/lib/lib.txt"), "edited inside\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("the submodule among the changes", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_work_inside_submodule("deps/lib"))
            });
            d.settle();
            d.click_discard_all();
            d.settle();
            assert!(
                d.has_text_starting_with(
                    "Discard all the unstaged changes (1 file(s))? What is staged is kept"
                ),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|l| l.starts_with("Submodule 'deps/lib' keeps the uncommitted changes")),
                "the submodule it leaves is named: {:?}",
                d.visible_labels()
            );
            d.click_label("Discard unstaged changes");
            d.run_until("the discard done", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Discarded the unstaged changes of 1 file(s)"),
                "{status}"
            );
            assert!(!f.parent.join("working.txt").exists());
            assert_eq!(
                fs::read_to_string(f.parent.join("deps/lib/lib.txt")).unwrap(),
                "edited inside\n"
            );
        }
    );
}

/// Code review 2026-11-25, B20: Discard on the row of a submodule at another commit with work
/// inside asked "Discard changes?", then failed (the discard leaves it at its commit, which it
/// cannot move without losing that work). It opens *Discard Submodule Changes…*, which says what
/// goes, as for a submodule changed inside only.
#[test]
fn e2e_discard_on_a_moved_submodule_with_work_inside_opens_its_discard() {
    run_isolated!(
        "e2e_discard_on_a_moved_submodule_with_work_inside_opens_its_discard",
        |area| {
            let f = fixture(area);
            let sub = moved_with_work(&f);
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("the moved submodule listed", moved_and_dirty);
            d.settle();
            path_view(&mut d);
            d.click_label("Discard changes\u{2026} deps/lib");
            d.settle();
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::DiscardSubmodule(_))),
                "dialog {:?}",
                d.dialog_title()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(
                fs::read_to_string(sub.join("lib.txt")).unwrap(),
                "v3 uncommitted\n"
            );
            assert_eq!(head_hash(&sub), f.second);
        }
    );
}

/// Code review 2026-11-25, B5: *Submodules on Push* is in *Submodules & Worktrees*, where its
/// neighbours are, and *Submodule Commits Not Pushed* links there; nothing is pushed on the way.
#[test]
fn e2e_the_submodule_push_question_links_to_where_git_decides() {
    run_isolated!(
        "e2e_the_submodule_push_question_links_to_where_git_decides",
        |area| {
            let f = push_fixture(area, false);
            let mut d = Driver::open(&f.parent);
            d.app
                .execute_palette_command(PaletteCommand::OpenIdentitySettings);
            d.settle();
            assert!(
                !d.has("Submodules on Push (push.recurseSubmodules)"),
                "moved out of Git & Identity"
            );
            d.app.active_tab = AppTab::Graph;
            d.settle();

            d.click_label("Push ↑1");
            d.run_until("the question", asking);
            d.settle();
            d.click_label("Settings \u{2192} Submodules & Worktrees \u{2192} Submodules on Push");
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "{}", status_text(&d.app));
            assert_eq!(d.app.active_tab, AppTab::Settings);
            assert_eq!(
                d.app.settings_state.active_category,
                crate::settings::SettingsCategory::SubmodulesWorktrees
            );
            assert!(
                d.has("Submodules on Push (push.recurseSubmodules)"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!f.parent_pushed() && !f.lib_pushed());
        }
    );
}

/// Code review 2026-11-25, B20 (the rest): Discard on the row of a submodule at another commit
/// that a discard of files leaves there for what the list does not show asked "Discard
/// changes?", then said it stays: a commit on no branch (its HEAD detached past the recorded
/// commit), and work inside one set to `ignore = dirty`. Such a row is read first now, and
/// opens *Discard Submodule Changes…*; one whose commit a branch has still gets the question.
#[test]
fn e2e_discard_on_a_moved_submodule_the_list_cannot_judge_opens_its_discard() {
    run_isolated!(
        "e2e_discard_on_a_moved_submodule_the_list_cannot_judge_opens_its_discard",
        |area| {
            let f = fixture(area);
            let sub = f.parent.join("deps/lib");
            let discard_row = |d: &mut Driver| {
                d.app
                    .request_destructive(DestructiveAction::DiscardFiles(vec!["deps/lib".into()]));
                d.settle();
            };
            let opened_its_discard =
                |d: &Driver| matches!(d.app.prompt_modal, Some(PromptModal::DiscardSubmodule(_)));

            // At the library's second commit, detached, which its branch `main` has: the
            // question, as before.
            git(&sub, &["checkout", "-q", "--detach", &f.second]);
            let mut d = Driver::open(&f.parent);
            listed_at(&mut d, &f.second, None);
            discard_row(&mut d);
            assert!(!opened_its_discard(&d), "{:?}", d.dialog_title());
            assert!(d.has("Discard changes"), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // A commit on no branch: only its reflog would keep it after a checkout.
            git(
                &sub,
                &["commit", "-q", "--allow-empty", "-m", "on no branch"],
            );
            let lone = head_hash(&sub);
            listed_at(&mut d, &lone, None);
            discard_row(&mut d);
            assert!(opened_its_discard(&d), "{:?}", d.dialog_title());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(head_hash(&sub), lone);

            // On a branch, with work inside that `ignore = dirty` keeps the list from reading.
            git(&sub, &["checkout", "-q", "-B", "work"]);
            fs::write(sub.join("lib.txt"), "mine\n").unwrap();
            git(&f.parent, &["config", "submodule.deps/lib.ignore", "dirty"]);
            refocused_until(&mut d, "the submodule read without its work", |app| {
                submodule(app, "deps/lib").is_some_and(|s| {
                    s.changes.is_none() && s.head_branch.as_deref() == Some("work")
                })
            });
            discard_row(&mut d);
            assert!(opened_its_discard(&d), "{:?}", d.dialog_title());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(fs::read_to_string(sub.join("lib.txt")).unwrap(), "mine\n");
        }
    );
}

/// Code review 2026-11-25, B21 (the rest): the menu of a nested repository with no commit showed
/// *Add as Submodule…* and *Stage as Embedded Repository…* on until the read of its panel came
/// back (the right click starts it). The refresh finds it has no commit: off from the menu's
/// first frame. A commit made in it since is seen by its panel's read.
#[test]
fn e2e_a_nested_repository_with_no_commit_has_its_menu_off_before_its_panel_is_read() {
    run_isolated!(
        "e2e_a_nested_repository_with_no_commit_has_its_menu_off_before_its_panel_is_read",
        |area| {
            let repo = fixture_repo(area);
            let fresh = repo.join("fresh");
            fs::create_dir_all(&fresh).unwrap();
            git(&fresh, &["init", "-q", "-b", "main"]);
            fs::write(fresh.join("todo.txt"), "todo\n").unwrap();
            let mut d = Driver::open(&repo);
            d.run_until("fresh/ marked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("fresh/"))
            });
            d.click_label("Changes");
            d.settle();

            let stage = "Stage as Embedded Repository\u{2026}".to_string();
            let add = format!("{} Add as Submodule\u{2026}", Codicon::Stack.glyph());
            // The right click by hand, frame by frame: the menu is checked on the frame it
            // opens, which selects the row; its panel's read starts on the next one.
            let pos = d.target("fresh").expect("its row");
            d.step(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                d.step(vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
            assert!(
                !d.app.inspector_state.nested_reads.contains_key("fresh/"),
                "its panel was read already: the test checks nothing"
            );
            for label in [&stage, &add] {
                let found = d.widget_matches(label);
                assert!(!found.is_empty(), "{label}: {:?}", d.visible_labels());
                assert!(
                    found.iter().all(|widget| widget.disabled),
                    "{label} is on before its panel's read"
                );
            }
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // A commit made in it: its panel's read says so, the refresh's word is old.
            git(&fresh, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&fresh, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&fresh, &["add", "todo.txt"]);
            git(&fresh, &["commit", "-qm", "first"]);
            d.app.inspector_state.nested_reads.clear();
            if let Some(panel) = d.app.nested_panel.as_mut() {
                panel.read = None;
            }
            d.settle();
            d.run_until("its panel read again", |app| {
                app.inspector_state.nested_reads.get("fresh/") == Some(&None)
            });
            d.context_click_label("fresh");
            d.settle();
            assert_eq!(d.enabled(&stage), Some(true), "{:?}", d.visible_labels());
        }
    );
}

/// Plan after review 2026-11-25, phase 7 (roadmap "File scritti dentro un sottomodulo da un
/// `submodule update` annullato"): *Cancel* while *Update Submodule* checks the submodule out.
/// git had written some of its files, which the parent's list does not show and which the next
/// update refuses to overwrite: the status names the submodule and what puts it right instead
/// of only "cancelled".
#[test]
fn e2e_a_submodule_update_cancelled_halfway_names_what_it_left() {
    run_isolated!(
        "e2e_a_submodule_update_cancelled_halfway_names_what_it_left",
        |area| {
            const FILES: usize = 40;
            let f = fixture(area);
            fs::create_dir_all(f.library.join("many")).unwrap();
            for i in 0..FILES {
                fs::write(
                    f.library.join(format!("many/f{i:02}.txt")),
                    format!("{i}\n"),
                )
                .unwrap();
            }
            git(&f.library, &["add", "many"]);
            git(&f.library, &["commit", "-qm", "many"]);
            let sub = f.parent.join("deps/lib");
            git(&sub, &["fetch", "-q", "origin"]);
            git(&sub, &["checkout", "-q", "origin/main"]);
            git(&f.parent, &["add", "deps/lib"]);
            git(&f.parent, &["commit", "-qm", "lib with many files"]);
            git(&sub, &["checkout", "-q", &f.first]);
            // Every file git writes in the submodule from here on takes a fifth of a second.
            let modules = f.parent.join(".git/modules/deps/lib");
            fs::create_dir_all(modules.join("info")).unwrap();
            fs::write(modules.join("info/attributes"), "*.txt filter=slow\n").unwrap();
            git(&sub, &["config", "filter.slow.smudge", "sleep 0.2; cat"]);
            git(&sub, &["config", "filter.slow.clean", "cat"]);
            let written = || {
                (0..FILES)
                    .filter(|i| sub.join(format!("many/f{i:02}.txt")).is_file())
                    .count()
            };

            // The filter is a command of the submodule's: both repositories trusted.
            let trusted = [&f.parent, &sub]
                .iter()
                .map(|repo| {
                    ctrlgit_core::trust::trust_key(repo.to_str().unwrap()).expect("a repository")
                })
                .collect();
            let mut d = Driver::open_with_config(
                &f.parent,
                CtrlGitConfig {
                    trusted_repositories: trusted,
                    ..test_config()
                },
            );
            d.settle();
            let ctx = d.ctx.clone();
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::UpdateSubmodule {
                    path: "deps/lib".to_string(),
                    recursive: false,
                },
            );
            d.run_until("git writing the files", |_| written() >= 3);
            d.click_label("Cancel");
            d.run_until("what the cancel left", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && status_text(app).contains("cancelled")
            });
            d.settle();
            let status = status_text(&d.app);
            assert_eq!(head_hash(&sub), f.first, "{status}");
            assert!(
                status.starts_with(
                    "Update of submodule 'deps/lib' cancelled: git had already written files in \
                     submodule 'deps/lib', which stays at its commit"
                ),
                "{status}"
            );
            assert!(
                !modules.join("index.lock").exists(),
                "the submodule's lock is removed"
            );
        }
    );
}

/// Whether a text of the window contains `part`.
fn shows(d: &Driver, part: &str) -> bool {
    d.texts.iter().any(|hit| hit.text.contains(part))
}

/// Whether the button labelled `label` is on (`None`: there is none): not the dialog's title of
/// the same name.
fn button_enabled(d: &Driver, label: &str) -> Option<bool> {
    d.widgets
        .iter()
        .find(|widget| widget.role == Role::Button && widget.label == label)
        .map(|widget| !widget.disabled)
}

/// Clicks the button labelled `label` inside the dialog titled `title` (the list has a row's
/// button of the same name).
fn click_in_dialog(d: &mut Driver, title: &str, label: &str) {
    let (_, inside) = d
        .window(title)
        .unwrap_or_else(|| panic!("no dialog {title}: {:?}", d.visible_labels()));
    let at = inside
        .iter()
        .find(|widget| widget.label == label)
        .unwrap_or_else(|| panic!("no {label} in {title}"))
        .center;
    d.click(at);
}

/// Code review 2026-11-26, M9: *Discard Submodule Changes…* of a submodule at another commit,
/// with an untracked file where the recorded commit has one (`extra.txt`) and a changed file. The
/// dialog kept the untracked file by default; confirmed so, the changed file was discarded, then
/// `git submodule update` refused to overwrite `extra.txt`: the status said "failed", the HEAD
/// stayed, and nothing said the changed file went. Now the dialog names it before the click and
/// the discard can't be confirmed until the box is ticked, which it never is by itself (Matteo,
/// 27/11/2026: "Spenta, bottone spento").
#[test]
fn e2e_discard_submodule_changes_stopped_by_an_untracked_file_in_the_way() {
    run_isolated!(
        "e2e_discard_submodule_changes_stopped_by_an_untracked_file_in_the_way",
        |area| {
            let f = fixture(area);
            fs::write(f.library.join("extra.txt"), "theirs\n").unwrap();
            git(&f.library, &["add", "extra.txt"]);
            git(&f.library, &["commit", "-qm", "extra"]);
            let sub = f.parent.join("deps/lib");
            git(&sub, &["fetch", "-q", "origin"]);
            git(&sub, &["checkout", "-q", "origin/main"]);
            let recorded = head_hash(&sub);
            git(&f.parent, &["add", "deps/lib"]);
            git(&f.parent, &["commit", "-qm", "lib with extra"]);
            git(&sub, &["checkout", "-q", &f.first]);
            fs::write(sub.join("lib.txt"), "my edit\n").unwrap();
            fs::write(sub.join("extra.txt"), "mine, untracked\n").unwrap();

            let mut d = Driver::open(&f.parent);
            d.run_until("dirty and moved", |app| {
                submodule(app, "deps/lib").is_some_and(|s| s.is_dirty() && s.is_moved())
            });
            d.settle();
            d.app.open_discard_submodule("deps/lib");
            d.run_until("the preview", |app| {
                matches!(&app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
            });
            d.settle();
            d.settle();
            let untracked = "Also delete its 1 untracked file(s) and folder(s)";
            // Off as it opens: the discard can't be confirmed, and why is said, naming the file.
            assert_eq!(
                d.toggled(untracked),
                Some(false),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(button_enabled(&d, "Discard Submodule Changes"), Some(false));
            assert!(
                shows(&d, "git's checkout does not overwrite untracked files")
                    && shows(&d, "'extra.txt'"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label(untracked);
            d.settle();
            assert_eq!(d.toggled(untracked), Some(true));
            assert_eq!(button_enabled(&d, "Discard Submodule Changes"), Some(true));
            // Off again: off again.
            d.click_label(untracked);
            d.settle();
            assert_eq!(button_enabled(&d, "Discard Submodule Changes"), Some(false));
            d.click_label(untracked);
            d.settle();
            d.click_label("Discard Submodule Changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            d.settle();
            let status = status_text(&d.app);
            assert_eq!(head_hash(&sub), recorded, "{status}");
            assert_eq!(fs::read_to_string(sub.join("lib.txt")).unwrap(), "v2\n");
            assert_eq!(
                fs::read_to_string(sub.join("extra.txt")).unwrap(),
                "theirs\n"
            );
            assert!(status.contains("back at its recorded commit"), "{status}");
        }
    );
}

/// Code review 2026-11-26, M9: *Update deps/lib* cancelled halfway leaves the files git wrote in
/// the submodule, new ones among them; what the status says to do (*Discard Submodule Changes*)
/// ran into those new files, kept by default, and stopped. Done from the app, the submodule ends
/// at its recorded commit with nothing of the half-done checkout left.
#[test]
fn e2e_a_cancelled_submodule_update_is_put_right_from_the_app() {
    run_isolated!(
        "e2e_a_cancelled_submodule_update_is_put_right_from_the_app",
        |area| {
            const FILES: usize = 40;
            let f = fixture(area);
            fs::create_dir_all(f.library.join("many")).unwrap();
            for i in 0..FILES {
                fs::write(
                    f.library.join(format!("many/f{i:02}.txt")),
                    format!("{i}\n"),
                )
                .unwrap();
            }
            git(&f.library, &["add", "many"]);
            git(&f.library, &["commit", "-qm", "many"]);
            let sub = f.parent.join("deps/lib");
            git(&sub, &["fetch", "-q", "origin"]);
            git(&sub, &["checkout", "-q", "origin/main"]);
            git(&f.parent, &["add", "deps/lib"]);
            git(&f.parent, &["commit", "-qm", "lib with many files"]);
            let recorded = head_hash(&sub);
            git(&sub, &["checkout", "-q", &f.first]);
            let modules = f.parent.join(".git/modules/deps/lib");
            fs::create_dir_all(modules.join("info")).unwrap();
            fs::write(modules.join("info/attributes"), "*.txt filter=slow\n").unwrap();
            git(&sub, &["config", "filter.slow.smudge", "sleep 0.2; cat"]);
            git(&sub, &["config", "filter.slow.clean", "cat"]);
            let written = || {
                (0..FILES)
                    .filter(|i| sub.join(format!("many/f{i:02}.txt")).is_file())
                    .count()
            };
            let trusted = [&f.parent, &sub]
                .iter()
                .map(|repo| {
                    ctrlgit_core::trust::trust_key(repo.to_str().unwrap()).expect("a repository")
                })
                .collect();
            let mut d = Driver::open_with_config(
                &f.parent,
                CtrlGitConfig {
                    trusted_repositories: trusted,
                    ..test_config()
                },
            );
            d.settle();
            let ctx = d.ctx.clone();
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::UpdateSubmodule {
                    path: "deps/lib".to_string(),
                    recursive: false,
                },
            );
            d.run_until("git writing the files", |_| written() >= 3);
            d.click_label("Cancel");
            d.run_until("what the cancel left", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && status_text(app).contains("cancelled")
            });
            d.settle();
            let status = status_text(&d.app);
            assert!(
                status.contains(
                    "Discard Submodule Changes in its sidebar menu, with its untracked files \
                     deleted"
                ),
                "{status}"
            );
            assert_ne!(head_hash(&sub), recorded, "{status}");
            // The files from here on come at once.
            git(&sub, &["config", "--unset", "filter.slow.smudge"]);

            // What the status says, as it says it: the dialog, its untracked files ticked.
            d.app.open_discard_submodule("deps/lib");
            d.run_until("the preview", |app| {
                matches!(&app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
            });
            d.settle();
            d.settle();
            assert_eq!(
                button_enabled(&d, "Discard Submodule Changes"),
                Some(false),
                "the files git wrote are in the way: {:?}",
                d.visible_labels()
            );
            let untracked = d
                .texts
                .iter()
                .find(|hit| hit.text.starts_with("Also delete its"))
                .map(|hit| hit.text.clone())
                .expect("the box of its untracked files");
            d.click_label(&untracked);
            d.settle();
            assert_eq!(
                button_enabled(&d, "Discard Submodule Changes"),
                Some(true),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Discard Submodule Changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            d.settle();
            let status = status_text(&d.app);
            assert_eq!(head_hash(&sub), recorded, "{status}");
            assert_eq!(
                git_stdout(&sub, &["status", "--porcelain", "-uall"]),
                "",
                "{status}"
            );
        }
    );
}

/// Code review 2026-11-26, B21 and B22: *Edit Submodule*'s Path. `/abs/lib` was saved as
/// `abs/lib` (its `/` trimmed before the check), a path that is a file already was offered and
/// refused only by the job, after the dialog closed ("Error:" twice), and the status of a move
/// named the new path twice ("Submodule 'x/lib': moved to 'x/lib'").
#[test]
fn e2e_edit_submodule_path_checks() {
    run_isolated!("e2e_edit_submodule_path_checks", |area| {
        let f = fixture(area);
        let mut d = Driver::open(&f.parent);
        d.run_until("the submodule", |app| submodule(app, "deps/lib").is_some());
        d.settle();
        for (typed, said) in [
            ("/abs/lib", "The path must be inside the repository"),
            ("README.md", "'README.md' already exists"),
        ] {
            d.app.open_edit_submodule("deps/lib");
            d.settle();
            d.click_label("Path");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text(typed);
            d.settle();
            assert_eq!(button_enabled(&d, "Save Changes"), Some(false), "{typed}");
            assert!(shows(&d, said), "{typed}: {:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
        }
        assert!(f.parent.join("deps/lib/.git").exists());
        d.app.open_edit_submodule("deps/lib");
        d.settle();
        d.click_label("Path");
        d.key(Key::A, Modifiers::COMMAND);
        d.type_text("third/lib");
        d.settle();
        d.click_label("Save Changes");
        d.run_until("moved", |app| submodule(app, "third/lib").is_some());
        d.run_until("its refresh", jobs_and_their_refresh_done);
        let status = status_text(&d.app);
        assert!(
            status.starts_with("Submodule 'deps/lib' moved to 'third/lib'"),
            "{status}"
        );
        let _ = (&f.library, &f.second);
    });
}

/// Code review 2026-11-26, B8: *Delete Submodule…* and a move in *Edit Submodule…* said only
/// after the click that `.gitmodules` has changes not staged (git refuses then), though the list
/// knew it. Both say it before, with *Stage .gitmodules* beside, and wait for it.
#[test]
fn e2e_a_gitmodules_with_changes_not_staged_is_said_before_delete_and_move() {
    run_isolated!(
        "e2e_a_gitmodules_with_changes_not_staged_is_said_before_delete_and_move",
        |area| {
            let f = fixture(area);
            let gitmodules = f.parent.join(".gitmodules");
            let unstaged = |app: &CtrlGitApp| {
                app.repo_state.as_ref().is_some_and(|repo| {
                    repo.working
                        .unstaged
                        .iter()
                        .any(|file| file.path == ".gitmodules")
                })
            };
            let mut text = fs::read_to_string(&gitmodules).unwrap();
            text.push_str("# mine\n");
            fs::write(&gitmodules, &text).unwrap();
            let mut d = Driver::open(&f.parent);
            d.run_until(".gitmodules changed", unstaged);
            d.settle();
            let note = ".gitmodules has changes that are not staged";

            d.app.open_delete_submodule("deps/lib");
            d.run_until("what the submodule holds", |app| app.reads_pending == 0);
            d.settle();
            assert!(shows(&d, note), "{:?}", d.visible_labels());
            assert_eq!(button_enabled(&d, "Delete Submodule"), Some(false));
            click_in_dialog(&mut d, "Delete Submodule", "Stage .gitmodules");
            d.run_until("staged", jobs_and_their_refresh_done);
            d.settle();
            assert!(staged_names(&f.parent).contains(".gitmodules"));
            assert!(!shows(&d, note), "{:?}", d.visible_labels());
            assert_eq!(button_enabled(&d, "Delete Submodule"), Some(true));
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            text.push_str("# more\n");
            fs::write(&gitmodules, &text).unwrap();
            refocused_until(&mut d, ".gitmodules changed again", unstaged);
            d.app.open_edit_submodule("deps/lib");
            d.settle();
            d.click_label("Path");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("third/lib");
            d.settle();
            assert!(shows(&d, note), "{:?}", d.visible_labels());
            assert_eq!(button_enabled(&d, "Save Changes"), Some(false));
            click_in_dialog(&mut d, "Edit Submodule", "Stage .gitmodules");
            d.run_until("staged again", |app| {
                jobs_and_their_refresh_done(app) && !unstaged(app)
            });
            d.settle();
            assert_eq!(button_enabled(&d, "Save Changes"), Some(true));
            d.click_label("Save Changes");
            d.run_until("moved", |app| submodule(app, "third/lib").is_some());
        }
    );
}

fn staged_names(repo: &Path) -> String {
    git_stdout(repo, &["diff", "--cached", "--name-only"])
}

/// Code review 2026-11-26, B6: *Delete Submodule…* of a submodule whose `.git` is a folder inside
/// it said it had no clone, but `git submodule deinit -f` moves that folder into
/// `.git/modules/<name>` with its history, which was never offered. It says where it goes, and
/// deletes it when asked.
#[test]
fn e2e_deleting_a_submodule_with_its_git_folder_inside_offers_its_history() {
    run_isolated!(
        "e2e_deleting_a_submodule_with_its_git_folder_inside_offers_its_history",
        |area| {
            let f = fixture(area);
            git(
                &f.parent,
                &["clone", "-q", f.library.to_str().unwrap(), "nested"],
            );
            git(
                &f.parent,
                &[
                    "submodule",
                    "add",
                    "-q",
                    f.library.to_str().unwrap(),
                    "nested",
                ],
            );
            git(&f.parent, &["commit", "-qm", "nested"]);
            assert!(f.parent.join("nested/.git").is_dir());
            let mut d = Driver::open(&f.parent);
            d.run_until("the submodule", |app| submodule(app, "nested").is_some());
            d.settle();
            d.app.open_delete_submodule("nested");
            d.run_until("what the submodule holds", |app| app.reads_pending == 0);
            d.settle();
            let history = "Also delete its history";
            assert!(shows(&d, ".git/modules/nested"), "{:?}", d.visible_labels());
            assert_eq!(d.toggled(history), Some(false), "{:?}", d.visible_labels());
            d.click_label(history);
            d.settle();
            d.click_label("Delete Submodule");
            d.run_until("the submodule gone", |app| {
                submodule(app, "nested").is_none()
            });
            d.run_until("its refresh", jobs_and_their_refresh_done);
            assert!(
                !f.parent.join(".git/modules/nested").exists(),
                "{}",
                status_text(&d.app)
            );
        }
    );
}

/// Code review 2026-11-26, A2: a submodule that can't be read (its clone is gone) made the whole
/// check fail and the push went on unchecked. It is passed, as git passes it, and named "not
/// checked" in the question the other submodule's commit asks.
#[test]
fn e2e_a_submodule_that_cant_be_read_is_named_in_the_push_question() {
    run_isolated!(
        "e2e_a_submodule_that_cant_be_read_is_named_in_the_push_question",
        |area| {
            let f = push_fixture(area, false);
            git(
                &f.parent,
                &[
                    "submodule",
                    "add",
                    "-q",
                    f.lib_remote.to_str().unwrap(),
                    "deps/other",
                ],
            );
            git(&f.parent, &["commit", "-qm", "other"]);
            let other = f.parent.join("deps/other");
            git(&other, &["commit", "-q", "--allow-empty", "-m", "o2"]);
            git(&other, &["push", "-q", "origin", "HEAD:refs/heads/o2"]);
            git(&f.parent, &["add", "deps/other"]);
            git(&f.parent, &["commit", "-qm", "other moved"]);
            fs::remove_dir_all(f.parent.join(".git/modules/deps/other")).unwrap();
            // A repository with a submodule it can't read asks to be trusted when it opens.
            let mut d = Driver::open_trusted(&f.parent);
            d.settle();
            d.app.start_push(
                super::super::submodule_push::PushRequest::Current,
                super::super::submodule_push::SubmodulesFirst::Check,
            );
            d.run_until("the question", asking);
            d.settle();
            let named = format!("deps/lib: commit {}", &f.commit[..7]);
            assert!(
                d.has(&named) && d.has("deps/other: not checked"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!f.parent_pushed());
            assert_eq!(button_enabled(&d, "Push Submodules First"), Some(true));
            d.click_label("Push Submodules First");
            d.run_until("pushed", |_| f.parent_pushed());
            assert!(f.lib_pushed());
        }
    );
}

/// A library whose second commit ignores `cfg` (the first had it tracked), a parent recording
/// the first at `deps/lib`, and the submodule moved on to the second by hand with a `cfg` of the
/// user's, ignored there: going back writes over it (code review 2026-12-01, C3). With `broken`,
/// a broken repository among its untracked files too (A2). `(parent, submodule, first)`.
fn going_back_over_an_ignored_file(area: &Path, broken: bool) -> (PathBuf, PathBuf, String) {
    let f = fixture(area);
    let library = &f.library;
    fs::write(library.join("cfg"), "cfg of v1\n").unwrap();
    git(library, &["add", "cfg"]);
    git(library, &["commit", "-qm", "v3: cfg tracked"]);
    let tracked = head_hash(library);
    git(library, &["rm", "-q", "cfg"]);
    fs::write(library.join(".gitignore"), "cfg\n").unwrap();
    git(library, &["add", ".gitignore"]);
    git(library, &["commit", "-qm", "v4: cfg is local"]);
    let sub = f.parent.join("deps/lib");
    git(&sub, &["fetch", "-q", "origin"]);
    git(&sub, &["checkout", "-q", &tracked]);
    git(&f.parent, &["add", "deps/lib"]);
    git(&f.parent, &["commit", "-qm", "lib with cfg"]);
    git(&sub, &["checkout", "-q", "origin/main"]);
    fs::write(sub.join("cfg"), "MY LOCAL SECRET\n").unwrap();
    if broken {
        fs::create_dir_all(sub.join("vendor/broken/.git/refs")).unwrap();
        fs::write(sub.join("vendor/broken/work.txt"), "work\n").unwrap();
    }
    (canonical_path(&f.parent).unwrap(), sub, tracked)
}

/// The user's `cfg` content, wherever the tests' bin keeps it.
fn secret_in_the_bin(area: &Path) -> bool {
    let mut stack = vec![area.join("trash")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if fs::read_to_string(&path).unwrap_or_default() == "MY LOCAL SECRET\n" {
                return true;
            }
        }
    }
    false
}

/// *Discard Submodule Changes…* of `deps/lib` from its dialog, once read: what the dialog said,
/// line by line, and the status bar after.
fn discard_from_its_dialog(d: &mut Driver) -> (String, String) {
    d.app.open_discard_submodule("deps/lib");
    d.run_until("what would be discarded", |app| {
        matches!(
            &app.prompt_modal,
            Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some()
        )
    });
    d.settle();
    let drawn = d.visible_labels().join("\n");
    d.assert_window_on_screen("Discard Submodule Changes", "once read");
    d.click_label("Discard Submodule Changes");
    d.run_until("the discard", jobs_and_their_refresh_done);
    d.settle();
    (drawn, status_text(&d.app))
}

/// Code review 2026-12-01, C3: going back to the recorded commit writes over the user's ignored
/// `cfg`. The question names it, as going to the bin with the bin on and as deleted with it off,
/// and the status bar names it in the bin.
fn ignored_file_named_by_the_question(area: &Path, bin: bool) {
    let (parent, sub, tracked) = going_back_over_an_ignored_file(area, false);
    let config = CtrlGitConfig {
        discard_to_trash: bin,
        ..test_config()
    };
    let mut d = Driver::open_with_config(&parent, config);
    d.settle();
    let (drawn, status) = discard_from_its_dialog(&mut d);
    let bin_name = ctrlgit_core::trash::bin_name();
    let said = if bin {
        format!(
            "1 ignored file of yours where the commit recorded here has files goes to the {bin_name} first"
        )
    } else {
        "1 ignored file of yours where the commit recorded here has files is deleted".to_string()
    };
    assert!(
        drawn
            .lines()
            .any(|line| line.contains("ignored") && line.contains(&said)),
        "the question does not say the ignored file {said}: {drawn}"
    );
    assert!(
        drawn.lines().any(|line| line.trim() == "cfg"),
        "the question does not name cfg: {drawn}"
    );
    assert_eq!(head_hash(&sub), tracked, "{status}");
    assert_eq!(fs::read_to_string(sub.join("cfg")).unwrap(), "cfg of v1\n");
    assert_eq!(secret_in_the_bin(area), bin, "{status}");
    if bin {
        assert!(status.contains("deps/lib/cfg"), "{status}");
    }
    assert!(!status.contains("failed"), "{status}");
}

#[test]
fn e2e_discard_submodule_with_the_bin_on_names_the_ignored_file_going_back_writes_over() {
    run_isolated!(
        "e2e_discard_submodule_with_the_bin_on_names_the_ignored_file_going_back_writes_over",
        |area| ignored_file_named_by_the_question(area, true)
    );
}

#[test]
fn e2e_discard_submodule_with_the_bin_off_names_the_ignored_file_going_back_writes_over() {
    run_isolated!(
        "e2e_discard_submodule_with_the_bin_off_names_the_ignored_file_going_back_writes_over",
        |area| ignored_file_named_by_the_question(area, false)
    );
}

/// Code review 2026-12-01, A2: a broken repository among the submodule's untracked files, which
/// the dialog names as kept and the discard (untracked files kept) never reaches. The HEAD goes
/// back and `cfg` goes to the bin: the status bar says that, not "failed".
#[test]
fn e2e_discard_submodule_with_a_broken_repository_inside_says_what_it_did() {
    run_isolated!(
        "e2e_discard_submodule_with_a_broken_repository_inside_says_what_it_did",
        |area| {
            let (parent, sub, tracked) = going_back_over_an_ignored_file(area, true);
            let config = CtrlGitConfig {
                discard_to_trash: true,
                ..test_config()
            };
            let mut d = Driver::open_with_config(&parent, config);
            d.settle();
            let (drawn, status) = discard_from_its_dialog(&mut d);
            assert!(drawn.contains("vendor/broken"), "not named: {drawn}");
            assert!(!drawn.contains("work.txt"), "its files listed: {drawn}");
            assert_eq!(head_hash(&sub), tracked, "{status}");
            assert!(sub.join("vendor/broken/work.txt").exists());
            assert!(secret_in_the_bin(area));
            assert!(!status.contains("failed"), "{status}");
            assert!(status.contains("recorded commit"), "{status}");
            assert!(status.contains("deps/lib/cfg"), "{status}");
        }
    );
}

/// Code review 2026-12-01, B5: the answer of *Discard Submodule Changes…*'s read belongs to the
/// dialog that asked it. A first dialog closed while its read is held, the submodule committed
/// meanwhile (nothing to discard now), the dialog opened again: the first read, late, never fills
/// the second dialog, which says what the submodule is now.
#[cfg(unix)]
#[test]
fn e2e_a_late_read_of_a_closed_discard_submodule_dialog_never_fills_the_next() {
    run_isolated!(
        "e2e_a_late_read_of_a_closed_discard_submodule_dialog_never_fills_the_next",
        |area| {
            use std::os::unix::fs::PermissionsExt;
            let f = fixture(area);
            let sub = f.parent.join("deps/lib");
            git(&sub, &["checkout", "-q", &f.second]);
            let real = String::from_utf8(
                Command::new("sh")
                    .args(["-c", "command -v git"])
                    .output()
                    .unwrap()
                    .stdout,
            )
            .unwrap()
            .trim()
            .to_string();
            // The first read waits at its count of the commits on no branch (only a HEAD going
            // back counts them), the second at its read of the recorded commit, each while its
            // file is there.
            let script = area.join("slow-git");
            let a = area.display();
            fs::write(
                &script,
                format!(
                    "#!/bin/sh\ncase \"$*\" in\n\
                     *'rev-list --count '*' --not --branches --tags --remotes'*)\n\
                     mkdir '{a}/l1' 2>/dev/null; while [ -e '{a}/h1' ]; do sleep 0.01; done;;\n\
                     *'ls-files -s -z -- :(literal)deps/lib'*)\n\
                     if ! mkdir '{a}/l0' 2>/dev/null; then mkdir '{a}/l2' 2>/dev/null; \
                     while [ -e '{a}/h2' ]; do sleep 0.01; done; fi;;\n\
                     esac\nexec '{real}' \"$@\"\n"
                ),
            )
            .unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
            fs::write(area.join("h1"), "").unwrap();
            fs::write(area.join("h2"), "").unwrap();
            let config = CtrlGitConfig {
                git_use_custom_executable: true,
                git_executable_path: script.to_string_lossy().into_owned(),
                ..test_config()
            };
            let mut d = Driver::open_with_config(&f.parent, config);
            d.settle();
            let waits = |d: &mut Driver, lock: &str| {
                let lock = area.join(lock);
                for _ in 0..2000 {
                    if lock.exists() {
                        return;
                    }
                    d.step(Vec::new());
                    std::thread::sleep(Duration::from_millis(5));
                }
                panic!("the read never reached {}", lock.display());
            };
            // The first read has the recorded commit (the first) and waits.
            d.app.open_discard_submodule("deps/lib");
            waits(&mut d, "l1");
            d.app.prompt_modal = None;
            // Recorded at the submodule's HEAD: nothing to discard now.
            git(&f.parent, &["add", "deps/lib"]);
            d.app.open_discard_submodule("deps/lib");
            waits(&mut d, "l2");
            // The first read lands while the second dialog waits for its own.
            fs::remove_file(area.join("h1")).unwrap();
            for _ in 0..100 {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(
                matches!(
                    &d.app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_none()
                ),
                "the first dialog's read filled the second: {:?}",
                d.app.prompt_modal
            );
            fs::remove_file(area.join("h2")).unwrap();
            d.run_until("the second read", |app| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some()
                )
            });
            d.settle();
            assert!(
                shows(&d, "at the recorded commit with no uncommitted changes"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// Code review 2026-12-01, C4: a submodule not checked out with files of the user's in its
/// folder, which no list shows. *Delete This Submodule…* names them, as going to the bin, and
/// puts them there before git deletes the folder.
#[test]
fn e2e_deleting_a_submodule_not_checked_out_names_the_files_in_its_folder() {
    run_isolated!(
        "e2e_deleting_a_submodule_not_checked_out_names_the_files_in_its_folder",
        |area| {
            let f = fixture(area);
            let clone = area.join("clone");
            git(area, &["clone", "-q", f.parent.to_str().unwrap(), "clone"]);
            let clone = canonical_path(&clone).unwrap();
            assert!(!clone.join("deps/lib/.git").exists());
            fs::write(clone.join("deps/lib/notes.txt"), "MY LOCAL SECRET\n").unwrap();
            fs::write(clone.join("change.txt"), "a change\n").unwrap();
            let config = CtrlGitConfig {
                discard_to_trash: true,
                ..test_config()
            };
            let mut d = Driver::open_with_config(&clone, config);
            d.run_until("the submodule", |app| submodule(app, "deps/lib").is_some());
            d.settle();
            d.app.open_delete_submodule("deps/lib");
            d.run_until("what the submodule holds", |app| app.reads_pending == 0);
            d.settle();
            let drawn = d.visible_labels().join("\n");
            let bin_name = ctrlgit_core::trash::bin_name();
            assert!(
                drawn.lines().any(|line| line.contains("not checked out")
                    && line.contains(&format!("go to the {bin_name}"))),
                "{drawn}"
            );
            assert!(
                drawn
                    .lines()
                    .any(|line| line.trim() == "deps/lib/notes.txt"),
                "{drawn}"
            );
            d.click_label("Delete Submodule");
            d.run_until("the submodule gone", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.submodules.is_empty())
            });
            assert!(!clone.join("deps/lib").exists());
            let status = status_text(&d.app);
            assert!(secret_in_the_bin(area), "{status}");
            assert!(
                status.contains(&format!("what its folder held is in the {bin_name}")),
                "{status}"
            );
        }
    );
}

/// *Open This Submodule* on a submodule not checked out says first that it initializes it, and
/// with files of the user's in its folder it runs no git and says what to do: it ran `git
/// submodule update --init` unsaid, and git refused with its own words ("destination path …
/// already exists and is not an empty directory … Failed to clone 'deps/lib' a second time",
/// screen tests of 2026-12-01). The files stay.
#[test]
fn e2e_opening_a_submodule_not_checked_out_with_files_in_its_folder_says_what_to_do() {
    run_isolated!(
        "e2e_opening_a_submodule_not_checked_out_with_files_in_its_folder_says_what_to_do",
        |area| {
            let f = fixture(area);
            git(area, &["clone", "-q", f.parent.to_str().unwrap(), "clone"]);
            let clone = canonical_path(&area.join("clone")).unwrap();
            assert!(!clone.join("deps/lib/.git").exists());
            fs::write(clone.join("deps/lib/notes.txt"), "mine\n").unwrap();
            fs::write(clone.join("change.txt"), "a change\n").unwrap();
            let mut d = Driver::open(&clone);
            d.run_until("the submodule", |app| submodule(app, "deps/lib").is_some());
            d.settle();

            d.click_label("Submodule actions: deps/lib");
            d.settle();
            assert!(
                d.has("\u{E256} Initialize and Open This Submodule"),
                "{:?}",
                d.visible_labels()
            );
            let before = ctrlgit_core::get_git_command_log().len();
            d.click_label("\u{E256} Initialize and Open This Submodule");
            d.settle();
            let ran: Vec<String> = ctrlgit_core::get_git_command_log()[before..]
                .iter()
                .map(|entry| entry.command.clone())
                .filter(|command| command.contains("submodule"))
                .collect();
            assert!(ran.is_empty(), "no git submodule run: {ran:?}");
            let status = status_text(&d.app);
            assert!(
                status.contains("not checked out") && status.contains("notes.txt"),
                "{status}"
            );
            assert!(!status.contains("destination path"), "{status}");
            assert_eq!(
                fs::read_to_string(clone.join("deps/lib/notes.txt")).unwrap(),
                "mine\n"
            );
            assert_eq!(d.app.repo_root, clone.to_string_lossy());
        }
    );
}

/// A submodule deinitialized (its clone left in `.git/modules`), then a file of the user's saved
/// in its folder under the name of one it tracks: `git submodule update --init` would check the
/// submodule out over it with `checkout -f`, with no word and nothing in the bin (code review
/// 2026-12-01b, C2). *Initialize and Open This Submodule* and *Initialize* refuse it on the click,
/// run no git, and name the files; they stay as they are.
#[test]
fn e2e_initialize_never_writes_over_a_users_file_named_like_a_tracked_one() {
    run_isolated!(
        "e2e_initialize_never_writes_over_a_users_file_named_like_a_tracked_one",
        |area| {
            let f = fixture(area);
            git(&f.parent, &["submodule", "deinit", "-q", "-f", "deps/lib"]);
            assert!(f.parent.join(".git/modules/deps/lib").is_dir());
            fs::write(f.parent.join("deps/lib/lib.txt"), "my own notes\n").unwrap();
            fs::write(f.parent.join("change.txt"), "a change\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.run_until("the submodule, not checked out", |app| {
                submodule(app, "deps/lib").is_some_and(|s| !s.initialized)
            });
            d.settle();
            for entry in [
                "\u{E256} Initialize and Open This Submodule",
                "\u{E20C} Initialize deps/lib",
            ] {
                d.click_label("Submodule actions: deps/lib");
                d.settle();
                let before = ctrlgit_core::get_git_command_log().len();
                d.click_label(entry);
                d.settle();
                let ran: Vec<String> = ctrlgit_core::get_git_command_log()[before..]
                    .iter()
                    .map(|entry| entry.command.clone())
                    .filter(|command| command.contains("submodule"))
                    .collect();
                assert!(ran.is_empty(), "{entry}: no git submodule run: {ran:?}");
                assert_eq!(d.dialog_title(), None);
                let status = status_text(&d.app);
                assert!(
                    status.contains("not checked out") && status.contains("lib.txt"),
                    "{entry}: {status}"
                );
                assert!(!f.parent.join("deps/lib/.git").exists(), "{entry}");
                assert_eq!(
                    fs::read_to_string(f.parent.join("deps/lib/lib.txt")).unwrap(),
                    "my own notes\n",
                    "{entry}"
                );
                assert!(!d.app.repo_root.ends_with("lib"), "{}", d.app.repo_root);
            }
        }
    );
}

/// Code review 2026-12-01b, M2: *Deinitialize Submodule…* reads what `git submodule deinit`
/// deletes with the folder when it opens and names it before the click: without *Force* it says
/// git refuses and its button stays off; with it, where the work goes. With the bin on the
/// changed file goes there first, and the status bar says so; with it off, it is deleted, as the
/// dialog said.
fn deinitialize_names_the_work_and_bins_it_as_said(area: &Path, bin: bool) {
    let f = fixture(area);
    let parent = canonical_path(&f.parent).unwrap();
    let sub = parent.join("deps/lib");
    fs::write(sub.join("lib.txt"), "MY LOCAL SECRET\n").unwrap();
    let config = CtrlGitConfig {
        discard_to_trash: bin,
        ..test_config()
    };
    let mut d = Driver::open_with_config(&parent, config);
    d.run_until("the submodule", |app| submodule(app, "deps/lib").is_some());
    d.settle();
    d.app.open_deinit_submodule("deps/lib");
    d.run_until("what the submodule holds", |app| {
        matches!(&app.prompt_modal, Some(PromptModal::DeinitSubmodule(form)) if form.lost.is_some())
    });
    d.settle();
    assert_eq!(d.dialog_title().as_deref(), Some("Deinitialize Submodule"));
    let warning = Codicon::Warning.glyph();
    let drawn = d.visible_labels().join("\n");
    assert!(
        drawn.contains(&format!(
            "{warning} It has uncommitted work (1 changed and 0 untracked file(s)), which git \
             refuses to delete without Force."
        )),
        "{drawn}"
    );
    // Named, as *Discard Submodule Changes…* names them (Windows verification of 2026-12-02).
    assert!(
        drawn.lines().any(|line| line.trim() == "lib.txt"),
        "{drawn}"
    );
    d.click_label("Deinitialize Submodule");
    d.settle();
    assert!(sub.join(".git").exists(), "the button is off without Force");
    assert_eq!(
        fs::read_to_string(sub.join("lib.txt")).unwrap(),
        "MY LOCAL SECRET\n"
    );

    d.click_label("Force (--force: delete its uncommitted work too)");
    d.settle();
    let bin_name = ctrlgit_core::trash::bin_name();
    let fate = if bin {
        format!("to the {bin_name} first")
    } else {
        "deleted for good".to_string()
    };
    let drawn = d.visible_labels().join("\n");
    assert!(
        drawn.contains(&format!(
            "{warning} What no commit holds goes with its folder, {fate}: 1 changed and 0 \
             untracked file(s)."
        )),
        "{drawn}"
    );
    assert!(
        drawn.lines().any(|line| line.trim() == "lib.txt"),
        "{drawn}"
    );
    d.click_label("Deinitialize Submodule");
    // The job's end too, not only a read that saw the submodule deinitialized: a refresh of the
    // watcher can read it after `git submodule deinit -f` and before the job ends and says so
    // (unstable on Windows in the suite of the 0.33's phase 10b).
    d.run_until("the submodule deinitialized and its job done", |app| {
        jobs_and_their_refresh_done(app)
            && submodule(app, "deps/lib").is_some_and(|s| !s.initialized)
    });
    d.settle();
    assert!(!sub.join("lib.txt").exists());
    let status = status_text(&d.app);
    assert!(
        status.starts_with("Deinitialized submodule 'deps/lib'"),
        "{status}"
    );
    assert_eq!(
        status.contains(&format!("what its folder held is in the {bin_name}")),
        bin,
        "{status}"
    );
    assert_eq!(secret_in_the_bin(area), bin, "bin {bin}");
}

#[test]
fn e2e_deinitialize_names_the_work_and_bins_it_with_the_bin_on() {
    run_isolated!(
        "e2e_deinitialize_names_the_work_and_bins_it_with_the_bin_on",
        |area| deinitialize_names_the_work_and_bins_it_as_said(area, true)
    );
}

#[test]
fn e2e_deinitialize_names_the_work_and_deletes_it_with_the_bin_off() {
    run_isolated!(
        "e2e_deinitialize_names_the_work_and_deletes_it_with_the_bin_off",
        |area| deinitialize_names_the_work_and_bins_it_as_said(area, false)
    );
}

/// *Deinitialize Submodule…* deletes the submodule's files: red in its menu, as *Discard* and
/// *Delete* beside it (0.34 plan, phase 8).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn submodule_deinit__e2e_its_menu_entry_is_red() {
    run_isolated!("submodule_deinit__e2e_its_menu_entry_is_red", |area| {
        let f = fixture(area);
        let parent = canonical_path(&f.parent).unwrap();
        let mut d = Driver::open(&parent);
        d.run_until("the submodule", |app| submodule(app, "deps/lib").is_some());
        d.settle();
        d.context_click_label("Submodule deps/lib");
        d.settle();
        let color = |words: &str| {
            d.texts
                .iter()
                .find(|t| t.text.contains(words))
                .unwrap_or_else(|| panic!("{words}: {:?}", d.visible_labels()))
                .color
        };
        assert_eq!(color("Deinitialize Submodule"), crate::theme::danger());
        assert_ne!(color("Copy Full Path"), crate::theme::danger());
    });
}

/// Code review 2026-12-01b, B12: *Git: Open Submodule…* and *Git: Deinitialize Submodule…* in the
/// palette, as the submodule's menu has them: the second step lists the submodules (only those
/// checked out for *Deinitialize*), and goes the same way as the menu.
#[test]
fn e2e_a_submodule_is_opened_and_deinitialized_from_the_palette() {
    run_isolated!(
        "e2e_a_submodule_is_opened_and_deinitialized_from_the_palette",
        |area| {
            let f = fixture(area);
            let parent = canonical_path(&f.parent).unwrap();
            let mut d = Driver::open(&parent);
            d.run_until("the submodule", |app| submodule(app, "deps/lib").is_some());
            d.settle();
            let context = d.app.palette_context();
            assert_eq!(PaletteCommand::OpenSubmodule.unavailable(&context), None);
            assert_eq!(PaletteCommand::DeinitSubmodule.unavailable(&context), None);

            d.app
                .execute_palette_command(PaletteCommand::DeinitSubmodule);
            d.settle();
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::DeinitSubmodule)
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("what the submodule holds", |app| {
                matches!(&app.prompt_modal, Some(PromptModal::DeinitSubmodule(form)) if form.lost.is_some())
            });
            d.settle();
            assert!(
                d.has("It holds nothing that its commit does not: nothing is lost."),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Deinitialize Submodule");
            d.run_until("the submodule deinitialized", |app| {
                submodule(app, "deps/lib").is_some_and(|s| !s.initialized)
            });
            d.settle();
            let context = d.app.palette_context();
            assert_eq!(
                PaletteCommand::DeinitSubmodule.unavailable(&context),
                Some("No submodule is checked out")
            );

            d.app.execute_palette_command(PaletteCommand::OpenSubmodule);
            d.settle();
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::OpenSubmodule)
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the submodule initialized and opened", |app| {
                app.repo_root.ends_with("lib")
            });
            assert!(parent.join("deps/lib/.git").exists());
        }
    );
}

/// *Copy Relative Path* of a submodule copies its path and says it copied a path, not a
/// branch name (interface review 0.33, B3).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn submodule_status__e2e_copy_relative_path_copies_the_path_and_says_so() {
    run_isolated!(
        "submodule_status__e2e_copy_relative_path_copies_the_path_and_says_so",
        |area| {
            let f = fixture(area);
            let mut d = Driver::open(&f.parent);
            d.settle();
            d.run_until("the submodule", |app| submodule(app, "deps/lib").is_some());
            d.settle();
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E1CA} Copy Relative Path");
            d.settle();
            assert_eq!(d.copied.as_deref(), Some("deps/lib"));
            assert_eq!(status_text(&d.app), "Copied the relative path: deps/lib");
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E1CA} Copy Full Path");
            d.settle();
            let full = d.copied.clone().expect("the full path");
            assert!(
                Path::new(&full).is_absolute() && full.ends_with("lib"),
                "{full}"
            );
            assert_eq!(status_text(&d.app), format!("Copied the full path: {full}"));
        }
    );
}

/// A submodule's menu starts with what is done every day (open, update, edit) and ends with
/// what discards or deletes (red: seen in the window) (interface review 0.33, X10).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn submodule_status__e2e_the_menu_starts_with_open_and_ends_with_delete() {
    run_isolated!(
        "submodule_status__e2e_the_menu_starts_with_open_and_ends_with_delete",
        |area| {
            let f = fixture(area);
            let mut d = Driver::open(&f.parent);
            d.settle();
            d.run_until("the submodule", |app| submodule(app, "deps/lib").is_some());
            d.settle();
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            let order = [
                "\u{E256} Open This Submodule",
                "\u{E094} Update deps/lib",
                "\u{E3B4} Edit deps/lib\u{2026}",
                "\u{E1CA} Copy Relative Path",
                "\u{E08A} Discard Submodule Changes\u{2026}",
                "\u{E4A6} Delete This Submodule\u{2026}",
            ];
            let tops: Vec<f32> = order
                .iter()
                .map(|label| text_rect(&d, label).top())
                .collect();
            assert!(
                tops.windows(2).all(|pair| pair[0] < pair[1]),
                "{order:?} at {tops:?}"
            );
        }
    );
}

/// The lock file a stopped git left in a submodule's Git directory (`.git/modules/<name>`) is
/// offered for removal from the parent, as the messages say: after an update git could not run,
/// and after a discard refused before the bin took anything. Not while CtrlGit works in that
/// submodule, open in a tab of its own.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn operation_stale_lock_file__e2e_a_submodules_lock_is_offered_for_removal() {
    run_isolated!(
        "operation_stale_lock_file__e2e_a_submodules_lock_is_offered_for_removal",
        |area| {
            let f = fixture(area);
            let sub = f.parent.join("deps/lib");
            git(&sub, &["checkout", "-q", &f.second]);
            fs::write(sub.join("lib.txt"), "my edit\n").unwrap();
            let lock = f.parent.join(".git/modules/deps/lib/index.lock");
            leave_old_lock(&lock);
            let mut d = Driver::open(&f.parent);
            d.run_until("the submodule", |app| submodule(app, "deps/lib").is_some());
            d.settle();
            let offered = |app: &CtrlGitApp| {
                matches!(app.prompt_modal, Some(PromptModal::RemoveStaleLock { .. }))
            };

            // Git stopped by it.
            let ctx = d.ctx.clone();
            let update = SidebarAction::UpdateSubmodule {
                path: "deps/lib".to_string(),
                recursive: false,
            };
            d.app.handle_sidebar_action(&ctx, update);
            d.run_until("the offer after the update", offered);
            d.settle();
            assert!(
                shows(&d, "in a submodule of this repository") && shows(&d, "modules"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Keep it");
            d.run_until("the update's refresh", jobs_and_their_refresh_done);
            d.settle();
            assert!(lock.exists(), "kept");

            // A git of CtrlGit's at work in the submodule may be the one that holds it.
            let error = format!("fatal: Unable to create '{}': File exists.", lock.display());
            let busy = sub.to_str().unwrap().to_string();
            d.app.git_actions.insert(busy.clone(), "Pull".to_string());
            assert!(!d.app.offer_stale_lock_removal(&error));
            d.app.git_actions.remove(&busy);

            // CtrlGit's own refusal, before the bin takes the file.
            let discard = |d: &mut Driver| {
                d.app.open_discard_submodule("deps/lib");
                d.run_until("the preview", |app| {
                    matches!(&app.prompt_modal,
                        Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
                });
                d.settle();
                d.settle();
                d.click_label("Discard Submodule Changes");
            };
            discard(&mut d);
            d.run_until("the offer after the discard", offered);
            d.settle();
            assert_eq!(
                fs::read_to_string(sub.join("lib.txt")).unwrap(),
                "my edit\n"
            );
            d.click_label("Remove lock file");
            d.run_until("the lock gone", jobs_and_their_refresh_done);
            d.settle();
            assert!(!lock.exists(), "{}", status_text(&d.app));
            discard(&mut d);
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            d.settle();
            let status = status_text(&d.app);
            assert_eq!(head_hash(&sub), f.first, "{status}");
            assert_eq!(fs::read_to_string(sub.join("lib.txt")).unwrap(), "v1\n");
        }
    );
}

/// A git at work in the parent may hold the lock of a submodule open in a tab of its own, also of
/// one its `.gitmodules` no longer names: nothing is offered until it has ended.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn operation_stale_lock_file__e2e_nothing_is_offered_while_the_parent_repository_is_at_work() {
    run_isolated!(
        "operation_stale_lock_file__e2e_nothing_is_offered_while_the_parent_repository_is_at_work",
        |area| {
            let f = fixture(area);
            let inside = f.parent.join("inside");
            git(
                &f.parent,
                &["clone", "-q", f.parent.to_str().unwrap(), "inside"],
            );
            let lock = inside.join(".git/index.lock");
            leave_old_lock(&lock);
            fs::write(inside.join("new.txt"), "new\n").unwrap(); // `open` waits for a change
            let mut d = Driver::open(&inside);
            d.settle();
            let error = format!("fatal: Unable to create '{}': File exists.", lock.display());
            let busy = f.parent.to_str().unwrap().to_string();
            d.app.git_actions.insert(busy.clone(), "Pull".to_string());
            assert!(!d.app.offer_stale_lock_removal(&error));
            d.app.git_actions.remove(&busy);
            assert!(d.app.offer_stale_lock_removal(&error));
        }
    );
}

/// The tab of a submodule deinitialized in a terminal, with the parent's changes above it
/// (ALTRUI-8 of the data loss hunt): the refresh showed the parent there, and its Hard Reset threw
/// the parent's changes away saying that nothing went. The tab keeps what it showed, the status bar
/// says it, the question opened from what is still on screen is refused, and so is a commit.
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
#[test]
fn reset_hard__e2e_the_tab_of_a_submodule_gone_never_resets_the_repository_above() {
    run_isolated!(
        "reset_hard__e2e_the_tab_of_a_submodule_gone_never_resets_the_repository_above",
        |area| {
            let f = fixture(area);
            let lib = f.parent.join("deps/lib");
            fs::write(lib.join("lib.txt"), "mine\n").unwrap();
            let above = git_stdout(&f.parent, &["status", "--porcelain", "--", ":!deps"]);
            assert!(
                !above.trim().is_empty(),
                "the parent has changes of its own"
            );
            let head = head_hash(&f.parent);
            let mut d = Driver::open(&lib);
            d.settle();
            let shown = d.app.repo_state.as_ref().unwrap().rows[0].hash.clone();
            git(&f.parent, &["submodule", "deinit", "-q", "-f", "deps/lib"]);
            d.app.refresh_state();
            d.run_until("the refresh to say it", |app| {
                !app.is_refreshing
                    // First what it is, for the bar shows the start.
                    && status_text(app).starts_with("This is no longer a Git repository")
                    && crate::app::is_warning_status(&status_text(app))
            });
            assert!(d.app.repo_root.ends_with("lib"), "{}", d.app.repo_root);
            assert_eq!(d.app.repo_state.as_ref().unwrap().rows[0].hash, shown);

            for hash in [shown, head.clone()] {
                d.app
                    .request_destructive(DestructiveAction::HardReset { hash });
                d.run_until("the question refused", |app| {
                    matches!(
                        &app.prompt_modal,
                        Some(PromptModal::DestructiveConfirm {
                            read: GuardRead::Read(Ok(read)),
                            ..
                        }) if read.preview.refusal.as_deref().is_some_and(|why| why.contains("its .git is gone"))
                    )
                });
                d.settle();
                assert_eq!(d.enabled("Hard Reset"), Some(false));
                d.click_label("Cancel");
                d.settle();
            }
            d.app
                .commit_staged("not there".into(), false, false, false, false);
            d.run_until("the commit refused", |app| {
                super::hooks::idle(app) && status_text(app).contains("its .git is gone")
            });
            assert_eq!(head_hash(&f.parent), head);
            assert_eq!(
                git_stdout(&f.parent, &["status", "--porcelain", "--", ":!deps"]),
                above
            );
        }
    );
}
