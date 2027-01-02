//! Push, pull, fetch, clone, and the questions git and ssh ask (credentials).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

/// The commits the upstream has and the branch hasn't show on the toolbar button that brings
/// them in (*Pull ↓2*), as *Push ↑1* shows the ones to send; a button set to *Fetch All* keeps
/// its name, since it would not pull them.
#[test]
fn e2e_the_toolbar_counts_the_commits_to_pull_and_to_push() {
    run_isolated!(
        "e2e_the_toolbar_counts_the_commits_to_pull_and_to_push",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            for n in 0..2 {
                fs::write(other.join("theirs.txt"), format!("{n}\n")).expect("write theirs.txt");
                git(&other, &["add", "."]);
                git(&other, &["commit", "-qm", &format!("theirs {n}")]);
            }
            git(&other, &["push", "-q", "origin", "main"]);
            git(&me, &["fetch", "-q"]);
            fs::write(me.join("mine.txt"), "mine\n").expect("write mine.txt");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "mine"]);
            fs::write(me.join("scratch.txt"), "a change\n").expect("write scratch.txt");

            let mut d = Driver::open_with(&me, |app| {
                app.config.toolbar_fetch_action = ToolbarFetchMode::Pull.config_value().into();
            });
            d.run_until("the upstream's counts", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.branches.iter().any(|b| {
                        b.current
                            && b.upstream
                                .as_ref()
                                .is_some_and(|u| u.behind == 2 && u.ahead == 1)
                    })
                })
            });
            d.settle();
            assert!(d.has("Pull ↓2"), "{:?}", d.visible_labels());
            assert!(d.has("Push ↑1"), "{:?}", d.visible_labels());

            d.app.config.toolbar_fetch_action = ToolbarFetchMode::FetchAll.config_value().into();
            d.settle();
            assert!(d.has("Fetch"), "{:?}", d.visible_labels());
            assert!(
                !d.has("Pull ↓2") && !d.has("Fetch ↓2"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

#[test]
fn e2e_clone_modal_opens_from_shortcut_and_cancels() {
    run_isolated!("e2e_clone_modal_opens_from_shortcut_and_cancels", |area| {
        let mut d = Driver::open(&fixture_repo(area));

        d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
        assert!(d.app.clone_repo_modal.is_open);

        d.click_label("Cancel");
        assert!(!d.app.clone_repo_modal.is_open);
    });
}

/// A branch rewritten here after it was pushed (a soft reset and a new commit, as for a squash):
/// the toolbar's Push says *Force Push ↑1*, and its click opens *Force Push* at
/// once, without running git: force with lease first, the old commits listed. A pull would
/// bring them back.
#[test]
fn e2e_a_push_refused_after_a_rewrite_offers_to_replace_the_remote_branch() {
    run_isolated!(
        "e2e_a_push_refused_after_a_rewrite_offers_to_replace_the_remote_branch",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            git(&me, &["switch", "-q", "-c", "feature"]);
            for n in 1..=2 {
                fs::write(me.join(format!("w{n}.txt")), "wip\n").expect("write");
                git(&me, &["add", "."]);
                git(&me, &["commit", "-qm", &format!("wip {n}")]);
            }
            git(&me, &["push", "-q", "-u", "origin", "feature"]);
            git(&me, &["reset", "-q", "--soft", "main"]);
            git(&me, &["commit", "-qm", "feature squashed"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");

            let mut d = Driver::open(&me);
            // Reachable by name too, saying what it replaces.
            d.app.execute_palette_command(PaletteCommand::ForcePush);
            d.settle();
            assert!(
                matches!(
                    d.app.prompt_modal,
                    Some(PromptModal::ForcePushConfirm { ref reason, .. })
                        if reason.starts_with("Replaces 'origin/feature' with 'feature'")
                ),
                "{:?}",
                d.app.prompt_modal.as_ref().map(|_| ())
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            assert!(!d.has("Push ↑1"), "{:?}", d.visible_labels());
            let before = last_git_command_id();
            d.click_label("Force Push ↑1");
            d.settle();
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::ReplaceRemote { .. })),
                "opened by the click itself"
            );
            assert_eq!(
                git_commands_since(&me, before),
                Vec::<String>::new(),
                "no git before the choice"
            );
            let labels = d.visible_labels();
            for wanted in ["Force Push with Lease", "Compare…", "Pull", "Cancel (Esc)"] {
                assert!(d.has(wanted), "{wanted}: {labels:?}");
            }
            assert!(
                labels
                    .iter()
                    .any(|l| l.starts_with("You rewrote 'feature' here")),
                "{labels:?}"
            );
            // Counted as people write it (review 2026-11-25, B23: "1 commit(s)").
            assert!(
                d.has_text_starting_with("Arrives: 1 commit of 'feature'."),
                "{labels:?}"
            );
            assert!(d.has("Leaves 'origin/feature' (2 commits):"), "{labels:?}");
            assert!(
                labels.iter().any(|l| l.ends_with("wip 2 — me")),
                "{labels:?}"
            );
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "feature"]),
                "wip 2\nwip 1\nbase\n",
                "nothing is pushed before the choice"
            );

            d.click_label("Force Push with Lease");
            d.run_until("the force push", |app| {
                app.local_jobs_pending == 0 && app.prompt_modal.is_none()
            });
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "feature"]),
                "feature squashed\nbase\n"
            );
            assert!(
                d.app.status_message.as_ref().is_some_and(|(status, _)| {
                    status == "Replaced 'origin/feature' with 'feature' (force push with lease)"
                }),
                "{:?}",
                d.app.status_message
            );
            d.run_until("the plain Push back", |app| app.rewritten_here().is_none());
            d.settle();
            assert!(d.has("Push"), "{:?}", d.visible_labels());
            assert!(!d.has("Force Push ↑1"));
        }
    );
}

/// Rewritten here, and a colleague pushed on top of the old version after the last fetch (the
/// scenarios O3 and O4 of 24/11/2026): the toolbar still sees only the old version and offers to
/// replace it; the lease refuses, the remote branch is fetched, and Push then names the
/// colleague's commit and offers *Integrate and Replace*, which puts it on top of the new
/// version before replacing the old one.
#[test]
fn e2e_a_colleagues_commit_on_the_old_version_is_integrated_before_replacing_it() {
    run_isolated!(
        "e2e_a_colleagues_commit_on_the_old_version_is_integrated_before_replacing_it",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(
                &other,
                &["config", "user.email", "colleague@example.invalid"],
            );
            fs::write(me.join("a.txt"), "amended\n").expect("write");
            git(&me, &["commit", "-qa", "--amend", "--no-edit"]);
            fs::write(other.join("theirs.txt"), "theirs\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague work"]);
            git(&other, &["push", "-q", "origin", "main"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");

            let mut d = Driver::open(&me);
            d.settle();
            d.click_label("Force Push ↑1");
            d.settle();
            d.click_label("Force Push with Lease");
            d.run_until("the stale lease", |app| {
                app.local_jobs_pending == 0 && status_text(app).contains("It is fetched now")
            });
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "main"]),
                "colleague work\nbase\n",
                "nothing replaced"
            );
            d.run_until("the colleague's commit known", |app| {
                app.rewritten_here().is_none()
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.branches.iter().any(|b| {
                            b.current && b.upstream.as_ref().is_some_and(|u| u.behind == 2)
                        })
                    })
            });
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the rejection", |app| {
                matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
            });
            d.settle();
            let labels = d.visible_labels();
            for wanted in [
                "Integrate and Replace",
                "Pull",
                "Force Push…",
                "Cancel (Esc)",
            ] {
                assert!(d.has(wanted), "{wanted}: {labels:?}");
            }
            assert!(
                labels
                    .iter()
                    .any(|l| l.contains("re-applies their 1 commit(s) on top of your new version")),
                "said before it runs: {labels:?}"
            );
            assert!(
                labels.iter().any(|l| l.ends_with("colleague work — other")),
                "{labels:?}"
            );
            d.click_label("Integrate and Replace");
            d.run_until("the integration", |app| {
                app.local_jobs_pending == 0 && app.prompt_modal.is_none()
            });
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "main"]),
                "colleague work\nbase\n"
            );
            assert_eq!(
                git_stdout(&origin, &["show", "main~1:a.txt"]),
                "amended\n",
                "the colleague's commit sits on the new version"
            );
            assert!(
                status_text(&d.app).starts_with("Re-applied 1 commit(s) on 'main'"),
                "{}",
                status_text(&d.app)
            );
        }
    );
}

/// *Integrate and Replace* stopped by a conflict (the colleague changed the line the amend
/// changed): the status says to push again once it is resolved, the conflict is open, nothing
/// is pushed; resolved and continued, Push offers to replace the remote branch, the colleague's
/// commit named as already re-applied (found in the real window, 24/11/2026: the generic
/// "Stopped on 1 conflicted file" left out the push).
#[test]
fn e2e_integrate_stopped_by_a_conflict_says_to_push_again_and_then_replaces() {
    run_isolated!(
        "e2e_integrate_stopped_by_a_conflict_says_to_push_again_and_then_replaces",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(
                &other,
                &["config", "user.email", "colleague@example.invalid"],
            );
            fs::write(other.join("a.txt"), "theirs\n").expect("write");
            git(&other, &["commit", "-qam", "colleague edit"]);
            git(&other, &["push", "-q", "origin", "main"]);
            git(&me, &["fetch", "-q"]);
            fs::write(me.join("a.txt"), "amended\n").expect("write");
            git(&me, &["commit", "-qa", "--amend", "--no-edit"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");

            let mut d = Driver::open(&me);
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the rejection", |app| {
                matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
            });
            d.settle();
            d.click_label("Integrate and Replace");
            d.run_until("the conflict", |app| {
                app.local_jobs_pending == 0
                    && status_text(app).starts_with("Integrating stopped on a conflict")
            });
            assert!(
                status_text(&d.app).ends_with("then push 'main' again to replace 'origin/main'"),
                "{}",
                status_text(&d.app)
            );
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "main"]),
                "colleague edit\nbase\n",
                "nothing pushed"
            );

            fs::write(me.join("a.txt"), "both\n").expect("write");
            git(&me, &["add", "a.txt"]);
            git(
                &me,
                &["-c", "core.editor=true", "cherry-pick", "--continue"],
            );
            d.run_until("the cherry-pick done", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.is_none() && r.working.conflicts.is_empty())
            });
            d.run_until("the refresh", |app| {
                !app.is_refreshing && !app.pending_full_refresh
            });
            d.settle();
            d.click_label("Push ↑2");
            d.run_until("the replace question", |app| {
                matches!(app.prompt_modal, Some(PromptModal::ReplaceRemote { .. }))
            });
            d.settle();
            let labels = d.visible_labels();
            assert!(
                labels
                    .iter()
                    .any(|l| l.contains("already re-applied in 'main'")),
                "{labels:?}"
            );
            d.click_label("Force Push with Lease");
            d.run_until("the force push", |app| {
                app.local_jobs_pending == 0 && app.prompt_modal.is_none()
            });
            assert_eq!(
                git_stdout(&origin, &["show", "main:a.txt"]),
                "both\n",
                "the resolution replaced the old version"
            );
        }
    );
}

/// Commits the branch never had, all with the user's email — pushed from their other computer:
/// Pull is the main button, and replacing them takes a second confirmation (counter-review of
/// 24/11/2026, 2).
#[test]
fn e2e_own_commits_from_another_computer_are_pulled_first_and_replaced_only_when_confirmed() {
    run_isolated!(
        "e2e_own_commits_from_another_computer_are_pulled_first_and_replaced_only_when_confirmed",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let laptop = clone_of(area, &origin, "laptop");
            let email = git_stdout(&me, &["config", "user.email"]);
            git(&laptop, &["config", "user.email", email.trim()]);
            fs::write(laptop.join("laptop.txt"), "laptop\n").expect("write");
            git(&laptop, &["add", "."]);
            git(&laptop, &["commit", "-qm", "laptop work"]);
            git(&laptop, &["push", "-q", "origin", "main"]);
            fs::write(me.join("desk.txt"), "desk\n").expect("write");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "desk work"]);
            git(&me, &["fetch", "-q"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");

            let mut d = Driver::open(&me);
            d.click_label("Push ↑1");
            d.run_until("the question", |app| {
                matches!(app.prompt_modal, Some(PromptModal::ReplaceRemote { .. }))
            });
            d.settle();
            let labels = d.visible_labels();
            assert!(
                labels
                    .iter()
                    .any(|l| l.contains("Pushed from another computer? Pull them")),
                "{labels:?}"
            );
            d.click_label("Force Push with Lease");
            d.settle();
            assert!(
                matches!(
                    d.app.prompt_modal,
                    Some(PromptModal::ForcePushConfirm {
                        replace: Some(_),
                        ..
                    })
                ),
                "a second confirmation"
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "main"]),
                "laptop work\nbase\n",
                "nothing replaced without the confirmation"
            );
        }
    );
}

#[test]
fn e2e_a_rejected_push_offers_pull_before_force() {
    run_isolated!("e2e_a_rejected_push_offers_pull_before_force", |area| {
        // A colleague pushed first. The rejected push used to open the force push dialog
        // straight away; the way forward is a pull (docs/reviews/GIT_SEMANTICS_AUDIT.md, 3).
        let origin = area.join("origin.git");
        git(
            area,
            &[
                "init",
                "--bare",
                "-q",
                "-b",
                "main",
                origin.to_str().expect("UTF-8"),
            ],
        );
        let clone = |name: &str| {
            let dir = area.join(name);
            git(
                area,
                &[
                    "clone",
                    "-q",
                    "-c",
                    "core.autocrlf=false",
                    origin.to_str().expect("UTF-8"),
                    dir.to_str().expect("UTF-8"),
                ],
            );
            git(&dir, &["config", "user.name", name]);
            git(&dir, &["config", "user.email", "e2e@example.invalid"]);
            dir
        };
        let me = clone("me");
        fs::write(me.join("a.txt"), "base\n").expect("write");
        git(&me, &["add", "."]);
        git(&me, &["commit", "-qm", "base"]);
        git(&me, &["push", "-q", "-u", "origin", "main"]);
        let other = clone("other");
        // A colleague: commits under their own email.
        git(
            &other,
            &["config", "user.email", "colleague@example.invalid"],
        );
        fs::write(other.join("theirs.txt"), "theirs\n").expect("write");
        git(&other, &["add", "."]);
        git(&other, &["commit", "-qm", "colleague work"]);
        git(&other, &["push", "-q"]);
        fs::write(me.join("mine.txt"), "mine\n").expect("write");
        git(&me, &["add", "."]);
        git(&me, &["commit", "-qm", "my work"]);
        fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
        let me = canonical_path(&me).expect("canonical");

        let mut d = Driver::open(&me);
        d.click_label("Push ↑1");
        d.run_until("the push to be rejected", |app| {
            matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
        });
        d.settle();
        assert!(
            d.has("Pull") && d.has("Force Push…"),
            "{:?}",
            d.visible_labels()
        );
        // The colleague's commit is named, with its author.
        assert!(
            d.visible_labels()
                .iter()
                .any(|label| label.ends_with("colleague work — other")),
            "{:?}",
            d.visible_labels()
        );

        // Force is a second step, with its own confirmation.
        d.click_label("Force Push…");
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::ForcePushConfirm { .. })
        ));
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(d.app.prompt_modal.is_none());
        assert_eq!(
            git_stdout(&origin, &["log", "--format=%s", "main"]),
            "colleague work\nbase\n"
        );

        d.click_label("Push ↑1");
        d.run_until("the push to be rejected again", |app| {
            matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
        });
        d.settle();
        d.click_label("Pull");
        d.run_until("the pull", |app| {
            app.local_jobs_pending == 0 && app.prompt_modal.is_none()
        });
        assert!(git_stdout(&me, &["log", "--format=%s"]).contains("colleague work"));
        assert_eq!(
            git_stdout(&origin, &["log", "--format=%s", "main"]),
            "colleague work\nbase\n"
        );
    });
}

/// With `push.followTags` a push refused for its branch still sends the annotated tags: both
/// dialogs of a refused push say so (0.34 plan, phase 8), and nothing the second time, when the
/// tag is there already.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn sync_push_refused__e2e_the_dialog_says_the_tag_the_push_sent() {
    run_isolated!(
        "sync_push_refused__e2e_the_dialog_says_the_tag_the_push_sent",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(
                &other,
                &["config", "user.email", "colleague@example.invalid"],
            );
            fs::write(other.join("theirs.txt"), "theirs\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague work"]);
            git(&other, &["push", "-q"]);
            git(&me, &["config", "push.followTags", "true"]);
            fs::write(me.join("mine.txt"), "mine\n").expect("write");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "my work"]);
            git(&me, &["tag", "-a", "rel", "-m", "release"]);
            fs::write(
                me.join("scratch.txt"),
                "untracked
",
            )
            .expect("write");

            let said = "The tag 'rel' was sent: only the branch was refused.";
            let mut d = Driver::open(&me);
            d.click_label("Push ↑1");
            d.run_until("the push to be rejected", |app| {
                matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
            });
            d.settle();
            assert_eq!(git_stdout(&origin, &["tag", "-l"]), "rel\n");
            assert!(d.has(said), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            d.click_label("Push ↑1");
            d.run_until("the push to be rejected again", |app| {
                matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
            });
            d.settle();
            assert!(!d.has(said), "{:?}", d.visible_labels());
        }
    );
}

