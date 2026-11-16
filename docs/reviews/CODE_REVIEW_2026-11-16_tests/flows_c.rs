//! Review 2026-11-16, user flows (c): exploratory tests, removed after the review.

use super::*;
use crate::modals::PaletteCommand;

fn health(app: &CtrlGitApp) -> Option<&ctrlgit_core::ops::RepoHealth> {
    app.repo_health()
}

fn sparse_window_loaded(app: &CtrlGitApp) -> bool {
    app.large_repo
        .sparse_window
        .as_ref()
        .is_some_and(|window| matches!(window.loaded, Some(Ok(_))))
}

fn chosen(d: &Driver) -> Vec<String> {
    d.app
        .large_repo
        .sparse_window
        .as_ref()
        .map(|w| w.chosen.iter().cloned().collect())
        .unwrap_or_default()
}

fn sparse_list(repo: &Path) -> Vec<String> {
    git_stdout(repo, &["sparse-checkout", "list"])
        .lines()
        .map(str::to_string)
        .collect()
}

fn init_repo(repo: &Path) {
    fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "uploadpack.allowFilter", "true"]);
}

fn write_files(repo: &Path, files: &[&str]) {
    for path in files {
        let file = repo.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, format!("{path}\n")).unwrap();
    }
}

/// A tree with nested folders, spaces, unicode and 300 folders at the top.
fn big_tree_repo(area: &Path) -> PathBuf {
    let repo = area.join("repo");
    init_repo(&repo);
    write_files(
        &repo,
        &[
            "README.md",
            "app/src/bin/x.rs",
            "app/src/main.rs",
            "app/docs/guide.md",
            "lib/core.rs",
            "my folder/sub dir/f.txt",
            "my folder/top.txt",
            "deep/a/b/c/d/f.txt",
        ],
    );
    for i in 0..300 {
        let file = repo.join(format!("zz{i:03}/f.txt"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "x\n").unwrap();
    }
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    fs::write(repo.join("notes.txt"), "untracked\n").unwrap();
    canonical_path(&repo).unwrap()
}

fn open_sparse(d: &mut Driver) {
    d.app
        .execute_palette_command(PaletteCommand::ChooseSparseFolders);
    d.run_until("the folders of HEAD", sparse_window_loaded);
    d.settle_until_still();
}

/// Clears the filter and types `text` in it, as the user does.
fn filter(d: &mut Driver, text: &str) {
    d.click_label("Filter folders");
    d.key(Key::A, Modifiers::CTRL | Modifiers::COMMAND);
    d.key(Key::Backspace, Modifiers::NONE);
    if !text.is_empty() {
        d.type_text(text);
    }
    d.settle_until_still();
    let now = d.app.large_repo.sparse_window.as_ref().map(|w| w.filter.clone());
    assert_eq!(now.as_deref(), Some(text), "the filter typed");
}

fn window_whole(d: &Driver, title: &str) {
    let (rect, widgets) = d
        .window(title)
        .unwrap_or_else(|| panic!("no `{title}`: {:?}", d.visible_labels()));
    assert!(
        rect.height() > 150.0 && widgets.len() > 3,
        "`{title}` folded: {rect:?} {} widgets {:?}",
        widgets.len(),
        d.visible_labels()
    );
}

/// Scrolls the Settings page down until `label` is in the window.
fn scroll_to(d: &mut Driver, label: &str) {
    let over = pos2(900.0, 520.0);
    d.step(vec![Event::PointerMoved(over)]);
    for _ in 0..60 {
        if d.widget_matches(label).iter().any(|w| w.center.y < d.viewport.y - 40.0) {
            d.settle();
            return;
        }
        d.step(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -120.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]);
    }
    d.settle();
}

fn wait_jobs(d: &mut Driver) {
    d.run_until("the jobs and the health", |app| {
        app.local_jobs_pending == 0 && health(app).is_some()
    });
    d.settle_until_still();
}

