//! The command palette's commands and second steps, and the setup the window offers before an
//! action fails: Commit and Push, the identity and signing, Create Pull Request, the git check
//! and the first screen (the `feature-completeness` skill).

use super::*;
use crate::modals::{PaletteCommand, PaletteMode, PickKind};

/// Ctrl+Shift+P with `query` typed.
pub(super) fn palette_with(d: &mut Driver, query: &str) {
    d.key(
        Key::P,
        Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        },
    );
    assert!(d.app.command_palette.is_open);
    d.type_text(query);
    d.settle();
}

/// *Git: Force Push…* replaces commits on the remote: in the warning's color in the palette, as
/// its button is, and dimmed as any other when it can't run (0.34 plan, phase 8).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn sync_force_push__e2e_the_palette_shows_it_in_the_warning_color() {
    run_isolated!(
        "sync_force_push__e2e_the_palette_shows_it_in_the_warning_color",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let color = |d: &mut Driver, title: &str| {
                let root = d.app.repo_root.clone();
                d.app
                    .command_palette
                    .open(crate::modals::command_palette::PaletteMode::Commands, &root);
                d.app.command_palette.query = format!("> {}", title.trim_end_matches('…'));
                d.settle();
                let hit = d.texts.iter().find(|t| t.text == title);
                hit.unwrap_or_else(|| panic!("{title}: {:?}", d.visible_labels()))
                    .color
            };
            let title = crate::labels::PALETTE_FORCE_PUSH;
            assert_eq!(color(&mut d, title), crate::theme::text_dim(), "no remote");
            let origin = area.join("origin.git");
            git(
                area,
                &["init", "--bare", "-q", origin.to_str().expect("UTF-8")],
            );
            git(
                &repo,
                &["remote", "add", "origin", origin.to_str().expect("UTF-8")],
            );
            git(&repo, &["push", "-q", "-u", "origin", "main"]);
            d.app.command_palette.close();
            d.app.refresh_state();
            d.run_until("the remote", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| !repo.remotes.is_empty())
            });
            assert_eq!(color(&mut d, title), crate::theme::warning());
            assert_eq!(
                color(&mut d, "Git: Push to Remote"),
                crate::theme::text_primary()
            );
        }
    );
}

/// Fields and painted rows have names a screen reader says (and a test finds them by).
#[test]
fn e2e_dialog_fields_palette_rows_and_settings_pages_are_named() {
    run_isolated!(
        "e2e_dialog_fields_palette_rows_and_settings_pages_are_named",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let named = |d: &Driver, label: &str, role: Role| {
                d.widget_matches(label).iter().any(|w| w.role == role)
            };

            d.app.execute_palette_command(PaletteCommand::CreateBranch);
            d.settle();
            assert!(
                named(&d, "Branch name", Role::TextInput),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);

            palette_with(&mut d, "stage all");
            assert!(named(&d, "Git: Stage All Changes", Role::Button));
            d.key(Key::Escape, Modifiers::NONE);

            d.key(Key::Comma, Modifiers::CTRL);
            assert!(named(&d, "Git & Identity", Role::Tab));
            d.click_label("Git & Identity");
            assert!(named(&d, "Author Name", Role::TextInput));
            assert!(named(&d, "Signing key", Role::TextInput));
        }
    );
}

#[test]
fn e2e_the_palette_switches_and_merges_branches_in_two_steps() {
    run_isolated!(
        "e2e_the_palette_switches_and_merges_branches_in_two_steps",
        |area| {
            let repo = fixture_repo(area);
            let feature = commit_on_branch(&repo, "feature", "f.txt");
            let mut d = Driver::open(&repo);

            palette_with(&mut d, "merge branch into current");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(d.app.command_palette.mode, PaletteMode::Pick);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::MergeIntoCurrent)
            );
            assert!(d.has("Merge into 'main'"), "{:?}", d.visible_labels());
            let offered: Vec<&str> = d
                .app
                .command_palette
                .pick_items
                .iter()
                .map(|item| item.value.as_str())
                .collect();
            assert_eq!(
                offered,
                ["feature"],
                "the branch checked out is not offered"
            );

            d.type_text("feat");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            assert!(!d.app.command_palette.is_open);
            d.run_until("the merge", |app| {
                app.repo_state.as_ref().is_some_and(|repo| {
                    repo.rows.iter().any(|row| row.hash == feature)
                        && repo.head.as_deref() == Some(feature.as_str())
                })
            });
            assert_eq!(
                head_hash(&repo),
                feature,
                "a fast-forward merge of 'feature'"
            );

            // The same second step switches branch.
            git(&repo, &["checkout", "-q", "-b", "other"]);
            git(&repo, &["checkout", "-q", "main"]);
            d.app.refresh_state();
            d.run_until("the new branch", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.branches.iter().any(|b| b.name == "other"))
            });
            palette_with(&mut d, "switch to branch");
            d.key(Key::Enter, Modifiers::NONE);
            d.type_text("other");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the checkout", current_branch_is("other"));
        }
    );
}