#[test]
fn e2e_a_push_git_refuses_for_the_upstream_name_asks_where_to_push() {
    run_isolated!(
        "e2e_a_push_git_refuses_for_the_upstream_name_asks_where_to_push",
        |area| {
            // A branch created from origin/main tracks it: `git push` refuses with
            // push.default=simple, and used to end in an error (docs/reviews/GIT_SEMANTICS_AUDIT.md, 26).
            let origin = area.join("origin.git");
            git(
                area,
                &[
                    "init",
                    "--bare",
                    "-q",
                    "-b",
                    "main",
                    origin.to_str().expect("UTF-8"),
                ],
            );
            let me = area.join("me");
            git(
                area,
                &[
                    "clone",
                    "-q",
                    "-c",
                    "core.autocrlf=false",
                    origin.to_str().expect("UTF-8"),
                    me.to_str().expect("UTF-8"),
                ],
            );
            git(&me, &["config", "user.name", "me"]);
            git(&me, &["config", "user.email", "e2e@example.invalid"]);
            git(&me, &["config", "push.default", "simple"]);
            fs::write(me.join("a.txt"), "base\n").expect("write");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "base"]);
            git(&me, &["push", "-q", "-u", "origin", "main"]);
            git(
                &me,
                &["checkout", "-q", "-b", "feature", "--track", "origin/main"],
            );
            fs::write(me.join("a.txt"), "feature\n").expect("write");
            git(&me, &["commit", "-qam", "feature work"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
            let me = canonical_path(&me).expect("canonical");

            let mut d = Driver::open(&me);
            d.click_label("Push ↑1");
            d.run_until("git to refuse and the dialog to open", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::PushTo {
                        upstream: Some(_),
                        ..
                    })
                )
            });
            d.settle();
            assert!(
                d.has("Push to the upstream, origin/main"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Push to origin/feature and make it the upstream");
            d.settle();
            d.click_label("Push to origin/feature");
            d.run_until("the push", |app| {
                app.local_jobs_pending == 0 && app.prompt_modal.is_none()
            });
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "-1", "feature"]),
                "feature work\n"
            );
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "main"]),
                "base\n"
            );
            assert_eq!(
                git_stdout(&me, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
                "origin/feature\n"
            );
        },
    );
}

/// Git for Windows asks "Should I try again?" through `GIT_ASK_YESNO` when a file it must
/// replace is open in another program (review 2026-11-20, phase 5), once per file: Retry (Enter)
/// answers yes, Skip (Escape) no, and Skip All answers no to the rest of that command's without
/// a dialog, while another command still asks.
#[test]
fn e2e_a_file_in_use_asks_to_retry_and_skip_all_answers_the_rest_of_its_command() {
    run_isolated!(
        "e2e_a_file_in_use_asks_to_retry_and_skip_all_answers_the_rest_of_its_command",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let endpoint = d
                .app
                .askpass
                .as_ref()
                .expect("the askpass server runs")
                .endpoint()
                .clone();
            let ask = |file: &str, command: &'static str| {
                let endpoint = endpoint.clone();
                let prompt = format!("Unlink of file '{file}' failed. Should I try again?");
                std::thread::spawn(move || {
                    ctrlgit_core::askpass::ask_in_command(&endpoint, &prompt, None, Some(command))
                        .expect("the question reaches CtrlGit")
                })
            };

            let asked = ask("dir/b.txt", "1");
            d.run_until("the retry dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            assert!(
                d.has("File in Use")
                    && d.has("A file is open in another program")
                    && d.has("dir/b.txt")
                    && d.has("Retry")
                    && d.has("Skip")
                    && d.has("Skip All"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(asked.join().unwrap(), Some("yes".to_string()));
            assert!(d.app.askpass_dialog.is_none());

            let asked = ask("dir/b.txt", "1");
            d.run_until("the retry dialog again", |app| app.askpass_dialog.is_some());
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(asked.join().unwrap(), None, "Skip: git is told no");

            let asked = ask("dir/c.txt", "1");
            d.run_until("the next file's dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            d.click_label("Skip All");
            assert_eq!(asked.join().unwrap(), None);
            // The command's next files: no, without a dialog.
            for file in ["dir/d.txt", "dir/e.txt"] {
                let asked = ask(file, "1");
                d.run_until("the question answered", |_| asked.is_finished());
                assert_eq!(asked.join().unwrap(), None, "{file}");
                assert!(d.app.askpass_dialog.is_none(), "{file} was asked");
            }
            // Another command asks again.
            let asked = ask("dir/d.txt", "2");
            d.run_until("another command's dialog", |app| {
                app.askpass_dialog.is_some()
            });
            d.settle();
            assert!(d.has("dir/d.txt"), "{:?}", d.visible_labels());
            d.click_label("Retry");
            assert_eq!(asked.join().unwrap(), Some("yes".to_string()));
        }
    );
}

/// A question as the askpass client sends it, on a connection the test holds: dropped, it is
/// the client gone with the git that started it (stopped by *Cancel*, or ended otherwise).
fn ask_and_hold(
    endpoint: &ctrlgit_core::askpass::Endpoint,
    prompt: &str,
    command: &str,
) -> std::io::BufReader<AskpassStream> {
    use std::io::Write;
    #[cfg(unix)]
    let mut stream = AskpassStream::connect(&endpoint.address).expect("connect");
    #[cfg(not(unix))]
    let mut stream = AskpassStream::connect(endpoint.address.as_str()).expect("connect");
    let question = serde_json::json!({
        "token": endpoint.token,
        "prompt": prompt,
        "hint": null,
        "command": command,
    });
    stream
        .write_all(format!("{question}\n").as_bytes())
        .expect("send the question");
    std::io::BufReader::new(stream)
}

#[cfg(unix)]
type AskpassStream = std::os::unix::net::UnixStream;
#[cfg(not(unix))]
type AskpassStream = std::net::TcpStream;

/// The answer CtrlGit sent on a held connection: `Some(None)` for a question declined.
fn answer_on(held: &mut std::io::BufReader<AskpassStream>) -> Option<Option<String>> {
    use std::io::BufRead;
    let mut line = String::new();
    held.read_line(&mut line).ok()?;
    let answer: serde_json::Value = serde_json::from_str(&line).ok()?;
    Some(answer["answer"].as_str().map(str::to_string))
}

/// Hangs up as the askpass client does when its git is stopped, and waits until CtrlGit has
/// let the question go: it closes its end, once the question is withdrawn, without an answer.
fn hang_up(mut held: std::io::BufReader<AskpassStream>) {
    held.get_ref()
        .shutdown(std::net::Shutdown::Write)
        .expect("hang up");
    assert_eq!(answer_on(&mut held), None, "an answer to a client gone");
}

/// The Windows pass of 26/11/2026, W5: a question of git stayed open once the command that
/// asked it was gone (*Cancel* of a checkout stopped on *File in Use* left the dialog over
/// *Checkout Cancelled*, waiting for a git that no longer was). It closes when its command
/// ends, and the status says so; over time too: an answer given as the command ends goes
/// nowhere, a question waiting behind another one is never shown once its command is gone,
/// and a switch of repository leaves a question of a command still running as it is.
#[test]
fn e2e_a_question_of_git_closes_when_its_command_ends() {
    run_isolated!(
        "e2e_a_question_of_git_closes_when_its_command_ends",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).unwrap();
            let other = fixture_repo(&other);
            let config = CtrlGitConfig {
                trusted_repositories: vec![
                    ctrlgit_core::trust::trust_key(other.to_str().unwrap()).unwrap(),
                ],
                ..test_config()
            };
            let mut d = Driver::open_with_config(&repo, config);
            let endpoint = d
                .app
                .askpass
                .as_ref()
                .expect("the askpass server runs")
                .endpoint()
                .clone();
            let in_use =
                |file: &str| format!("Unlink of file '{file}' failed. Should I try again?");
            let closed = |app: &CtrlGitApp| {
                app.askpass_dialog.is_none() && status_text(app).contains("has ended")
            };

            // The command stopped while its question is on screen.
            let held = ask_and_hold(&endpoint, &in_use("dir/b.txt"), "1");
            d.run_until("the retry dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            assert!(d.has("File in Use"), "{:?}", d.visible_labels());
            drop(held);
            d.run_until("the dialog closed, and said", closed);
            d.settle();
            assert!(!d.has("File in Use"), "{:?}", d.visible_labels());

            // Retry clicked as the command ends: nothing is answered, nothing stays open.
            let held = ask_and_hold(&endpoint, &in_use("dir/c.txt"), "2");
            d.run_until("the second dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            hang_up(held);
            assert!(
                d.app
                    .askpass_dialog
                    .as_ref()
                    .is_some_and(|dialog| dialog.withdrawn())
            );
            d.click_label("Retry");
            d.run_until("the dialog closed, and said", closed);

            // Two questions in a row: the one waiting behind is gone before it is shown.
            d.app.status_message = None;
            let mut first = ask_and_hold(&endpoint, &in_use("dir/d.txt"), "3");
            d.run_until("the first dialog", |app| app.askpass_dialog.is_some());
            let second = ask_and_hold(&endpoint, &in_use("dir/e.txt"), "4");
            let mut third = ask_and_hold(&endpoint, &in_use("dir/f.txt"), "5");
            d.settle();
            hang_up(second);
            assert!(d.has("dir/d.txt"), "{:?}", d.visible_labels());
            d.click_label("Retry");
            assert_eq!(answer_on(&mut first), Some(Some("yes".to_string())));
            d.run_until("the third dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            assert!(
                d.has("dir/f.txt") && !d.has("dir/e.txt"),
                "{:?}",
                d.visible_labels()
            );
            // A switch of repository: the command still runs, its question stays and is answered.
            d.app
                .open_repository_now(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                Path::new(&app.repo_root) == other && app.repo_state.is_some()
            });
            d.settle();
            assert!(d.app.askpass_dialog.is_some(), "the question was closed");
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(answer_on(&mut third), Some(None), "Skip: git is told no");

            // And one whose command ends once another repository is shown closes as well.
            let held = ask_and_hold(&endpoint, &in_use("dir/g.txt"), "6");
            d.run_until("the last dialog", |app| app.askpass_dialog.is_some());
            drop(held);
            d.run_until("the dialog closed, and said", closed);
        }
    );
}

#[test]
fn e2e_git_and_ssh_questions_are_answered_in_a_dialog() {
    run_isolated!(
        "e2e_git_and_ssh_questions_are_answered_in_a_dialog",
        |area| {
            // git and ssh used to fail at once when a remote wanted a password, a key its
            // passphrase or an unknown host a confirmation (docs/reviews/GIT_SEMANTICS_AUDIT.md, 23). The
            // questions come as the askpass client sends them (apps/ctrlgit/tests/askpass.rs
            // covers git and ssh running it).
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let endpoint = d
                .app
                .askpass
                .as_ref()
                .expect("the askpass server runs")
                .endpoint()
                .clone();
            let ask = |prompt: &'static str| {
                let endpoint = endpoint.clone();
                std::thread::spawn(move || {
                    ctrlgit_core::askpass::ask(&endpoint, prompt, None)
                        .expect("the question reaches CtrlGit")
                })
            };
            let shows = |d: &Driver, secret: &str| {
                d.texts.iter().any(|hit| hit.text.contains(secret))
                    || d.widgets.iter().any(|w| w.label.contains(secret))
            };

            // A password: masked while typed, sent with Enter.
            let asked = ask("Password for 'https://me@example.com': ");
            d.run_until("the password dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            assert!(
                d.has("Git Credentials") && d.has("https://me@example.com"),
                "{:?}",
                d.visible_labels()
            );
            d.type_text("s3cret-pw");
            assert!(!shows(&d, "s3cret-pw"), "the password is on screen");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(asked.join().unwrap(), Some("s3cret-pw".to_string()));
            assert!(d.app.askpass_dialog.is_none());

            // Cancelled: git gets no answer.
            let asked = ask("Username for 'https://example.com': ");
            d.run_until("the user name dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            d.type_text("octo-user");
            assert!(shows(&d, "octo-user"), "a user name is shown as typed");
            d.click_label("Cancel");
            assert_eq!(asked.join().unwrap(), None);

            // An unknown SSH host: the fingerprint to check; Escape answers no, trusting yes.
            const HOST_KEY: &str = "The authenticity of host 'example.com (192.0.2.1)' can't be established.\n\
            ED25519 key fingerprint is SHA256:Q2RcvsDy0Ss3m0jWvlK5Ug4aFGhZAoMa2l9wGCi9DQk.\n\
            Are you sure you want to continue connecting (yes/no/[fingerprint])? ";
            let asked = ask(HOST_KEY);
            d.run_until("the host key dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            assert!(
                d.has("Unknown SSH Host")
                    && d.has("SHA256:Q2RcvsDy0Ss3m0jWvlK5Ug4aFGhZAoMa2l9wGCi9DQk"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(asked.join().unwrap(), Some("no".to_string()));
            let asked = ask(HOST_KEY);
            d.run_until("the host key dialog again", |app| {
                app.askpass_dialog.is_some()
            });
            d.settle();
            d.click_label("Trust and Connect");
            assert_eq!(asked.join().unwrap(), Some("yes".to_string()));

            // A key's passphrase: the dialog offers to remember it, as the settings say at first;
            // a choice made there becomes the setting, for every key.
            assert_eq!(d.app.config.ssh_passphrase_storage, "ask");
            let asked = ask("Enter passphrase for key '/nowhere/.ssh/id_ed25519': ");
            d.run_until("the passphrase dialog", |app| app.askpass_dialog.is_some());
            d.settle();
            assert!(
                d.has("SSH Key Passphrase") && d.has("Remember it"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.toggled("No"), Some(true));
            d.click_label("In the system keychain");
            d.settle();
            assert!(
                d.has_text_starting_with("Saved in the system keychain once it opens the key"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Until CtrlGit closes");
            d.type_text("s3cret-phrase");
            assert!(!shows(&d, "s3cret-phrase"), "the passphrase is on screen");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(asked.join().unwrap(), Some("s3cret-phrase".to_string()));
            assert_eq!(d.app.config.ssh_passphrase_storage, "session");
            assert_eq!(
                ctrlgit_core::config::load_config().ssh_passphrase_storage,
                "session"
            );

            // Nothing typed reached the log.
            assert!(ctrlgit_core::get_git_command_log().iter().all(|entry| {
                let entry = format!("{entry:?}");
                !entry.contains("s3cret-pw") && !entry.contains("s3cret-phrase")
            }));
        },
    );
}

#[test]
fn e2e_saving_credentials_in_the_keychain_can_be_turned_off() {
    run_isolated!(
        "e2e_saving_credentials_in_the_keychain_can_be_turned_off",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            assert!(d.app.config.git_save_credentials, "on by default");
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Git & Identity");
            d.click_label("Save credentials in the system keychain");
            assert!(!d.app.config.git_save_credentials);
            // Not clicked here: it would forget the credentials saved on the machine running the test.
            assert!(d.has("Forget Saved Credentials"));
        },
    );
}

#[test]
fn e2e_tag_deleted_locally_is_listed_as_remote_tag_and_can_be_restored() {
    run_isolated!(
        "e2e_tag_deleted_locally_is_listed_as_remote_tag_and_can_be_restored",
        |area| {
            let repo = fixture_repo(area);
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = area.join("origin.git");
            git(
                &repo,
                &["remote", "add", "origin", &remote.to_string_lossy()],
            );
            // Otherwise the fetch the app runs on opening follows the tag back in, and whether
            // the row is still remote-only when it is clicked depends on that fetch's timing.
            git(&repo, &["config", "remote.origin.tagOpt", "--no-tags"]);
            git(&repo, &["tag", "release-1"]);
            git(&repo, &["push", "-q", "origin", "main", "--tags"]);
            ctrlgit_core::ops::fetch(&repo.to_string_lossy(), true).expect("fetch remote tag list");
            git(&repo, &["tag", "-d", "release-1"]);

            // The TAGS section starts collapsed.
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.tags_open = true);
            d.run_until("the remote-only tag to be listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remote_only_tags.iter().any(|t| t.name == "release-1"))
            });
            d.settle();
            assert!(
                d.has("Remote tag release-1"),
                "sidebar row: {:?}",
                d.visible_labels()
            );

            d.context_click_label("Remote tag release-1");
            d.click_label("\u{E20C} Restore Tag from origin");
            d.run_until("the tag to be restored locally", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.tags.iter().any(|t| t.name == "release-1") && r.remote_only_tags.is_empty()
                })
            });
            assert_eq!(
                git_stdout(&repo, &["tag", "--list", "release-1"]).trim(),
                "release-1"
            );
        },
    );
}

