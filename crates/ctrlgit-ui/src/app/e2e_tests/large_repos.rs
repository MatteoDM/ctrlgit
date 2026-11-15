//! Very large repositories: a partial and sparse clone from the Clone tab, the folders of a
//! sparse checkout chosen from the tree (palette, Repository menu, Files tab), and the note
//! that proposes git's speed-ups once, with Settings → Git & Identity → Large Repositories.

use super::*;
use crate::modals::PaletteCommand;

/// A repository with folders to choose from: `app/src`, `app/docs`, `lib`.
fn folders_repo(area: &Path) -> PathBuf {
    let repo = area.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    git(&repo, &["config", "uploadpack.allowFilter", "true"]);
    for (path, content) in [
        ("README.md", "top\n"),
        ("app/src/main.rs", "fn main() {}\n"),
        ("app/docs/guide.md", "guide\n"),
        ("lib/core.rs", "pub fn core() {}\n"),
    ] {
        let file = repo.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    // A change to show: the driver opens the repository once its changes are read.
    fs::write(repo.join("notes.txt"), "untracked\n").unwrap();
    canonical_path(&repo).expect("canonicalize repository")
}

fn sparse_window_loaded(app: &CtrlGitApp) -> bool {
    app.large_repo
        .sparse_window
        .as_ref()
        .is_some_and(|window| matches!(window.loaded, Some(Ok(_))))
}

fn health(app: &CtrlGitApp) -> Option<&ctrlgit_core::ops::RepoHealth> {
    app.repo_health()
}

/// The palette opens the Sparse Checkout window; a folder ticked in the tree is checked out
/// alone; the Files tab says so and opens it again; Turn Off brings every file back.
#[test]
fn e2e_sparse_checkout_folders_are_chosen_from_the_tree() {
    run_isolated!(
        "e2e_sparse_checkout_folders_are_chosen_from_the_tree",
        |area| {
            let repo = folders_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the health of the repository", |app| health(app).is_some());

            // Nothing to turn off yet: the palette says why.
            assert!(
                PaletteCommand::DisableSparseCheckout
                    .unavailable(&d.app.palette_context())
                    .is_some()
            );
            d.app
                .execute_palette_command(PaletteCommand::ChooseSparseFolders);
            d.run_until("the folders of HEAD", sparse_window_loaded);
            assert!(
            d.has("Sparse checkout is off: every file is in the working tree. Choosing folders turns it on and removes the others from the working tree (not from the history)."),
            "{:?}",
            d.visible_labels()
        );
            assert!(d.has("app") && d.has("lib"), "{:?}", d.visible_labels());
            d.click_label("app");
            assert!(d.has("1 folder chosen"));
            d.click_label("Turn On with These Folders");
            assert!(d.app.large_repo.sparse_window.is_none());
            d.run_until("the sparse checkout", |app| {
                health(app).is_some_and(|h| h.sparse) && app.local_jobs_pending == 0
            });
            assert!(repo.join("app/src/main.rs").is_file());
            assert!(!repo.join("lib").exists(), "lib is left out");
            assert_eq!(
                git_stdout(&repo, &["sparse-checkout", "list"]).trim(),
                "app"
            );

            // The Files tab lists what is on disk, says it is sparse and opens the window.
            d.app.sidebar_state.tab = crate::sidebar::SidebarTab::Explorer;
            d.run_until("the files list", |app| app.sidebar_state.files_loaded);
            assert_eq!(
                d.app.sidebar_state.repo_files,
                ["README.md", "app/docs/guide.md", "app/src/main.rs"]
            );
            assert!(d.has("Sparse checkout: some folders only"));
            d.click_label("Choose Folders…");
            d.run_until("the folders of HEAD again", sparse_window_loaded);
            assert!(d.has("Sparse checkout is on: 1 folder checked out."));
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.large_repo.sparse_window.is_none());

            d.app
                .execute_palette_command(PaletteCommand::DisableSparseCheckout);
            d.run_until("every file back", |app| {
                health(app).is_some_and(|h| !h.sparse) && app.local_jobs_pending == 0
            });
            assert!(repo.join("lib/core.rs").is_file());
        }
    );
}

/// A partial, sparse clone from the Clone tab: the Sparse Checkout window opens on the new
/// repository, and a folder chosen there downloads its files.
#[test]
fn e2e_a_partial_sparse_clone_opens_the_folders_to_choose() {
    run_isolated!(
        "e2e_a_partial_sparse_clone_opens_the_folders_to_choose",
        |area| {
            let origin = folders_repo(area);
            let url = format!(
                "file:///{}",
                origin
                    .to_string_lossy()
                    .replace('\\', "/")
                    .trim_start_matches("//?/")
                    .trim_start_matches('/')
            );
            let clones = area.join("clones");
            fs::create_dir_all(&clones).unwrap();
            let mut d = Driver::open(&origin);

            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            assert!(d.app.clone_repo_modal.is_open);
            d.app.clone_repo_modal.url_input = url;
            d.app.clone_repo_modal.parent_dir_input = clones.to_string_lossy().to_string();
            d.app.clone_repo_modal.folder_name_input = "light".to_string();
            d.settle();
            d.click_label("Without file contents");
            d.click_label(
                "Sparse checkout: only the files at the top, then choose the folders (--sparse)",
            );
            assert_eq!(
                d.app.clone_repo_modal.clone_options(),
                ctrlgit_core::ops::CloneOptions {
                    recurse_submodules: d.app.clone_repo_modal.recurse_submodules,
                    filter: ctrlgit_core::ops::CloneFilter::BlobNone,
                    sparse: true,
                    depth: None,
                    single_branch: false,
                }
            );
            d.click_label("\u{E20C} Clone");
            d.run_until("the folders of the new clone", |app| {
                app.repo_root.ends_with("light") && sparse_window_loaded(app)
            });
            let cloned = clones.join("light");
            assert_eq!(
                git_stdout(&cloned, &["config", "remote.origin.partialclonefilter"]).trim(),
                "blob:none"
            );
            assert!(cloned.join("README.md").is_file() && !cloned.join("app").exists());

            d.click_label("lib");
            d.click_label("Apply");
            d.run_until("lib checked out", |app| {
                app.local_jobs_pending == 0 && health(app).is_some_and(|h| h.sparse && h.partial)
            });
            assert!(cloned.join("lib/core.rs").is_file());
            assert!(!cloned.join("app").exists());
        }
    );
}

