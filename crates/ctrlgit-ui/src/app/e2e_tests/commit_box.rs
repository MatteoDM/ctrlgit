//! The commit box's message: the commit template, the messages written before, co-authors.

use super::*;

/// A repository whose `commit.template` is `.gitmessage`, with comment lines git drops, and a
/// `commit-msg` hook that refuses commits while `.git/block` exists.
fn template_repo(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    fs::write(
        repo.join(".git/gitmessage"),
        "# Name the ticket first\nPROJ-: \n\nWhy:\n# git drops these lines\n",
    )
    .expect("write the template");
    git(&repo, &["config", "commit.template", ".git/gitmessage"]);
    add_blocking_hook(&repo);
    repo
}

/// A `commit-msg` hook that refuses commits while `.git/block` exists.
fn add_blocking_hook(repo: &Path) {
    let hook = repo.join(".git/hooks/commit-msg");
    fs::write(
        &hook,
        "#!/bin/sh\nif [ -f .git/block ]; then echo 'blocked by the hook' >&2; exit 1; fi\n",
    )
    .expect("write hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("make executable");
    }
}

fn message(app: &CtrlGitApp) -> (String, String) {
    (
        app.inspector_state.commit_message.clone(),
        app.inspector_state.commit_description.clone(),
    )
}

fn holds_template(app: &CtrlGitApp) -> bool {
    message(app) == ("PROJ-:".to_string(), "Why:".to_string())
}

/// As `git commit` starts its editor from `commit.template`: the box starts from it (without
/// its comment lines), can't commit it unedited, starts from it again after each commit, and a
/// refused commit puts back what was typed, not the template.
#[test]
fn e2e_the_commit_box_starts_from_the_commit_template() {
    run_isolated!(
        "e2e_the_commit_box_starts_from_the_commit_template",
        |area| {
            let repo = template_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            let mut d = Driver::open_trusted(&repo);
            d.click_label("Changes");
            d.run_until("the template in the box", holds_template);
            d.click_label("Stage all");
            d.run_until("the change to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty())
            });
            // Unedited, git refuses it ("you did not edit the message"): the button says so.
            assert!(
                d.has("Edit the template to commit"),
                "{:?}",
                d.visible_labels()
            );

            // Amend starts from the last commit's message, and gives the template back.
            d.click_label("Amend");
            d.run_until("the last commit's message", |app| {
                app.inspector_state.commit_message == "second"
            });
            d.click_label("Amend");
            d.settle();
            assert!(holds_template(&d.app), "{:?}", message(&d.app));

            // A refused commit puts back what was typed, not the template after it.
            fs::write(repo.join(".git/block"), "").expect("block commits");
            d.app.inspector_state.commit_message = "PROJ-7: fix the parser".into();
            d.settle();
            d.click_label("Commit changes to 1 file");
            d.run_until("the commit to be refused", |app| {
                app.local_jobs_pending == 0 && app.inspector_state.commit_error.is_some()
            });
            d.settle();
            assert_eq!(
                message(&d.app),
                ("PROJ-7: fix the parser".to_string(), "Why:".to_string())
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);

            // Committed: as typed, and the next message starts from the template again.
            fs::remove_file(repo.join(".git/block")).expect("unblock commits");
            d.click_label("Commit changes to 1 file");
            d.run_until("the commit", |app| {
                app.local_jobs_pending == 0 && holds_template(app)
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%B"]).trim(),
                "PROJ-7: fix the parser\n\nWhy:"
            );
        }
    );
}