/// The "Show N more / Browse All..." row under a long pull request list used to be wider than
/// the sidebar; it widened the scroll content, so the submodule badges below it were drawn
/// past the sidebar's edge and cut.
#[test]
fn e2e_pull_request_more_row_keeps_submodule_badges_inside_the_sidebar() {
    run_isolated!(
        "e2e_pull_request_more_row_keeps_submodule_badges_inside_the_sidebar",
        |area| {
            let child = area.join("child");
            fs::create_dir(&child).unwrap();
            git(&child, &["init", "-q", "-b", "main"]);
            git(&child, &["config", "user.name", "Tester"]);
            git(&child, &["config", "user.email", "test@example.com"]);
            fs::write(child.join("lib.txt"), "lib\n").unwrap();
            git(&child, &["add", "lib.txt"]);
            git(&child, &["commit", "-qm", "child"]);
            let first = git_stdout(&child, &["rev-parse", "HEAD"])
                .trim()
                .to_string();
            fs::write(child.join("lib.txt"), "lib 2\n").unwrap();
            git(&child, &["commit", "-qam", "child 2"]);

            let repo = fixture_repo(area);
            git(&repo, &["config", "protocol.file.allow", "always"]);
            ctrlgit_core::ops::add_submodule(
                &repo.to_string_lossy(),
                &child.to_string_lossy(),
                "deps/child",
                Some("main"),
                &ctrlgit_core::ops::NestedTrust::default(),
            )
            .expect("add submodule");
            // Recorded one commit behind what is checked out: the row has its `1↑` badge.
            git(&repo.join("deps/child"), &["checkout", "-q", &first]);
            git(&repo, &["add", "deps/child"]);
            git(&repo, &["commit", "-qm", "child at its first commit"]);
            git(&repo.join("deps/child"), &["checkout", "-q", "main"]);

            for width in [160.0, 240.0] {
                let mut d = Driver::open_with(&repo, |app| app.config.sidebar_width = width);
                d.run_until("submodule listed", |app| {
                    app.repo_state
                        .as_ref()
                        .is_some_and(|r| !r.submodules.is_empty())
                });
                d.app.sidebar_state.forge_provider = ctrlgit_core::ForgeProvider::GitHub;
                d.app.sidebar_state.pull_requests_loading = false;
                d.app.sidebar_state.pull_requests_error = None;
                d.app.sidebar_state.pull_requests_open = true;
                d.app.sidebar_state.pull_requests_filter_state = Some("open".to_string());
                d.app.sidebar_state.pull_requests_limit = Some(3);
                d.app.sidebar_state.pull_requests = (1..=10)
                    .map(|n| ctrlgit_core::PullRequestItem {
                        number: n,
                        title: format!("Pull request {n}"),
                        head_ref: format!("feature/{n}"),
                        base_ref: "main".to_string(),
                        author: "alice".to_string(),
                        state: ctrlgit_core::PullRequestState::Open,
                        url: String::new(),
                        updated_at: String::new(),
                        head_sha: String::new(),
                        is_draft: false,
                        head_repo: String::new(),
                    })
                    .collect();
                d.settle();

                let sidebar_right = d.app.config.sidebar_width;
                assert!(
                    d.texts.iter().any(|hit| hit.text.starts_with("\u{E3D4}")),
                    "expected the show-more button at width {width}: {:?}",
                    d.visible_labels()
                );
                let badges: Vec<&TextHit> = d
                    .texts
                    .iter()
                    .filter(|hit| hit.text == "1\u{2191}")
                    .collect();
                assert_eq!(
                    badges.len(),
                    1,
                    "one submodule badge at width {width}: {:?}",
                    d.visible_labels()
                );
                for hit in badges.iter().copied().chain(
                    d.texts
                        .iter()
                        .filter(|hit| hit.text.starts_with("\u{E3D4}")),
                ) {
                    assert!(
                        hit.rect.right() <= sidebar_right,
                        "`{}` ends at x={} past the sidebar edge {sidebar_right} (width {width})",
                        hit.text,
                        hit.rect.right()
                    );
                }
            }
        },
    );
}

#[test]
fn e2e_dragging_local_branch_onto_remote_branch_pushes_changes() {
    run_isolated!(
        "e2e_dragging_local_branch_onto_remote_branch_pushes_changes",
        |area| {
            let bare = area.join("origin.git");
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "DND E2E"]);
            git(&repo, &["config", "user.email", "dnd@example.invalid"]);

            fs::write(repo.join("file.txt"), "hello\n").expect("write file");
            git(&repo, &["add", "file.txt"]);
            git(&repo, &["commit", "-qm", "initial"]);

            let bare_str = bare.to_str().unwrap();
            git(&repo, &["remote", "add", "origin", bare_str]);
            git(&repo, &["push", "-u", "origin", "main"]);

            // Create a local feature branch with a new commit
            git(&repo, &["checkout", "-qb", "feat-dnd"]);
            fs::write(repo.join("feat.txt"), "feat content\n").unwrap();
            git(&repo, &["add", "feat.txt"]);
            git(&repo, &["commit", "-qm", "exclusive feat"]);
            let feat_hash = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();

            // Checkout main so feat-dnd is not active
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("file1.txt"), "wip\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("origin remotes are loaded", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remote_branches.iter().any(|rb| rb.name == "origin/main"))
            });
            d.settle();

            // Drag local feat-dnd onto remote origin/main
            d.drag_label_onto("Local branch feat-dnd", "Remote branch origin/main");
            let menu = d
                .app
                .branch_drop_menu
                .as_ref()
                .expect("drop menu opens for local onto remote");
            assert_eq!(
                (menu.source.as_str(), menu.target.as_str()),
                ("feat-dnd", "origin/main")
            );
            assert!(d.has("\u{E4C0} Push 'feat-dnd' to 'origin/main'"));
            assert!(d.has("\u{E2E2} Push 'feat-dnd' and set upstream to 'origin/main'"));
            assert!(d.has("\u{E30C} Compare 'feat-dnd' with 'origin/main'"));

            // Click push
            d.click_label("\u{E4C0} Push 'feat-dnd' to 'origin/main'");
            d.run_until("push job to complete", |app| {
                app.branch_drop_menu.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });

            // Verify origin/main has been updated to feat_hash
            let remote_main_hash = git_stdout(&bare, &["rev-parse", "main"]).trim().to_string();
            assert_eq!(
                remote_main_hash, feat_hash,
                "feat commit must be pushed to origin/main"
            );
        },
    );
}

#[test]
fn e2e_remote_branch_labels_never_vanish_in_a_narrow_graph() {
    run_isolated!(
        "e2e_remote_branch_labels_never_vanish_in_a_narrow_graph",
        |area| {
            let repo = fixture_repo(area);
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = area.join("origin.git");
            git(
                &repo,
                &["remote", "add", "origin", &remote.to_string_lossy()],
            );
            git(&repo, &["push", "-q", "-u", "origin", "main"]);
            // A second name for main's commit on the remote, tracked by no branch.
            git(
                &repo,
                &[
                    "push",
                    "-q",
                    "origin",
                    "main:refs/heads/a-rather-long-release-branch",
                ],
            );
            ctrlgit_core::ops::fetch(&repo.to_string_lossy(), true).expect("fetch remote branches");

            let mut d = Driver::open(&repo);
            d.settle();
            let labels = d.visible_labels();
            // origin/main is main's upstream on the same commit: a cloud on main's own label.
            assert!(d.has("Branch label main"), "{labels:?}");
            assert!(!d.has("Remote branch label origin/main"), "{labels:?}");
            // The other one is counted next to it instead of dropped.
            assert!(d.has("1 more labels"), "{labels:?}");
            assert!(
                !d.has("Remote branch label origin/a-rather-long-release-branch"),
                "{labels:?}"
            );
        },
    );
}

#[test]
fn e2e_solo_mode_on_a_remote_branch_shows_its_history() {
    run_isolated!(
        "e2e_solo_mode_on_a_remote_branch_shows_its_history",
        |area| {
            let repo = fixture_repo(area);
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = area.join("origin.git");
            git(
                &repo,
                &["remote", "add", "origin", &remote.to_string_lossy()],
            );
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            let feature = commit_at(&repo, "2030-01-01T10:00:00", "feature.txt");
            git(&repo, &["push", "-q", "origin", "feature"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["branch", "-q", "-D", "feature"]);
            let newer = commit_at(&repo, "2030-01-02T10:00:00", "main.txt");
            git(&repo, &["stash", "pop", "-q"]);

            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.remotes_open = true);
            d.settle();
            d.context_click_label("Remote branch origin/feature");
            d.click_label(&crate::labels::solo_in_graph("origin/feature"));
            d.run_until("solo mode on origin/feature", solo_loaded);
            d.settle();

            let rows = graph_hashes(&d.app);
            assert_eq!(rows.first(), Some(&feature), "{rows:?}");
            assert!(!rows.contains(&newer), "{rows:?}");
            assert!(
                d.has("\u{E4F6} Show All Branches"),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

#[test]
fn e2e_checking_out_a_rewritten_remote_branch_offers_reset_local_to_here() {
    run_isolated!(
        "e2e_checking_out_a_rewritten_remote_branch_offers_reset_local_to_here",
        |area| {
            let repo = fixture_repo(area);
            git(
                &repo,
                &[
                    "remote",
                    "add",
                    "origin",
                    "https://example.invalid/repo.git",
                ],
            );
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            // origin/feature was rebased or force-pushed by someone else: the local feature
            // has a commit it no longer has, and it has one the local branch doesn't.
            let rewritten = commit_at(&repo, "2030-01-01T10:00:00", "remote.txt");
            git(
                &repo,
                &["update-ref", "refs/remotes/origin/feature", &rewritten],
            );
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            commit_at(&repo, "2030-01-02T10:00:00", "local.txt");
            git(&repo, &["branch", "-q", "--set-upstream-to=origin/feature"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["stash", "pop", "-q"]);

            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.remotes_open = true);
            d.settle();
            d.context_click_label("Remote branch origin/feature");
            assert!(
                d.has("\u{E038} Reset Local 'feature' to Here…"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("\u{E182} Check Out 'feature'");
            assert!(
                matches!(
                    d.app.prompt_modal,
                    Some(PromptModal::ResetLocalToRemote {
                        ahead: 1,
                        behind: 1,
                        current: false,
                        ..
                    })
                ),
                "a plain checkout would leave feature where it is: {:?}",
                d.app.prompt_modal
            );
            assert!(d.has("Check Out Local"));

            d.click_label("Reset Local to Here");
            d.run_until("feature reset to origin/feature", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.branch.as_deref() == Some("feature")
                        && r.head.as_deref() == Some(rewritten.as_str())
                })
            });
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]).trim(), rewritten);
            assert!(
                !git_stdout(&repo, &["status", "--porcelain"])
                    .trim()
                    .is_empty(),
                "the uncommitted changes are kept"
            );
        },
    );
}

/// A local branch `origin/feature` beside the remote branch `origin/feature` (`git branch
/// origin/feature`): git takes the local one for `origin/feature` ("refname 'origin/feature' is
/// ambiguous"). What the user picks on the remote branch acts on the remote branch: its menu
/// merges it, a double click checks out `feature` from it, the palette and the drop menu name it
/// in full. Before, the merge said "Already up to date" and the checkout switched to the local
/// branch `origin/feature`.
#[test]
fn e2e_a_remote_branch_beside_a_local_branch_of_its_name_is_the_one_acted_on() {
    run_isolated!(
        "e2e_a_remote_branch_beside_a_local_branch_of_its_name_is_the_one_acted_on",
        |area| {
            let repo = fixture_repo(area);
            git(
                &repo,
                &[
                    "remote",
                    "add",
                    "origin",
                    "https://example.invalid/repo.git",
                ],
            );
            let main = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            let remote = commit_at(&repo, "2030-01-01T10:00:00", "remote.txt");
            git(
                &repo,
                &["update-ref", "refs/remotes/origin/feature", &remote],
            );
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["branch", "-q", "-D", "feature"]);
            git(&repo, &["branch", "origin/feature", "main"]);
            git(&repo, &["stash", "pop", "-q"]);

            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.remotes_open = true);
            d.settle();
            let picked: Vec<(String, String)> = d
                .app
                .branch_pick_items(true, true)
                .into_iter()
                .filter(|item| item.label == "origin/feature")
                .map(|item| (item.detail, item.value))
                .collect();
            assert_eq!(
                picked,
                [
                    ("local".to_string(), "origin/feature".to_string()),
                    (
                        "remote".to_string(),
                        "refs/remotes/origin/feature".to_string()
                    ),
                ]
            );

            d.context_click_label("Remote branch origin/feature");
            d.click_label("\u{E280} Merge 'origin/feature' into 'main'");
            d.run_until("main to take the remote branch", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.head.as_deref() == Some(remote.as_str()))
            });
            assert_eq!(head_hash(&repo), remote, "{}", status_text(&d.app));

            git(&repo, &["reset", "-q", "--keep", &main]);
            d.app.refresh_state();
            d.run_until("main back", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.head.as_deref() == Some(main.as_str()))
            });
            d.drag_label_onto(
                "Remote branch origin/feature",
                "Local branch origin/feature",
            );
            let menu = d.app.branch_drop_menu.take().expect("the drop menu");
            assert!(
                menu.actions.contains(&DropAction::FastForward {
                    branch: "origin/feature".to_string(),
                    to: "refs/remotes/origin/feature".to_string(),
                }),
                "{:?}",
                menu.actions
            );
            d.settle();

            d.double_click(
                d.target("Remote branch origin/feature")
                    .expect("the remote branch's row"),
            );
            d.run_until("feature checked out from the remote branch", |app| {
                app.local_jobs_pending == 0 && current_branch_is("feature")(app)
            });
            assert_eq!(head_hash(&repo), remote);
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "refs/heads/origin/feature"]).trim(),
                main
            );

            // The commit's own menu in the graph checks it out the same way.
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["branch", "-q", "-D", "feature"]);
            d.app.refresh_state();
            d.run_until("main without feature", |app| {
                current_branch_is("main")(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| !r.branches.iter().any(|b| b.name == "feature"))
            });
            d.settle();
            let row = d
                .commit_row(&remote[..7], "remote.txt work")
                .expect("the remote branch's commit in the graph");
            d.click_with(row, PointerButton::Secondary);
            d.click_label("\u{E182} Check Out 'origin/feature' as 'feature'");
            d.run_until("feature checked out from the commit's menu", |app| {
                app.local_jobs_pending == 0 && current_branch_is("feature")(app)
            });
            assert_eq!(head_hash(&repo), remote);
        },
    );
}

#[test]
fn e2e_fetch_button_arrow_chooses_the_default_operation() {
    run_isolated!(
        "e2e_fetch_button_arrow_chooses_the_default_operation",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert!(d.has("Fetch"));

            d.click_label("Fetch options");
            for option in [
                "Fetch All",
                "Pull (as set in Settings)",
                "Pull (fast-forward only)",
                "Pull (rebase)",
            ] {
                assert!(
                    d.has(&format!("○  {option}")) || d.has(&format!("◉  {option}")),
                    "{option}"
                );
            }
            d.click_label("○  Pull (fast-forward only)");
            assert_eq!(d.app.config.toolbar_fetch_action, "pullFfOnly");
            assert!(d.has("Pull") && !d.has("Fetch"), "the button now pulls");

            // The fixture has no remote, so the pull fails, but it is the chosen variant that ran.
            d.click_label("Pull");
            d.run_until("the pull to finish", |app| {
                !app.git_action_running() && !app.is_refreshing
            });
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|m| m.0.clone())
                .unwrap_or_default();
            assert!(status.contains("Pull (fast-forward only)"), "{status}");
        },
    );
}

