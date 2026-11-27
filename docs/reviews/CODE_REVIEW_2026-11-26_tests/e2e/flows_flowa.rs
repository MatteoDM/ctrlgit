//! Review 2026-11-26, user flows A (reviewer flowa): discard, stage, submodules and nested
//! repositories driven through the whole app, each flow opened, every control used, made to
//! fail, cancelled, and checked against the repository on disk.

use super::*;

/// A fresh repository with the test identity at `dir`.
fn init(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "CtrlGit Flow A"]);
    git(dir, &["config", "user.email", "flowa@example.invalid"]);
    git(dir, &["config", "core.autocrlf", "false"]);
}

fn global_identity(area: &Path) {
    git(
        area,
        &["config", "--global", "protocol.file.allow", "always"],
    );
    git(area, &["config", "--global", "user.name", "CtrlGit Flow A"]);
    git(
        area,
        &["config", "--global", "user.email", "flowa@example.invalid"],
    );
    git(area, &["config", "--global", "core.autocrlf", "false"]);
}

/// The layout of the discard flows: a tracked change, an untracked file, a nested repository
/// with a commit in an untracked folder (`tools/nested/`), an embedded repository at another
/// commit than the one recorded (`vendor/emb`), and a broken repository (a `.git` with objects
/// and refs but no `HEAD`) holding a file (`broken/`).
struct Layout {
    repo: PathBuf,
    emb_second: String,
    nested_head: String,
}

fn layout(area: &Path) -> Layout {
    global_identity(area);
    let repo = area.join("repo");
    init(&repo);
    fs::write(repo.join("a.txt"), "one\n").unwrap();
    fs::create_dir_all(repo.join("dir")).unwrap();
    fs::write(repo.join("dir/t.txt"), "tee\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);

    let emb = repo.join("vendor/emb");
    init(&emb);
    fs::write(emb.join("e.txt"), "e1\n").unwrap();
    git(&emb, &["add", "e.txt"]);
    git(&emb, &["commit", "-qm", "emb one"]);
    let emb_first = head_hash(&emb);
    fs::write(emb.join("e.txt"), "e2\n").unwrap();
    git(&emb, &["commit", "-qam", "emb two"]);
    let emb_second = head_hash(&emb);
    git(&emb, &["checkout", "-q", &emb_first]);
    git(&repo, &["add", "vendor/emb"]);
    git(&repo, &["commit", "-qm", "embed emb"]);
    git(&emb, &["checkout", "-q", &emb_second]);

    let nested = repo.join("tools/nested");
    init(&nested);
    fs::write(nested.join("n.txt"), "n\n").unwrap();
    git(&nested, &["add", "n.txt"]);
    git(&nested, &["commit", "-qm", "nested one"]);
    let nested_head = head_hash(&nested);

    let broken = repo.join("broken");
    fs::create_dir_all(broken.join(".git/objects")).unwrap();
    fs::create_dir_all(broken.join(".git/refs/heads")).unwrap();
    fs::write(broken.join(".git/objects/precious"), "objects\n").unwrap();
    fs::write(broken.join("keep.txt"), "broken's file\n").unwrap();

    fs::write(repo.join("a.txt"), "one, edited\n").unwrap();
    fs::write(repo.join("junk.txt"), "junk\n").unwrap();
    let repo = canonical_path(&repo).unwrap();
    Layout {
        repo,
        emb_second,
        nested_head,
    }
}

fn unstaged_paths(app: &CtrlGitApp) -> Vec<String> {
    let mut paths: Vec<String> = app
        .repo_state
        .as_ref()
        .map(|r| r.working.unstaged.iter().map(|f| f.path.clone()).collect())
        .unwrap_or_default();
    paths.sort();
    paths
}

fn all_listed(app: &CtrlGitApp, wanted: &[&str]) -> bool {
    let paths = unstaged_paths(app);
    wanted.iter().all(|p| paths.iter().any(|q| q == p))
}

const LAYOUT_ROWS: [&str; 5] = [
    "a.txt",
    "junk.txt",
    "tools/nested/",
    "broken/keep.txt",
    "vendor/emb",
];

/// What must never go, whatever discard ran: the nested repository and its commit, the broken
/// repository's `.git` and its objects, the embedded repository's commit checked out.
fn nothing_kept_lost(l: &Layout, step: &str) {
    assert_eq!(
        head_hash(&l.repo.join("tools/nested")),
        l.nested_head,
        "{step}: nested repository"
    );
    assert!(
        l.repo.join("tools/nested/n.txt").is_file(),
        "{step}: nested file"
    );
    assert!(
        l.repo.join("broken/.git/objects/precious").is_file(),
        "{step}: broken repository's objects"
    );
    assert_eq!(
        head_hash(&l.repo.join("vendor/emb")),
        l.emb_second,
        "{step}: the embedded repository stays at its commit"
    );
}

/// With `FLOWA_SHOW` set, fails the child so its output (the `eprintln!`s) is shown.
fn show() {
    if std::env::var_os("FLOWA_SHOW").is_some() {
        panic!("FLOWA_SHOW: output shown");
    }
}

fn dump_texts(d: &Driver, tag: &str) {
    for t in d.texts.iter().filter(|t| t.text.len() > 25) {
        eprintln!("  {tag}: {}", t.text);
    }
}

/// The graph's *Discard all changes...*, clicked in the context menu of the working tree's
/// row, with a nested, an embedded and a broken repository: the question names the nested
/// one; Cancel, Escape and Enter (the focused Cancel) leave everything; confirmed, the files go
/// and the three repositories stay, each named after.
#[test]
fn e2e_flowa_graph_discard_all_with_nested_embedded_and_broken() {
    run_isolated!(
        "e2e_flowa_graph_discard_all_with_nested_embedded_and_broken",
        |area| {
            let l = layout(area);
            let mut d = Driver::open(&l.repo);
            d.run_until("every change listed", |app| all_listed(app, &LAYOUT_ROWS));
            d.settle_until_still();
            eprintln!("listed: {:?}", unstaged_paths(&d.app));

            let open_menu = |d: &mut Driver| {
                let wip = d
                    .text_center("// WIP")
                    .unwrap_or_else(|| panic!("no WIP row: {:?}", d.visible_labels()));
                d.click_with(wip, PointerButton::Secondary);
                d.settle();
                d.click_label("\u{E4A6} Discard all changes...");
                d.settle_until_still();
                assert_eq!(
                    d.dialog_title().as_deref(),
                    Some("Discard All Changes"),
                    "{:?}",
                    d.visible_labels()
                );
                d.assert_window_on_screen("Discard All Changes", "when it opens");
            };

            open_menu(&mut d);
            let note = "'tools/nested/' is a Git repository and will be kept";
            assert!(d.has_text_starting_with(note), "{:?}", d.visible_labels());
            dump_texts(&d, "dialog");
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:?}");

            // Cancel.
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            // Escape.
            open_menu(&mut d);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "Escape closes it");
            // Enter: the focused Cancel.
            open_menu(&mut d);
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "Enter gives the safe answer");
            assert_eq!(
                fs::read_to_string(l.repo.join("a.txt")).unwrap(),
                "one, edited\n"
            );
            assert!(l.repo.join("junk.txt").is_file());
            nothing_kept_lost(&l, "after the cancels");

            // Confirmed.
            open_menu(&mut d);
            d.click_label("Discard all changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            d.settle_until_still();
            let status = status_text(&d.app);
            eprintln!("status: {status}");
            eprintln!(
                "git status after: {}",
                git_stdout(&l.repo, &["status", "--porcelain"])
            );
            eprintln!("listed after: {:?}", unstaged_paths(&d.app));
            assert_eq!(fs::read_to_string(l.repo.join("a.txt")).unwrap(), "one\n");
            assert!(!l.repo.join("junk.txt").exists());
            nothing_kept_lost(&l, "after the discard");
            assert!(
                l.repo.join("broken/keep.txt").is_file(),
                "the broken repository is kept out of the clean"
            );
            for named in ["'tools/nested/'", "'broken/'", "vendor/emb"] {
                assert!(status.contains(named), "{named} not said: {status}");
            }
            show();
        }
    );
}