/// The template is set up in Settings (git's key, Apply to the repository), a missing file is
/// refused before it is written, and one git can't read is said in the commit box.
#[test]
fn e2e_the_commit_template_is_set_up_in_settings() {
    run_isolated!("e2e_the_commit_template_is_set_up_in_settings", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join(".git/gitmessage"), "feat: \n").expect("write the template");
        git(&repo, &["config", "commit.template", "nowhere.txt"]);
        let mut d = Driver::open_trusted(&repo);
        open_working_changes(&mut d.app);
        d.run_until("the template's note", |app| {
            app.repo_state.as_ref().is_some_and(|repo| {
                repo.identity
                    .commit_template
                    .as_ref()
                    .is_some_and(|template| template.message.is_err())
            })
        });
        d.settle();
        assert!(
            d.has_text_starting_with("Commit template (commit.template):"),
            "{:?}",
            d.visible_labels()
        );
        d.click_label("Commit Template Settings…");
        d.settle();
        d.app.settings_state.search_query = "template".into();
        d.settle();
        assert!(d.has("Commit Template"), "{:?}", d.visible_labels());
        assert_eq!(d.app.settings_state.commit_template_input, "nowhere.txt");

        d.app.settings_state.commit_template_input = "missing.txt".into();
        d.click_label("Apply Template to Current Repository");
        d.run_until("the refusal", |app| app.local_jobs_pending == 0);
        d.settle();
        assert_eq!(
            git_stdout(&repo, &["config", "--local", "commit.template"]).trim(),
            "nowhere.txt",
            "nothing written for a file that isn't there"
        );

        d.app.settings_state.commit_template_input = ".git/gitmessage".into();
        d.click_label("Apply Template to Current Repository");
        d.run_until("the template read again", |app| {
            app.repo_state.as_ref().is_some_and(|repo| {
                repo.identity
                    .commit_template
                    .as_ref()
                    .is_some_and(|template| template.message.as_deref() == Ok("feat:"))
            })
        });
        d.settle();
        assert_eq!(d.app.inspector_state.commit_message, "feat:");
    });
}

/// Stages every change with git and commits it with `message`, typed in the box; waits until
/// git answered.
fn commit_typed(d: &mut Driver, repo: &Path, file: &str, message: &str) {
    fs::write(repo.join(file), format!("{message}\n")).expect("change a file");
    git(repo, &["add", "-A"]);
    d.app.refresh_incremental();
    d.run_until("the change to be staged", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| r.working.staged.iter().any(|f| f.path == file))
    });
    let staged = d
        .app
        .repo_state
        .as_ref()
        .map_or(0, |r| r.working.staged.len());
    open_working_changes(&mut d.app);
    d.app.inspector_state.commit_message = message.into();
    d.settle();
    let s = if staged == 1 { "" } else { "s" };
    d.click_label(&format!("Commit changes to {staged} file{s}"));
    d.run_until("git to answer", |app| app.local_jobs_pending == 0);
    d.settle();
}

/// ↑ / ↓ in the summary bring back the messages written before in this
/// repository, also one git refused, and ↓ past the newest gives back the one being written. The
/// box's clock menu and the palette bring one back too; the history outlives CtrlGit.
#[test]
fn e2e_previous_commit_messages_come_back_with_the_arrows_the_menu_and_the_palette() {
    run_isolated!(
        "e2e_previous_commit_messages_come_back_with_the_arrows_the_menu_and_the_palette",
        |area| {
            let repo = fixture_repo(area);
            add_blocking_hook(&repo);
            let mut d = Driver::open_trusted(&repo);
            d.click_label("Changes");
            commit_typed(&mut d, &repo, "one.txt", "First message");
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "First message"
            );
            // Refused by the hook: kept all the same.
            fs::write(repo.join(".git/block"), "").expect("block commits");
            commit_typed(&mut d, &repo, "two.txt", "Second, refused\n\nIts body");
            assert!(d.app.inspector_state.commit_error.is_some());
            let file = ctrlgit_core::commit_message::MessageHistory::default_path();
            d.run_until("the history to be saved", |_| {
                fs::read_to_string(&file).is_ok_and(|text| text.contains("Second, refused"))
            });

            // ↑ from a message being written, and back with ↓.
            d.app.inspector_state.commit_message = "draft".into();
            d.app.inspector_state.commit_description.clear();
            d.app.inspector_state.focus_message = true;
            d.settle();
            d.key(Key::ArrowUp, Modifiers::NONE);
            assert_eq!(d.app.inspector_state.commit_message, "Second, refused");
            assert_eq!(d.app.inspector_state.commit_description, "Its body");
            d.key(Key::ArrowUp, Modifiers::NONE);
            assert_eq!(d.app.inspector_state.commit_message, "First message");
            assert!(d.app.inspector_state.commit_description.is_empty());
            d.key(Key::ArrowUp, Modifiers::NONE);
            assert_eq!(
                d.app.inspector_state.commit_message, "First message",
                "the oldest"
            );
            d.key(Key::ArrowDown, Modifiers::NONE);
            assert_eq!(d.app.inspector_state.commit_message, "Second, refused");
            d.key(Key::ArrowDown, Modifiers::NONE);
            assert_eq!(d.app.inspector_state.commit_message, "draft");
            assert!(d.app.inspector_state.commit_description.is_empty());

            // The palette's second step, the newest first.
            d.app
                .execute_palette_command(PaletteCommand::UsePreviousCommitMessage);
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(d.app.inspector_state.commit_message, "Second, refused");

            // The clock menu of the box.
            d.click_label("Previous Commit Messages (↑ / ↓ in the summary)");
            d.click_label("First message");
            assert_eq!(d.app.inspector_state.commit_message, "First message");

            // Kept for the next start of CtrlGit, with the draft the palette's pick replaced.
            d.run_until("the draft to be saved", |_| {
                fs::read_to_string(&file).is_ok_and(|text| text.contains("draft"))
            });
            let (saved, _) = ctrlgit_core::commit_message::MessageHistory::load(&file);
            assert_eq!(
                saved.messages(&d.app.repo_root),
                ["draft", "Second, refused\n\nIts body", "First message"]
            );

            d.click_label("Previous Commit Messages (↑ / ↓ in the summary)");
            d.click_label("Clear History");
            assert!(
                d.app
                    .inspector_state
                    .message_history
                    .messages(&d.app.repo_root)
                    .is_empty()
            );
            d.run_until("the cleared history to be saved", |_| {
                fs::read_to_string(&file).is_ok_and(|text| !text.contains("First message"))
            });
        }
    );
}