#[test]
fn e2e_remote_management_in_sidebar_and_modals() {
    run_isolated!("e2e_remote_management_in_sidebar_and_modals", |area| {
        let repo = area.join("repo");
        let bare = area.join("bare_origin");
        fs::create_dir_all(&repo).expect("create repo");
        fs::create_dir_all(&bare).expect("create bare");

        git(&bare, &["init", "--bare", "-q", "-b", "main"]);
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        fs::write(repo.join("file.txt"), "hello\n").expect("write file");
        git(&repo, &["add", "file.txt"]);
        git(&repo, &["commit", "-qm", "initial"]);

        let bare_str = bare.to_str().unwrap();
        git(&repo, &["remote", "add", "origin", bare_str]);
        git(&repo, &["push", "-u", "origin", "main"]);

        // Leave a working tree change so Driver::open finishes its initial check
        fs::write(
            repo.join("file.txt"),
            "hello modified
",
        )
        .expect("write uncommitted");

        let mut d = Driver::open(&repo);
        d.run_until("origin remote is loaded", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.remotes.contains(&"origin".to_string()))
        });
        d.settle();

        // 1. Check sidebar has REMOTE section and origin
        assert!(d.has("REMOTE"), "expected REMOTE section header");
        assert!(d.has("origin"), "expected origin remote row");

        // 2. Open Rename Remote modal from context menu
        d.context_click_label("origin");
        d.settle();
        assert!(
            d.has("Rename Remote..."),
            "expected Rename Remote menu item"
        );
        d.click_label("Rename Remote...");
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(crate::app::PromptModal::RenameRemote { .. })
        ));

        // Type new name \x27upstream\x27 and press Enter
        d.type_text("upstream");
        d.key(Key::Enter, Modifiers::NONE);
        d.run_until("remote renamed to upstream", |app| {
            app.repo_state.as_ref().is_some_and(|r| {
                r.remotes.contains(&"upstream".to_string())
                    && !r.remotes.contains(&"origin".to_string())
            })
        });
        d.settle();
        assert!(d.has("upstream"));

        // 3. Open Add Remote modal from Command Palette
        d.key(
            Key::P,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        );
        d.settle();
        d.type_text("add remote");
        d.settle();
        d.key(Key::Enter, Modifiers::NONE);
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(crate::app::PromptModal::AddRemote { .. })
        ));

        // Cancel Add Remote
        d.click_label("Cancel");
        d.settle();
        assert!(d.app.prompt_modal.is_none());

        // 4. Test Edit Remote URL modal
        d.context_click_label("upstream");
        d.settle();
        assert!(d.has("Edit Remote URL..."));
        d.click_label("Edit Remote URL...");
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(crate::app::PromptModal::EditRemoteUrl { .. })
        ));
        d.click_label("Cancel");
        d.settle();

        // 5. Test Remove Remote modal
        d.context_click_label("upstream");
        d.settle();
        assert!(d.has("Remove Remote..."));
        d.click_label("Remove Remote...");
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(crate::app::PromptModal::RemoveRemoteConfirm { .. })
        ));

        // Click Remove button
        d.click_label("Remove \x27upstream\x27");
        d.run_until("upstream remote removed", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.remotes.is_empty())
        });
        d.settle();
        assert!(!d.has("upstream"));
    });
}

#[test]
fn e2e_forge_pull_requests_listing_and_checkout() {
    run_isolated!("e2e_forge_pull_requests_listing_and_checkout", |area| {
        let repo = area.join("repo");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-b", "main"]);
        git(&repo, &["config", "user.name", "Tester"]);
        git(&repo, &["config", "user.email", "test@example.com"]);

        fs::write(repo.join("file1.txt"), "hello world\n").unwrap();
        git(&repo, &["add", "file1.txt"]);
        git(&repo, &["commit", "-qm", "initial commit"]);

        fs::write(repo.join("uncommitted.txt"), "work in progress\n").unwrap();

        let mut d = Driver::open(&repo);
        d.settle();

        // Populate mock pull requests and forge provider
        d.app.sidebar_state.forge_provider = ctrlgit_core::ForgeProvider::GitHub;
        d.app.sidebar_state.pull_requests_loading = false;
        d.app.sidebar_state.pull_requests_error = None;
        d.app.sidebar_state.pull_requests = vec![
            ctrlgit_core::PullRequestItem {
                number: 42,
                title: "Add awesome feature".to_string(),
                head_ref: "feature/awesome".to_string(),
                base_ref: "main".to_string(),
                author: "alice".to_string(),
                state: ctrlgit_core::PullRequestState::Open,
                url: "https://github.com/example/repo/pull/42".to_string(),
                updated_at: "2 hours ago".to_string(),
                head_sha: String::new(),
                is_draft: false,
                head_repo: String::new(),
            },
            ctrlgit_core::PullRequestItem {
                number: 101,
                title: "Fix nasty bug".to_string(),
                head_ref: "fix/bug-101".to_string(),
                base_ref: "main".to_string(),
                author: "bob".to_string(),
                state: ctrlgit_core::PullRequestState::Merged,
                url: "https://github.com/example/repo/pull/101".to_string(),
                updated_at: "yesterday".to_string(),
                head_sha: String::new(),
                is_draft: false,
                head_repo: String::new(),
            },
        ];

        // 1. Sidebar section rendering (default filter is 'open', so only #42 is visible initially)
        d.app.sidebar_state.pull_requests_open = true;
        d.settle();
        assert!(
            d.has("PULL REQUESTS"),
            "expected PULL REQUESTS sidebar section header"
        );
        assert!(
            d.has("#42: Add awesome feature"),
            "expected PR #42 in sidebar"
        );

        // Switch to 'all' state filter: both #42 and merged #101 become visible
        d.app.sidebar_state.pull_requests_filter_state = Some("all".to_string());
        d.settle();
        assert!(
            d.has("#42: Add awesome feature"),
            "expected PR #42 in sidebar"
        );
        assert!(d.has("#101: Fix nasty bug"), "expected PR #101 in sidebar");

        // 2. Open Pull Requests modal via command palette
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::CheckoutPullRequest,
        );
        d.settle();
        assert!(
            d.has("GitHub Pull Requests"),
            "expected GitHub Pull Requests modal title"
        );
        assert!(d.has("#42"), "expected #42 badge in modal");
        assert!(d.has("Add awesome feature"), "expected PR title in modal");
        assert!(d.has("by alice"), "expected author alice in modal");
        assert!(
            d.has("feature/awesome -> main"),
            "expected ref flow in modal"
        );

        // 3. Test filtering inside modal
        if let Some(crate::app::PromptModal::PullRequests { ref mut filter, .. }) =
            d.app.prompt_modal
        {
            *filter = "awesome".to_string();
        }
        d.settle();
        assert!(
            d.has("Add awesome feature"),
            "matching PR should remain visible"
        );
        assert!(
            !d.has("Fix nasty bug"),
            "non-matching PR should be filtered out"
        );

        // 4. Test state filter chips
        if let Some(crate::app::PromptModal::PullRequests {
            ref mut filter,
            ref mut state_filter,
            ..
        }) = d.app.prompt_modal
        {
            filter.clear();
            *state_filter = "MERGED".to_string();
        }
        d.settle();
        assert!(d.has("Fix nasty bug"), "merged PR should be visible");
        assert!(
            !d.has("Add awesome feature"),
            "open PR should be hidden under MERGED filter"
        );

        // 5. Click Close button
        d.click_label("Close");
        d.settle();
        assert!(d.app.prompt_modal.is_none(), "modal should be closed");
    });
}

/// A Bitbucket Data Center REST API on 127.0.0.1 that lists one pull request to a request
/// signed with `token`, and answers 401 to any other. Returns its address.
fn bitbucket_server_answering(token: &'static str) -> String {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().expect("stream"));
            let mut signed = false;
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                signed |= line
                    .trim()
                    .eq_ignore_ascii_case(&format!("authorization: bearer {token}"));
                line.clear();
            }
            let (status, body) = if signed {
                (
                    "200 OK",
                    r#"{"values":[{"id":12,"title":"Fix the build","state":"OPEN",
                        "author":{"user":{"name":"ada","displayName":"Ada L"}},
                        "fromRef":{"displayId":"fix","latestCommit":"0123456789012345678901234567890123456789"},
                        "toRef":{"displayId":"main"},"updatedDate":1794700000000}],"isLastPage":true}"#,
                )
            } else {
                (
                    "401 Unauthorized",
                    r#"{"errors":[{"message":"Authentication failed. Please check your credentials and try again."}]}"#,
                )
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    base
}

/// A remote whose host names no service is on Bitbucket Data Center once an account for that
/// server is in Settings: its pull requests are listed from the server with the account's
/// token, in the sidebar and in the dialog. Without the token, what is missing is said above
/// them with the button that opens the accounts.
#[test]
fn e2e_bitbucket_pull_requests_come_from_the_server_of_an_account() {
    run_isolated!(
        "e2e_bitbucket_pull_requests_come_from_the_server_of_an_account",
        |area| {
            let server = bitbucket_server_answering("dc-token");
            let repo = fixture_repo(area);
            // SSH on a port that says nothing: only the account can tell the service.
            git(
                &repo,
                &[
                    "remote",
                    "add",
                    "origin",
                    "ssh://git@127.0.0.1:2222/PROJ/app.git",
                ],
            );
            let mut d = Driver::open(&repo);
            d.settle();
            assert_eq!(
                d.app.sidebar_state.forge_provider,
                ctrlgit_core::ForgeProvider::None
            );
            assert!(!d.has("PULL REQUESTS"));

            // The account of the server, as Settings saves it.
            d.app
                .config
                .integrations
                .custom_hosts
                .push(ctrlgit_core::config::ForgeAccountConfig {
                    host: server.clone(),
                    username: "ada".to_string(),
                    token: "dc-token".to_string(),
                    kind: Some(ctrlgit_core::hosting::HostingKind::BitbucketDataCenter),
                    ..Default::default()
                });
            ctrlgit_core::config::save_config(&mut d.app.config).unwrap();
            d.app.sidebar_state.pull_requests_open = true;
            d.app.sidebar_state.pull_requests_filter_state = Some("all".to_string());
            d.app.refresh_state();
            d.run_until("the pull requests of the server", |app| {
                !app.sidebar_state.pull_requests.is_empty()
                    || app.sidebar_state.pull_requests_error.is_some()
            });
            assert_eq!(d.app.sidebar_state.pull_requests_error, None);
            assert_eq!(
                d.app.sidebar_state.forge_provider,
                ctrlgit_core::ForgeProvider::BitbucketDataCenter
            );
            d.settle();
            assert!(d.has("PULL REQUESTS"), "{:?}", d.visible_labels());
            assert!(d.has("#12: Fix the build"), "{:?}", d.visible_labels());
            assert!(!d.has("Add Account…"), "an account answers for the server");

            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CheckoutPullRequest,
            );
            d.settle();
            assert!(d.has("Bitbucket Data Center Pull Requests"));
            assert!(d.has("by Ada L"), "{:?}", d.visible_labels());
            assert!(d.has("fix -> main"), "{:?}", d.visible_labels());
            d.click_label("Close");
            d.settle();

            // Without an account, a Data Center clone URL (`/scm/`) still says the service; what
            // is missing is said above the list, with the way to add it.
            d.app.config.integrations.custom_hosts.clear();
            ctrlgit_core::config::save_config(&mut d.app.config).unwrap();
            let scm_url = format!("{server}/scm/PROJ/app.git");
            git(&repo, &["remote", "set-url", "origin", &scm_url]);
            d.app.refresh_state();
            d.run_until("the new remote URL to be read", |app| {
                !app.sidebar_state.pull_requests_loading
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.remote_details
                            .iter()
                            .any(|x| x.fetch_url.as_deref() == Some(scm_url.as_str()))
                    })
            });
            d.app.sidebar_state.pull_requests.clear();
            d.app.load_pull_requests_async();
            d.run_until("the server to refuse the request", |app| {
                !app.sidebar_state.pull_requests_loading
                    && app.sidebar_state.pull_requests_error.is_some()
            });
            assert_eq!(
                d.app.sidebar_state.forge_provider,
                ctrlgit_core::ForgeProvider::BitbucketDataCenter
            );
            let error = d.app.sidebar_state.pull_requests_error.clone().unwrap();
            assert!(error.contains("Add an account for 127.0.0.1"), "{error}");
            let note = d.app.sidebar_state.pull_requests_account_note.clone();
            assert!(
                note.as_deref()
                    .is_some_and(|n| n.starts_with("No account for 127.0.0.1 in Settings")),
                "{note:?}"
            );
            d.settle();
            assert!(d.has(&note.unwrap()), "{:?}", d.visible_labels());
            d.click_label("Add Account…");
            d.settle();
            assert_eq!(
                d.app.settings_state.active_category,
                crate::settings::SettingsCategory::Integrations
            );
        }
    );
}

#[test]
fn e2e_settings_cloud_and_forge_integrations() {
    run_isolated!("e2e_settings_cloud_and_forge_integrations", |area| {
        let repo = fixture_repo(area);
        let keychain = FakeKeychain::default();
        ctrlgit_core::secrets::use_keychain(Box::new(keychain.clone()));

        // A config.json of an older version, with its token and key in plain text: they move
        // to the keychain and leave the file.
        let config_path = ctrlgit_core::config::get_config_path();
        fs::create_dir_all(config_path.parent().unwrap()).unwrap();
        fs::write(
            &config_path,
            r#"{
                "ctrlgit.configVersion": 3,
                "ctrlgit.ai": { "provider": "OpenAi", "model": "gpt-4o", "endpoint": "https://api.openai.com/v1",
                    "api_key": "sk-old-plain", "prompt_style": "Standard", "max_tokens": 300, "temperature": 0.2 },
                "ctrlgit.integrations": { "github": { "host": "github.com", "token": "gh-old-plain" } }
            }"#,
        )
        .unwrap();
        let migrated = ctrlgit_core::config::load_config();
        ctrlgit_core::secrets::flush(Duration::from_secs(10));
        assert_eq!(
            keychain.get("forge:github.com").as_deref(),
            Some("gh-old-plain")
        );
        assert_eq!(keychain.get("ai:openai").as_deref(), Some("sk-old-plain"));
        let file = config_file();
        assert!(
            !file.contains("gh-old-plain") && !file.contains("sk-old-plain"),
            "{file}"
        );
        assert_eq!(migrated.integrations.github.token, "gh-old-plain");
        assert_eq!(migrated.ai.effective_api_key(), "sk-old-plain");

        let mut d = Driver::open_with_config(&repo, migrated);

        // Open settings modal and navigate to Cloud & Forge Integrations
        d.app.active_tab = AppTab::Settings;
        d.app.settings_state.active_category = crate::settings::SettingsCategory::Integrations;
        d.settle();
        // Whether Git Credential Manager is installed is asked on a thread, and where it is not
        // (Linux without it) its answer adds a line above the protocol buttons: a late answer
        // would move them between finding one and clicking it.
        d.run_until("the Git Credential Manager check", |app| {
            app.settings_state.gcm.installed.is_some()
        });
        d.settle();

        assert!(d.has("Cloud & Forge Accounts"), "{:?}", d.visible_labels());
        assert!(d.has("GitHub"), "{:?}", d.visible_labels());
        assert!(d.has("GitLab"), "{:?}", d.visible_labels());
        assert!(d.has("Azure DevOps"), "{:?}", d.visible_labels());
        assert!(d.has("Self-hosted servers"), "{:?}", d.visible_labels());

        // Default tab is GitHub, with the token read back from the keychain.
        assert_eq!(
            d.app.settings_state.forge_active_tab,
            crate::settings::ForgeTab::GitHub
        );
        assert!(d.has("GitHub Account & Token"), "{:?}", d.visible_labels());
        assert!(d.has("\u{E182} Configured"), "{:?}", d.visible_labels());
        assert!(
            d.has("Saved in the system keychain (Secret Service, Keychain or Credential Manager), never in config.json"),
            "{:?}",
            d.visible_labels()
        );

        // GitLab has no token: nothing is *Saved*, only said where one will be (0.34 plan,
        // phase 8).
        let saved = "Saved in the system keychain";
        let will_be = "What you type here is saved in the system keychain (Secret Service, Keychain or Credential Manager), never in config.json";
        assert!(!d.has(will_be));
        d.click_label("GitLab");
        d.settle();
        assert!(d.has("No token set"), "{:?}", d.visible_labels());
        assert!(d.has(will_be), "{:?}", d.visible_labels());
        assert!(!d.has_text_starting_with(saved), "{:?}", d.visible_labels());
        d.click_label("Self-hosted servers");
        d.settle();
        assert!(d.has(will_be), "{:?}", d.visible_labels());
        assert!(!d.has_text_starting_with(saved), "{:?}", d.visible_labels());

        // Switch to Azure DevOps tab
        d.click_label("Azure DevOps");
        d.settle();
        assert_eq!(
            d.app.settings_state.forge_active_tab,
            crate::settings::ForgeTab::AzureDevOps
        );
        assert!(
            d.has("Azure DevOps Account & Token"),
            "{:?}",
            d.visible_labels()
        );

        // Configure Azure DevOps token and preferred protocol
        d.app.config.integrations.azure_devops.token = "az-sample-pat-secret-123".to_string();
        d.app.config.integrations.azure_devops.username = "corp-org".to_string();
        d.click_label("SSH (with keys)");
        d.settle();

        assert_eq!(
            d.app.config.integrations.azure_devops.preferred_protocol,
            "ssh"
        );
        assert_eq!(
            d.app.config.integrations.azure_devops.token,
            "az-sample-pat-secret-123"
        );
        assert_eq!(
            d.app.config.integrations.token_for_host("dev.azure.com"),
            Some("az-sample-pat-secret-123".to_string())
        );

        // Switch to GitLab tab
        d.click_label("GitLab");
        d.settle();
        assert_eq!(
            d.app.settings_state.forge_active_tab,
            crate::settings::ForgeTab::GitLab
        );
        assert!(d.has("GitLab Account & Token"), "{:?}", d.visible_labels());

        // Bitbucket Cloud has an account of its own, with the email its API tokens go with.
        d.click_label("Bitbucket");
        d.settle();
        assert!(
            d.has("Bitbucket Account & Token"),
            "{:?}",
            d.visible_labels()
        );
        assert!(d.has("Atlassian Account Email"), "{:?}", d.visible_labels());

        // Switch to the self-hosted servers
        d.click_label("Self-hosted servers");
        d.settle();
        assert_eq!(
            d.app.settings_state.forge_active_tab,
            crate::settings::ForgeTab::Custom
        );
        assert!(d.has("Self-hosted Servers"), "{:?}", d.visible_labels());

        // Add an Azure DevOps Server: it starts in the usual collection.
        d.click_label("Azure DevOps Server");
        d.app.settings_state.custom_host_input = "git.mycompany.internal".to_string();
        d.app.settings_state.custom_token_input = "custom-company-pat".to_string();
        d.click_label("\u{E3D4} Add Server");
        d.settle();

        assert_eq!(d.app.config.integrations.custom_hosts.len(), 1);
        let server = &d.app.config.integrations.custom_hosts[0];
        assert_eq!(server.host, "git.mycompany.internal");
        assert_eq!(
            server.kind,
            Some(ctrlgit_core::hosting::HostingKind::AzureDevOpsServer)
        );
        assert_eq!(server.collection, "DefaultCollection");
        assert!(d.has("Project Collection"), "{:?}", d.visible_labels());
        assert!(d.has("REST API Version"), "{:?}", d.visible_labels());
        assert_eq!(
            d.app
                .config
                .integrations
                .token_for_host("git.mycompany.internal"),
            Some("custom-company-pat".to_string())
        );

        // Saved in the keychain under each exact server, never in config.json.
        ctrlgit_core::secrets::flush(Duration::from_secs(10));
        assert_eq!(
            keychain.get("forge:dev.azure.com").as_deref(),
            Some("az-sample-pat-secret-123")
        );
        assert_eq!(
            keychain.get("forge:git.mycompany.internal").as_deref(),
            Some("custom-company-pat")
        );
        let file = config_file();
        assert!(file.contains("git.mycompany.internal"), "{file}");
        for secret in [
            "az-sample-pat-secret-123",
            "custom-company-pat",
            "gh-old-plain",
            "sk-old-plain",
            "\"token\"",
        ] {
            assert!(
                !file.contains(secret),
                "{secret} written to config.json:\n{file}"
            );
        }

        // The forge requests read the token for the server they call, and only for it.
        assert_eq!(
            ctrlgit_core::forge::get_saved_forge_token(
                ctrlgit_core::ForgeProvider::GitHub,
                "git.mycompany.internal:443"
            ),
            Some("custom-company-pat".to_string())
        );
        assert_eq!(
            ctrlgit_core::config::load_config()
                .integrations
                .token_for_host("git.mycompany.internal.attacker.net"),
            None
        );

        // Clearing a token removes it from the keychain.
        d.click_label("Azure DevOps");
        d.settle();
        d.click_label("\u{E4A6} Clear Token…");
        d.settle();
        // Asked first (interface review 0.33, B4).
        d.click_label("Clear Token");
        d.settle();
        ctrlgit_core::secrets::flush(Duration::from_secs(10));
        assert_eq!(keychain.get("forge:dev.azure.com"), None);
    });
}

