//! Which folders and sections are open: the Files tree starts closed, every other tree and
//! section starts open, and each repository keeps what the user opened and closed while CtrlGit
//! runs, whatever tab or repository was shown meanwhile (research of the 0.32, phase 4).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

/// A second repository beside `fixture_repo`'s, with the same folder, a change in it and a
/// branch folder `feature/`.
fn second_repo(area: &Path) -> PathBuf {
    let repo = area.join("other");
    fs::create_dir_all(repo.join("dir")).expect("create second repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("dir/b.txt"), "bee\n").expect("write dir/b.txt");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "other base"]);
    git(&repo, &["branch", "feature/one"]);
    fs::write(repo.join("dir/b.txt"), "bee changed\n").expect("edit dir/b.txt");
    canonical_path(&repo).expect("canonicalize second repository")
}

/// Where the Files tab draws folder `name`: the leftmost text of that name, as the inspector
/// may list the same folder further right.
fn files_row(d: &Driver, name: &str) -> Pos2 {
    d.texts
        .iter()
        .filter(|hit| hit.text == name && hit.clip.contains(hit.center))
        .map(|hit| hit.center)
        .min_by(|a, b| a.x.total_cmp(&b.x))
        .unwrap_or_else(|| panic!("no `{name}`; visible: {:?}", d.visible_labels()))
}

/// Shows the Files tab and waits for its tree.
fn show_files(d: &mut Driver) {
    d.click_label("Files");
    d.run_until("the repository files", |app| {
        app.sidebar_state.files_loaded && app.sidebar_state.cached_tree.is_some()
    });
    d.settle();
}

/// Whether the changes panel's Unstaged section of the repository shown is open.
fn unstaged_open(d: &Driver) -> bool {
    let id =
        crate::inspector::section_id(&d.ctx, crate::inspector::UNSTAGED_SECTION, &d.app.repo_root);
    d.ctx
        .data_mut(|data| data.get_persisted::<bool>(id))
        .unwrap_or(true)
}

/// Clicks the title of the changes panel's Unstaged section, whatever its width left of it.
fn click_unstaged_title(d: &mut Driver) {
    let at = d
        .widgets
        .iter()
        .find(|w| w.label.starts_with("Unstaged"))
        .unwrap_or_else(|| panic!("no Unstaged title; visible: {:?}", d.visible_labels()))
        .center;
    d.click(at);
    d.settle();
}

/// Opens `path` and waits until it is shown with its working changes read.
fn show_repository(d: &mut Driver, path: &Path) {
    let root = path.to_string_lossy().into_owned();
    d.app.open_repository(root.clone());
    d.run_until("the repository shown", |app| {
        app.repo_root == root && app.repo_state.as_ref().is_some_and(|r| r.root == root)
    });
    d.settle();
}

/// The Files tree starts with every folder closed; a folder opened stays open across a visit
/// to Git Refs.
#[test]
fn history_files_tab__folders_start_closed_and_stay_on_return_from_git_refs() {
    run_isolated!(
        "history_files_tab__folders_start_closed_and_stay_on_return_from_git_refs",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            show_files(&mut d);
            assert!(
                d.app.sidebar_state.expanded_folders.is_empty(),
                "every folder starts closed"
            );
            assert!(!d.has("c.txt"), "the files of `dir` not shown");

            let at = files_row(&d, "dir");
            d.click(at);
            d.settle();
            assert!(d.app.sidebar_state.expanded_folders.contains("dir"));

            d.click_label("Refs");
            d.settle();
            assert!(d.has("Local branch main"), "{:?}", d.visible_labels());
            d.click_label("Files");
            d.settle();
            assert!(
                d.app.sidebar_state.expanded_folders.contains("dir"),
                "still open on the return"
            );
            assert!(d.has("c.txt"), "its files shown: {:?}", d.visible_labels());
        },
    );
}