/// *Discard All Unstaged* (the danger button of the unstaged list) on the same layout, then
/// again on what is left: the second says nothing was discarded and names what stayed.
#[test]
fn e2e_flowa_discard_all_unstaged_with_nested_embedded_and_broken() {
    run_isolated!(
        "e2e_flowa_discard_all_unstaged_with_nested_embedded_and_broken",
        |area| {
            let l = layout(area);
            let mut d = Driver::open(&l.repo);
            d.click_label("Changes");
            d.run_until("every change listed", |app| all_listed(app, &LAYOUT_ROWS));
            d.settle_until_still();
            d.click_label("Discard");
            d.settle_until_still();
            assert_eq!(
                d.dialog_title().as_deref(),
                Some("Discard All Unstaged Changes")
            );
            d.assert_window_on_screen("Discard All Unstaged Changes", "when it opens");
            dump_texts(&d, "dialog 1");
            d.click_label("Discard unstaged changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            d.settle_until_still();
            let status = status_text(&d.app);
            eprintln!("status 1: {status}");
            eprintln!("listed after: {:?}", unstaged_paths(&d.app));
            assert_eq!(fs::read_to_string(l.repo.join("a.txt")).unwrap(), "one\n");
            assert!(!l.repo.join("junk.txt").exists());
            nothing_kept_lost(&l, "after the discard");
            assert!(l.repo.join("broken/keep.txt").is_file());

            // Again: only what stays is listed.
            if d.has("Discard") {
                d.click_label("Discard");
                d.settle_until_still();
                dump_texts(&d, "dialog 2");
                if d.has("Discard unstaged changes") {
                    d.click_label("Discard unstaged changes");
                    d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
                }
                d.settle_until_still();
                eprintln!("status 2: {}", status_text(&d.app));
                nothing_kept_lost(&l, "after the second discard");
            }
            show();
        }
    );
}

/// The submodules fixture of `submodules.rs`: a library with two commits, a parent recording
/// its first at `deps/lib`, a change in the parent (`working.txt`).
struct Sub {
    library: PathBuf,
    parent: PathBuf,
    first: String,
    second: String,
}

fn sub_fixture(area: &Path) -> Sub {
    global_identity(area);
    let library = area.join("library");
    init(&library);
    fs::write(library.join("lib.txt"), "v1\n").unwrap();
    git(&library, &["add", "lib.txt"]);
    git(&library, &["commit", "-qm", "lib v1"]);
    let first = head_hash(&library);
    fs::write(library.join("lib.txt"), "v2\n").unwrap();
    git(&library, &["commit", "-qam", "lib v2"]);
    let second = head_hash(&library);
    let parent = area.join("parent");
    init(&parent);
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
    let parent = canonical_path(&parent).unwrap();
    Sub {
        library,
        parent,
        first,
        second,
    }
}

fn sub_state<'a>(app: &'a CtrlGitApp, path: &str) -> Option<&'a ctrlgit_core::types::Submodule> {
    app.repo_state
        .as_ref()?
        .submodules
        .iter()
        .find(|s| s.path == path)
}

fn staged_list(repo: &Path) -> String {
    git_stdout(repo, &["diff", "--cached", "--name-only"])
}

fn refocus(d: &mut Driver) {
    d.step_with(Vec::new(), |raw| raw.focused = false);
    d.step_with(Vec::new(), |raw| raw.focused = true);
}

/// A submodule set to `ignore = all` in `.gitmodules`, at another commit: git hides it, the
/// list hides it, and no Stage reaches its new commit: *Stage all* of the list, the graph's
/// *Stage all changes*, the palette's *Stage All*, a Stage Folder of `deps`. *Discard all*
/// leaves it where it is.
#[test]
fn e2e_flowa_a_hidden_submodule_is_staged_by_no_stage() {
    run_isolated!("e2e_flowa_a_hidden_submodule_is_staged_by_no_stage", |area| {
        let f = sub_fixture(area);
        git(
            &f.parent,
            &["config", "-f", ".gitmodules", "submodule.deps/lib.ignore", "all"],
        );
        git(&f.parent, &["commit", "-qam", "ignore lib"]);
        git(&f.parent.join("deps/lib"), &["checkout", "-q", &f.second]);
        fs::write(f.parent.join("deps/other.txt"), "beside\n").unwrap();
        let mut d = Driver::open(&f.parent);
        d.click_label("Changes");
        d.run_until("the two changes", |app| {
            all_listed(app, &["working.txt", "deps/other.txt"])
        });
        d.settle_until_still();
        assert!(
            !unstaged_paths(&d.app).contains(&"deps/lib".to_string()),
            "hidden: {:?}",
            unstaged_paths(&d.app)
        );
        let staged_ok = |d: &mut Driver, how: &str| {
            d.run_until("the stage and its refresh", jobs_and_their_refresh_done);
            d.settle();
            let staged = staged_list(&f.parent);
            eprintln!("{how}: staged {staged:?}, status {}", status_text(&d.app));
            assert!(staged.contains("working.txt"), "{how}: {staged}");
            assert!(!staged.contains("deps/lib\n"), "{how} staged the hidden submodule: {staged}");
            git(&f.parent, &["reset", "-q"]);
            refocus(d);
            d.run_until("unstaged again", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.is_empty())
            });
            d.settle();
        };
        d.click_label("Stage all");
        staged_ok(&mut d, "Stage all");

        let wip = d.text_center("// WIP").expect("WIP row");
        d.click_with(wip, PointerButton::Secondary);
        d.settle();
        d.click_label("\u{E3D4} Stage all changes");
        staged_ok(&mut d, "graph Stage all changes");

        d.app
            .execute_palette_command(crate::modals::command_palette::PaletteCommand::StageAll);
        staged_ok(&mut d, "palette Stage All");

        // Discard all: it stays at its commit.
        let wip = d.text_center("// WIP").expect("WIP row");
        d.click_with(wip, PointerButton::Secondary);
        d.settle();
        d.click_label("\u{E4A6} Discard all changes...");
        d.settle_until_still();
        dump_texts(&d, "discard all");
        d.click_label("Discard all changes");
        d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
        d.settle();
        eprintln!("discard all: {}", status_text(&d.app));
        assert_eq!(head_hash(&f.parent.join("deps/lib")), f.second);
        assert!(!f.parent.join("deps/other.txt").exists());
        let _ = (&f.library, &f.first);
        show();
    });
}

