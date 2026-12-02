//! Exploratory flows of review 2026-12-01b, reviewer A (opening a repository). Not part of the
//! suite: built only with `--cfg flows_r1201b_open`.

use super::*;
use std::io::Write as _;

/// Appends a line to the report file the run names (`R1201B_OPEN_OUT`).
fn report(line: impl AsRef<str>) {
    let Some(out) = std::env::var_os("R1201B_OPEN_OUT") else {
        return;
    };
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(out)
        .unwrap();
    writeln!(file, "{}", line.as_ref()).unwrap();
}

fn git_since(before: u64) -> Vec<(String, bool)> {
    ctrlgit_core::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > before)
        .map(|entry| {
            (
                format!("{} $ {}", entry.repo_path, entry.command),
                entry.success,
            )
        })
        .collect()
}

fn describe(app: &CtrlGitApp) -> String {
    let modal = match &app.prompt_modal {
        Some(PromptModal::TrustRepository { path, commands, .. }) => {
            format!(
                "TRUST({path}; {:?})",
                commands
                    .iter()
                    .map(|c| c.command.clone())
                    .collect::<Vec<_>>()
            )
        }
        Some(_) => "other modal".into(),
        None => "none".into(),
    };
    format!(
        "root={:?} tabs={:?} modal={modal} status={:?}",
        app.repo_root,
        app.open_repo_tabs,
        app.status_message.as_ref().map(|(m, _)| m.clone())
    )
}

/// The shapes of folder the flows open: (name, path).
fn shapes(area: &Path) -> Vec<(&'static str, PathBuf)> {
    let plain = area.join("plain");
    fs::create_dir_all(&plain).unwrap();
    let bare = area.join("server.git");
    fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "-q", "--bare", "-b", "main"]);
    let dangling = area.join("dangling");
    fs::create_dir_all(&dangling).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("nowhere", dangling.join(".git")).unwrap();
    let gitfile = area.join("gitfile");
    fs::create_dir_all(&gitfile).unwrap();
    fs::write(gitfile.join(".git"), "gitdir: nowhere\n").unwrap();
    let empty = area.join("emptydotgit");
    fs::create_dir_all(empty.join(".git")).unwrap();
    let repo2 = area.join("repo2");
    fs::create_dir_all(repo2.join("sub/deep")).unwrap();
    git(&repo2, &["init", "-q", "-b", "main"]);
    vec![
        ("plain", plain),
        ("bare", bare),
        ("dangling", dangling),
        ("gitfile", gitfile),
        ("emptydotgit", empty),
        ("repo-subfolder", repo2.join("sub/deep")),
        ("repo-dotgit", repo2.join(".git")),
        ("repo-dotgit-refs", repo2.join(".git/refs")),
    ]
    .into_iter()
    .map(|(n, p)| (n, fs::canonicalize(p).unwrap()))
    .collect()
}

#[test]
fn probe_drop_and_pick_each_shape() {
    run_isolated!("probe_drop_and_pick_each_shape", |area| {
        let repo = fixture_repo(area);
        let shapes = shapes(area);
        for how in ["drop", "pick"] {
            for (name, path) in &shapes {
                let mut d = Driver::open_trusted(&repo);
                d.settle_until_still();
                d.app.status_message = None;
                let before = last_git_command_id();
                if how == "drop" {
                    d.drop_paths(std::slice::from_ref(path));
                } else {
                    d.app.open_picked_folder(path);
                }
                d.settle();
                d.settle_until_still();
                let ran = git_since(before);
                let failed = ran.iter().filter(|(_, ok)| !ok).count();
                report(format!(
                    "{how} {name}: {} | git={} failed={failed} {:?}",
                    describe(&d.app),
                    ran.len(),
                    ran.iter()
                        .filter(|(_, ok)| !ok)
                        .map(|(c, _)| c)
                        .collect::<Vec<_>>()
                ));
            }
        }
    });
}

