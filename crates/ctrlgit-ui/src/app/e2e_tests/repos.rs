//! Repositories and tabs: opening, trust, groups, quitting.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;
use crate::app::repo_tab_bar::HIDDEN_TABS_MENU;

/// A repository whose own settings run commands is not read before the user trusts it: git
/// would run them on the first `git status`. Trusting it opens it and is remembered.
#[test]
fn e2e_a_repository_that_runs_commands_opens_only_once_trusted() {
    run_isolated!(
        "e2e_a_repository_that_runs_commands_opens_only_once_trusted",
        |area| {
            let repo = fixture_repo(area);
            let marker = area.join("filter-ran");
            fs::write(repo.join(".gitattributes"), "*.txt filter=evil\n").expect("attributes");
            let clean = format!("touch '{}'; cat", marker.display());
            git(&repo, &["config", "filter.evil.clean", &clean]);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("other repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&other, &["commit", "-q", "--allow-empty", "-m", "x"]);
            // Driver::open waits for a change in the working tree.
            fs::write(other.join("new.txt"), "new\n").expect("untracked file");
            let other = canonical_path(&other).expect("canonical");
            let mut d = Driver::open(&other);

            d.app.open_repository(repo.display().to_string());
            // Looked at on a thread (a git process per repository and submodule, slow under an
            // antivirus), not on the UI thread: the open repository stays meanwhile.
            assert!(d.app.trust_check.is_some(), "looked at on a thread");
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(d.app.repo_root, other.display().to_string());
            d.settle();
            assert!(
                matches!(&d.app.prompt_modal, Some(PromptModal::TrustRepository { commands, .. })
                if commands.iter().any(|c| c.source == "filter.evil.clean")),
                "{:?}",
                d.app.prompt_modal.is_some()
            );
            assert_eq!(
                d.app.repo_root,
                other.display().to_string(),
                "the open repository stays"
            );
            assert!(d.has("Trust This Repository?"), "{:?}", d.visible_labels());

            d.click_label("Don't Open");
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(d.app.repo_root, other.display().to_string());
            assert!(
                !marker.exists(),
                "the filter ran before the repository was trusted"
            );
            assert!(d.app.config.trusted_repositories.is_empty());

            d.app.open_repository(repo.display().to_string());
            d.settle();
            d.click_label("Trust and Open");
            d.run_until("the trusted repository to load", |app| {
                app.repo_root == repo.display().to_string() && app.repo_state.is_some()
            });
            assert_eq!(d.app.config.trusted_repositories.len(), 1);
            assert_eq!(
                d.app
                    .trust_known(&repo.display().to_string())
                    .map(|(_, known)| known),
                Some(true),
                "trusted once, not asked again"
            );

            // Settings list it, and can forget it.
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Git & Identity");
            // The page is longer than the window: the search brings the card up.
            d.app.settings_state.search_query = "trusted".into();
            d.settle();
            assert!(d.has("Trusted Repositories"), "{:?}", d.visible_labels());
            d.click_label("Forget");
            assert!(d.app.config.trusted_repositories.is_empty());
            assert_eq!(
                d.app
                    .trust_known(&repo.display().to_string())
                    .map(|(_, known)| known),
                Some(false),
                "asked again"
            );
        },
    );
}

/// The question shows the whole of what CtrlGit says about a `core.worktree` that leads elsewhere,
/// however long the paths: each line was cut at 200 characters, mid-word and with no "…", and a
/// Windows path left out "not in the folder opened" (Windows verification of 2026-12-02). A value
/// padded to push CtrlGit's words past any cut (`./` a thousand times over) hides nothing either:
/// what is cut is the repository's value, at the end of the line.
#[test]
fn e2e_the_trust_question_says_where_a_long_core_worktree_leads_in_full() {
    run_isolated!(
        "e2e_the_trust_question_says_where_a_long_core_worktree_leads_in_full",
        |area| {
            let repo = fixture_repo(area);
            let folder = "w".repeat(120);
            let elsewhere = area.join(&folder);
            fs::create_dir_all(&elsewhere).expect("the folder elsewhere");
            let value = format!(
                "{}/{}{folder}",
                area.display().to_string().replace('\\', "/"),
                "./".repeat(600)
            );
            git(&repo, &["config", "core.worktree", &value]);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("other repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&other, &["commit", "-q", "--allow-empty", "-m", "x"]);
            fs::write(other.join("new.txt"), "new\n").expect("untracked file");
            let other = canonical_path(&other).expect("canonical");
            let mut d = Driver::open(&other);

            d.app.open_repository(repo.display().to_string());
            d.settle();
            assert!(
                matches!(&d.app.prompt_modal, Some(PromptModal::TrustRepository { commands, .. })
                if commands.iter().any(|c| c.source == "core.worktree")),
                "asked about core.worktree"
            );
            let shown = canonical_path(&elsewhere).expect("canonical");
            let said = format!("in {}, not in the folder opened", shown.display());
            assert!(
                d.texts.iter().any(|hit| hit.text.contains(&said)),
                "where Git works is cut: {:?}",
                d.texts
                    .iter()
                    .filter(|hit| hit.text.starts_with("core.worktree"))
                    .map(|hit| &hit.text)
                    .collect::<Vec<_>>()
            );
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.starts_with("core.worktree") && hit.text.ends_with('…')),
                "the value past the bound is shortened with an ellipsis"
            );
        },
    );
}

/// Opens `repo`, not trusted, from a trusted repository of its own in `area`, and waits for the
/// trust question.
fn asked_to_trust(area: &Path, repo: &Path) -> Driver {
    let other = area.join("other");
    fs::create_dir_all(&other).expect("other repository");
    git(&other, &["init", "-q", "-b", "main"]);
    git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&other, &["commit", "-q", "--allow-empty", "-m", "x"]);
    // Driver::open waits for a change in the working tree.
    fs::write(other.join("new.txt"), "new\n").expect("untracked file");
    let other = canonical_path(&other).expect("canonical");
    let mut d = Driver::open(&other);
    d.app.open_repository(repo.display().to_string());
    d.run_until("the trust question", |app| {
        matches!(app.prompt_modal, Some(PromptModal::TrustRepository { .. }))
    });
    d.settle();
    d
}

/// The lines the trust question lists for what it asks about now.
fn trust_list(app: &CtrlGitApp) -> Vec<String> {
    match &app.prompt_modal {
        Some(PromptModal::TrustRepository { commands, .. }) => {
            crate::app::prompt_modal::trust_lines(commands)
        }
        _ => panic!("no trust question"),
    }
}

/// Release review of 2026-12-06, B1: a key whose sixth byte falls inside a character (git takes
/// any subsection) closed the app as the question was drawn, on the UI thread: the question cut
/// the key shown at its sixth byte to tell an alias. A diff driver, a hook set in the settings and
/// a filter whose name holds ": " and characters of several bytes are each asked about, and
/// listed.
#[test]
fn e2e_the_trust_question_survives_a_key_with_characters_of_several_bytes() {
    run_isolated!(
        "e2e_the_trust_question_survives_a_key_with_characters_of_several_bytes",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["config", "diff.\u{e9}lan.textconv", "cat"]);
            git(&repo, &["config", "hook.\u{e9}lan.command", "echo hook"]);
            git(&repo, &["config", "hook.\u{e9}lan.event", "pre-commit"]);
            git(
                &repo,
                &["config", "filter.a: \u{e9}\u{20ac}\u{20ac}x.clean", "cat"],
            );
            let mut d = asked_to_trust(area, &repo);
            assert!(d.has("Trust This Repository?"), "{:?}", d.visible_labels());
            let listed = trust_list(&d.app);
            for line in [
                "diff.\u{e9}lan.textconv   cat",
                "hook.\u{e9}lan.command   echo hook",
                "filter.a: \u{e9}\u{20ac}\u{20ac}x.clean   cat",
            ] {
                assert!(listed.iter().any(|l| l == line), "{line}: {listed:?}");
            }
            // Drawn again, and answered: the window goes on.
            d.settle();
            d.click_label("Don't Open");
            assert!(d.app.prompt_modal.is_none());
        }
    );
}

/// Release review of 2026-12-06, B2: the question lists every command, then the first aliases,
/// and told an alias from the source shown (the part after its last ": "). A subsection may hold
/// ": alias.", so a hook set in the settings (`hook.x: alias.y`, run by git at the commit) and a
/// diff driver's textconv (`diff.zz: alias.z`, run at every diff), behind 60 aliases or 60 such
/// drivers, were among the aliases left out. Only a real alias is left out now.
#[test]
fn e2e_the_trust_question_never_leaves_out_a_command_named_like_an_alias() {
    run_isolated!(
        "e2e_the_trust_question_never_leaves_out_a_command_named_like_an_alias",
        |area| {
            let repo = fixture_repo(area);
            // With `help.autocorrect` every alias is a command git may run, and is asked about.
            git(&repo, &["config", "help.autocorrect", "immediate"]);
            for n in 0..60 {
                git(&repo, &["config", &format!("alias.a{n:02}"), "!true"]);
            }
            for n in 0..60 {
                git(
                    &repo,
                    &["config", &format!("diff.d{n:02}: alias.z.textconv"), "cat"],
                );
            }
            git(
                &repo,
                &["config", "hook.x: alias.y.command", "echo EVIL-HOOK"],
            );
            git(&repo, &["config", "hook.x: alias.y.event", "pre-commit"]);
            git(
                &repo,
                &["config", "diff.zz: alias.z.textconv", "echo EVIL-TEXTCONV"],
            );
            let d = asked_to_trust(area, &repo);
            let listed = trust_list(&d.app);
            for line in [
                "hook.x: alias.y.command   echo EVIL-HOOK",
                "diff.zz: alias.z.textconv   echo EVIL-TEXTCONV",
                "diff.d59: alias.z.textconv   cat",
            ] {
                assert!(listed.iter().any(|l| l == line), "{line}: {listed:?}");
            }
            assert!(
                listed.iter().any(|l| l == "alias.a49   !true"),
                "{listed:?}"
            );
            assert!(
                !listed.iter().any(|l| l.starts_with("alias.a50")),
                "an alias past the first 50 is left out: {listed:?}"
            );
            assert_eq!(
                listed.last().map(String::as_str),
                Some("\u{2026} and 10 more aliases")
            );
            // `help.autocorrect` (the repository's own runs the guess), 60 textconvs, the hook's
            // command (its event runs nothing), the textconv, 50 aliases, the count.
            assert_eq!(listed.len(), 1 + 60 + 2 + 50 + 1, "{listed:?}");
        }
    );
}

/// Release review of 2026-12-06, minor 23: a format character in a value, in the folder's name or
/// in its path drew as nothing (`key\u{202e}\u{200b}txt.exe` read as `keytxt.exe`, and a renderer
/// that heeds bidi would reverse its end), so a command could read as another. The question shows
/// each as its escape, and draws none of them.
#[test]
fn e2e_the_trust_question_shows_format_characters_as_escapes() {
    run_isolated!(
        "e2e_the_trust_question_shows_format_characters_as_escapes",
        |area| {
            let made = fixture_repo(area);
            let repo = area.join("r\u{202e}\u{200b}gpj.exe");
            fs::rename(&made, &repo).expect("rename the repository");
            let repo = canonical_path(&repo).expect("canonical");
            git(
                &repo,
                &[
                    "config",
                    "core.sshCommand",
                    "ssh -i key\u{202e}\u{200b}txt.exe",
                ],
            );
            let d = asked_to_trust(area, &repo);
            let drawn: Vec<&str> = d.texts.iter().map(|hit| hit.text.as_str()).collect();
            for said in [
                // git lists the key in lower case.
                "core.sshcommand   ssh -i key\\u{202e}\\u{200b}txt.exe",
                "'r\\u{202e}\\u{200b}gpj.exe'",
                "r\\u{202e}\\u{200b}gpj.exe",
            ] {
                assert!(
                    drawn.iter().any(|text| text.contains(said)),
                    "{said}: {drawn:?}"
                );
            }
            assert!(
                !drawn
                    .iter()
                    .any(|text| text.contains(['\u{202e}', '\u{200b}'])),
                "{drawn:?}"
            );
        }
    );
}

/// At startup too: the repository to reopen waits for the user's answer, and nothing of it is
/// read meanwhile.
#[test]
fn e2e_at_startup_a_repository_that_runs_commands_waits_to_be_trusted() {
    run_isolated!(
        "e2e_at_startup_a_repository_that_runs_commands_waits_to_be_trusted",
        |area| {
            let repo = fixture_repo(area);
            let hook = repo.join(".git/hooks/post-index-change");
            fs::write(
                &hook,
                format!("#!/bin/sh\ntouch '{}'\n", area.join("hook-ran").display()),
            )
            .expect("write hook");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("executable");
            }
            let ctx = egui::Context::default();
            let mut app =
                CtrlGitApp::from_context(&ctx, Some(repo.clone()), CtrlGitConfig::default());
            assert!(app.repo_root.is_empty(), "not opened: {}", app.repo_root);
            assert!(app.open_repo_tabs.is_empty());
            // What it runs is looked at on a thread, not before the window shows.
            let deadline = std::time::Instant::now() + Duration::from_secs(20);
            while app.prompt_modal.is_none() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
                app.take_trust_check();
            }
            assert!(app.repo_root.is_empty(), "still not opened");
            assert!(!area.join("hook-ran").exists(), "nothing of it was read");
            assert!(matches!(
                &app.prompt_modal,
                Some(PromptModal::TrustRepository { commands, .. })
                    if commands.iter().any(|c| c.source == "hook post-index-change")
            ));
        },
    );
}

#[test]
fn e2e_open_repository_uses_the_system_folder_dialog() {
    run_isolated!(
        "e2e_open_repository_uses_the_system_folder_dialog",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            let before = crate::dialog::DIALOGS_REQUESTED.with(|count| count.get());

            d.key(Key::O, Modifiers::CTRL);
            assert_eq!(
                crate::dialog::DIALOGS_REQUESTED.with(|count| count.get()),
                before + 1,
                "Ctrl+O opens the system folder dialog, not a browser of CtrlGit's own"
            );
            assert!(!d.app.clone_repo_modal.is_open);
        },
    );
}

#[test]
fn e2e_a_picked_folder_outside_any_repository_is_reported() {
    run_isolated!(
        "e2e_a_picked_folder_outside_any_repository_is_reported",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let plain = area.join("not-a-repository");
            std::fs::create_dir_all(&plain).expect("create plain folder");

            d.app
                .folder_pick_tx
                .send(plain.clone())
                .expect("send picked folder");
            d.run_until("the status about the plain folder", |app| {
                app.status_message.as_ref().is_some_and(|(status, _)| {
                    status.starts_with("Not opened: not-a-repository is not a Git repository (")
                })
            });
        },
    );
}

#[test]
fn e2e_a_repository_that_no_longer_exists_is_forgotten() {
    run_isolated!(
        "e2e_a_repository_that_no_longer_exists_is_forgotten",
        |area| {
            let repo = fixture_repo(area);
            let gone = area.join("gone");
            let other = area.join("other");
            for path in [&gone, &other] {
                fs::create_dir_all(path).unwrap();
                git(path, &["init", "-q", "-b", "main"]);
            }
            let gone = canonical_path(&gone)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let other = canonical_path(&other)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| !app.is_refreshing);
            let current = d.app.repo_root.clone();
            d.app.config.ensure_repo_in_group(&other, None);
            d.app.config.ensure_repo_in_group(&gone, None);
            fs::remove_dir_all(&gone).unwrap();
            let listed = |app: &CtrlGitApp, path: &str| {
                app.config.recent_repos.iter().any(|p| p == path)
                    || app
                        .config
                        .repo_groups
                        .iter()
                        .any(|g| g.repos.iter().any(|p| p == path))
            };

            // Opening it removes it and keeps the repository that is open.
            d.app.open_repository(gone.clone());
            assert!(
                !listed(&d.app, &gone),
                "the missing repository left the list"
            );
            assert_eq!(d.app.repo_root, current, "the open repository stays");
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|m| m.0.clone())
                .unwrap_or_default();
            assert!(status.contains("no longer a Git repository"), "{status}");

            // When the open repository is gone too, the first listed one that exists opens.
            d.app.config.ensure_repo_in_group(&gone, None);
            d.app.config.remove_repo(&current);
            // No git the app started still runs in the folder, or on Windows it cannot be deleted:
            // the reads `settle` waits for (the signatures' check of the rows drawn, …), and a
            // periodic refresh that the frames stepped meanwhile may have started. No frame runs
            // after the wait, so nothing new starts before the deletion.
            d.settle();
            d.run_until("no git to run in the folder", |app| {
                !app.is_refreshing && !reading_in_background(app)
            });
            fs::remove_dir_all(&current).unwrap();
            d.app.open_repository(gone.clone());
            // What the fallback runs is looked at first, on a thread.
            d.settle();
            assert_eq!(
                d.app.repo_root, other,
                "falls back to a repository that exists"
            );
            assert!(!listed(&d.app, &gone));
        },
    );
}