/// *Delete Submodule…* of a submodule moved by *Edit Submodule* (its name is still `deps/lib`,
/// its path `third/lib`), with *Also delete its clone*: every control of the dialog used,
/// Escape and Enter cancel, then deleted: its folder, its clone, its settings in `.gitmodules`
/// and `.git/config`, the change staged.
#[test]
fn e2e_flowa_delete_a_moved_submodule_with_its_clone() {
    run_isolated!("e2e_flowa_delete_a_moved_submodule_with_its_clone", |area| {
        let f = sub_fixture(area);
        let mut d = Driver::open(&f.parent);
        d.run_until("the submodule", |app| sub_state(app, "deps/lib").is_some());
        d.settle();

        // Move it with Edit Submodule, to folders that do not exist yet.
        d.context_click_label("Submodule deps/lib");
        d.settle();
        d.click_label("\u{E3B4} Edit deps/lib\u{2026}");
        d.settle();
        d.exercise_window("Edit Submodule", &[]);
        d.click_label("Path");
        d.key(Key::A, Modifiers::COMMAND);
        d.type_text("third/party/lib");
        d.settle();
        d.click_label("Save Changes");
        d.run_until("moved", |app| sub_state(app, "third/party/lib").is_some());
        d.run_until("the move and its refresh", jobs_and_their_refresh_done);
        d.settle();
        eprintln!("move: {}", status_text(&d.app));
        assert_eq!(head_hash(&f.parent.join("third/party/lib")), f.first);
        assert!(!f.parent.join("deps/lib").exists());
        let modules = f.parent.join(".git/modules/deps/lib");
        assert!(modules.is_dir());
        eprintln!(
            "core.worktree: {}",
            git_stdout(&modules, &["config", "core.worktree"])
        );
        eprintln!(
            "git submodule status: {}",
            git_stdout(&f.parent, &["submodule", "status"])
        );

        // Move onto a folder that exists: refused, nothing moved.
        fs::create_dir_all(f.parent.join("taken")).unwrap();
        fs::write(f.parent.join("taken/x.txt"), "x\n").unwrap();
        d.context_click_label("Submodule third/party/lib");
        d.settle();
        d.click_label("\u{E3B4} Edit third/party/lib\u{2026}");
        d.settle();
        d.click_label("Path");
        d.key(Key::A, Modifiers::COMMAND);
        d.type_text("taken");
        d.settle();
        dump_texts(&d, "edit taken");
        if d.enabled("Save Changes") == Some(true) {
            d.click_label("Save Changes");
            d.run_until("the move and its refresh", jobs_and_their_refresh_done);
            d.settle();
        }
        eprintln!("move onto taken: {}", status_text(&d.app));
        assert!(f.parent.join("third/party/lib/lib.txt").is_file());
        assert!(!f.parent.join("taken/lib").exists());
        if d.app.prompt_modal.is_some() {
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
        }
        git(&f.parent, &["commit", "-qm", "moved lib"]);
        refocus(&mut d);
        d.settle();

        // Delete it, with its clone.
        d.context_click_label("Submodule third/party/lib");
        d.settle();
        d.click_label("\u{E4A6} Delete This Submodule\u{2026}");
        d.run_until("what it holds", |app| app.reads_pending == 0);
        d.settle_until_still();
        assert_eq!(d.dialog_title().as_deref(), Some("Delete Submodule"));
        dump_texts(&d, "delete");
        d.key(Key::Enter, Modifiers::NONE);
        d.settle();
        eprintln!("Delete: Enter closed it: {}", d.app.prompt_modal.is_none());
        if d.app.prompt_modal.is_none() {
            d.context_click_label("Submodule third/party/lib");
            d.settle();
            d.click_label("\u{E4A6} Delete This Submodule\u{2026}");
            d.run_until("what it holds", |app| app.reads_pending == 0);
            d.settle_until_still();
        }
        let used = d.exercise_window("Delete Submodule", &[]);
        eprintln!("controls used: {used}");
        d.click_label("Cancel");
        d.settle();
        assert!(d.app.prompt_modal.is_none());
        assert!(f.parent.join("third/party/lib/lib.txt").is_file());
        d.context_click_label("Submodule third/party/lib");
        d.settle();
        d.click_label("\u{E4A6} Delete This Submodule\u{2026}");
        d.run_until("what it holds", |app| app.reads_pending == 0);
        d.settle_until_still();
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(d.app.prompt_modal.is_none(), "Escape");
        d.context_click_label("Submodule third/party/lib");
        d.settle();
        d.click_label("\u{E4A6} Delete This Submodule\u{2026}");
        d.run_until("what it holds", |app| app.reads_pending == 0);
        d.settle_until_still();
        d.click_label("Also delete its clone (commits found only there are lost)");
        d.settle();
        d.click_label("Delete Submodule");
        d.run_until("the delete and its refresh", jobs_and_their_refresh_done);
        d.settle();
        eprintln!("delete: {}", status_text(&d.app));
        assert!(!f.parent.join("third/party/lib").exists());
        assert!(!modules.exists(), "the clone is deleted");
        let gitmodules = fs::read_to_string(f.parent.join(".gitmodules")).unwrap_or_default();
        assert!(!gitmodules.contains("lib"), "{gitmodules}");
        let config = fs::read_to_string(f.parent.join(".git/config")).unwrap();
        assert!(!config.contains("submodule"), "{config}");
        eprintln!("staged: {}", git_stdout(&f.parent, &["status", "--porcelain"]));
        assert!(d.app.repo_state.as_ref().unwrap().submodules.is_empty());
        let _ = (&f.library, &f.second);
        show();
    });
}