#[test]
fn probe_start_each_shape() {
    run_isolated!("probe_start_each_shape", |area| {
        let shapes = shapes(area);
        for (name, path) in &shapes {
            for given in [true, false] {
                std::env::set_current_dir(if given { area } else { path }).unwrap();
                let before = last_git_command_id();
                let mut d = Driver::started_without_a_folder(test_config());
                if given {
                    d.app = CtrlGitApp::started(&d.ctx, Some(path.clone()), test_config());
                }
                d.settle();
                d.settle_until_still();
                let ran = git_since(before);
                let failed: Vec<_> = ran
                    .iter()
                    .filter(|(_, ok)| !ok)
                    .map(|(c, _)| c.clone())
                    .collect();
                report(format!(
                    "start {} {name}: {} | git={} failed={} {:?} labels-first-screen={}",
                    if given { "given" } else { "cwd" },
                    describe(&d.app),
                    ran.len(),
                    failed.len(),
                    failed,
                    d.has("Open a Repository…")
                ));
            }
        }
        std::env::set_current_dir(area).unwrap();
    });
}

/// A broken `.git` trusted and opened: what each refresh runs and how much of it fails.
#[test]
fn probe_broken_dot_git_refreshes() {
    run_isolated!("probe_broken_dot_git_refreshes", |area| {
        let shapes = shapes(area);
        for (name, path) in shapes
            .iter()
            .filter(|(n, _)| ["dangling", "gitfile", "emptydotgit"].contains(n))
        {
            let text = path.to_string_lossy().into_owned();
            let key = ctrlgit_core::trust::trust_key(&text).expect("a key");
            let config = CtrlGitConfig {
                trusted_repositories: vec![key],
                ..test_config()
            };
            let before = last_git_command_id();
            let mut d = Driver::started_without_a_folder(CtrlGitConfig::default());
            d.app = CtrlGitApp::started(&d.ctx, Some(path.clone()), config);
            d.settle();
            d.settle_until_still();
            let ran = git_since(before);
            report(format!(
                "broken {name} opened: {} | git={} failed={}",
                describe(&d.app),
                ran.len(),
                ran.iter().filter(|(_, ok)| !ok).count()
            ));
            let labels = d.visible_labels();
            report(format!(
                "broken {name} labels: {:?}",
                &labels[..labels.len().min(60)]
            ));
            for round in 0..2 {
                let before = last_git_command_id();
                d.app.refresh_incremental();
                d.settle();
                d.settle_until_still();
                let ran = git_since(before);
                report(format!(
                    "broken {name} refresh {round}: git={} failed={} {:?} status={:?}",
                    ran.len(),
                    ran.iter().filter(|(_, ok)| !ok).count(),
                    ran.iter()
                        .filter(|(_, ok)| !ok)
                        .map(|(c, _)| c)
                        .collect::<Vec<_>>(),
                    d.app.status_message.as_ref().map(|(m, _)| m.clone())
                ));
            }
        }
    });
}

/// The trust question: Don't Open, then open it again and trust it.
#[test]
fn probe_trust_question_flow() {
    run_isolated!("probe_trust_question_flow", |area| {
        let other = fixture_repo(area);
        let risky = area.join("risky");
        fs::create_dir_all(&risky).unwrap();
        git(&risky, &["init", "-q", "-b", "main"]);
        git(&risky, &["config", "core.fsmonitor", "echo"]);
        fs::write(risky.join("f.txt"), "x\n").unwrap();
        let risky = fs::canonicalize(&risky).unwrap();
        let risky_s = risky.to_string_lossy().into_owned();

        let mut d = Driver::open_trusted(&other);
        d.settle_until_still();
        d.app.open_picked_folder(&risky);
        d.settle();
        d.settle_until_still();
        report(format!("trust asked: {}", describe(&d.app)));
        report(format!("trust labels: {:?}", d.visible_labels()));
        d.click_label("Don't Open");
        d.settle_until_still();
        report(format!("after Don't Open: {}", describe(&d.app)));
        report(format!("after Don't Open labels: {:?}", d.visible_labels()));

        d.app.open_picked_folder(&risky);
        d.settle();
        d.settle_until_still();
        report(format!("asked again: {}", describe(&d.app)));
        // Switch tab while it is up.
        if d.has(&format!("repo")) {
            report("tab 'repo' visible while asked".to_string());
        }
        d.click_label("Trust and Open");
        d.settle();
        d.settle_until_still();
        report(format!("after Trust: {}", describe(&d.app)));
        report(format!(
            "after Trust labels: {:?}",
            d.visible_labels()
                .into_iter()
                .filter(|l| l.contains("Not opened") || l.contains("risky"))
                .collect::<Vec<_>>()
        ));
        let _ = risky_s;
    });
}