#[test]
fn e2e_the_palette_offers_only_what_opens_a_repository_without_one() {
    run_isolated!(
        "e2e_the_palette_offers_only_what_opens_a_repository_without_one",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.repo_state = None;
            d.app.repo_root.clear();
            d.settle();

            palette_with(&mut d, "");
            assert!(d.has("File: Open Repository…"), "{:?}", d.visible_labels());

            let listed: Vec<PaletteCommand> = d
                .app
                .command_palette
                .matching_commands
                .iter()
                .map(|row| row.command)
                .collect();
            assert!(listed.contains(&PaletteCommand::InitRepo));
            assert!(listed.contains(&PaletteCommand::CloneRepo));
            // Looks at CtrlGit's releases, under Help as in the menu.
            assert!(listed.contains(&PaletteCommand::CheckForUpdates));
            assert!(
                PaletteCommand::CheckForUpdates
                    .title()
                    .starts_with("Help: Check for Updates")
            );
            // One command opens a repository, in a tab of its own.
            assert!(
                !listed
                    .iter()
                    .any(|command| command.title().contains("New Repository Tab")),
                "{listed:?}"
            );
            // What can't run comes after, dimmed with its reason (interface review 0.33, C5).
            let rows = &d.app.command_palette.matching_commands;
            let first_dimmed = rows
                .iter()
                .position(|row| row.unavailable.is_some())
                .unwrap_or(rows.len());
            assert!(
                rows[first_dimmed..]
                    .iter()
                    .all(|row| row.unavailable.is_some())
            );
            for command in [PaletteCommand::Push, PaletteCommand::Commit] {
                let row = rows.iter().find(|row| row.command == command).unwrap();
                assert_eq!(
                    row.unavailable,
                    Some("Open a repository first"),
                    "{command:?}"
                );
            }

            // Searched for, it is there with the reason.
            d.app.command_palette.query = "> push to remote".into();
            d.settle();
            assert!(d.has("Git: Push to Remote"));
            assert!(d.has("Open a repository first"));
            d.key(Key::Escape, Modifiers::NONE);

            // Create New Repository opens the Repositories window on Init.
            d.app.execute_palette_command(PaletteCommand::InitRepo);
            d.settle();
            assert!(d.app.clone_repo_modal.is_open);
            assert_eq!(
                d.app.clone_repo_modal.tab,
                crate::modals::clone_repo::RepoTab::Init
            );
        }
    );
}

