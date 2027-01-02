//! What is written in the commit box or in the panel of a stopped operation is never lost without
//! the user deciding it: it stays in its field, or goes to the previous messages of the repository
//! (phase 7 of the plan by root causes).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::hooks::{hook, idle, open};
use super::*;
use crate::modals::command_palette::PaletteCommand;
use ctrlgit_core::commit_message::MessageHistory;

fn quiet(app: &CtrlGitApp) -> bool {
    app.reads_pending == 0 && jobs_and_their_refresh_done(app) && idle(app)
}

fn operation(app: &CtrlGitApp) -> Option<&str> {
    app.repo_state.as_ref()?.operation.as_deref()
}

/// Another repository with a change, in a folder of its own.
fn other_repo(area: &Path, name: &str) -> PathBuf {
    let area = area.join(name);
    fs::create_dir_all(&area).expect("create its folder");
    fixture_repo(&area)
}

fn show(d: &mut Driver, repo: &Path) {
    let root = canonical_path(repo)
        .expect("a repository")
        .to_string_lossy()
        .into_owned();
    d.app.open_repository(root.clone());
    d.run_until("the repository shown", |app| {
        app.repo_root == root && app.repo_state.is_some() && quiet(app)
    });
    d.settle();
}

fn write(d: &mut Driver, summary: &str, description: &str) {
    open_working_changes(&mut d.app);
    d.app.inspector_state.commit_message = summary.into();
    d.app.inspector_state.commit_description = description.into();
    d.settle();
}

fn box_of(app: &CtrlGitApp) -> (&str, &str) {
    (
        &app.inspector_state.commit_message,
        &app.inspector_state.commit_description,
    )
}

fn panel_of(app: &CtrlGitApp) -> (&str, &str) {
    (
        &app.inspector_state.operation_summary,
        &app.inspector_state.operation_description,
    )
}

/// The window's close button, and the end of the process if it lets the window close: whether it
/// did.
fn quit(d: &mut Driver) -> bool {
    d.app.handle_close_request(&d.ctx.clone(), true);
    let closes = d.app.prompt_modal.is_none();
    if closes {
        eframe::App::on_exit(&mut d.app);
    }
    closes
}

/// The messages of `repo` in `commit-messages.json`, as the next start reads them.
fn saved(repo: &Path) -> Vec<String> {
    let root = canonical_path(repo).expect("a repository");
    MessageHistory::load(&MessageHistory::default_path())
        .0
        .messages(&root.to_string_lossy())
        .to_vec()
}

/// The merge of [`merge_conflict_repo`] with its conflict resolved and staged, its panel shown.
fn resolved_merge(area: &Path) -> (PathBuf, Driver) {
    let repo = merge_conflict_repo(area);
    fs::write(repo.join("conflict.txt"), "resolved\n").expect("resolve");
    git(&repo, &["add", "conflict.txt"]);
    let mut d = open(&repo);
    d.run_until("the merge", |app| {
        operation(app) == Some("merge") && quiet(app)
    });
    open_working_changes(&mut d.app);
    d.settle();
    assert_eq!(panel_of(&d.app), ("Merge branch 'incoming'", ""));
    (repo, d)
}

/// SETTINGS-1, UIRACE-4: the messages being written in the repository shown, in the tab of another
/// and in the panel of a stopped merge are in the file when CtrlGit closes, and it asks nothing.
#[test]
fn app_quit__the_messages_of_every_tab_are_in_the_history_file() {
    run_isolated!(
        "app_quit__the_messages_of_every_tab_are_in_the_history_file",
        |area| {
            let shown = fixture_repo(area);
            let other = other_repo(area, "other");
            let merging = merge_conflict_repo(area);
            let stopped = merge_conflict_repo(&{
                let area = area.join("stopped");
                fs::create_dir_all(&area).expect("create its folder");
                area
            });
            let mut d = open(&shown);
            show(&mut d, &other);
            write(&mut d, "Written in the other tab", "");
            show(&mut d, &merging);
            d.app.inspector_state.operation_summary = "Why it was merged this way".into();
            d.settle();
            show(&mut d, &shown);
            write(&mut d, "Half a message", "and its reasons");
            show(&mut d, &stopped);
            d.app.inspector_state.operation_description = "The merge on screen".into();
            d.settle();

            assert!(quit(&mut d), "nothing is asked");
            assert_eq!(saved(&shown), ["Half a message\n\nand its reasons"]);
            assert_eq!(saved(&other), ["Written in the other tab"]);
            assert_eq!(saved(&merging), ["Why it was merged this way"]);
            assert_eq!(
                saved(&stopped),
                ["Merge branch 'incoming'\n\nThe merge on screen"]
            );
        }
    );
}

/// What nobody wrote is not kept as if somebody had: git's message of a merge, the template, the
/// last commit's message of *Amend*, the AI's words, a previous message brought back.
#[test]
fn app_quit__a_message_the_user_did_not_write_is_not_kept() {
    run_isolated!(
        "app_quit__a_message_the_user_did_not_write_is_not_kept",
        |area| {
            let amending = fixture_repo(area);
            let template = other_repo(area, "template");
            fs::write(template.join(".git/gitmessage"), "PROJ-:\n\nWhy:\n").expect("template");
            git(&template, &["config", "commit.template", ".git/gitmessage"]);
            let proposed = other_repo(area, "proposed");
            let merging = merge_conflict_repo(area);

            let mut d = open(&amending);
            open_working_changes(&mut d.app);
            d.settle();
            d.click_label("Amend");
            d.run_until("the last message", |app| box_of(app).0 == "second");
            show(&mut d, &template);
            d.run_until("the template", |app| box_of(app) == ("PROJ-:", "Why:"));
            show(&mut d, &merging);
            show(&mut d, &proposed);
            let root = d.app.repo_root.clone();
            let answer = crate::app::AiCommitAnswer::Message(Ok(("feat: words".into(), "".into())));
            d.app.ai_commit_tx.send((root, answer)).expect("the answer");
            d.run_until("the answer in the box", |app| {
                box_of(app).0 == "feat: words"
            });

            assert!(quit(&mut d));
            for repo in [&amending, &template, &proposed, &merging] {
                assert_eq!(saved(repo), Vec::<String>::new(), "{}", repo.display());
            }
            assert!(
                !MessageHistory::default_path().exists(),
                "nothing to keep, nothing written"
            );

            // One word changed, and it is the user's.
            write(&mut d, "feat: words of mine", "");
            assert!(quit(&mut d));
            assert_eq!(saved(&proposed), ["feat: words of mine"]);
        }
    );
}

/// The message put aside with ↑ is the one being written, not the one brought back.
#[test]
fn app_quit__the_draft_put_aside_by_the_arrows_is_kept() {
    run_isolated!(
        "app_quit__the_draft_put_aside_by_the_arrows_is_kept",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            let history = &mut d.app.inspector_state.message_history;
            history.record(&root, "older");
            history.record(&root, "newer");
            write(&mut d, "the draft", "its reasons");
            d.app.inspector_state.step_history(&root, true);
            d.app.inspector_state.step_history(&root, true);
            assert_eq!(box_of(&d.app).0, "older");
            assert!(quit(&mut d));
            assert_eq!(
                saved(&repo),
                ["the draft\n\nits reasons", "newer", "older"],
                "a message only looked at stays where it is"
            );
        }
    );
}

