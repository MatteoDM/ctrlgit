//! Exploratory tests of the review of 2026-11-25 (reviewer `flowc`): flow C, submodules and
//! nested repositories, used through the whole app.

#[allow(unused_imports)]
use super::*;
#[allow(unused_imports)]
use crate::modals::command_palette::{PaletteCommand, PaletteMode, PickKind};

/// `inner` (one commit), `library` (one file and `inner` at `sub/inner`), and `parent` with
/// `library` at `deps/lib` and at `Third Party/x` (a name with a space), all checked out
/// recursively and committed; `working.txt` untracked in the parent (the driver waits for a
/// change).
struct Fx {
    library: PathBuf,
    parent: PathBuf,
}

fn global(area: &Path) {
    for (key, value) in [
        ("protocol.file.allow", "always"),
        ("user.name", "CtrlGit FlowC"),
        ("user.email", "flowc@example.invalid"),
        ("core.autocrlf", "false"),
        ("init.defaultBranch", "main"),
    ] {
        git(area, &["config", "--global", key, value]);
    }
}

fn fx(area: &Path) -> Fx {
    global(area);
    let inner = area.join("inner");
    fs::create_dir_all(&inner).unwrap();
    git(&inner, &["init", "-q", "-b", "main"]);
    fs::write(inner.join("inner.txt"), "i1\n").unwrap();
    git(&inner, &["add", "."]);
    git(&inner, &["commit", "-qm", "inner"]);

    let library = area.join("library");
    fs::create_dir_all(&library).unwrap();
    git(&library, &["init", "-q", "-b", "main"]);
    fs::write(library.join("lib.txt"), "v1\n").unwrap();
    git(&library, &["add", "."]);
    git(&library, &["commit", "-qm", "lib v1"]);
    git(
        &library,
        &[
            "submodule",
            "add",
            "-q",
            inner.to_str().unwrap(),
            "sub/inner",
        ],
    );
    git(&library, &["commit", "-qm", "lib with inner"]);

    let parent = area.join("parent");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    fs::write(parent.join("README.md"), "# parent\n").unwrap();
    git(&parent, &["add", "."]);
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
    git(
        &parent,
        &[
            "submodule",
            "add",
            "-q",
            library.to_str().unwrap(),
            "Third Party/x",
        ],
    );
    git(
        &parent,
        &["submodule", "update", "-q", "--init", "--recursive"],
    );
    git(&parent, &["commit", "-qm", "add the library twice"]);
    fs::write(parent.join("working.txt"), "a change\n").unwrap();
    Fx {
        library,
        parent: canonical_path(&parent).unwrap(),
    }
}

fn sub_of<'a>(app: &'a CtrlGitApp, path: &str) -> Option<&'a ctrlgit_core::types::Submodule> {
    app.repo_state
        .as_ref()?
        .submodules
        .iter()
        .find(|s| s.path == path)
}

fn listed_inside(app: &CtrlGitApp, path: &str) -> bool {
    app.repo_state
        .as_ref()
        .is_some_and(|r| r.working.is_work_inside_submodule(path))
}

fn listed_unstaged(app: &CtrlGitApp, path: &str) -> bool {
    app.repo_state
        .as_ref()
        .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == path))
}

/// The paths `git status --porcelain` lists, with their two-letter state.
fn porcelain(repo: &Path) -> Vec<String> {
    git_stdout(repo, &["status", "--porcelain"])
        .lines()
        .map(str::to_string)
        .collect()
}

/// Notes for the reviewer, kept past the isolated child (its output shows only on failure).
fn note(text: impl AsRef<str>) {
    use std::io::Write;
    let path = std::env::var_os("FLOWC_LOG").map(PathBuf::from);
    if let Some(path) = path
        && let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = writeln!(file, "{}", text.as_ref());
    }
    println!("{}", text.as_ref());
}

/// Clicks the row of `path` in the list of changes (not the sidebar's row of the same name):
/// the text left of its Stage button, on its line.
fn click_change_row(d: &mut Driver, path: &str) {
    let at = change_row_pos(d, path);
    d.click(at);
    d.settle();
}

fn change_row_pos(d: &Driver, path: &str) -> Pos2 {
    let stage = d
        .widget_matches(&format!("Stage {path}"))
        .first()
        .map(|w| w.rect)
        .unwrap_or_else(|| panic!("no row for {path}: {:?}", d.visible_labels()));
    let y = stage.center().y;
    let last = path.trim_end_matches('/').rsplit('/').next().unwrap_or(path);
    let mut on_row: Vec<&TextHit> = d
        .texts
        .iter()
        .filter(|t| {
            (t.center.y - y).abs() < 8.0
                && t.center.x < stage.min.x
                && t.center.x > stage.min.x - 420.0
                && (t.text.contains(last) || path.contains(t.text.trim_end_matches('/')))
                && !t.text.trim().is_empty()
        })
        .collect();
    on_row.sort_by(|a, b| b.center.x.total_cmp(&a.center.x));
    on_row
        .first()
        .map(|t| t.center)
        .unwrap_or_else(|| panic!("no text of {path} on its row"))
}

/// The texts drawn inside the open dialog.
fn dialog_texts(d: &Driver) -> Vec<String> {
    let Some(title) = d.dialog_title() else {
        return Vec::new();
    };
    let Some((rect, _)) = d.window(&title) else {
        return Vec::new();
    };
    d.texts
        .iter()
        .filter(|t| rect.contains(t.center))
        .map(|t| t.text.clone())
        .collect()
}

fn path_view(d: &mut Driver) {
    if d.has("Path View") {
        d.click_label("Path View");
        d.settle();
    }
}

fn tree_view(d: &mut Driver) {
    if d.has("Tree View") {
        d.click_label("Tree View");
        d.settle();
    }
}

/// Clicks the widget labelled `label` nearest to `near` (a menu's entry rather than the
/// panel's button of the same name).
fn click_nearest(d: &mut Driver, label: &str, near: Pos2) {
    let mut found: Vec<Pos2> = d
        .widget_matches(label)
        .iter()
        .map(|w| w.rect.center())
        .collect();
    assert!(!found.is_empty(), "no {label}: {:?}", d.visible_labels());
    found.sort_by(|a, b| a.distance(near).total_cmp(&b.distance(near)));
    d.click(found[0]);
    d.settle();
}

/// Right-clicks the row of `path` in the list of changes; returns where.
fn context_change_row(d: &mut Driver, path: &str) -> Pos2 {
    let at = change_row_pos(d, path);
    d.click_with(at, PointerButton::Secondary);
    d.settle();
    at
}