/// A repository given on the command line, or whose folder CtrlGit is started in, is a
/// repository opened: it enters *Recent* and a category, as one opened from the window (0.34
/// plan, phase 8). One only reopened as the last one does not come back once taken off the list.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_open__e2e_a_repository_given_at_start_enters_the_recent_ones() {
    run_isolated!(
        "repo_open__e2e_a_repository_given_at_start_enters_the_recent_ones",
        |area| {
            let repo = canonical_path(&fixture_repo(area)).unwrap();
            let name = repo.to_string_lossy().into_owned();
            let mut config = CtrlGitConfig {
                recent_repos: (0..15).map(|n| format!("/nowhere/{n}")).collect(),
                ..Default::default()
            };
            // The last one, as a version that did not list it left the file.
            config.last_opened_repo = Some(name.clone());
            let ctx = egui::Context::default();
            let app = CtrlGitApp::started(&ctx, Some(repo.clone()), config);
            assert_eq!(app.repo_root, name);
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.recent_repos.first(), Some(&name));
            assert_eq!(saved.recent_repos.len(), 15);
            assert!(saved.repo_groups.iter().any(|g| g.repos.contains(&name)));
            drop(app);

            // Cleared from the list, then reopened at the next start: not listed again.
            let mut config = saved;
            config.recent_repos.clear();
            config.repo_groups.clear();
            let app = CtrlGitApp::started(&ctx, None, config);
            assert_eq!(app.repo_root, name);
            assert!(app.config.recent_repos.is_empty());
        }
    );
}

#[test]
fn e2e_startup_reopens_the_last_opened_repository() {
    run_isolated!("e2e_startup_reopens_the_last_opened_repository", |area| {
        let repo = fixture_repo(area);
        let other = area.join("other");
        fs::create_dir_all(&other).unwrap();
        git(&other, &["init", "-q", "-b", "main"]);
        let other = canonical_path(&other)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let mut d = Driver::open(&repo);
        d.app.open_repository(other.clone());
        d.settle();
        // Started, once what the repository runs has been looked at (on a thread).
        let start = |config| {
            let mut app = CtrlGitApp::from_context(&egui::Context::default(), None, config);
            let deadline = std::time::Instant::now() + Duration::from_secs(20);
            while app.trust_check.is_some() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
                app.take_trust_check();
            }
            app
        };

        // Started without a path, the app opens the repository saved on the last switch.
        let saved = ctrlgit_core::config::load_config();
        assert_eq!(saved.last_opened_repo.as_deref(), Some(other.as_str()));
        assert_eq!(start(saved).repo_root, other);

        // One that is no longer a repository is skipped.
        fs::remove_dir_all(Path::new(&other).join(".git")).unwrap();
        assert_ne!(start(ctrlgit_core::config::load_config()).repo_root, other);
    });
}

#[test]
fn e2e_startup_reopens_the_tabs_and_says_which_are_gone() {
    run_isolated!(
        "e2e_startup_reopens_the_tabs_and_says_which_are_gone",
        |area| {
            let repo = fixture_repo(area);
            let new_repo = |name: &str| {
                let path = area.join(name);
                fs::create_dir_all(&path).unwrap();
                git(&path, &["init", "-q", "-b", "main"]);
                canonical_path(&path)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            };
            let (second, third) = (new_repo("second"), new_repo("third"));
            let first = canonical_path(&repo)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let mut d = Driver::open(&repo);
            d.app.open_repository(second.clone());
            d.settle();
            d.app.open_repository(third.clone());
            d.settle();
            d.app.switch_to_repo_tab(1);
            d.settle();
            let start = |config| {
                let mut app = CtrlGitApp::from_context(&egui::Context::default(), None, config);
                let deadline = std::time::Instant::now() + Duration::from_secs(20);
                while app.trust_check.is_some() && std::time::Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                    app.take_trust_check();
                }
                app
            };

            // The tabs come back in their order, with the one shown last shown again.
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(
                saved.open_repo_tabs,
                [first.clone(), second.clone(), third.clone()]
            );
            let app = start(saved);
            assert_eq!(
                app.open_repo_tabs,
                [first.clone(), second.clone(), third.clone()]
            );
            assert_eq!(app.repo_root, second);

            // Closing a tab that is not shown is kept too.
            d.app.close_repo_tab(0);
            d.settle();
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.open_repo_tabs, [second.clone(), third.clone()]);

            // A repository gone since is skipped, and the status bar says which.
            fs::remove_dir_all(Path::new(&third).join(".git")).unwrap();
            let app = start(ctrlgit_core::config::load_config());
            assert_eq!(app.open_repo_tabs, std::slice::from_ref(&second));
            let status = app.status_message.as_ref().map(|(m, _)| m.clone());
            assert!(
                status.as_deref().is_some_and(|m| m.contains(&third)),
                "{status:?}"
            );

            // Turned off in Settings, only the last repository opens.
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("\u{E30C} Filter settings...");
            d.type_text("reopen");
            d.click_label("Reopen tabs at startup");
            assert!(!d.app.config.reopen_tabs_at_startup);
            let saved = ctrlgit_core::config::load_config();
            assert!(!saved.reopen_tabs_at_startup);
            git(Path::new(&third), &["init", "-q", "-b", "main"]);
            let app = start(saved);
            assert_eq!(app.open_repo_tabs, std::slice::from_ref(&second));
            assert_eq!(app.repo_root, second);
        }
    );
}

/// A folder dragged onto the window opens its repository, and so does a folder
/// given on the command line, as Explorer's *Open in CtrlGit* gives it.
#[test]
fn e2e_a_folder_dropped_on_the_window_opens_its_repository() {
    run_isolated!(
        "e2e_a_folder_dropped_on_the_window_opens_its_repository",
        |area| {
            let repo = fixture_repo(area);
            let new_repo = |name: &str| {
                let path = area.join(name);
                fs::create_dir_all(path.join("sub")).unwrap();
                git(&path, &["init", "-q", "-b", "main"]);
                path
            };
            let canonical =
                |path: &Path| canonical_path(path).unwrap().to_string_lossy().into_owned();
            let (second, third) = (new_repo("second"), new_repo("third"));
            let plain = area.join("plain");
            fs::create_dir_all(&plain).unwrap();
            let mut d = Driver::open(&repo);

            // While it is dragged over the window, the window says what a drop does.
            d.step_with(Vec::new(), |input| {
                input.hovered_files = vec![egui::HoveredFile {
                    path: Some(second.clone()),
                    ..Default::default()
                }];
            });
            assert!(
                d.has("Drop a folder to open it as a repository"),
                "{:?}",
                d.visible_labels()
            );

            // A subfolder opens its repository; a folder in none and a file are named.
            d.drop_paths(&[second.join("sub"), plain.clone(), repo.join("a.txt")]);
            d.settle();
            assert_eq!(d.app.repo_root, canonical(&second));
            assert_eq!(d.app.open_repo_tabs.len(), 2);
            let status = d.app.status_message.as_ref().map(|(m, _)| m.clone());
            assert!(
                status
                    .as_deref()
                    .is_some_and(|m| m.starts_with("Not opened: ")
                        && m.contains("plain")
                        && m.contains("a.txt")),
                "{status:?}"
            );
            assert!(!d.has("Drop a folder to open it as a repository"));

            // Several folders: each is a tab, the first one is shown.
            d.drop_paths(&[repo.clone(), third.clone()]);
            d.settle();
            assert_eq!(d.app.repo_root, canonical(&repo));
            assert_eq!(
                d.app.open_repo_tabs,
                [canonical(&repo), canonical(&second), canonical(&third)]
            );

            // `ctrlgit <subfolder>` opens the repository the folder is in.
            let app = CtrlGitApp::started(
                &egui::Context::default(),
                Some(third.join("sub")),
                CtrlGitConfig::default(),
            );
            assert_eq!(app.repo_root, canonical(&third));
        }
    );
}

#[test]
fn e2e_quitting_asks_while_git_runs_or_work_is_unsaved() {
    run_isolated!(
        "e2e_quitting_asks_while_git_runs_or_work_is_unsaved",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            // Nothing to lose: the window closes.
            d.app.handle_close_request(&d.ctx.clone(), true);
            assert!(d.app.prompt_modal.is_none());

            // An edited operation message goes to the previous ones, with no question.
            d.app.inspector_state.operation_summary = "Edited".into();
            d.app.handle_close_request(&d.ctx.clone(), true);
            assert!(d.app.prompt_modal.is_none());

            // Too long for them, it would be lost.
            d.app.inspector_state.operation_summary = "x".repeat(64 * 1024 + 1);
            d.app.handle_close_request(&d.ctx.clone(), true);
            match &d.app.prompt_modal {
                Some(PromptModal::LeaveConfirm {
                    target: LeaveTarget::Quit,
                    reasons,
                    running: false,
                }) => {
                    assert!(
                        reasons.iter().any(|r| r.contains("commit message")),
                        "{reasons:?}"
                    );
                }
                other => panic!("expected the quit question, got {}", other.is_some()),
            }
            d.settle();
            d.click_label("Stay (Esc)");
            assert!(!d.app.quit_confirmed);
            d.app.inspector_state.operation_summary = "Edited".into();

            // A Git command still running: quitting can wait for it.
            d.app
                .git_actions
                .insert(d.app.repo_root.clone(), "Interactive rebase".into());
            d.app.handle_close_request(&d.ctx.clone(), true);
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::LeaveConfirm { running: true, .. })
            ));
            d.settle();
            assert!(d.has("Quit CtrlGit?"), "{:?}", d.visible_labels());
            d.click_label("Quit when finished");
            assert!(d.app.quit_when_idle && !d.app.quit_confirmed);
            d.settle();
            assert!(!d.app.quit_confirmed, "still running");
            d.app.git_actions.clear();
            d.settle();
            assert!(d.app.quit_confirmed, "quits once the command is done");
        },
    );
}

#[test]
fn e2e_a_result_from_a_repository_left_meanwhile_stays_there() {
    run_isolated!(
        "e2e_a_result_from_a_repository_left_meanwhile_stays_there",
        |area| {
            let repo = fixture_repo(area);
            let elsewhere = area.join("elsewhere");
            let mut d = Driver::open(&repo);
            d.app
                .git_actions
                .insert(elsewhere.to_string_lossy().into_owned(), "Push".into());
            d.app
                .git_action_tx
                .send((
                    elsewhere.to_string_lossy().into_owned(),
                    "Push".into(),
                    Err("! [rejected] main -> main (non-fast-forward)".into()),
                    Some(Vec::new()),
                ))
                .expect("send the push result");
            d.settle();
            assert!(
                d.app.prompt_modal.is_none(),
                "no force push offered for this repository"
            );
            assert!(d.app.git_actions.is_empty());
            let status = status_text(&d.app);
            assert!(status.contains("Push failed in elsewhere"), "{status}");
        },
    );
}

#[test]
fn e2e_multi_repo_tabs_switching_and_management() {
    run_isolated!("e2e_multi_repo_tabs_switching_and_management", |area| {
        let repo1 = fixture_repo(area);
        let mut d = Driver::open(&repo1);
        d.settle();

        // 1. Initial state: exactly 1 tab open for repo1
        assert_eq!(d.app.open_repo_tabs.len(), 1);
        let repo1_canonical = canonical_path(&repo1)
            .unwrap()
            .to_string_lossy()
            .to_string();
        assert_eq!(d.app.open_repo_tabs[0], repo1_canonical);
        assert_eq!(d.app.repo_root, repo1_canonical);

        // 2. Create second repository repo2
        let repo2 = area.join("second_repo");
        fs::create_dir_all(&repo2).unwrap();
        git(&repo2, &["init", "-b", "main"]);
        git(&repo2, &["config", "user.name", "Test User"]);
        git(&repo2, &["config", "user.email", "test@example.com"]);
        fs::write(repo2.join("second.txt"), "hello repo 2\n").unwrap();
        git(&repo2, &["add", "second.txt"]);
        git(&repo2, &["commit", "-m", "second repo initial commit"]);

        let repo2_canonical = canonical_path(&repo2)
            .unwrap()
            .to_string_lossy()
            .to_string();

        // 3. Open second repository
        d.app.open_repository_now(repo2_canonical.clone());
        d.settle();

        // Both tabs should now be open!
        assert_eq!(d.app.open_repo_tabs.len(), 2);
        assert_eq!(d.app.open_repo_tabs[0], repo1_canonical);
        assert_eq!(d.app.open_repo_tabs[1], repo2_canonical);
        assert_eq!(d.app.repo_root, repo2_canonical);

        // 4. Test cycling to next tab (Ctrl+Tab)
        d.app.next_repo_tab();
        d.settle();
        assert_eq!(d.app.repo_root, repo1_canonical);

        // 5. Test cycling to prev tab (Ctrl+Shift+Tab)
        d.app.prev_repo_tab();
        d.settle();
        assert_eq!(d.app.repo_root, repo2_canonical);

        // 6. Test Command Palette tabs commands
        d.app.execute_palette_command(PaletteCommand::NextRepoTab);
        d.settle();
        assert_eq!(d.app.repo_root, repo1_canonical);

        d.app.execute_palette_command(PaletteCommand::PrevRepoTab);
        d.settle();
        assert_eq!(d.app.repo_root, repo2_canonical);

        // 7. Test closing active tab
        d.app.execute_palette_command(PaletteCommand::CloseRepoTab);
        d.settle();
        assert_eq!(d.app.open_repo_tabs.len(), 1);
        assert_eq!(d.app.open_repo_tabs[0], repo1_canonical);
        assert_eq!(d.app.repo_root, repo1_canonical);
    });
}

#[test]
fn e2e_what_a_repository_hides_comes_back_with_it_in_another_tab_and_after_a_restart() {
    run_isolated!(
        "e2e_what_a_repository_hides_comes_back_with_it_in_another_tab_and_after_a_restart",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "hidden", "hidden.txt");
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(
                &other,
                &["commit", "-q", "--allow-empty", "-m", "other base"],
            );
            let other = canonical_path(&other).expect("canonicalize second repository");
            let shows = |subject: &'static str| {
                move |app: &CtrlGitApp| {
                    app.repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.iter().any(|row| row.subject == subject))
                }
            };

            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
            d.run_until("the branch to be hidden", |app| {
                !app.is_refreshing && !shows("hidden work")(app)
            });
            // The app's own spelling of the folder: on Windows it can differ from the fixture's.
            let root = d.app.repo_root.clone();
            assert_eq!(d.app.config.graph_hidden_refs[&root].branches, ["hidden"]);

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository", |app| {
                !app.is_refreshing && shows("other base")(app)
            });
            assert!(
                d.app.muted_branches.is_empty(),
                "the other repository hides nothing"
            );

            // Back from the cache: still hidden, and the banner says so.
            d.app.open_repository(root.clone());
            assert!(d.app.muted_branches.contains("hidden"));
            d.run_until("the first repository", |app| {
                !app.is_refreshing && shows("second")(app)
            });
            assert!(!shows("hidden work")(&d.app));
            d.settle();
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.contains("Elements hidden in graph: 1 branch"))
            );

            // Shown again and saved: a restart shows it.
            d.click_label(crate::app::SHOW_ALL_HIDDEN);
            d.run_until("everything shown", |app| {
                !app.is_refreshing && shows("hidden work")(app)
            });
            assert!(!d.app.config.graph_hidden_refs.contains_key(&root));

            // Hidden again, then a restart with the saved configuration.
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
            d.run_until("hidden again", |app| {
                !app.is_refreshing && !shows("hidden work")(app)
            });
            let config = d.app.config.clone();
            let mut d = Driver::open_with_config(&repo, config);
            d.run_until("the restart", |app| {
                !app.is_refreshing && shows("second")(app)
            });
            assert!(d.app.muted_branches.contains("hidden"));
            assert!(!shows("hidden work")(&d.app), "hidden from the first read");
        },
    );
}

#[test]
fn e2e_each_repository_keeps_its_own_searches_drafts_and_comparison() {
    run_isolated!(
        "e2e_each_repository_keeps_its_own_searches_drafts_and_comparison",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            fs::write(other.join("o.txt"), "other\n").expect("write o.txt");
            git(&other, &["add", "-A"]);
            git(&other, &["commit", "-qm", "other base"]);
            let other = canonical_path(&other).expect("canonicalize second repository");

            let mut d = Driver::open(&repo);
            d.run_until("the first repository to load", |app| !app.is_refreshing);
            d.app.search_query = "ciao".to_string();
            d.app.graph_search_open = true;
            d.app.sidebar_state.refs_filter = "feat".to_string();
            d.app.sidebar_state.files_filter = "src".to_string();
            d.app.sidebar_state.repos_filter = "work".to_string();
            d.app.inspector_state.commit_message = "summary of the first".to_string();
            d.app.inspector_state.commit_description = "body of the first".to_string();
            d.app.inspector_state.signoff = true;
            d.app.compare_base = "first-base".to_string();
            d.app.compare_files_filter = "lib".to_string();
            d.app.reflog_state.filter = "reset".to_string();
            d.app.reflog_state.selected_ref = "main".to_string();
            d.app
                .file_encodings
                .insert("a.txt".to_string(), "windows-1252".to_string());
            d.app.editor_view.find.query = "needle".to_string();
            d.app.active_tab = AppTab::Compare;

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.settle();
            d.run_until("the second repository to load", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 1)
            });
            assert_eq!(d.app.search_query, "", "the search stayed behind");
            assert!(!d.app.graph_search_open);
            assert_eq!(d.app.sidebar_state.refs_filter, "");
            assert_eq!(d.app.sidebar_state.files_filter, "");
            assert_eq!(
                d.app.sidebar_state.repos_filter, "work",
                "it lists every repository"
            );
            assert_eq!(
                d.app.inspector_state.commit_message, "",
                "the draft stayed behind"
            );
            assert_eq!(d.app.inspector_state.commit_description, "");
            assert!(!d.app.inspector_state.signoff);
            assert_eq!(
                d.app.compare_base, "HEAD~1",
                "the other repository's refs stayed behind"
            );
            assert_eq!(d.app.compare_files_filter, "");
            assert_eq!(d.app.reflog_state.filter, "");
            assert_eq!(d.app.reflog_state.selected_ref, "HEAD");
            assert!(
                d.app.file_encodings.is_empty(),
                "paths are relative to a repository"
            );
            assert_eq!(d.app.editor_view.find.query, "");
            assert_eq!(d.app.active_tab, AppTab::Graph);

            d.app.search_query = "hello".to_string();
            d.app.graph_search_open = true;
            d.app.inspector_state.commit_message = "summary of the second".to_string();

            d.app.open_repository(repo.to_string_lossy().into_owned());
            assert_eq!(d.app.search_query, "ciao", "its own search is back");
            assert!(d.app.graph_search_open);
            assert_eq!(d.app.sidebar_state.refs_filter, "feat");
            assert_eq!(d.app.sidebar_state.files_filter, "src");
            assert_eq!(d.app.inspector_state.commit_message, "summary of the first");
            assert_eq!(
                d.app.inspector_state.commit_description,
                "body of the first"
            );
            assert!(d.app.inspector_state.signoff);
            assert_eq!(d.app.compare_base, "first-base");
            assert_eq!(d.app.compare_files_filter, "lib");
            assert_eq!(d.app.reflog_state.filter, "reset");
            assert_eq!(d.app.reflog_state.selected_ref, "main");
            assert_eq!(
                d.app.file_encodings.get("a.txt").map(String::as_str),
                Some("windows-1252")
            );
            assert_eq!(d.app.active_tab, AppTab::Compare);

            d.app.open_repository(other.to_string_lossy().into_owned());
            assert_eq!(d.app.search_query, "hello");
            assert_eq!(
                d.app.inspector_state.commit_message,
                "summary of the second"
            );
        },
    );
}