/// The person button of the commit box finds the repository's
/// authors as a name is typed (read on a thread, not yourself) and adds a `Co-authored-by`
/// trailer, once; `Name <email>` typed by hand too; and the palette lists them.
#[test]
fn e2e_co_authors_are_found_as_typed_and_added_as_trailers() {
    run_isolated!(
        "e2e_co_authors_are_found_as_typed_and_added_as_trailers",
        |area| {
            let repo = fixture_repo(area);
            for (name, email) in [
                ("Ada Lovelace", "ada@example.com"),
                ("Bob", "bob@example.com"),
            ] {
                git(
                    &repo,
                    &[
                        "-c",
                        &format!("user.name={name}"),
                        "-c",
                        &format!("user.email={email}"),
                        "commit",
                        "-q",
                        "--allow-empty",
                        "-m",
                        "work",
                    ],
                );
            }
            let mut d = Driver::open_trusted(&repo);
            open_working_changes(&mut d.app);
            d.settle();
            let button = "Add a Co-Author (Co-authored-by)";
            d.click_label(button);
            d.run_until("the authors to be read", |app| {
                app.inspector_state.coauthors_of(&app.repo_root).is_some()
            });
            d.settle();
            assert!(
                d.has("Ada Lovelace <ada@example.com>"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                !d.has("CtrlGit UI E2E <ui-e2e@example.invalid>"),
                "yourself is not offered"
            );
            d.type_text("ada");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(
                d.app.inspector_state.commit_description,
                "Co-authored-by: Ada Lovelace <ada@example.com>"
            );

            // Typed by hand.
            d.click_label(button);
            d.settle();
            d.type_text("Bea <bea@example.org>");
            d.settle();
            d.click_label("Add Bea <bea@example.org>");
            assert_eq!(
                d.app.inspector_state.commit_description,
                "Co-authored-by: Ada Lovelace <ada@example.com>\nCo-authored-by: Bea <bea@example.org>"
            );

            // The palette lists them, most commits first; one already there is not added twice.
            d.app.execute_palette_command(PaletteCommand::AddCoAuthor);
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(
                d.app
                    .inspector_state
                    .commit_description
                    .matches("Co-authored-by: Ada Lovelace")
                    .count(),
                1
            );

            // Committed: git reads them as trailers.
            git(&repo, &["add", "-A"]);
            d.app.refresh_incremental();
            d.run_until("the change to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty())
            });
            let staged = d
                .app
                .repo_state
                .as_ref()
                .map_or(0, |r| r.working.staged.len());
            d.app.inspector_state.commit_message = "Pair on the parser".into();
            d.settle();
            let s = if staged == 1 { "" } else { "s" };
            d.click_label(&format!("Commit changes to {staged} file{s}"));
            d.run_until("the commit", |app| {
                app.local_jobs_pending == 0 && app.inspector_state.commit_description.is_empty()
            });
            assert_eq!(
                git_stdout(
                    &repo,
                    &[
                        "log",
                        "-1",
                        "--format=%(trailers:key=Co-authored-by,valueonly)"
                    ]
                )
                .trim()
                .replace("\r\n", "\n"),
                "Ada Lovelace <ada@example.com>\nBea <bea@example.org>"
            );
        }
    );
}