/// *Discard Submodule Changes…*: Escape while it reads, the dialog's controls, Enter (Cancel),
/// another repository's tab opened and closed with the dialog open, then confirmed.
#[test]
fn e2e_flowa_discard_submodule_changes_dialog_survives_keys_and_tabs() {
    run_isolated!(
        "e2e_flowa_discard_submodule_changes_dialog_survives_keys_and_tabs",
        |area| {
            let f = sub_fixture(area);
            let other = area.join("other");
            init(&other);
            fs::write(other.join("o.txt"), "o\n").unwrap();
            git(&other, &["add", "o.txt"]);
            git(&other, &["commit", "-qm", "other"]);
            fs::write(other.join("o.txt"), "o2\n").unwrap();
            let other = canonical_path(&other).unwrap();
            let sub = f.parent.join("deps/lib");
            git(&sub, &["checkout", "-q", &f.second]);
            fs::write(sub.join("lib.txt"), "mine\n").unwrap();
            fs::write(sub.join("new.txt"), "untracked\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.run_until("dirty and moved", |app| {
                sub_state(app, "deps/lib").is_some_and(|s| s.is_dirty() && s.is_moved())
            });
            d.settle();

            // Escape straight after opening: while it reads, or just after.
            d.app.open_discard_submodule("deps/lib");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            d.run_until("the preview", |app| {
                matches!(&app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
            });
            d.settle_until_still();
            dump_texts(&d, "discard sub");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            eprintln!("Discard sub: Enter closed it: {}", d.app.prompt_modal.is_none());
            if d.app.prompt_modal.is_none() {
                d.click_label("Submodule actions: deps/lib");
                d.settle();
                d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
                d.run_until("the preview", |app| {
                    matches!(&app.prompt_modal,
                        Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
                });
                d.settle_until_still();
            }
            let used = d.exercise_window("Discard Submodule Changes", &[]);
            eprintln!("controls used: {used}");
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(head_hash(&sub), f.second);

            // Ctrl+Tab with the dialog open: the dialog keeps the keys.
            d.app.open_repository_in_background(other.to_string_lossy().into_owned());
            d.settle();
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            d.run_until("the preview", |app| {
                matches!(&app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
            });
            d.settle();
            d.key(Key::Tab, Modifiers::CTRL);
            d.settle_until_still();
            eprintln!(
                "Ctrl+Tab with the dialog: root is parent {}, dialog {:?}",
                d.app.repo_root == f.parent.to_string_lossy(),
                d.dialog_title()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            // Go to the other repository and back, then open it again.
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                app.repo_root == other.to_string_lossy()
                    && app.repo_state.as_ref().is_some_and(|r| r.root == app.repo_root)
            });
            d.settle_until_still();
            d.app.open_repository(f.parent.to_string_lossy().into_owned());
            d.run_until("back", |app| {
                app.repo_root == f.parent.to_string_lossy()
                    && app.repo_state.as_ref().is_some_and(|r| r.root == app.repo_root)
            });
            d.run_until("dirty and moved again", |app| {
                sub_state(app, "deps/lib").is_some_and(|s| s.is_dirty() && s.is_moved())
            });
            d.settle_until_still();
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            d.run_until("the preview", |app| {
                matches!(&app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
            });
            d.settle_until_still();
            d.click_label("Also delete its 1 untracked file(s) and folder(s)");
            d.settle();
            d.click_label("Discard Submodule Changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            d.settle();
            eprintln!("discard: {}", status_text(&d.app));
            assert_eq!(head_hash(&sub), f.first);
            assert!(!sub.join("new.txt").exists());
            assert_eq!(fs::read_to_string(sub.join("lib.txt")).unwrap(), "v1\n");
            assert_eq!(
                git_stdout(&f.parent, &["status", "--porcelain"]),
                "?? working.txt\n"
            );
            let _ = &f.library;
            show();
        }
    );
}

/// The keyboard focus of a confirmation goes to its safe button when it opens (`safe_choice`),
/// so Enter cancels. *Discard Submodule Changes…* and *Delete Submodule…* first show a
/// "Reading…" line with a Cancel of its own, then the answer with another Cancel: the focus
/// stays on the first, which is gone. Enter on the dialog as read does nothing, nor does Space.
#[test]
fn e2e_flowa_enter_cancels_the_submodule_dialogs_once_read() {
    run_isolated!(
        "e2e_flowa_enter_cancels_the_submodule_dialogs_once_read",
        |area| {
            let f = sub_fixture(area);
            fs::write(f.parent.join("deps/lib/lib.txt"), "mine\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.run_until("dirty", |app| {
                sub_state(app, "deps/lib").is_some_and(|s| s.is_dirty())
            });
            d.settle();

            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            d.run_until("the preview", |app| {
                matches!(&app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
            });
            d.settle_until_still();
            assert!(d.has("Put submodule 'deps/lib' back as this repository records it?"));
            let focused = d.ctx.memory(|m| m.focused());
            eprintln!("focused after the read: {focused:?}");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            let discard_open = d.app.prompt_modal.is_some();

            if discard_open {
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E4A6} Delete This Submodule\u{2026}");
            d.run_until("what it holds", |app| app.reads_pending == 0);
            d.settle_until_still();
            assert!(d.has_text_starting_with("Delete submodule 'deps/lib'?"));
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            let delete_open = d.app.prompt_modal.is_some();
            assert!(f.parent.join("deps/lib/lib.txt").is_file());
            assert!(
                !discard_open && !delete_open,
                "Enter left open: Discard Submodule Changes {discard_open}, Delete Submodule \
                 {delete_open}"
            );
        }
    );
}

/// A nested repository whose own filter runs a command (it writes `marker` when it runs), in a
/// fixture repository: its panel, its row's menu, *Stage all* and its question, every Discard,
/// and the question's *Stage as Embedded Repository*: none may run its filter, and what is
/// refused says why.
#[cfg(unix)]
#[test]
fn e2e_flowa_an_untrusted_nested_repository_through_every_action() {
    run_isolated!(
        "e2e_flowa_an_untrusted_nested_repository_through_every_action",
        |area| {
            let repo = fixture_repo(area);
            let nested = repo.join("nested");
            init(&nested);
            fs::write(nested.join("a.txt"), "a\n").unwrap();
            git(&nested, &["add", "a.txt"]);
            git(&nested, &["commit", "-qm", "a"]);
            let marker = area.join("RAN_BY_NESTED");
            fs::write(nested.join(".gitattributes"), "a.txt filter=evil\n").unwrap();
            git(
                &nested,
                &[
                    "config",
                    "filter.evil.clean",
                    &format!("touch '{}'; cat", marker.display()),
                ],
            );
            std::thread::sleep(Duration::from_millis(1100));
            fs::write(nested.join("a.txt"), "a\n").unwrap();
            let ran = || marker.exists();

            let mut d = Driver::open(&repo);
            d.run_until("nested/ marked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("nested/"))
            });
            d.click_label("Changes");
            d.settle();
            d.click_label("nested");
            d.run_until("the panel read", |app| app.reads_pending == 0);
            d.settle_until_still();
            dump_texts(&d, "panel");
            assert!(!ran(), "the panel ran its filter");
            assert!(
                d.has_text_starting_with(&format!(
                    "{} 'nested' has settings of its own that run commands",
                    Codicon::Warning.glyph()
                )),
                "{:?}",
                d.visible_labels()
            );
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:?}");

            // Its menu.
            d.context_click_label("nested");
            d.settle();
            let stage = "Stage as Embedded Repository\u{2026}".to_string();
            for w in d.widget_matches(&stage) {
                eprintln!("menu/panel {stage}: disabled {}", w.disabled);
            }
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // Stage all: the question.
            d.click_label("Stage all");
            d.settle_until_still();
            eprintln!("Stage all dialog: {:?}", d.dialog_title());
            dump_texts(&d, "stage all");
            for label in ["Stage as Embedded Repository", "Stage the Rest", "Cancel"] {
                eprintln!("  {label}: enabled {:?}", d.enabled(label));
            }
            let embed_offered = d.enabled("Stage as Embedded Repository") == Some(true);
            if embed_offered {
                d.click_label("Stage as Embedded Repository");
                d.run_until("the stage and its refresh", jobs_and_their_refresh_done);
                d.settle();
            }
            eprintln!("stage as embedded: {}", status_text(&d.app));
            eprintln!(
                "index has nested: {:?}",
                git_stdout(&repo, &["ls-files", "-s", "--", "nested"])
            );
            assert!(!ran(), "staging ran its filter");
            assert!(
                git_stdout(&repo, &["ls-files", "-s", "--", "nested"])
                    .trim()
                    .is_empty(),
                "an untrusted repository embedded"
            );
            if d.app.prompt_modal.is_some() {
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            git(&repo, &["reset", "-q"]);
            refocus(&mut d);
            d.settle();

            // Discard all of the list, and the graph's.
            d.click_label("Discard");
            d.settle();
            if d.has("Discard unstaged changes") {
                d.click_label("Discard unstaged changes");
                d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            }
            eprintln!("discard all unstaged: {}", status_text(&d.app));
            assert!(!ran(), "a discard ran its filter");
            assert!(nested.join("a.txt").is_file() && nested.join(".git").is_dir());
            show();
            assert!(
                !embed_offered,
                "Stage all's question offers Stage as Embedded Repository for a repository its \
                 panel and menu say is not trusted; the click stages the rest and refuses it"
            );
        }
    );
}

/// *Update deps/lib* cancelled halfway, then what the status says puts it right: done from the
/// app, the submodule ends at its recorded commit with nothing of git's half-done checkout left.
#[test]
fn e2e_flowa_a_cancelled_submodule_update_is_put_right_from_the_app() {
    run_isolated!(
        "e2e_flowa_a_cancelled_submodule_update_is_put_right_from_the_app",
        |area| {
            const FILES: usize = 40;
            let f = sub_fixture(area);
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
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E094} Update deps/lib");
            d.run_until("git writing the files", |_| written() >= 3);
            d.click_label("Cancel");
            d.run_until("what the cancel left", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && status_text(app).contains("cancelled")
            });
            d.settle_until_still();
            let status = status_text(&d.app);
            eprintln!("cancelled: {status}");
            eprintln!(
                "sub status: {}",
                git_stdout(&sub, &["status", "--porcelain", "-uall"])
            );
            eprintln!(
                "sidebar: {:?}",
                sub_state(&d.app, "deps/lib").map(|s| (s.changes, s.untracked, s.head.clone()))
            );
            dump_texts(&d, "after cancel");

            // Update again, as anyone would.
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E094} Update deps/lib");
            d.run_until("the update and its refresh", jobs_and_their_refresh_done);
            d.settle_until_still();
            eprintln!("update again: {}", status_text(&d.app));
            eprintln!(
                "head {} (recorded {recorded}), status {}",
                head_hash(&sub),
                git_stdout(&sub, &["status", "--porcelain", "-uall"])
            );

            // Discard Submodule Changes, if it is not there yet.
            if head_hash(&sub) != recorded {
                d.click_label("Submodule actions: deps/lib");
                d.settle();
                d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
                d.run_until("the preview", |app| {
                    matches!(&app.prompt_modal,
                        Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
                });
                d.settle_until_still();
                dump_texts(&d, "discard");
                // As the dialog opens: its untracked files kept (the default).
                let tick = std::env::var_os("FLOWA_TICK").is_some();
                let untracked = d
                    .texts
                    .iter()
                    .find(|t| t.text.starts_with("Also delete its"))
                    .map(|t| t.text.clone());
                if let Some(untracked) = untracked.filter(|_| tick) {
                    d.click_label(&untracked);
                    d.settle();
                }
                if d.has("Discard Submodule Changes") {
                    d.click_label("Discard Submodule Changes");
                    d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
                }
                d.settle_until_still();
                eprintln!("discard: {}", status_text(&d.app));
            }
            eprintln!(
                "end: head {} (recorded {recorded}), status {}",
                head_hash(&sub),
                git_stdout(&sub, &["status", "--porcelain", "-uall"])
            );
            assert_eq!(head_hash(&sub), recorded);
            assert_eq!(git_stdout(&sub, &["status", "--porcelain", "-uall"]), "");
            show();
        }
    );
}