/// What was opened and closed in one repository stays there: another repository starts from
/// the defaults, and the return finds the folders of Files, the changes panel's sections and
/// the branch folders as they were left.
#[test]
fn repo_switch_tab__each_repository_keeps_its_open_folders_and_sections() {
    run_isolated!(
        "repo_switch_tab__each_repository_keeps_its_open_folders_and_sections",
        |area| {
            let first = fixture_repo(area);
            git(&first, &["branch", "feature/one"]);
            let second = second_repo(area);
            let mut d = Driver::open(&first);
            d.settle();

            // The first repository: the branch folder closed, the Unstaged list closed, `dir`
            // opened in Files.
            assert!(
                d.has("Local branch feature/one"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Branch folder feature");
            d.settle();
            assert!(!d.has("Local branch feature/one"), "the folder closed");
            d.click_label("Changes");
            d.settle();
            assert!(unstaged_open(&d), "Unstaged starts open");
            click_unstaged_title(&mut d);
            assert!(!unstaged_open(&d));
            show_files(&mut d);
            let at = files_row(&d, "dir");
            d.click(at);
            d.settle();
            assert!(d.app.sidebar_state.expanded_folders.contains("dir"));

            // The second repository starts from the defaults.
            show_repository(&mut d, &second);
            show_files(&mut d);
            assert!(
                d.app.sidebar_state.expanded_folders.is_empty(),
                "its folders start closed"
            );
            assert!(unstaged_open(&d), "its Unstaged starts open");
            d.click_label("Refs");
            d.settle();
            assert!(
                d.has("Local branch feature/one"),
                "its branch folder starts open: {:?}",
                d.visible_labels()
            );

            // The return finds the first as it was left.
            show_repository(&mut d, &first);
            d.click_label("Refs");
            d.settle();
            assert!(d.has("Branch folder feature"), "{:?}", d.visible_labels());
            assert!(
                !d.has("Local branch feature/one"),
                "the branch folder still closed"
            );
            assert!(!unstaged_open(&d), "Unstaged still closed");
            show_files(&mut d);
            assert!(
                d.app.sidebar_state.expanded_folders.contains("dir"),
                "`dir` still open"
            );
            assert!(d.has("c.txt"), "{:?}", d.visible_labels());
        },
    );
}

/// A filter opens the folders with a match only while it filters: emptied, the tree is as the
/// A filter opens the folders with a match only while it filters: emptied, the tree is as the
/// user left it.
#[test]
fn history_files_tab__the_filter_leaves_the_open_folders_as_they_were() {
    run_isolated!(
        "history_files_tab__the_filter_leaves_the_open_folders_as_they_were",
        |area| {
            let repo = fixture_repo(area);
            fs::create_dir_all(repo.join("other")).expect("create other/");
            fs::write(repo.join("other/o.txt"), "o\n").expect("write other/o.txt");
            git(&repo, &["add", "other/o.txt"]);
            git(&repo, &["commit", "-qm", "other"]);
            let mut d = Driver::open(&repo);
            show_files(&mut d);
            let at = files_row(&d, "dir");
            d.click(at);
            d.settle();
            assert!(d.has("c.txt"), "`dir` open: {:?}", d.visible_labels());

            d.click_label("Filter files...");
            d.type_text("o.txt");
            d.settle();
            assert!(d.has("o.txt"), "the match shown: {:?}", d.visible_labels());
            assert!(!d.has("c.txt"), "`dir` has no match");
            assert_eq!(
                d.app.sidebar_state.expanded_folders,
                HashSet::from(["dir".to_string()]),
                "the user's folders untouched"
            );

            d.click_label("Clear filter");
            d.settle();
            assert!(d.app.sidebar_state.files_filter.is_empty());
            assert!(d.has("c.txt"), "`dir` open again: {:?}", d.visible_labels());
            assert!(
                !d.has("o.txt"),
                "`other` closed again: {:?}",
                d.visible_labels()
            );
        },
    );
}

/// Reading the files again keeps the open folders that are still there and forgets those gone.
#[test]
fn history_files_tab__reload_keeps_the_open_folders_that_remain() {
    run_isolated!(
        "history_files_tab__reload_keeps_the_open_folders_that_remain",
        |area| {
            let repo = fixture_repo(area);
            fs::create_dir_all(repo.join("gone")).expect("create gone/");
            fs::write(repo.join("gone/g.txt"), "g\n").expect("write gone/g.txt");
            // A first-level folder never opened: it stays closed.
            fs::create_dir_all(repo.join("kept")).expect("create kept/");
            fs::write(repo.join("kept/k.txt"), "k\n").expect("write kept/k.txt");
            git(&repo, &["add", "gone/g.txt", "kept/k.txt"]);
            git(&repo, &["commit", "-qm", "gone"]);
            let mut d = Driver::open(&repo);
            show_files(&mut d);
            d.app.sidebar_state.expanded_folders = ["dir", "gone"].map(String::from).into();

            git(&repo, &["rm", "-q", "-r", "gone"]);
            git(&repo, &["commit", "-qm", "remove gone"]);
            d.click_label("Reload Files");
            d.run_until("the files read again", |app| {
                app.sidebar_state.files_loaded && app.sidebar_state.cached_tree.is_some()
            });
            d.settle();
            assert_eq!(
                d.app.sidebar_state.expanded_folders,
                HashSet::from(["dir".to_string()])
            );
        },
    );
}

/// A commit, then a checkout, that change the files of the index (made outside, as in a
/// terminal): the Files tab lists them at the refresh that sees the index changed, with no
/// *Reload Files*, and keeps the tree on screen while it reads them (0.34 plan, phase 5: the list
/// stayed as it was until a reload or a repository switch).
#[test]
fn history_files_tab__a_commit_or_checkout_that_adds_or_removes_files_is_listed() {
    run_isolated!(
        "history_files_tab__a_commit_or_checkout_that_adds_or_removes_files_is_listed",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            show_files(&mut d);
            let listed = |app: &CtrlGitApp, path: &str| {
                app.sidebar_state.repo_files.iter().any(|file| file == path)
            };
            assert!(!listed(&d.app, "added.txt"));

            fs::write(repo.join("added.txt"), "new\n").expect("write added.txt");
            git(&repo, &["add", "added.txt"]);
            git(&repo, &["commit", "-qm", "add a file"]);
            d.app.refresh_state();
            let always_loaded = std::cell::Cell::new(true);
            d.run_until("the committed file listed", |app| {
                always_loaded.set(always_loaded.get() && app.sidebar_state.files_loaded);
                listed(app, "added.txt") && app.sidebar_state.cached_tree.is_some()
            });
            assert!(
                always_loaded.get(),
                "the tree stays while the files are read"
            );
            d.settle();
            assert!(d.has("added.txt"), "{:?}", d.visible_labels());

            git(&repo, &["checkout", "-q", "HEAD~1"]);
            d.app.refresh_state();
            d.run_until("the file the checkout removed gone", |app| {
                always_loaded.set(always_loaded.get() && app.sidebar_state.files_loaded);
                !listed(app, "added.txt") && app.sidebar_state.cached_tree.is_some()
            });
            assert!(
                always_loaded.get(),
                "the tree stays while the files are read"
            );
            d.settle();
            assert!(!d.has("added.txt"), "{:?}", d.visible_labels());
        },
    );
}

/// The files are read again only when the index changed: a refresh that sees a file edited
/// (the index as it was) starts no `git ls-files`.
#[test]
fn history_files_tab__a_refresh_with_the_index_unchanged_reads_no_files() {
    run_isolated!(
        "history_files_tab__a_refresh_with_the_index_unchanged_reads_no_files",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            show_files(&mut d);
            let before = last_git_command_id();
            fs::write(repo.join("a.txt"), "one\ntwo\nedited\n").expect("edit a.txt");
            d.app.refresh_state();
            d.run_until("the edit seen", |app| {
                !app.is_refreshing
                    && app.repo_state.as_ref().is_some_and(|repo| {
                        repo.working
                            .unstaged
                            .iter()
                            .any(|file| file.path == "a.txt")
                    })
            });
            for _ in 0..5 {
                d.settle();
            }
            let commands = git_commands_since(&repo, before);
            assert!(
                !commands.iter().any(|command| command.contains("ls-files")),
                "{commands:?}"
            );
            assert!(d.app.sidebar_state.files_loading.is_none());
        },
    );
}