#[test]
fn flows_c_sparse_window_nested_spaces_many() {
    run_isolated!("flows_c_sparse_window_nested_spaces_many", |area| {
        let repo = big_tree_repo(area);
        let mut d = Driver::open(&repo);
        d.run_until("health", |app| health(app).is_some());
        open_sparse(&mut d);
        window_whole(&d, "Sparse Checkout");
        let used = d.exercise_window("Sparse Checkout", &[]);
        assert!(used > 5, "only {used} controls");
        assert!(
            chosen(&d).is_empty(),
            "exercise leaves nothing: {:?}",
            chosen(&d)
        );

        filter(&mut d, "src");
        window_whole(&d, "Sparse Checkout");
        d.click_label("app/src");
        assert_eq!(chosen(&d), ["app/src"]);
        filter(&mut d, "sub dir");
        d.click_label("my folder/sub dir");
        filter(&mut d, "my folder");
        d.click_label("my folder");
        assert_eq!(
            chosen(&d),
            ["app/src", "my folder"],
            "the parent takes the child"
        );
        assert_eq!(d.toggled("my folder/sub dir"), Some(true), "held by parent");
        filter(&mut d, "zz1");
        d.click_label("zz100");
        d.click_label("zz101");
        filter(&mut d, "");
        window_whole(&d, "Sparse Checkout");
        assert!(d.has("4 folders chosen"), "{:?}", d.visible_labels());
        d.click_label("Turn On with These Folders");
        wait_jobs(&mut d);
        assert_eq!(
            sparse_list(&repo),
            ["app/src", "my folder", "zz100", "zz101"]
        );
        assert!(repo.join("app/src/bin/x.rs").is_file());
        assert!(repo.join("my folder/sub dir/f.txt").is_file());
        assert!(!repo.join("lib").exists() && !repo.join("zz102").exists());
        assert!(!repo.join("app/docs").exists());

        // Reopen: what git has is ticked.
        open_sparse(&mut d);
        window_whole(&d, "Sparse Checkout");
        assert!(
            d.has("Sparse checkout is on: 4 folders checked out."),
            "{:?}",
            d.visible_labels()
        );
        assert_eq!(chosen(&d), ["app/src", "my folder", "zz100", "zz101"]);
        filter(&mut d, "zz100");
        assert_eq!(d.toggled("zz100"), Some(true), "{:?}", d.visible_labels());

        // Untick and Cancel: nothing changes.
        filter(&mut d, "zz101");
        d.click_label("zz101");
        assert_eq!(chosen(&d), ["app/src", "my folder", "zz100"]);
        d.click_label("Cancel");
        d.settle();
        assert!(d.app.large_repo.sparse_window.is_none());
        assert_eq!(sparse_list(&repo).len(), 4);
        open_sparse(&mut d);
        assert_eq!(chosen(&d).len(), 4, "reopened from git");

        // Untick the parent with a space, Apply.
        filter(&mut d, "my folder");
        d.click_label("my folder");
        d.click_label("Apply");
        wait_jobs(&mut d);
        assert_eq!(sparse_list(&repo), ["app/src", "zz100", "zz101"]);
        assert!(!repo.join("my folder").exists());

        // Untick everything: only the top.
        open_sparse(&mut d);
        filter(&mut d, "zz10");
        d.click_label("zz100");
        d.click_label("zz101");
        filter(&mut d, "src");
        d.click_label("app/src");
        filter(&mut d, "");
        assert!(d.has("No folder chosen: only the files at the top"));
        d.click_label("Apply");
        wait_jobs(&mut d);
        assert!(sparse_list(&repo).is_empty());
        assert!(!repo.join("app").exists());
        assert!(health(&d.app).unwrap().sparse);

        // Turn Off.
        open_sparse(&mut d);
        assert!(
            d.has("Sparse checkout is on: only the files at the top of the repository."),
            "{:?}",
            d.visible_labels()
        );
        d.click_label("Turn Off Sparse Checkout");
        wait_jobs(&mut d);
        assert!(!health(&d.app).unwrap().sparse);
        assert_eq!(
            git_stdout(&repo, &["config", "core.sparseCheckout"]).trim(),
            "false"
        );
        assert!(repo.join("zz299/f.txt").is_file() && repo.join("lib/core.rs").is_file());
        assert!(git_stdout(&repo, &["status", "--porcelain"]).trim() == "?? notes.txt");
        open_sparse(&mut d);
        assert!(d.has("Sparse checkout is off: every file is in the working tree. Choosing folders turns it on and removes the others from the working tree (not from the history)."));
        d.key(Key::Escape, Modifiers::NONE);
        assert!(d.app.large_repo.sparse_window.is_none());
    });
}

/// Folder names that git quotes or unquotes: a backslash (Linux, macOS) and a leading `"`.
#[cfg(not(windows))]
#[test]
fn flows_c_sparse_backslash_and_quote_folders() {
    run_isolated!("flows_c_sparse_backslash_and_quote_folders", |area| {
        let repo = area.join("repo");
        init_repo(&repo);
        write_files(
            &repo,
            &[
                "README.md",
                "back\\slash/f.txt",
                "\"q\"/f.txt",
                "plain/f.txt",
            ],
        );
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "base"]);
        fs::write(repo.join("notes.txt"), "x\n").unwrap();
        let repo = canonical_path(&repo).unwrap();
        let mut d = Driver::open(&repo);
        d.run_until("health", |app| health(app).is_some());
        open_sparse(&mut d);
        d.click_label("back\\slash");
        d.click_label("Turn On with These Folders");
        wait_jobs(&mut d);
        let list = sparse_list(&repo);
        assert!(
            repo.join("back\\slash/f.txt").is_file(),
            "the folder ticked is not checked out; sparse-checkout list: {list:?}; files: {:?}",
            fs::read_dir(&repo)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect::<Vec<_>>()
        );
    });
}