#[test]
fn e2e_commit_and_push_pushes_once_the_commit_is_made() {
    run_isolated!(
        "e2e_commit_and_push_pushes_once_the_commit_is_made",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            fs::write(me.join("new.txt"), "new\n").expect("write new.txt");
            git(&me, &["add", "new.txt"]);
            let mut d = Driver::open(&me);
            open_working_changes(&mut d.app);
            d.settle();

            // *Push* beside the commit button: the button says it, and the choice is kept.
            let push_box = d
                .widget_matches("Push")
                .into_iter()
                .find(|widget| widget.role == Role::CheckBox)
                .expect("the Push box beside the commit button")
                .center;
            d.click(push_box);
            d.settle();
            assert!(d.app.inspector_state.push_after_commit);
            assert!(d.app.config.commit_push_after, "kept in the settings");

            d.click_label(&crate::inspector::commit_message_hint());
            d.type_text("add new");
            d.settle();
            assert!(
                d.has("Commit and push changes to 1 file"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Commit and push changes to 1 file");
            d.run_until("the commit on the remote", |_| {
                git_stdout(&origin, &["log", "-1", "--format=%s", "main"]).trim() == "add new"
            });
            assert_eq!(
                git_stdout(&origin, &["rev-parse", "main"]).trim(),
                head_hash(&me),
                "the remote has the commit just made"
            );
        }
    );
}

/// *Amend Last Commit and Push…* of a commit already on the remote: the amend is made, the
/// push git refuses is explained, and *Force Push* asks before anything is
/// forced; never a Pull, which would bring the old commit back.
#[test]
fn e2e_an_amended_pushed_commit_asks_to_replace_the_remote_after_the_commit() {
    run_isolated!(
        "e2e_an_amended_pushed_commit_asks_to_replace_the_remote_after_the_commit",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let pushed = git_stdout(&origin, &["rev-parse", "main"])
                .trim()
                .to_string();
            fs::write(me.join("new.txt"), "new\n").expect("write new.txt");
            git(&me, &["add", "new.txt"]);
            let mut d = Driver::open(&me);
            d.app.inspector_state.push_after_commit = true;
            d.click_label("Changes");
            d.click_label("Amend");
            d.run_until("the amended commit known as pushed", |app| {
                app.inspector_state.amend_published
                    && !app.inspector_state.commit_message.is_empty()
            });
            d.settle();
            // The button says a question comes before the push.
            assert!(
                d.has("Amend Last Commit and Push…"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.layout_problems(), Vec::<String>::new());
            d.click_label("Amend Last Commit and Push…");
            d.run_until("the replace question", |app| {
                matches!(app.prompt_modal, Some(PromptModal::ReplaceRemote { .. }))
            });
            d.settle();
            assert_ne!(head_hash(&me), pushed);
            assert_eq!(
                git_stdout(&origin, &["rev-parse", "main"]).trim(),
                pushed,
                "nothing was forced onto the remote yet"
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|l| l.starts_with("You rewrote 'main' here")),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Force Push with Lease");
            d.run_until("the force push", |app| {
                app.local_jobs_pending == 0 && app.prompt_modal.is_none()
            });
            assert_eq!(
                git_stdout(&origin, &["rev-parse", "main"]).trim(),
                head_hash(&me),
                "the amended commit replaced the old one"
            );
        }
    );
}

#[test]
fn e2e_the_palette_commits_and_pushes_or_says_what_is_missing() {
    run_isolated!(
        "e2e_the_palette_commits_and_pushes_or_says_what_is_missing",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            fs::write(me.join("new.txt"), "new\n").expect("write new.txt");
            git(&me, &["add", "new.txt"]);
            let mut d = Driver::open(&me);

            // No summary yet: the commit box, with the keyboard in it, and why.
            d.app.execute_palette_command(PaletteCommand::CommitAndPush);
            d.settle();
            assert!(d.app.inspector_state.is_working_tree);
            assert!(!status_text(&d.app).is_empty());
            assert_eq!(git_stdout(&me, &["log", "--format=%s"]).lines().count(), 1);

            d.app.inspector_state.commit_message = "from the palette".into();
            d.app.execute_palette_command(PaletteCommand::CommitAndPush);
            d.run_until("the commit on the remote", |_| {
                git_stdout(&origin, &["log", "-1", "--format=%s", "main"]).trim()
                    == "from the palette"
            });
        }
    );
}

#[test]
fn e2e_the_commit_box_asks_for_a_name_before_git_refuses_the_commit() {
    run_isolated!(
        "e2e_the_commit_box_asks_for_a_name_before_git_refuses_the_commit",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["config", "--unset", "user.name"]);
            git(&repo, &["config", "--unset", "user.email"]);
            let mut d = Driver::open(&repo);
            open_working_changes(&mut d.app);
            d.settle();
            assert!(
                d.has("Git doesn't know your name and email yet: commits will be refused."),
                "{:?}",
                d.visible_labels()
            );
            // The note takes its room: the commit button stays in the window.
            assert!(d.has("Stage files to commit"), "{:?}", d.visible_labels());
            assert_eq!(d.layout_problems(), Vec::<String>::new());
            d.click_label("Set Name and Email…");
            assert_eq!(d.app.active_tab, AppTab::Settings);
            assert_eq!(
                d.app.settings_state.active_category,
                crate::settings::SettingsCategory::GitIdentity
            );
            d.app.settings_state.git_name_input = "Ada".into();
            d.app.settings_state.git_email_input = "ada@example.invalid".into();
            d.settle();
            d.click_label("Apply to Current Repository");
            d.run_until("the identity read again", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.identity.name == "Ada")
            });
            d.key(Key::Escape, Modifiers::NONE);
            open_working_changes(&mut d.app);
            d.settle();
            assert!(!d.has("Git doesn't know your name and email yet: commits will be refused."));
        }
    );
}