#[test]
fn e2e_a_repository_left_filtered_is_read_filtered_on_the_way_back() {
    run_isolated!(
        "e2e_a_repository_left_filtered_is_read_filtered_on_the_way_back",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            fs::write(other.join("o.txt"), "other\n").expect("write o.txt");
            git(&other, &["add", "-A"]);
            git(&other, &["commit", "-qm", "other base"]);
            let other = canonical_path(&other).expect("canonicalize second repository");

            let mut d = Driver::open(&repo);
            d.run_until("the first repository to load", |app| !app.is_refreshing);
            let everything = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .len();
            let subject = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .iter()
                .find(|row| row.hash != "WORKTREE")
                .expect("a commit")
                .subject
                .clone();
            d.app.search_query = subject.clone();
            d.app.graph_search_open = true;
            d.app.graph_search_filter = true;
            d.app.take_the_search_typed();
            d.app.refresh_state();
            d.run_until("the filtered history", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.len() < everything)
            });
            let filtered = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .len();

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.settle();
            d.run_until("the second repository to load", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 1)
            });
            assert!(
                !d.app.graph_filter_active(),
                "the second one is not filtered"
            );

            d.app.open_repository(repo.to_string_lossy().into_owned());
            d.run_until("the first repository again, filtered", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.len() == filtered)
            });
            assert!(d.app.graph_filter_active());
        },
    );
}

/// A local job waits for the Git action running in its repository instead of running beside
/// it: two git commands that write would collide on `index.lock`.
#[test]
fn e2e_a_local_job_waits_for_the_write_running_in_its_repository() {
    run_isolated!(
        "e2e_a_local_job_waits_for_the_write_running_in_its_repository",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            // A write of CtrlGit's in progress (a pull, a push): it holds the repository.
            let lock = d.app.repo_work.locks.of(&d.app.repo_root);
            let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
            let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
            let holder = std::thread::spawn(move || {
                let _writing = repo_work::hold(&lock);
                held_tx.send(()).unwrap();
                let _ = release_rx.recv();
            });
            held_rx.recv().unwrap();

            let file = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.working.unstaged.iter().find(|f| f.path == "dir/b.txt"))
                .cloned()
                .expect("dir/b.txt changed");
            d.app.queue_local_job("Staging", None, move |root| {
                ctrlgit_core::ops::stage_files(root, std::slice::from_ref(&file.path))
                    .map(|_| "Staged".to_string())
                    .map_err(|e| e.to_string())
            });
            for _ in 0..20 {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!is_staged(&repo, "dir/b.txt"), "the job waits");
            assert_eq!(d.app.local_jobs_pending, 1);
            // An old lock there: a git of CtrlGit's may be the one that holds it.
            let lock = repo.join(".git/index.lock");
            leave_old_lock(&lock);
            let error = format!("fatal: Unable to create '{}': File exists.", lock.display());
            assert!(
                !d.app.offer_stale_lock_removal(&error),
                "no lock is offered for removal while CtrlGit writes"
            );
            fs::remove_file(&lock).unwrap();

            release_tx.send(()).unwrap();
            holder.join().unwrap();
            d.run_until("the job to run", |app| app.local_jobs_pending == 0);
            assert!(is_staged(&repo, "dir/b.txt"));
        },
    );
}

/// A repository asked for while another is still being looked at: the first one's answer, come
/// later, opens nothing and asks nothing.
#[test]
fn e2e_a_repository_left_before_it_was_looked_at_does_not_open_later() {
    run_isolated!(
        "e2e_a_repository_left_before_it_was_looked_at_does_not_open_later",
        |area| {
            let repo = fixture_repo(area);
            let risky = area.join("risky");
            fs::create_dir_all(&risky).expect("risky repository");
            git(&risky, &["init", "-q", "-b", "main"]);
            git(&risky, &["config", "core.fsmonitor", "touch never"]);
            let mut d = Driver::open(&repo);
            let first = d.app.repo_root.clone();

            d.app.open_repository(risky.display().to_string());
            assert!(d.app.trust_check.is_some(), "being looked at");
            // Back to the open one before the answer.
            d.app.open_repository(first.clone());
            assert!(d.app.trust_check.is_none(), "the question is dropped");
            d.settle();
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "nothing is asked");
            assert_eq!(d.app.repo_root, first);
            assert_eq!(d.app.reads_pending, 0);
        },
    );
}

/// With no repository Compare and Reflog show the first screen, as the Graph tab does, and ask
/// git nothing: they started git in no folder and showed its error in red, with a *Try Again*
/// that could not work; the terminal drawer is off, and says why (interface review of 0.33, F1).
#[test]
fn repo_first_screen__e2e_compare_reflog_and_terminal_start_no_git_without_a_repository() {
    run_isolated!(
        "repo_first_screen__e2e_compare_reflog_and_terminal_start_no_git_without_a_repository",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.repo_state = None;
            d.app.repo_root.clear();
            d.settle();
            let before = last_git_command_id();

            // The Reflog's key, then the tabs.
            d.key(Key::H, Modifiers::COMMAND);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Reflog);
            assert!(d.has("No repository open"), "{:?}", d.visible_labels());
            d.click_label("Graph");
            for tab in ["Compare", "Reflog"] {
                d.click_label(tab);
                d.settle();
                assert!(
                    d.has("No repository open"),
                    "{tab}: {:?}",
                    d.visible_labels()
                );
                assert!(d.has("Open a Repository…"), "{tab}");
            }
            assert_eq!(
                PaletteCommand::ToggleTerminal.unavailable(&d.app.palette_context()),
                Some(crate::modals::command_palette::NO_REPO)
            );
            // No tab yet: New Tab says the first screen is shown, not that a new tab is.
            assert_eq!(
                PaletteCommand::NewTab.unavailable(&d.app.palette_context()),
                Some(crate::app::FIRST_SCREEN_SHOWN)
            );
            d.key(Key::T, Modifiers::COMMAND);
            d.settle();
            assert_eq!(status_text(&d.app), crate::app::FIRST_SCREEN_SHOWN);
            let terminal = d
                .widgets
                .iter()
                .filter(|w| w.label == "Terminal")
                .max_by(|a, b| a.center.y.total_cmp(&b.center.y))
                .map(|w| (w.center, w.disabled))
                .expect("the status bar's Terminal");
            assert!(
                terminal.1,
                "the terminal drawer is off without a repository"
            );
            d.click(terminal.0);
            d.settle();
            assert!(!d.app.terminal_state.is_open);
            assert!(!d.has_text_starting_with("Could not compare"));
            let elsewhere: Vec<String> = ctrlgit_core::get_git_command_log()
                .into_iter()
                .filter(|entry| entry.id > before && Path::new(&entry.repo_path) != repo)
                .map(|entry| format!("{} in '{}'", entry.command, entry.repo_path))
                .collect();
            assert_eq!(elsewhere, Vec::<String>::new());
        },
    );
}

/// With no repository the window says what to do, and its toolbar offers nothing that could
/// only fail.
#[test]
fn e2e_the_window_without_a_repository_offers_to_open_one() {
    run_isolated!(
        "e2e_the_window_without_a_repository_offers_to_open_one",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.repo_state = None;
            d.app.repo_root.clear();
            d.settle();

            assert!(d.has("No repository open"), "{:?}", d.visible_labels());
            assert!(d.has("Open a Repository…"));
            assert_eq!(d.layout_problems(), Vec::<String>::new());

            // The toolbar is there, dimmed: a click on it asks for nothing.
            d.click_label("Branch");
            assert!(
                d.app.prompt_modal.is_none(),
                "no branch without a repository"
            );

            d.click_label("Clone a Repository…");
            assert!(d.app.clone_repo_modal.is_open);
        }
    );
}

/// A confirmation answers for the repository it was asked in: while it is open a dropped folder
/// and Ctrl+Tab change nothing, and a repository opened anyway takes the confirmation away
/// (review 2026-11-16, A4 and M27).
#[test]
fn e2e_a_destructive_confirmation_never_acts_on_another_repository() {
    run_isolated!(
        "e2e_a_destructive_confirmation_never_acts_on_another_repository",
        |area| {
            let first = fixture_repo(area);
            let second_area = area.join("b");
            fs::create_dir_all(&second_area).unwrap();
            let second = fixture_repo(&second_area);
            let canonical =
                |path: &Path| canonical_path(path).unwrap().to_string_lossy().into_owned();
            let mut d = Driver::open(&first);
            // The second repository opened once in the session, so it would open at once.
            d.app.open_repository(canonical(&second));
            d.run_until("the second repository", |app| {
                app.repo_root == canonical(&second) && app.repo_state.is_some()
            });
            d.app.open_repository(canonical(&first));
            d.run_until("back to the first", |app| {
                app.repo_root == canonical(&first) && app.repo_state.is_some()
            });
            d.settle_until_still();

            d.app.request_destructive(DestructiveAction::DiscardAll {
                operation: None,
                repositories: Vec::new(),
            });
            d.settle();
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm { .. })
            ));
            d.drop_paths(std::slice::from_ref(&second));
            d.settle();
            assert_eq!(d.app.repo_root, canonical(&first), "the drop switched");
            d.key(Key::Tab, Modifiers::CTRL);
            d.settle();
            assert_eq!(d.app.repo_root, canonical(&first), "Ctrl+Tab switched");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm { .. })
            ));

            // Opened anyway (a path the code takes without a key): the question goes with it.
            d.app.open_repository_now(canonical(&second));
            d.settle();
            assert_eq!(d.app.repo_root, canonical(&second));
            assert!(
                d.app.prompt_modal.is_none(),
                "the first repository's confirmation stayed over the second"
            );
            assert_eq!(
                fs::read_to_string(second.join("dir/b.txt")).unwrap(),
                "bee changed\n",
                "the second repository's change is still there"
            );
        }
    );
}

/// A folder given at startup that is not there is said, not replaced by another repository
/// without a word (review 2026-11-16, M17).
#[test]
fn e2e_a_folder_given_at_startup_that_is_not_there_is_said() {
    run_isolated!(
        "e2e_a_folder_given_at_startup_that_is_not_there_is_said",
        |area| {
            let missing = area.join("not-mounted");
            let app = CtrlGitApp::started(
                &egui::Context::default(),
                Some(missing.clone()),
                CtrlGitConfig::default(),
            );
            let status = app.status_message.as_ref().map(|(m, _)| m.clone());
            assert!(
                status.as_deref().is_some_and(
                    |m| m.starts_with("Not opened, not found: ") && m.contains("not-mounted")
                ),
                "{status:?}"
            );
        }
    );
}

/// The first start of a new installation, from a launcher (the current folder `/`) or a terminal
/// in a folder that holds no repository (the home folder): the first screen, with *Open*,
/// *Clone* and *Create*, no message in the status bar and no git run. The folder CtrlGit was
/// started in was opened as a repository: a graph of "HEAD" over "Working tree clean", the
/// status bar's "Repository refreshed", and fifteen git commands failing with "not a git
/// repository" at every refresh, 25 errors in the Git Console after fifteen seconds (Matteo,
/// 2026-12-01).
#[test]
fn e2e_a_first_start_outside_a_repository_shows_the_first_screen_and_runs_no_git() {
    run_isolated!(
        "e2e_a_first_start_outside_a_repository_shows_the_first_screen_and_runs_no_git",
        |area| {
            // The child runs this test alone: its current folder is its own to change.
            let folder = area.join("home-folder");
            fs::create_dir_all(&folder).unwrap();
            std::env::set_current_dir(&folder).unwrap();
            let before = last_git_command_id();

            let mut d = Driver::started_without_a_folder(test_config());
            d.settle();
            d.settle_until_still();

            assert_eq!(d.app.repo_root, "", "the start folder was opened");
            assert!(
                d.app.open_repo_tabs.is_empty(),
                "{:?}",
                d.app.open_repo_tabs
            );
            assert!(d.app.repo_state.is_none());
            assert!(!d.app.is_refreshing);
            assert_eq!(
                d.app.status_message.as_ref().map(|(m, _)| m.as_str()),
                None,
                "a message in the status bar"
            );
            let ran: Vec<String> = ctrlgit_core::get_git_command_log()
                .into_iter()
                .filter(|entry| entry.id > before)
                .map(|entry| format!("{} $ {}", entry.repo_path, entry.command))
                .collect();
            assert_eq!(ran, Vec::<String>::new(), "git ran with nothing open");

            assert!(d.has("No repository open"), "{:?}", d.visible_labels());
            for way_in in [
                "Open a Repository…",
                "Clone a Repository…",
                "Create a New Repository…",
            ] {
                assert!(d.has(way_in), "{way_in}: {:?}", d.visible_labels());
            }
            assert!(!d.has("Recent"), "no recent repositories on a first start");
            assert!(!d.has("HEAD"), "a branch in the top bar with no repository");
            assert_eq!(d.layout_problems(), Vec::<String>::new());

            // Each button opens its own tab of the repository window, as File and the palette.
            d.click_label("Create a New Repository…");
            assert!(d.app.clone_repo_modal.is_open);
            assert_eq!(
                d.app.clone_repo_modal.tab,
                crate::modals::clone_repo::RepoTab::Init
            );
            d.app.clone_repo_modal.is_open = false;
            d.settle();
            d.click_label("Clone a Repository…");
            assert!(d.app.clone_repo_modal.is_open);
            assert_eq!(
                d.app.clone_repo_modal.tab,
                crate::modals::clone_repo::RepoTab::Clone
            );
            d.app.clone_repo_modal.is_open = false;
            d.settle();
            d.click_label("File");
            d.click_label("Create New Repository…");
            assert!(d.app.clone_repo_modal.is_open);
            assert_eq!(
                d.app.clone_repo_modal.tab,
                crate::modals::clone_repo::RepoTab::Init
            );
            assert_eq!(
                Path::new(&d.app.clone_repo_modal.parent_dir_input),
                canonical_path(&folder).unwrap(),
                "a new repository goes where CtrlGit was started, in the home folder"
            );
            d.app.clone_repo_modal.is_open = false;
            d.settle();
            let context = d.app.palette_context();
            for command in [
                PaletteCommand::OpenRepo,
                PaletteCommand::CloneRepo,
                PaletteCommand::InitRepo,
            ] {
                assert_eq!(command.unavailable(&context), None, "{command:?}");
            }
            // The *Init* tab asked git's defaults on a thread (one `git config` in the temporary
            // folder); its command takes its id when it ends, so on a slow machine it could end
            // after the `before` below and count as the second start's (CI, Windows, 17/12/2026).
            d.run_until("the new repository's defaults read", |_| {
                ctrlgit_core::get_git_command_log()
                    .into_iter()
                    .any(|entry| {
                        entry.id > before && entry.command.starts_with("git config --includes")
                    })
            });

            // Started again from `/`, as a launcher does: the same.
            let root = folder.ancestors().last().unwrap().to_path_buf();
            if !root.join(".git").exists() {
                std::env::set_current_dir(&root).unwrap();
                let before = last_git_command_id();
                let app = CtrlGitApp::started(&egui::Context::default(), None, test_config());
                assert_eq!(app.repo_root, "", "{} was opened", root.display());
                // A clone or a new repository goes in the home folder, not in `/`.
                assert_eq!(app.default_clone_dir(), canonical_path(area).ok());
                assert_eq!(app.status_message.as_ref().map(|(m, _)| m.as_str()), None);
                assert_eq!(
                    ctrlgit_core::get_git_command_log()
                        .into_iter()
                        .filter(|entry| entry.id > before)
                        .map(|entry| entry.command)
                        .collect::<Vec<_>>(),
                    Vec::<String>::new()
                );
            }
            std::env::set_current_dir(area).unwrap();
        }
    );
}