#[cfg(not(windows))]
#[test]
fn flows_c_sparse_quoted_folder() {
    run_isolated!("flows_c_sparse_quoted_folder", |area| {
        let repo = area.join("repo");
        init_repo(&repo);
        write_files(&repo, &["README.md", "\"q\"/f.txt", "plain/f.txt"]);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "base"]);
        fs::write(repo.join("notes.txt"), "x\n").unwrap();
        let repo = canonical_path(&repo).unwrap();
        let mut d = Driver::open(&repo);
        d.run_until("health", |app| health(app).is_some());
        open_sparse(&mut d);
        d.click_label("\"q\"");
        d.click_label("Turn On with These Folders");
        wait_jobs(&mut d);
        let list = sparse_list(&repo);
        assert!(
            repo.join("\"q\"/f.txt").is_file(),
            "the folder ticked is not checked out; sparse-checkout list: {list:?}"
        );
    });
}

/// A non-cone sparse checkout made by hand, then turned on with no folder.
#[test]
fn flows_c_sparse_non_cone_by_hand_and_no_folder() {
    run_isolated!("flows_c_sparse_non_cone_by_hand_and_no_folder", |area| {
        let repo = big_tree_repo(area);
        git(
            &repo,
            &["sparse-checkout", "set", "--no-cone", "/*.md", "/lib/"],
        );
        assert!(repo.join("lib/core.rs").is_file() && !repo.join("app").exists());
        let mut d = Driver::open(&repo);
        d.run_until("health", |app| health(app).is_some_and(|h| h.sparse));
        open_sparse(&mut d);
        window_whole(&d, "Sparse Checkout");
        assert!(
            d.visible_labels()
                .iter()
                .any(|l| l.starts_with("This working tree uses patterns rather than folders")),
            "{:?}",
            d.visible_labels()
        );
        assert!(chosen(&d).is_empty());
        assert!(d.has("Switch to Cone Mode and Apply"));
        // Cancel keeps the patterns.
        d.click_label("Cancel");
        assert_eq!(sparse_list(&repo), ["/*.md", "/lib/"]);
        open_sparse(&mut d);
        d.click_label("lib");
        d.click_label("Switch to Cone Mode and Apply");
        wait_jobs(&mut d);
        assert_eq!(sparse_list(&repo), ["lib"]);
        assert_eq!(
            git_stdout(&repo, &["config", "core.sparseCheckoutCone"]).trim(),
            "true"
        );

        // Off, then on with no folder at all.
        open_sparse(&mut d);
        d.click_label("Turn Off Sparse Checkout");
        wait_jobs(&mut d);
        assert!(repo.join("app/src/main.rs").is_file());
        // A change in a folder that will leave the working tree.
        fs::write(repo.join("lib/core.rs"), "changed\n").unwrap();
        open_sparse(&mut d);
        assert!(d.has("No folder chosen: only the files at the top"));
        d.click_label("Turn On with These Folders");
        wait_jobs(&mut d);
        eprintln!("status after no-folder: {}", status_text(&d.app));
        let left_out_warning = status_text(&d.app).contains("lib/core.rs");
        assert!(sparse_list(&repo).is_empty());
        assert!(!repo.join("app").exists() && repo.join("README.md").is_file());
        assert_eq!(
            fs::read_to_string(repo.join("lib/core.rs")).unwrap(),
            "changed\n",
            "the change stays"
        );
        assert!(health(&d.app).unwrap().sparse);
        open_sparse(&mut d);
        assert!(
            d.has("Sparse checkout is on: only the files at the top of the repository."),
            "{:?}",
            d.visible_labels()
        );
        d.key(Key::Escape, Modifiers::NONE);

        // The Files tab says it is sparse and lists what is on disk.
        d.app.sidebar_state.tab = crate::sidebar::SidebarTab::Explorer;
        d.run_until("the files list", |app| app.sidebar_state.files_loaded);
        eprintln!("files: {:?}", d.app.sidebar_state.repo_files);
        assert!(d.has("Sparse checkout: some folders only"));
        assert!(
            left_out_warning,
            "git left lib/core.rs (changed) in the working tree and warned; the app said only: {}",
            "Sparse checkout: only the files at the top"
        );
    });
}

fn file_url(path: &Path) -> String {
    format!(
        "file:///{}",
        path.to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches("//?/")
            .trim_start_matches('/')
    )
}