#[test]
fn e2e_commit_signing_is_set_up_in_settings_and_followed_by_the_commit_box() {
    run_isolated!(
        "e2e_commit_signing_is_set_up_in_settings_and_followed_by_the_commit_box",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert!(!d.app.inspector_state.gpg_sign);
            d.app
                .execute_palette_command(PaletteCommand::OpenIdentitySettings);
            d.settle();
            assert!(d.has("Commit Signing"), "{:?}", d.visible_labels());

            // The page is longer than the window: the search brings the card up.
            d.app.settings_state.search_query = "signing".into();
            d.settle();
            // "SSH" is also a page of Settings: the format's radio button.
            let ssh = d
                .widget_matches("SSH")
                .into_iter()
                .find(|widget| widget.role == Role::RadioButton)
                .expect("the SSH format")
                .center;
            d.click(ssh);
            d.settle();
            assert_eq!(d.app.settings_state.signing_format_input, "ssh");
            assert!(d.has("SSH signing needs a key: git refuses to sign without one"));
            d.app.settings_state.signing_key_input =
                "key::ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample e2e".into();
            // A key typed: the warning goes, and the rows under it move up.
            d.settle();
            assert!(!d.has("SSH signing needs a key: git refuses to sign without one"));
            d.click_label("Sign every commit");
            d.settle();
            assert!(d.app.settings_state.sign_commits_input);
            d.click_label("Apply Signing to Current Repository");
            // The switch writes `commit.gpgSign` by itself (review 2026-11-18, B15): its read
            // back can come after the click, before Apply has written the format and the key.
            d.run_until("the signing settings read again", |app| {
                app.repo_state.as_ref().is_some_and(|repo| {
                    repo.identity.sign_commits
                        && repo.identity.signing_format == "ssh"
                        && repo.identity.signing_key.starts_with("key::ssh-ed25519")
                })
            });
            assert_eq!(
                git_stdout(&repo, &["config", "--local", "gpg.format"]).trim(),
                "ssh"
            );
            assert!(
                git_stdout(&repo, &["config", "--local", "user.signingkey"])
                    .trim()
                    .starts_with("key::ssh-ed25519")
            );
            assert_eq!(
                git_stdout(&repo, &["config", "--local", "commit.gpgsign"]).trim(),
                "true"
            );

            // The commit box follows `commit.gpgSign` until ticked by hand.
            d.key(Key::Escape, Modifiers::NONE);
            open_working_changes(&mut d.app);
            d.settle();
            assert!(
                d.app.inspector_state.gpg_sign,
                "Sign ticked as git will sign"
            );
            assert!(!d.has("Signing with SSH needs a key: none is set."));
        }
    );
}

#[test]
fn e2e_a_branch_opens_the_create_pull_request_window_from_its_menu_and_the_palette() {
    run_isolated!(
        "e2e_a_branch_opens_the_create_pull_request_window_from_its_menu_and_the_palette",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            git(&me, &["checkout", "-q", "-b", "feature"]);
            fs::write(me.join("f.txt"), "f\n").expect("write f.txt");
            git(&me, &["add", "f.txt"]);
            git(&me, &["commit", "-qm", "feature work"]);
            git(&me, &["push", "-q", "-u", "origin", "feature"]);
            git(&me, &["checkout", "-q", "main"]);
            // A GitHub remote whose host never answers, and no account for it: nothing here
            // goes on the network.
            git(
                &me,
                &[
                    "remote",
                    "set-url",
                    "origin",
                    "https://github.example.invalid/acme/widgets.git",
                ],
            );
            fs::write(me.join("a.txt"), "changed\n").expect("edit a.txt");
            let mut d = Driver::open(&me);
            let _ = crate::external::take_opened();

            d.context_click_label("Local branch feature");
            d.settle();
            d.click_label("\u{E0A0} Create Pull Request…");
            d.run_until("the proposal", |app| {
                app.create_pr.as_ref().is_some_and(|w| !w.reading)
            });
            d.settle();
            let window = d.app.create_pr.as_ref().expect("the window");
            assert_eq!(
                window.chosen_base().map(|b| b.label()).as_deref(),
                Some("origin/main"),
                "the usual target first"
            );
            assert_eq!(window.title, "feature work", "one commit: its subject");
            // No account for the server: said before trying, with the way to add one.
            assert!(d.has("Add Account…"), "{:?}", d.visible_labels());
            assert!(
                d.has_text_starting_with(
                    "GitHub Enterprise: creating a pull request needs an account"
                ),
                "{:?}",
                d.visible_labels()
            );
            // The service's page stays one click away.
            d.click_label("Open on Web");
            assert_eq!(
                crate::external::take_opened(),
                ["https://github.example.invalid/acme/widgets/compare/main...feature?expand=1"]
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.create_pr.is_none(), "Esc closes it");

            // A branch dropped on another one: the window opens with that base chosen.
            d.app
                .run_drop_action(crate::branch_menu::DropAction::CreatePullRequest {
                    head: "feature".into(),
                    base: "main".into(),
                });
            assert_eq!(
                d.app
                    .create_pr
                    .as_ref()
                    .and_then(|w| w.chosen_base())
                    .map(|b| b.label())
                    .as_deref(),
                Some("origin/main"),
                "a local base is its remote branch"
            );
            d.app.create_pr = None;

            // From the palette, for the branch checked out.
            git(&me, &["checkout", "-q", "feature"]);
            d.app.refresh_state();
            d.run_until("feature checked out", current_branch_is("feature"));
            d.app
                .execute_palette_command(PaletteCommand::CreatePullRequest);
            d.run_until("the proposal", |app| {
                app.create_pr.as_ref().is_some_and(|w| !w.reading)
            });
            d.settle();
            assert_eq!(
                d.app
                    .create_pr
                    .as_ref()
                    .and_then(|w| w.head.local.clone())
                    .as_deref(),
                Some("feature")
            );
            d.click_label("Add Account…");
            d.settle();
            assert!(d.app.create_pr.is_none());
            assert_eq!(
                d.app.settings_state.active_category,
                crate::settings::SettingsCategory::Integrations
            );
        }
    );
}
#[test]
fn e2e_the_first_screen_lists_the_recent_repositories_and_says_when_git_is_missing() {
    run_isolated!(
        "e2e_the_first_screen_lists_the_recent_repositories_and_says_when_git_is_missing",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let path = repo.to_string_lossy().into_owned();
            d.app.config.recent_repos = vec![path.clone()];
            d.app.repo_state = None;
            d.app.repo_root.clear();
            d.settle();
            assert!(d.has("Recent"), "{:?}", d.visible_labels());
            assert!(d.has(&path));
            assert_eq!(d.layout_problems(), Vec::<String>::new());
            d.click_label("repo");
            d.run_until("the recent repository open", |app| app.repo_state.is_some());

            // A git that is not there: said above the graph, with the way to fix it.
            d.app.config.git_use_custom_executable = true;
            d.app.config.git_executable_path =
                area.join("no-such-git.exe").to_string_lossy().into_owned();
            d.settle_until_still();
            d.run_until("the banner", |app| {
                matches!(
                    app.git_check.installation,
                    Some(ctrlgit_core::ops::GitInstallation::Missing { .. })
                )
            });
            d.settle();
            assert!(d.has("Git was not found"), "{:?}", d.visible_labels());
            assert!(d.has("Choose Git Executable…"));

            d.app.config.git_use_custom_executable = false;
            d.run_until("git found again", |app| {
                matches!(
                    app.git_check.installation,
                    Some(ctrlgit_core::ops::GitInstallation::Ready { .. })
                        | Some(ctrlgit_core::ops::GitInstallation::Old { .. })
                )
            });
            d.settle();
            assert!(!d.has("Git was not found"));
        }
    );
}

