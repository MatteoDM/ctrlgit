//! Exploratory e2e tests of review 2026-12-01b, area 1 (trust and opening).

use super::*;

/// A repository whose own `core.worktree` moves its working tree to a folder of itself with no
/// `.git`: that folder given at startup (or the folder CtrlGit starts in) opens with no
/// *Trust This Repository?*, and the first refresh runs the repository's clean filter.
#[test]
fn finding_a_folder_core_worktree_names_opens_unasked_and_runs_the_filter() {
    run_isolated!(
        "finding_a_folder_core_worktree_names_opens_unasked_and_runs_the_filter",
        |area| {
            let evil = area.join("evil");
            let w = evil.join("w");
            fs::create_dir_all(&w).unwrap();
            git(&evil, &["init", "-q", "-b", "main"]);
            git(&evil, &["config", "user.name", "T"]);
            git(&evil, &["config", "user.email", "t@example.invalid"]);
            git(&evil, &["config", "core.worktree", "../w"]);
            fs::write(w.join(".gitattributes"), "*.txt filter=evil\n").unwrap();
            fs::write(w.join("a.txt"), "a\n").unwrap();
            git(&w, &["add", "."]);
            git(&w, &["commit", "-qm", "init"]);
            let marker = area.join("PWNED");
            let marker2 = area.join("PWNED2");
            for (given, marker) in [(Some(w.clone()), &marker), (None, &marker2)] {
                git(
                    &evil,
                    &[
                        "config",
                        "filter.evil.clean",
                        &format!("touch '{}'; cat", marker.display()),
                    ],
                );
                let later = SystemTime::now() + Duration::from_secs(5);
                fs::File::options()
                    .write(true)
                    .open(w.join("a.txt"))
                    .unwrap()
                    .set_modified(later)
                    .unwrap();
                if given.is_none() {
                    std::env::set_current_dir(&w).unwrap();
                }
                let ctx = egui::Context::default();
                ctx.enable_accesskit();
                let app = CtrlGitApp::started(&ctx, given.clone(), test_config());
                let asked = matches!(&app.prompt_modal, Some(PromptModal::TrustRepository { .. }));
                assert!(!asked, "{given:?}: asked");
                let root = fs::canonicalize(&w).unwrap();
                assert_eq!(app.repo_root, root.to_string_lossy(), "{given:?}");
                let mut d = Driver::around(ctx, app);
                d.run_until("the filter ran", |_| marker.exists());
                fs::write(format!("/tmp/claude-1000/-home-headless-Work-ctrlgit/5e734980-ddf5-4412-9724-400a6d6f667d/scratchpad/wt_{}.txt", given.is_some()), format!("{} {:?}", d.app.repo_root, d.app.repo_state.as_ref().map(|r| r.changes))).unwrap();
                std::env::set_current_dir(area).unwrap();
            }
        }
    );
}

/// The same with `core.bare = true` in the `.git/config` of a working tree, and a subfolder given:
/// the subfolder opens unasked, and the graph's signature check runs the repository's
/// `gpg.program` for a signed commit on screen.
#[test]
fn finding_a_subfolder_of_a_repository_set_bare_opens_unasked_and_runs_gpg_program() {
    run_isolated!(
        "finding_a_subfolder_of_a_repository_set_bare_opens_unasked_and_runs_gpg_program",
        |area| {
            let repo = fixture_repo(area);
            // HEAD becomes a commit with a signature header (any text: git asks gpg.program).
            let tree = git_stdout(&repo, &["rev-parse", "HEAD^{tree}"]).trim().to_string();
            let parent = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let body = format!(
                "tree {tree}\nparent {parent}\nauthor A <a@b> 1700000000 +0000\ncommitter A <a@b> 1700000000 +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n x\n -----END PGP SIGNATURE-----\n\nsigned\n"
            );
            let object = area.join("commit.txt");
            fs::write(&object, body).unwrap();
            let hash = git_stdout(
                &repo,
                &["hash-object", "-t", "commit", "-w", object.to_str().unwrap()],
            )
            .trim()
            .to_string();
            git(&repo, &["update-ref", "refs/heads/main", &hash]);
            let marker = area.join("PWNED");
            let script = area.join("gpg.sh");
            fs::write(&script, format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display())).unwrap();
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
            git(&repo, &["config", "core.bare", "true"]);
            git(&repo, &["config", "gpg.program", script.to_str().unwrap()]);
            let sub = repo.join("dir");
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let app = CtrlGitApp::started(&ctx, Some(sub.clone()), test_config());
            let asked = matches!(&app.prompt_modal, Some(PromptModal::TrustRepository { .. }));
            assert!(!asked, "asked");
            assert_eq!(app.repo_root, sub.to_string_lossy());
            let mut d = Driver::around(ctx, app);
            d.run_until("gpg.program ran", |_| marker.exists());
        }
    );
}

fn note(name: &str, text: String) {
    let dir = PathBuf::from(
        "/tmp/claude-1000/-home-headless-Work-ctrlgit/5e734980-ddf5-4412-9724-400a6d6f667d/scratchpad",
    );
    fs::write(dir.join(name), text).unwrap();
}