/// The trust question up, the user switches to another repository tab and back.
#[test]
fn probe_trust_question_switch_tab() {
    run_isolated!("probe_trust_question_switch_tab", |area| {
        let other = fixture_repo(area);
        let risky = area.join("risky");
        fs::create_dir_all(&risky).unwrap();
        git(&risky, &["init", "-q", "-b", "main"]);
        git(&risky, &["config", "core.fsmonitor", "echo"]);
        let risky = fs::canonicalize(&risky).unwrap();
        let mut d = Driver::open_trusted(&other);
        d.settle_until_still();
        d.drop_paths(&[risky.clone()]);
        d.settle();
        d.settle_until_still();
        report(format!("drop risky: {}", describe(&d.app)));
        report(format!("drop risky labels: {:?}", d.visible_labels()));
        // Escape closes it as Don't Open.
        d.key(Key::Escape, Modifiers::NONE);
        d.settle_until_still();
        report(format!("after Escape: {}", describe(&d.app)));
        report(format!("after Escape labels: {:?}", d.visible_labels()));
    });
}

/// No permission on the Git folder; the repository deleted while open.
#[cfg(unix)]
#[test]
fn probe_make_it_fail() {
    run_isolated!("probe_make_it_fail", |area| {
        use std::os::unix::fs::PermissionsExt;
        let repo = fixture_repo(area);
        let mut d = Driver::open_trusted(&repo);
        d.settle_until_still();
        fs::set_permissions(repo.join(".git"), fs::Permissions::from_mode(0o000)).unwrap();
        for round in 0..2 {
            let before = last_git_command_id();
            d.app.refresh_incremental();
            d.settle();
            d.settle_until_still();
            let ran = git_since(before);
            report(format!(
                "noperm refresh {round}: git={} failed={} status={:?} root={:?}",
                ran.len(),
                ran.iter().filter(|(_, ok)| !ok).count(),
                d.app.status_message.as_ref().map(|(m, _)| m.clone()),
                d.app.repo_root
            ));
        }
        fs::set_permissions(repo.join(".git"), fs::Permissions::from_mode(0o755)).unwrap();
        // Start with no permission.
        fs::set_permissions(repo.join(".git"), fs::Permissions::from_mode(0o000)).unwrap();
        let before = last_git_command_id();
        let mut s = Driver::started_without_a_folder(test_config());
        s.app = CtrlGitApp::started(&s.ctx, Some(repo.clone()), test_config());
        s.settle();
        s.settle_until_still();
        let ran = git_since(before);
        report(format!(
            "noperm start: {} git={} failed={}",
            describe(&s.app),
            ran.len(),
            ran.iter().filter(|(_, ok)| !ok).count()
        ));
        fs::set_permissions(repo.join(".git"), fs::Permissions::from_mode(0o755)).unwrap();
        drop(s);

        fs::remove_dir_all(&repo).unwrap();
        for round in 0..3 {
            let before = last_git_command_id();
            d.app.refresh_incremental();
            d.settle();
            d.settle_until_still();
            let ran = git_since(before);
            report(format!(
                "deleted refresh {round}: git={} failed={} {}",
                ran.len(),
                ran.iter().filter(|(_, ok)| !ok).count(),
                describe(&d.app)
            ));
        }
        report(format!("deleted labels: {:?}", d.visible_labels()));
    });
}