/// Review 2026-11-18, phase 10: a system keychain that does not answer is given up on after
/// 5 s (`credential_cache::BoundedKeychain`), and the window says so once in the status bar and
/// in Settings, where the tokens typed now are kept for the session only.
#[test]
fn e2e_a_keychain_that_does_not_answer_is_said_once_and_in_settings() {
    run_isolated!(
        "e2e_a_keychain_that_does_not_answer_is_said_once_and_in_settings",
        |area| {
            let repo = fixture_repo(area);
            ctrlgit_core::secrets::use_keychain(Box::new(FakeKeychain::default()));
            let mut d = Driver::open(&repo);
            d.settle();
            let said = |d: &Driver| {
                d.app
                    .status_message
                    .as_ref()
                    .is_some_and(|(message, _)| message == crate::app::KEYCHAIN_GIVEN_UP)
            };
            assert!(!said(&d));

            // Given up on while the repository is refreshed (at startup, the first refresh):
            // said once the refresh lands, and not replaced by "Repository refreshed" then.
            d.app.refresh_state();
            assert!(d.app.is_refreshing);
            ctrlgit_core::credential_cache::give_up_system_keychain_for_tests();
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle();
            assert!(said(&d), "{:?}", d.app.status_message);
            // Once: not said again on the next frames.
            d.app.status_message = None;
            d.settle();
            assert_eq!(d.app.status_message, None);

            d.app.active_tab = AppTab::Settings;
            d.app.settings_state.active_category = crate::settings::SettingsCategory::Integrations;
            d.settle();
            assert!(
                d.has(
                    "The system keychain can't be used (the keychain did not answer): kept in memory for this session only"
                ),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

#[test]
fn e2e_settings_say_when_the_keychain_cannot_keep_a_token() {
    run_isolated!(
        "e2e_settings_say_when_the_keychain_cannot_keep_a_token",
        |area| {
            let repo = fixture_repo(area);
            ctrlgit_core::secrets::use_keychain(Box::new(FakeKeychain {
                broken: true,
                ..FakeKeychain::default()
            }));
            let mut d = Driver::open(&repo);
            d.app.active_tab = AppTab::Settings;
            d.app.settings_state.active_category = crate::settings::SettingsCategory::Integrations;
            // The keychain is read off the window's thread: under load the first frames still
            // say "Reading the system keychain…" (the full suite failed on it, 24/11/2026).
            d.run_until("the keychain to be read", |_| {
                ctrlgit_core::secrets::status() != ctrlgit_core::secrets::SecretsStatus::Loading
            });
            // Whether Git Credential Manager is installed is asked on a thread (a git process),
            // and where it is not its answer adds a line above the protocol buttons. Under load
            // it came during the click below: the buttons moved 23 points down between finding
            // "SSH (with keys)" and pressing it, the click missed, nothing was saved, and the
            // wait for the token timed out (66 runs in 300 with the CPU busy, 05/12/2026).
            d.run_until("the Git Credential Manager check", |app| {
                app.settings_state.gcm.installed.is_some()
            });
            d.settle();
            assert!(
                d.has("The system keychain can't be used (locked): kept in memory for this session only"),
                "{:?}",
                d.visible_labels()
            );

            // Kept for the session: the forge requests still get it, the file still doesn't.
            d.app.config.integrations.github.token = "gh-session-only".to_string();
            d.click_label("SSH (with keys)");
            assert_eq!(d.app.config.integrations.github.preferred_protocol, "ssh");
            // Saved in the click's frame, on the window's thread (Settings saves what changed
            // at once), so there is nothing to wait for.
            assert_eq!(
                ctrlgit_core::forge::get_saved_forge_token(
                    ctrlgit_core::ForgeProvider::GitHub,
                    "github.com",
                )
                .as_deref(),
                Some("gh-session-only")
            );
            assert!(!config_file().contains("gh-session-only"));
        },
    );
}

/// A web server on 127.0.0.1 answering every request with `body` (status 200): the service's
/// REST API for the sign-in's "who am I". Returns its address.
fn api_answering(body: &'static str) -> String {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().expect("stream"));
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                line.clear();
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    base
}

/// A stand-in for Git Credential Manager in `dir`: the credential helper git runs writes each
/// action to `calls` and answers `get` with a token; a file `slow` makes it wait as a sign-in in
/// the browser would. With `installed` false, git does not find GCM.
pub(super) fn fake_gcm(
    dir: &Path,
    api: &str,
    installed: bool,
) -> ctrlgit_core::hosting::gcm::Helper {
    fs::create_dir_all(dir).unwrap();
    let dir_text = dir.to_string_lossy().replace('\\', "/");
    let script = [
        "#!/bin/sh".to_string(),
        format!("dir='{dir_text}'"),
        r#"echo "$1" >> "$dir/calls""#.to_string(),
        r#"cat > /dev/null"#.to_string(),
        r#"if [ "$1" != get ]; then exit 0; fi"#.to_string(),
        r#"i=0; while [ -f "$dir/slow" ] && [ $i -lt 60 ]; do sleep 1; i=$((i+1)); done"#
            .to_string(),
        r#"printf 'username=octo\npassword=gho_gcm-secret-token\n'"#.to_string(),
    ]
    .join("\n");
    fs::write(dir.join("helper.sh"), script + "\n").unwrap();
    let version_args = if installed {
        vec!["--version".to_string()]
    } else {
        vec![
            "credential-ctrlgit-test-missing".to_string(),
            "--version".to_string(),
        ]
    };
    ctrlgit_core::hosting::gcm::Helper {
        helper: format!("!sh '{dir_text}/helper.sh'"),
        version_args,
        api_base: Some(api.to_string()),
    }
}

#[test]
fn e2e_cloud_accounts_sign_in_with_git_credential_manager() {
    run_isolated!(
        "e2e_cloud_accounts_sign_in_with_git_credential_manager",
        |area| {
            use ctrlgit_core::config::AccountAuth;
            use ctrlgit_core::hosting::gcm;
            const SIGN_IN: &str = "Sign in with browser (Git Credential Manager)";
            let repo = fixture_repo(area);
            let keychain = FakeKeychain::default();
            ctrlgit_core::secrets::use_keychain(Box::new(keychain.clone()));
            let api = api_answering(r#"{"login":"octocat","name":null,"id":1}"#);
            let gcm_dir = area.join("gcm");
            let calls = || fs::read_to_string(gcm_dir.join("calls")).unwrap_or_default();

            // Without Git Credential Manager the page says so, and the token stays the way in.
            gcm::shared().use_helper(fake_gcm(&gcm_dir, &api, false));
            let mut d = Driver::open(&repo);
            d.app.active_tab = AppTab::Settings;
            d.app.settings_state.active_category = crate::settings::SettingsCategory::Integrations;
            d.run_until("the check for Git Credential Manager", |app| {
                app.settings_state.gcm.installed.is_some()
            });
            d.settle();
            assert!(
                d.has_text_starting_with("Git Credential Manager is not installed."),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("Personal Access Token (PAT)"));
            d.click_label(SIGN_IN);
            d.settle();
            assert!(d.app.settings_state.gcm.sign_in.is_none(), "disabled");
            assert_eq!(calls(), "");

            // Installed: the sign-in asks GCM, checks the token and tells GCM it worked.
            gcm::shared().use_helper(fake_gcm(&gcm_dir, &api, true));
            d.click_label("Check Again");
            d.run_until("the check for Git Credential Manager", |app| {
                matches!(app.settings_state.gcm.installed, Some(Ok(_)))
            });
            d.settle();
            d.click_label(SIGN_IN);
            d.run_until("the sign-in", |app| {
                app.settings_state.gcm.sign_in.is_none() && app.settings_state.gcm.answer.is_some()
            });
            d.settle();
            assert_eq!(
                d.app.config.integrations.github.auth,
                AccountAuth::CredentialManager
            );
            for shown in [
                "Connected to GitHub.com as @octocat",
                "Signed in with Git Credential Manager",
                "\u{E182} Git Credential Manager",
                "Use a token instead",
            ] {
                assert!(d.has(shown), "{shown}: {:?}", d.visible_labels());
            }
            assert!(!d.has("Personal Access Token (PAT)"));
            assert_eq!(calls(), "get\nstore\n");
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:#?}");

            // The token stays in memory: not on the page, in the keychain or in config.json.
            ctrlgit_core::secrets::flush(Duration::from_secs(10));
            assert!(!d.has_text_starting_with("gho_"));
            assert_eq!(keychain.get("forge:github.com"), None);
            let file = config_file();
            assert!(file.contains("\"credentialManager\""), "{file}");
            assert!(!file.contains("gcm-secret-token"), "{file}");
            // The pull requests of a github.com repository get it, without asking GCM again.
            assert_eq!(
                ctrlgit_core::forge::get_saved_forge_token(
                    ctrlgit_core::ForgeProvider::GitHub,
                    "github.com"
                )
                .as_deref(),
                Some("gho_gcm-secret-token")
            );
            assert_eq!(calls(), "get\nstore\n");

            // Back to a token.
            d.click_label("Use a token instead");
            d.settle();
            assert_eq!(d.app.config.integrations.github.auth, AccountAuth::Token);
            assert!(d.has("Personal Access Token (PAT)"));
            assert!(!d.has("Signed in with Git Credential Manager"));

            // A sign-in waiting for the browser can be cancelled; the account keeps its token.
            fs::write(gcm_dir.join("slow"), "").unwrap();
            d.click_label(SIGN_IN);
            d.settle();
            assert!(
                d.has_text_starting_with("Waiting for the browser…"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Cancel");
            d.run_until("the cancelled sign-in", |app| {
                app.settings_state.gcm.sign_in.is_none()
            });
            d.settle();
            assert!(d.has("Sign-in cancelled"), "{:?}", d.visible_labels());
            assert_eq!(d.app.config.integrations.github.auth, AccountAuth::Token);
            let _ = fs::remove_file(gcm_dir.join("slow"));

            // GitLab.com: GCM's tokens can't read its API, so no button but the reason.
            d.click_label("GitLab");
            d.settle();
            assert!(!d.has(SIGN_IN));
            assert!(
                d.has_text_starting_with("Git Credential Manager's GitLab tokens"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// The check for Git Credential Manager that *Cloud & Forge Integrations* runs fails when GCM is
/// not installed: that is its answer, not an error, so the console's button is not flagged
/// (review 2026-11-18, outside its scope).
#[test]
fn e2e_the_check_for_git_credential_manager_is_no_error_in_the_console() {
    run_isolated!(
        "e2e_the_check_for_git_credential_manager_is_no_error_in_the_console",
        |area| {
            use ctrlgit_core::hosting::gcm;
            let repo = fixture_repo(area);
            let api = api_answering(r#"{"login":"octocat","name":null,"id":1}"#);
            gcm::shared().use_helper(fake_gcm(&area.join("gcm"), &api, false));
            let mut d = Driver::open(&repo);
            d.settle();
            ctrlgit_core::clear_git_command_log();
            d.app.active_tab = AppTab::Settings;
            d.app.settings_state.active_category = crate::settings::SettingsCategory::Integrations;
            d.run_until("the check for Git Credential Manager", |app| {
                app.settings_state.gcm.installed.is_some()
            });
            d.settle();
            assert!(d.has_text_starting_with("Git Credential Manager is not installed."));
            let check = ctrlgit_core::get_git_command_log()
                .into_iter()
                .find(|entry| {
                    entry
                        .command
                        .contains("credential-ctrlgit-test-missing --version")
                })
                .expect("the check is in the console");
            assert!(!check.needs_attention(), "{check:?}");
            let (_, attention) = ctrlgit_core::get_git_command_log_summary();
            assert_eq!(attention, 0, "{:?}", ctrlgit_core::get_git_command_log());
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.starts_with("Git Console (") && !label.contains('\u{E4E0}')),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

#[test]
fn e2e_a_renamed_remote_keeps_its_hidden_branches_hidden() {
    run_isolated!(
        "e2e_a_renamed_remote_keeps_its_hidden_branches_hidden",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.muted_branches = ["origin/topic", "origin/fix/a", "main"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            d.app.after_local_job(JobFollowUp::RenameRemote {
                old: "origin".to_string(),
                new: "upstream".to_string(),
            });
            let expected: HashSet<String> = ["upstream/topic", "upstream/fix/a", "main"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            assert_eq!(d.app.muted_branches, expected);
            assert_eq!(d.app.sidebar_state.muted_branches, expected);
        },
    );
}

/// The graph's *Delete remote branch* asks the question the sidebar asks, which names the remote
/// the branch goes from: it said "origin" for every remote (interface review of 0.33, X1).
#[test]
fn branch_delete_remote__e2e_the_graph_asks_as_the_sidebar_and_names_the_remote() {
    run_isolated!(
        "branch_delete_remote__e2e_the_graph_asks_as_the_sidebar_and_names_the_remote",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            let upstream = area.join("upstream.git");
            git(
                area,
                &[
                    "init",
                    "--bare",
                    "-q",
                    "-b",
                    "main",
                    upstream.to_str().expect("UTF-8"),
                ],
            );
            git(
                &me,
                &[
                    "remote",
                    "add",
                    "upstream",
                    upstream.to_str().expect("UTF-8"),
                ],
            );
            git(&me, &["push", "-q", "upstream", "main:feature"]);
            git(&me, &["fetch", "-q", "upstream"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write scratch.txt");
            let mut d = Driver::open(&me);
            d.run_until("upstream/feature", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.remote_branches
                        .iter()
                        .any(|b| b.name == "upstream/feature")
                })
            });
            d.context_click_label("base");
            d.click_label("\u{E278} Branches on This Commit");
            d.click_label("\u{E4A6} Delete Remote Branch 'upstream/feature'…");
            assert!(
                d.has(
                    "Delete branch 'feature' on remote 'upstream'? Everyone who fetches from \
                       'upstream' will lose it; local branches are kept."
                ),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                !d.has_text_starting_with("Are you sure"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(remote_refs(&upstream), ["refs/heads/feature"]);
            d.context_click_label("base");
            d.click_label("\u{E278} Branches on This Commit");
            d.click_label("\u{E4A6} Delete Remote Branch 'upstream/feature'…");
            d.click_label("Delete remote branch");
            d.run_until("feature to go from upstream", |app| {
                app.local_jobs_pending == 0 && status_text(app).starts_with("Deleted remote")
            });
            assert_eq!(remote_refs(&upstream), Vec::<String>::new());
        }
    );
}

#[test]
fn e2e_remote_branches_and_tags_are_deleted_on_the_remote_after_confirmation() {
    run_isolated!(
        "e2e_remote_branches_and_tags_are_deleted_on_the_remote_after_confirmation",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            git(
                &me,
                &[
                    "push",
                    "-q",
                    "origin",
                    "main:topic1",
                    "main:topic2",
                    "main:topic3",
                ],
            );
            git(&me, &["tag", "v1"]);
            git(&me, &["push", "-q", "origin", "v1"]);
            git(&me, &["fetch", "-q", "origin"]);
            git(&me, &["tag", "local1"]);
            git(&me, &["tag", "local2"]);
            // The driver waits for a working-tree change before it starts.
            fs::write(
                me.join("scratch.txt"),
                "untracked
",
            )
            .expect("write scratch.txt");
            let mut d = Driver::open(&me);
            d.run_until("the remote branches", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remote_branches.len() >= 4)
            });
            let ctx = d.ctx.clone();
            let has_ref = |name: &str| remote_refs(&origin).iter().any(|r| r == name);

            // One branch, from the graph's menu.
            d.context_click_label("base");
            d.click_label("\u{E278} Branches on This Commit");
            d.click_label("\u{E4A6} Delete Remote Branch 'origin/topic1'…");
            assert!(
                matches!(
                    &d.app.prompt_modal,
                    Some(PromptModal::DestructiveConfirm {
                        action: DestructiveAction::DeleteRemoteBranches { names },
                        ..
                    }) if names == &["origin/topic1".to_string()]
                ),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(has_ref("refs/heads/topic1"));
            d.context_click_label("base");
            d.click_label("\u{E278} Branches on This Commit");
            d.click_label("\u{E4A6} Delete Remote Branch 'origin/topic1'…");
            d.click_label("Delete remote branch");
            d.run_until("topic1 to go", |app| {
                app.local_jobs_pending == 0
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.remote_branches.iter().all(|b| b.name != "origin/topic1")
                    })
            });
            assert!(!has_ref("refs/heads/topic1"));

            // Several, picked in the sidebar.
            let picked = vec!["origin/topic2".to_string(), "origin/topic3".to_string()];
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::DeleteRemoteBranches(picked.clone()));
            d.settle();
            assert!(d.has("Delete Remote Branches"), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(has_ref("refs/heads/topic2") && has_ref("refs/heads/topic3"));
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::DeleteRemoteBranches(picked));
            d.settle();
            d.click_label("Delete remote branches");
            d.run_until("topic2 and topic3 to go", |app| {
                app.local_jobs_pending == 0 && status_text(app).starts_with("Deleted remote")
            });
            assert_eq!(status_text(&d.app), "Deleted remote branches: 2");
            assert_eq!(remote_refs(&origin), ["refs/heads/main", "refs/tags/v1"]);

            // A tag on the remote; the local one stays.
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::DeleteRemoteTagPrompt("v1".to_string()),
            );
            d.settle();
            assert!(
                matches!(
                    d.app.prompt_modal,
                    Some(PromptModal::DeleteRemoteTagConfirm { .. })
                ),
                "{}",
                status_text(&d.app)
            );
            d.click_label("Cancel (Esc)");
            d.settle();
            assert!(has_ref("refs/tags/v1"));
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::DeleteRemoteTagPrompt("v1".to_string()),
            );
            d.settle();
            d.click_label("Delete Tag from Remote");
            d.run_until("the remote tag to go", |app| {
                app.local_jobs_pending == 0 && app.prompt_modal.is_none()
            });
            d.run_until("v1 to leave the remote", |_| !has_ref("refs/tags/v1"));
            assert!(git_stdout(&me, &["tag"]).contains("v1"));

            // Tags picked together are pushed together.
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::PushTags(vec!["local1".to_string(), "local2".to_string()]),
            );
            d.run_until("the tags to be pushed", |app| {
                app.local_jobs_pending == 0 && status_text(app).starts_with("Pushed tags:")
            });
            assert!(has_ref("refs/tags/local1") && has_ref("refs/tags/local2"));
        },
    );
}

#[test]
fn e2e_force_push_with_lease_refuses_a_colleagues_work_and_force_overwrites_it() {
    run_isolated!(
        "e2e_force_push_with_lease_refuses_a_colleagues_work_and_force_overwrites_it",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            fs::write(other.join("theirs.txt"), "theirs\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague work"]);
            git(&other, &["push", "-q"]);
            fs::write(me.join("mine.txt"), "mine\n").expect("write");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "my work"]);
            let origin_log = || git_stdout(&origin, &["log", "--format=%s", "main"]);
            fs::write(
                me.join("scratch.txt"),
                "untracked
",
            )
            .expect("write scratch.txt");
            let mut d = Driver::open(&me);
            let ctx = d.ctx.clone();
            let open_dialog = |d: &mut Driver| {
                d.app
                    .handle_branch_action(&ctx, BranchAction::ForcePushPrompt("main".to_string()));
                d.settle();
                assert!(d.has("Force Push"), "{:?}", d.visible_labels());
            };

            open_dialog(&mut d);
            d.click_label("Cancel (Esc)");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(origin_log(), "colleague work\nbase\n");

            // The lease holds: the colleague's commit was never fetched, let alone integrated.
            open_dialog(&mut d);
            d.click_label("Force Push with Lease");
            d.run_until("the refused push", |app| {
                app.local_jobs_pending == 0 && app.prompt_modal.is_none()
            });
            let status = status_text(&d.app);
            assert!(is_failure_status(&status), "{status}");
            assert_eq!(origin_log(), "colleague work\nbase\n");

            open_dialog(&mut d);
            d.click_label("Force Push (--force)");
            d.run_until("the forced push", |app| {
                app.local_jobs_pending == 0 && status_text(app).starts_with("Force-pushed")
            });
            assert_eq!(origin_log(), "my work\nbase\n");
        },
    );
}

#[test]
fn e2e_a_background_fetch_that_needs_a_passphrase_is_skipped_not_failed() {
    run_isolated!(
        "e2e_a_background_fetch_that_needs_a_passphrase_is_skipped_not_failed",
        |area| {
            // Found trying a real GitLab account: with CtrlGit's key and its passphrase, every
            // repository opened said "Background fetch failed: Git error..." in red, though the
            // background fetch only may not ask and the user's Fetch does.
            let repo = fixture_repo(area);
            let fake_ssh = area.join("fake-ssh.sh");
            fs::write(
                &fake_ssh,
                "echo 'git@example.invalid: Permission denied (publickey).' >&2\nexit 255\n",
            )
            .expect("write the fake ssh");
            let fake_ssh = fake_ssh.to_string_lossy().replace('\\', "/");
            git(
                &repo,
                &["config", "core.sshCommand", &format!("sh '{fake_ssh}'")],
            );
            git(
                &repo,
                &[
                    "remote",
                    "add",
                    "origin",
                    "git@example.invalid:me/locked.git",
                ],
            );

            // `core.sshCommand` runs a command of the repository's: trusted beforehand.
            let mut d = Driver::open_trusted(&repo);
            d.run_until("the repository to load", |app| !app.is_refreshing);
            d.app.next_auto_fetch = std::time::Instant::now();
            d.run_until("the background fetch to report", |app| {
                app.auto_fetch_failing && app.auto_fetch_running.is_none()
            });
            let (status, _) = d.app.status_message.clone().expect("a status");
            assert!(status.starts_with("Background fetch skipped"), "{status}");
            assert!(status.contains("Fetch to give it"), "{status}");
            assert!(!crate::app::is_failure_status(&status), "{status}");
        }
    );
}

/// A commit opens on its service and its link is copied (the graph's menu, the commit's card,
/// the palette), and the card links `#12` to the pull request or issue and a Jira key to the
/// rule of Settings (autolinks).
#[test]
fn e2e_a_commit_opens_on_its_service_and_its_message_links_its_references() {
    run_isolated!(
        "e2e_a_commit_opens_on_its_service_and_its_message_links_its_references",
        |area| {
            use crate::modals::PaletteCommand;
            let repo = fixture_repo(area);
            git(
                &repo,
                &[
                    "remote",
                    "add",
                    "origin",
                    "https://github.com/octo/repo.git",
                ],
            );
            git(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "Fix #12 and ABC-7"],
            );
            let head = head_hash(&repo);
            let commit_page = format!("https://github.com/octo/repo/commit/{head}");
            let mut d = Driver::open_with(&repo, |app| {
                app.config.forge_autolinks = vec![ctrlgit_core::autolinks::AutolinkRule {
                    prefix: "ABC-".into(),
                    url: "https://jira.example.invalid/browse/ABC-<num>".into(),
                }];
            });
            let _ = crate::external::take_opened();

            d.context_click_label("Fix #12 and ABC-7");
            d.click_label("\u{E0A0} Open Commit on GitHub");
            assert_eq!(crate::external::take_opened(), [commit_page.as_str()]);

            d.click_label("Fix #12 and ABC-7");
            d.run_until("the commit's card", |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
            });
            d.settle();
            assert!(d.has("On GitHub"), "{:?}", d.visible_labels());
            d.click_label("#12");
            // On its text: wrapped to the next line (the row is wider with *Copy Commit Link*),
            // its widget's rectangle starts on the line above.
            let jira = d
                .texts
                .iter()
                .find(|t| t.text == "ABC-7")
                .map(|t| t.rect.center())
                .expect("ABC-7 drawn");
            d.click(jira);
            assert_eq!(
                crate::external::take_opened(),
                [
                    "https://github.com/octo/repo/issues/12".to_string(),
                    "https://jira.example.invalid/browse/ABC-7".to_string(),
                ]
            );
            d.click_label(crate::inspector::commit_info::COPY_LINK);
            d.settle();
            assert_eq!(
                status_text(&d.app),
                format!("Copied the commit link: {commit_page}")
            );

            let context = d.app.palette_context();
            assert_eq!(
                PaletteCommand::OpenCommitOnService.unavailable(&context),
                None
            );
            d.app
                .execute_palette_command(PaletteCommand::OpenCommitOnService);
            assert_eq!(crate::external::take_opened(), [commit_page]);
        }
    );
}

/// A click on a remote's row in the sidebar opens and closes it, as on a branch folder or a
/// section; a click on its eye only hides its branches (docs/reviews/PIANO_UI_2026-11-17.md,
/// point 18).
#[test]
fn e2e_a_click_on_a_remote_row_opens_and_closes_it() {
    run_isolated!("e2e_a_click_on_a_remote_row_opens_and_closes_it", |area| {
        let (_origin, me) = origin_and_clone(area, "me");
        fs::write(me.join("scratch.txt"), "a change\n").expect("write scratch.txt");
        let mut d = Driver::open(&me);
        d.settle_until_still();
        let branch = "Remote branch origin/main";
        assert!(d.has(branch), "open at first: {:?}", d.visible_labels());
        let sidebar = d.app.config.sidebar_width.clamp(140.0, 600.0);
        let row = |d: &Driver| {
            d.target("Remote origin").unwrap_or_else(|| {
                d.texts
                    .iter()
                    .find(|hit| hit.text == "origin" && hit.center.x < sidebar)
                    .map(|hit| hit.center)
                    .expect("the remote's row")
            })
        };
        let at = row(&d);
        d.click(at);
        d.settle_until_still();
        assert!(!d.has(branch), "a click closes it");
        let at = row(&d);
        d.click(at);
        d.settle_until_still();
        assert!(d.has(branch), "a second click opens it again");

        // The eye at the right end of the row hides the branches and leaves it open.
        let at = row(&d);
        hover(&mut d, at);
        d.click(pos2(sidebar - 20.0, at.y));
        d.settle_until_still();
        assert!(
            d.app.sidebar_state.muted_branches.contains("origin/main")
                || d.app.muted_branches.contains("origin/main"),
            "the eye hides origin's branches"
        );
        assert!(d.has(branch), "and leaves the remote open");
    });
}

/// [`bitbucket_server_answering`] counting the requests for pull requests it gets.
fn bitbucket_server_counting(
    token: &'static str,
) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    bitbucket_server_held(token, None)
}

/// [`bitbucket_server_counting`] that, given `gate`, holds each answer for pull requests until
/// the test sends one `()`: what the app does while a read is in flight.
fn bitbucket_server_held(
    token: &'static str,
    gate: Option<std::sync::mpsc::Receiver<()>>,
) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::io::{BufRead, BufReader, Write};
    let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = asked.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().expect("stream"));
            let mut request = String::new();
            let _ = reader.read_line(&mut request);
            let for_pull_requests = request.contains("pull-requests");
            let mut signed = false;
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                signed |= line
                    .trim()
                    .eq_ignore_ascii_case(&format!("authorization: bearer {token}"));
                line.clear();
            }
            if for_pull_requests {
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if let Some(gate) = &gate {
                    let _ = gate.recv_timeout(std::time::Duration::from_secs(60));
                }
            }
            let (status, body) = if signed {
                (
                    "200 OK",
                    r#"{"values":[{"id":12,"title":"Fix the build","state":"OPEN",
                        "author":{"user":{"name":"ada","displayName":"Ada L"}},
                        "fromRef":{"displayId":"fix","latestCommit":"0123456789012345678901234567890123456789"},
                        "toRef":{"displayId":"main"},"updatedDate":1794700000000}],"isLastPage":true}"#,
                )
            } else {
                (
                    "401 Unauthorized",
                    r#"{"errors":[{"message":"Authentication failed."}]}"#,
                )
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (base, asked)
}