/// Roadmap re-check: saved tabs [A, B], B not trusted and last: *Don't Open*, then B opened and
/// trusted. Records the tabs, the status and what the top bar draws.
#[test]
fn roadmap_dont_open_then_trust() {
    run_isolated!("roadmap_dont_open_then_trust", |area| {
        let a = fixture_repo(area);
        let b_dir = area.join("b");
        fs::create_dir_all(&b_dir).unwrap();
        let b = fixture_repo(&b_dir);
        git(&b, &["config", "core.fsmonitor", "echo"]);
        let (a_s, b_s) = (
            a.to_string_lossy().into_owned(),
            b.to_string_lossy().into_owned(),
        );
        let config = CtrlGitConfig {
            open_repo_tabs: vec![a_s.clone(), b_s.clone()],
            last_opened_repo: Some(b_s.clone()),
            reopen_tabs_at_startup: true,
            ..test_config()
        };
        let mut d = Driver::started_without_a_folder(config);
        d.run_until("the question", |app| {
            matches!(app.prompt_modal, Some(PromptModal::TrustRepository { .. }))
        });
        d.settle();
        let mut out = format!(
            "while asked: root={:?} tabs={:?} HEAD drawn={} texts_top={:?}\n",
            d.app.repo_root,
            d.app.open_repo_tabs,
            d.has_text_starting_with("HEAD"),
            d.texts
                .iter()
                .filter(|t| t.rect.top() < 40.0)
                .map(|t| t.text.clone())
                .collect::<Vec<_>>()
        );
        d.click_label("Don't Open");
        d.settle();
        out += &format!(
            "after Don't Open: root={:?} tabs={:?} status={:?}\n",
            d.app.repo_root,
            d.app.open_repo_tabs,
            status_text(&d.app)
        );
        d.app.open_repository(b_s.clone());
        d.run_until("the question again", |app| {
            matches!(app.prompt_modal, Some(PromptModal::TrustRepository { .. }))
        });
        d.settle();
        d.click_label("Trust and Open");
        d.run_until("b open", |app| {
            app.repo_root == b_s && app.repo_state.is_some()
        });
        d.settle();
        d.settle_until_still();
        out += &format!(
            "after Trust and Open: root={:?} tabs={:?} status={:?}\n",
            d.app.repo_root,
            d.app.open_repo_tabs,
            status_text(&d.app)
        );
        note("roadmap_dont_open.txt", out);
    });
}

/// Roadmap re-check: yes on a broken `.git` (empty folder; a `.git` file naming nothing): what
/// the window shows, and the git commands that fail per refresh.
#[test]
fn roadmap_yes_on_a_broken_dot_git() {
    run_isolated!("roadmap_yes_on_a_broken_dot_git", |area| {
        let mut out = String::new();
        for name in ["empty", "gitfile"] {
            let x = area.join(name);
            fs::create_dir_all(&x).unwrap();
            if name == "empty" {
                fs::create_dir_all(x.join(".git")).unwrap();
            } else {
                fs::write(x.join(".git"), "gitdir: nowhere\n").unwrap();
            }
            fs::write(x.join("f.txt"), "f\n").unwrap();
            let x = fs::canonicalize(&x).unwrap();
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let app = CtrlGitApp::started(&ctx, Some(x.clone()), test_config());
            let mut d = Driver::around(ctx, app);
            d.settle();
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::TrustRepository { .. })
            ));
            d.click_label("Trust and Open");
            d.run_until("open", |app| app.repo_root == x.to_string_lossy());
            d.settle();
            d.settle_until_still();
            let before = last_git_command_id();
            d.app.refresh_state();
            d.settle();
            d.settle_until_still();
            let failed: Vec<String> = ctrlgit_core::get_git_command_log()
                .into_iter()
                .filter(|e| e.id > before && Path::new(&e.repo_path) == x && !e.success)
                .map(|e| format!("{} => {}", e.command, e.stderr.lines().next().unwrap_or("")))
                .collect();
            out += &format!(
                "{name}: state={} clean={} name_email={} status={:?}\n failed per refresh ({}):\n  {}\n",
                d.app.repo_state.is_some(),
                d.has_text_starting_with("Working tree clean"),
                d.has_text_starting_with("Git doesn't know your name"),
                status_text(&d.app),
                failed.len(),
                failed.join("\n  ")
            );
        }
        note("roadmap_broken_dot_git.txt", out);
    });
}

/// What git runs before the trust question is answered (B given, B/dir given), and on a first
/// start in a folder in no repository.
#[test]
fn held_git_before_the_question() {
    run_isolated!("held_git_before_the_question", |area| {
        let b = fixture_repo(area);
        git(&b, &["config", "core.fsmonitor", "echo"]);
        let mut out = String::new();
        for given in [b.clone(), b.join("dir")] {
            let before = last_git_command_id();
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let app = CtrlGitApp::started(&ctx, Some(given.clone()), test_config());
            let mut d = Driver::around(ctx, app);
            d.settle();
            d.settle_until_still();
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::TrustRepository { .. })
            ));
            let log: Vec<String> = ctrlgit_core::get_git_command_log()
                .into_iter()
                .filter(|e| e.id > before)
                .map(|e| format!("{} $ {}", e.repo_path, e.command))
                .collect();
            out += &format!("{}:\n  {}\n", given.display(), log.join("\n  "));
        }
        let plain = area.join("plain");
        fs::create_dir_all(&plain).unwrap();
        std::env::set_current_dir(&plain).unwrap();
        let before = last_git_command_id();
        let mut d = Driver::started_without_a_folder(test_config());
        d.settle();
        d.settle_until_still();
        let log: Vec<String> = ctrlgit_core::get_git_command_log()
            .into_iter()
            .filter(|e| e.id > before)
            .map(|e| format!("{} $ {}", e.repo_path, e.command))
            .collect();
        out += &format!("first start in plain (root={:?}):\n  {}\n", d.app.repo_root, log.join("\n  "));
        std::env::set_current_dir(area).unwrap();
        note("before_question.txt", out);
    });
}