/// At startup, a risky repository given with a saved tab: the trust question, Don't Open, a
/// restart; then trusted from File > Open.
#[test]
fn probe_trust_at_startup_with_saved_tabs() {
    run_isolated!("probe_trust_at_startup_with_saved_tabs", |area| {
        let other = fixture_repo(area);
        let other_s = other.to_string_lossy().into_owned();
        let risky = area.join("risky");
        fs::create_dir_all(&risky).unwrap();
        git(&risky, &["init", "-q", "-b", "main"]);
        git(&risky, &["config", "core.fsmonitor", "echo"]);
        let risky = fs::canonicalize(&risky).unwrap();
        let key = ctrlgit_core::trust::trust_key(&other_s).unwrap();
        let config = CtrlGitConfig {
            open_repo_tabs: vec![other_s.clone()],
            reopen_tabs_at_startup: true,
            trusted_repositories: vec![key],
            ..test_config()
        };
        let mut d = Driver::started_without_a_folder(config.clone());
        d.app = CtrlGitApp::started(&d.ctx, Some(risky.clone()), config);
        d.settle();
        d.settle_until_still();
        report(format!("start risky+tab: {}", describe(&d.app)));
        report(format!("start risky+tab labels: {:?}", d.visible_labels()));
        // Ctrl+Tab under the question.
        d.key(Key::Tab, Modifiers::CTRL);
        d.settle_until_still();
        report(format!("ctrl+tab under question: {}", describe(&d.app)));
        d.click_label("Don't Open");
        d.settle();
        d.settle_until_still();
        report(format!("start Don't Open: {} last={:?} saved_tabs={:?}", describe(&d.app), d.app.config.last_opened_repo, d.app.config.open_repo_tabs));
        report(format!("start Don't Open labels: {:?}", d.visible_labels()));
        let saved = d.app.config.clone();
        let mut e = Driver::started_without_a_folder(saved.clone());
        e.settle();
        e.settle_until_still();
        report(format!("restart after Don't Open: {}", describe(&e.app)));
        e.app.open_picked_folder(&risky);
        e.settle();
        e.settle_until_still();
        e.click_label("Trust and Open");
        e.settle();
        e.settle_until_still();
        report(format!("trusted later: {}", describe(&e.app)));
    });
}

fn failed(ran: &[(String, bool)]) -> usize {
    ran.iter().filter(|(_, ok)| !ok).count()
}

/// F1: a broken `.git` (empty folder, a file naming nothing, a dangling link), trusted, opens as a
/// repository and every refresh runs ~15 git, most failing, while the status bar says
/// "Repository refreshed".
#[test]
fn finding_a_trusted_broken_dot_git_fails_most_git_at_each_refresh() {
    run_isolated!(
        "finding_a_trusted_broken_dot_git_fails_most_git_at_each_refresh",
        |area| {
            let empty = area.join("emptydotgit");
            fs::create_dir_all(empty.join(".git")).unwrap();
            let empty = fs::canonicalize(&empty).unwrap();
            let key = ctrlgit_core::trust::trust_key(&empty.to_string_lossy()).unwrap();
            let config = CtrlGitConfig {
                trusted_repositories: vec![key],
                ..test_config()
            };
            let mut d = Driver::started_without_a_folder(test_config());
            d.app = CtrlGitApp::started(&d.ctx, Some(empty.clone()), config);
            d.settle();
            d.settle_until_still();
            assert_eq!(d.app.repo_root, empty.to_string_lossy());
            let before = last_git_command_id();
            d.app.refresh_incremental();
            d.settle();
            d.settle_until_still();
            let ran = git_since(before);
            assert!(failed(&ran) >= 10, "{ran:?}");
            assert_eq!(
                d.app.status_message.as_ref().map(|(m, _)| m.as_str()),
                Some("Repository refreshed")
            );
        }
    );
}