/// The × of the tab shown and of one that is not, and *Remove from CtrlGit*: the message goes to the
/// history, the status bar says so, and the tab starts empty when the repository is opened again
/// (decided on 14/12/2026).
#[test]
fn repo_close_tab__the_message_being_written_goes_to_the_history() {
    run_isolated!(
        "repo_close_tab__the_message_being_written_goes_to_the_history",
        |area| {
            let first = fixture_repo(area);
            let second = other_repo(area, "second");
            let third = merge_conflict_repo(area);
            let last = other_repo(area, "last");
            let mut d = open(&first);
            for repo in [&second, &last, &third] {
                show(&mut d, repo);
            }
            d.app.inspector_state.operation_summary = "Written for the merge".into();
            d.settle();
            show(&mut d, &second);
            write(&mut d, "Of the second", "");
            show(&mut d, &first);
            write(&mut d, "Of the first", "with a body");

            let index = |d: &Driver, repo: &Path| {
                let root = canonical_path(repo).unwrap().to_string_lossy().into_owned();
                d.app.open_repo_tabs.iter().position(|tab| *tab == root)
            };
            // Not shown.
            let at = index(&d, &second).expect("its tab");
            d.app.close_repo_tab(at);
            assert!(d.app.prompt_modal.is_none());
            d.run_until("the file written", |_| saved(&second) == ["Of the second"]);
            assert!(
                status_text(&d.app).contains("previous messages"),
                "{}",
                status_text(&d.app)
            );
            // Shown.
            let at = index(&d, &first).expect("its tab");
            d.app.close_repo_tab(at);
            assert!(d.app.prompt_modal.is_none());
            d.run_until("the file written", |_| {
                saved(&first) == ["Of the first\n\nwith a body"]
            });
            d.run_until("the next one", |app| app.repo_state.is_some() && quiet(app));
            d.settle();
            assert!(
                status_text(&d.app).contains("previous messages"),
                "still said once the next one is read: {}",
                status_text(&d.app)
            );
            // Removed from the list.
            let root = canonical_path(&third)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            d.app.remove_repository_from_list(root);
            assert!(d.app.prompt_modal.is_none());
            d.run_until("the file written", |_| {
                saved(&third) == ["Written for the merge"]
            });

            show(&mut d, &first);
            open_working_changes(&mut d.app);
            d.settle();
            assert_eq!(box_of(&d.app), ("", ""), "the tab starts empty");
            d.app.inspector_state.focus_message = true;
            d.settle();
            d.key(Key::ArrowUp, Modifiers::NONE);
            assert_eq!(box_of(&d.app), ("Of the first", "with a body"));
            show(&mut d, &third);
            assert_eq!(
                panel_of(&d.app).0,
                "Merge branch 'incoming'",
                "so does the panel of its merge"
            );
        }
    );
}

/// The next tab is looked at before it opens (a tab restored at startup): where the message went is
/// still said once it is read, as it is when the repository is removed from the list.
#[test]
fn repo_close_tab__where_the_message_went_outlasts_the_next_tabs_check() {
    run_isolated!(
        "repo_close_tab__where_the_message_went_outlasts_the_next_tabs_check",
        |area| {
            for removed in [false, true] {
                let area = area.join(format!("{removed}"));
                let waiting = other_repo(&area, "waiting");
                let shown = other_repo(&area, "shown");
                let mut d = open(&shown);
                d.app
                    .open_repository_in_background(waiting.to_string_lossy().into_owned());
                d.settle();
                write(&mut d, "Half a message", "");
                let root = d.app.repo_root.clone();
                if removed {
                    d.app.remove_repository_from_list(root.clone());
                } else {
                    d.app.close_repo_tab(0);
                }
                assert!(d.app.trust_check.is_some(), "the next one is looked at");
                d.run_until("the next one", |app| {
                    app.repo_root != root && app.repo_state.is_some() && quiet(app)
                });
                d.settle();
                let said = status_text(&d.app);
                assert!(said.contains("previous messages"), "{said}");
                assert_eq!(said.contains("Removed"), removed, "{said}");
            }
        }
    );
}

/// OPERATION-5, ALTRUI-4: a merge a hook refuses keeps the message typed, and *Continue without hooks*
/// commits with it.
#[test]
fn operation_continue__a_merge_refused_by_a_hook_keeps_the_typed_message() {
    run_isolated!(
        "operation_continue__a_merge_refused_by_a_hook_keeps_the_typed_message",
        |area| {
            let (repo, mut d) = resolved_merge(area);
            hook(&repo, "pre-commit", "echo 'lint failed' >&2\nexit 1");
            d.app.inspector_state.operation_summary = "Merge the new parser".into();
            d.app.inspector_state.operation_description = "Twenty lines on why.".into();
            d.app.refresh_state();
            d.run_until("the hook read", quiet);
            d.settle();
            d.click_label("Commit and Merge");
            d.run_until("the hook to refuse", |app| {
                quiet(app) && app.inspector_state.hook_stop.is_some()
            });
            d.settle();
            assert_eq!(
                panel_of(&d.app),
                ("Merge the new parser", "Twenty lines on why.")
            );
            d.click_label("Continue without hooks");
            d.run_until("the merge done", |app| {
                operation(app).is_none() && quiet(app)
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%B"]).trim(),
                "Merge the new parser\n\nTwenty lines on why."
            );
        }
    );
}

/// The same when git itself refuses: another git holds the index, no name to commit with.
#[test]
fn operation_continue__a_merge_refused_by_git_keeps_the_typed_message() {
    run_isolated!(
        "operation_continue__a_merge_refused_by_git_keeps_the_typed_message",
        |area| {
            let (repo, mut d) = resolved_merge(area);
            d.app.inspector_state.operation_summary = "Merge the new parser".into();
            d.settle();
            fs::write(repo.join(".git/index.lock"), "").expect("a lock");
            d.click_label("Commit and Merge");
            d.run_until("git to refuse", |app| {
                quiet(app) && status_text(app).contains("index.lock")
            });
            d.settle();
            assert_eq!(panel_of(&d.app).0, "Merge the new parser");
            fs::remove_file(repo.join(".git/index.lock")).expect("the lock goes");

            git(&repo, &["config", "user.name", ""]);
            git(&repo, &["config", "user.useConfigOnly", "true"]);
            d.click_label("Commit and Merge");
            d.run_until("git to refuse", |app| {
                quiet(app) && !status_text(app).contains("index.lock")
            });
            d.settle();
            assert_eq!(operation(&d.app), Some("merge"), "{}", status_text(&d.app));
            assert_eq!(panel_of(&d.app).0, "Merge the new parser");
        }
    );
}

/// OPERATION-6: the branches an operation names change their names and places under it; the message
/// being typed stays.
#[test]
fn operation_message__a_fetch_a_rename_or_a_deleted_branch_keep_what_is_typed() {
    run_isolated!(
        "operation_message__a_fetch_a_rename_or_a_deleted_branch_keep_what_is_typed",
        |area| {
            let repo = merge_conflict_repo(area);
            git(&repo, &["merge", "--abort"]);
            git(
                &repo,
                &["update-ref", "refs/remotes/origin/main", "incoming"],
            );
            git(&repo, &["branch", "-q", "-D", "incoming"]);
            assert!(!git_output_ok(&repo, &["merge", "origin/main"]));
            let mut d = open(&repo);
            d.run_until("the merge", |app| {
                in_merge_with_conflicts(app) && quiet(app)
            });
            d.settle();
            d.app.inspector_state.operation_summary = "Typed for five minutes".into();
            d.settle();
            let read_again = |d: &mut Driver, what: &str| {
                d.app.refresh_state();
                d.run_until(what, quiet);
                d.settle();
                assert_eq!(panel_of(&d.app).0, "Typed for five minutes", "{what}");
            };
            // A fetch brings a colleague's commit: nothing names the one being merged any more.
            let theirs = git_stdout(
                &repo,
                &[
                    "commit-tree",
                    "-p",
                    "origin/main",
                    "-m",
                    "theirs",
                    "origin/main^{tree}",
                ],
            );
            git(
                &repo,
                &["update-ref", "refs/remotes/origin/main", theirs.trim()],
            );
            read_again(&mut d, "after a fetch");
            git(&repo, &["branch", "-m", "main", "renamed"]);
            read_again(&mut d, "after a rename");
            git(
                &repo,
                &["update-ref", "refs/remotes/origin/new", "MERGE_HEAD"],
            );
            read_again(&mut d, "after a first push");
            git(&repo, &["update-ref", "-d", "refs/remotes/origin/new"]);
            read_again(&mut d, "after a branch deleted");
            // Git's message not read once (its file held by another program for an instant).
            let gits = repo.join(".git/MERGE_MSG");
            let text = fs::read(&gits).expect("git's message");
            fs::remove_file(&gits).expect("gone");
            read_again(&mut d, "with no message of git's");
            fs::write(&gits, text).expect("back");
            read_again(&mut d, "with git's message back");
        }
    );
}

/// A message typed for a step that ends without it (aborted here, or from a terminal) goes to the
/// history; the next step starts from git's.
#[test]
fn operation_message__of_a_step_that_ends_goes_to_the_history() {
    run_isolated!(
        "operation_message__of_a_step_that_ends_goes_to_the_history",
        |area| {
            let repo = cherry_pick_conflict_repo(area);
            let mut d = open(&repo);
            d.run_until("the cherry-pick", |app| {
                operation(app) == Some("cherry-pick") && quiet(app)
            });
            d.settle();
            let gits = panel_of(&d.app).0.to_string();
            d.app.inspector_state.operation_summary = "Typed for the first".into();
            d.settle();
            git(&repo, &["-c", "core.editor=true", "cherry-pick", "--abort"]);
            d.app.refresh_state();
            d.run_until("the end", |app| operation(app).is_none() && quiet(app));
            d.settle();
            d.run_until("the file written", |_| {
                saved(&repo) == ["Typed for the first"]
            });
            assert_ne!(gits, "Typed for the first");
            assert!(quit(&mut d));
            assert_eq!(saved(&repo), ["Typed for the first"]);
        }
    );
}

/// SCIMMIA-4: *Restart Conflicts* is about the files.
#[test]
fn conflict_restart__keeps_the_typed_message() {
    run_isolated!("conflict_restart__keeps_the_typed_message", |area| {
        let (repo, mut d) = resolved_merge(area);
        d.app.inspector_state.operation_summary = "Why we merged".into();
        d.app.inspector_state.operation_description = "in two lines".into();
        d.settle();
        let root = d.app.repo_root.clone();
        d.app.restart_conflicts(&root, None);
        d.run_until("the conflict back", |app| {
            in_merge_with_conflicts(app) && quiet(app)
        });
        d.settle();
        assert!(has_unmerged_files(&repo));
        assert_eq!(panel_of(&d.app), ("Why we merged", "in two lines"));
    });
}

/// COMMIT-4, ALTRUI-6: refused for a submodule in the middle of a merge, the message is still in the
/// box, from the button and from the palette.
#[test]
fn commit_commit__refused_for_a_submodule_keeps_the_message() {
    run_isolated!(
        "commit_commit__refused_for_a_submodule_keeps_the_message",
        |area| {
            let lib = other_repo(area, "lib");
            git(&lib, &["checkout", "-q", "--", "."]);
            let repo = fixture_repo(area);
            let url = lib.to_str().expect("UTF-8");
            git(
                &repo,
                &[
                    "-c",
                    "protocol.file.allow=always",
                    "submodule",
                    "add",
                    "-q",
                    url,
                    "lib",
                ],
            );
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "with lib"]);
            let sub = repo.join("lib");
            git(&sub, &["config", "user.name", "x"]);
            git(&sub, &["config", "user.email", "x@example.invalid"]);
            git(&sub, &["checkout", "-q", "-b", "mine", "HEAD~1"]);
            for (file, _) in [("a.txt", ()), ("dir/b.txt", ())] {
                fs::write(sub.join(file), "mine\n").expect("write");
            }
            git(&sub, &["commit", "-qam", "mine"]);
            assert!(!git_output_ok(&sub, &["merge", "main"]), "it conflicts");
            git(&repo, &["add", "lib"]);
            let mut d = open(&repo);
            d.run_until("the submodule staged", |app| {
                quiet(app)
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.working.staged.len() == 1
                            && r.submodules.iter().any(|s| s.operation.is_some())
                    })
            });
            let written = ("A summary thought over", "ten lines of reasons");
            write(&mut d, written.0, written.1);
            d.click_label("Commit changes to 1 file");
            d.settle();
            assert!(
                status_text(&d.app).contains("in the middle of"),
                "{}",
                status_text(&d.app)
            );
            assert_eq!(box_of(&d.app), written);
            d.app.set_status("");
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.settle();
            assert!(status_text(&d.app).contains("in the middle of"));
            assert_eq!(box_of(&d.app), written);
        }
    );
}