/// With pull requests off in Settings no request for them leaves CtrlGit, their section and
/// commands are gone or say why; on but read on request only, nothing goes until the section
/// asks; then the header's refresh reads them again, and *Load automatically* reads them by
/// itself.
#[test]
fn e2e_pull_requests_off_send_nothing_and_load_only_when_asked() {
    run_isolated!(
        "e2e_pull_requests_off_send_nothing_and_load_only_when_asked",
        |area| {
            use crate::modals::command_palette::PaletteCommand;
            use std::sync::atomic::Ordering;
            let (server, asked) = bitbucket_server_counting("dc-token");
            let repo = fixture_repo(area);
            git(
                &repo,
                &[
                    "remote",
                    "add",
                    "origin",
                    "ssh://git@127.0.0.1:2222/PROJ/app.git",
                ],
            );
            let mut d = Driver::open_with(&repo, |app| {
                app.config.forge_ci_status = false;
                app.config.pull_requests_enabled = false;
            });
            d.app
                .config
                .integrations
                .custom_hosts
                .push(ctrlgit_core::config::ForgeAccountConfig {
                    host: server.clone(),
                    username: "ada".to_string(),
                    token: "dc-token".to_string(),
                    kind: Some(ctrlgit_core::hosting::HostingKind::BitbucketDataCenter),
                    ..Default::default()
                });
            ctrlgit_core::config::save_config(&mut d.app.config).unwrap();
            d.app.sidebar_state.pull_requests_open = true;
            d.app.sidebar_state.pull_requests_filter_state = Some("all".to_string());

            // 1. Off: the service is known, but nothing is asked of it.
            d.app.refresh_state();
            d.run_until("the service of the remote", |app| {
                app.sidebar_state.forge_provider == ctrlgit_core::ForgeProvider::BitbucketDataCenter
                    && !app.is_refreshing
            });
            for _ in 0..20 {
                d.step(Vec::new());
            }
            d.app
                .execute_palette_command(PaletteCommand::CheckoutPullRequest);
            d.app
                .execute_palette_command(PaletteCommand::CreatePullRequest);
            d.settle();
            assert_eq!(
                asked.load(Ordering::SeqCst),
                0,
                "no request with pull requests off"
            );
            assert!(!d.app.sidebar_state.pull_requests_loading, "none started");
            assert!(!d.has("PULL REQUESTS"), "{:?}", d.visible_labels());
            assert!(d.app.create_pr.is_none() && d.app.prompt_modal.is_none());
            let context = d.app.palette_context();
            for command in [
                PaletteCommand::CreatePullRequest,
                PaletteCommand::CheckoutPullRequest,
                PaletteCommand::RefreshPullRequests,
            ] {
                assert!(
                    command
                        .unavailable(&context)
                        .is_some_and(|why| why.starts_with("Pull requests are off")),
                    "{command:?}"
                );
            }

            // 2. On, read on request: still nothing until the section asks.
            d.app.config.pull_requests_auto_load = false;
            d.app
                .execute_palette_command(PaletteCommand::TogglePullRequests);
            assert!(d.app.config.pull_requests_enabled);
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            for _ in 0..20 {
                d.step(Vec::new());
            }
            assert_eq!(asked.load(Ordering::SeqCst), 0, "nothing read by itself");
            assert!(!d.app.sidebar_state.pull_requests_loading, "none started");
            assert!(
                d.has("PULL REQUESTS") && d.has("Not loaded yet"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Load Pull Requests");
            d.run_until("the pull requests of the server", |app| {
                !app.sidebar_state.pull_requests.is_empty()
            });
            assert_eq!(asked.load(Ordering::SeqCst), 1);
            d.settle();
            assert!(d.has("#12: Fix the build"), "{:?}", d.visible_labels());

            // The header's ↻ reads them again.
            d.click_label("Refresh pull requests");
            d.run_until("a second read", |app| {
                asked.load(Ordering::SeqCst) == 2 && !app.sidebar_state.pull_requests_loading
            });

            // 3. Read automatically: turning it on reads them.
            d.app
                .execute_palette_command(PaletteCommand::TogglePullRequestsAutoLoad);
            assert!(d.app.config.pull_requests_auto_load);
            d.run_until("a read by itself", |_| asked.load(Ordering::SeqCst) == 3);

            // Off again: the list is forgotten and the section goes.
            d.app
                .execute_palette_command(PaletteCommand::TogglePullRequests);
            d.settle();
            assert!(d.app.sidebar_state.pull_requests.is_empty());
            assert!(!d.has("PULL REQUESTS"));
        }
    );
}

/// Pull requests turned off while their read is in flight: the answer that arrives afterwards
/// is dropped, so the list the switch emptied stays empty and the dialog it closed stays closed;
/// turned on again, they are read anew.
#[test]
fn e2e_pull_requests_turned_off_mid_read_ignore_the_late_answer() {
    run_isolated!(
        "e2e_pull_requests_turned_off_mid_read_ignore_the_late_answer",
        |area| {
            use crate::modals::command_palette::PaletteCommand;
            use std::sync::atomic::Ordering;
            let (release, gate) = std::sync::mpsc::channel();
            let (server, asked) = bitbucket_server_held("dc-token", Some(gate));
            let repo = fixture_repo(area);
            git(
                &repo,
                &[
                    "remote",
                    "add",
                    "origin",
                    "ssh://git@127.0.0.1:2222/PROJ/app.git",
                ],
            );
            let mut d = Driver::open_with(&repo, |app| {
                app.config.forge_ci_status = false;
                app.config.pull_requests_enabled = false;
            });
            d.app
                .config
                .integrations
                .custom_hosts
                .push(ctrlgit_core::config::ForgeAccountConfig {
                    host: server.clone(),
                    username: "ada".to_string(),
                    token: "dc-token".to_string(),
                    kind: Some(ctrlgit_core::hosting::HostingKind::BitbucketDataCenter),
                    ..Default::default()
                });
            ctrlgit_core::config::save_config(&mut d.app.config).unwrap();
            d.app.sidebar_state.pull_requests_open = true;
            d.app.sidebar_state.pull_requests_filter_state = Some("all".to_string());
            d.app.refresh_state();
            d.run_until("the service of the remote", |app| {
                app.sidebar_state.forge_provider == ctrlgit_core::ForgeProvider::BitbucketDataCenter
                    && !app.is_refreshing
            });

            // On, read automatically: the server holds the answer.
            assert!(d.app.config.pull_requests_auto_load);
            d.app
                .execute_palette_command(PaletteCommand::TogglePullRequests);
            d.run_until("the read to reach the server", |app| {
                asked.load(Ordering::SeqCst) == 1 && app.sidebar_state.pull_requests_loading
            });
            d.app.open_pull_requests_modal();
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::PullRequests { .. })
            ));

            // Off while it is in flight, then the answer comes.
            d.app
                .execute_palette_command(PaletteCommand::TogglePullRequests);
            assert!(!d.app.config.pull_requests_enabled);
            assert!(
                !d.app.sidebar_state.pull_requests_loading,
                "no read waited on"
            );
            assert!(
                d.app.prompt_modal.is_none(),
                "the dialog of the list closes"
            );
            // The frames that follow the switch run before the answer arrives.
            d.settle();
            release.send(()).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while d.app.pull_requests_rx.is_empty() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the answer of the read never came"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            d.settle();
            assert!(d.app.pull_requests_rx.is_empty(), "the answer was taken");
            assert!(
                d.app.sidebar_state.pull_requests.is_empty(),
                "the late answer fills nothing: {:?}",
                d.app.sidebar_state.pull_requests
            );
            assert!(!d.app.sidebar_state.pull_requests_loaded);
            assert!(d.app.prompt_modal.is_none());
            assert!(!d.has("PULL REQUESTS"), "{:?}", d.visible_labels());
            assert!(!d.has("#12: Fix the build"), "{:?}", d.visible_labels());

            // On again: a new read, whose answer is taken.
            release.send(()).unwrap();
            d.app
                .execute_palette_command(PaletteCommand::TogglePullRequests);
            d.run_until("the pull requests read again", |app| {
                !app.sidebar_state.pull_requests.is_empty()
            });
            // Every read started says what started it: a third one was seen on CI once, holding
            // the list (0.34 phase 4b, not reproduced).
            let reads = || crate::test_trace::notes("pull requests");
            assert_eq!(
                asked.load(Ordering::SeqCst),
                2,
                "the reads and answers:\n{}",
                reads()
            );
            d.settle();
            assert!(
                d.has("#12: Fix the build"),
                "{} reads reached the server; the reads and answers:\n{}\nshown: {:?}",
                asked.load(Ordering::SeqCst),
                reads(),
                d.visible_labels()
            );
        }
    );
}