/// F2: a folder dropped on the window runs `git rev-parse --show-toplevel` where File > Open
/// Repository runs none (no repository, a bare one), says a bare repository with the generic
/// message, and refuses a dangling `.git` the start asks to trust.
#[cfg(unix)]
#[test]
fn finding_a_dropped_folder_skips_the_rules_of_file_open() {
    run_isolated!("finding_a_dropped_folder_skips_the_rules_of_file_open", |area| {
        let repo = fixture_repo(area);
        let shapes = shapes(area);
        let get = |n: &str| shapes.iter().find(|(name, _)| *name == n).unwrap().1.clone();
        let mut d = Driver::open_trusted(&repo);
        d.settle_until_still();
        for name in ["plain", "bare", "dangling"] {
            let before = last_git_command_id();
            d.app.status_message = None;
            d.drop_paths(&[get(name)]);
            d.settle();
            let ran = git_since(before);
            assert_eq!(failed(&ran), 1, "{name}: {ran:?}");
            let status = d.app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap();
            assert!(status.contains("drop the folder of a Git repository"), "{name}: {status}");
            assert!(d.app.prompt_modal.is_none(), "{name}");
        }
    });
}

/// F3: File > Open Repository on a folder whose `.git` is a dangling link says "not a Git
/// repository" after a failing git; the start asks the trust question for the same folder.
#[cfg(unix)]
#[test]
fn finding_file_open_refuses_a_dangling_dot_git_the_start_asks_about() {
    run_isolated!(
        "finding_file_open_refuses_a_dangling_dot_git_the_start_asks_about",
        |area| {
            let repo = fixture_repo(area);
            let shapes = shapes(area);
            let dangling = shapes.iter().find(|(n, _)| *n == "dangling").unwrap().1.clone();
            let mut d = Driver::open_trusted(&repo);
            d.settle_until_still();
            let before = last_git_command_id();
            d.app.open_picked_folder(&dangling);
            d.settle();
            assert_eq!(failed(&git_since(before)), 1);
            let status = d.app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap();
            assert!(status.contains("is not a Git repository"), "{status}");
            assert!(d.app.prompt_modal.is_none());
            let start = CtrlGitApp::started(&egui::Context::default(), Some(dangling), test_config());
            assert_eq!(start.repo_root, "");
            assert!(start.trust_check.is_some() || start.prompt_modal.is_some());
        }
    );
}

/// F4: a repository's `.git` (or a folder in it) given at start, picked or dropped runs a
/// `git rev-parse --show-toplevel` that fails before the fallback finds the working tree.
#[test]
fn finding_a_git_folder_runs_a_failing_rev_parse_first() {
    run_isolated!("finding_a_git_folder_runs_a_failing_rev_parse_first", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open_trusted(&repo);
        d.settle_until_still();
        for given in [repo.join(".git"), repo.join(".git/refs")] {
            let before = last_git_command_id();
            d.app.open_picked_folder(&given);
            let ran = git_since(before);
            assert!(
                ran.iter().any(|(c, ok)| !ok && c.ends_with("git rev-parse --show-toplevel")),
                "{ran:?}"
            );
        }
    });
}