/// COMMIT-13: *Commit Staged Changes* of the palette at a stopped merge commits with the message of
/// the panel, and leaves the draft of the other work alone.
#[test]
fn commit_palette__during_a_merge_uses_the_message_on_screen() {
    run_isolated!(
        "commit_palette__during_a_merge_uses_the_message_on_screen",
        |area| {
            let (repo, mut d) = resolved_merge(area);
            d.app.inspector_state.commit_message = "a draft of other work".into();
            d.app.inspector_state.operation_summary = "Merge the parser".into();
            d.settle();
            hook(&repo, "pre-commit", "test ! -f .git/block");
            fs::write(repo.join(".git/block"), "").expect("block");
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.run_until("the hook to refuse", |app| {
                quiet(app) && operation(app).is_some()
            });
            d.settle();
            assert_eq!(panel_of(&d.app).0, "Merge the parser");
            assert_eq!(box_of(&d.app), ("a draft of other work", ""));
            fs::remove_file(repo.join(".git/block")).expect("unblock");
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.run_until("the merge done", |app| {
                operation(app).is_none() && quiet(app)
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s %p"])
                    .split(' ')
                    .count(),
                5,
                "a merge commit, with the panel's summary"
            );
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "Merge the parser"
            );
            assert_eq!(box_of(&d.app), ("a draft of other work", ""));
        }
    );
}

/// COMMIT-15: the draft ↑ put aside comes back with ↓ after a visit to another tab too.
#[test]
fn commit_previous_messages__the_draft_comes_back_after_another_tab() {
    run_isolated!(
        "commit_previous_messages__the_draft_comes_back_after_another_tab",
        |area| {
            let repo = fixture_repo(area);
            let other = other_repo(area, "other");
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            d.app
                .inspector_state
                .message_history
                .record(&root, "written before");
            write(&mut d, "the draft", "its reasons");
            d.app.inspector_state.focus_message = true;
            d.settle();
            d.key(Key::ArrowUp, Modifiers::NONE);
            assert_eq!(box_of(&d.app).0, "written before");
            show(&mut d, &other);
            assert_eq!(box_of(&d.app), ("", ""));
            d.key(Key::ArrowDown, Modifiers::NONE);
            assert_eq!(box_of(&d.app), ("", ""), "not in the other repository");
            show(&mut d, &repo);
            open_working_changes(&mut d.app);
            d.app.inspector_state.focus_message = true;
            d.settle();
            d.key(Key::ArrowDown, Modifiers::NONE);
            assert_eq!(box_of(&d.app), ("the draft", "its reasons"));
        }
    );
}

/// A draft put aside and then left behind (the message brought back was edited, and ↑ put that one
/// aside in turn, or was committed) goes to the history.
#[test]
fn commit_previous_messages__a_draft_left_behind_goes_to_the_history() {
    run_isolated!(
        "commit_previous_messages__a_draft_left_behind_goes_to_the_history",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            d.app.inspector_state.message_history.record(&root, "old");
            write(&mut d, "the draft", "");
            d.app.inspector_state.step_history(&root, true);
            d.app.inspector_state.commit_message = "old, edited".into();
            d.app.inspector_state.step_history(&root, true);
            let kept = |d: &Driver| {
                d.app
                    .inspector_state
                    .message_history
                    .messages(&root)
                    .to_vec()
            };
            assert!(
                kept(&d).contains(&"the draft".to_string()),
                "{:?}",
                kept(&d)
            );

            // Committed instead of the draft.
            write(&mut d, "another draft", "");
            d.app.inspector_state.step_history(&root, true);
            commit_all(&mut d, &repo);
            assert!(
                kept(&d).contains(&"another draft".to_string()),
                "{:?}",
                kept(&d)
            );
        }
    );
}

/// Stages every change and commits with what the box holds.
fn commit_all(d: &mut Driver, repo: &Path) {
    git(repo, &["add", "-A"]);
    d.app.refresh_state();
    d.run_until("the changes staged", |app| {
        quiet(app)
            && app
                .repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
    });
    d.app.execute_palette_command(PaletteCommand::Commit);
    d.run_until("the commit", quiet);
    d.settle();
}