/// Back in a repository whose Files tab was shown, after the sidebar was not drawn with the
/// other one: the files listed, as many as were left, once a load started by the return ends.
fn the_files_tree_is_back(d: &mut Driver, listed: usize) {
    for _ in 0..3 {
        d.settle();
    }
    if d.app.sidebar_state.files_loading.is_some() || !d.app.sidebar_state.files_loaded {
        d.run_until("the repository files", |app| app.sidebar_state.files_loaded);
        d.settle();
    }
    assert_eq!(
        d.app.sidebar_state.repo_files.len(),
        listed,
        "the files listed as they were left: {:?}",
        d.visible_labels()
    );
    assert!(!d.has("No files found"), "{:?}", d.visible_labels());
    assert!(d.has("dir"), "{:?}", d.visible_labels());
}

/// The Files tab shown, the sidebar hidden (`Ctrl+Shift+B`) over a visit to another repository and
/// back, then shown again: the tree is there (review before 0.32.0, I6: "No files found",
/// until *Reload Files*).
#[test]
fn repo_switch_tab__the_files_tree_is_back_after_a_round_trip_with_the_sidebar_hidden() {
    run_isolated!(
        "repo_switch_tab__the_files_tree_is_back_after_a_round_trip_with_the_sidebar_hidden",
        |area| {
            let first = fixture_repo(area);
            let second = second_repo(area);
            let mut d = Driver::open(&first);
            show_files(&mut d);
            let listed = d.app.sidebar_state.repo_files.len();
            assert!(listed > 0);
            d.key(Key::B, Modifiers::COMMAND | Modifiers::SHIFT);
            d.settle();
            assert!(!d.app.is_sidebar_visible());
            show_repository(&mut d, &second);
            show_repository(&mut d, &first);
            d.key(Key::B, Modifiers::COMMAND | Modifiers::SHIFT);
            d.settle();
            assert!(d.app.is_sidebar_visible());
            the_files_tree_is_back(&mut d, listed);
        },
    );
}