/// At the size the window opens with (1280×820) the commit button is whole, above the status
/// bar, however the header's buttons wrap (review 2026-11-16, M36); also at 125% and 150% zoom,
/// where the same window has fewer points (W20).
#[test]
fn e2e_the_commit_button_is_whole_at_the_window_s_first_size() {
    run_isolated!(
        "e2e_the_commit_button_is_whole_at_the_window_s_first_size",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["add", "dir/b.txt"]);
            let mut failures = Vec::new();
            for zoom in [1.0, 1.25, 1.5] {
                let size = vec2(1280.0, 820.0) / zoom;
                let mut d = Driver::open(&repo);
                d.viewport = size;
                d.app.refresh_incremental();
                d.run_until("the change staged", |app| {
                    app.repo_state
                        .as_ref()
                        .is_some_and(|r| !r.working.staged.is_empty())
                });
                open_working_changes(&mut d.app);
                d.app.inspector_state.commit_message = "A summary".into();
                for _ in 0..3 {
                    d.settle_until_still();
                }
                let button = d
                    .widgets
                    .iter()
                    .find(|w| w.label.starts_with("Commit changes to"))
                    .unwrap_or_else(|| panic!("no commit button: {:?}", d.visible_labels()))
                    .rect;
                // The bar's own top: its frame starts above the buttons it holds.
                let bar: egui::Rect = d
                    .ctx
                    .data(|data| data.get_temp(crate::app::status_bar::status_bar_rect_id()))
                    .expect("the status bar");
                if button.bottom() > bar.top() {
                    failures.push(format!(
                        "at zoom {zoom} ({size:?}) the commit button {button:?} runs under the status bar {bar:?}"
                    ));
                }
            }
            assert!(failures.is_empty(), "{failures:#?}");
        }
    );
}

/// A `commit-messages.json` that cannot be read is copied aside and said once in the status bar,
/// with where the copy is (decision Q6 of the 0.34 plan); the next commit starts the history
/// again, and the copy stays.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn commit_previous_messages__e2e_a_damaged_file_is_said_with_its_copy() {
    run_isolated!(
        "commit_previous_messages__e2e_a_damaged_file_is_said_with_its_copy",
        |area| {
            let repo = fixture_repo(area);
            let file = ctrlgit_core::commit_message::MessageHistory::default_path();
            fs::create_dir_all(file.parent().expect("config folder")).expect("config folder");
            fs::write(&file, "{\"repositories\": [").expect("damage the history");
            let mut d = Driver::open_trusted(&repo);
            let copies: Vec<_> = fs::read_dir(file.parent().expect("config folder"))
                .expect("read the config folder")
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| {
                            name.starts_with("commit-messages.") && name.ends_with(".json.bak")
                        })
                })
                .collect();
            assert_eq!(copies.len(), 1, "one dated copy");
            assert_eq!(
                fs::read_to_string(&copies[0]).expect("read the copy"),
                "{\"repositories\": ["
            );
            let said: Vec<_> = d
                .app
                .console_state
                .messages
                .iter()
                .filter(|note| note.text.contains("commit-messages.json"))
                .map(|note| note.text.clone())
                .collect();
            assert_eq!(
                said,
                [format!(
                    "Could not read commit-messages.json: the previous commit messages start \
                     empty. The file as it was is in {}.",
                    copies[0].display()
                )],
                "said once"
            );

            d.click_label("Changes");
            commit_typed(&mut d, &repo, "one.txt", "After the damage");
            d.run_until("the history to be saved", |_| {
                fs::read_to_string(&file).is_ok_and(|text| text.contains("After the damage"))
            });
            assert!(copies[0].exists(), "the copy stays");
        }
    );
}