/// F5: started on a repository that runs commands, with another saved tab, *Don't Open* leaves
/// the refused repository as a tab on the first screen, saved as a tab and as the last
/// repository: the next start asks about it again.
#[test]
fn finding_dont_open_at_startup_keeps_the_refused_repository_as_tab_and_last() {
    run_isolated!(
        "finding_dont_open_at_startup_keeps_the_refused_repository_as_tab_and_last",
        |area| {
            let other = fixture_repo(area).to_string_lossy().into_owned();
            let risky = area.join("risky");
            fs::create_dir_all(&risky).unwrap();
            git(&risky, &["init", "-q", "-b", "main"]);
            git(&risky, &["config", "core.fsmonitor", "echo"]);
            let risky = fs::canonicalize(&risky).unwrap();
            let risky_s = risky.to_string_lossy().into_owned();
            let config = CtrlGitConfig {
                open_repo_tabs: vec![other.clone()],
                reopen_tabs_at_startup: true,
                ..test_config()
            };
            let mut d = Driver::started_without_a_folder(config.clone());
            d.app = CtrlGitApp::started(&d.ctx, Some(risky.clone()), config);
            d.settle();
            d.settle_until_still();
            d.click_label("Don't Open");
            d.settle_until_still();
            assert_eq!(d.app.repo_root, "");
            assert!(d.app.open_repo_tabs.contains(&risky_s));
            assert!(d.app.config.open_repo_tabs.contains(&risky_s));
            assert_eq!(d.app.config.last_opened_repo.as_deref(), Some(risky_s.as_str()));
            let mut e = Driver::started_without_a_folder(d.app.config.clone());
            e.settle();
            e.settle_until_still();
            assert!(matches!(
                &e.app.prompt_modal,
                Some(PromptModal::TrustRepository { path, .. }) if *path == risky_s
            ));
        }
    );
}

/// F6: Escape on the trust question closes it with no "Not opened" in the status bar, where
/// *Don't Open* says it (the Escape chain of `handle_shortcuts` takes the key first).
#[test]
fn finding_escape_on_the_trust_question_says_nothing() {
    run_isolated!("finding_escape_on_the_trust_question_says_nothing", |area| {
        let other = fixture_repo(area);
        let risky = area.join("risky");
        fs::create_dir_all(&risky).unwrap();
        git(&risky, &["init", "-q", "-b", "main"]);
        git(&risky, &["config", "core.fsmonitor", "echo"]);
        let risky = fs::canonicalize(&risky).unwrap();
        let mut d = Driver::open_trusted(&other);
        d.settle_until_still();
        d.app.open_picked_folder(&risky);
        d.settle();
        d.settle_until_still();
        assert!(matches!(d.app.prompt_modal, Some(PromptModal::TrustRepository { .. })));
        d.app.status_message = None;
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(d.app.prompt_modal.is_none());
        let status = d.app.status_message.as_ref().map(|(m, _)| m.clone());
        assert!(!status.is_some_and(|m| m.starts_with("Not opened")));
    });
}

/// F7: at the smallest window CtrlGit allows (800 x 500), the first screen shows none of its
/// three ways in: the empty sidebar and inspector keep their width and the toolbar wraps.
#[test]
fn probe_the_first_screen_at_the_minimum_window() {
    run_isolated!(
        "probe_the_first_screen_at_the_minimum_window",
        |area| {
            let folder = area.join("home-folder");
            fs::create_dir_all(&folder).unwrap();
            std::env::set_current_dir(&folder).unwrap();
            let mut d = Driver::started_without_a_folder(test_config());
            // Started at its usual size, then made as small as CtrlGit allows.
            d.viewport = vec2(1280.0, 820.0);
            d.settle();
            d.viewport = vec2(800.0, 500.0);
            d.settle();
            d.settle_until_still();
            assert!(d.has("No repository open"), "{:?}", d.visible_labels());
            report(format!(
                "800x500: no-repo={:?} open={:?} create={:?} branch={:?} search={:?}",
                d.text_center("No repository open"),
                d.target("Open a Repository…"),
                d.target("Create a New Repository…"),
                d.target("Branch"),
                d.target("Search")
            ));
            // The real window (Xvfb, 800 x 500) wraps the toolbar in five rows and pushes the
            // three buttons below the status bar; this headless frame wraps it in two and they
            // show: the finding is verified on screen only.
            std::env::set_current_dir(area).unwrap();
        }
    );
}