/// *Discard Submodule Changes…* of a submodule at another commit than the recorded one, with an
/// untracked file where the recorded commit has one (`extra.txt`) and a changed file: the dialog
/// keeps the untracked file by default and says the HEAD goes back. Confirmed so, the changed
/// file is discarded, then `git submodule update` refuses to overwrite `extra.txt`: the status
/// is git's error under "failed", the HEAD stays, and nothing says the changed file went.
#[test]
fn e2e_flowa_discard_submodule_changes_stopped_by_an_untracked_file_in_the_way() {
    run_isolated!(
        "e2e_flowa_discard_submodule_changes_stopped_by_an_untracked_file_in_the_way",
        |area| {
            let f = sub_fixture(area);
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
                sub_state(app, "deps/lib").is_some_and(|s| s.is_dirty() && s.is_moved())
            });
            d.settle();
            d.click_label("Submodule actions: deps/lib");
            d.settle();
            d.click_label("\u{E08A} Discard Submodule Changes\u{2026}");
            d.run_until("the preview", |app| {
                matches!(&app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some())
            });
            d.settle_until_still();
            dump_texts(&d, "dialog");
            assert_eq!(
                d.toggled("Also delete its 1 untracked file(s) and folder(s)"),
                Some(false)
            );
            assert_eq!(d.enabled("Discard Submodule Changes"), Some(true));
            d.click_label("Discard Submodule Changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            d.settle();
            let status = status_text(&d.app);
            eprintln!("status: {status}");
            let lib = fs::read_to_string(sub.join("lib.txt")).unwrap();
            eprintln!("lib.txt now {lib:?}, head {}", head_hash(&sub));
            // What happened: half the discard, said as a failure.
            let half_done = lib != "my edit\n" && head_hash(&sub) != recorded;
            assert!(
                !half_done,
                "the changed file was discarded, the HEAD stayed, and the status says: {status}"
            );
        }
    );
}

/// `lib.git` and `parent.git`, `pushing` a clone of the parent with `deps/lib`, both pushed;
/// then a commit of the submodule on its `main`, recorded by a commit of the parent, neither
/// pushed. As `push_fixture` in `submodules.rs`.
struct Push {
    lib_remote: PathBuf,
    parent_remote: PathBuf,
    parent: PathBuf,
    commit: String,
}

fn push_setup(area: &Path) -> Push {
    global_identity(area);
    let seed = area.join("seed");
    init(&seed);
    fs::write(seed.join("lib.txt"), "v1\n").unwrap();
    git(&seed, &["add", "lib.txt"]);
    git(&seed, &["commit", "-qm", "lib v1"]);
    let lib_remote = area.join("lib.git");
    git(area, &["clone", "-q", "--bare", "seed", "lib.git"]);
    let parent_remote = area.join("parent.git");
    git(area, &["init", "-q", "--bare", "-b", "main", "parent.git"]);
    let parent = area.join("pushing");
    init(&parent);
    git(
        &parent,
        &["remote", "add", "origin", parent_remote.to_str().unwrap()],
    );
    fs::write(parent.join("README.md"), "# parent\n").unwrap();
    git(&parent, &["add", "README.md"]);
    git(&parent, &["commit", "-qm", "parent"]);
    git(
        &parent,
        &["submodule", "add", "-q", lib_remote.to_str().unwrap(), "deps/lib"],
    );
    git(&parent, &["commit", "-qm", "add lib"]);
    git(&parent, &["push", "-q", "-u", "origin", "main"]);
    let sub = parent.join("deps/lib");
    fs::write(sub.join("lib.txt"), "v2\n").unwrap();
    git(&sub, &["commit", "-qam", "lib v2"]);
    let commit = head_hash(&sub);
    git(&parent, &["commit", "-qam", "lib at v2"]);
    fs::write(parent.join("working.txt"), "a change\n").unwrap();
    Push {
        lib_remote,
        parent_remote,
        parent: canonical_path(&parent).unwrap(),
        commit,
    }
}

impl Push {
    fn parent_pushed(&self) -> bool {
        git_stdout(&self.parent_remote, &["rev-parse", "main"]).trim() == head_hash(&self.parent)
    }
    fn lib_pushed(&self) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(&self.lib_remote)
            .args(["cat-file", "-e", &format!("{}^{{commit}}", self.commit)])
            .status()
            .is_ok_and(|s| s.success())
    }
}

fn asking_push(app: &CtrlGitApp) -> bool {
    matches!(
        app.prompt_modal,
        Some(PromptModal::SubmodulesNotPushed { .. })
    )
}