/// TESTI-3: the AI's answer and a previous message chosen from the menu or the palette take the
/// place of what was typed, which goes to the history, and the status bar says so.
#[test]
fn commit_ai_message__what_was_typed_goes_to_the_history_and_is_said() {
    run_isolated!(
        "commit_ai_message__what_was_typed_goes_to_the_history_and_is_said",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            write(&mut d, "Typed while waiting", "a long explanation");
            let answer =
                || crate::app::AiCommitAnswer::Message(Ok(("feat: words".into(), "".into())));
            d.app
                .ai_commit_tx
                .send((root.clone(), answer()))
                .expect("the answer");
            d.settle();
            assert_eq!(box_of(&d.app), ("feat: words", ""));
            let typed = "Typed while waiting\n\na long explanation";
            assert_eq!(
                d.app.inspector_state.message_history.messages(&root),
                [typed]
            );
            assert!(
                status_text(&d.app).contains("previous messages"),
                "{}",
                status_text(&d.app)
            );
            d.run_until("the file written", |_| saved(&repo) == [typed]);

            // Asked again over the AI's own words: nobody's text goes.
            d.app
                .ai_commit_tx
                .send((root.clone(), answer()))
                .expect("the answer");
            d.settle();
            assert!(!status_text(&d.app).contains("previous messages"));
            assert_eq!(saved(&repo), [typed]);

            // A previous message, over one being written.
            write(&mut d, "Another one", "");
            d.app.use_previous_message(typed);
            d.settle();
            assert_eq!(
                box_of(&d.app),
                ("Typed while waiting", "a long explanation")
            );
            assert_eq!(
                d.app.inspector_state.message_history.messages(&root)[0],
                "Another one"
            );
            write(&mut d, "A third", "");
            d.click_label("Previous Commit Messages (↑ / ↓ in the summary)");
            d.click_label("Another one");
            assert_eq!(box_of(&d.app).0, "Another one");
            assert_eq!(
                d.app.inspector_state.message_history.messages(&root)[0],
                "A third"
            );
        }
    );
}

/// DOMANDE-5: the commit CtrlGit waited for is refused: it stays open, with the error and the message.
#[test]
fn app_quit__when_finished_stays_open_if_the_commit_is_refused() {
    run_isolated!(
        "app_quit__when_finished_stays_open_if_the_commit_is_refused",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["add", "-A"]);
            hook(
                &repo,
                "pre-commit",
                "while [ ! -f .git/go ]; do sleep 0.1; done\necho 'lint: 3 errors' >&2\nexit 1",
            );
            let mut d = open(&repo);
            write(&mut d, "the day's work", "");
            d.click_label("Commit changes to 1 file");
            assert!(d.app.local_jobs_pending > 0, "the commit runs");
            d.app.handle_close_request(&d.ctx.clone(), true);
            d.settle();
            d.click_label("Quit when finished");
            fs::write(repo.join(".git/go"), "").expect("let it end");
            d.run_until("the commit to end", |app| app.local_jobs_pending == 0);
            d.settle();
            assert!(!d.app.quit_confirmed && !d.close_asked, "it stays open");
            assert!(!d.app.quit_when_idle, "and does not close later by itself");
            assert_eq!(box_of(&d.app).0, "the day's work");
            assert!(d.app.inspector_state.commit_error.is_some());

            // A commit that works closes it.
            fs::remove_file(repo.join(".git/hooks/pre-commit")).expect("no hook");
            d.run_until("idle", quiet);
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.app.quit_when_idle = true;
            d.run_until("the end", |app| app.quit_confirmed);
        }
    );
}

/// The same for a push, and for the push that follows a commit.
#[test]
fn app_quit__when_finished_stays_open_if_the_push_is_refused() {
    run_isolated!(
        "app_quit__when_finished_stays_open_if_the_push_is_refused",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            fs::write(me.join("a.txt"), "mine\n").expect("write");
            let refuse = origin.join("hooks/pre-receive");
            fs::create_dir_all(refuse.parent().expect("hooks")).expect("hooks");
            fs::write(&refuse, "#!/bin/sh\necho refused by policy >&2\nexit 1\n").expect("hook");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&refuse, fs::Permissions::from_mode(0o755)).expect("mode");
            }
            git(&me, &["add", "-A"]);
            let mut d = open(&me);
            write(&mut d, "to push", "");
            d.app.execute_palette_command(PaletteCommand::CommitAndPush);
            d.app.quit_when_idle = true;
            d.run_until("the push to end", |app| {
                quiet(app) && app.status_message.is_some() && !app.git_action_running()
            });
            d.settle();
            assert_eq!(
                git_stdout(&me, &["log", "-1", "--format=%s"]).trim(),
                "to push"
            );
            assert!(!d.app.quit_confirmed && !d.close_asked, "it stays open");
            assert!(!d.app.quit_when_idle);
        }
    );
}

/// SETTINGS-X1: the key is the window's, not a text field's nor a dialog's.
#[test]
fn app_quit__ctrl_q_while_typing_or_under_a_dialog_closes_nothing() {
    run_isolated!(
        "app_quit__ctrl_q_while_typing_or_under_a_dialog_closes_nothing",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            open_working_changes(&mut d.app);
            d.app.inspector_state.focus_message = true;
            d.settle();
            d.type_text("half");
            d.key(Key::Q, Modifiers::COMMAND);
            d.settle();
            assert!(!d.close_asked, "typing");
            d.app.open_dialog(
                d.app.repo_root.clone(),
                PromptModal::CreateBranch {
                    at: "HEAD".into(),
                    name: String::new(),
                },
            );
            d.settle();
            d.key(Key::Q, Modifiers::COMMAND);
            d.settle();
            assert!(!d.close_asked, "under a dialog");
        }
    );
}

/// A history that cannot be written is said once while CtrlGit is open, and asked about when it closes
/// over a message being written: never lost without a word, never a window that does not close.
#[test]
fn app_quit__a_history_that_cannot_be_written_is_asked_about() {
    run_isolated!(
        "app_quit__a_history_that_cannot_be_written_is_asked_about",
        |area| {
            let repo = fixture_repo(area);
            let other = other_repo(area, "other");
            let mut d = open(&repo);
            // A folder in its place: no write works, whoever runs the test.
            let file = MessageHistory::default_path();
            fs::create_dir_all(file.join("in the way")).expect("a folder");

            show(&mut d, &other);
            write(&mut d, "Left with its tab", "");
            let at = d.app.open_repo_tabs.len() - 1;
            d.app.close_repo_tab(at);
            d.run_until("the failure said", |app| {
                status_text(app).contains("Could not save the previous commit messages")
            });
            d.run_until("the other one", |app| {
                app.repo_state.is_some() && quiet(app)
            });
            write(&mut d, "Half a message", "");
            assert!(!quit(&mut d), "asked");
            let asked = |d: &Driver| match &d.app.prompt_modal {
                Some(PromptModal::LeaveConfirm { reasons, .. }) => reasons.clone(),
                _ => Vec::new(),
            };
            let reasons = asked(&d);
            assert_eq!(reasons.len(), 1, "{reasons:?}");
            assert!(reasons[0].contains("could not be saved"), "{reasons:?}");
            assert!(reasons[0].contains("other") || reasons[0].contains("repo"));
            d.settle();
            d.click_label("Stay (Esc)");
            assert_eq!(box_of(&d.app).0, "Half a message", "still there");

            // Writable again: nothing to ask, and both are saved.
            fs::remove_dir_all(&file).expect("out of the way");
            assert!(quit(&mut d));
            assert_eq!(saved(&repo), ["Half a message"]);
            assert_eq!(saved(&other), ["Left with its tab"]);

            // Broken again: *Quit anyway* quits.
            fs::remove_file(&file).expect("the file");
            fs::create_dir_all(file.join("in the way")).expect("a folder");
            write(&mut d, "Another half", "");
            assert!(!quit(&mut d));
            d.settle();
            d.click_label("Quit anyway");
            d.settle();
            assert!(d.app.quit_confirmed && d.close_asked);
        }
    );
}