/// The PULL REQUESTS header refreshes with ↻ and has a real `+` that opens *Create Pull
/// Request* for the branch checked out; on a detached HEAD the `+` says why it can't.
#[test]
fn e2e_the_pull_requests_header_refreshes_with_an_arrow_and_creates_with_a_plus() {
    run_isolated!(
        "e2e_the_pull_requests_header_refreshes_with_an_arrow_and_creates_with_a_plus",
        |area| {
            let repo = fixture_repo(area);
            git(
                &repo,
                &[
                    "remote",
                    "add",
                    "origin",
                    "https://github.com/example/repo.git",
                ],
            );
            // Read on request: the test never asks GitHub.
            let mut d = Driver::open_with(&repo, |app| {
                app.config.pull_requests_auto_load = false;
                app.config.forge_ci_status = false;
            });
            d.app.refresh_state();
            d.run_until("the service of the remote", |app| {
                app.sidebar_state.forge_provider == ctrlgit_core::ForgeProvider::GitHub
                    && !app.is_refreshing
            });
            d.app.sidebar_state.pull_requests_open = true;
            d.settle();
            assert!(d.has("PULL REQUESTS"), "{:?}", d.visible_labels());
            assert!(d.has("Refresh pull requests"), "{:?}", d.visible_labels());
            let plus = d
                .widgets
                .iter()
                .find(|w| w.label == "Create a pull request for 'main'…")
                .map(|w| w.center)
                .unwrap_or_else(|| panic!("the + of the header: {:?}", d.visible_labels()));
            d.click(plus);
            d.settle();
            assert!(d.app.create_pr.is_some(), "the + opens Create Pull Request");
            d.app.create_pr = None;
            d.settle();

            // A detached HEAD: the + says why, and opens nothing.
            git(&repo, &["checkout", "-q", "--detach"]);
            d.app.refresh_state();
            d.run_until("the detached HEAD", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.branch.is_none()) && !app.is_refreshing
            });
            d.settle();
            let blocked = d
                .widgets
                .iter()
                .find(|w| {
                    w.label
                        .starts_with("Create Pull Request: HEAD is not on a branch")
                })
                .map(|w| w.center)
                .unwrap_or_else(|| panic!("the + says why: {:?}", d.visible_labels()));
            d.click(blocked);
            d.settle();
            assert!(d.app.create_pr.is_none());
        }
    );
}

/// The dialogs whose lines need more room than the usual 440 px (commit lists, a path) are made
/// that wide, title bar included: asked from inside, the content spilled past the window and its
/// title bar stayed narrower, off-centre above the text (found in the real window, 24/11/2026).
#[test]
fn e2e_wide_dialogs_keep_their_title_bar_over_their_content() {
    run_isolated!(
        "e2e_wide_dialogs_keep_their_title_bar_over_their_content",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            d.settle();
            let commit = |id: &str, summary: &str, author: &str, mine: bool| {
                ctrlgit_core::ops::RemoteOnlyCommit {
                    id: id.repeat(40)[..40].to_string(),
                    summary: summary.into(),
                    author: author.into(),
                    mine,
                    had: mine,
                    reapplied: false,
                    merge: false,
                }
            };
            let refusal = ctrlgit_core::ops::PushRefusal {
                branch: "main".into(),
                remote_branch: "origin/main".into(),
                tip: "b".repeat(40),
                remote_only: vec![
                    commit("b", "Luca: fix", "Luca", false),
                    commit("a", "base", "Matteo", true),
                ],
                more: false,
                ahead: 1,
            };
            let pull = (PullMode::Merge, PullOptions::default());
            let dialogs = [
                (
                    "Force Push",
                    PromptModal::ReplaceRemote {
                        root: d.app.repo_root.clone(),
                        refusal: ctrlgit_core::ops::PushRefusal {
                            remote_only: vec![commit("a", "base", "Matteo", true)],
                            ..refusal.clone()
                        },
                        pull,
                        sent: Some("The tag 'rel' was sent: only the branch was refused.".into()),
                    },
                ),
                (
                    "Push Rejected",
                    PromptModal::PushRejected {
                        branch: "main".into(),
                        pull,
                        refusal: Some(refusal.clone()),
                        sent: Some("The tag 'rel' was sent: only the branch was refused.".into()),
                    },
                ),
                (
                    "Remove Git Lock File",
                    PromptModal::RemoveStaleLock {
                        path: ".git/index.lock".into(),
                        in_submodule: false,
                        minutes: 12,
                    },
                ),
                // A fork's remote branch with a long name: its buttons once pushed the row past
                // the dialog's left edge, *Close* cut (seen in the real window, 24/11/2026).
                (
                    "Conflict Preview",
                    PromptModal::ConflictPreview(Box::new(
                        crate::app::conflict_preview::ConflictPreviewForm {
                            branch: "origin/alxsa-tiff-sub-8-bit-fix".into(),
                            current: "gimp-3-2".into(),
                            merge: Ok(ctrlgit_core::ops::MergePreview {
                                conflicts: vec![".gitlab-ci.yml".into(), "INSTALL.in".into()],
                            }),
                            rebase: Ok(ctrlgit_core::ops::RebasePreview {
                                commits: 274,
                                checked: 1,
                                stop: Some(ctrlgit_core::ops::RebaseStop {
                                    index: 1,
                                    hash: "99528ee".repeat(6),
                                    subject: "Update Spanish translation".into(),
                                    conflicts: vec!["po-windows-installer/es.po".into()],
                                }),
                                not_replayed: false,
                            }),
                            in_progress: None,
                        },
                    )),
                ),
                // Names of the same length in the button (*Push to …*, *Pull from …*) and in the
                // heading (*Delete Remote Branch '…'?*), found by the counter-review of 24/11/2026.
                (
                    "Push To",
                    PromptModal::PushTo {
                        branch: "main".into(),
                        remotes: vec!["upstream".into()],
                        remote: "upstream".into(),
                        target: "feature/JIRA-1234-refactor-authentication-flow".into(),
                        set_upstream: false,
                        upstream: None,
                    },
                ),
                (
                    "Pull From",
                    PromptModal::PullFrom {
                        remotes: vec!["upstream".into()],
                        branches: Vec::new(),
                        remote: "upstream".into(),
                        branch: "feature/JIRA-1234-refactor-authentication-flow".into(),
                        pull,
                    },
                ),
                (
                    "Delete Remote Branch",
                    PromptModal::DestructiveConfirm {
                        action: DestructiveAction::DeleteRemoteBranches {
                            names: vec!["origin/alxsa-tiff-sub-8-bit-fix".into()],
                        },
                        read: crate::app::prompt_modal::GuardRead::NotAsked,
                    },
                ),
                (
                    "Confirm Delete Remote Tag",
                    PromptModal::DeleteRemoteTagConfirm {
                        tag: "release-candidate-2026-11-24-hotfix".into(),
                        remote: "origin".into(),
                    },
                ),
                (
                    "Remove Remote",
                    PromptModal::RemoveRemoteConfirm {
                        name: "github-mycompany-platform-team-fork".into(),
                        left: crate::app::question_read::LeftRead::read(Default::default()),
                    },
                ),
            ];
            // The default interface font, and the largest (Remove Remote's button overflowed
            // only there).
            let largest = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            for (size, (title, modal)) in [16.0, largest]
                .into_iter()
                .flat_map(|size| dialogs.clone().map(|dialog| (size, dialog)))
            {
                d.app.config.ui_font_size = size;
                crate::theme::set_ui_font_size(&d.ctx, size);
                d.app.prompt_modal = None;
                d.settle();
                let before = d.texts.clone();
                d.app.prompt_modal = Some(modal);
                d.settle();
                let shown: Vec<&TextHit> = d
                    .texts
                    .iter()
                    .filter(|t| {
                        !before
                            .iter()
                            .any(|b| b.text == t.text && (b.rect.min - t.rect.min).length() < 1.0)
                    })
                    .collect();
                let heading = shown
                    .iter()
                    .find(|t| t.text == title)
                    .unwrap_or_else(|| panic!("{title} shown"));
                // The title bar spans the window, so its title is centred on it; the content
                // stays inside it (a solid main button at the right makes the content itself
                // a few pixels lopsided, which is fine).
                let window = d
                    .ctx
                    // egui names a window after its title: `Id::unique(title.text())`.
                    .memory(|m| {
                        m.area_rect(egui::Id::unique(Some(std::borrow::Cow::Borrowed(title))))
                    })
                    .unwrap_or_else(|| panic!("{title}: its window"));
                // Where each text is laid out. A value scrolled inside its field is cut by the
                // field (a clip narrower than the window): only what the field shows counts. Any
                // other text is clipped by the window itself, so its clipped part would always
                // look inside (second counter-review of 24/11/2026).
                let content = shown.iter().filter(|t| t.text != title).map(|t| {
                    let in_field = t.clip.width() < window.width() - 4.0;
                    (
                        t,
                        if in_field {
                            t.rect.intersect(t.clip)
                        } else {
                            t.rect
                        },
                    )
                });
                let left = content
                    .clone()
                    .map(|(_, seen)| seen.left())
                    .fold(f32::MAX, f32::min);
                let right = content
                    .clone()
                    .map(|(_, seen)| seen.right())
                    .fold(f32::MIN, f32::max);
                assert!(
                    (window.center().x - heading.center.x).abs() < 3.0,
                    "{title} at {size} px: title centred at {} over the window {:?}",
                    heading.center.x,
                    window.x_range()
                );
                let outside: Vec<String> = content
                    .filter(|(_, seen)| {
                        seen.left() < window.left() || seen.right() > window.right()
                    })
                    .map(|(t, seen)| format!("`{}` {:?}", t.text, seen.x_range()))
                    .collect();
                assert!(
                    left >= window.left() && right <= window.right(),
                    "{title} at {size} px: content {left}..{right} past the window {:?}: {outside:?}",
                    window.x_range()
                );
            }
        }
    );
}

/// Writes the hook `name` of the repository at `repo`.
fn write_hook(repo: &Path, name: &str, body: &str) {
    let dir = repo.join(".git").join("hooks");
    fs::create_dir_all(&dir).expect("hooks dir");
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make executable");
    }
}

fn nothing_runs(app: &CtrlGitApp) -> bool {
    !app.git_action_running()
        && !app.is_refreshing
        && app.local_jobs_pending == 0
        && app.auto_fetch_running.is_none()
}