fn discard_button() -> String {
    format!(
        "{} Discard Submodule Changes\u{2026}",
        Codicon::Discard.glyph()
    )
}

fn open_button() -> String {
    format!("{} Open Submodule", Codicon::Folder.glyph())
}

fn wait_preview(d: &mut Driver) {
    d.run_until("what would be discarded", |app| {
        matches!(
            &app.prompt_modal,
            Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some()
        )
    });
    d.settle();
}

/// Work two levels down (a nested submodule's changed and untracked files) is listed as git
/// lists it, its panel's discard says what goes, and only what was confirmed goes: the
/// untracked file stays unless ticked.
#[test]
fn e2e_flowc_nested_submodule_work_is_listed_and_discarded_only_as_confirmed() {
    run_isolated!(
        "e2e_flowc_nested_submodule_work_is_listed_and_discarded_only_as_confirmed",
        |area| {
            let f = fx(area);
            let inner = f.parent.join("deps/lib/sub/inner");
            fs::write(inner.join("inner.txt"), "edited\n").unwrap();
            fs::write(inner.join("new.txt"), "new\n").unwrap();
            assert!(
                porcelain(&f.parent).contains(&" M deps/lib".to_string()),
                "{:?}",
                porcelain(&f.parent)
            );
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("the submodule among the changes", |app| {
                listed_inside(app, "deps/lib")
            });
            d.settle();
            let sub = sub_of(&d.app, "deps/lib").unwrap().clone();
            assert_eq!(
                sub.work_inside_words(),
                Some("modified content, untracked content"),
                "{sub:?}"
            );
            assert!(
                d.has_text_starting_with("modified content, untracked content")
                    || d.visible_labels()
                        .iter()
                        .any(|l| l.contains("modified content, untracked content")),
                "{:?}",
                d.visible_labels()
            );

            // Its panel, from the list view this time.
            path_view(&mut d);
            click_change_row(&mut d, "deps/lib");
            assert!(
                d.has_text_starting_with("Uncommitted changes inside the submodule"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label(&discard_button());
            d.settle();
            wait_preview(&mut d);
            let labels = d.visible_labels();
            assert!(
                labels.iter().any(|l| l.contains("inner.txt")),
                "the nested file is named: {labels:?}"
            );
            assert!(
                labels.iter().any(|l| l.contains("new.txt")),
                "the nested untracked file is named: {labels:?}"
            );
            d.click_label("Discard Submodule Changes");
            d.run_until("the discard done", jobs_and_their_refresh_done);
            d.settle();
            assert_eq!(fs::read_to_string(inner.join("inner.txt")).unwrap(), "i1\n");
            assert!(
                inner.join("new.txt").exists(),
                "the untracked file was not ticked: it stays"
            );
            // What is left is what git says.
            assert!(
                porcelain(&f.parent).contains(&" M deps/lib".to_string()),
                "{:?}",
                porcelain(&f.parent)
            );
            d.run_until(
                "the submodule still listed, untracked content only",
                |app| {
                    listed_inside(app, "deps/lib")
                        && sub_of(app, "deps/lib")
                            .is_some_and(|s| s.work_inside_words() == Some("untracked content"))
                },
            );
        }
    );
}

/// A submodule at another commit with work inside: its panel stands above the diff of its
/// commit. Each of the panel's buttons does what it says there too (escaped-bug class 2), and
/// a file view left on from the row before does not hide the panel.
#[test]
fn e2e_flowc_the_panel_above_a_moved_submodules_diff_has_working_buttons() {
    run_isolated!(
        "e2e_flowc_the_panel_above_a_moved_submodules_diff_has_working_buttons",
        |area| {
            let f = fx(area);
            let sub = f.parent.join("deps/lib");
            fs::write(sub.join("lib.txt"), "v2\n").unwrap();
            git(&sub, &["commit", "-qam", "lib v2 in the submodule"]);
            fs::write(sub.join("lib.txt"), "v3 uncommitted\n").unwrap();
            assert!(porcelain(&f.parent).contains(&" M deps/lib".to_string()));
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("the moved submodule listed", |app| {
                listed_unstaged(app, "deps/lib")
                    && sub_of(app, "deps/lib").is_some_and(|s| s.is_dirty() && s.is_moved())
            });
            d.settle();
            path_view(&mut d);

            // A file view left on from the row selected before.
            click_change_row(&mut d, "working.txt");
            d.app.diff_file_mode = true;
            d.settle();
            click_change_row(&mut d, "deps/lib");
            d.run_until("its diff", |app| !app.diff_loading);
            d.settle();
            note(format!(
                "moved submodule with the file view left on: {:?}",
                d.texts
                    .iter()
                    .filter(|t| t.center.x > 300.0 && t.center.y > 120.0 && t.center.y < 400.0)
                    .map(|t| t.text.clone())
                    .collect::<Vec<_>>()
            ));
            assert!(
                d.has_text_starting_with("It also has uncommitted changes inside"),
                "the panel shows with the file view left on: file mode {} {:?}",
                d.app.diff_file_mode,
                d.visible_labels()
            );
            d.app.diff_file_mode = false;
            d.settle();
            assert!(
                d.has_text_starting_with("It also has uncommitted changes inside"),
                "{:?}",
                d.visible_labels()
            );

            // Discard Submodule Changes… of this panel opens the dialog.
            assert_eq!(d.widget_matches(&discard_button()).len(), 1);
            d.click_label(&discard_button());
            d.settle();
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::DiscardSubmodule(_))),
                "the panel's discard opens its dialog"
            );
            wait_preview(&mut d);
            assert!(
                d.has_text_starting_with("Its HEAD goes from"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            // Open Submodule of this panel opens it in a tab.
            let tabs = d.app.open_repo_tabs.len();
            d.click_label(&open_button());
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

/// The row's right-click menu, in the list and in the tree: Open Submodule and Discard
/// Submodule Changes… each do what they say; a Stage of the row stages nothing and says why.
#[test]
fn e2e_flowc_the_row_menu_of_a_submodule_in_the_list_and_the_tree() {
    run_isolated!(
        "e2e_flowc_the_row_menu_of_a_submodule_in_the_list_and_the_tree",
        |area| {
            let f = fx(area);
            fs::write(f.parent.join("deps/lib/lib.txt"), "edited\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("listed", |app| listed_inside(app, "deps/lib"));
            d.settle();
            for tree in [true, false] {
                if tree {
                    tree_view(&mut d);
                } else {
                    path_view(&mut d);
                }
                let at = if tree {
                    let at = d.text_center("lib").expect("the tree's row");
                    d.click_with(at, PointerButton::Secondary);
                    d.settle();
                    at
                } else {
                    context_change_row(&mut d, "deps/lib")
                };
                assert!(
                    !d.widget_matches(&open_button()).is_empty(),
                    "{tree}: {:?}",
                    d.visible_labels()
                );
                assert!(!d.has("Stash File..."), "no file actions");
                click_nearest(&mut d, &discard_button(), at);
                assert!(
                    matches!(d.app.prompt_modal, Some(PromptModal::DiscardSubmodule(_))),
                    "tree {tree}: the menu's discard opens the dialog"
                );
                wait_preview(&mut d);
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
                assert!(d.app.prompt_modal.is_none());
                assert_eq!(
                    fs::read_to_string(f.parent.join("deps/lib/lib.txt")).unwrap(),
                    "edited\n"
                );
            }
            // Open Submodule from the tree's menu.
            tree_view(&mut d);
            let at = d.text_center("lib").expect("the tree's row");
            d.click_with(at, PointerButton::Secondary);
            d.settle();
            let tabs = d.app.open_repo_tabs.len();
            click_nearest(&mut d, &open_button(), at);
            d.run_until("the submodule opened", |app| {
                app.open_repo_tabs.len() > tabs
            });
        }
    );
}

/// Stash and Discard all around a submodule with work inside: the parent's own file is
/// stashed or discarded, the work inside the submodule stays, and what is said matches.
#[test]
fn e2e_flowc_stash_and_discard_all_leave_the_work_inside_the_submodule() {
    run_isolated!(
        "e2e_flowc_stash_and_discard_all_leave_the_work_inside_the_submodule",
        |area| {
            let f = fx(area);
            let sub = f.parent.join("deps/lib");
            fs::write(sub.join("lib.txt"), "edited inside\n").unwrap();
            fs::write(sub.join("sub/inner/inner.txt"), "nested edit\n").unwrap();
            fs::write(f.parent.join("README.md"), "# parent changed\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("listed", |app| listed_inside(app, "deps/lib"));
            d.settle();

            // Stash from the toolbar.
            d.click_label("Stash");
            d.settle();
            if d.app.prompt_modal.is_some() {
                note(format!("stash dialog: {:?}", d.dialog_title()));
                note(format!("labels: {:?}", d.visible_labels()));
                // Its save button.
                let save = ["Stash", "Save Stash", "Save"]
                    .into_iter()
                    .find(|l| d.window(d.dialog_title().unwrap().as_str()).is_some() && d.has(l));
                if let Some(save) = save {
                    d.click_label(save);
                }
            }
            d.run_until("the stash done", |app| {
                !listed_unstaged(app, "README.md") && !app.is_refreshing
            });
            d.settle();
            note(format!("status after stash: {}", status_text(&d.app)));
            let stashes = git_stdout(&f.parent, &["stash", "list"]);
            assert_eq!(stashes.lines().count(), 1, "{stashes}");
            assert_eq!(
                fs::read_to_string(sub.join("lib.txt")).unwrap(),
                "edited inside\n"
            );
            assert_eq!(
                fs::read_to_string(sub.join("sub/inner/inner.txt")).unwrap(),
                "nested edit\n"
            );
            let stashed = git_stdout(
                &f.parent,
                &["stash", "show", "--include-untracked", "--name-only"],
            );
            assert!(!stashed.contains("deps/lib"), "{stashed}");

            // Pop it back, then Discard all.
            git(&f.parent, &["stash", "pop", "-q"]);
            d.app.refresh_state();
            d.run_until("README changed again", |app| {
                listed_unstaged(app, "README.md")
            });
            d.settle();
            let header = d
                .visible_labels()
                .into_iter()
                .filter(|l| l.contains("submodule"))
                .collect::<Vec<_>>();
            note(format!("header lines: {header:?}"));
            path_view(&mut d);
            d.click_label("Discard");
            d.settle();
            note(format!("discard dialog: {:?}", d.dialog_title()));
            let labels = d.visible_labels();
            note(format!("dialog texts: {:?}", dialog_texts(&d)));
            assert!(d.app.prompt_modal.is_some(), "a discard all asks");
            assert!(
                dialog_texts(&d).iter().any(|l| l.contains("deps/lib")),
                "the confirmation names the submodule it leaves: {:?}",
                dialog_texts(&d)
            );
            let confirm = labels
                .iter()
                .find(|l| l.starts_with("Discard") && *l != "Discard")
                .cloned()
                .unwrap_or_else(|| "Discard All".to_string());
            d.click_label(&confirm);
            d.run_until("the discard done", jobs_and_their_refresh_done);
            d.settle();
            assert_eq!(
                fs::read_to_string(f.parent.join("README.md")).unwrap(),
                "# parent\n"
            );
            assert_eq!(
                fs::read_to_string(sub.join("lib.txt")).unwrap(),
                "edited inside\n",
                "the work inside stays"
            );
            assert_eq!(
                fs::read_to_string(sub.join("sub/inner/inner.txt")).unwrap(),
                "nested edit\n",
                "the nested submodule's work stays"
            );
            note(format!("status after discard: {}", status_text(&d.app)));
        }
    );
}

/// A submodule whose name has a space: listed with its work inside, its panel, its discard,
/// its URL drift and Sync URL from the sidebar menu and from the palette, touching only it.
#[test]
fn e2e_flowc_a_submodule_with_a_space_in_its_name_is_handled_whole() {
    run_isolated!(
        "e2e_flowc_a_submodule_with_a_space_in_its_name_is_handled_whole",
        |area| {
            let f = fx(area);
            let x = f.parent.join("Third Party/x");
            fs::write(x.join("lib.txt"), "edited x\n").unwrap();
            git(
                &f.parent,
                &[
                    "config",
                    "submodule.Third Party/x.url",
                    "https://example.invalid/mirror.git",
                ],
            );
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("listed with its drift", |app| {
                listed_inside(app, "Third Party/x")
                    && sub_of(app, "Third Party/x")
                        .is_some_and(|s| s.url_drift.as_ref().is_some_and(|u| u.needs_sync()))
            });
            d.settle();
            assert!(d.has("URL \u{2260}"), "{:?}", d.visible_labels());
            assert!(
                sub_of(&d.app, "deps/lib").is_some_and(|s| s.url_drift.is_none()),
                "the other submodule is not drifting"
            );

            // Its panel and the discard from it.
            path_view(&mut d);
            click_change_row(&mut d, "Third Party/x");
            assert!(
                d.has_text_starting_with("Uncommitted changes inside the submodule"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label(&discard_button());
            wait_preview(&mut d);
            assert!(
                d.has("Put submodule 'Third Party/x' back as this repository records it?"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Discard Submodule Changes");
            d.run_until("x discarded", |app| {
                !listed_inside(app, "Third Party/x") && app.local_jobs_pending == 0
            });
            assert_eq!(fs::read_to_string(x.join("lib.txt")).unwrap(), "v1\n");

            // Sync URL from its sidebar menu.
            d.context_click_label("Submodule Third Party/x");
            d.settle();
            d.click_label("\u{E094} Sync URL (git submodule sync)");
            d.run_until("synced", |app| {
                sub_of(app, "Third Party/x").is_some_and(|s| s.url_drift.is_none())
                    && app.local_jobs_pending == 0
            });
            let declared = f.library.to_str().unwrap().to_string();
            assert_eq!(
                git_stdout(
                    &f.parent,
                    &["config", "--get", "submodule.Third Party/x.url"]
                )
                .trim(),
                declared
            );

            // Drift again; the palette lists only it and syncs it.
            git(
                &f.parent,
                &[
                    "config",
                    "submodule.Third Party/x.url",
                    "https://example.invalid/mirror2.git",
                ],
            );
            git(
                &f.parent,
                &[
                    "config",
                    "submodule.deps/lib.url",
                    "https://example.invalid/keep-me.git",
                ],
            );
            git(&f.parent, &["config", "submodule.deps/lib.active", "false"]);
            d.app.refresh_state();
            d.run_until("drift read", |app| {
                sub_of(app, "Third Party/x").is_some_and(|s| s.url_drift.is_some())
            });
            d.settle();
            d.app
                .execute_palette_command(PaletteCommand::SyncSubmoduleUrl);
            d.settle();
            assert_eq!(d.app.command_palette.mode, PaletteMode::Pick);
            let items: Vec<String> = d
                .app
                .command_palette
                .pick_items
                .iter()
                .map(|i| i.value.clone())
                .collect();
            assert_eq!(items, vec!["Third Party/x".to_string()]);
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("synced from the palette", |app| {
                sub_of(app, "Third Party/x").is_some_and(|s| s.url_drift.is_none())
                    && app.local_jobs_pending == 0
            });
            assert_eq!(
                git_stdout(
                    &f.parent,
                    &["config", "--get", "submodule.Third Party/x.url"]
                )
                .trim(),
                declared
            );
            assert_eq!(
                git_stdout(&f.parent, &["config", "--get", "submodule.deps/lib.url"]).trim(),
                "https://example.invalid/keep-me.git",
                "the other submodule's URL is left"
            );
        }
    );
}

/// `ignore = untracked`, `ignore = dirty` and `ignore = all`: the list follows what `git status`
/// lists, no more, no less.
#[test]
fn e2e_flowc_ignore_settings_list_what_git_status_lists() {
    run_isolated!(
        "e2e_flowc_ignore_settings_list_what_git_status_lists",
        |area| {
            let f = fx(area);
            let lib = f.parent.join("deps/lib");
            let x = f.parent.join("Third Party/x");
            // deps/lib: untracked only, ignored as `untracked`.
            git(
                &f.parent,
                &[
                    "config",
                    "-f",
                    ".gitmodules",
                    "submodule.deps/lib.ignore",
                    "untracked",
                ],
            );
            // Third Party/x: changed inside and at another commit, ignored as `all`.
            git(
                &f.parent,
                &[
                    "config",
                    "-f",
                    ".gitmodules",
                    "submodule.Third Party/x.ignore",
                    "all",
                ],
            );
            git(&f.parent, &["commit", "-qam", "ignore settings"]);
            fs::write(lib.join("scratch.txt"), "untracked\n").unwrap();
            fs::write(lib.join("sub/inner/scratch.txt"), "untracked nested\n").unwrap();
            fs::write(x.join("lib.txt"), "v2\n").unwrap();
            git(&x, &["commit", "-qam", "x moved"]);
            fs::write(x.join("lib.txt"), "v3\n").unwrap();
            let status = porcelain(&f.parent);
            assert_eq!(status, vec!["?? working.txt".to_string()], "{status:?}");
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.settle();
            d.run_until("the submodules read", |app| {
                sub_of(app, "deps/lib").is_some_and(|s| s.untracked.is_some())
                    || sub_of(app, "deps/lib").is_some()
            });
            refocus(&mut d);
            let listed: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .working
                .unstaged
                .iter()
                .map(|f| f.path.clone())
                .collect();
            assert_eq!(
                listed,
                vec!["working.txt".to_string()],
                "git lists {status:?}"
            );
            assert_eq!(d.app.repo_state.as_ref().unwrap().changes, 1);

            // `dirty`: a change inside is not listed either.
            git(
                &f.parent,
                &[
                    "config",
                    "-f",
                    ".gitmodules",
                    "submodule.deps/lib.ignore",
                    "dirty",
                ],
            );
            fs::write(lib.join("lib.txt"), "changed\n").unwrap();
            let status = porcelain(&f.parent);
            refocus(&mut d);
            let listed: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .working
                .unstaged
                .iter()
                .map(|f| f.path.clone())
                .collect();
            let git_listed: Vec<String> = status.iter().map(|l| l[3..].to_string()).collect();
            let mut listed_sorted = listed.clone();
            listed_sorted.sort();
            let mut git_sorted = git_listed.clone();
            git_sorted.sort();
            assert_eq!(listed_sorted, git_sorted, "git: {status:?}");
        }
    );
}

fn refocus(d: &mut Driver) {
    d.step_with(Vec::new(), |raw| raw.focused = false);
    d.step_with(Vec::new(), |raw| raw.focused = true);
    d.app.refresh_state();
    d.run_until("the refresh", |app| {
        !app.is_refreshing && app.reads_pending == 0
    });
    d.settle();
}

/// A plain repository with two nested repositories: `my repo` (a space, one commit, no remote)
/// and `fresh` (no commit).
fn nested_fx(area: &Path) -> PathBuf {
    global(area);
    let repo = fixture_repo(area);
    let mine = repo.join("my repo");
    fs::create_dir_all(&mine).unwrap();
    git(&mine, &["init", "-q", "-b", "main"]);
    fs::write(mine.join("inner.txt"), "inner\n").unwrap();
    git(&mine, &["add", "."]);
    git(&mine, &["commit", "-qm", "inner"]);
    let fresh = repo.join("fresh");
    fs::create_dir_all(&fresh).unwrap();
    git(&fresh, &["init", "-q", "-b", "main"]);
    fs::write(fresh.join("todo.txt"), "todo\n").unwrap();
    repo
}

fn nested_listed(app: &CtrlGitApp) -> Vec<String> {
    app.repo_state
        .as_ref()
        .map(|r| r.working.nested_repositories.clone())
        .unwrap_or_default()
}

/// A nested repository with a space in its name and no remote, and one with no commit: their
/// panels, Add as Submodule… (prefilled, then said what is missing), Add to .gitignore, the
/// row menu's Stage as Embedded Repository… of the one with no commit, Open Repository and
/// the way back to the parent's tab.
#[test]
fn e2e_flowc_nested_repositories_with_a_space_no_remote_and_no_commit() {
    run_isolated!(
        "e2e_flowc_nested_repositories_with_a_space_no_remote_and_no_commit",
        |area| {
            let repo = nested_fx(area);
            let mut d = Driver::open(&repo);
            d.run_until("both marked", |app| nested_listed(app).len() == 2);
            d.click_label("Changes");
            d.settle();
            path_view(&mut d);
            note(format!("nested: {:?}", nested_listed(&d.app)));
            note(format!(
                "git: {:?}",
                porcelain(&repo)
            ));

            // The panel of `my repo/`.
            click_change_row(&mut d, "my repo/");
            d.run_until("read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                d.has_text_starting_with("Git repository 'my repo'"),
                "{:?}",
                d.visible_labels()
            );
            let add = format!("{} Add as Submodule\u{2026}", Codicon::Stack.glyph());
            // The panel's (not the header's) Add as Submodule….
            d.click_label(&add);
            d.run_until("read", |app| app.reads_pending == 0);
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Add Submodule"));
            let texts = dialog_texts(&d);
            note(format!("add submodule (no remote): {texts:?}"));
            assert!(
                texts.iter().any(|t| t.starts_with("It has no remote")),
                "{texts:?}"
            );
            assert!(
                matches!(&d.app.prompt_modal, Some(PromptModal::AddSubmodule { url, path, .. }) if url.is_empty() && path == "my repo"),
                "prefilled with its path"
            );
            let before = d.texts.clone();
            let n = d.exercise_window("Add Submodule", &["Add Submodule", "Cancel"]);
            note(format!("exercised {n} controls"));
            assert_eq!(d.overlay_problems(&before), Vec::<String>::new());
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            // Add to .gitignore from the panel.
            click_change_row(&mut d, "my repo/");
            d.run_until("read", |app| app.reads_pending == 0);
            d.settle();
            let ignore = d
                .visible_labels()
                .into_iter()
                .find(|l| l.starts_with("Add '") && l.ends_with("' to .gitignore"))
                .unwrap_or_else(|| panic!("{:?}", d.visible_labels()));
            note(format!("ignore button: {ignore}"));
            d.click_label(&ignore);
            d.run_until("ignored", |app| {
                app.local_jobs_pending == 0 && !nested_listed(app).contains(&"my repo/".to_string())
            });
            d.run_until("refreshed", jobs_and_their_refresh_done);
            let gitignore = fs::read_to_string(repo.join(".gitignore")).unwrap();
            note(format!(".gitignore: {gitignore:?}"));
            let status = porcelain(&repo);
            assert!(
                !status.iter().any(|l| l.contains("my repo")),
                "git no longer lists it: {status:?}"
            );

            // `fresh/`: no commit. Its panel says so and its buttons wait for one.
            click_change_row(&mut d, "fresh/");
            d.run_until("read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                d.has_text_starting_with("It has no commit yet"),
                "{:?}",
                d.visible_labels()
            );
            // The row's menu: Stage as Embedded Repository… of a repository with no commit.
            let at = context_change_row(&mut d, "fresh/");
            let labels = d.visible_labels();
            note(format!("fresh menu: {:?}", labels.iter().filter(|l| l.contains("Embedded") || l.contains("Submodule") || l.contains("Repository")).collect::<Vec<_>>()));
            click_nearest(&mut d, "Stage as Embedded Repository\u{2026}", at);
            d.settle();
            note(format!(
                "after menu stage of fresh: dialog {:?} texts {:?} status {}",
                d.dialog_title(),
                dialog_texts(&d),
                status_text(&d.app)
            ));
            if d.dialog_title().is_some() {
                let texts = dialog_texts(&d);
                if d.has("Stage as Embedded Repository") {
                    d.click_label("Stage as Embedded Repository");
                    d.run_until("the stage", jobs_and_their_refresh_done);
                    note(format!(
                        "staged fresh as embedded: {} (dialog said {texts:?})",
                        status_text(&d.app)
                    ));
                } else {
                    d.key(Key::Escape, Modifiers::NONE);
                    d.settle();
                }
            }
            assert!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"])
                    .trim()
                    .is_empty()
            );

            // Open Repository (the panel's), then back to the parent's tab.
            click_change_row(&mut d, "fresh/");
            d.run_until("read", |app| app.reads_pending == 0);
            d.settle();
            let open = format!("{} Open Repository", Codicon::Repo.glyph());
            let mut buttons: Vec<Pos2> = d
                .widget_matches(&open)
                .iter()
                .map(|w| w.rect.center())
                .collect();
            buttons.sort_by(|a, b| b.y.total_cmp(&a.y));
            let tabs = d.app.open_repo_tabs.len();
            d.click(buttons[0]);
            d.run_until("a tab opened", |app| app.open_repo_tabs.len() > tabs);
            d.run_until("loaded", |app| !app.is_refreshing);
            d.settle();
            note(format!(
                "fresh opened: root {} state {} status {}",
                d.app.repo_root,
                d.app.repo_state.is_some(),
                status_text(&d.app)
            ));
            let parent_root = repo.to_string_lossy().to_string();
            d.app.open_repository(parent_root.clone());
            d.run_until("back", |app| {
                canonical_path(Path::new(&app.repo_root)).ok() == Some(repo.clone())
                    && app.repo_state.is_some()
                    && !app.is_refreshing
            });
            d.settle();
            d.click_label("Changes");
            d.settle();
            click_change_row(&mut d, "fresh/");
            d.run_until("read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                d.has_text_starting_with("Git repository 'fresh'"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// Stage all with a nested repository that has a remote: the question's third way, Add as
/// Submodule…, opens Add Submodule filled in; added, the repository is a submodule and the
/// rest of what Stage all was asked for is said.
#[test]
fn e2e_flowc_stage_all_then_add_as_submodule_from_the_question() {
    run_isolated!(
        "e2e_flowc_stage_all_then_add_as_submodule_from_the_question",
        |area| {
            global(area);
            let repo = fixture_repo(area);
            let nested = repo.join("nested");
            fs::create_dir_all(&nested).unwrap();
            git(&nested, &["init", "-q", "-b", "main"]);
            fs::write(nested.join("n.txt"), "n\n").unwrap();
            git(&nested, &["add", "."]);
            git(&nested, &["commit", "-qm", "n"]);
            git(
                &nested,
                &["remote", "add", "origin", "https://example.invalid/nested.git"],
            );
            let mut d = Driver::open(&repo);
            d.run_until("marked", |app| nested_listed(app) == ["nested/"]);
            d.click_label("Changes");
            d.settle();
            d.click_label("Stage all");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Stage a Git Repository").or(d.dialog_title().as_deref()));
            note(format!("stage all question: {:?} {:?}", d.dialog_title(), dialog_texts(&d)));
            let add = format!("{} Add as Submodule\u{2026}", Codicon::Stack.glyph());
            let in_dialog: Vec<Pos2> = {
                let (rect, _) = d.window(&d.dialog_title().unwrap()).unwrap();
                d.widget_matches(&add)
                    .iter()
                    .filter(|w| rect.contains(w.rect.center()))
                    .map(|w| w.rect.center())
                    .collect()
            };
            assert_eq!(in_dialog.len(), 1, "{:?}", d.visible_labels());
            d.click(in_dialog[0]);
            d.run_until("read", |app| app.reads_pending == 0);
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Add Submodule"));
            d.click_label("Add Submodule");
            d.run_until("added", |app| app.local_jobs_pending == 0);
            d.run_until("refreshed", jobs_and_their_refresh_done);
            note(format!("after add from the question: {}", status_text(&d.app)));
            let staged = git_stdout(&repo, &["diff", "--cached", "--name-only"]);
            note(format!("staged: {staged:?}"));
            assert!(staged.contains(".gitmodules") && staged.contains("nested"), "{staged}");
            let sub = git_stdout(&repo, &["submodule", "status"]);
            assert!(sub.contains("nested"), "{sub}");
            // The rest Stage all was asked to stage: a.txt is modified (fixture), dir/b.txt.
            note(format!("unstaged left: {:?}", porcelain(&repo)));
        }
    );
}

/// The discard dialog is read once, when it opens: what goes when the button is clicked must
/// be what it said. A commit made in the submodule while the dialog is open (on no branch) is
/// left behind without a word.
#[test]
fn e2e_flowc_discard_submodule_does_only_what_its_dialog_said() {
    run_isolated!(
        "e2e_flowc_discard_submodule_does_only_what_its_dialog_said",
        |area| {
            let f = fx(area);
            let sub = f.parent.join("deps/lib");
            fs::write(sub.join("lib.txt"), "edited\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.run_until("listed", |app| listed_inside(app, "deps/lib"));
            d.settle();

            // Opened from the sidebar menu and cancelled on its first frame (still reading).
            d.context_click_label("Submodule deps/lib");
            d.settle();
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            assert!(matches!(d.app.prompt_modal, Some(PromptModal::DiscardSubmodule(_))));
            if d.has("Cancel") {
                d.click_label("Cancel");
            } else {
                d.key(Key::Escape, Modifiers::NONE);
            }
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            // Reopened: it says what goes.
            d.context_click_label("Submodule deps/lib");
            d.settle();
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            wait_preview(&mut d);
            let said = dialog_texts(&d);
            note(format!("dialog said: {said:?}"));
            assert!(!said.iter().any(|t| t.starts_with("Its HEAD goes")));

            // Meanwhile, in a terminal: a commit in the submodule, on its detached HEAD, and a
            // second changed file.
            fs::write(sub.join("other.txt"), "kept?\n").unwrap();
            git(&sub, &["add", "other.txt"]);
            git(&sub, &["commit", "-qm", "work committed in the submodule"]);
            let committed = head_hash(&sub);
            let branch = git_stdout(&sub, &["branch", "--show-current"]);
            note(format!("submodule branch after commit: {branch:?}"));
            d.click_label("Discard Submodule Changes");
            d.run_until("the discard", jobs_and_their_refresh_done);
            d.settle();
            note(format!("status: {}", status_text(&d.app)));
            let head = head_hash(&sub);
            let contains = git_stdout(&sub, &["branch", "--all", "--contains", &committed]);
            note(format!("head {head} committed {committed} reachable from: {contains:?}"));
            assert_eq!(
                head, committed,
                "the submodule's HEAD was moved off a commit the dialog never mentioned"
            );
        }
    );
}

/// Edit Submodule to a URL that does not exist, then an update that needs a fetch: it fails,
/// says why, and leaves the work inside the submodule and the panel whole; the drift note is
/// right after the edit (nothing to sync: the edit synced it).
#[test]
fn e2e_flowc_an_update_from_a_url_that_does_not_exist_fails_and_keeps_the_work() {
    run_isolated!(
        "e2e_flowc_an_update_from_a_url_that_does_not_exist_fails_and_keeps_the_work",
        |area| {
            let f = fx(area);
            // A library commit the submodule's clone does not have, recorded in the parent.
            fs::write(f.library.join("lib.txt"), "v2\n").unwrap();
            git(&f.library, &["commit", "-qam", "lib v2"]);
            let v2 = head_hash(&f.library);
            git(
                &f.parent,
                &["update-index", "--cacheinfo", &format!("160000,{v2},deps/lib")],
            );
            git(&f.parent, &["commit", "-qm", "record lib v2"]);
            let sub = f.parent.join("deps/lib");
            fs::write(sub.join("scratch.txt"), "my work\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.run_until("the submodule read", |app| {
                sub_of(app, "deps/lib").is_some_and(|s| s.untracked.unwrap_or(0) > 0)
            });
            d.settle();

            d.context_click_label("Submodule deps/lib");
            d.settle();
            d.click_label("\u{E3B4} Edit deps/lib\u{2026}");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Edit Submodule"));
            let missing = area.join("does-not-exist.git");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text(missing.to_str().unwrap());
            d.settle();
            d.click_label("Save Changes");
            d.run_until("saved", |app| {
                sub_of(app, "deps/lib").is_some_and(|s| s.url == missing.to_str().unwrap())
                    && app.local_jobs_pending == 0
            });
            d.run_until("refreshed", jobs_and_their_refresh_done);
            note(format!("after the edit: {}", status_text(&d.app)));
            note(format!(
                "drift after the edit: {:?}",
                sub_of(&d.app, "deps/lib").unwrap().url_drift
            ));
            assert!(
                sub_of(&d.app, "deps/lib").unwrap().url_drift.is_none(),
                "the edit synced the URL"
            );

            // Update: git needs to fetch v2, from nowhere.
            d.context_click_label("Submodule deps/lib");
            d.settle();
            d.click_label("\u{E094} Update deps/lib");
            d.run_until("the update", jobs_and_their_refresh_done);
            d.settle();
            let status = status_text(&d.app);
            note(format!("update from nowhere: {status}"));
            assert!(
                status.to_lowercase().contains("fail") || status.contains("not"),
                "{status}"
            );
            assert_eq!(
                fs::read_to_string(sub.join("scratch.txt")).unwrap(),
                "my work\n"
            );
            // The sidebar row and the list are still there.
            assert!(d.has("Submodule deps/lib"));
            assert_eq!(d.layout_problems(), Vec::<String>::new());
        }
    );
}

/// A checkout of a branch whose `.gitmodules` gives another URL: the status bar says it, the
/// row gets its badge, and Sync URL from Edit Submodule fixes it.
#[test]
fn e2e_flowc_a_checkout_that_brings_a_new_submodule_url_says_so() {
    run_isolated!(
        "e2e_flowc_a_checkout_that_brings_a_new_submodule_url_says_so",
        |area| {
            let f = fx(area);
            let moved = area.join("moved.git");
            git(
                area,
                &["clone", "-q", "--bare", f.library.to_str().unwrap(), "moved.git"],
            );
            let moved = moved.to_str().unwrap().to_string();
            git(&f.parent, &["checkout", "-q", "-b", "moved"]);
            git(
                &f.parent,
                &["config", "-f", ".gitmodules", "submodule.deps/lib.url", &moved],
            );
            git(&f.parent, &["commit", "-qam", "the library moved"]);
            git(&f.parent, &["checkout", "-q", "main"]);
            let mut d = Driver::open(&f.parent);
            d.settle();
            assert!(sub_of(&d.app, "deps/lib").is_some_and(|s| s.url_drift.is_none()));
            d.app.checkout_branch("moved");
            d.run_until("checked out", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branch.as_deref() == Some("moved"))
            });
            d.run_until("refreshed", jobs_and_their_refresh_done);
            d.run_until("the drift", |app| {
                sub_of(app, "deps/lib").is_some_and(|s| s.url_drift.is_some())
            });
            d.settle();
            let status = status_text(&d.app);
            note(format!("after checkout: {status}"));
            assert!(
                status.contains("Submodule 'deps/lib': .gitmodules gives a new URL"),
                "{status}"
            );
            assert!(d.has("URL \u{2260}"), "{:?}", d.visible_labels());
            // Back to main: the URL is the old one again for .gitmodules, the config never
            // changed: no drift, no badge.
            d.app.checkout_branch("main");
            d.run_until("checked out", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branch.as_deref() == Some("main"))
            });
            d.run_until("refreshed", jobs_and_their_refresh_done);
            refocus(&mut d);
            note(format!("back on main: {} drift {:?}", status_text(&d.app), sub_of(&d.app, "deps/lib").unwrap().url_drift));
            assert!(sub_of(&d.app, "deps/lib").is_some_and(|s| s.url_drift.is_none()));
            assert!(!d.has("URL \u{2260}"));
        }
    );
}

/// The submodule panel survives a trip to another repository tab: back on the parent, the
/// row is still selected or selectable, the panel shows whole, and its buttons act on the
/// parent's submodule (not the other tab's).
#[test]
fn e2e_flowc_the_submodule_panel_after_another_tab_and_back() {
    run_isolated!(
        "e2e_flowc_the_submodule_panel_after_another_tab_and_back",
        |area| {
            let f = fx(area);
            fs::write(f.parent.join("deps/lib/lib.txt"), "edited\n").unwrap();
            let other = area.join("other");
            git(
                area,
                &["clone", "-q", "--recurse-submodules", f.parent.to_str().unwrap(), "other"],
            );
            fs::write(other.join("deps/lib/lib.txt"), "other's work\n").unwrap();
            let other = canonical_path(&other).unwrap();
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("listed", |app| listed_inside(app, "deps/lib"));
            d.settle();
            path_view(&mut d);
            click_change_row(&mut d, "deps/lib");
            assert!(d.has_text_starting_with("Uncommitted changes inside the submodule"));
            let size_before = d
                .widget_matches(&discard_button())
                .first()
                .map(|w| w.rect)
                .unwrap();

            d.app.open_repository(other.to_string_lossy().to_string());
            d.run_until("the other tab", |app| {
                canonical_path(Path::new(&app.repo_root)).ok() == Some(other.clone())
                    && app.repo_state.is_some()
                    && !app.is_refreshing
            });
            d.settle();
            d.run_until("other listed", |app| listed_inside(app, "deps/lib"));
            d.settle();
            note(format!(
                "other tab shows the panel: {} selected {:?}",
                d.has_text_starting_with("Uncommitted changes inside the submodule"),
                d.app.inspector_state.selected_file.as_ref().map(|f| f.path.clone())
            ));
            d.app.open_repository(f.parent.to_string_lossy().to_string());
            d.run_until("back", |app| {
                canonical_path(Path::new(&app.repo_root)).ok() == Some(f.parent.clone())
                    && app.repo_state.is_some()
                    && !app.is_refreshing
            });
            d.settle();
            d.click_label("Changes");
            d.settle();
            if !d.has_text_starting_with("Uncommitted changes inside the submodule") {
                note("the panel is not restored on return: row clicked again");
                click_change_row(&mut d, "deps/lib");
            }
            assert!(d.has_text_starting_with("Uncommitted changes inside the submodule"));
            let size_after = d
                .widget_matches(&discard_button())
                .first()
                .map(|w| w.rect)
                .unwrap();
            assert_eq!(size_before.size(), size_after.size());
            d.click_label(&discard_button());
            wait_preview(&mut d);
            d.click_label("Discard Submodule Changes");
            d.run_until("discarded", jobs_and_their_refresh_done);
            assert_eq!(
                fs::read_to_string(f.parent.join("deps/lib/lib.txt")).unwrap(),
                "v1\n"
            );
            assert_eq!(
                fs::read_to_string(other.join("deps/lib/lib.txt")).unwrap(),
                "other's work\n",
                "the other clone's submodule is untouched"
            );
        }
    );
}

/// A submodule at another commit with work inside, from its row: Stage records the new commit
/// only (and says the work inside stays), Discard puts nothing of the work inside away and
/// says what it left; the palette's Discard Submodule Changes… lists the submodule with a space.
#[test]
fn e2e_flowc_stage_and_discard_on_the_row_of_a_moved_submodule_with_work_inside() {
    run_isolated!(
        "e2e_flowc_stage_and_discard_on_the_row_of_a_moved_submodule_with_work_inside",
        |area| {
            let f = fx(area);
            let sub = f.parent.join("deps/lib");
            fs::write(sub.join("lib.txt"), "v2\n").unwrap();
            git(&sub, &["commit", "-qam", "lib v2 in the submodule"]);
            let moved_to = head_hash(&sub);
            fs::write(sub.join("lib.txt"), "v3 uncommitted\n").unwrap();
            fs::write(f.parent.join("Third Party/x/lib.txt"), "x work\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("listed", |app| {
                listed_unstaged(app, "deps/lib")
                    && sub_of(app, "deps/lib").is_some_and(|s| s.is_dirty() && s.is_moved())
                    && listed_inside(app, "Third Party/x")
            });
            d.settle();
            path_view(&mut d);

            // Discard on its row.
            d.click_label("Discard changes\u{2026} deps/lib");
            d.settle();
            note(format!(
                "discard of a moved+dirty row: dialog {:?} {:?}",
                d.dialog_title(),
                dialog_texts(&d)
            ));
            if d.dialog_title().is_some() {
                let texts = dialog_texts(&d);
                let confirm = texts
                    .iter()
                    .rev()
                    .find(|t| t.starts_with("Discard") && t.as_str() != d.dialog_title().unwrap())
                    .cloned();
                match confirm {
                    Some(label) => {
                        let (rect, _) = d.window(&d.dialog_title().unwrap()).unwrap();
                        let at = d
                            .widget_matches(&label)
                            .iter()
                            .map(|w| w.rect.center())
                            .find(|c| rect.contains(*c))
                            .unwrap();
                        d.click(at);
                    }
                    None => d.key(Key::Escape, Modifiers::NONE),
                }
                d.run_until("the discard", jobs_and_their_refresh_done);
                d.settle();
            }
            note(format!("after the discard: {}", status_text(&d.app)));
            assert_eq!(
                fs::read_to_string(sub.join("lib.txt")).unwrap(),
                "v3 uncommitted\n",
                "the work inside stays"
            );
            assert_eq!(head_hash(&sub), moved_to, "its HEAD stays: moving it would cost the work");

            // Stage on its row: its new commit.
            d.click_label("Stage deps/lib");
            d.run_until("staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.iter().any(|f| f.path == "deps/lib"))
            });
            d.run_until("refreshed", jobs_and_their_refresh_done);
            note(format!("after the stage: {}", status_text(&d.app)));
            assert_eq!(
                git_stdout(&f.parent, &["ls-files", "-s", "--", "deps/lib"])
                    .split_whitespace()
                    .nth(1)
                    .unwrap(),
                moved_to
            );
            // Still listed among the unstaged for the work inside, as git does.
            let status = porcelain(&f.parent);
            note(format!("git after the stage: {status:?}"));
            assert!(
                listed_inside(&d.app, "deps/lib"),
                "git lists it as {status:?}"
            );

            // The palette: Discard Submodule Changes… lists both, the space whole.
            d.app
                .execute_palette_command(PaletteCommand::DiscardSubmoduleChanges);
            d.settle();
            let items: Vec<String> = d
                .app
                .command_palette
                .pick_items
                .iter()
                .map(|i| i.value.clone())
                .collect();
            note(format!("discard pick: {items:?}"));
            assert!(items.contains(&"Third Party/x".to_string()), "{items:?}");
            let index = items.iter().position(|i| i == "Third Party/x").unwrap();
            for _ in 0..index {
                d.key(Key::ArrowDown, Modifiers::NONE);
            }
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            wait_preview(&mut d);
            assert!(d.has("Put submodule 'Third Party/x' back as this repository records it?"));
            d.click_label("Discard Submodule Changes");
            d.run_until("discarded", jobs_and_their_refresh_done);
            assert_eq!(
                fs::read_to_string(f.parent.join("Third Party/x/lib.txt")).unwrap(),
                "v1\n"
            );
            assert_eq!(
                fs::read_to_string(sub.join("lib.txt")).unwrap(),
                "v3 uncommitted\n"
            );
        }
    );
}

/// The diff of a submodule at another commit has the hunk buttons of a file's diff. Its
/// Discard Hunk asks ("these changes will be lost"), then `git apply --reverse` of a gitlink
/// patch exits 0 and changes nothing in the working tree: the status must not say it was
/// discarded while the submodule stays where it was.
#[test]
fn e2e_flowc_discard_hunk_of_a_moved_submodule_is_not_said_done() {
    run_isolated!(
        "e2e_flowc_discard_hunk_of_a_moved_submodule_is_not_said_done",
        |area| {
            let f = fx(area);
            let sub = f.parent.join("deps/lib");
            let recorded = head_hash(&sub);
            fs::write(sub.join("lib.txt"), "v2\n").unwrap();
            git(&sub, &["commit", "-qam", "lib v2 in the submodule"]);
            let moved_to = head_hash(&sub);
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("listed", |app| {
                listed_unstaged(app, "deps/lib")
                    && sub_of(app, "deps/lib").is_some_and(|s| s.is_moved())
            });
            d.settle();
            path_view(&mut d);
            click_change_row(&mut d, "deps/lib");
            d.run_until("its diff", |app| !app.diff_loading);
            d.settle();
            assert!(d.has("Discard Hunk"), "{:?}", d.visible_labels());
            d.click_label("Discard Hunk");
            d.settle();
            note(format!(
                "discard hunk of a submodule: {:?} {:?}",
                d.dialog_title(),
                dialog_texts(&d)
            ));
            if d.dialog_title().is_some() {
                d.click_label("Discard hunk");
            }
            d.run_until("the discard", jobs_and_their_refresh_done);
            d.settle();
            let status = status_text(&d.app);
            let head = head_hash(&sub);
            note(format!(
                "after discard hunk: status {status:?}; head {} (recorded {}, moved {})",
                &head[..7],
                &recorded[..7],
                &moved_to[..7]
            ));
            assert!(
                head == recorded || !status.starts_with("Discarded"),
                "said '{status}' while the submodule is still at {head}"
            );
        }
    );
}