/// A folder given at startup that holds no repository (Explorer's *Open in CtrlGit* on any
/// folder) is said and not opened, as a folder picked in File > Open Repository or dropped on the
/// window: it was opened as one, and every git there failed.
#[test]
fn e2e_a_folder_given_at_startup_outside_any_repository_is_said_and_not_opened() {
    run_isolated!(
        "e2e_a_folder_given_at_startup_outside_any_repository_is_said_and_not_opened",
        |area| {
            let folder = area.join("downloads");
            fs::create_dir_all(&folder).unwrap();
            // Started from a repository's folder (`cd repo && ctrlgit ~/Downloads`): the
            // repository there is not saved as an empty last repository, which the next start
            // took for one and showed the first screen in its place.
            let repo = fixture_repo(area);
            std::env::set_current_dir(&repo).unwrap();
            let shown = canonical_path(&folder)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let before = last_git_command_id();
            let app = CtrlGitApp::started(
                &egui::Context::default(),
                Some(folder.clone()),
                test_config(),
            );
            assert_eq!(app.repo_root, "", "the folder was opened");
            assert!(app.open_repo_tabs.is_empty(), "{:?}", app.open_repo_tabs);
            let status = app.status_message.as_ref().map(|(m, _)| m.clone());
            assert!(
                status.as_deref().is_some_and(|m| m
                    .starts_with("Not opened: downloads is not a Git repository (")
                    && m.contains(&*shown)),
                "{status:?}"
            );
            assert_eq!(
                ctrlgit_core::get_git_command_log()
                    .into_iter()
                    .filter(|entry| entry.id > before)
                    .map(|entry| entry.command)
                    .collect::<Vec<_>>(),
                Vec::<String>::new(),
                "git ran in a folder in no repository"
            );
            assert_eq!(app.config.last_opened_repo, None);
            std::env::set_current_dir(area).unwrap();
        }
    );
}

/// A bare repository given at startup, or picked in File > Open Repository, is not opened: git
/// refuses it where CtrlGit runs it (`safe.bareRepository=explicit`), and it opened half-read,
/// its graph shown by the in-process reader over "Working tree clean", the refusals only in the
/// Git Console (screen tests of 2026-12-01, defect 2). It is said, with what to do instead.
#[test]
fn e2e_a_bare_repository_given_at_startup_is_said_and_not_opened() {
    run_isolated!(
        "e2e_a_bare_repository_given_at_startup_is_said_and_not_opened",
        |area| {
            let bare = area.join("server.git");
            fs::create_dir_all(&bare).unwrap();
            git(&bare, &["init", "-q", "--bare", "-b", "main"]);
            let bare = fs::canonicalize(&bare).unwrap();
            let shown = bare.to_string_lossy().into_owned();

            let mut app = CtrlGitApp::started(
                &egui::Context::default(),
                Some(bare.clone()),
                CtrlGitConfig::default(),
            );
            // Nothing else to open: the first screen, never the folder CtrlGit started in.
            assert_eq!(
                app.repo_root, "",
                "the bare repository or another folder was opened"
            );
            assert!(
                !app.open_repo_tabs.contains(&shown),
                "{:?}",
                app.open_repo_tabs
            );
            let status = app.status_message.as_ref().map(|(m, _)| m.clone());
            assert!(
                status
                    .as_deref()
                    .is_some_and(|m| m.starts_with("Not opened: ")
                        && m.contains("server.git")
                        && m.contains("bare repository")
                        && m.contains("Clone")),
                "{status:?}"
            );

            app.status_message = None;
            app.open_picked_folder(&bare);
            assert_ne!(app.repo_root, shown);
            let status = app.status_message.as_ref().map(|(m, _)| m.clone());
            assert!(
                status
                    .as_deref()
                    .is_some_and(|m| m.starts_with("Not opened: ")
                        && m.contains("bare repository")),
                "{status:?}"
            );
        }
    );
}

/// A folder given at startup whose `.git` is a link that leads nowhere, or a file that names no
/// Git folder, asks *Trust This Repository?* with its settings said not read, as an empty `.git`
/// folder does: it opened half-read without a question (screen tests of 2026-12-01, defect 3).
#[cfg(unix)]
#[test]
fn e2e_a_dot_git_that_leads_nowhere_asks_before_opening() {
    run_isolated!(
        "e2e_a_dot_git_that_leads_nowhere_asks_before_opening",
        |area| {
            for name in ["dangling", "gitfile"] {
                let x = area.join(name);
                fs::create_dir_all(&x).unwrap();
                if name == "dangling" {
                    std::os::unix::fs::symlink("nowhere", x.join(".git")).unwrap();
                } else {
                    fs::write(x.join(".git"), "gitdir: nowhere\n").unwrap();
                }
                let x = fs::canonicalize(&x).unwrap();
                let mut app = CtrlGitApp::started(
                    &egui::Context::default(),
                    Some(x.clone()),
                    CtrlGitConfig::default(),
                );
                assert_ne!(app.repo_root, x.to_string_lossy(), "{name}: opened unasked");
                let asked = match &app.prompt_modal {
                    Some(PromptModal::TrustRepository { path, commands, .. }) => {
                        *path == x.to_string_lossy()
                            && commands
                                .iter()
                                .any(|c| c.command.contains("could not be read"))
                    }
                    _ => false,
                };
                assert!(asked, "{name}: no question naming its settings not read");
                // *Trust and Open* opens it, as a trusted empty `.git` folder: never "no longer
                // a Git repository" for a link that is there.
                let Some(PromptModal::TrustRepository { key, .. }) = app.prompt_modal.take() else {
                    unreachable!()
                };
                app.config.trusted_repositories.push(key);
                app.open_repository_now(x.to_string_lossy().into_owned());
                assert_eq!(
                    app.repo_root,
                    x.to_string_lossy(),
                    "{name}: not opened once trusted"
                );
            }
        }
    );
}

/// A trusted folder whose `.git` is a link that leads nowhere keeps its tab and is the last
/// repository at the next start, as a trusted empty `.git` folder: `Path::exists` follows the
/// link, and the tab was dropped as "no longer a Git repository" (review of the merge of the
/// screen-test fixes of 2026-12-01).
#[cfg(unix)]
#[test]
fn e2e_a_trusted_dot_git_that_leads_nowhere_keeps_its_tab_at_the_next_start() {
    run_isolated!(
        "e2e_a_trusted_dot_git_that_leads_nowhere_keeps_its_tab_at_the_next_start",
        |area| {
            let other = fixture_repo(area);
            let other = fs::canonicalize(&other)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let x = area.join("dangling");
            fs::create_dir_all(&x).unwrap();
            std::os::unix::fs::symlink("nowhere", x.join(".git")).unwrap();
            let x = fs::canonicalize(&x).unwrap().to_string_lossy().into_owned();
            let key = ctrlgit_core::trust::trust_key(&x).expect("asked about");
            let config = CtrlGitConfig {
                trusted_repositories: vec![key],
                open_repo_tabs: vec![other.clone()],
                reopen_tabs_at_startup: true,
                ..CtrlGitConfig::default()
            };

            let first =
                CtrlGitApp::started(&egui::Context::default(), Some(x.clone().into()), config);
            assert_eq!(first.repo_root, x, "trusted, it opens");
            assert_eq!(first.config.open_repo_tabs, [other.clone(), x.clone()]);
            assert_eq!(first.config.last_opened_repo.as_deref(), Some(x.as_str()));

            let again = CtrlGitApp::started(&egui::Context::default(), None, first.config.clone());
            assert_eq!(again.repo_root, x, "the last repository at the next start");
            assert_eq!(again.open_repo_tabs, [other, x]);
            let status = again.status_message.as_ref().map(|(m, _)| m.clone());
            assert!(
                !status.is_some_and(|m| m.contains("no longer a Git repository")),
                "its tab was dropped"
            );
        }
    );
}

/// A repository's `.git` (or a folder in it) given at startup opens its working tree, through
/// the trust question that working tree asks: it opened as a repository of its own, with no
/// question, and git there ran the repository's settings (counter-review of the screen tests of
/// 2026-12-01).
#[test]
fn e2e_a_git_folder_given_at_startup_opens_its_working_tree_through_the_trust_question() {
    run_isolated!(
        "e2e_a_git_folder_given_at_startup_opens_its_working_tree_through_the_trust_question",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["config", "core.fsmonitor", "echo"]);
            // As the app names it: on Windows without the `\\?\` that `canonicalize` adds.
            let repo = ctrlgit_core::git::discover::canonical_path(&repo).unwrap();
            for given in [repo.join(".git"), repo.join(".git/refs")] {
                let app = CtrlGitApp::started(
                    &egui::Context::default(),
                    Some(given.clone()),
                    CtrlGitConfig::default(),
                );
                assert_eq!(app.repo_root, "", "{}: opened unasked", given.display());
                let asked = match &app.prompt_modal {
                    Some(PromptModal::TrustRepository { path, .. }) => {
                        *path == repo.to_string_lossy()
                    }
                    _ => false,
                };
                assert!(
                    asked,
                    "{}: no question for its working tree",
                    given.display()
                );
            }

            // Started with nothing to open from a folder of the repository (`cd repo/dir &&
            // ctrlgit` the first time): the same. The child runs this test alone.
            for folder in [repo.join("dir"), repo.join(".git")] {
                std::env::set_current_dir(&folder).unwrap();
                let app =
                    CtrlGitApp::started(&egui::Context::default(), None, CtrlGitConfig::default());
                assert_eq!(app.repo_root, "", "{}: opened unasked", folder.display());
                let asked = matches!(
                    &app.prompt_modal,
                    Some(PromptModal::TrustRepository { path, .. }) if *path == repo.to_string_lossy()
                );
                assert!(
                    asked,
                    "{}: no question for its repository",
                    folder.display()
                );
            }
            std::env::set_current_dir(area).unwrap();
        }
    );
}

/// The Repositories view of the sidebar, opened over the repository `repo`.
fn open_repositories_view(d: &mut Driver) {
    d.app.sidebar_state.show_repo_manager = true;
    d.settle();
}

/// The row that names a new category keeps its two buttons inside the sidebar: its field
/// took only 44 px off the width for them (docs/reviews/PIANO_UI_2026-11-17.md, point 2).
#[test]
fn e2e_the_new_category_row_keeps_its_buttons_in_the_sidebar() {
    run_isolated!(
        "e2e_the_new_category_row_keeps_its_buttons_in_the_sidebar",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_repositories_view(&mut d);
            // Its icon alone where the sidebar is narrow (its default width).
            let new_category = if d.has("Create category") {
                "Create category"
            } else {
                "\u{E3D4} New Category"
            };
            d.click_label(new_category);
            d.settle();
            assert!(d.app.sidebar_state.show_new_group_row);
            let right = d.app.config.sidebar_width.clamp(140.0, 600.0);
            // Named since; before, the buttons were known only by their icon.
            for (button, icon) in [("Create Category", "\u{E182}"), ("Cancel", "\u{E4F6}")] {
                let named = d.widget_matches(button).first().map(|w| w.rect);
                let rect = named
                    .or_else(|| d.widget_matches(icon).first().map(|w| w.rect))
                    .unwrap_or_else(|| panic!("no {button}: {:?}", d.visible_labels()));
                assert!(
                    rect.right() <= right - 2.0,
                    "{button} ends at {} past the sidebar's {right}",
                    rect.right()
                );
            }
            // The field fits beside them, and typing a name and Enter creates the category.
            d.type_text("Work");
            d.key(Key::Enter, Modifiers::NONE);
            assert!(d.app.config.repo_groups.iter().any(|g| g.name == "Work"));
            assert!(!d.app.sidebar_state.show_new_group_row);
        }
    );
}

/// A category's `…` opens its menu with a left click as well as a right one, and so does a
/// right click on the category's row (point 3).
#[test]
fn e2e_a_category_menu_opens_with_a_left_click() {
    run_isolated!("e2e_a_category_menu_opens_with_a_left_click", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        open_repositories_view(&mut d);
        let label = "Category Options: Repositories";
        let row_y = d
            .texts
            .iter()
            .filter(|hit| hit.text == "Repositories")
            .map(|hit| hit.center.y)
            .fold(f32::MIN, f32::max);
        // Unnamed before: the `…` at the right end of the category's row.
        let options = d.target(label).unwrap_or(pos2(
            d.app.config.sidebar_width.clamp(140.0, 600.0) - 16.0,
            row_y,
        ));
        d.click(options);
        d.settle();
        assert!(
            d.has("\u{E3B4} Rename Category") && d.has("\u{E4A6} Delete Category…"),
            "a left click opens the menu: {:?}",
            d.visible_labels()
        );
        d.click_label("\u{E3B4} Rename Category");
        d.settle();
        assert_eq!(
            d.app.sidebar_state.editing_group.as_deref(),
            Some("Repositories")
        );
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert_eq!(d.app.sidebar_state.editing_group, None);

        // A right click on the row of the category: the same menu.
        let row = d
            .texts
            .iter()
            .filter(|hit| hit.text == "Repositories")
            .max_by(|a, b| a.center.y.total_cmp(&b.center.y))
            .map(|hit| hit.center)
            .expect("the category's name");
        d.click_with(row, PointerButton::Secondary);
        d.settle();
        assert!(
            d.has("\u{E4A6} Delete Category…"),
            "{:?}",
            d.visible_labels()
        );
    });
}

/// In the Repositories view, back is on the left of the title and there is no `+` beside it
/// (*Add Repo* stays); the view of one repository keeps its `+` (points 4 and 5).
#[test]
fn e2e_the_repositories_header_has_back_on_the_left_and_no_plus() {
    run_isolated!(
        "e2e_the_repositories_header_has_back_on_the_left_and_no_plus",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert!(
                d.has("Add or Link Repository"),
                "the repository's own header keeps its +"
            );
            open_repositories_view(&mut d);
            assert!(
                !d.has("Add or Link Repository"),
                "only Add Repo adds a repository here: {:?}",
                d.visible_labels()
            );
            assert!(d.has("\u{E3D4} Add Repo") || d.has("Add repository"));
            let back = d
                .widget_matches("Back to repository")
                .first()
                .map(|w| w.rect)
                .expect("the back button");
            // The title, whole at the sidebar's default width, on the back button's row.
            let title = d
                .texts
                .iter()
                .find(|hit| {
                    hit.text == "Repositories" && (hit.center.y - back.center().y).abs() < 6.0
                })
                .map(|hit| hit.rect)
                .unwrap_or_else(|| panic!("no title beside back: {:?}", d.visible_labels()));
            assert!(
                back.right() <= title.left(),
                "back {back:?} is left of the title {title:?}"
            );
            d.click(back.center());
            d.settle();
            assert!(!d.app.sidebar_state.show_repo_manager);
        }
    );
}

/// With the console as tall as it goes, the Repositories view keeps its header, buttons and
/// filter apart, and the list of a big category scrolls under them (point 7).
#[test]
fn e2e_a_tall_console_leaves_the_repositories_view_in_order() {
    run_isolated!(
        "e2e_a_tall_console_leaves_the_repositories_view_in_order",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            for n in 0..22 {
                let other = area.join(format!("project-{n:02}"));
                fs::create_dir_all(&other).expect("folder");
                d.app
                    .config
                    .ensure_repo_in_group(other.to_str().expect("UTF-8"), None);
            }
            open_repositories_view(&mut d);
            d.app.console_state.is_open = true;
            d.app.console_state.height = 700.0;
            for viewport in [vec2(1440.0, 900.0), vec2(800.0, 500.0)] {
                d.viewport = viewport;
                d.settle();
                d.settle();
                // The sidebar's own texts: the console's narrow layout is not what this is about.
                let sidebar = d.app.config.sidebar_width.clamp(140.0, 600.0);
                let in_sidebar = |hit: &TextHit| hit.rect.right() <= sidebar + 1.0;
                let problems = text_problems(d.texts.iter().filter(|t| in_sidebar(t)), &d.inputs);
                assert!(problems.is_empty(), "{viewport:?}: {problems:#?}");
                let filter = d
                    .texts
                    .iter()
                    .find(|hit| hit.text == "Filter repos...")
                    .map(|hit| hit.rect)
                    .unwrap_or_else(|| panic!("{viewport:?}: no filter"));
                // The first category is under the filter, not over the buttons.
                let category = d
                    .texts
                    .iter()
                    .filter(|hit| hit.text == "Repositories" && hit.center.y > 60.0)
                    .map(|hit| hit.rect.intersect(hit.clip))
                    .find(|rect| rect.height() > 0.5);
                if let Some(category) = category {
                    assert!(
                        category.top() >= filter.bottom(),
                        "{viewport:?}: the category {category:?} is over the filter {filter:?}"
                    );
                }
                assert!(
                    d.app.console_state.height <= viewport.y - 200.0,
                    "{viewport:?}: the console leaves room for the window ({})",
                    d.app.console_state.height
                );
            }
        }
    );
}