/// A push of `main` refused while the user checked out `feature` (queued behind a slow
/// `pre-push`): *Push Rejected* opens about `main`, and its *Force Push…* says "Branch: 'main'".
/// *Force (--force)* pushed `feature` instead, deleting a colleague's commit there, and the status
/// said it had force-pushed `main` (code review of 2026-11-25, C2). It pushes nothing, and says
/// why; so does the dialog's *Pull*, which pulled into the branch checked out.
#[test]
fn e2e_a_force_push_or_pull_asked_for_a_branch_never_acts_on_one_checked_out_since() {
    run_isolated!(
        "e2e_a_force_push_or_pull_asked_for_a_branch_never_acts_on_one_checked_out_since",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            git(
                &other,
                &["config", "user.email", "colleague@example.invalid"],
            );
            // `feature` on the remote with a colleague's commit the local `feature` lacks.
            git(&me, &["switch", "-q", "-c", "feature"]);
            fs::write(me.join("f.txt"), "f\n").expect("write");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "feature work"]);
            git(&me, &["push", "-q", "-u", "origin", "feature"]);
            git(&other, &["fetch", "-q"]);
            git(&other, &["switch", "-q", "feature"]);
            fs::write(other.join("theirs-f.txt"), "t\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague on feature"]);
            git(&other, &["push", "-q", "origin", "feature"]);
            // `main`: a colleague's commit there too, and one of mine to push.
            git(&other, &["switch", "-q", "main"]);
            fs::write(other.join("theirs-m.txt"), "t\n").expect("write");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "colleague on main"]);
            git(&other, &["push", "-q", "origin", "main"]);
            git(&me, &["switch", "-q", "main"]);
            git(&me, &["fetch", "-q"]);
            fs::write(me.join("mine.txt"), "mine\n").expect("write");
            git(&me, &["add", "mine.txt"]);
            git(&me, &["commit", "-qm", "my work"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
            write_hook(&me, "pre-push", "touch .git/push-started; sleep 2");
            let log_of = |rev: &str| git_stdout(&origin, &["log", "--format=%s", rev]);
            let feature_before = log_of("feature");
            let main_before = log_of("main");

            let mut d = Driver::open_trusted(&me);
            d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
            d.settle();
            d.click_label("Push ↑1");
            // Its git at work, not only its thread started: the thread may reach the repository's
            // lock after the checkout's.
            let started = me.join(".git/push-started");
            d.run_until("git push running", |_| started.exists());
            // While it runs, the user checks out `feature` (queued behind the push).
            d.app.checkout_branch("feature");
            d.run_until("Push Rejected", |app| {
                matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
            });
            d.run_until("the checkout done", |app| {
                app.local_jobs_pending == 0 && !app.git_action_running()
            });
            d.settle();
            assert_eq!(
                git_stdout(&me, &["symbolic-ref", "--short", "HEAD"]).trim(),
                "feature"
            );
            d.click_label("Force Push…");
            d.settle();
            assert!(d.has("Force push 'main'?"), "{:?}", d.visible_labels());
            d.click_label("Force Push (--force)");
            d.run_until("the force push refused", |app| {
                nothing_runs(app)
                    && status_text(app)
                        == "Nothing was pushed: 'main' is no longer checked out. Check it out and push again."
            });
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(
                log_of("feature"),
                feature_before,
                "the colleague's commit stays"
            );
            assert_eq!(log_of("main"), main_before, "nothing pushed");

            // The dialog's Pull: asked for `main`, never into `feature`.
            let feature_tip = git_stdout(&me, &["rev-parse", "feature"]);
            d.app.checkout_branch("main");
            d.run_until("main checked out", |app| {
                nothing_runs(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branch.as_deref() == Some("main"))
            });
            d.click_label("Push ↑1");
            d.run_until("Push Rejected again", |app| {
                matches!(app.prompt_modal, Some(PromptModal::PushRejected { .. }))
            });
            d.settle();
            // Checked out from a terminal while the dialog is open.
            git(&me, &["switch", "-q", "feature"]);
            d.click_label("Pull");
            d.run_until("the pull refused", |app| {
                nothing_runs(app)
                    && status_text(app)
                        == "Nothing was pulled: 'main' is no longer checked out. Check it out and pull again."
            });
            assert_eq!(git_stdout(&me, &["rev-parse", "feature"]), feature_tip);
        }
    );
}

/// A fork's branch pushes to the fork (`branch.main.pushRemote`): *Confirm Force Push* named
/// `origin/main` and its commits, while the push replaced `fork/main` (code review of 2026-11-25,
/// M3). It names where git pushes.
#[test]
fn e2e_a_forks_force_push_confirmation_names_the_fork_it_replaces() {
    run_isolated!(
        "e2e_a_forks_force_push_confirmation_names_the_fork_it_replaces",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let fork = area.join("fork.git");
            git(
                area,
                &[
                    "clone",
                    "-q",
                    "--bare",
                    origin.to_str().unwrap(),
                    "fork.git",
                ],
            );
            git(&me, &["remote", "add", "fork", fork.to_str().unwrap()]);
            git(&me, &["config", "branch.main.pushRemote", "fork"]);
            fs::write(me.join("mine.txt"), "mine\n").expect("write");
            git(&me, &["add", "mine.txt"]);
            git(&me, &["commit", "-qm", "my work"]);
            git(&me, &["push", "-q"]);
            git(&me, &["fetch", "-q", "fork"]);
            fs::write(me.join("mine.txt"), "mine, amended\n").expect("write");
            git(&me, &["commit", "-qa", "--amend", "--no-edit"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write");

            let mut d = Driver::open(&me);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::ForcePush);
            d.settle();
            let reason = match &d.app.prompt_modal {
                Some(PromptModal::ForcePushConfirm { reason, .. }) => reason.clone(),
                other => panic!("no confirmation: {:?}", other.as_ref().map(|_| ())),
            };
            assert!(
                reason.starts_with("Replaces 'fork/main' with 'main'"),
                "the confirmation names what it replaces: {reason}"
            );
            d.click_label("Force Push with Lease");
            d.run_until("the force push", |app| {
                nothing_runs(app) && app.prompt_modal.is_none()
            });
            assert_eq!(
                git_stdout(&fork, &["show", "main:mine.txt"]),
                "mine, amended\n"
            );
            assert_eq!(
                git_stdout(&origin, &["log", "--format=%s", "main"]),
                "base\n",
                "the upstream untouched"
            );
        }
    );
}

/// M1 (plan 0.34, phase 2): *Git: Edit Remote URL…* asks which remote, opens its dialog, and
/// unticking *Use separate Push URL* takes the old push URL away: `git push` then goes to the
/// fetch URL, as git does for a remote with no push URL of its own.
#[test]
fn remote_edit_url__e2e_the_palette_edits_a_remote_and_unticking_drops_its_push_url() {
    run_isolated!(
        "remote_edit_url__e2e_the_palette_edits_a_remote_and_unticking_drops_its_push_url",
        |area| {
            use crate::modals::command_palette::{PaletteCommand, PaletteMode, PickKind};
            let repo = fixture_repo(area);
            git(
                &repo,
                &[
                    "remote",
                    "add",
                    "origin",
                    "https://example.invalid/fetch.git",
                ],
            );
            git(
                &repo,
                &[
                    "remote",
                    "set-url",
                    "--push",
                    "origin",
                    "https://example.invalid/old-push.git",
                ],
            );
            let mut d = Driver::open(&repo);
            d.run_until("origin read", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remotes.contains(&"origin".to_string()))
            });

            d.app.execute_palette_command(PaletteCommand::EditRemoteUrl);
            d.settle();
            assert_eq!(d.app.command_palette.mode, PaletteMode::Pick);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::EditRemoteUrl)
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Edit Remote URL"));
            assert!(
                d.has("https://example.invalid/old-push.git"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Use separate Push URL");
            d.click_label("Save Changes");
            d.run_until("the URLs saved", |app| app.local_jobs_pending == 0);
            assert_eq!(
                git_stdout(&repo, &["remote", "get-url", "--push", "origin"]).trim(),
                "https://example.invalid/fetch.git"
            );
        }
    );
}

/// The card's own test (M1 wants one for each, R11.1): **Delete Tag from Remote** asks, runs
/// `git push origin --delete refs/tags/v1` on the answer, keeps the local tag and a branch of
/// the same name on the remote, and *Cancel (Esc)* leaves the tag there.
#[test]
fn tag_delete_remote__e2e_asks_then_deletes_only_the_tag_on_the_remote() {
    run_isolated!(
        "tag_delete_remote__e2e_asks_then_deletes_only_the_tag_on_the_remote",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            git(&me, &["tag", "v1"]);
            git(&me, &["push", "-q", "origin", "v1", "main:refs/heads/v1"]);
            fs::write(me.join("scratch.txt"), "untracked\n").expect("write scratch.txt");
            let mut d = Driver::open_with(&me, |app| app.sidebar_state.tags_open = true);
            let has_ref = |name: &str| remote_refs(&origin).iter().any(|r| r == name);

            d.context_click_label("v1");
            d.click_label("\u{E4A6} Delete Tag from Remote…");
            assert_eq!(
                d.dialog_title().as_deref(),
                Some("Confirm Delete Remote Tag"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Are you sure you want to delete tag 'v1' from the remote 'origin'?"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Cancel (Esc)");
            d.settle();
            assert!(has_ref("refs/tags/v1"));

            d.context_click_label("v1");
            d.click_label("\u{E4A6} Delete Tag from Remote…");
            d.click_label("Delete Tag from Remote");
            d.run_until("v1 to leave the remote", |app| {
                app.local_jobs_pending == 0 && !has_ref("refs/tags/v1")
            });
            assert_eq!(status_text(&d.app), "Deleted remote tag 'v1' from origin");
            assert!(has_ref("refs/heads/v1"), "the branch of its name stays");
            assert_eq!(
                git_stdout(&me, &["tag"]).trim(),
                "v1",
                "the local tag stays"
            );
        }
    );
}

/// `main`, shown, and `other`, each with a commit of mine not pushed: `other`'s is a draft. A
/// colleague has pushed to both.
fn two_branches_ahead(area: &Path) -> (PathBuf, PathBuf) {
    let (origin, me) = origin_and_clone(area, "me");
    git(&me, &["checkout", "-q", "-b", "other"]);
    git(&me, &["push", "-q", "-u", "origin", "other"]);
    let commit = |file: &str, subject: &str| {
        fs::write(me.join(file), "mine\n").expect("write");
        git(&me, &["add", file]);
        git(&me, &["commit", "-qm", subject]);
    };
    commit("draft.txt", "a draft");
    git(&me, &["checkout", "-q", "main"]);
    commit("mine.txt", "my work");
    fs::write(me.join("scratch.txt"), "untracked\n").expect("write");
    (origin, me)
}

/// The window on `me` just after a checkout of `other` that it has not read yet: it still shows
/// `main`, and what is clicked now can only run on `other`.
fn checked_out_other_unseen(me: &Path) -> Driver {
    let mut d = Driver::open(me);
    d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
    d.settle();
    d.app.checkout_branch("other");
    // No frame is drawn meanwhile: the window reads nothing.
    let until = std::time::Instant::now() + Duration::from_secs(60);
    while fs::read_to_string(me.join(".git/HEAD"))
        .expect("HEAD")
        .trim()
        != "ref: refs/heads/other"
    {
        assert!(std::time::Instant::now() < until, "the checkout");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(d.app.branch_shown().as_deref(), Some("main"));
    d
}

/// Ends once the checkout and what was asked beside it are done, `other` checked out.
fn until_on_other(d: &mut Driver) {
    d.run_until("the checkout, and what was asked", |app| {
        nothing_runs(app)
            && app.local_jobs_pending == 0
            && app.reads_pending == 0
            && current_branch_is("other")(app)
    });
}

/// Every message said since the window opened: a later one takes the status bar.
fn all_said(d: &Driver) -> String {
    let messages = d.app.console_state.messages.iter();
    messages.map(|m| m.text.clone() + "\n").collect()
}

fn subjects_of(repo: &Path, rev: &str) -> String {
    git_stdout(repo, &["log", "--format=%s", rev])
}

/// *Push* clicked while the window shows `main` and a checkout is on its way never publishes the
/// branch checked out by the time it runs (review of 0.35, I9).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn sync_push__e2e_a_push_clicked_during_a_checkout_never_sends_the_other_branch() {
    run_isolated!(
        "sync_push__e2e_a_push_clicked_during_a_checkout_never_sends_the_other_branch",
        |area| {
            let (origin, me) = two_branches_ahead(area);
            let mut d = checked_out_other_unseen(&me);
            // What the button does: a click draws a frame, and the window may read `other` in it.
            d.app.push_current();
            until_on_other(&mut d);
            assert!(
                !subjects_of(&origin, "other").contains("a draft"),
                "the draft was published"
            );
            let said = all_said(&d);
            assert!(
                said.contains("Nothing was pushed: 'main' is no longer checked out"),
                "{said}"
            );
        }
    );
}

/// The other order: *Push*, and at once a checkout, either of which may start first. It is `main`
/// that goes, or nothing.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn sync_push__e2e_a_checkout_asked_right_after_never_changes_what_is_sent() {
    run_isolated!(
        "sync_push__e2e_a_checkout_asked_right_after_never_changes_what_is_sent",
        |area| {
            let (origin, me) = two_branches_ahead(area);
            let mut d = Driver::open(&me);
            d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
            d.settle();
            d.click_label("Push ↑1");
            d.app.checkout_branch("other");
            until_on_other(&mut d);
            assert!(
                !subjects_of(&origin, "other").contains("a draft"),
                "the draft was published"
            );
            let said = all_said(&d);
            assert!(
                subjects_of(&origin, "main").contains("my work")
                    || said.contains("Nothing was pushed: 'main' is no longer checked out"),
                "{said}"
            );
        }
    );
}

/// *Push To…* sends the branch its dialog names, never one checked out since it opened.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn sync_push_to__e2e_the_branch_the_dialog_names_is_the_only_one_sent() {
    run_isolated!(
        "sync_push_to__e2e_the_branch_the_dialog_names_is_the_only_one_sent",
        |area| {
            let (origin, me) = two_branches_ahead(area);
            // `other` on top of `main`: sent to `origin/main` it would be taken.
            git(&me, &["checkout", "-q", "other"]);
            git(&me, &["rebase", "-q", "main"]);
            git(&me, &["checkout", "-q", "main"]);
            let before = subjects_of(&origin, "main");
            let mut d = Driver::open(&me);
            d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
            d.settle();
            d.app
                .execute_palette_command(crate::modals::command_palette::PaletteCommand::PushTo);
            d.settle();
            git(&me, &["checkout", "-q", "other"]);
            d.run_until("the window to see it", |app| {
                nothing_runs(app) && current_branch_is("other")(app)
            });
            d.click_label("Push to origin/main");
            d.run_until("the answer", |app| {
                nothing_runs(app) && !status_text(app).is_empty()
            });
            assert_eq!(subjects_of(&origin, "main"), before, "origin/main moved");
            let said = status_text(&d.app);
            assert!(
                said.contains("Nothing was pushed: 'main' is no longer checked out"),
                "{said}"
            );
            assert!(crate::app::is_warning_status(&said), "read whole");
        }
    );
}

/// A colleague's commit on `main` and on `other`, not fetched here.
fn a_colleague_on_both(area: &Path, origin: &Path) {
    let them = clone_of(area, origin, "them");
    for branch in ["main", "other"] {
        git(&them, &["checkout", "-q", branch]);
        fs::write(them.join(format!("theirs-{branch}.txt")), "t\n").expect("write");
        git(&them, &["add", "."]);
        git(&them, &["commit", "-qm", "theirs"]);
        git(&them, &["push", "-q", "origin", branch]);
    }
}

/// *Pull* clicked while a checkout is on its way brings nothing into the branch checked out by the
/// time it runs.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn sync_pull__e2e_a_pull_clicked_during_a_checkout_never_moves_the_other_branch() {
    run_isolated!(
        "sync_pull__e2e_a_pull_clicked_during_a_checkout_never_moves_the_other_branch",
        |area| {
            let (origin, me) = two_branches_ahead(area);
            a_colleague_on_both(area, &origin);
            let mut d = checked_out_other_unseen(&me);
            let options = ctrlgit_core::ops::PullOptions {
                autostash: true,
                prune: false,
            };
            d.app
                .start_pull(ctrlgit_core::ops::PullMode::Merge, options);
            until_on_other(&mut d);
            assert!(!subjects_of(&me, "other").contains("theirs"));
            let said = all_said(&d);
            assert!(
                said.contains("Nothing was pulled: 'main' is no longer checked out"),
                "{said}"
            );
        }
    );
}

/// *Pull*, and at once a checkout, which may start first: the pull reads before it.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn sync_pull__e2e_a_checkout_asked_right_after_never_changes_what_is_pulled() {
    run_isolated!(
        "sync_pull__e2e_a_checkout_asked_right_after_never_changes_what_is_pulled",
        |area| {
            let (origin, me) = two_branches_ahead(area);
            a_colleague_on_both(area, &origin);
            let mut d = Driver::open(&me);
            d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
            d.settle();
            let options = ctrlgit_core::ops::PullOptions {
                autostash: true,
                prune: false,
            };
            d.app
                .start_pull(ctrlgit_core::ops::PullMode::Merge, options);
            d.app.checkout_branch("other");
            until_on_other(&mut d);
            assert!(!subjects_of(&me, "other").contains("theirs"));
            let said = all_said(&d);
            assert!(
                subjects_of(&me, "main").contains("theirs")
                    || said.contains("Nothing was pulled: 'main' is no longer checked out"),
                "{said}"
            );
        }
    );
}

/// *Merge ... into* of a branch's menu goes into the branch on screen, never one checked out since.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn merge_into_current__e2e_a_merge_clicked_during_a_checkout_never_goes_into_the_other_branch() {
    run_isolated!(
        "merge_into_current__e2e_a_merge_clicked_during_a_checkout_never_goes_into_the_other_branch",
        |area| {
            let (_, me) = two_branches_ahead(area);
            git(&me, &["checkout", "-q", "-b", "side", "main~1"]);
            fs::write(me.join("side.txt"), "s\n").expect("write");
            git(&me, &["add", "side.txt"]);
            git(&me, &["commit", "-qm", "side work"]);
            git(&me, &["checkout", "-q", "main"]);
            let mut d = checked_out_other_unseen(&me);
            let ctx = d.ctx.clone();
            d.app.handle_branch_action(
                &ctx,
                crate::branch_menu::BranchAction::MergeIntoCurrent("side".into()),
            );
            until_on_other(&mut d);
            assert!(!subjects_of(&me, "other").contains("side work"));
            let said = all_said(&d);
            assert!(
                said.contains("Nothing was merged: 'main' is no longer checked out"),
                "{said}"
            );
        }
    );
}