/// Another CtrlGit that holds the file makes the window wait for a moment, not for ever, and what it
/// wrote meanwhile stays.
#[test]
fn app_quit__another_ctrlgit_keeps_what_it_wrote() {
    run_isolated!("app_quit__another_ctrlgit_keeps_what_it_wrote", |area| {
        let repo = fixture_repo(area);
        let mut d = open(&repo);
        let root = d.app.repo_root.clone();
        let file = MessageHistory::default_path();
        let mut theirs = MessageHistory::default();
        theirs.record(&root, "From the other window");
        theirs.record("/elsewhere", "Of another repository");
        theirs
            .save(&file, &MessageHistory::default())
            .expect("the other one saves");
        write(&mut d, "From this window", "");
        assert!(quit(&mut d));
        assert_eq!(saved(&repo), ["From this window", "From the other window"]);
        let (all, _) = MessageHistory::load(&file);
        assert_eq!(all.messages("/elsewhere"), ["Of another repository"]);

        // Held: the lock of `commit-messages.json.lock`, as a save of the other one takes it.
        let held = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(file.with_extension("json.lock"))
            .expect("the lock file");
        held.lock().expect("the lock");
        write(&mut d, "While it is held", "");
        let asked_at = std::time::Instant::now();
        assert!(!quit(&mut d), "asked, as nothing was written");
        assert!(asked_at.elapsed() < Duration::from_secs(8));
        drop(held);
        d.settle();
        d.click_label("Stay (Esc)");
        assert!(quit(&mut d));
        assert_eq!(saved(&repo)[0], "While it is held");
    });
}

/// A full history drops its oldest messages, and a message that is there already is not written again.
#[test]
fn app_quit__a_full_history_keeps_the_message_being_written() {
    run_isolated!(
        "app_quit__a_full_history_keeps_the_message_being_written",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            for n in 0..4 {
                let long = format!("{n} {}", "x".repeat(16 * 1024));
                d.app.inspector_state.message_history.record(&root, &long);
            }
            write(&mut d, "The newest", "");
            assert!(quit(&mut d));
            let kept = saved(&repo);
            assert_eq!(kept[0], "The newest");
            assert!(kept.iter().any(|message| message.starts_with("3 ")));

            let written_at = || {
                fs::metadata(MessageHistory::default_path())
                    .and_then(|file| file.modified())
                    .expect("the file")
            };
            let before = written_at();
            std::thread::sleep(Duration::from_millis(20));
            assert!(quit(&mut d));
            assert_eq!(before, written_at(), "nothing new, nothing written");
        }
    );
}

/// A message too long for the history is asked about before its tab closes, shown or not, and is not
/// replaced by the AI's nor by a previous one.
#[test]
fn repo_close_tab__a_message_too_long_to_keep_is_asked_about() {
    run_isolated!(
        "repo_close_tab__a_message_too_long_to_keep_is_asked_about",
        |area| {
            let repo = fixture_repo(area);
            let other = other_repo(area, "other");
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            let long = "y".repeat(64 * 1024 + 1);
            d.app.inspector_state.message_history.record(&root, "older");
            write(&mut d, "A title", &long);
            d.app.use_previous_message("older");
            assert_eq!(box_of(&d.app).0, "A title");
            assert!(
                status_text(&d.app).contains("64 KB"),
                "{}",
                status_text(&d.app)
            );
            let answer = crate::app::AiCommitAnswer::Message(Ok(("feat: words".into(), "".into())));
            d.app
                .ai_commit_tx
                .send((root.clone(), answer))
                .expect("the answer");
            d.settle();
            assert_eq!(box_of(&d.app).0, "A title");

            show(&mut d, &other);
            let at = d
                .app
                .open_repo_tabs
                .iter()
                .position(|tab| *tab == root)
                .expect("its tab");
            d.app.close_repo_tab(at);
            d.settle();
            assert!(
                d.has_text_containing("over 64 KB"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Stay (Esc)");
            assert!(d.app.open_repo_tabs.contains(&root));
            d.app.close_repo_tab(at);
            d.settle();
            d.click_label("Leave anyway");
            assert!(!d.app.open_repo_tabs.contains(&root));
            assert!(quit(&mut d));
        }
    );
}

/// DOMANDE-6, with DOMANDE-5: work begun while CtrlGit waited to quit is asked about.
#[test]
fn app_quit__when_finished_asks_about_work_begun_meanwhile() {
    run_isolated!(
        "app_quit__when_finished_asks_about_work_begun_meanwhile",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = open(&repo);
            d.run_until("the merge", |app| {
                in_merge_with_conflicts(app) && quiet(app)
            });
            d.settle();
            let root = d.app.repo_root.clone();
            d.app.git_actions.insert(root, "Push".into());
            d.app.handle_close_request(&d.ctx.clone(), true);
            d.settle();
            d.click_label("Quit when finished");
            d.settle();
            d.click_label("C conflict.txt");
            d.click_label("Take all of B");
            d.settle();
            d.app.git_actions.clear();
            d.settle();
            assert!(!d.app.quit_confirmed && !d.close_asked);
            assert!(
                d.has_text_containing("Your picks and edits"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Stay (Esc)");
            d.settle();
            assert!(!d.app.quit_confirmed, "*Stay* stays");
        }
    );
}

/// At a stopped merge *Git: Use a Previous Commit Message…* is for the field on screen: a message that
/// went to the history with its tab is brought back where it was written.
#[test]
fn commit_previous_messages__at_a_stopped_merge_go_in_its_panel() {
    run_isolated!(
        "commit_previous_messages__at_a_stopped_merge_go_in_its_panel",
        |area| {
            let (repo, mut d) = resolved_merge(area);
            let root = d.app.repo_root.clone();
            d.app
                .inspector_state
                .message_history
                .record(&root, "Why we merged\n\nin two lines");
            d.app.inspector_state.operation_summary = "Something else".into();
            d.app.inspector_state.commit_message = "a draft".into();
            d.settle();
            d.app
                .execute_palette_command(PaletteCommand::UsePreviousCommitMessage);
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(panel_of(&d.app), ("Why we merged", "in two lines"));
            assert_eq!(box_of(&d.app).0, "a draft");
            assert!(
                d.app
                    .inspector_state
                    .message_history
                    .holds(&root, "Something else")
            );
            d.click_label("Commit and Merge");
            d.run_until("the merge done", |app| {
                operation(app).is_none() && quiet(app)
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%B"]).trim(),
                "Why we merged\n\nin two lines"
            );
        }
    );
}

/// The message typed at one step of a rebase is used there and not carried to the next, which starts
/// from git's.
#[test]
fn operation_continue__the_next_step_starts_from_gits_message() {
    run_isolated!(
        "operation_continue__the_next_step_starts_from_gits_message",
        |area| {
            let repo = two_steps(area);
            assert!(!git_output_ok(&repo, &["rebase", "main"]));
            let mut d = open(&repo);
            d.run_until("the first stop", |app| {
                operation(app) == Some("rebase") && quiet(app)
            });
            fs::write(repo.join("one.txt"), "both\n").expect("resolve");
            git(&repo, &["add", "one.txt"]);
            d.app.refresh_state();
            d.run_until("the resolution", quiet);
            open_working_changes(&mut d.app);
            d.settle();
            assert_eq!(panel_of(&d.app).0, "first step");
            d.app.inspector_state.operation_summary = "first step, rebased".into();
            d.settle();
            d.click_label("Continue Rebase");
            d.run_until("the second stop", |app| {
                quiet(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.iter().any(|f| f.path == "two.txt"))
            });
            d.settle();
            assert_eq!(panel_of(&d.app).0, "second step");
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "first step, rebased"
            );
            assert!(quit(&mut d));
            assert_eq!(
                saved(&repo),
                ["first step, rebased"],
                "where git may refuse it"
            );
        }
    );
}

/// `topic`, checked out, with *first step* (`one.txt`) and *second step* (`two.txt`), both in conflict
/// with `main`.
fn two_steps(area: &Path) -> PathBuf {
    let repo = area.join("steps");
    fs::create_dir_all(&repo).expect("create it");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "t"]);
    git(&repo, &["config", "user.email", "t@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    let commit = |file: &str, text: &str, subject: &str| {
        fs::write(repo.join(file), text).expect("write");
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", subject]);
    };
    fs::write(repo.join("one.txt"), "base\n").expect("write");
    commit("two.txt", "base\n", "base");
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    commit("one.txt", "topic\n", "first step");
    commit("two.txt", "topic\n", "second step");
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("one.txt"), "main\n").expect("write");
    commit("two.txt", "main\n", "main moves");
    git(&repo, &["checkout", "-q", "topic"]);
    repo
}

/// Opens `repo`, stopped at the operation `kind`, with its panel shown.
fn open_stopped(repo: &Path, kind: &'static str) -> Driver {
    let mut d = open(repo);
    d.run_until("the stop", |app| operation(app) == Some(kind) && quiet(app));
    open_working_changes(&mut d.app);
    d.settle();
    d
}

/// A hook that waits for `.git/go`, then ends with `code`.
fn held_hook(repo: &Path, name: &str, code: u8) {
    hook(
        repo,
        name,
        &format!("while [ ! -f .git/go ]; do sleep 0.1; done\nexit {code}"),
    );
}

/// *Continue* writes the message in git's own file: what is typed while it runs is the user's, and a
/// hook that refuses does not bring the older text back (counter-review of phase 7).
#[test]
fn operation_continue__what_is_typed_while_it_runs_stays() {
    run_isolated!(
        "operation_continue__what_is_typed_while_it_runs_stays",
        |area| {
            let repo = two_steps(area);
            assert!(!git_output_ok(&repo, &["rebase", "main"]));
            fs::write(repo.join("one.txt"), "both\n").expect("resolve");
            git(&repo, &["add", "one.txt"]);
            held_hook(&repo, "prepare-commit-msg", 1);
            let mut d = open_stopped(&repo, "rebase");
            d.app.inspector_state.operation_summary = "first draft".into();
            d.settle();
            d.click_label("Continue Rebase");
            assert!(d.app.git_action_running());
            d.app.inspector_state.operation_summary = "the message I want".into();
            d.settle();
            fs::write(repo.join(".git/go"), "").expect("let it end");
            d.run_until("refused", |app| {
                quiet(app) && app.inspector_state.hook_stop.is_some()
            });
            d.settle();
            assert_eq!(panel_of(&d.app).0, "the message I want");
            d.click_label("Continue without hooks");
            d.run_until("the next step", quiet);
            d.settle();
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "the message I want"
            );
            assert_eq!(panel_of(&d.app).0, "second step");
        }
    );
}