/// The warning of a damaged `commit-messages.json` is on screen once the repository is read,
/// not covered by *Repository refreshed* within a second; with another warning of the start it
/// is said joined to it, once each (review of the 0.34, minor 24).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn commit_previous_messages__e2e_the_warning_of_a_damaged_file_outlasts_the_first_read() {
    run_isolated!(
        "commit_previous_messages__e2e_the_warning_of_a_damaged_file_outlasts_the_first_read",
        |area| {
            let repo = fixture_repo(area);
            let file = ctrlgit_core::commit_message::MessageHistory::default_path();
            fs::create_dir_all(file.parent().expect("config folder")).expect("config folder");
            let damaged = "Could not read commit-messages.json";
            let no_longer = area.join("no-longer-a-repo");
            fs::create_dir_all(&no_longer).expect("a folder");
            let key = ctrlgit_core::trust::trust_key(repo.to_str().expect("UTF-8 path"))
                .expect("a repository");
            // Not trusted yet: its commands are looked at first, and its read comes after that
            // (counter-review of the 0.34 phase 9b).
            for (tabs, joined, trusted) in [
                (vec![], None, true),
                (
                    vec![no_longer.display().to_string()],
                    Some("Not reopened"),
                    true,
                ),
                (vec![], None, false),
            ] {
                fs::write(&file, "{\"repositories\": [").expect("damage the history");
                let config = CtrlGitConfig {
                    trusted_repositories: if trusted {
                        vec![key.clone()]
                    } else {
                        Vec::new()
                    },
                    open_repo_tabs: tabs,
                    ..test_config()
                };
                let mut d = Driver::open_with_config(&repo, config);
                d.run_until("the read", |app| {
                    !app.is_refreshing && jobs_and_their_refresh_done(app)
                });
                d.settle();
                let shown = status_text(&d.app);
                assert!(shown.contains(damaged), "{shown}");
                if let Some(first) = joined {
                    assert!(shown.starts_with(first), "joined: {shown}");
                }
                let said = d
                    .app
                    .console_state
                    .messages
                    .iter()
                    .filter(|note| note.text.contains(damaged))
                    .count();
                assert_eq!(said, 1, "said once");
            }
        }
    );
}

/// *Commit and push*, then a double click on another branch while the commit waits: the branch
/// of the click is the one that would be pushed, never the one checked out since.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn commit_commit_and_push__e2e_a_branch_checked_out_since_is_not_pushed() {
    run_isolated!(
        "commit_commit_and_push__e2e_a_branch_checked_out_since_is_not_pushed",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            git(&me, &["checkout", "-q", "-b", "other"]);
            git(&me, &["push", "-q", "-u", "origin", "other"]);
            fs::write(me.join("draft.txt"), "not ready\n").unwrap();
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "a draft"]);
            git(&me, &["checkout", "-q", "main"]);
            fs::write(me.join("a.txt"), "fixed\n").unwrap();
            git(&me, &["add", "a.txt"]);
            let there = remote_refs(&origin);
            let mut d = Driver::open(&me);
            // Something slow holds the repository's queue: the commit waits behind it, and the
            // checkout behind the commit.
            let (go, wait) = std::sync::mpsc::channel::<()>();
            d.app.queue_local_job("Waiting", None, move |_| {
                let _ = wait.recv_timeout(Duration::from_secs(30));
                Ok(String::new())
            });
            d.app
                .commit_staged("the fix".into(), false, false, false, true);
            d.app.checkout_branch("other");
            go.send(()).unwrap();
            d.run_until("the checkout", |app| {
                jobs_and_their_refresh_done(app)
                    && current_branch_is("other")(app)
                    && status_text(app).contains("Nothing was pushed")
            });
            assert_eq!(remote_refs(&origin), there, "no branch moved there");
            assert_eq!(
                git_stdout(&me, &["log", "-1", "--format=%s", "main"]).trim(),
                "the fix"
            );
            let said = status_text(&d.app);
            assert!(said.contains("'main' is no longer checked out"), "{said}");
        }
    );
}

/// With the branch still checked out, *Commit and push* pushes it as before.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn commit_commit_and_push__e2e_the_branch_of_the_click_is_pushed() {
    run_isolated!(
        "commit_commit_and_push__e2e_the_branch_of_the_click_is_pushed",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            fs::write(me.join("a.txt"), "fixed\n").unwrap();
            git(&me, &["add", "a.txt"]);
            let mut d = Driver::open(&me);
            d.app
                .commit_staged("the fix".into(), false, false, false, true);
            d.run_until("the push", |app| {
                jobs_and_their_refresh_done(app) && status_text(app).contains("Push completed")
            });
            assert_eq!(head_hash(&origin), head_hash(&me));
        }
    );
}