/// A large repository without git's speed-ups gets a note above the graph: Dismiss hides it
/// for good, Speed Up turns on what it lacks and leaves what the user configured.
#[test]
fn e2e_a_large_repository_gets_one_note_that_speeds_it_up() {
    run_isolated!(
        "e2e_a_large_repository_gets_one_note_that_speeds_it_up",
        |area| {
            let repo = fixture_repo(area);
            // Large from 1 file; maintenance already registered (the global configuration is the
            // test's own home), the file system monitor turned off by the user: neither proposed,
            // so the test starts no scheduled task and no daemon.
            ctrlgit_core::ops::set_large_repository_thresholds(1, u64::MAX);
            let toplevel = git_stdout(&repo, &["rev-parse", "--show-toplevel"]);
            git(
                &repo,
                &[
                    "config",
                    "--global",
                    "--add",
                    "maintenance.repo",
                    toplevel.trim(),
                ],
            );
            git(&repo, &["config", "core.fsmonitor", "false"]);
            let mut d = Driver::open(&repo);
            let note = "This repository is large: Git can be faster here";
            d.run_until("the note", |app| health(app).is_some());
            d.settle();
            assert!(d.has(note), "{:?}", d.visible_labels());
            assert_eq!(
                health(&d.app).unwrap().suggestions(),
                [
                    ctrlgit_core::ops::Speedup::CommitGraph,
                    ctrlgit_core::ops::Speedup::UntrackedCache
                ]
            );

            d.click_label("Dismiss");
            assert!(!d.has(note));
            assert_eq!(d.app.config.speedup_note_dismissed.len(), 1);
            d.app.config.speedup_note_dismissed.clear();
            d.settle();
            assert!(d.has(note));

            d.click_label("Speed Up");
            d.run_until("the speed-ups", |app| {
                app.local_jobs_pending == 0
                    && health(app).is_some_and(|h| h.commit_graph && h.untracked_cache_on())
            });
            d.settle();
            assert!(!d.has(note), "nothing left to propose");
            assert_eq!(
                git_stdout(&repo, &["config", "--local", "core.untrackedCache"]).trim(),
                "true"
            );
            assert_eq!(
                git_stdout(&repo, &["config", "core.fsmonitor"]).trim(),
                "false",
                "the user's choice stays"
            );
        }
    );
}

/// Settings → Git & Identity → Large Repositories names the git keys and runs each action; the palette has its
/// page and says when maintenance already runs.
#[test]
fn e2e_large_repository_settings_name_the_keys_and_apply_them() {
    run_isolated!(
        "e2e_large_repository_settings_name_the_keys_and_apply_them",
        |area| {
            let repo = fixture_repo(area);
            let toplevel = git_stdout(&repo, &["rev-parse", "--show-toplevel"]);
            git(
                &repo,
                &[
                    "config",
                    "--global",
                    "--add",
                    "maintenance.repo",
                    toplevel.trim(),
                ],
            );
            let mut d = Driver::open(&repo);
            d.run_until("the health of the repository", |app| health(app).is_some());
            assert_eq!(
                PaletteCommand::StartMaintenance.unavailable(&d.app.palette_context()),
                Some("Background maintenance already runs on this repository")
            );

            d.app
                .execute_palette_command(PaletteCommand::OpenLargeRepoSettings);
            d.settle();
            assert_eq!(
                d.app.settings_state.active_category,
                crate::settings::SettingsCategory::GitIdentity
            );
            for shown in [
                "Write Commit-Graph Now",
                "core.untrackedCache not set: off",
                "Runs on this repository",
                "Stop for This Repository",
            ] {
                assert!(d.has(shown), "{shown}: {:?}", d.visible_labels());
            }
            d.click_label("Write Commit-Graph Now");
            d.run_until("the commit-graph", |app| {
                app.local_jobs_pending == 0 && health(app).is_some_and(|h| h.commit_graph)
            });
            d.settle();
            assert!(d.has("Written"), "{:?}", d.visible_labels());
            let graph = PathBuf::from(git_stdout(&repo, &["rev-parse", "--git-common-dir"]).trim());
            let graph = if graph.is_absolute() {
                graph
            } else {
                repo.join(graph)
            };
            assert!(graph.join("objects/info/commit-graph").is_file());
        }
    );
}