/// What could not be read of the operation for an instant is no other step.
#[test]
fn operation_message__stays_when_the_step_is_not_read_once() {
    run_isolated!(
        "operation_message__stays_when_the_step_is_not_read_once",
        |area| {
            let (_repo, mut d) = resolved_merge(area);
            d.app.inspector_state.operation_summary = "typed by me".into();
            d.settle();
            let taken = (d.app.repo_state.as_mut().expect("the merge"))
                .operation_detail
                .take();
            d.settle();
            assert_eq!(panel_of(&d.app).0, "typed by me");
            d.app
                .repo_state
                .as_mut()
                .expect("the merge")
                .operation_detail = taken;
            d.settle();
            assert_eq!(panel_of(&d.app).0, "typed by me");
        }
    );
}

/// A message over 64 KB a hook refuses at a cherry-pick is still in the panel, and nothing says it is
/// not.
#[test]
fn operation_continue__a_refused_message_too_long_to_keep_stays() {
    run_isolated!(
        "operation_continue__a_refused_message_too_long_to_keep_stays",
        |area| {
            let repo = two_steps(area);
            git(&repo, &["checkout", "-q", "main"]);
            assert!(!git_output_ok(&repo, &["cherry-pick", "topic"]));
            fs::write(repo.join("two.txt"), "both\n").expect("resolve");
            git(&repo, &["add", "two.txt"]);
            hook(&repo, "pre-commit", "exit 1");
            let mut d = open_stopped(&repo, "cherry-pick");
            d.app.inspector_state.operation_description = "x".repeat(70 * 1024);
            d.settle();
            d.app
                .execute_palette_command(PaletteCommand::ContinueOperation);
            d.run_until("refused", |app| {
                quiet(app) && app.inspector_state.hook_stop.is_some()
            });
            d.settle();
            assert_eq!(panel_of(&d.app).1.len(), 70 * 1024);
            assert!(
                !status_text(&d.app).contains("64 KB"),
                "{}",
                status_text(&d.app)
            );
        }
    );
}

/// The palette's commit at a stopped patch is *Continue Patch*: the patch keeps its author, and nothing
/// is left half done.
#[test]
fn commit_palette__at_a_stopped_patch_keeps_its_author() {
    run_isolated!(
        "commit_palette__at_a_stopped_patch_keeps_its_author",
        |area| {
            let repo = two_steps(area);
            git(
                &repo,
                &[
                    "commit",
                    "-q",
                    "--amend",
                    "--no-edit",
                    "--author=Ann Other <ann@example.invalid>",
                ],
            );
            let patch = area.join("p.patch");
            let text = git_stdout(&repo, &["format-patch", "-1", "--stdout"]);
            fs::write(&patch, text).expect("the patch");
            git(&repo, &["checkout", "-q", "main"]);
            let path = patch.to_str().expect("UTF-8");
            assert!(!git_output_ok(&repo, &["am", "-3", path]));
            fs::write(repo.join("two.txt"), "both\n").expect("resolve");
            git(&repo, &["add", "two.txt"]);
            let mut d = open_stopped(&repo, "am");
            d.app.execute_palette_command(PaletteCommand::CommitAndPush);
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.run_until("the patch", |app| operation(app).is_none() && quiet(app));
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%an %s"]).trim(),
                "Ann Other second step"
            );
        }
    );
}

/// *Amend* ticked before a rebase is not for its `edit` stop: the commit taken apart there is made of new
/// commits, the one before it is not rewritten, and the last commit's message does not stay in the box
/// as if the user had written it.
#[test]
fn commit_palette__an_amend_ticked_before_the_stop_rewrites_nothing() {
    run_isolated!(
        "commit_palette__an_amend_ticked_before_the_stop_rewrites_nothing",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "third"]);
            fs::write(repo.join("new.txt"), "n").expect("write");
            let mut d = open(&repo);
            open_working_changes(&mut d.app);
            d.settle();
            d.click_label("Amend");
            d.run_until("the last message", |app| box_of(app).0 == "third");
            git(
                &repo,
                &["config", "sequence.editor", "sed -i -e '2s/^pick/edit/'"],
            );
            git(&repo, &["rebase", "-q", "-i", "--root"]);
            git(&repo, &["reset", "-q", "HEAD^"]);
            git(&repo, &["add", "a.txt"]);
            let subjects = |repo: &Path| git_stdout(repo, &["log", "--format=%s"]);
            let one_staged = |app: &CtrlGitApp| {
                operation(app) == Some("rebase")
                    && quiet(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.staged.len() == 1)
            };
            d.app.refresh_state();
            d.run_until("the stop", one_staged);
            open_working_changes(&mut d.app);
            d.app.inspector_state.operation_summary = "first part".into();
            d.settle();
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.run_until("the commit", quiet);
            d.settle();
            assert_eq!(
                subjects(&repo),
                "first part\nbase\n",
                "{}",
                status_text(&d.app)
            );
            assert!(!d.app.inspector_state.amend);
            assert_eq!(box_of(&d.app), ("", ""));
        }
    );
}