/// The Files tab shown; another repository, stopped on a conflict, shown with its merge tool
/// filling the window (the sidebar not drawn); back: the tree is there, each time (review
/// before 0.32.0, I6).
#[test]
fn repo_switch_tab__the_files_tree_is_back_after_a_repository_whose_merge_tool_fills_the_window() {
    run_isolated!(
        "repo_switch_tab__the_files_tree_is_back_after_a_repository_whose_merge_tool_fills_the_window",
        |area| {
            let first = fixture_repo(area);
            let stopped = merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&first, fill_window_config());
            show_files(&mut d);
            let listed = d.app.sidebar_state.repo_files.len();
            assert!(listed > 0);
            for _ in 0..2 {
                show_repository(&mut d, &stopped);
                d.run_until("the merge tool", |app| {
                    app.inspector_state.conflict_editor.is_some()
                });
                d.settle();
                assert!(
                    !d.app.is_sidebar_visible(),
                    "the merge tool fills the window"
                );
                show_repository(&mut d, &first);
                the_files_tree_is_back(&mut d, listed);
            }
        },
    );
}

/// The targeted review of 0.32, minor 9: while the refs filter is on, a click on a branch folder
/// closes it for that filter, and the folder is as it was once the filter is cleared; before, the
/// click changed the state kept without showing it (every folder shows open while filtering).
#[test]
fn repo_switch_tab__a_branch_folder_clicked_while_filtering_closes_for_the_filter_only() {
    run_isolated!(
        "repo_switch_tab__a_branch_folder_clicked_while_filtering_closes_for_the_filter_only",
        |area| {
            let repo = fixture_repo(area);
            for name in ["fix/one", "fix/two"] {
                git(&repo, &["branch", name]);
            }
            let mut d = Driver::open(&repo);
            d.settle();
            d.app.sidebar_state.refs_filter = "fix".into();
            d.settle();
            assert!(d.target("Local branch fix/one").is_some());
            d.click_label("Branch folder fix");
            assert!(
                d.target("Local branch fix/one").is_none(),
                "closed while filtering"
            );
            d.app.sidebar_state.refs_filter.clear();
            d.settle();
            assert!(
                d.target("Local branch fix/one").is_some(),
                "open, as it was before the filter"
            );
            d.app.sidebar_state.refs_filter = "fix".into();
            d.settle();
            assert!(
                d.target("Local branch fix/one").is_some(),
                "a new filter starts open"
            );
        }
    );
}