#[test]
fn e2e_the_palette_continues_or_aborts_a_merge_stopped_at_conflicts() {
    run_isolated!(
        "e2e_the_palette_continues_or_aborts_a_merge_stopped_at_conflicts",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge", in_merge_with_conflicts);
            let context = d.app.palette_context();
            assert_eq!(
                PaletteCommand::ContinueOperation.unavailable(&context),
                Some("Resolve the conflicts first, then mark them resolved")
            );
            assert_eq!(PaletteCommand::AbortOperation.unavailable(&context), None);
            assert!(
                PaletteCommand::SkipCommit.unavailable(&context).is_some(),
                "a merge has no commit to skip"
            );
            d.app
                .execute_palette_command(PaletteCommand::AbortOperation);
            d.settle();
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::AbortOperationConfirm { .. })
            ));
            assert!(
                has_unmerged_files(&repo),
                "nothing aborted before the answer"
            );
        }
    );
}

/// In a narrow window a dimmed command's long title and its reason share the row: both are
/// shortened with "…", never drawn over each other (found in the real window).
#[test]
fn e2e_a_palette_row_and_its_reason_never_overlap_in_a_narrow_window() {
    run_isolated!(
        "e2e_a_palette_row_and_its_reason_never_overlap_in_a_narrow_window",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.viewport = vec2(820.0, 900.0);
            d.settle();
            let before = d.texts.clone();
            palette_with(&mut d, "continue");
            assert!(
                d.app
                    .command_palette
                    .matching_commands
                    .iter()
                    .any(|row| row.unavailable.is_some()),
                "a dimmed row with its reason"
            );
            assert_eq!(d.overlay_problems(&before), Vec::<String>::new());
        }
    );
}