/// *Git: Amend Last Commit…* at a commit taken apart: the last commit's message comes in the panel, where
/// it is seen, and the palette's commit amends with it. It counts for that step and that repository, also
/// after a visit to another tab, and not after the panel's button has made a new commit.
#[test]
fn commit_amend__asked_at_a_stop_uses_the_panel() {
    run_isolated!("commit_amend__asked_at_a_stop_uses_the_panel", |area| {
        let repo = fixture_repo(area);
        let other = other_repo(area, "other");
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "third"]);
        for name in ["one.txt", "two.txt", "three.txt", "four.txt"] {
            fs::write(repo.join(name), name).expect("write");
        }
        git(
            &repo,
            &["config", "sequence.editor", "sed -i -e '1s/^pick/edit/'"],
        );
        git(&repo, &["rebase", "-q", "-i", "HEAD~1"]);
        git(&repo, &["reset", "-q", "HEAD^"]);
        git(&repo, &["add", "dir/b.txt"]);
        git(&repo, &["commit", "-qm", "first part"]);
        let mut d = open(&repo);
        let stage = |d: &mut Driver, file: &str| {
            git(&repo, &["add", file]);
            d.app.refresh_state();
            d.run_until("it staged", |app| {
                quiet(app)
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.working.staged.len() == 1 && r.operation.as_deref() == Some("rebase")
                    })
            });
            open_working_changes(&mut d.app);
            d.settle();
        };
        let subjects = || git_stdout(&repo, &["log", "-3", "--format=%s"]);
        let commit = |d: &mut Driver| {
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.run_until("the commit", quiet);
            d.settle();
        };

        stage(&mut d, "one.txt");
        assert_eq!(panel_of(&d.app).0, "third");
        d.app.inspector_state.operation_summary = "being written".into();
        d.app
            .execute_palette_command(PaletteCommand::AmendLastCommit);
        d.run_until("the last message", |app| panel_of(app).0 == "first part");
        assert!(
            (d.app.inspector_state.message_history).holds(&d.app.repo_root, "being written"),
            "what was written there is kept"
        );
        show(&mut d, &other);
        show(&mut d, &repo);
        open_working_changes(&mut d.app);
        d.settle();
        assert_eq!(panel_of(&d.app).0, "first part");
        commit(&mut d);
        assert_eq!(subjects(), "first part\nsecond\nbase\n");
        assert_eq!(
            git_stdout(&repo, &["show", "--format=", "--name-only", "HEAD"]),
            "dir/b.txt\none.txt\n"
        );

        // One amend: the next is a new commit.
        stage(&mut d, "two.txt");
        d.app.inspector_state.operation_summary = "second part".into();
        commit(&mut d);
        assert_eq!(subjects(), "second part\nfirst part\nsecond\n");

        // Asked, then the button that says it makes a commit.
        stage(&mut d, "three.txt");
        d.app
            .execute_palette_command(PaletteCommand::AmendLastCommit);
        d.run_until("the last message", |app| {
            app.inspector_state.operation_amends.is_some()
        });
        d.app.inspector_state.operation_summary = "by the button".into();
        d.settle();
        d.click_label("Commit staged changes, stay here");
        d.run_until("the commit", quiet);
        stage(&mut d, "four.txt");
        d.app.inspector_state.operation_summary = "a last part".into();
        commit(&mut d);
        assert_eq!(subjects(), "a last part\nby the button\nsecond part\n");
    });
}

/// The amend asked at a stop is for the commit that was the last one then: one made since in a terminal,
/// or by the panel's button while its commit ran, is not rewritten.
#[test]
fn commit_amend__asked_at_a_stop_never_rewrites_another_commit() {
    run_isolated!(
        "commit_amend__asked_at_a_stop_never_rewrites_another_commit",
        |area| {
            for by_the_button in [false, true] {
                let repo = fixture_repo(&{
                    let area = area.join(format!("{by_the_button}"));
                    fs::create_dir_all(&area).expect("create its folder");
                    area
                });
                git(&repo, &["add", "-A"]);
                git(&repo, &["commit", "-qm", "third"]);
                fs::write(repo.join("one.txt"), "one").expect("write");
                fs::write(repo.join("two.txt"), "two").expect("write");
                git(
                    &repo,
                    &["config", "sequence.editor", "sed -i -e '1s/^pick/edit/'"],
                );
                git(&repo, &["rebase", "-q", "-i", "HEAD~1"]);
                git(&repo, &["add", "one.txt"]);
                held_hook(&repo, "pre-commit", 0);
                let mut d = open_stopped(&repo, "rebase");
                let ask = |d: &mut Driver| {
                    d.app
                        .execute_palette_command(PaletteCommand::AmendLastCommit);
                    d.run_until("the last message", |app| {
                        app.reads_pending == 0 && app.inspector_state.operation_amends.is_some()
                    });
                    d.settle();
                    assert!(d.has("Message of the last commit, to amend"));
                };
                if by_the_button {
                    d.app.inspector_state.operation_summary = "made since".into();
                    d.settle();
                    d.click_label("Commit staged changes, stay here");
                    assert!(d.app.local_jobs_pending > 0);
                    ask(&mut d);
                    d.app.execute_palette_command(PaletteCommand::Commit);
                    fs::write(repo.join(".git/go"), "").expect("let it end");
                    d.run_until("both", quiet);
                } else {
                    ask(&mut d);
                    fs::write(repo.join(".git/go"), "").expect("no wait");
                    git(&repo, &["commit", "-qm", "made since"]);
                }
                git(&repo, &["add", "two.txt"]);
                d.app.refresh_state();
                d.run_until("the second staged", quiet);
                d.settle();
                d.app.execute_palette_command(PaletteCommand::Commit);
                d.run_until("refused", quiet);
                d.settle();
                assert!(
                    status_text(&d.app).contains("the last commit is another one now"),
                    "{}",
                    status_text(&d.app)
                );
                assert_eq!(
                    git_stdout(&repo, &["log", "--format=%s"]),
                    "made since\nthird\nsecond\nbase\n"
                );
            }
        }
    );
}

/// *Clear History* forgets the previous messages, not the two being written: the one brought back with ↑
/// and edited stays, and the one put aside is kept.
#[test]
fn commit_previous_messages__clearing_them_keeps_what_is_being_written() {
    run_isolated!(
        "commit_previous_messages__clearing_them_keeps_what_is_being_written",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            d.app.inspector_state.message_history.record(&root, "old");
            write(&mut d, "the draft", "");
            d.app.inspector_state.step_history(&root, true);
            d.app.inspector_state.commit_message = "old, edited".into();
            d.app.clear_message_history();
            d.settle();
            assert_eq!(box_of(&d.app).0, "old, edited");
            assert!(quit(&mut d));
            assert_eq!(saved(&repo), ["old, edited", "the draft"]);
        }
    );
}

/// The draft and the message committed fit alone but not together: the draft is back in the box. And a
/// replacement refused for the same reason leaves the previous messages as they were.
#[test]
fn commit_previous_messages__two_that_do_not_fit_together_push_nothing_out() {
    run_isolated!(
        "commit_previous_messages__two_that_do_not_fit_together_push_nothing_out",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            d.app.inspector_state.message_history.record(&root, "old");
            let (x, y) = ("x".repeat(40 * 1024), "y".repeat(40 * 1024));
            write(&mut d, "the draft", &x);
            d.app.inspector_state.step_history(&root, true);
            write(&mut d, "committed", &y);
            d.app.use_previous_message("old");
            assert_eq!(box_of(&d.app).0, "committed");
            assert_eq!(
                d.app.inspector_state.message_history.messages(&root),
                ["old"]
            );
            commit_all(&mut d, &repo);
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "committed"
            );
            assert_eq!(box_of(&d.app), ("the draft", x.as_str()));
        }
    );
}

/// Quitting while a commit runs whose message is too long for the history names it.
#[test]
fn app_quit__a_running_commit_with_a_long_message_is_named() {
    run_isolated!(
        "app_quit__a_running_commit_with_a_long_message_is_named",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["add", "-A"]);
            held_hook(&repo, "pre-commit", 0);
            let mut d = open(&repo);
            write(&mut d, "long", &"x".repeat(70 * 1024));
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.app.handle_close_request(&d.ctx.clone(), true);
            d.settle();
            assert!(d.has_text_containing("The message of the commit being made in repo"));
            d.click_label("Stay (Esc)");
            fs::write(repo.join(".git/go"), "").expect("let it end");
            d.run_until("committed", quiet);
            d.settle();
            assert!(quit(&mut d), "it is in its commit");
        }
    );
}