/// Decision D5 (the targeted review of 0.32, minor 8): a repository whose tab is closed, shown or
/// not, starts as at first when opened again: its branch folders, the changes panel's sections
/// and the folders of Files. Before, the branch folders and the sections, kept by egui under the
/// root, came back as they were left.
#[test]
fn repo_close_tab__a_repository_opened_again_starts_from_the_defaults() {
    run_isolated!(
        "repo_close_tab__a_repository_opened_again_starts_from_the_defaults",
        |area| {
            let first = fixture_repo(area);
            git(&first, &["branch", "feature/one"]);
            let second = second_repo(area);
            let mut d = Driver::open(&first);
            d.settle();
            let first_root = d.app.repo_root.clone();
            // Closes the branch folder, the Unstaged section and opens `dir` in Files.
            let leave_closed = |d: &mut Driver| {
                d.click_label("Refs");
                d.settle();
                d.click_label("Branch folder feature");
                d.settle();
                assert!(!d.has("Local branch feature/one"), "the folder closed");
                d.click_label("Changes");
                d.settle();
                click_unstaged_title(d);
                assert!(!unstaged_open(d));
                show_files(d);
                let at = files_row(d, "dir");
                d.click(at);
                d.settle();
                assert!(d.app.sidebar_state.expanded_folders.contains("dir"));
            };
            let as_at_first = |d: &mut Driver, how: &str| {
                show_files(d);
                assert!(
                    d.app.sidebar_state.expanded_folders.is_empty(),
                    "{how}: its folders start closed"
                );
                assert!(unstaged_open(d), "{how}: its Unstaged starts open");
                d.click_label("Refs");
                d.settle();
                assert!(
                    d.has("Local branch feature/one"),
                    "{how}: its branch folder starts open: {:?}",
                    d.visible_labels()
                );
            };
            let tab_of = |d: &Driver| {
                d.app
                    .open_repo_tabs
                    .iter()
                    .position(|tab| *tab == first_root)
                    .expect("the first repository's tab")
            };

            // Closed while another repository is shown.
            leave_closed(&mut d);
            show_repository(&mut d, &second);
            let index = tab_of(&d);
            d.app.close_repo_tab_confirmed(index);
            d.settle();
            show_repository(&mut d, &first);
            as_at_first(&mut d, "closed in the background");

            // Closed while shown.
            leave_closed(&mut d);
            let index = tab_of(&d);
            d.app.close_repo_tab_confirmed(index);
            d.run_until("the other repository shown", |app| {
                app.repo_root != first_root && app.repo_state.is_some()
            });
            d.settle();
            show_repository(&mut d, &first);
            as_at_first(&mut d, "closed while shown");

            // Removed from CtrlGit while it is the only tab (the counter-review of phase 4).
            let second_root = d
                .app
                .open_repo_tabs
                .iter()
                .find(|tab| **tab != first_root)
                .cloned()
                .expect("the second repository's tab");
            d.app.remove_repository_confirmed(second_root);
            d.settle();
            assert_eq!(d.app.open_repo_tabs, std::slice::from_ref(&first_root));
            leave_closed(&mut d);
            d.app.remove_repository_confirmed(first_root.clone());
            d.settle();
            assert!(d.app.open_repo_tabs.is_empty());
            show_repository(&mut d, &first);
            as_at_first(&mut d, "removed as the only tab");
        },
    );
}

/// The filter of the refs says on each header how many it leaves, also of a section that is closed:
/// nothing told that there were tags to open it for.
#[test]
fn repo_switch_tab__e2e_the_refs_filter_counts_what_it_leaves_in_a_closed_section() {
    run_isolated!(
        "repo_switch_tab__e2e_the_refs_filter_counts_what_it_leaves_in_a_closed_section",
        |area| {
            let repo = fixture_repo(area);
            for tag in ["v1.0", "v1.1", "other"] {
                git(&repo, &["tag", tag]);
            }
            let mut d = Driver::open(&repo);
            d.app.sidebar_state.tags_open = false;
            d.app.sidebar_state.sections_from_config[4] = true;
            d.settle();
            assert!(d.has("(3)"), "{:?}", d.visible_labels());
            d.app.sidebar_state.refs_filter = "V1".into();
            d.settle();
            assert!(d.has("(2/3)"), "{:?}", d.visible_labels());
            assert!(d.has("(0/1)"), "of main alone: {:?}", d.visible_labels());
            git(&repo, &["tag", "v1.2"]);
            d.app.refresh_state();
            d.run_until("the new tag", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.tags.len() == 4)
            });
            d.settle();
            assert!(d.has("(3/4)"), "{:?}", d.visible_labels());
            d.app.sidebar_state.refs_filter.clear();
            d.settle();
            assert!(d.has("(4)"), "{:?}", d.visible_labels());
        }
    );
}