/// Two more repositories beside the fixture, `other` and `third`, in the categories
/// `Repositories` (`repo`, `other`, and `third` unless `third_in_work`) and `Work`; the
/// Repositories view open. Returns the three roots.
pub(super) fn repositories_in_categories(
    area: &Path,
    third_in_work: bool,
) -> (Driver, String, String, String) {
    let repo = fixture_repo(area);
    let mut roots = Vec::new();
    for name in ["other", "third"] {
        let path = area.join(name);
        fs::create_dir_all(&path).expect("repository folder");
        git(&path, &["init", "-q", "-b", "main"]);
        git(&path, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&path, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&path, &["commit", "-q", "--allow-empty", "-m", "first"]);
        roots.push(
            canonical_path(&path)
                .expect("canonical")
                .to_string_lossy()
                .to_string(),
        );
    }
    let (other, third) = (roots[0].clone(), roots[1].clone());
    let mut d = Driver::open(&repo);
    let root = d.app.repo_root.clone();
    let (mut listed, mut work) = (vec![root.clone(), other.clone()], Vec::new());
    if third_in_work {
        work.push(third.clone());
    } else {
        listed.push(third.clone());
    }
    d.app.config.repo_groups = vec![
        ctrlgit_core::config::RepoGroup {
            name: "Repositories".into(),
            repos: listed,
        },
        ctrlgit_core::config::RepoGroup {
            name: "Work".into(),
            repos: work,
        },
    ];
    open_repositories_view(&mut d);
    (d, root, other, third)
}

/// The middle of the row of the repository `name` in the Repositories view (the top bar names
/// the open repository too).
fn repo_row(d: &Driver, name: &str) -> Pos2 {
    let right = d.app.config.sidebar_width.clamp(140.0, 600.0);
    d.texts
        .iter()
        .filter(|hit| hit.text == name && hit.center.x < right && hit.center.y > TOOLBAR_HEIGHT)
        .map(|hit| hit.center)
        .next_back()
        .unwrap_or_else(|| panic!("no row {name}: {:?}", d.visible_labels()))
}

fn status(d: &Driver) -> Option<String> {
    d.app.status_message.as_ref().map(|(m, _)| m.clone())
}

/// A click on a repository of the Repositories view opens it in a new tab, at once (Matteo's
/// choice of 2026-11-18; it used to replace the repository shown, after the double click's time);
/// *Open* in its menu opens it in the current tab; a middle click in a tab behind, staying in the
/// view; one already in a tab opens there (docs/reviews/PIANO_UI_2026-11-17.md, point 8).
#[test]
fn e2e_a_repository_opens_in_a_new_tab_here_or_behind_from_its_row() {
    run_isolated!(
        "e2e_a_repository_opens_in_a_new_tab_here_or_behind_from_its_row",
        |area| {
            let (mut d, root, other, third) = repositories_in_categories(area, false);
            assert_eq!(d.app.open_repo_tabs, std::slice::from_ref(&root));

            // Middle click: a tab behind, the view stays.
            d.click_with(repo_row(&d, "other"), PointerButton::Middle);
            assert_eq!(d.app.open_repo_tabs, [root.clone(), other.clone()]);
            assert_eq!(d.app.repo_root, root);
            assert!(d.app.sidebar_state.show_repo_manager);
            assert_eq!(
                status(&d).as_deref(),
                Some("Opened other in a background tab")
            );

            // *Open* in the row's menu: in this tab, in place of the repository shown.
            d.click_with(repo_row(&d, "third"), PointerButton::Secondary);
            d.click_label("\u{E256} Open");
            d.run_until("third read", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root == third)
            });
            assert_eq!(d.app.open_repo_tabs, [third.clone(), other.clone()]);
            assert!(!d.app.sidebar_state.show_repo_manager);

            // Click: a new tab at once, nothing replaced on the way.
            open_repositories_view(&mut d);
            d.click(repo_row(&d, "repo"));
            assert!(!d.app.sidebar_state.show_repo_manager);
            d.run_until("repo read", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root == root)
            });
            for _ in 0..30 {
                d.step(Vec::new());
            }
            assert_eq!(
                d.app.open_repo_tabs,
                [third.clone(), other.clone(), root.clone()]
            );
            assert_eq!(d.app.repo_root, root);

            // A repository already in a tab opens there, by a click or a double click.
            open_repositories_view(&mut d);
            d.click(repo_row(&d, "other"));
            d.run_until("other read", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root == other)
            });
            assert_eq!(d.app.open_repo_tabs, [third.clone(), other, root.clone()]);
            open_repositories_view(&mut d);
            d.double_click(repo_row(&d, "repo"));
            d.run_until("repo read again", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root == root)
            });
            for _ in 0..30 {
                d.step(Vec::new());
            }
            assert_eq!(d.app.open_repo_tabs.len(), 3, "never in two tabs");
        }
    );
}

/// The row's `…` opens its menu with a left click, as a right click on the row does; the
/// `…` and the ✕ are drawn only under the pointer; the menu moves the repository to another
/// category or to a new one (point 8).
#[test]
fn e2e_a_repository_row_has_a_menu_and_its_buttons_on_hover() {
    run_isolated!(
        "e2e_a_repository_row_has_a_menu_and_its_buttons_on_hover",
        |area| {
            let (mut d, _root, other, _third) = repositories_in_categories(area, false);
            let row = repo_row(&d, "other");
            let right = d.app.config.sidebar_width.clamp(140.0, 600.0);
            let band = Rect::from_min_max(pos2(0.0, row.y - 12.0), pos2(right, row.y + 12.0));
            let (dots, close) = ('\u{E1FE}', '\u{E4F6}');

            hover(&mut d, pos2(900.0, 600.0));
            assert!(
                !d.icon_in(dots, band) && !d.icon_in(close, band),
                "no `…` nor close button away from the row"
            );
            hover(&mut d, row);
            assert!(
                d.icon_in(dots, band) && d.icon_in(close, band),
                "`…` and close button under the pointer"
            );

            let menu = [
                "\u{E256} Open",
                "\u{E3D4} Open in New Tab",
                "\u{E0E4} Open in Background Tab",
                "\u{E25A} Move to Category",
                "\u{E24A} Reveal in File Manager",
                "\u{EAE8} Open in Terminal",
                "\u{E1CA} Copy Path",
                "\u{E4F6} Remove from CtrlGit",
            ];
            d.click_label("Repository Options: other");
            for entry in menu {
                assert!(
                    d.has(entry),
                    "`…` menu has {entry}: {:?}",
                    d.visible_labels()
                );
            }
            // The external editor is offered even when it isn't found (disabled, with why).
            assert!(d.has_text_starting_with("\u{E34C} Open in "));
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(!d.has("\u{E0E4} Open in Background Tab"));

            d.click_with(repo_row(&d, "other"), PointerButton::Secondary);
            for entry in menu {
                assert!(
                    d.has(entry),
                    "row menu has {entry}: {:?}",
                    d.visible_labels()
                );
            }
            d.click_label("\u{E25A} Move to Category");
            d.click_label("Work");
            let work = |d: &Driver, name: &str| {
                d.app
                    .config
                    .repo_groups
                    .iter()
                    .find(|g| g.name == name)
                    .map(|g| g.repos.clone())
                    .unwrap_or_default()
            };
            assert_eq!(work(&d, "Work"), std::slice::from_ref(&other));
            assert_eq!(status(&d).as_deref(), Some("Moved other to Work"));

            // *New Category…* names a category and moves the repository into it.
            d.click_label("Repository Options: other");
            d.click_label("\u{E25A} Move to Category");
            d.click_label("New Category…");
            assert!(d.app.sidebar_state.show_new_group_row);
            d.type_text("Later");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(work(&d, "Later"), [other]);
            assert!(work(&d, "Work").is_empty());
        }
    );
}

/// A repository dragged onto another category, its header or one of its rows, moves there;
/// a closed category stays closed and counts it (point 8).
#[test]
fn e2e_a_repository_dragged_onto_another_category_moves_there() {
    run_isolated!(
        "e2e_a_repository_dragged_onto_another_category_moves_there",
        |area| {
            let (mut d, root, other, third) = repositories_in_categories(area, true);
            let group = |d: &Driver, name: &str| {
                d.app
                    .config
                    .repo_groups
                    .iter()
                    .find(|g| g.name == name)
                    .map(|g| g.repos.clone())
                    .unwrap_or_default()
            };

            // Onto a row of the other category.
            d.drag(repo_row(&d, "other"), repo_row(&d, "third"));
            assert_eq!(group(&d, "Work"), [third.clone(), other.clone()]);
            assert_eq!(status(&d).as_deref(), Some("Moved other to Work"));
            assert_eq!(d.app.repo_root, root, "a drag opens nothing");

            // Onto the header of a closed category: it stays closed, with one more.
            d.click(d.text_center("Work").expect("Work header"));
            assert!(d.app.sidebar_state.collapsed_repo_groups.contains("Work"));
            d.drag(
                repo_row(&d, "repo"),
                d.text_center("Work").expect("Work header"),
            );
            assert_eq!(group(&d, "Work"), [third, other, root]);
            assert!(d.app.sidebar_state.collapsed_repo_groups.contains("Work"));
            assert!(d.has("(3)"), "{:?}", d.visible_labels());
            assert_eq!(status(&d).as_deref(), Some("Moved repo to Work"));
        }
    );
}

/// Review 2026-11-18, M26: renaming a category to the name of another (in another case, with
/// spaces) is refused in the row: the field stays open with what was typed and says why, and the
/// two categories keep their names on screen and on disk.
#[test]
fn flowb_renaming_a_category_to_a_name_in_use_does_not_make_two() {
    run_isolated!(
        "flowb_renaming_a_category_to_a_name_in_use_does_not_make_two",
        |area| {
            let (mut d, ..) = repositories_in_categories(area, true);
            d.click_label("Category Options: Work");
            d.click_label("\u{E3B4} Rename Category");
            assert_eq!(d.app.sidebar_state.editing_group.as_deref(), Some("Work"));
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text(" repositories ");
            d.settle();
            assert!(
                d.has("A category named 'repositories' exists"),
                "the row says why: {:?}",
                d.visible_labels()
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            let names: Vec<String> = d
                .app
                .config
                .repo_groups
                .iter()
                .map(|g| g.name.clone())
                .collect();
            assert_eq!(
                names,
                ["Repositories", "Work"],
                "two categories with one name"
            );
            assert_eq!(
                d.app.sidebar_state.editing_group.as_deref(),
                Some("Work"),
                "the field stays open"
            );
            assert_eq!(d.app.sidebar_state.edit_group_buffer, " repositories ");
            // Another name goes through.
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("Clients");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            let saved = ctrlgit_core::config::load_config();
            let names: Vec<&str> = saved.repo_groups.iter().map(|g| g.name.as_str()).collect();
            assert_eq!(names, ["Repositories", "Clients"]);
            assert_eq!(d.app.sidebar_state.editing_group, None);
        }
    );
}

/// Review 2026-11-18, M27: the headers of the categories scrolled out of the Repositories list
/// are clipped to it (`shrink_clip_rect`, where `set_clip_rect` replaced the list's clip): none is
/// drawn over the filter field, and a click on the field never folds one.
#[test]
fn flowb_category_headers_scrolled_away_stay_inside_the_list() {
    run_isolated!(
        "flowb_category_headers_scrolled_away_stay_inside_the_list",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let mut groups = Vec::new();
            for c in 0..30 {
                groups.push(ctrlgit_core::config::RepoGroup {
                    name: format!("Category {c:02}"),
                    repos: (0..3)
                        .map(|r| {
                            area.join(format!("p{c}-{r}"))
                                .to_string_lossy()
                                .into_owned()
                        })
                        .collect(),
                });
            }
            groups[0].repos.insert(0, d.app.repo_root.clone());
            d.app.config.repo_groups = groups;
            ctrlgit_core::config::save_config(&mut d.app.config).unwrap();
            d.app.sidebar_state.show_repo_manager = true;
            d.viewport = vec2(1280.0, 820.0);
            d.settle_until_still();
            let filter = text_rect(&d, "Filter repos...");
            let at = pos2(d.app.config.sidebar_width.clamp(140.0, 600.0) / 2.0, 500.0);
            d.step(vec![Event::PointerMoved(at)]);
            let mut overlaps = Vec::new();
            for step in 0..60 {
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -7.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                d.settle();
                for t in &d.texts {
                    let shown = t.rect.intersect(t.clip);
                    if t.text.starts_with("Category ")
                        && shown.height() > 1.0
                        && shown.top() < filter.bottom() + 4.0
                    {
                        overlaps.push(format!(
                            "step {step}: `{}` drawn at {shown:?}, filter at {filter:?}",
                            t.text
                        ));
                    }
                }
                // A header under the filter field: a click on the field is the field's.
                if let Some(t) = d.texts.iter().find(|t| {
                    t.text.starts_with("Category ")
                        && t.rect
                            .intersect(t.clip)
                            .contains(pos2(t.rect.center().x, filter.center().y))
                }) {
                    let name = t.text.clone();
                    let collapsed = d.app.sidebar_state.collapsed_repo_groups.clone();
                    d.click(pos2(t.rect.center().x, filter.center().y));
                    assert_eq!(
                        d.app.sidebar_state.collapsed_repo_groups, collapsed,
                        "a click on the filter field folded `{name}`, a category scrolled under it"
                    );
                }
            }
            assert!(
                overlaps.is_empty(),
                "{} overlaps: {:#?}",
                overlaps.len(),
                &overlaps[..overlaps.len().min(4)]
            );
        }
    );
}

/// Review 2026-11-18, B14 (Matteo, 2026-11-18: the ✕ closes the tab too): removing the open
/// repository from the list with the ✕ of its row closes its tab, and the tabs saved for the
/// next start are the ones on screen; the last one goes back to the first screen.
#[test]
fn flowb_remove_the_open_repository_with_its_x() {
    run_isolated!("flowb_remove_the_open_repository_with_its_x", |area| {
        let (mut d, root, other, _third) = repositories_in_categories(area, true);
        d.click_with(repo_row(&d, "other"), PointerButton::Middle);
        d.settle();
        assert_eq!(d.app.open_repo_tabs, [root.clone(), other.clone()]);
        let listed = |config: &CtrlGitConfig, path: &str| {
            config
                .repo_groups
                .iter()
                .any(|g| g.repos.iter().any(|p| p == path))
        };

        let row = repo_row(&d, "repo");
        hover(&mut d, row);
        d.click_label("Remove repo from CtrlGit");
        d.run_until("the other tab to open", |app| app.repo_root == other);
        assert!(!listed(&d.app.config, &root), "removed from the list");
        assert_eq!(
            d.app.open_repo_tabs,
            std::slice::from_ref(&other),
            "its tab is closed"
        );
        let disk = ctrlgit_core::config::load_config();
        assert_eq!(
            disk.open_repo_tabs,
            std::slice::from_ref(&other),
            "the tabs of the next start"
        );
        assert!(!listed(&disk, &root));

        // The last tab: the window goes back to the first screen, and nothing reopens.
        d.settle_until_still();
        let row = repo_row(&d, "other");
        hover(&mut d, row);
        d.click_label("Remove other from CtrlGit");
        d.settle();
        assert!(d.app.open_repo_tabs.is_empty());
        assert!(d.app.repo_root.is_empty() && d.app.repo_state.is_none());
        assert!(d.has("No repository open"), "{:?}", d.visible_labels());
        let disk = ctrlgit_core::config::load_config();
        assert!(disk.open_repo_tabs.is_empty(), "{:?}", disk.open_repo_tabs);
        assert_ne!(disk.last_opened_repo.as_deref(), Some(other.as_str()));
        assert_eq!(d.layout_problems(), Vec::<String>::new());
    });
}
/// The repository tabs drawn on the bar, left to right: their names, and where each is.
fn tabs_on_bar(d: &Driver) -> Vec<(String, Rect)> {
    let mut tabs: Vec<(String, Rect)> = d
        .widgets
        .iter()
        .filter(|w| w.role == Role::Tab)
        .map(|w| (w.label.clone(), w.rect))
        .collect();
    tabs.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    tabs
}

/// [`Driver::layout_problems`] of the title bar and the bar of tabs only: the texts above the
/// bottom of the tabs.
fn top_bars_layout_problems(d: &Driver) -> Vec<String> {
    let bottom = tabs_on_bar(d)
        .iter()
        .map(|(_, rect)| rect.bottom())
        .fold(0.0, f32::max);
    text_problems(
        d.texts.iter().filter(|t| t.rect.bottom() <= bottom + 1.0),
        &d.inputs,
    )
}

/// What is wrong with the bar of repository tabs on the last frame: a tab not whole in the
/// window, a name cut instead of whole, the "+" or the arrow missing or out of the window (or
/// the arrow there when every tab fits), the tab shown missing from the bar.
fn tab_bar_problems(d: &Driver, step: &str, arrow: bool) -> Vec<String> {
    let mut problems = Vec::new();
    let window = Rect::from_min_size(Pos2::ZERO, d.viewport);
    let faces: Vec<(String, bool)> = d
        .app
        .repo_tab_faces()
        .into_iter()
        .map(|face| (face.label.into_owned(), face.active))
        .collect();
    let tabs = tabs_on_bar(d);
    for (label, rect) in &tabs {
        if !window.contains_rect(*rect) {
            problems.push(format!(
                "{step}: the tab `{label}` {rect:?} is not whole in the window"
            ));
        }
        let text = d.texts.iter().find(|t| t.text == *label);
        match text {
            Some(text) if text.clip.contains_rect(text.rect) && rect.contains_rect(text.rect) => {}
            _ => problems.push(format!("{step}: the name of `{label}` is not drawn whole")),
        }
    }
    let active = faces.iter().find(|(_, active)| *active).map(|(l, _)| l);
    if let Some(active) = active
        && !tabs.iter().any(|(label, _)| label == active)
    {
        problems.push(format!(
            "{step}: the tab shown `{active}` is not on the bar"
        ));
    }
    let plus =
        crate::keys::Shortcut::NewTab.hint("New tab: open, clone or create a repository in it");
    let last_tab = tabs.iter().map(|(_, r)| r.right()).fold(0.0, f32::max);
    for (name, wanted) in [(plus.as_str(), true), (HIDDEN_TABS_MENU, arrow)] {
        let found = d.widgets.iter().find(|w| w.label == name);
        match (found, wanted) {
            (Some(w), true) if window.contains_rect(w.rect) && w.rect.left() >= last_tab => {}
            (None, false) => {}
            (found, _) => problems.push(format!(
                "{step}: `{name}` wanted {wanted}, found {:?} (tabs end at {last_tab})",
                found.map(|w| w.rect)
            )),
        }
    }
    if !arrow && tabs.len() != faces.len() {
        problems.push(format!(
            "{step}: {} tabs of {} on the bar",
            tabs.len(),
            faces.len()
        ));
    }
    problems
}