/// The palette path of the commands that had none (review 2026-11-16, B14): each runs from the
/// palette, or says why not before running.
#[test]
fn e2e_the_newer_commands_run_from_the_palette_or_say_why_not() {
    run_isolated!(
        "e2e_the_newer_commands_run_from_the_palette_or_say_why_not",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "other", "HEAD~1"]);
            let mut d = Driver::open(&repo);
            d.run_until("the health of the repository", |app| {
                app.repo_health().is_some()
            });
            let context = d.app.palette_context();

            // A second step: the branch to preview with.
            d.app
                .execute_palette_command(PaletteCommand::PreviewConflicts);
            d.settle();
            assert!(d.app.command_palette.is_open);
            assert_eq!(d.app.command_palette.mode, PaletteMode::Pick);
            d.app.command_palette.close();

            // Written: the commit-graph of a repository that is not shallow.
            d.app
                .execute_palette_command(PaletteCommand::WriteCommitGraph);
            d.run_until("the commit-graph", |app| {
                app.status_message
                    .as_ref()
                    .is_some_and(|(m, _)| m.contains("Wrote the commit-graph"))
            });
            assert!(
                repo.join(".git/objects/info/commit-graph").is_file()
                    || repo.join(".git/objects/info/commit-graphs").is_dir()
            );

            // Said before they run: no hosting service, a full history, no lines selected.
            for (command, why) in [
                (PaletteCommand::CopyCommitLink, "remote"),
                (PaletteCommand::FetchFullHistory, ""),
                (PaletteCommand::ShowLineHistory, ""),
            ] {
                let reason = command
                    .unavailable(&context)
                    .unwrap_or_else(|| panic!("{command:?} offered where it can't run"));
                assert!(reason.to_lowercase().contains(why), "{command:?}: {reason}");
            }
        }
    );
}

/// *Edit: Find* opens the search of the file on screen, as Ctrl+F does, and says when there is
/// none; the palette names Ctrl+F from the single source (review 2026-11-18, B6).
#[test]
fn e2e_the_palette_finds_in_the_file_shown_or_says_there_is_none() {
    run_isolated!(
        "e2e_the_palette_finds_in_the_file_shown_or_says_there_is_none",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("list.txt"), "apple\nbanana apple\ncherry\n").unwrap();
            let mut d = Driver::open(&repo);
            assert_eq!(
                PaletteCommand::FindInFile.shortcut(),
                Some(crate::keys::Shortcut::Find)
            );
            assert!(PaletteCommand::FindInFile.title().starts_with("Edit: "));
            let reason = PaletteCommand::FindInFile
                .unavailable(&d.app.palette_context())
                .expect("nothing is shown to search");
            assert!(reason.contains("file"), "{reason}");

            // The file's view.
            d.app.open_editor_file("list.txt".into());
            d.settle();
            assert_eq!(
                PaletteCommand::FindInFile.unavailable(&d.app.palette_context()),
                None
            );
            d.app.execute_palette_command(PaletteCommand::FindInFile);
            d.settle();
            assert!(d.app.editor_view.find.open);
            assert!(!d.app.graph_search_open, "not the graph's search");
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.editor_file_path.is_none());

            // A diff of the working changes.
            let file = d
                .app
                .repo_state
                .as_ref()
                .and_then(|state| state.working.unstaged.first().cloned())
                .expect("a working-tree change");
            d.app.select_working_file(file, false);
            d.run_until("the diff", |app| app.inspector_state.diff_content.is_some());
            d.settle();
            assert_eq!(
                PaletteCommand::FindInFile.unavailable(&d.app.palette_context()),
                None
            );
            d.app.execute_palette_command(PaletteCommand::FindInFile);
            d.settle();
            assert!(d.app.inspector_state.diff_selection.view.find.open);
            assert!(!d.app.graph_search_open, "not the graph's search");
        }
    );
}

/// The ways of opening a repository of the Repositories view, and moving it to a category,
/// are commands of the palette too (docs/reviews/PIANO_UI_2026-11-17.md, point 8).
#[test]
fn e2e_the_palette_opens_a_repository_here_or_behind_and_moves_it_to_a_category() {
    run_isolated!(
        "e2e_the_palette_opens_a_repository_here_or_behind_and_moves_it_to_a_category",
        |area| {
            let (mut d, root, other, third) = super::repos::repositories_in_categories(area, false);
            d.app.sidebar_state.show_repo_manager = false;
            d.app.config.recent_repos = vec![root.clone(), other.clone(), third.clone()];
            let offered = |d: &Driver| -> Vec<String> {
                d.app
                    .command_palette
                    .pick_items
                    .iter()
                    .map(|item| item.value.clone())
                    .collect()
            };

            palette_with(&mut d, "open recent repository in background tab");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::OpenRecentInBackground)
            );
            assert_eq!(offered(&d), [other.clone(), third.clone()]);
            d.type_text("other");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(d.app.open_repo_tabs, [root.clone(), other.clone()]);
            assert_eq!(d.app.repo_root, root);

            palette_with(&mut d, "open recent repository in this tab");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::OpenRecentHere)
            );
            d.type_text("third");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            // Loaded, not only chosen: the Repositories view needs a repository on screen.
            d.run_until("third opened", |app| {
                app.repo_root == third && app.repo_state.as_ref().is_some_and(|r| r.root == third)
            });
            assert_eq!(d.app.open_repo_tabs, [third.clone(), other]);

            palette_with(&mut d, "toggle repositories view");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.app.sidebar_state.show_repo_manager);

            palette_with(&mut d, "move repository to category");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::MoveToCategory)
            );
            assert_eq!(offered(&d), ["Work"]);
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            let work = d
                .app
                .config
                .repo_groups
                .iter()
                .find(|g| g.name == "Work")
                .map(|g| g.repos.clone());
            assert_eq!(work, Some(vec![third]));
        }
    );
}