/// A message too long for the history is not left behind: put aside with ↑ it stays aside, comes back
/// with ↓, and is in the box again after the commit of another one.
#[test]
fn commit_previous_messages__a_draft_too_long_to_keep_is_never_dropped() {
    run_isolated!(
        "commit_previous_messages__a_draft_too_long_to_keep_is_never_dropped",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            d.app.inspector_state.message_history.record(&root, "old");
            let long = "x".repeat(70 * 1024);
            write(&mut d, "the draft", &long);
            d.app.inspector_state.focus_message = true;
            d.settle();
            d.key(Key::ArrowUp, Modifiers::NONE);
            assert_eq!(box_of(&d.app).0, "old");
            d.app.inspector_state.commit_message = "old, edited".into();
            d.key(Key::ArrowUp, Modifiers::NONE);
            assert_eq!(box_of(&d.app).0, "old, edited", "nothing moves");
            assert!(
                status_text(&d.app).contains("64 KB"),
                "{}",
                status_text(&d.app)
            );
            d.key(Key::ArrowDown, Modifiers::NONE);
            assert_eq!(box_of(&d.app), ("the draft", long.as_str()));
            assert!(
                d.app
                    .inspector_state
                    .message_history
                    .holds(&root, "old, edited")
            );

            d.key(Key::ArrowUp, Modifiers::NONE);
            commit_all(&mut d, &repo);
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "old, edited"
            );
            assert_eq!(box_of(&d.app), ("the draft", long.as_str()));
        }
    );
}

/// Two messages that don't fit in the history together are asked about: the second would push the first
/// out.
#[test]
fn app_quit__two_messages_too_long_together_are_asked_about() {
    run_isolated!(
        "app_quit__two_messages_too_long_together_are_asked_about",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            d.app.inspector_state.message_history.record(&root, "old");
            write(&mut d, "the draft", &"x".repeat(40 * 1024));
            d.app.inspector_state.step_history(&root, true);
            write(&mut d, "edited", &"y".repeat(40 * 1024));
            assert!(!quit(&mut d));
            d.settle();
            assert!(d.has_text_containing("over 64 KB"));
        }
    );
}

/// *Clear History* gives back the draft ↑ had put aside, and a message brought back with ↑ while its
/// commit runs is not there twice when git refuses it.
#[test]
fn commit_previous_messages__clearing_them_gives_the_draft_back() {
    run_isolated!(
        "commit_previous_messages__clearing_them_gives_the_draft_back",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            d.app.inspector_state.message_history.record(&root, "old");
            write(&mut d, "the draft", "its reasons");
            d.app.inspector_state.step_history(&root, true);
            d.app.clear_message_history();
            assert_eq!(box_of(&d.app), ("the draft", "its reasons"));

            git(&repo, &["add", "-A"]);
            held_hook(&repo, "pre-commit", 1);
            d.app.refresh_state();
            d.run_until("staged", quiet);
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.app.inspector_state.step_history(&root, true);
            assert_eq!(box_of(&d.app), ("the draft", "its reasons"));
            fs::write(repo.join(".git/go"), "").expect("let it end");
            d.run_until("refused", quiet);
            d.settle();
            assert_eq!(box_of(&d.app), ("the draft", "its reasons"));
        }
    );
}

/// A commit whose message is too long for the history, refused once its tab is closed: the message waits
/// there, and CtrlGit asks before it closes.
#[test]
fn repo_close_tab__a_long_message_refused_afterwards_is_not_lost() {
    run_isolated!(
        "repo_close_tab__a_long_message_refused_afterwards_is_not_lost",
        |area| {
            let repo = fixture_repo(area);
            let other = other_repo(area, "other");
            git(&repo, &["add", "-A"]);
            held_hook(&repo, "pre-commit", 1);
            let mut d = open(&repo);
            show(&mut d, &other);
            show(&mut d, &repo);
            write(&mut d, "long", &"x".repeat(70 * 1024));
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.settle();
            d.app.close_repo_tab(0);
            fs::write(repo.join(".git/go"), "").expect("let it end");
            d.run_until("refused", |app| app.local_jobs_pending == 0 && quiet(app));
            d.settle();
            assert!(!quit(&mut d), "asked");
            d.settle();
            d.click_label("Stay (Esc)");
            show(&mut d, &repo);
            assert_eq!(box_of(&d.app).0, "long");
        }
    );
}

/// *Don't Open* on the repository shown asks as closing its tab does.
#[test]
fn repo_trust__refusing_the_repository_shown_keeps_its_message() {
    run_isolated!(
        "repo_trust__refusing_the_repository_shown_keeps_its_message",
        |area| {
            let repo = fixture_repo(area);
            let mut d = open(&repo);
            let root = d.app.repo_root.clone();
            write(&mut d, "long", &"x".repeat(70 * 1024));
            d.app.dont_open(&root, false);
            d.settle();
            assert!(d.has_text_containing("over 64 KB"));
            d.click_label("Stay (Esc)");
            write(&mut d, "Half a message", "");
            d.app.dont_open(&root, false);
            assert!(d.app.prompt_modal.is_none());
            d.run_until("the file written", |_| saved(&repo) == ["Half a message"]);
            assert!(status_text(&d.app).contains("previous messages"));
        }
    );
}

/// *Quit now* stops a commit: its message, which the disk refused, is asked about.
#[test]
fn app_quit__now_asks_about_the_message_of_a_commit_that_runs() {
    run_isolated!(
        "app_quit__now_asks_about_the_message_of_a_commit_that_runs",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["add", "-A"]);
            held_hook(&repo, "pre-commit", 1);
            let mut d = open(&repo);
            let file = MessageHistory::default_path();
            fs::create_dir_all(file.join("in the way")).expect("a folder");
            write(&mut d, "the day's work", "");
            d.app.execute_palette_command(PaletteCommand::Commit);
            d.run_until("the failure said", |app| {
                status_text(app).contains("Could not save")
            });
            d.app.handle_close_request(&d.ctx.clone(), true);
            d.settle();
            d.click_label("Quit now");
            d.settle();
            assert!(!d.app.quit_confirmed);
            assert!(d.has_text_containing("could not be saved"));
            fs::write(repo.join(".git/go"), "").expect("let it end");
            d.click_label("Stay (Esc)");
            d.run_until("refused", quiet);
            d.settle();
            assert_eq!(box_of(&d.app).0, "the day's work");
        }
    );
}

/// *Commit and Push* asked in a tab left meanwhile: the push that did not start is said, and CtrlGit
/// does not close on it.
#[test]
fn app_quit__when_finished_stays_open_if_the_push_did_not_start() {
    run_isolated!(
        "app_quit__when_finished_stays_open_if_the_push_did_not_start",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            let other = other_repo(area, "other");
            fs::write(me.join("a.txt"), "mine\n").expect("write");
            git(&me, &["add", "-A"]);
            held_hook(&me, "pre-commit", 0);
            let mut d = open(&me);
            write(&mut d, "to push", "");
            d.app.execute_palette_command(PaletteCommand::CommitAndPush);
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other one", |app| {
                app.repo_root == other.to_string_lossy() && app.repo_state.is_some()
            });
            d.app.quit_when_idle = true;
            fs::write(me.join(".git/go"), "").expect("let it end");
            d.run_until("the commit to end", |app| app.local_jobs_pending == 0);
            d.settle();
            assert!(!d.app.quit_confirmed && !d.close_asked);
            let said = status_text(&d.app);
            assert_eq!(said, "Committed in me, not pushed: switch to it and Push");
        }
    );
}

/// *Continue Rebase* that stops again at an `edit` is not finished, though git says it went well.
#[test]
fn app_quit__when_finished_stays_open_if_a_rebase_stops_again() {
    run_isolated!(
        "app_quit__when_finished_stays_open_if_a_rebase_stops_again",
        |area| {
            let repo = two_steps(area);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("two.txt"), "base\n").expect("write");
            git(&repo, &["commit", "-qam", "two back"]);
            git(&repo, &["checkout", "-q", "topic"]);
            git(
                &repo,
                &["config", "sequence.editor", "sed -i -e '2s/^pick/edit/'"],
            );
            assert!(!git_output_ok(&repo, &["rebase", "-i", "main"]));
            fs::write(repo.join("one.txt"), "both\n").expect("resolve");
            git(&repo, &["add", "one.txt"]);
            let mut d = open_stopped(&repo, "rebase");
            d.click_label("Continue Rebase");
            d.app.quit_when_idle = true;
            d.run_until("the next stop", |app| {
                quiet(app)
                    && app
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.operation_detail.as_ref())
                        .is_some_and(|detail| detail.step_applied)
            });
            d.settle();
            assert!(!d.app.quit_confirmed && !d.close_asked);
        }
    );
}