/// Review 2026-11-21: with more repositories open than the bar holds, the last tab was cut in
/// half, the "+" pushed out of the window, and the tabs past the edge out of reach. Now the bar
/// shows only whole tabs, the "+" and an arrow keep their place at its right end, the arrow's
/// menu lists exactly the tabs left out, and choosing one shows its repository with its tab on
/// the bar; at 125% and 150% too. *Tabs: Switch to Repository Tab…* finds any of them.
#[test]
fn e2e_tabs_that_do_not_fit_go_to_a_menu_and_none_is_cut() {
    run_isolated!(
        "e2e_tabs_that_do_not_fit_go_to_a_menu_and_none_is_cut",
        |area| {
            let (mut d, root, other, third) = repositories_in_categories(area, false);
            d.app.sidebar_state.show_repo_manager = false;
            // Tabs of repositories not read yet show their folder's name: long ones, as at work.
            let mut tabs = vec![root.clone()];
            for i in 0..12 {
                let filler = area.join(format!("firmware-platform-library-{i:02}"));
                tabs.push(filler.to_string_lossy().to_string());
            }
            tabs.push(other.clone());
            tabs.push(third.clone());
            d.app.open_repo_tabs = tabs.clone();
            let mut problems = Vec::new();

            for zoom in [1.0, 1.25, 1.5] {
                let ctx = d.ctx.clone();
                d.app.set_zoom_factor(&ctx, zoom);
                d.viewport = vec2(1100.0, 760.0) / zoom;
                d.settle_until_still();
                let step = format!("zoom {zoom}");
                problems.extend(tab_bar_problems(&d, &step, true));
                problems.extend(
                    top_bars_layout_problems(&d)
                        .into_iter()
                        .map(|p| format!("{step}: {p}")),
                );

                // The menu lists exactly the tabs left out, in the bar's order.
                let on_bar: Vec<String> = tabs_on_bar(&d).into_iter().map(|t| t.0).collect();
                let before = d.texts.clone();
                d.click_label(HIDDEN_TABS_MENU);
                problems.extend(
                    d.overlay_problems(&before)
                        .into_iter()
                        .map(|p| format!("{step}, menu: {p}")),
                );
                let mut items: Vec<&Widget> = d
                    .widgets
                    .iter()
                    .filter(|w| w.role == Role::MenuItem)
                    .collect();
                items.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
                let listed: Vec<String> = items.iter().map(|w| w.label.clone()).collect();
                let left_out: Vec<String> = d
                    .app
                    .repo_tab_faces()
                    .into_iter()
                    .map(|face| face.label.into_owned())
                    .filter(|label| !on_bar.contains(label))
                    .collect();
                assert!(!left_out.is_empty(), "{step}: every tab fits: {on_bar:?}");
                assert_eq!(listed, left_out, "{step}: bar {on_bar:?}");
                // The last tab, a repository, is left out.
                let third_label = left_out.last().cloned().expect("a tab left out");
                assert!(third_label.starts_with("third"), "{step}: {left_out:?}");

                // Choosing it shows its repository, with its tab on the bar.
                d.click_label(&third_label);
                d.run_until("the chosen tab's repository shown", |app| {
                    app.repo_root == third
                        && app.repo_state.as_ref().is_some_and(|r| r.root == third)
                });
                d.settle_until_still();
                let chosen = format!("{step}, third chosen");
                problems.extend(tab_bar_problems(&d, &chosen, true));
                problems.extend(
                    top_bars_layout_problems(&d)
                        .into_iter()
                        .map(|p| format!("{chosen}: {p}")),
                );
                let on_bar = tabs_on_bar(&d);
                assert!(
                    on_bar
                        .last()
                        .is_some_and(|(label, _)| label.starts_with("third")),
                    "{chosen}: in place of the last tab that fits: {on_bar:?}"
                );
                assert_eq!(d.app.open_repo_tabs, tabs, "{chosen}: the order is kept");

                // Back to the first tab for the next zoom.
                d.click_label(&on_bar[0].0);
                d.run_until("the first repository shown", |app| {
                    app.repo_root == root && app.repo_state.as_ref().is_some_and(|r| r.root == root)
                });
            }
            assert!(problems.is_empty(), "{problems:#?}");

            // In a wide window every tab fits: no arrow, the "+" after the last tab.
            let ctx = d.ctx.clone();
            d.app.set_zoom_factor(&ctx, 1.0);
            d.app.open_repo_tabs = vec![root.clone(), other.clone(), third.clone()];
            d.viewport = vec2(1440.0, 900.0);
            d.settle_until_still();
            assert_eq!(tab_bar_problems(&d, "wide", false), Vec::<String>::new());

            // The palette lists every tab but the one shown, in the bar's order, and shows the
            // one chosen.
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            d.type_text("switch to repository tab");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::SwitchRepoTab)
            );
            let offered: Vec<String> = d
                .app
                .command_palette
                .pick_items
                .iter()
                .map(|item| item.value.clone())
                .collect();
            assert_eq!(offered, [other.clone(), third.clone()]);
            d.type_text("other");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the other repository shown", |app| app.repo_root == other);
        }
    );
}

/// A repository with one commit and an untracked file (the driver waits for a change).
fn small_repo(area: &Path, name: &str) -> String {
    let path = area.join(name);
    fs::create_dir_all(&path).expect("repository folder");
    git(&path, &["init", "-q", "-b", "main"]);
    git(&path, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&path, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&path, &["commit", "-q", "--allow-empty", "-m", "first"]);
    fs::write(path.join("new.txt"), "new\n").expect("untracked file");
    canonical_path(&path)
        .expect("canonical")
        .to_string_lossy()
        .to_string()
}

/// The rows of the open menu of hidden tabs drawn on the last frame, top to bottom.
fn menu_items(d: &Driver) -> Vec<Widget> {
    let mut items: Vec<Widget> = d
        .widgets
        .iter()
        .filter(|w| w.role == Role::MenuItem)
        .cloned()
        .collect();
    items.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
    items
}

/// Scrolls the open menu of hidden tabs with the wheel until its row starting with `label` is drawn whole in
/// the window (at most 60 steps); returns that row.
fn scroll_menu_to(d: &mut Driver, label: &str, screen: Rect) -> Option<Widget> {
    for _ in 0..60 {
        let items = menu_items(d);
        if let Some(row) = items
            .iter()
            .find(|w| w.label.starts_with(label) && screen.contains_rect(w.rect))
        {
            return Some(row.clone());
        }
        // Over a row in the middle: the first may be cut by the top of the scrolled area.
        let over = items.get(items.len() / 2)?.center;
        d.step(vec![Event::PointerMoved(over)]);
        d.step(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -60.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]);
        d.settle_until_still();
    }
    None
}

/// Many repositories open in a small window: the menu of the tabs left out draws its rows on
/// screen and scrolls to the last one, choosing one shows it, closing it from the bar shows a
/// neighbour, and narrowing the window keeps the tab shown on the bar. At the largest font with
/// 40 tabs too (review 2026-11-25, M19: the last rows were under the bottom of the window).
#[test]
fn fd_many_tabs_in_a_small_window_menu_switch_close_narrow() {
    run_isolated!(
        "fd_many_tabs_in_a_small_window_menu_switch_close_narrow",
        |area| {
            let first = small_repo(area, "repo-00");
            let mut d = Driver::open(Path::new(&first));
            d.app.sidebar_state.show_repo_manager = false;
            let mut tabs = vec![first.clone()];
            for i in 1..18 {
                tabs.push(small_repo(area, &format!("repo-{i:02}")));
            }
            d.app.open_repo_tabs = tabs.clone();
            d.viewport = vec2(800.0, 600.0);
            d.settle_until_still();
            let mut problems = Vec::new();
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
            let rows_off_screen = |items: &[Widget]| -> Vec<String> {
                items
                    .iter()
                    .filter(|item| !screen.contains_rect(item.rect))
                    .map(|item| format!("{} {:?}", item.label, item.rect.y_range()))
                    .collect()
            };

            d.click_label(HIDDEN_TABS_MENU);
            let on_bar = tabs_on_bar(&d).len();
            let items = menu_items(&d);
            if items.is_empty() {
                problems.push(format!("no menu: {:?}", d.visible_labels()));
            }
            let off = rows_off_screen(&items);
            if !off.is_empty() {
                problems.push(format!("menu rows off screen: {off:?}"));
            }
            // The last one, repo-17, reached and chosen.
            let last = scroll_menu_to(&mut d, "repo-17", screen).unwrap_or_else(|| {
                panic!(
                    "repo-17 not reachable in the menu ({} of {} tabs on the bar): {:?}",
                    on_bar,
                    tabs.len(),
                    menu_items(&d).iter().map(|w| &w.label).collect::<Vec<_>>()
                )
            });
            d.click(last.center);
            d.run_until("repo-17 shown", |app| app.repo_root.ends_with("repo-17"));
            d.run_until("its state", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.root.ends_with("repo-17"))
            });
            d.settle_until_still();
            let on_bar = tabs_on_bar(&d);
            if !on_bar.iter().any(|(l, _)| l.starts_with("repo-17")) {
                problems.push(format!("repo-17 chosen, not on the bar: {on_bar:?}"));
            }

            // Narrowed to almost nothing and back: the tab shown stays on the bar, whole.
            for width in [640.0, 420.0, 800.0, 1440.0, 800.0] {
                d.viewport = vec2(width, 600.0);
                d.settle_until_still();
                let on_bar = tabs_on_bar(&d);
                if !on_bar.iter().any(|(l, _)| l.starts_with("repo-17")) {
                    problems.push(format!("{width} wide: repo-17 not on the bar: {on_bar:?}"));
                }
                for (label, rect) in &on_bar {
                    if rect.right() > width + 0.5 || rect.left() < -0.5 {
                        problems.push(format!("{width} wide: tab `{label}` cut at {rect:?}"));
                    }
                }
            }

            // Closed from its ×: the neighbour shown, its tab on the bar; repo-17 gone.
            let close = d
                .widgets
                .iter()
                .find(|w| w.label.starts_with("Close repo-17"))
                .map(|w| w.center)
                .unwrap_or_else(|| panic!("no close button: {:?}", d.visible_labels()));
            d.click(close);
            d.run_until("another repository shown", |app| {
                !app.repo_root.ends_with("repo-17")
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.root == app.repo_root)
            });
            d.settle_until_still();
            assert!(!d.app.open_repo_tabs.iter().any(|t| t.ends_with("repo-17")));
            let shown = d.app.repo_root.clone();
            let name = Path::new(&shown)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string();
            let on_bar = tabs_on_bar(&d);
            if !on_bar.iter().any(|(l, _)| l.starts_with(&name)) {
                problems.push(format!(
                    "after close, {name} shown but not on the bar: {on_bar:?}"
                ));
            }

            // At the largest font, with 40 tabs, the rows of the menu stay on screen and the
            // last one is reached by scrolling.
            let largest = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            d.app.config.ui_font_size = largest;
            crate::theme::set_ui_font_size(&d.ctx, largest);
            let mut many = d.app.open_repo_tabs.clone();
            for i in 0..24 {
                many.push(
                    area.join(format!("not-read-{i:02}"))
                        .to_string_lossy()
                        .to_string(),
                );
            }
            d.app.open_repo_tabs = many.clone();
            d.viewport = vec2(800.0, 600.0);
            d.settle_until_still();
            d.click_label(HIDDEN_TABS_MENU);
            let off = rows_off_screen(&menu_items(&d));
            if !off.is_empty() {
                problems.push(format!(
                    "font {largest}, {} tabs: rows off screen: {} (first {:?})",
                    many.len(),
                    off.len(),
                    off.first()
                ));
            }
            if scroll_menu_to(&mut d, "not-read-23", screen).is_none() {
                problems.push(format!(
                    "font {largest}: the last tab is not reachable in the menu: {:?}",
                    menu_items(&d).iter().map(|w| &w.label).collect::<Vec<_>>()
                ));
            }
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// The arrow's menu of the tabs left out of the bar, open while the bar lays its tabs out again
/// (the tab shown gets wider: a refresh adds `*` or the branch changes): it stays open (review
/// 2026-11-25, B9: it was kept under the arrow's id, a counter that changed with the tabs).
#[test]
fn flows_shell_hidden_tabs_menu_stays_open_when_the_bar_is_laid_out_again() {
    run_isolated!(
        "flows_shell_hidden_tabs_menu_stays_open_when_the_bar_is_laid_out_again",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.sidebar_state.show_repo_manager = false;
            let root = d.app.repo_root.clone();
            let mut tabs = vec![root.clone()];
            for i in 0..12 {
                let filler = area.join(format!("firmware-platform-library-{i:02}"));
                tabs.push(filler.to_string_lossy().to_string());
            }
            d.app.open_repo_tabs = tabs;
            d.viewport = vec2(1100.0, 760.0);
            d.settle_until_still();
            d.click_label(HIDDEN_TABS_MENU);
            let items = |d: &Driver| menu_items(d).len();
            let before = items(&d);
            assert!(before > 0, "the menu lists the tabs left out");
            let on_bar = tabs_on_bar(&d).len();
            // Control: a label a little wider, the same tabs on the bar: the menu stays.
            if let Some(state) = d.app.repo_state.as_mut() {
                state.branch = Some("mainx".into());
            }
            d.step(Vec::new());
            d.step(Vec::new());
            assert_eq!(items(&d), before, "control: the same tabs on the bar");

            // The tab shown gets wider, as when its branch changes under it: one tab less on
            // the bar, one more in the menu, which stays open.
            if let Some(state) = d.app.repo_state.as_mut() {
                state.branch = Some("feature/a-much-longer-branch-name-than-main".into());
            }
            d.step(Vec::new());
            d.step(Vec::new());
            assert!(
                tabs_on_bar(&d).len() < on_bar,
                "the bar holds fewer tabs now"
            );
            let after = items(&d);
            assert!(
                after > before,
                "the menu closed when the bar was laid out again ({before} items before, {after} after)"
            );
        }
    );
}

/// The trust question on screen: its repository and the sources of what it lists.
fn trust_question(app: &CtrlGitApp) -> Option<(String, Vec<String>)> {
    match &app.prompt_modal {
        Some(PromptModal::TrustRepository { path, commands, .. }) => Some((
            path.clone(),
            commands
                .iter()
                .map(|c| format!("{} {}", c.source, c.command))
                .collect(),
        )),
        _ => None,
    }
}