/// *Repair Git's File Status* from the palette (typed, Enter) and the Repository menu, for git in a
/// terminal: without a sparse index CtrlGit never reads `git status`, so it doesn't know git's
/// untracked cache is out of date, and still offers to repair it.
#[test]
fn e2e_the_palette_refreshes_gits_view_for_git_in_a_terminal() {
    run_isolated!(
        "e2e_the_palette_refreshes_gits_view_for_git_in_a_terminal",
        |area| {
            let repo = stale_untracked_cache_repo(area);
            git(&repo, &["config", "--unset", "index.sparse"]);
            let mut d = Driver::open(&repo);
            assert_eq!(untracked_listed(&d.app), ["dir/new.txt"]);
            let context = d.app.palette_context();
            assert_eq!(PaletteCommand::RefreshGitView.unavailable(&context), None);

            palette_with(&mut d, "Repair Git's File Status");
            d.key(Key::Enter, Modifiers::default());
            d.run_until("the refresh of git's view", |app| {
                status_text(app).contains("Git's view of the working tree is up to date")
            });
            let seen = git_stdout(&repo, &["status", "--porcelain"]);
            assert!(
                seen.contains("?? dir/new.txt") && !seen.contains("old.txt"),
                "{seen}"
            );
            assert!(!d.has(crate::app::git_view::GIT_VIEW_NOTE));
        }
    );
}

/// Review 2026-11-20 (section 6.1) and Matteo's decision of 2026-11-21: no command of the
/// palette turns on the file system monitor or the untracked cache, which CtrlGit does not use,
/// even where git's daemon runs; *Preferences: Large Repositories* is where both are switched
/// by hand.
#[test]
fn e2e_the_palette_turns_on_neither_the_untracked_cache_nor_the_monitor() {
    run_isolated!(
        "e2e_the_palette_turns_on_neither_the_untracked_cache_nor_the_monitor",
        |area| {
            let repo = fixture_repo(area);
            // A git with the builtin daemon: the monitor could be turned on.
            ctrlgit_core::ops::pretend_builtin_fsmonitor(true);
            let mut d = Driver::open(&repo);
            d.run_until("the health of the repository", |app| {
                app.repo_health().is_some()
            });

            for typed in ["untracked cache", "file system monitor"] {
                palette_with(&mut d, typed);
                let rows: Vec<&str> = d
                    .app
                    .command_palette
                    .matching_commands
                    .iter()
                    .map(|row| row.command.title())
                    .collect();
                assert!(
                    !rows.iter().any(|title| title.contains("Turn On")),
                    "{typed}: {rows:?}"
                );
                d.key(Key::Escape, Modifiers::default());
            }
            for named in ["untracked", "monitor"] {
                assert!(
                    !PaletteCommand::ALL
                        .iter()
                        .any(|command| command.title().to_lowercase().contains(named)),
                    "no command of the palette names the {named}"
                );
            }
            assert_eq!(
                git_config_origins(&repo, "core.untrackedCache"),
                "",
                "nothing was written"
            );
            assert_eq!(git_config_origins(&repo, "core.fsmonitor"), "");
        }
    );
}