/// A bare origin with 5 commits on main and a `feature` branch, and a working clone.
fn origin_with_history(area: &Path) -> (PathBuf, PathBuf) {
    let work = area.join("work");
    init_repo(&work);
    write_files(&work, &["README.md", "app/src/main.rs", "lib/core.rs"]);
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-qm", "c1"]);
    for i in 2..=5 {
        fs::write(work.join("lib/core.rs"), format!("v{i}\n")).unwrap();
        git(&work, &["commit", "-qam", &format!("c{i}")]);
    }
    git(&work, &["branch", "feature"]);
    git(&work, &["checkout", "-q", "feature"]);
    fs::write(work.join("app/feature.txt"), "f\n").unwrap();
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-qm", "feature"]);
    git(&work, &["checkout", "-q", "main"]);
    let origin = area.join("origin.git");
    git(
        area,
        &[
            "clone",
            "-q",
            "--bare",
            work.to_str().unwrap(),
            origin.to_str().unwrap(),
        ],
    );
    git(&origin, &["config", "uploadpack.allowFilter", "true"]);
    git(
        &origin,
        &["config", "uploadpack.allowAnySHA1InWant", "true"],
    );
    fs::write(work.join("notes.txt"), "x\n").unwrap();
    (
        canonical_path(&origin).unwrap(),
        canonical_path(&work).unwrap(),
    )
}

#[derive(Debug, Clone, Copy)]
struct Combo {
    name: &'static str,
    url_is_path: bool,
    filter: &'static str,
    sparse: bool,
    shallow: Option<u32>,
    single: bool,
}

fn clone_with(d: &mut Driver, origin: &Path, parent: &Path, c: Combo) -> PathBuf {
    d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
    assert!(d.app.clone_repo_modal.is_open);
    d.settle_until_still();
    window_whole(d, "Repository Management");
    d.app.clone_repo_modal.url_input = if c.url_is_path {
        origin.to_string_lossy().to_string()
    } else {
        file_url(origin)
    };
    d.app.clone_repo_modal.parent_dir_input = parent.to_string_lossy().to_string();
    d.app.clone_repo_modal.folder_name_input = c.name.to_string();
    d.settle();
    d.click_label(c.filter);
    let sparse_box =
        "Sparse checkout: only the files at the top, then choose the folders (--sparse)";
    if d.toggled(sparse_box) != Some(c.sparse) {
        d.click_label(sparse_box);
    }
    let shallow_box = "Shallow: only the last";
    if d.toggled(shallow_box) != Some(c.shallow.is_some()) {
        d.click_label(shallow_box);
    }
    if let Some(depth) = c.shallow {
        d.app.clone_repo_modal.depth = depth;
        let single_box = "One branch (--single-branch)";
        if d.toggled(single_box) != Some(c.single) {
            d.click_label(single_box);
        }
    }
    d.settle_until_still();
    window_whole(d, "Repository Management");
    let options = d.app.clone_repo_modal.clone_options();
    eprintln!("{c:?} -> {:?}", options.args());
    d.click_label("\u{E20C} Clone");
    let name = c.name;
    d.run_until("the clone open", |app| {
        app.repo_root.ends_with(name) && app.repo_state.is_some()
    });
    let cloned = canonical_path(&parent.join(c.name)).unwrap();
    if c.sparse {
        d.run_until("the sparse window of the new clone", sparse_window_loaded);
        d.settle_until_still();
        window_whole(d, "Sparse Checkout");
        d.key(Key::Escape, Modifiers::NONE);
    }
    d.run_until("health of the clone", |app| health(app).is_some());
    cloned
}