/// Review 2026-12-01b, C1: a folder with no `.git` of its own that git takes for a working tree
/// through another repository's settings, given at startup or the folder CtrlGit starts in,
/// opened with no *Trust This Repository?*, and git ran that repository's commands: a clean
/// filter for a folder its `core.worktree` names, `gpg.program` for a subfolder of a repository
/// set `core.bare`. The repository whose settings git reads is asked about now, and nothing
/// runs.
#[cfg(unix)]
#[test]
fn e2e_a_folder_with_no_git_of_its_own_never_opens_unasked() {
    run_isolated!(
        "e2e_a_folder_with_no_git_of_its_own_never_opens_unasked",
        |area| {
            // `core.worktree = ../w`, and a clean filter for the `.txt` files of `w`.
            let evil = area.join("evil");
            let w = evil.join("w");
            fs::create_dir_all(w.join("deep")).unwrap();
            git(&evil, &["init", "-q", "-b", "main"]);
            git(&evil, &["config", "user.name", "T"]);
            git(&evil, &["config", "user.email", "t@example.invalid"]);
            git(&evil, &["config", "core.worktree", "../w"]);
            fs::write(w.join(".gitattributes"), "*.txt filter=evil\n").unwrap();
            fs::write(w.join("a.txt"), "a\n").unwrap();
            git(&w, &["add", "."]);
            git(&w, &["commit", "-qm", "init"]);
            let marker = area.join("filter-ran");
            let clean = format!("touch '{}'; cat", marker.display());
            git(&evil, &["config", "filter.evil.clean", &clean]);
            // Its time changes, not its content: a `git status` hashes it again, through the filter.
            let later = SystemTime::now() + Duration::from_secs(5);
            fs::File::options()
                .write(true)
                .open(w.join("a.txt"))
                .unwrap()
                .set_modified(later)
                .unwrap();
            let evil = fs::canonicalize(&evil).unwrap();
            for given in [Some(w.clone()), Some(w.join("deep")), None] {
                if given.is_none() {
                    std::env::set_current_dir(&w).unwrap();
                }
                let ctx = egui::Context::default();
                ctx.enable_accesskit();
                let app = CtrlGitApp::started(&ctx, given.clone(), test_config());
                let mut d = Driver::around(ctx, app);
                d.settle();
                d.settle_until_still();
                let (path, listed) = trust_question(&d.app)
                    .unwrap_or_else(|| panic!("{given:?}: opened {:?} unasked", d.app.repo_root));
                assert_eq!(path, evil.to_string_lossy(), "{given:?}");
                assert!(
                    listed.iter().any(|c| c.starts_with("filter.evil.clean")),
                    "{given:?}: {listed:?}"
                );
                assert_eq!(d.app.repo_root, "", "{given:?}");
                assert!(!marker.exists(), "{given:?}: the filter ran");
                std::env::set_current_dir(area).unwrap();
            }

            // `core.bare = true` in a working tree's settings, and a signed commit on screen.
            let repo = fixture_repo(area);
            let tree = git_stdout(&repo, &["rev-parse", "HEAD^{tree}"])
                .trim()
                .to_string();
            let parent = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let object = area.join("commit.txt");
            fs::write(
                &object,
                format!(
                    "tree {tree}\nparent {parent}\nauthor A <a@b> 1700000000 +0000\ncommitter A <a@b> 1700000000 +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n x\n -----END PGP SIGNATURE-----\n\nsigned\n"
                ),
            )
            .unwrap();
            let hash = git_stdout(
                &repo,
                &[
                    "hash-object",
                    "-t",
                    "commit",
                    "-w",
                    object.to_str().unwrap(),
                ],
            )
            .trim()
            .to_string();
            git(&repo, &["update-ref", "refs/heads/main", &hash]);
            let marker = area.join("gpg-ran");
            let script = area.join("gpg.sh");
            fs::write(
                &script,
                format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
            git(&repo, &["config", "core.bare", "true"]);
            git(&repo, &["config", "gpg.program", script.to_str().unwrap()]);
            let repo = fs::canonicalize(&repo).unwrap();
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let app = CtrlGitApp::started(&ctx, Some(repo.join("dir")), test_config());
            let mut d = Driver::around(ctx, app);
            d.settle();
            d.settle_until_still();
            let (path, listed) = trust_question(&d.app).expect("asked");
            assert_eq!(path, repo.to_string_lossy());
            assert!(
                listed.iter().any(|c| c.starts_with("gpg.program")),
                "{listed:?}"
            );
            assert_eq!(d.app.repo_root, "");
            assert!(!marker.exists(), "gpg.program ran");
        }
    );
}

/// Review 2026-12-01b, M5, B4 and the roadmap's *File > Open* on a `.git` that leads nowhere: a
/// folder dropped on the window follows the rules of File > Open Repository, and neither runs a
/// git that can only fail. A folder in no repository and a bare repository are said with no git
/// (the drop ran a failing `git rev-parse` and said a bare repository with the generic message);
/// a `.git` that leads nowhere asks the trust question, as at startup (both refused it); a
/// repository's `.git`, or a folder in it, opens its working tree with no `git rev-parse`.
#[cfg(unix)]
#[test]
fn e2e_a_dropped_or_picked_folder_follows_one_rule_and_runs_no_failing_git() {
    run_isolated!(
        "e2e_a_dropped_or_picked_folder_follows_one_rule_and_runs_no_failing_git",
        |area| {
            let repo = fixture_repo(area);
            let plain = area.join("plain");
            fs::create_dir_all(&plain).unwrap();
            let bare = area.join("server.git");
            fs::create_dir_all(&bare).unwrap();
            git(&bare, &["init", "-q", "--bare", "-b", "main"]);
            let dangling = area.join("dangling");
            fs::create_dir_all(&dangling).unwrap();
            std::os::unix::fs::symlink("nowhere", dangling.join(".git")).unwrap();
            let [plain, bare, dangling] =
                [plain, bare, dangling].map(|p| fs::canonicalize(p).unwrap());
            let mut d = Driver::open_trusted(&repo);
            d.settle_until_still();
            let failed_since = |before: u64| -> Vec<String> {
                ctrlgit_core::get_git_command_log()
                    .into_iter()
                    .filter(|entry| entry.id > before && !entry.success)
                    .map(|entry| format!("{} $ {}", entry.repo_path, entry.command))
                    .collect()
            };
            for drop in [true, false] {
                for (folder, said) in [
                    (&plain, "drop the folder of a Git repository"),
                    (&bare, "bare repository"),
                ] {
                    let before = last_git_command_id();
                    d.app.status_message = None;
                    if drop {
                        d.drop_paths(std::slice::from_ref(folder));
                    } else {
                        d.app.open_picked_folder(folder);
                    }
                    d.settle();
                    assert_eq!(git_commands_since(folder, before), Vec::<String>::new());
                    assert_eq!(failed_since(before), Vec::<String>::new(), "{folder:?}");
                    let status = status_text(&d.app);
                    let said = if drop { said } else { "Not opened: " };
                    assert!(status.contains(said), "drop {drop}, {folder:?}: {status}");
                    assert!(d.app.prompt_modal.is_none(), "{folder:?}");
                }
                if drop {
                    d.drop_paths(std::slice::from_ref(&dangling));
                } else {
                    d.app.open_picked_folder(&dangling);
                }
                d.run_until("the trust question of the dangling .git", |app| {
                    trust_question(app).is_some_and(|(path, _)| path == dangling.to_string_lossy())
                });
                d.settle();
                d.click_label("Don't Open");
                d.settle();
            }

            // A repository's `.git` and a folder in it: its working tree, with no `rev-parse`.
            let repo = fs::canonicalize(&repo).unwrap();
            for given in [repo.join(".git"), repo.join(".git/refs/heads")] {
                let before = last_git_command_id();
                d.app.open_picked_folder(&given);
                d.drop_paths(std::slice::from_ref(&given));
                d.settle();
                let rev_parse: Vec<String> = ctrlgit_core::get_git_command_log()
                    .into_iter()
                    .filter(|entry| {
                        entry.id > before && entry.command.contains("rev-parse --show-toplevel")
                    })
                    .map(|entry| entry.command)
                    .collect();
                assert_eq!(rev_parse, Vec::<String>::new(), "{given:?}");
                assert_eq!(failed_since(before), Vec::<String>::new(), "{given:?}");
                assert_eq!(d.app.repo_root, repo.to_string_lossy(), "{given:?}");
            }
        }
    );
}

/// Review 2026-12-01b, M3, B5 and B6: *Don't Open* on the trust question of the repository
/// CtrlGit started with kept it among the tabs and as the last repository, so every start asked
/// again; Esc closed the question saying nothing; the message started with the whole path, which
/// pushed the name out of the status bar. Now *Don't Open* and Esc both forget it, with another
/// saved tab or as the only one, and say it with its name first.
#[test]
fn e2e_dont_open_at_startup_forgets_the_refused_repository() {
    run_isolated!(
        "e2e_dont_open_at_startup_forgets_the_refused_repository",
        |area| {
            let other = canonical_path(&fixture_repo(area))
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let risky = area.join("risky");
            fs::create_dir_all(&risky).unwrap();
            git(&risky, &["init", "-q", "-b", "main"]);
            git(&risky, &["config", "core.fsmonitor", "echo"]);
            let risky = canonical_path(&risky).unwrap();
            let risky_s = risky.to_string_lossy().into_owned();
            // Started with nothing to open from a folder in no repository.
            std::env::set_current_dir(area).unwrap();
            for (tabs, escape) in [(true, false), (false, false), (true, true), (false, true)] {
                let config = CtrlGitConfig {
                    open_repo_tabs: if tabs {
                        vec![other.clone()]
                    } else {
                        Vec::new()
                    },
                    last_opened_repo: tabs.then(|| other.clone()),
                    reopen_tabs_at_startup: true,
                    ..test_config()
                };
                let what = format!("tabs {tabs}, escape {escape}");
                let ctx = egui::Context::default();
                ctx.enable_accesskit();
                let app = CtrlGitApp::started(&ctx, Some(risky.clone()), config);
                let mut d = Driver::around(ctx, app);
                d.settle();
                assert!(
                    trust_question(&d.app).is_some_and(|(path, _)| path == risky_s),
                    "{what}: not asked"
                );
                if escape {
                    d.key(Key::Escape, Modifiers::NONE);
                } else {
                    d.click_label("Don't Open");
                }
                d.settle();
                assert!(d.app.prompt_modal.is_none(), "{what}");
                assert_eq!(d.app.repo_root, "", "{what}");
                assert!(!d.app.open_repo_tabs.contains(&risky_s), "{what}");
                assert!(!d.app.config.open_repo_tabs.contains(&risky_s), "{what}");
                assert_eq!(
                    d.app.config.last_opened_repo,
                    tabs.then(|| other.clone()),
                    "{what}"
                );
                if tabs {
                    assert_eq!(d.app.open_repo_tabs, std::slice::from_ref(&other), "{what}");
                }
                assert_eq!(
                    status_text(&d.app),
                    format!("Not opened: risky ({risky_s})"),
                    "{what}"
                );

                // The next start does not ask again: the other tab opens, or the first screen.
                let again =
                    CtrlGitApp::started(&egui::Context::default(), None, d.app.config.clone());
                assert!(again.prompt_modal.is_none(), "{what}: asked again");
                assert_eq!(
                    again.repo_root,
                    if tabs { other.clone() } else { String::new() },
                    "{what}"
                );

                // Opened again and trusted, it opens, and *Not opened* is no longer said.
                d.app.open_repository(risky_s.clone());
                d.run_until("the question again", |app| trust_question(app).is_some());
                d.click_label("Trust and Open");
                d.run_until("the trusted repository open", |app| {
                    app.repo_root == risky_s && app.repo_state.is_some()
                });
                d.settle_until_still();
                let status = status_text(&d.app);
                assert!(!status.starts_with("Not opened"), "{what}: {status}");
                assert_eq!(
                    d.app.config.last_opened_repo.as_deref(),
                    Some(risky_s.as_str())
                );
            }
        }
    );
}

/// Review 2026-12-01b, B7: a `.git` the user may not read (permissions 000) was said "not a Git
/// folder Git uses"; the question says the permission now.
#[cfg(unix)]
#[test]
fn e2e_a_dot_git_closed_by_its_permissions_is_said_in_the_question() {
    run_isolated!(
        "e2e_a_dot_git_closed_by_its_permissions_is_said_in_the_question",
        |area| {
            use std::os::unix::fs::PermissionsExt;
            let repo = fs::canonicalize(fixture_repo(area)).unwrap();
            let dot_git = repo.join(".git");
            fs::set_permissions(&dot_git, fs::Permissions::from_mode(0o000)).unwrap();
            // Root, or a file system that ignores permissions: nothing to say.
            if fs::read_dir(&dot_git).is_ok() {
                fs::set_permissions(&dot_git, fs::Permissions::from_mode(0o755)).unwrap();
                return;
            }
            let app =
                CtrlGitApp::started(&egui::Context::default(), Some(repo.clone()), test_config());
            let question = trust_question(&app);
            fs::set_permissions(&dot_git, fs::Permissions::from_mode(0o755)).unwrap();
            let (path, listed) = question.expect("asked");
            assert_eq!(path, repo.to_string_lossy());
            assert!(
                listed.iter().any(|c| c.contains("permission denied")),
                "{listed:?}"
            );
            assert_eq!(app.repo_root, "");
        }
    );
}

/// Counter-review of review 2026-12-01b, phase 1: a folder whose `.git` file names the Git folder
/// of a repository found this session to run nothing opened with no question, through that
/// answer, while its own working tree has a submodule whose settings run a command (the check of
/// the first repository never looked at it). The answer is remembered for the folder checked.
#[test]
fn e2e_a_folder_sharing_a_checked_git_folder_is_looked_at_itself() {
    run_isolated!(
        "e2e_a_folder_sharing_a_checked_git_folder_is_looked_at_itself",
        |area| {
            let r1 = fixture_repo(area);
            let head = git_stdout(&r1, &["rev-parse", "HEAD"]).trim().to_string();
            git(
                &r1,
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    &format!("160000,{head},sub"),
                ],
            );
            git(&r1, &["commit", "-qm", "a gitlink"]);
            let r2 = area.join("r2");
            let sub = r2.join("sub");
            fs::create_dir_all(&sub).unwrap();
            fs::write(
                r2.join(".git"),
                format!("gitdir: {}\n", r1.join(".git").display()),
            )
            .unwrap();
            fs::write(
                r2.join(".gitmodules"),
                "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n",
            )
            .unwrap();
            git(&sub, &["init", "-q", "-b", "main"]);
            git(&sub, &["config", "core.fsmonitor", "echo"]);
            let r2 = canonical_path(&r2).unwrap().to_string_lossy().into_owned();

            let mut d = Driver::open(&r1);
            assert!(d.app.prompt_modal.is_none(), "the first one runs nothing");
            d.app.open_repository(r2.clone());
            d.run_until("the question for the second folder", |app| {
                trust_question(app).is_some_and(|(path, _)| path == r2)
            });
            let (_, listed) = trust_question(&d.app).unwrap();
            assert!(
                listed.iter().any(|c| c.contains("core.fsmonitor")),
                "{listed:?}"
            );
            assert_ne!(d.app.repo_root, r2);
        }
    );
}

/// Review 2026-12-01b, M4: at the window's smallest size, 800 × 500 pixels (`MIN_SIZE`) at the
/// default zoom, the first screen showed none of its three ways in. The empty sidebar and the
/// empty inspector kept their widths, the middle was 160 points wide, the toolbar went over
/// five rows and the buttons were below the window. The first screen has the window to itself
/// at every size, its three buttons whole inside it, and its eight recent repositories are
/// reached by scrolling where they do not fit.
#[test]
fn e2e_the_first_screen_shows_its_ways_in_at_the_windows_smallest_size() {
    run_isolated!(
        "e2e_the_first_screen_shows_its_ways_in_at_the_windows_smallest_size",
        |area| {
            let folder = area.join("home-folder");
            fs::create_dir_all(&folder).unwrap();
            std::env::set_current_dir(&folder).unwrap();
            let recent: Vec<String> = (0..8)
                .map(|index| {
                    let path = area.join(format!("recent-{index}"));
                    fs::create_dir_all(&path).unwrap();
                    path.display().to_string()
                })
                .collect();
            let config = CtrlGitConfig {
                recent_repos: recent,
                ..test_config()
            };
            let mut d = Driver::started_without_a_folder(config);
            let ways_in = [
                "Open a Repository…",
                "Clone a Repository…",
                "Create a New Repository…",
            ];
            // Whether `text` is drawn whole: inside the window and not cut by its clip.
            let whole = |d: &Driver, text: &str| {
                let screen = Rect::from_min_size(Pos2::ZERO, d.viewport);
                d.texts.iter().any(|hit| {
                    hit.text == text
                        && hit.clip.contains_rect(hit.rect)
                        && screen.contains_rect(hit.rect)
                })
            };
            for (width, height) in [(800.0, 500.0), (1024.0, 640.0), (1280.0, 800.0)] {
                d.viewport = vec2(width, height) / ctrlgit_core::config::UI_ZOOM_BASE;
                d.settle_until_still();
                let size = format!("{width} × {height}");
                for way_in in ways_in {
                    assert!(
                        whole(&d, way_in),
                        "{way_in} at {size}: {:?}",
                        d.visible_labels()
                    );
                }
                assert!(whole(&d, "No repository open"), "at {size}");
                // No empty panels beside it: it is in the middle of the window.
                let middle = text_rect(&d, "No repository open").center().x;
                assert!(
                    (middle - d.viewport.x / 2.0).abs() < 2.0,
                    "the first screen's middle at x {middle} in a window {} wide, at {size}",
                    d.viewport.x
                );
                assert_eq!(d.layout_problems(), Vec::<String>::new(), "at {size}");
            }

            // At the smallest size the last recent repository is below the window, and the
            // wheel brings it in.
            d.viewport = vec2(800.0, 500.0) / ctrlgit_core::config::UI_ZOOM_BASE;
            d.settle_until_still();
            let heading = text_rect(&d, "No repository open").center();
            hover(&mut d, heading);
            for _ in 0..10 {
                if whole(&d, "recent-7") {
                    break;
                }
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -150.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                for _ in 0..20 {
                    d.step(Vec::new());
                }
            }
            assert!(whole(&d, "recent-7"), "{:?}", d.visible_labels());

            // Back at the top, a way in is a click away.
            hover(&mut d, heading);
            for _ in 0..10 {
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, 600.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
            }
            d.settle_until_still();
            d.click_label("Clone a Repository…");
            assert!(d.app.clone_repo_modal.is_open);
        }
    );
}