#[cfg(unix)]
fn hook(remote: &Path, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = remote.join("hooks").join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// *Push Submodules First* when the submodule's remote refuses (a `pre-receive` hook), when it
/// is not there (no network), and cancelled while the submodule's push runs: the parent is never
/// pushed after a submodule push that did not go, and the window says which one failed.
#[cfg(unix)]
#[test]
fn e2e_flowa_push_submodules_first_refused_unreachable_and_cancelled() {
    run_isolated!(
        "e2e_flowa_push_submodules_first_refused_unreachable_and_cancelled",
        |area| {
            let p = push_setup(area);
            let lib_remote = p.lib_remote.clone();
            hook(&lib_remote, "pre-receive", "echo 'policy: no pushes today' >&2; exit 1");
            let mut d = Driver::open(&p.parent);
            d.settle();

            // Refused by the submodule's remote.
            d.click_label("Push ↑1");
            d.run_until("the question", asking_push);
            d.settle_until_still();
            d.assert_window_on_screen("Submodule Commits Not Pushed", "when it opens");
            dump_texts(&d, "question");
            d.click_label("Push Submodules First");
            d.run_until("the push's end", |app| {
                !app.git_action_running() && app.local_jobs_pending == 0
            });
            d.settle_until_still();
            eprintln!("refused: {} / dialog {:?}", status_text(&d.app), d.dialog_title());
            assert!(!p.parent_pushed() && !p.lib_pushed());
            if d.app.prompt_modal.is_some() {
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }

            // The submodule's remote is gone.
            fs::rename(&lib_remote, area.join("lib.git.away")).unwrap();
            d.click_label("Push ↑1");
            d.run_until("the question", |app| {
                asking_push(app) || (!app.git_action_running() && app.local_jobs_pending == 0)
            });
            d.settle_until_still();
            eprintln!("unreachable, asked: {} / {}", asking_push(&d.app), status_text(&d.app));
            dump_texts(&d, "unreachable");
            if asking_push(&d.app) {
                d.click_label("Push Submodules First");
                d.run_until("the push's end", |app| {
                    !app.git_action_running() && app.local_jobs_pending == 0
                });
                d.settle_until_still();
            }
            eprintln!("unreachable: {} / dialog {:?}", status_text(&d.app), d.dialog_title());
            assert!(!p.parent_pushed());
            if d.app.prompt_modal.is_some() {
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            fs::rename(area.join("lib.git.away"), &lib_remote).unwrap();

            // Cancelled while the submodule's push waits on its remote.
            hook(&lib_remote, "pre-receive", "sleep 20; exit 0");
            d.click_label("Push ↑1");
            d.run_until("the question", asking_push);
            d.settle();
            d.click_label("Push Submodules First");
            d.run_until("the push running", |app| app.git_action_running());
            for _ in 0..50 {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(10));
            }
            d.settle();
            eprintln!("running, labels: {:?}", d.visible_labels().iter().filter(|l| l.contains("Cancel")).collect::<Vec<_>>());
            d.click_label("Cancel");
            d.run_until("the push's end", |app| {
                !app.git_action_running() && app.local_jobs_pending == 0
            });
            d.settle_until_still();
            eprintln!("cancelled: {} / dialog {:?}", status_text(&d.app), d.dialog_title());
            // Give a push that went on behind the cancel the time to finish.
            std::thread::sleep(Duration::from_secs(1));
            assert!(!p.parent_pushed(), "the parent pushed after a cancel");
            show();
        }
    );
}

/// The questions of the three discards with every note at once (a nested repository, a
/// submodule at another commit, one with work inside, long paths), in a small window: the window
/// stays on screen with its two buttons, and its texts don't overlap.
#[test]
fn e2e_flowa_discard_questions_with_every_note_fit_a_small_window() {
    run_isolated!(
        "e2e_flowa_discard_questions_with_every_note_fit_a_small_window",
        |area| {
            let f = sub_fixture(area);
            // A second submodule with work inside, a long-named nested repository.
            git(
                &f.parent,
                &[
                    "submodule",
                    "add",
                    "-q",
                    f.library.to_str().unwrap(),
                    "deps/second-library-with-a-rather-long-folder-name",
                ],
            );
            git(&f.parent, &["commit", "-qm", "second lib"]);
            fs::write(
                f.parent
                    .join("deps/second-library-with-a-rather-long-folder-name/lib.txt"),
                "work inside\n",
            )
            .unwrap();
            git(&f.parent.join("deps/lib"), &["checkout", "-q", &f.second]);
            let nested = f
                .parent
                .join("tools/a-nested-repository-with-a-very-long-name-indeed");
            init(&nested);
            fs::write(nested.join("n.txt"), "n\n").unwrap();
            git(&nested, &["add", "n.txt"]);
            git(&nested, &["commit", "-qm", "n"]);
            for i in 0..12 {
                fs::write(
                    f.parent.join(format!("some-untracked-file-number-{i:02}.txt")),
                    "x\n",
                )
                .unwrap();
            }
            let mut d = Driver::open(&f.parent);
            d.run_until("the submodules read", |app| {
                sub_state(app, "deps/lib").is_some_and(|s| s.is_moved())
                    && sub_state(app, "deps/second-library-with-a-rather-long-folder-name")
                        .is_some_and(|s| s.is_dirty())
            });
            d.settle_until_still();
            let mut problems = Vec::new();
            for size in [vec2(860.0, 600.0), vec2(800.0, 600.0) / ctrlgit_core::config::UI_ZOOM_BASE] {
                d.viewport = size;
                d.settle_until_still();
                let repo = d.app.repo_state.clone().unwrap();
                let unstaged = repo.working.unstaged.clone();
                let paths: Vec<String> = unstaged.iter().map(|f| f.path.clone()).collect();
                let actions = [
                    ("Discard Changes", DestructiveAction::DiscardFiles(paths)),
                    (
                        "Discard All Unstaged Changes",
                        DestructiveAction::DiscardUnstaged(unstaged),
                    ),
                    ("Discard All Changes", d.app.discard_all_action()),
                ];
                for (title, action) in actions {
                    let before = d.texts.clone();
                    d.app.request_destructive(action);
                    d.settle_until_still();
                    if d.dialog_title().as_deref() != Some(title) {
                        problems.push(format!("{size:?} {title}: opened {:?}", d.dialog_title()));
                        d.key(Key::Escape, Modifiers::NONE);
                        d.settle();
                        continue;
                    }
                    dump_texts(&d, title);
                    let (rect, _) = d.window(title).unwrap();
                    let screen = d.ctx.content_rect();
                    if !screen.contains_rect(rect.shrink(0.5)) {
                        problems.push(format!("{size:?} {title}: window {rect:?} past {screen:?}"));
                    }
                    for button in ["Cancel"] {
                        let inside = d
                            .widget_matches(button)
                            .iter()
                            .any(|w| rect.contains(w.center) && screen.contains(w.center));
                        if !inside {
                            problems.push(format!("{size:?} {title}: no visible {button}"));
                        }
                    }
                    let overlay = d.overlay_problems(&before);
                    if !overlay.is_empty() {
                        problems.push(format!("{size:?} {title}: {overlay:?}"));
                    }
                    d.key(Key::Escape, Modifiers::NONE);
                    d.settle();
                    assert!(d.app.prompt_modal.is_none());
                }
            }
            assert!(problems.is_empty(), "{problems:#?}");
            show();
        }
    );
}

/// The rows of the changes that are no file (a nested repository with no commit, a submodule
/// with work inside, an embedded repository at another commit): each one's menu in the tree and
/// in the path view, the harmless entries clicked, each one's panel; Open Repository of the one
/// with no commit opens it in a tab, and the way back.
#[test]
fn e2e_flowa_menus_and_panels_of_rows_that_are_no_file() {
    run_isolated!("e2e_flowa_menus_and_panels_of_rows_that_are_no_file", |area| {
        let f = sub_fixture(area);
        fs::write(f.parent.join("deps/lib/lib.txt"), "work inside\n").unwrap();
        let fresh = f.parent.join("fresh");
        init(&fresh);
        fs::write(fresh.join("todo.txt"), "todo\n").unwrap();
        let emb = f.parent.join("emb");
        init(&emb);
        fs::write(emb.join("e.txt"), "1\n").unwrap();
        git(&emb, &["add", "e.txt"]);
        git(&emb, &["commit", "-qm", "e1"]);
        git(&f.parent, &["add", "emb"]);
        git(&f.parent, &["commit", "-qm", "embed"]);
        fs::write(emb.join("e.txt"), "2\n").unwrap();
        git(&emb, &["commit", "-qam", "e2"]);

        let mut d = Driver::open(&f.parent);
        d.click_label("Changes");
        d.run_until("the rows", |app| {
            all_listed(app, &["fresh/", "deps/lib", "emb", "working.txt"])
        });
        d.settle_until_still();
        for view in ["Tree View", "Path View"] {
            if d.has(view) {
                d.click_label(view);
                d.settle_until_still();
            }
            for (row, path) in [("fresh", "fresh/"), ("lib", "deps/lib"), ("emb", "emb")] {
                let label = if view == "Path View" { path } else { row };
                let Some(pos) = d.text_center(label) else {
                    eprintln!("{view}: no row {label}: {:?}", d.visible_labels());
                    continue;
                };
                let before = d.texts.clone();
                d.click_with(pos, PointerButton::Secondary);
                d.settle_until_still();
                let entries: Vec<String> = d
                    .widgets
                    .iter()
                    .filter(|w| w.role == Role::Button && !before.iter().any(|b| b.text == w.label))
                    .map(|w| format!("{}{}", w.label, if w.disabled { " (off)" } else { "" }))
                    .collect();
                eprintln!("{view} {label} menu: {entries:?}");
                let overlay = d.overlay_problems(&before);
                assert!(overlay.is_empty(), "{view} {label}: {overlay:?}");
                if d.has("Copy Relative Path") {
                    d.click_label("Copy Relative Path");
                    d.settle();
                    eprintln!("  copied {:?}", d.copied);
                } else {
                    d.key(Key::Escape, Modifiers::NONE);
                    d.settle();
                }
                // Its panel.
                d.click(pos);
                d.run_until("its panel read", |app| app.reads_pending == 0);
                d.settle_until_still();
                let lines: Vec<String> = d
                    .texts
                    .iter()
                    .filter(|t| t.text.len() > 40 && t.center.x > 900.0)
                    .map(|t| t.text.clone())
                    .collect();
                eprintln!("{view} {label} panel: {lines:#?}");
                let problems = d.layout_problems();
                assert!(problems.is_empty(), "{view} {label}: {problems:?}");
            }
        }

        // Open Repository of the one with no commit, and back.
        d.click_label("fresh/");
        d.run_until("its panel read", |app| app.reads_pending == 0);
        d.settle();
        let open = format!("{} Open Repository", Codicon::Repo.glyph());
        let buttons = d.widget_matches(&open).len();
        eprintln!("open buttons: {buttons}");
        let pos = d.widget_matches(&open).last().map(|w| w.center).expect("Open Repository");
        d.click(pos);
        for _ in 0..100 {
            d.step(Vec::new());
            std::thread::sleep(Duration::from_millis(10));
        }
        d.settle_until_still();
        eprintln!(
            "after open: root {} state {:?} dialog {:?} status {}",
            d.app.repo_root,
            d.app.repo_state.as_ref().map(|r| (r.root.clone(), r.changes, r.branch.clone())),
            d.dialog_title(),
            status_text(&d.app)
        );
        dump_texts(&d, "fresh tab");
        let problems = d.layout_problems();
        assert!(problems.is_empty(), "{problems:?}");
        d.app.open_repository(f.parent.to_string_lossy().into_owned());
        d.run_until("back", |app| {
            app.repo_root == f.parent.to_string_lossy()
                && app.repo_state.as_ref().is_some_and(|r| r.root == app.repo_root)
        });
        d.settle_until_still();
        assert!(all_listed(&d.app, &["fresh/", "deps/lib", "emb", "working.txt"]));
        let _ = &f.second;
        show();
    });
}

/// The right-click menu of a gitlink row (an embedded repository at another commit, a submodule
/// at another commit with nothing inside): each entry clicked once on its row, what it did said
/// and checked on disk. Destructive entries only opened and cancelled.
#[test]
fn e2e_flowa_file_menu_entries_on_gitlink_rows() {
    run_isolated!("e2e_flowa_file_menu_entries_on_gitlink_rows", |area| {
        let f = sub_fixture(area);
        git(&f.parent.join("deps/lib"), &["checkout", "-q", &f.second]);
        let emb = f.parent.join("emb");
        init(&emb);
        fs::write(emb.join("e.txt"), "1\n").unwrap();
        git(&emb, &["add", "e.txt"]);
        git(&emb, &["commit", "-qm", "e1"]);
        git(&f.parent, &["add", "emb"]);
        git(&f.parent, &["commit", "-qm", "embed"]);
        fs::write(emb.join("e.txt"), "2\n").unwrap();
        git(&emb, &["commit", "-qam", "e2"]);
        let emb_head = head_hash(&emb);

        let mut d = Driver::open(&f.parent);
        d.click_label("Changes");
        d.run_until("the rows", |app| all_listed(app, &["deps/lib", "emb", "working.txt"]));
        d.settle_until_still();
        if d.has("Path View") {
            d.click_label("Path View");
            d.settle_until_still();
        }
        let harmless = [
            "Edit in CtrlGit",
            "Edit File (Ctrl+S saves)",
            "Quick Stash File",
            "Stash File...",
            "File History",
            "Toggle Git Blame",
            "Switch to Hex Diff",
            "Take File from Branch…",
            "Local Ignore (update-index)",
            "Show Full File",
        ];
        let mut offered: Vec<String> = Vec::new();
        let mut git_errors: Vec<String> = Vec::new();
        for path in ["emb", "deps/lib"] {
            let pos = d.text_center(path).expect("row");
            d.click(pos);
            d.run_until("its diff", |app| !app.diff_loading);
            d.settle_until_still();
            d.click_with(pos, PointerButton::Secondary);
            d.settle_until_still();
            let menu: Vec<String> = d
                .widgets
                .iter()
                .filter(|w| {
                    w.role == Role::Button
                        && (w.rect.left() - pos.x).abs() < 400.0
                        && w.center.y > pos.y - 5.0
                })
                .map(|w| w.label.clone())
                .collect();
            eprintln!("{path} right-click: {menu:?}");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            for entry in harmless {
                d.click(pos);
                d.run_until("its diff", |app| !app.diff_loading);
                d.settle();
                d.click_with(pos, PointerButton::Secondary);
                d.settle_until_still();
                if !d.has(entry) {
                    d.key(Key::Escape, Modifiers::NONE);
                    d.settle();
                    continue;
                }
                d.app.status_message = None;
                d.click_label(entry);
                offered.push(format!("{path}: {entry}"));
                for _ in 0..40 {
                    d.step(Vec::new());
                    std::thread::sleep(Duration::from_millis(10));
                }
                d.run_until("its jobs", jobs_and_their_refresh_done);
                d.settle_until_still();
                eprintln!(
                    "{path} / {entry}: status {:?}, dialog {:?}, editors {:?}, stash {:?}, emb {}, lib {}",
                    status_text(&d.app),
                    d.dialog_title(),
                    d.app.editors.keys().collect::<Vec<_>>(),
                    git_stdout(&f.parent, &["stash", "list"]).trim(),
                    head_hash(&emb) == emb_head,
                    head_hash(&f.parent.join("deps/lib")) == f.second,
                );
                if status_text(&d.app).contains("Git error") {
                    git_errors.push(format!("{path} / {entry}: {}", status_text(&d.app)));
                }
                let problems = d.layout_problems();
                if !problems.is_empty() {
                    eprintln!("  layout: {problems:?}");
                }
                for _ in 0..3 {
                    if d.app.prompt_modal.is_some() || d.dialog_title().is_some() {
                        d.key(Key::Escape, Modifiers::NONE);
                        d.settle();
                    }
                }
                if !git_stdout(&f.parent, &["stash", "list"]).trim().is_empty() {
                    eprintln!(
                        "  stash show: {}",
                        git_stdout(&f.parent, &["stash", "show", "--stat"])
                    );
                    eprintln!("  status: {}", git_stdout(&f.parent, &["status", "--porcelain"]));
                    git(&f.parent, &["stash", "pop", "-q"]);
                    refocus(&mut d);
                    d.settle();
                }
                // Back to the list.
                if !d.has(path) {
                    d.click_label("Changes");
                    d.settle_until_still();
                }
            }
        }
        show();
        assert!(
            git_errors.is_empty(),
            "file entries offered on gitlink rows ({offered:?}) end in git's error: {git_errors:#?}"
        );
    });
}

/// *Sync URL* from the submodule's menu with nothing to sync, on a submodule moved (its name
/// and path differ) whose `.gitmodules` URL changed, and on one never checked out; *Edit
/// Submodule* with wrong input (a branch git refuses, a path outside, `..`, a URL of spaces).
#[test]
fn e2e_flowa_sync_url_and_edit_submodule_wrong_input() {
    run_isolated!("e2e_flowa_sync_url_and_edit_submodule_wrong_input", |area| {
        let f = sub_fixture(area);
        let mut d = Driver::open(&f.parent);
        d.run_until("the submodule", |app| sub_state(app, "deps/lib").is_some());
        d.settle();
        let sync = "\u{E094} Sync URL (git submodule sync)";
        d.click_label("Submodule actions: deps/lib");
        d.settle();
        d.click_label(sync);
        d.run_until("the sync", jobs_and_their_refresh_done);
        d.settle();
        eprintln!("sync, nothing to: {}", status_text(&d.app));

        // Edit: wrong input, each said under the fields, Save off.
        d.click_label("Submodule actions: deps/lib");
        d.settle();
        d.click_label("\u{E3B4} Edit deps/lib\u{2026}");
        d.settle();
        for (field, text) in [
            ("Branch to follow (blank: the remote's default)", "a..b"),
            ("Path", "../outside"),
            ("Path", "/abs/lib"),
            ("Path", "deps/lib/../../x"),
            ("Path", "   "),
            ("Path", "README.md"),
        ] {
            d.click_label(field);
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text(text);
            d.settle();
            let problem: Vec<String> = d
                .texts
                .iter()
                .filter(|t| {
                    t.text.starts_with("The ")
                        || t.text.starts_with("Branch:")
                        || t.text.starts_with("Another")
                })
                .map(|t| t.text.clone())
                .collect();
            eprintln!(
                "{field} = {text:?}: save enabled {:?}, said {problem:?}",
                d.enabled("Save Changes")
            );
            d.assert_window_on_screen("Edit Submodule", &format!("with {text:?}"));
            if field == "Branch to follow (blank: the remote's default)" {
                d.key(Key::A, Modifiers::COMMAND);
                d.key(Key::Delete, Modifiers::NONE);
                d.settle();
            }
        }
        // README.md is a file: Save, and what it says.
        if d.enabled("Save Changes") == Some(true) {
            d.click_label("Save Changes");
            d.run_until("the save", jobs_and_their_refresh_done);
            d.settle();
            eprintln!("save onto README.md: {}", status_text(&d.app));
        }
        assert!(f.parent.join("deps/lib/lib.txt").is_file());
        assert_eq!(
            fs::read_to_string(f.parent.join("README.md")).unwrap(),
            "# parent\n"
        );
        if d.app.prompt_modal.is_some() {
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
        }

        // Moved, then `.gitmodules` given another URL: Sync URL.
        fs::create_dir_all(f.parent.join("moved")).unwrap();
        git(&f.parent, &["mv", "deps/lib", "moved/lib"]);
        git(&f.parent, &["commit", "-qm", "moved"]);
        let mirror = area.join("mirror.git");
        git(
            area,
            &["clone", "-q", "--bare", f.library.to_str().unwrap(), "mirror.git"],
        );
        git(
            &f.parent,
            &[
                "config",
                "-f",
                ".gitmodules",
                "submodule.deps/lib.url",
                mirror.to_str().unwrap(),
            ],
        );
        git(&f.parent, &["commit", "-qam", "mirror"]);
        refocus(&mut d);
        d.run_until("the drift", |app| {
            sub_state(app, "moved/lib").is_some_and(|s| s.url_drift.is_some())
        });
        d.settle();
        d.click_label("Submodule actions: moved/lib");
        d.settle();
        d.click_label(sync);
        d.run_until("the sync", jobs_and_their_refresh_done);
        d.settle();
        eprintln!("sync moved: {}", status_text(&d.app));
        assert_eq!(
            git_stdout(&f.parent, &["config", "submodule.deps/lib.url"]).trim(),
            mirror.to_str().unwrap()
        );
        assert_eq!(
            git_stdout(&f.parent.join("moved/lib"), &["remote", "get-url", "origin"]).trim(),
            mirror.to_str().unwrap()
        );
        assert!(sub_state(&d.app, "moved/lib").is_some_and(|s| s.url_drift.is_none()));
        let _ = (&f.first, &f.second);
        show();
    });
}

/// A submodule set to `ignore = dirty` at another commit with work inside (which the refresh
/// does not look at): the question of each discard, and what each does: the work inside stays,
/// and so does its commit, said.
#[test]
fn e2e_flowa_discards_keep_the_work_of_an_ignore_dirty_submodule() {
    run_isolated!(
        "e2e_flowa_discards_keep_the_work_of_an_ignore_dirty_submodule",
        |area| {
            let f = sub_fixture(area);
            git(
                &f.parent,
                &["config", "-f", ".gitmodules", "submodule.deps/lib.ignore", "dirty"],
            );
            git(&f.parent, &["commit", "-qam", "ignore dirty"]);
            let sub = f.parent.join("deps/lib");
            git(&sub, &["checkout", "-q", &f.second]);
            fs::write(sub.join("lib.txt"), "work inside\n").unwrap();
            fs::write(sub.join("mine.txt"), "untracked inside\n").unwrap();
            let mut d = Driver::open(&f.parent);
            d.click_label("Changes");
            d.run_until("deps/lib listed", |app| all_listed(app, &["deps/lib", "working.txt"]));
            d.settle_until_still();
            let kept = |step: &str| {
                assert_eq!(head_hash(&sub), f.second, "{step}: its commit");
                assert_eq!(
                    fs::read_to_string(sub.join("lib.txt")).unwrap(),
                    "work inside\n",
                    "{step}: its work"
                );
                assert!(sub.join("mine.txt").is_file(), "{step}: its untracked file");
            };
            // Discard of its row.
            d.click_label("Discard changes… deps/lib");
            d.run_until("its read", |app| app.reads_pending == 0);
            d.settle_until_still();
            eprintln!("row discard opened {:?}", d.dialog_title());
            dump_texts(&d, "row");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            kept("row");
            // Discard all unstaged.
            d.click_label("Discard");
            d.settle_until_still();
            dump_texts(&d, "unstaged");
            let promised = "Submodule 'deps/lib' goes back to the commit this repository records";
            let unstaged_promised = d.has_text_starting_with(promised);
            d.click_label("Discard unstaged changes");
            d.run_until("the discard", jobs_and_their_refresh_done);
            d.settle();
            eprintln!("unstaged: {}", status_text(&d.app));
            kept("Discard all unstaged");
            fs::write(f.parent.join("working.txt"), "again\n").unwrap();
            refocus(&mut d);
            d.run_until("working.txt", |app| all_listed(app, &["working.txt"]));
            // The graph's.
            let wip = d.text_center("// WIP").expect("WIP row");
            d.click_with(wip, PointerButton::Secondary);
            d.settle();
            d.click_label("\u{E4A6} Discard all changes...");
            d.settle_until_still();
            dump_texts(&d, "all");
            let all_promised = d.has_text_starting_with(promised);
            d.click_label("Discard all changes");
            d.run_until("the discard", jobs_and_their_refresh_done);
            d.settle();
            eprintln!("all: {}", status_text(&d.app));
            kept("Discard all");
            let _ = &f.library;
            show();
            assert!(
                !unstaged_promised && !all_promised,
                "the questions said it goes back (Discard all unstaged: {unstaged_promised}, \
                 Discard all: {all_promised}); it stayed, with its work"
            );
        }
    );
}

/// *Edit Submodule*'s Path: an absolute path is said to be refused (`problem`), but the leading
/// `/` is trimmed first, so `/abs/lib` saves as `abs/lib`; a path that is a file already is
/// offered and refused only by the job, after the dialog closed. The status of a move names the
/// new path twice ("Submodule 'x/lib': moved to 'x/lib'").
#[test]
fn e2e_flowa_edit_submodule_path_checks() {
    run_isolated!("e2e_flowa_edit_submodule_path_checks", |area| {
        let f = sub_fixture(area);
        let mut d = Driver::open(&f.parent);
        d.run_until("the submodule", |app| sub_state(app, "deps/lib").is_some());
        d.settle();
        let mut wrong = Vec::new();
        for typed in ["/abs/lib", "README.md"] {
            d.app.open_edit_submodule("deps/lib");
            d.settle();
            d.click_label("Path");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text(typed);
            d.settle();
            if d.enabled("Save Changes") == Some(true) {
                wrong.push(format!("{typed:?}: Save offered with nothing said"));
            }
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
        }
        // A move: what its status says.
        d.app.open_edit_submodule("deps/lib");
        d.settle();
        d.click_label("Path");
        d.key(Key::A, Modifiers::COMMAND);
        d.type_text("third/lib");
        d.settle();
        d.click_label("Save Changes");
        d.run_until("moved", |app| sub_state(app, "third/lib").is_some());
        d.run_until("its refresh", jobs_and_their_refresh_done);
        let status = status_text(&d.app);
        if !status.contains("'deps/lib'") {
            wrong.push(format!("the move's status does not name where it was: {status}"));
        }
        let _ = (&f.library, &f.first, &f.second);
        assert!(wrong.is_empty(), "{wrong:#?}");
    });
}

/// *Discard Changes* of a selection holding a nested repository and a submodule at another
/// commit: the question says the discard will be refused (the repository) and, below, that the
/// submodule goes back; confirmed, nothing is done, as the first says.
#[test]
fn e2e_flowa_a_refused_discard_promises_nothing_else() {
    run_isolated!("e2e_flowa_a_refused_discard_promises_nothing_else", |area| {
        let f = sub_fixture(area);
        git(&f.parent.join("deps/lib"), &["checkout", "-q", &f.second]);
        let nested = f.parent.join("nested");
        init(&nested);
        fs::write(nested.join("n.txt"), "n\n").unwrap();
        git(&nested, &["add", "n.txt"]);
        git(&nested, &["commit", "-qm", "n"]);
        let mut d = Driver::open(&f.parent);
        d.run_until("the rows", |app| {
            all_listed(app, &["deps/lib", "nested/", "working.txt"])
                && sub_state(app, "deps/lib").is_some_and(|s| s.is_moved())
        });
        d.settle();
        d.app.request_destructive(DestructiveAction::DiscardFiles(vec![
            "deps/lib".into(),
            "nested/".into(),
            "working.txt".into(),
        ]));
        d.settle_until_still();
        dump_texts(&d, "question");
        let refused = d.has_text_starting_with("'nested/' is a Git repository: CtrlGit does not delete repositories, so this discard will be refused.");
        let promised = d
            .texts
            .iter()
            .any(|t| t.text.contains("Submodule 'deps/lib' goes back"));
        d.click_label("Discard changes");
        d.run_until("the discard", jobs_and_their_refresh_done);
        d.settle();
        let status = status_text(&d.app);
        eprintln!("status: {status}");
        assert_eq!(head_hash(&f.parent.join("deps/lib")), f.second, "nothing done");
        assert!(f.parent.join("working.txt").is_file());
        let _ = &f.library;
        eprintln!("refused {refused} promised {promised}");
        show();
        assert!(
            !(refused && promised),
            "the question says both that the discard is refused and that the submodule goes back"
        );
    });
}