#[test]
fn flows_c_clone_option_combinations() {
    run_isolated!("flows_c_clone_option_combinations", |area| {
        let (origin, work) = origin_with_history(area);
        let clones = area.join("clones");
        fs::create_dir_all(&clones).unwrap();
        let mut d = Driver::open(&work);
        d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
        d.settle_until_still();
        let used = d.exercise_window("Repository Management", &[]);
        eprintln!("exercised {used} controls of Repository Management");
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();

        let combos = [
            Combo {
                name: "full",
                url_is_path: false,
                filter: "Everything",
                sparse: false,
                shallow: None,
                single: false,
            },
            Combo {
                name: "blob_sparse",
                url_is_path: false,
                filter: "Without file contents",
                sparse: true,
                shallow: None,
                single: false,
            },
            Combo {
                name: "tree_shallow",
                url_is_path: false,
                filter: "Commits only",
                sparse: false,
                shallow: Some(2),
                single: true,
            },
            Combo {
                name: "all_branches_shallow_sparse",
                url_is_path: false,
                filter: "Everything",
                sparse: true,
                shallow: Some(2),
                single: false,
            },
            Combo {
                name: "blob_shallow1_sparse",
                url_is_path: false,
                filter: "Without file contents",
                sparse: true,
                shallow: Some(1),
                single: true,
            },
            Combo {
                name: "path_sparse",
                url_is_path: true,
                filter: "Everything",
                sparse: true,
                shallow: None,
                single: false,
            },
        ];
        let mut problems = Vec::new();
        for c in combos {
            let cloned = clone_with(&mut d, &origin, &clones, c);
            let opt = |key: &str| {
                let out = Command::new("git")
                    .arg("-C")
                    .arg(&cloned)
                    .args(["config", "--get-all", key])
                    .output()
                    .unwrap();
                String::from_utf8_lossy(&out.stdout).to_string()
            };
            let h = health(&d.app).unwrap().clone();
            let shallow = git_stdout(&cloned, &["rev-parse", "--is-shallow-repository"]);
            let count = git_stdout(&cloned, &["rev-list", "--count", "HEAD"]);
            let remotes = git_stdout(&cloned, &["branch", "-r"]);
            let filter = opt("remote.origin.partialclonefilter");
            let sparse_cfg = opt("core.sparseCheckout");
            eprintln!(
                "{}: shallow={} count={} remotes={:?} filter={:?} sparse={:?} health={:?}",
                c.name,
                shallow.trim(),
                count.trim(),
                remotes,
                filter.trim(),
                sparse_cfg.trim(),
                (h.sparse, h.shallow, h.partial)
            );
            let mut check = |ok: bool, what: String| {
                if !ok {
                    problems.push(format!("{}: {what}", c.name));
                }
            };
            check(h.sparse == c.sparse, format!("health.sparse {}", h.sparse));
            check(
                h.shallow == (shallow.trim() == "true"),
                format!("health.shallow {} vs git {}", h.shallow, shallow.trim()),
            );
            if !c.url_is_path {
                check(
                    (shallow.trim() == "true") == c.shallow.is_some(),
                    format!("shallow {}", shallow.trim()),
                );
                if let Some(depth) = c.shallow {
                    check(
                        count.trim() == depth.to_string(),
                        format!("count {}", count.trim()),
                    );
                    check(
                        remotes.contains("origin/feature") != c.single,
                        format!("remotes {remotes:?}"),
                    );
                }
                let want = match c.filter {
                    "Without file contents" => "blob:none",
                    "Commits only" => "tree:0",
                    _ => "",
                };
                check(filter.trim() == want, format!("filter {:?}", filter.trim()));
                check(
                    h.partial == !want.is_empty(),
                    format!("health.partial {}", h.partial),
                );
            }
            if c.sparse {
                check(
                    sparse_list(&cloned).is_empty(),
                    format!("list {:?}", sparse_list(&cloned)),
                );
                check(!cloned.join("app").exists(), "app checked out".into());
                check(cloned.join("README.md").is_file(), "no README".into());
            } else {
                check(
                    cloned.join("app/src/main.rs").is_file(),
                    "app missing".into(),
                );
            }
            check(
                git_stdout(&cloned, &["status", "--porcelain"])
                    .trim()
                    .is_empty(),
                format!(
                    "status {:?}",
                    git_stdout(&cloned, &["status", "--porcelain"])
                ),
            );
        }
        // What the form keeps for the next clone.
        d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
        d.settle();
        let next = d.app.clone_repo_modal.clone_options();
        if next.sparse || next.depth.is_some() || next.filter != ctrlgit_core::ops::CloneFilter::Everything {
            problems.push(format!("the next clone starts with the last one's options: {next:?}"));
        }
        eprintln!(
            "next clone starts with: {:?}",
            d.app.clone_repo_modal.clone_options()
        );
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// A sparse clone into a folder reached through a symbolic link: the window opens on it.
#[cfg(unix)]
#[test]
fn flows_c_sparse_clone_through_a_symlink_opens_the_window() {
    run_isolated!(
        "flows_c_sparse_clone_through_a_symlink_opens_the_window",
        |area| {
            let (origin, work) = origin_with_history(area);
            let real = area.join("real");
            fs::create_dir_all(&real).unwrap();
            let link = area.join("link");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            let mut d = Driver::open(&work);
            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            d.app.clone_repo_modal.url_input = file_url(&origin);
            d.app.clone_repo_modal.parent_dir_input = link.to_string_lossy().to_string();
            d.app.clone_repo_modal.folder_name_input = "viaLink".to_string();
            d.settle();
            d.click_label(
                "Sparse checkout: only the files at the top, then choose the folders (--sparse)",
            );
            d.click_label("\u{E20C} Clone");
            d.run_until("the clone open", |app| {
                app.repo_root.ends_with("viaLink") && app.repo_state.is_some()
            });
            d.run_until("health", |app| health(app).is_some());
            for _ in 0..30 {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(
                d.app.large_repo.sparse_window.is_some(),
                "no Sparse Checkout window: repo_root {} pending {:?}",
                d.app.repo_root,
                d.app.large_repo.sparse_after_clone
            );
        }
    );
}

fn shallow_clone(area: &Path, origin: &Path, depth: &str) -> PathBuf {
    let dir = area.join("shallow");
    git(
        area,
        &[
            "clone",
            "-q",
            "--depth",
            depth,
            &file_url(origin),
            dir.to_str().unwrap(),
        ],
    );
    git(&dir, &["config", "user.name", "x"]);
    git(&dir, &["config", "user.email", "x@example.invalid"]);
    fs::write(dir.join("notes.txt"), "x\n").unwrap();
    canonical_path(&dir).unwrap()
}

fn fake_scheduler() {
    // `git maintenance start` writes systemd units into the test's home and runs `true`.
    unsafe {
        std::env::set_var("GIT_TEST_MAINT_SCHEDULER", "systemctl:true,crontab:true");
    }
}

/// Speed Up on a shallow clone, then Fetch Full History from Settings.
#[test]
fn flows_c_speed_up_and_full_history_on_a_shallow_clone() {
    run_isolated!(
        "flows_c_speed_up_and_full_history_on_a_shallow_clone",
        |area| {
            fake_scheduler();
            let (origin, _) = origin_with_history(area);
            let repo = shallow_clone(area, &origin, "1");
            ctrlgit_core::ops::set_large_repository_thresholds(1, u64::MAX);
            let mut d = Driver::open(&repo);
            d.run_until("health", |app| health(app).is_some());
            d.settle_until_still();
            let note = "This repository is large: Git can be faster here";
            assert!(d.has(note), "{:?}", d.visible_labels());
            eprintln!("suggestions: {:?}", health(&d.app).unwrap().suggestions());
            d.click_label("Speed Up");
            wait_jobs(&mut d);
            eprintln!("status: {}", status_text(&d.app));
            eprintln!("health: {:?}", health(&d.app));
            eprintln!(
                "local config:\n{}",
                git_stdout(&repo, &["config", "--local", "--list"])
            );
            eprintln!(
                "global maintenance.repo: {}",
                git_stdout(
                    &repo,
                    &["config", "--global", "--get-all", "maintenance.repo"]
                )
            );

            // Settings: Fetch Full History.
            d.app
                .execute_palette_command(PaletteCommand::OpenLargeRepoSettings);
            d.settle_until_still();
            assert!(d.app.settings_state.repo_health.as_ref().is_some_and(|h| h.shallow && h.root == d.app.repo_root));
            scroll_to(&mut d, "Fetch Full History");
            assert!(d.has("A shallow clone: the history stops at some commits"), "{:?}", d.visible_labels());
            d.click_label("Fetch Full History");
            d.run_until("the whole history", |app| {
                health(app).is_some_and(|h| !h.shallow) && app.local_jobs_pending == 0
            });
            d.settle_until_still();
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "--is-shallow-repository"]).trim(),
                "false"
            );
            assert_eq!(
                git_stdout(&repo, &["rev-list", "--count", "HEAD"]).trim(),
                "5"
            );
            assert!(
                d.app.settings_state.repo_health.as_ref().is_some_and(|h| !h.shallow),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("Fetch Full History"));
            assert!(
                PaletteCommand::FetchFullHistory
                    .unavailable(&d.app.palette_context())
                    .is_some()
            );
        }
    );
}

/// Settings → Large Repositories: maintenance on and off, the untracked cache on and off in
/// each scope, the file system monitor; what remains in the configuration.
#[test]
fn flows_c_settings_maintenance_and_caches_on_and_off() {
    run_isolated!(
        "flows_c_settings_maintenance_and_caches_on_and_off",
        |area| {
            fake_scheduler();
            let repo = big_tree_repo(area);
            let before = git_stdout(&repo, &["config", "--local", "--list"]);
            let mut d = Driver::open(&repo);
            d.run_until("health", |app| health(app).is_some());
            d.app
                .execute_palette_command(PaletteCommand::OpenLargeRepoSettings);
            d.settle_until_still();
            for shown in [
                "Not registered for this repository",
                "Start for This Repository",
                "core.untrackedCache not set: off",
                "Git's builtin file system monitor runs on Windows and macOS only",
            ] {
                assert!(d.has(shown), "{shown}: {:?}", d.visible_labels());
            }
            d.click_label("Start for This Repository");
            d.run_until("maintenance on", |app| {
                app.local_jobs_pending == 0 && health(app).is_some_and(|h| h.maintenance)
            });
            d.settle_until_still();
            eprintln!("status: {}", status_text(&d.app));
            assert!(d.has("Runs on this repository"), "{:?}", d.visible_labels());
            assert_eq!(
                git_stdout(
                    &repo,
                    &["config", "--global", "--get-all", "maintenance.repo"]
                )
                .trim(),
                repo.to_string_lossy()
            );
            assert!(
                PaletteCommand::StartMaintenance
                    .unavailable(&d.app.palette_context())
                    .is_some()
            );
            d.click_label("Stop for This Repository");
            d.run_until("maintenance off", |app| {
                app.local_jobs_pending == 0 && health(app).is_some_and(|h| !h.maintenance)
            });
            d.settle_until_still();
            assert!(d.has("Not registered for this repository"));
            let global = git_stdout(&repo, &["config", "--global", "--list"]);
            eprintln!("global after stop:\n{global}");
            assert!(!global.contains("maintenance.repo"));
            let after = git_stdout(&repo, &["config", "--local", "--list"]);
            eprintln!("local before:\n{before}\nlocal after stop:\n{after}");

            // Untracked cache: on here, off here, on globally.
            d.click_label("Turn On for This Repository");
            d.run_until("untracked cache on", |app| {
                app.local_jobs_pending == 0 && health(app).is_some_and(|h| h.untracked_cache_on())
            });
            d.settle_until_still();
            assert!(
                d.has("core.untrackedCache set to true"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Turn Off for This Repository");
            d.run_until("untracked cache off", |app| {
                app.local_jobs_pending == 0 && health(app).is_some_and(|h| !h.untracked_cache_on())
            });
            d.settle_until_still();
            assert_eq!(
                git_stdout(&repo, &["config", "--local", "core.untrackedCache"]).trim(),
                "false"
            );
            d.click_label("Turn On Globally (--global)");
            d.run_until("job", |app| app.local_jobs_pending == 0);
            wait_jobs(&mut d);
            assert_eq!(
                git_stdout(&repo, &["config", "--global", "core.untrackedCache"]).trim(),
                "true"
            );
            eprintln!(
                "after Turn On Globally: health on={} status={} visible={:?}",
                health(&d.app).unwrap().untracked_cache_on(),
                status_text(&d.app),
                d.visible_labels()
                    .iter()
                    .filter(|l| l.contains("untrackedCache"))
                    .collect::<Vec<_>>()
            );
            assert!(
                health(&d.app).unwrap().untracked_cache_on(),
                "Turn On Globally clicked but this repository stays off (local false wins); status: {}",
                status_text(&d.app)
            );
        }
    );
}

/// The file system monitor from the palette with the health read (Linux: unavailable).
#[test]
fn flows_c_fsmonitor_palette_and_tab_switch() {
    run_isolated!("flows_c_fsmonitor_palette_and_tab_switch", |area| {
        let repo = big_tree_repo(area);
        let mut d = Driver::open(&repo);
        d.run_until("health", |app| health(app).is_some());
        let why = PaletteCommand::EnableFsMonitor.unavailable(&d.app.palette_context());
        eprintln!("EnableFsMonitor unavailable: {why:?}");
        if cfg!(target_os = "linux") {
            assert!(why.is_some());
        }

        // A second repository; the Sparse window open in the first, then Ctrl+Tab.
        let other = area.join("other");
        init_repo(&other);
        write_files(&other, &["o/x.txt", "p/y.txt"]);
        git(&other, &["add", "-A"]);
        git(&other, &["commit", "-qm", "o"]);
        git(&other, &["sparse-checkout", "set", "o"]);
        fs::write(other.join("n.txt"), "x\n").unwrap();
        let other = canonical_path(&other).unwrap();
        d.app
            .open_repository_now(other.to_string_lossy().to_string());
        d.run_until("other open", |app| {
            app.repo_root == other.to_string_lossy() && health(app).is_some()
        });
        assert!(health(&d.app).unwrap().sparse);
        d.app.prev_repo_tab();
        d.run_until("first again", |app| {
            app.repo_root == repo.to_string_lossy() && health(app).is_some()
        });
        assert!(!health(&d.app).unwrap().sparse);
        open_sparse(&mut d);
        d.click_label("lib");
        d.key(Key::Tab, Modifiers::CTRL);
        d.settle_until_still();
        eprintln!(
            "after Ctrl+Tab: root={} window={}",
            d.app.repo_root,
            d.app.large_repo.sparse_window.is_some()
        );
        if d.app.repo_root == other.to_string_lossy() {
            assert!(
                d.app.large_repo.sparse_window.is_none(),
                "window of the first repo over the second"
            );
            assert!(d.window("Sparse Checkout").is_none());
            d.run_until("other health", |app| health(app).is_some());
            assert!(health(&d.app).unwrap().sparse);
            // Settings shows the second one.
            d.app
                .execute_palette_command(PaletteCommand::OpenLargeRepoSettings);
            d.settle_until_still();
            assert!(d.app.settings_state.repo_health.as_ref().is_some_and(|h| h.sparse && h.root == d.app.repo_root), "settings health {:?}", d.app.settings_state.repo_health);
            d.app.prev_repo_tab();
            d.run_until("first again", |app| {
                app.repo_root == repo.to_string_lossy() && health(app).is_some()
            });
            d.settle_until_still();
            assert!(
                d.app.settings_state.repo_health.as_ref().is_some_and(|h| !h.sparse && h.root == d.app.repo_root),
                "{:?}",
                d.visible_labels()
            );
        } else {
            assert!(d.app.large_repo.sparse_window.is_some());
        }
        // Choose Folders… from Settings opens on the repository shown.
        d.app
            .execute_palette_command(PaletteCommand::OpenLargeRepoSettings);
        d.settle_until_still();
        scroll_to(&mut d, "Choose Folders…");
        d.click_label("Choose Folders…");
        d.run_until("window", sparse_window_loaded);
        d.settle_until_still();
        window_whole(&d, "Sparse Checkout");
        assert_eq!(
            d.app.large_repo.sparse_window.as_ref().unwrap().root,
            d.app.repo_root
        );
    });
}

/// Small windows: the Sparse Checkout window and the clone options keep their buttons.
#[test]
fn flows_c_small_windows() {
    run_isolated!("flows_c_small_windows", |area| {
        let repo = big_tree_repo(area);
        let mut d = Driver::open(&repo);
        d.run_until("health", |app| health(app).is_some());
        let mut problems = Vec::new();
        for size in [
            vec2(1024.0, 640.0),
            vec2(800.0, 500.0),
            
            
        ] {
            d.viewport = size;
            d.settle_until_still();
            let before: Vec<TextHit> = d.texts.clone();
            open_sparse(&mut d);
            let (rect, _) = d.window("Sparse Checkout").expect("window");
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            for label in [
                "Turn On with These Folders",
                "Cancel",
                "Filter folders",
                "app",
                "lib",
            ] {
                let w = d.widget_matches(label);
                let inside = w
                    .iter()
                    .any(|w| rect.contains(w.center) && screen.contains(w.center));
                if !inside {
                    problems.push(format!(
                        "{size:?}: `{label}` not in the Sparse Checkout window {rect:?}"
                    ));
                }
            }
            if !screen.contains_rect(rect) {
                problems.push(format!(
                    "{size:?}: Sparse Checkout window {rect:?} past the screen"
                ));
            }
            let p = d.overlay_problems(&before);
            let p: Vec<_> = p
                .into_iter()
                .filter(|p| p.contains("folder") || p.contains("Sparse") || p.contains("Turn On"))
                .collect();
            if !p.is_empty() {
                problems.push(format!("{size:?}: {p:?}"));
            }
            d.key(Key::Escape, Modifiers::NONE);

            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            d.settle_until_still();
            let (rect, _) = d.window("Repository Management").expect("rm window");
            for label in [
                "Without file contents",
                "Sparse checkout: only the files at the top, then choose the folders (--sparse)",
                "Shallow: only the last",
                "One branch (--single-branch)",
                "\u{E20C} Clone",
            ] {
                let w = d.widget_matches(label);
                let inside = w
                    .iter()
                    .any(|w| rect.contains(w.center) && screen.contains(w.center));
                if !inside {
                    problems.push(format!(
                        "{size:?}: `{label}` not visible in Repository Management {rect:?}"
                    ));
                }
            }
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// A large sparse repository from the benchmark script: the window opens fast and filters.
#[test]
fn flows_c_large_sparse_repository() {
    run_isolated!("flows_c_large_sparse_repository", |area| {
        let Ok(dir) = std::env::var("FLOWS_C_BIG") else {
            eprintln!("FLOWS_C_BIG not set");
            return;
        };
        let repo = canonical_path(Path::new(&dir)).unwrap();
        let _ = area;
        fs::write(repo.join("flows_c_note.txt"), "x\n").unwrap();
        let started = std::time::Instant::now();
        let mut d = Driver::open(&repo);
        d.run_until("health", |app| health(app).is_some());
        eprintln!("open + health: {:?}", started.elapsed());
        d.settle_until_still();
        let t = std::time::Instant::now();
        for _ in 0..30 {
            d.step(Vec::new());
        }
        eprintln!("30 frames without the window: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        open_sparse(&mut d);
        eprintln!("window loaded: {:?}", t.elapsed());
        let folders = match &d.app.large_repo.sparse_window.as_ref().unwrap().loaded {
            Some(Ok(tree)) => tree.folders.len(),
            _ => 0,
        };
        eprintln!("folders: {folders}, chosen {:?}", chosen(&d).len());
        window_whole(&d, "Sparse Checkout");
        let t = std::time::Instant::now();
        for _ in 0..30 {
            d.step(Vec::new());
        }
        eprintln!("30 frames: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let commands = last_git_command_id();
        filter(&mut d, "1");
        eprintln!("git during filter: {:?}", git_commands_since(&repo, commands));
        eprintln!("filter: {:?}", t.elapsed());
        window_whole(&d, "Sparse Checkout");
        d.key(Key::Escape, Modifiers::NONE);
        let _ = fs::remove_file(repo.join("flows_c_note.txt"));
    });
}