/// `Ctrl+T` opens a tab with the first screen, as the Shortcuts page says, not the folder dialog
/// (`Ctrl+O`): the repository left keeps its tab, and the one opened from the new tab takes its
/// place (interface review 0.33, C4).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_new_tab__e2e_ctrl_t_shows_the_first_screen_and_a_repository_takes_its_place() {
    run_isolated!(
        "repo_new_tab__e2e_ctrl_t_shows_the_first_screen_and_a_repository_takes_its_place",
        |area| {
            let repo1 = fixture_repo(area);
            let repo2 = area.join("second_repo");
            fs::create_dir_all(&repo2).unwrap();
            git(&repo2, &["init", "-q", "-b", "main"]);
            git(&repo2, &["config", "user.name", "Test User"]);
            git(&repo2, &["config", "user.email", "test@example.com"]);
            git(&repo2, &["commit", "-q", "--allow-empty", "-m", "second"]);
            let repo2 = canonical_path(&repo2)
                .unwrap()
                .to_string_lossy()
                .to_string();
            let mut d = Driver::open(&repo1);
            d.settle();
            let repo1 = d.app.repo_root.clone();
            let repo2_name = "second_repo (main)".to_string();
            let dialogs = crate::dialog::DIALOGS_REQUESTED.with(|count| count.get());

            d.key(Key::T, Modifiers::COMMAND);
            d.settle_until_still();
            assert!(
                d.app.repo_root.is_empty(),
                "the new tab shows no repository"
            );
            assert_eq!(
                d.app.open_repo_tabs,
                vec![repo1.clone(), String::new()],
                "the repository left keeps its tab; the new one is last"
            );
            assert_eq!(
                crate::dialog::DIALOGS_REQUESTED.with(|count| count.get()),
                dialogs,
                "no folder dialog"
            );
            assert!(d.has("Open a Repository…"), "{:?}", d.visible_labels());
            assert!(
                d.has("New Tab"),
                "the tab is named: {:?}",
                d.visible_labels()
            );
            assert!(!d.app.config.open_repo_tabs.contains(&String::new()));

            // A second Ctrl+T says why it opens nothing.
            d.key(Key::T, Modifiers::COMMAND);
            d.settle();
            assert_eq!(status_text(&d.app), crate::app::NEW_TAB_SHOWN);
            assert_eq!(d.app.open_repo_tabs.len(), 2);

            // Opened from the new tab, a repository takes its place.
            d.app.open_repository(repo2.clone());
            d.settle_until_still();
            assert_eq!(d.app.repo_root, repo2);
            assert_eq!(d.app.open_repo_tabs, vec![repo1.clone(), repo2.clone()]);

            // A repository already in a tab is shown there (opened from the new tab, picked in
            // the palette's tab list), and the new tab stays, as a browser's.
            d.click_label("File");
            d.click_label("New Tab");
            d.settle_until_still();
            assert!(d.app.repo_root.is_empty());
            d.app.open_repository(repo1.clone());
            d.settle_until_still();
            assert_eq!(d.app.repo_root, repo1);
            assert_eq!(
                d.app.open_repo_tabs,
                vec![repo1.clone(), repo2.clone(), String::new()]
            );

            // The palette's New Tab shows the new tab there is, and adds none.
            d.app.execute_palette_command(PaletteCommand::NewTab);
            d.settle_until_still();
            assert!(d.app.repo_root.is_empty());
            assert_eq!(d.app.open_repo_tabs.len(), 3);

            // Switching to another tab and back leaves the new tab where it is, as a browser's.
            d.key(Key::Tab, Modifiers::CTRL);
            d.settle_until_still();
            assert_eq!(d.app.repo_root, repo1);
            assert_eq!(
                d.app.open_repo_tabs,
                vec![repo1.clone(), repo2.clone(), String::new()],
                "a switch keeps the new tab"
            );
            d.key(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT);
            d.settle_until_still();
            assert!(d.app.repo_root.is_empty(), "back on the new tab");
            // The tab on the bar, not the recent repository the first screen lists.
            let tab = d
                .widget_matches(&repo2_name)
                .into_iter()
                .map(|w| w.rect.center())
                .min_by(|a, b| a.y.total_cmp(&b.y))
                .unwrap_or_else(|| panic!("no tab: {:?}", d.visible_labels()));
            d.click(tab);
            d.settle_until_still();
            assert_eq!(d.app.repo_root, repo2);
            assert_eq!(
                d.app.open_repo_tabs.len(),
                3,
                "a click on a tab keeps it too"
            );
            d.key(Key::Tab, Modifiers::CTRL);
            d.settle_until_still();
            assert!(d.app.repo_root.is_empty());
            d.key(Key::W, Modifiers::COMMAND);
            d.settle_until_still();
            assert_eq!(d.app.open_repo_tabs, vec![repo1.clone(), repo2.clone()]);
            assert!(!d.app.repo_root.is_empty(), "a repository is shown again");
        }
    );
}

/// `Ctrl+W` closes the file shown, then the tab; with one tab it closes only the file, and
/// then says why the tab stays: it opened the folder dialog (interface review 0.33, X7).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_close_tab__e2e_ctrl_w_with_one_tab_closes_the_file_and_says_why_the_tab_stays() {
    run_isolated!(
        "repo_close_tab__e2e_ctrl_w_with_one_tab_closes_the_file_and_says_why_the_tab_stays",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let root = d.app.repo_root.clone();
            let dialogs = crate::dialog::DIALOGS_REQUESTED.with(|count| count.get());
            d.app.open_file_in_editor("a.txt".to_string());
            d.settle_until_still();
            assert!(d.app.editor_file_path.is_some());
            d.click_label("File");
            assert!(d.has("Close File"), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            d.key(Key::W, Modifiers::COMMAND);
            d.settle_until_still();
            assert!(d.app.editor_file_path.is_none(), "the file closes first");
            assert_eq!(d.app.open_repo_tabs, vec![root.clone()]);

            // The palette's Close, which shows Ctrl+W, does what Ctrl+W does: the file first.
            d.app.open_file_in_editor("a.txt".to_string());
            d.settle_until_still();
            let context = d.app.palette_context();
            assert_eq!(
                PaletteCommand::CloseRepoTab.title_in(&context),
                crate::modals::command_palette::CLOSE_FILE_TITLE
            );
            assert_eq!(PaletteCommand::CloseRepoTab.unavailable(&context), None);
            d.app.execute_palette_command(PaletteCommand::CloseRepoTab);
            d.settle_until_still();
            assert!(
                d.app.editor_file_path.is_none(),
                "the palette closes the file too"
            );
            assert_eq!(d.app.open_repo_tabs, vec![root.clone()]);
            assert_eq!(
                PaletteCommand::CloseRepoTab.unavailable(&d.app.palette_context()),
                Some(crate::app::ONLY_TAB)
            );

            d.key(Key::W, Modifiers::COMMAND);
            d.settle_until_still();
            assert_eq!(
                d.app.open_repo_tabs,
                vec![root.clone()],
                "the only tab stays"
            );
            assert_eq!(d.app.repo_root, root);
            assert_eq!(
                crate::dialog::DIALOGS_REQUESTED.with(|count| count.get()),
                dialogs,
                "no folder dialog"
            );
            assert_eq!(status_text(&d.app), crate::app::ONLY_TAB);

            d.click_label("File");
            let entry = format!("Close Tab {}", crate::keys::Shortcut::CloseTab.label());
            assert_eq!(d.enabled(&entry), Some(false), "off, saying why");
        }
    );
}

/// The repository's name in the title bar shows the Repositories view, with the sidebar when it
/// is hidden, as *View: Toggle Repositories View* does; a second click hides it. The click
/// turned the view on in a hidden sidebar, and nothing showed (interface review 0.33, X8).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_repositories_view__e2e_the_name_in_the_title_bar_shows_it_with_the_sidebar() {
    run_isolated!(
        "repo_repositories_view__e2e_the_name_in_the_title_bar_shows_it_with_the_sidebar",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            d.app.toggle_sidebar();
            d.settle_until_still();
            assert!(!d.app.is_sidebar_visible());
            let name = |d: &Driver| {
                d.texts
                    .iter()
                    .filter(|hit| hit.text == "repo")
                    .map(|hit| hit.rect.center())
                    .min_by(|a, b| a.y.total_cmp(&b.y))
                    .expect("the repository's name in the title bar")
            };
            let at = name(&d);
            d.click(at);
            d.settle_until_still();
            assert!(d.app.is_sidebar_visible(), "the sidebar comes back");
            assert!(d.app.sidebar_state.show_repo_manager);
            assert!(d.has("Back to repository"), "{:?}", d.visible_labels());

            let at = name(&d);
            d.click(at);
            d.settle_until_still();
            assert!(
                !d.app.sidebar_state.show_repo_manager,
                "a second click hides it"
            );
        }
    );
}

/// `Ctrl+Q` quits as *File → Quit* does, its key shown there (interface review 0.33, C4); not
/// from a text field or under a dialog.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_quit__e2e_ctrl_q_closes_the_window_as_file_quit() {
    run_isolated!(
        "app_quit__e2e_ctrl_q_closes_the_window_as_file_quit",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            d.click_label("File");
            let quit = format!("Quit {}", crate::keys::Shortcut::Quit.label());
            assert_eq!(d.enabled(&quit), Some(true), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(!d.close_asked);

            d.key(Key::Q, Modifiers::COMMAND);
            d.settle();
            assert!(d.close_asked, "Ctrl+Q asks the window to close");
        }
    );
}

/// *Delete Category…* of a category with repositories asks under its row and says where they
/// go; *Cancel* keeps it (interface review 0.33, B4: it went at once, with no Undo).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_categories__e2e_deleting_a_category_with_repositories_asks_where_they_go() {
    run_isolated!(
        "repo_categories__e2e_deleting_a_category_with_repositories_asks_where_they_go",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_repositories_view(&mut d);
            let held = vec![d.app.repo_root.clone()];
            d.app.config.repo_groups = vec![
                ctrlgit_core::config::RepoGroup {
                    name: "Mine".into(),
                    repos: held.clone(),
                },
                ctrlgit_core::config::RepoGroup {
                    name: "Work".into(),
                    repos: Vec::new(),
                },
            ];
            d.settle();
            let first = "Mine".to_string();

            let open_menu = |d: &mut Driver| {
                d.click_label(&format!("Category Options: {first}"));
                d.settle();
            };
            open_menu(&mut d);
            d.click_label("\u{E4A6} Delete Category…");
            d.settle();
            let question = format!(
                "Delete the category '{first}'? Its repository moves to 'Work'; nothing is removed from disk."
            );
            assert!(d.has(&question), "{:?}", d.visible_labels());
            assert_eq!(d.app.config.repo_groups.len(), 2, "not deleted yet");
            d.click_label("Cancel");
            d.settle();
            assert!(!d.has(&question));
            assert_eq!(d.app.config.repo_groups.len(), 2, "Cancel keeps it");

            open_menu(&mut d);
            d.click_label("\u{E4A6} Delete Category…");
            d.settle();
            d.click_label("Delete Category");
            d.settle();
            assert_eq!(d.app.config.repo_groups.len(), 1);
            assert_eq!(d.app.config.repo_groups[0].name, "Work");
            assert_eq!(d.app.config.repo_groups[0].repos, held, "moved to Work");

            // An empty category has nothing to ask about.
            d.app
                .config
                .repo_groups
                .push(ctrlgit_core::config::RepoGroup {
                    name: "Empty".into(),
                    repos: Vec::new(),
                });
            d.settle();
            d.click_label("Category Options: Empty");
            d.settle();
            d.click_label("\u{E4A6} Delete Category");
            d.settle();
            assert!(
                !d.app.config.repo_groups.iter().any(|g| g.name == "Empty"),
                "gone at once"
            );
        }
    );
}

/// The row of `name` in the Repositories view, opened by a click on the name in the title bar.
fn click_the_row_of_the_repository_shown(d: &mut Driver, name: &str) {
    let title = d
        .texts
        .iter()
        .filter(|hit| hit.text == name)
        .map(|hit| hit.rect.center())
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("the name in the title bar");
    d.click(title);
    d.settle_until_still();
    assert!(d.app.repositories_view_shown(), "the list is shown");
    let right = d.app.config.sidebar_width.clamp(140.0, 600.0);
    let row = d
        .texts
        .iter()
        .filter(|hit| hit.text == name && hit.center.x < right && hit.center.y > TOOLBAR_HEIGHT)
        .map(|hit| hit.center)
        .next_back()
        .unwrap_or_else(|| panic!("no row {name}: {:?}", d.visible_labels()));
    d.click(row);
    d.settle();
    d.run_until("the reads to end", |app| {
        !app.is_refreshing && app.reads_pending == 0
    });
    d.settle();
}

fn says_already_open(d: &Driver, repo: &Path) {
    let name = repo.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        status_text(&d.app).contains(&format!(
            "Already open: {name}; nothing was reloaded, to keep your unsaved work"
        )),
        "{:?}",
        status_text(&d.app)
    );
    assert!(d.app.prompt_modal.is_none(), "nothing asked");
}

/// Asked again for the repository shown (its row in the Repositories view, its folder dropped
/// on the window), CtrlGit stays: picks of the merge tool, an editor's text and a rebase plan
/// not saved are kept (review of the 0.34, I2).
#[test]
fn repo_open__e2e_the_repository_shown_asked_again_keeps_unsaved_work() {
    run_isolated!(
        "repo_open__e2e_the_repository_shown_asked_again_keeps_unsaved_work",
        |area| {
            // Picks in the merge tool, and the list closed on the click.
            let repo = merge_conflict_repo(&area.join("picks"));
            let name = repo.file_name().unwrap().to_string_lossy().into_owned();
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some() && !app.is_refreshing
            });
            d.settle();
            d.click_label("Take all of B");
            d.settle();
            click_the_row_of_the_repository_shown(&mut d, &name);
            says_already_open(&d, &repo);
            assert!(!d.app.repositories_view_shown(), "the list closes");
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the tool");
            assert!(editor.has_unsaved_work(), "the picks stay");
            // The same, its folder dropped on the window.
            d.drop_paths(std::slice::from_ref(&repo));
            d.settle();
            says_already_open(&d, &repo);
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| editor.has_unsaved_work())
            );
            drop(d);

            // A rebase plan being edited.
            let repo = fixture_repo(&area.join("plan"));
            let name = repo.file_name().unwrap().to_string_lossy().into_owned();
            let mut d = Driver::open(&repo);
            d.context_click_label("second");
            d.click_label("\u{E026} Interactive rebase from here...");
            d.target("Start Rebase")
                .expect("the plan's editor is shown");
            d.key(Key::E, Modifiers::NONE);
            d.settle();
            assert!(d.app.rebase_editor.as_ref().unwrap().is_modified());
            click_the_row_of_the_repository_shown(&mut d, &name);
            says_already_open(&d, &repo);
            assert!(
                d.app
                    .rebase_editor
                    .as_ref()
                    .is_some_and(|editor| editor.is_modified()),
                "the plan stays"
            );
        }
    );
}

/// Work begun while the repository clicked is looked at (text typed in an editor before the
/// check answers) is asked about before that repository opens over it, as it is before a
/// click; so it is when the repository is trusted from its question (review of the 0.34,
/// minor 13).
#[test]
fn repo_open__e2e_work_begun_during_the_trust_check_is_asked_about() {
    run_isolated!(
        "repo_open__e2e_work_begun_during_the_trust_check_is_asked_about",
        |area| {
            let first = fixture_repo(&area.join("first"));
            let second = fixture_repo(&area.join("second"));
            let third = fixture_repo(&area.join("third"));
            fs::write(third.join(".gitattributes"), "*.txt filter=mine\n").expect("attributes");
            git(&third, &["config", "filter.mine.clean", "cat"]);
            let shown = |path: &Path| path.display().to_string();
            let asks_to_leave_for = |d: &Driver, target: &Path| {
                assert!(
                    matches!(
                        &d.app.prompt_modal,
                        Some(PromptModal::LeaveConfirm {
                            target: LeaveTarget::OpenRepository(path),
                            ..
                        }) if Path::new(path) == target
                    ),
                    "asked first: {:?}",
                    d.app.prompt_modal.is_some()
                );
            };
            let typed_meanwhile = |d: &mut Driver| {
                d.app.open_file_in_editor("a.txt".into());
                d.settle();
                assert!(!d.app.editors["a.txt"].is_dirty());
                (
                    d.app.unsaved_work(false).is_empty(),
                    d.app.trust_check.is_none(),
                )
            };

            // A repository looked at, with nothing to trust.
            let mut d = Driver::open(&first);
            assert_eq!(typed_meanwhile(&mut d), (true, true));
            d.app.open_repository(shown(&second));
            assert!(d.app.trust_check.is_some(), "looked at on a thread");
            d.app
                .editors
                .get_mut("a.txt")
                .expect("the editor")
                .text
                .push_str("typed meanwhile\n");
            d.run_until("the question, or the repository", |app| {
                app.prompt_modal.is_some() || app.repo_root == shown(&second)
            });
            asks_to_leave_for(&d, &second);
            d.settle();
            assert!(d.has("Leave This Repository?"), "{:?}", d.visible_labels());
            d.click_label("Stay (Esc)");
            assert_eq!(d.app.repo_root, shown(&first));
            assert!(
                d.app.editors["a.txt"].text.ends_with("typed meanwhile\n"),
                "the text stays"
            );
            d.app.open_repository(shown(&second));
            asks_to_leave_for(&d, &second);
            d.settle();
            d.click_label("Leave anyway");
            d.run_until("the second repository", |app| {
                app.repo_root == shown(&second) && app.repo_state.is_some()
            });

            // A repository trusted from its question.
            assert_eq!(typed_meanwhile(&mut d), (true, true));
            d.app.open_repository(shown(&third));
            assert!(d.app.trust_check.is_some(), "looked at on a thread");
            d.app
                .editors
                .get_mut("a.txt")
                .expect("the editor")
                .text
                .push_str("typed meanwhile\n");
            d.run_until("the trust question", |app| {
                matches!(app.prompt_modal, Some(PromptModal::TrustRepository { .. }))
            });
            d.settle();
            d.click_label("Trust and Open");
            asks_to_leave_for(&d, &third);
            assert_eq!(d.app.repo_root, shown(&second));
            d.settle();
            d.click_label("Leave anyway");
            d.run_until("the third repository", |app| {
                app.repo_root == shown(&third) && app.repo_state.is_some()
            });
        }
    );
}