/// The palette drops a stash and deletes a tag, which only a right click reached, asking first
/// as their menus do; *Preferences:* opens General, Graph View and Editor & Line Endings
/// (interface review 0.33, C1: "stash drop" found no command).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn stash_drop__e2e_the_palette_drops_a_stash_and_deletes_a_tag_asking_first() {
    run_isolated!(
        "stash_drop__e2e_the_palette_drops_a_stash_and_deletes_a_tag_asking_first",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["tag", "v1"]);
            std::fs::write(repo.join("a.txt"), "stashed\n").unwrap();
            // Only a.txt: the other change stays, which `Driver::open` waits for.
            git(
                &repo,
                &[
                    "stash",
                    "push",
                    "-q",
                    "-m",
                    "work in progress",
                    "--",
                    "a.txt",
                ],
            );
            let mut d = Driver::open(&repo);
            d.run_until("the stash and the tag read", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.stashes.is_empty() && !r.tags.is_empty())
            });

            palette_with(&mut d, "Git: Drop Stash");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(d.app.command_palette.pick_kind, Some(PickKind::DropStash));
            assert!(d.has("work in progress"), "{:?}", d.visible_labels());
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(
                d.dialog_title().as_deref(),
                Some("Drop Stash"),
                "asked first"
            );
            d.click_label("Drop Stash");
            d.run_until("the stash dropped", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.stashes.is_empty())
            });
            assert!(git_stdout(&repo, &["stash", "list"]).trim().is_empty());

            palette_with(&mut d, "Git: Delete Tag");
            // Typed after the "> " again, after the pick before: it searched files.
            assert_eq!(d.app.command_palette.query, "> Git: Delete Tag");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(d.app.command_palette.pick_kind, Some(PickKind::DeleteTag));
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "asked first");
            assert_eq!(git_stdout(&repo, &["tag"]).trim(), "v1", "not yet deleted");

            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            for (query, category) in [
                (
                    "preferences general",
                    crate::settings::SettingsCategory::General,
                ),
                (
                    "preferences graph view",
                    crate::settings::SettingsCategory::GraphView,
                ),
                (
                    "preferences editor",
                    crate::settings::SettingsCategory::Editor,
                ),
            ] {
                d.app.active_tab = AppTab::Graph;
                palette_with(&mut d, query);
                d.key(Key::Enter, Modifiers::NONE);
                d.settle();
                assert_eq!(d.app.active_tab, AppTab::Settings, "{query}");
                assert_eq!(d.app.settings_state.active_category, category, "{query}");
            }
        }
    );
}

/// In a window 700 points wide, a command that can't run keeps its whole title: its reason took
/// the row and cut it to "Git: Fast-forward Branc…". The footer says the reason of the row
/// selected, counts in the singular and says how many can't run (interface review 0.33, C2).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_command_palette__e2e_a_long_reason_leaves_the_title_whole_and_the_count_in_view() {
    run_isolated!(
        "app_command_palette__e2e_a_long_reason_leaves_the_title_whole_and_the_count_in_view",
        |area| {
            // A remote, or the reason is the short "This repository has no remote".
            let (_origin, repo) = origin_and_clone(area, "me");
            fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
            let mut d = Driver::open(&repo);
            d.viewport = vec2(700.0, 800.0);
            d.settle_until_still();
            palette_with(&mut d, "Git: Fast-forward Branch to Its Upstream");
            d.settle();
            let title = "Git: Fast-forward Branch to Its Upstream…";
            assert!(
                d.texts.iter().any(|hit| hit.text == title),
                "the title whole: {:?}",
                d.visible_labels()
            );
            let window = Rect::from_min_size(Pos2::ZERO, d.viewport);
            let count = d
                .texts
                .iter()
                .find(|hit| hit.text.contains("can't run now") || hit.text.ends_with("command"))
                .unwrap_or_else(|| panic!("the count: {:?}", d.visible_labels()));
            assert!(window.contains_rect(count.rect), "the count in view");
            // The footer's line, the count's: the reason of the row selected, before it.
            let footer_reason = d
                .texts
                .iter()
                .filter(|hit| hit.text.starts_with("No branch is behind"))
                .map(|hit| hit.rect)
                .find(|rect| (rect.center().y - count.rect.center().y).abs() < 4.0)
                .unwrap_or_else(|| panic!("the reason in the footer: {:?}", d.visible_labels()));
            assert!(
                footer_reason.right() <= count.rect.left(),
                "the reason stops before the count"
            );
        }
    );
}

/// The targeted review of 0.33, minor 25: ↑, ↓, Page Up and Page Down move the selection of
/// the palette and never the caret of its search box. ↑ moved it before "> ", and `fetch`
/// typed next gave `fetch>`, a search of files with nothing found.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_command_palette__the_arrows_move_the_selection_not_the_caret() {
    run_isolated!(
        "app_command_palette__the_arrows_move_the_selection_not_the_caret",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            palette_with(&mut d, "");
            for key in [Key::ArrowDown, Key::ArrowUp, Key::PageDown, Key::PageUp] {
                d.key(key, Modifiers::NONE);
            }
            d.key(Key::ArrowUp, Modifiers::NONE);
            // With Ctrl (⌘) held too: the search box took it to the start of the line.
            d.key(Key::ArrowUp, Modifiers::COMMAND);
            d.type_text("fetch");
            d.settle();
            assert_eq!(d.app.command_palette.query, "> fetch");
            assert!(d.has("Git: Fetch All Remotes"), "{:?}", d.visible_labels());
        }
    );
}
