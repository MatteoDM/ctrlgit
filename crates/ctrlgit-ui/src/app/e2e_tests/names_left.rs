//! What a removal takes, and the commits an action leaves with no name, as the window says them (phase 6 of
//! the plan by roots).

use super::submodules::fixture as submodule_fixture;
use super::*;
use crate::app::prompt_modal::GuardRead;
use crate::app::question_read::{LeftRead, QuestionRead};
use crate::modals::command_palette::PaletteCommand;
use ctrlgit_core::ops::{CommitsLeft, WorktreeLoss};

fn commit(repo: &Path, file: &str, message: &str) -> String {
    fs::write(repo.join(file), message).expect("write");
    git(repo, &["add", "-f", "--", file]);
    git(repo, &["commit", "-qm", message]);
    head_hash(repo)
}

/// A worktree of `repo` beside it, at no branch or at the new branch `branch`, listed by the app.
fn with_worktree(repo: &Path, branch: Option<&str>) -> (PathBuf, Driver, String) {
    let side = repo.parent().unwrap().join("side-tree");
    let mut args = vec!["worktree", "add", "-q"];
    match branch {
        Some(branch) => args.extend(["-b", branch]),
        None => args.push("--detach"),
    }
    args.push(side.to_str().unwrap());
    git(repo, &args);
    let mut d = Driver::open(repo);
    d.run_until("the worktree to be listed", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| r.worktrees.len() == 2)
    });
    // As git lists it: forward slashes on Windows.
    let listed = d.app.repo_state.as_ref().unwrap().worktrees.iter();
    let path = listed.clone().find(|w| !w.main).unwrap().path.clone();
    (side, d, path)
}

fn ask_to_remove(d: &mut Driver, path: &str) {
    d.app.open_remove_worktree(path, false, false);
    d.run_until("what goes to be read", |app| {
        matches!(&app.prompt_modal, Some(PromptModal::RemoveWorktree(form)) if !form.loss.waits())
    });
    d.settle_until_still();
}

/// WORKTREE-2 and 3: on no branch, ignored, and a repository in an ignored folder. The dialog said only
/// *Its folder is deleted*.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn worktree_remove__e2e_names_what_goes_with_it() {
    run_isolated!("worktree_remove__e2e_names_what_goes_with_it", |area| {
        let repo = fixture_repo(area);
        let (side, mut d, path) = with_worktree(&repo, None);
        fs::write(repo.join(".git/info/exclude"), "*.env\nvendor/\n").expect("exclude");
        let first = commit(&side, "f.txt", "left by a checkout");
        git(&side, &["checkout", "-q", "--detach", "main"]);
        commit(&side, "w.txt", "written badly");
        git(
            &side,
            &["commit", "-q", "--amend", "-m", "work on no branch"],
        );
        let work = git_stdout(&side, &["rev-parse", "HEAD"]);
        let keeps = |id: &str| format!("git branch kept-{} {}", &id[..10], &id[..12]);
        fs::write(side.join("local.env"), "SECRET").expect("write");
        fs::create_dir_all(side.join("vendor/lib")).expect("folder");
        git(&side.join("vendor/lib"), &["init", "-q"]);
        let before = d.texts.clone();
        ask_to_remove(&mut d, &path);
        let drawn = d.visible_labels().join("\n");
        for said in [
            "2 commits are on no branch:",
            "work on no branch",
            "left by a checkout",
            "To keep them, in a terminal of this repository:",
            &keeps(work.trim()),
            &keeps(first.trim()),
            "1 more commit is only in its reflog, which goes too",
            "2 ignored file(s) or folder(s) and a Git repository in them",
            "vendor/lib/ (a Git repository)",
            "local.env",
        ] {
            assert!(drawn.contains(said), "{said:?} in {drawn}");
        }
        assert_eq!(d.overlay_problems(&before), [""; 0]);
        d.exercise_window("Remove Worktree", &["Remove Worktree"]);

        // Cancel keeps it all; git asks for no --force, so the click is the yes.
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(side.join("local.env").exists());
        ask_to_remove(&mut d, &path);
        d.click_label("Remove Worktree");
        d.run_until("the removal", |app| app.local_jobs_pending == 0);
        assert!(!side.exists(), "{}", status_text(&d.app));
    });
}

/// Nothing to say where nothing goes: a question that says more teaches to confirm without reading.
#[test]
#[allow(non_snake_case)]
fn worktree_remove__e2e_says_nothing_more_when_nothing_goes() {
    run_isolated!(
        "worktree_remove__e2e_says_nothing_more_when_nothing_goes",
        |area| {
            let repo = fixture_repo(area);
            let (side, mut d, path) = with_worktree(&repo, Some("topic"));
            commit(&side, "w.txt", "on its branch");
            ask_to_remove(&mut d, &path);
            let warned = d.has_text_starting_with(&Codicon::Warning.glyph().to_string());
            assert!(!warned, "{:?}", d.visible_labels());
            d.click_label("Remove Worktree");
            d.run_until("the removal", |app| app.local_jobs_pending == 0);
            assert!(!side.exists(), "{}", status_text(&d.app));
        }
    );
}

/// *Force* and the button wait for the read; one that failed is said, and takes *Force*.
#[test]
#[allow(non_snake_case)]
fn worktree_remove__e2e_force_is_off_until_what_goes_is_read() {
    run_isolated!(
        "worktree_remove__e2e_force_is_off_until_what_goes_is_read",
        |area| {
            let repo = fixture_repo(area);
            let (side, mut d, path) = with_worktree(&repo, Some("topic"));
            let force =
                "Force (--force): delete uncommitted and untracked files and submodules too";
            let open = |d: &mut Driver| {
                let (answer, read) = crossbeam_channel::bounded::<Result<WorktreeLoss, String>>(1);
                d.app.open_remove_worktree(&path, false, false);
                let Some(PromptModal::RemoveWorktree(form)) = &mut d.app.prompt_modal else {
                    panic!("no dialog");
                };
                form.loss = QuestionRead::answered_by(read);
                d.settle();
                answer
            };
            let answer = open(&mut d);
            assert!(d.has("Reading what goes with it\u{2026}"));
            d.click_label(force);
            d.click_label("Remove Worktree");
            d.settle();
            assert_eq!(d.toggled(force), Some(false));
            assert!(d.app.prompt_modal.is_some() && side.exists());
            drop(answer);
            d.settle();
            assert!(
                d.has_text_containing("What goes with it could not be read"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Remove Worktree");
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "not without Force");
        }
    );
}

/// WORKTREE-6: one click forgot a worktree whose folder was only renamed.
#[test]
#[allow(non_snake_case)]
fn worktree_prune__e2e_asks_and_keeps_what_loses_something() {
    run_isolated!(
        "worktree_prune__e2e_asks_and_keeps_what_loses_something",
        |area| {
            let repo = fixture_repo(area);
            let (side, mut d, _) = with_worktree(&repo, None);
            commit(&side, "w.txt", "work on no branch");
            let gone = area.join("gone-tree");
            git(
                &repo,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "-b",
                    "gone",
                    gone.to_str().unwrap(),
                ],
            );
            fs::remove_dir_all(&gone).expect("delete");
            fs::rename(&side, area.join("moved")).expect("rename");
            d.app
                .execute_palette_command(PaletteCommand::PruneWorktrees);
            d.run_until("the worktrees to be read", |app| {
                matches!(&app.prompt_modal, Some(PromptModal::PruneWorktrees(form)) if !form.read.waits())
            });
            d.settle_until_still();
            let drawn = d.visible_labels().join("\n");
            for said in [
                "git worktree repair <its new folder>",
                "Branch 'gone' stays.",
                "work on no branch",
            ] {
                assert!(drawn.contains(said), "{said:?} in {drawn}");
            }
            assert!(d.layout_problems().is_empty(), "{:?}", d.layout_problems());
            // Only the one that loses nothing is ticked.
            d.click_label("Prune 1 Worktree");
            d.run_until("the prune", |app| app.local_jobs_pending == 0);
            let listed = git_stdout(&repo, &["worktree", "list"]);
            assert!(!listed.contains("gone-tree"), "{listed}");
            assert!(listed.contains("side-tree"), "{listed}");
        }
    );
}

/// WORKTREE-7: `fix` made from `origin/develop` follows it, and it is everyone's.
#[test]
#[allow(non_snake_case)]
fn worktree_remove__e2e_never_ticks_a_remote_branch_of_another_name() {
    run_isolated!(
        "worktree_remove__e2e_never_ticks_a_remote_branch_of_another_name",
        |area| {
            let repo = fixture_repo(area);
            let origin = area.join("origin.git");
            git(
                area,
                &[
                    "clone",
                    "-q",
                    "--bare",
                    repo.to_str().unwrap(),
                    origin.to_str().unwrap(),
                ],
            );
            git(
                &repo,
                &["remote", "add", "origin", origin.to_str().unwrap()],
            );
            git(&repo, &["push", "-q", "origin", "main:develop"]);
            git(&repo, &["fetch", "-q"]);
            git(&repo, &["branch", "fix", "--track", "origin/develop"]);
            let side = area.join("side-tree");
            git(
                &repo,
                &["worktree", "add", "-q", side.to_str().unwrap(), "fix"],
            );
            let mut d = Driver::open(&repo);
            d.run_until("the worktree", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.worktrees.len() == 2)
            });
            d.settle_until_still();
            d.context_click_label("Worktree fix");
            assert!(
                d.has("Remove Worktree and Delete 'fix'\u{2026}"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("Remove Worktree and Delete 'fix' (Local & Remote)\u{2026}"));
            d.key(Key::Escape, Modifiers::NONE);
            let listed = d.app.repo_state.as_ref().unwrap().worktrees.iter();
            let path = listed.clone().find(|w| !w.main).unwrap().path.clone();
            d.app.open_remove_worktree(&path, true, true);
            d.settle();
            let ticked = "Also delete 'origin/develop' on the remote, for everyone who fetches it";
            assert_eq!(d.toggled(ticked), Some(false));
        }
    );
}

/// CHECKOUT-8: *Checked out 'main'*, and the commits were gone from the graph.
#[test]
#[allow(non_snake_case)]
fn branch_checkout__e2e_says_the_commits_left_on_no_branch() {
    run_isolated!(
        "branch_checkout__e2e_says_the_commits_left_on_no_branch",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--detach"]);
            let work = commit(&repo, "w.txt", "work on no branch");
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            let row = d.target("Local branch main").expect("the branch's row");
            d.double_click(row);
            d.run_until("the checkout", |app| {
                app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("main")
            });
            d.settle();
            let status = status_text(&d.app);
            assert!(status.starts_with("Checked out 'main'. 1 commit is on no branch now, "));
            assert!(status.contains(&work[..7]), "{status}");
            assert!(crate::app::is_warning_status(&status) && !is_failure_status(&status));
            // Back with Undo, as the sentence's Reflog would.
            d.key(Key::Z, Modifiers::COMMAND);
            d.run_until("the undo", |app| {
                app.local_jobs_pending == 0
                    && app.repo_state.as_ref().is_some_and(|r| r.branch.is_none())
            });
            assert_eq!(head_hash(&repo), work);
        }
    );
}

/// REFS-3: deleted as *merged* though only the detached `HEAD` had its commits.
#[test]
#[allow(non_snake_case)]
fn branch_delete__e2e_asks_again_when_only_a_detached_head_has_its_commits() {
    run_isolated!(
        "branch_delete__e2e_asks_again_when_only_a_detached_head_has_its_commits",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "feat", "f.txt");
            git(&repo, &["checkout", "-q", "--detach", "feat"]);
            let mut d = Driver::open(&repo);
            d.context_click_label("Local branch feat");
            d.click_label("\u{E4A6} Delete Branch...");
            d.click_label("Delete branch");
            d.run_until("the second question", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::DeleteBranchConfirm { .. })
                )
            });
            assert_ne!(git_stdout(&repo, &["branch", "--list", "feat"]), "");
        }
    );
}

/// DOMANDE-1: the question of a tag says what only it has, and *Find Lost Commits* finds it after.
#[test]
#[allow(non_snake_case)]
fn tag_delete__e2e_says_the_commits_only_it_has_and_they_are_found_after() {
    run_isolated!(
        "tag_delete__e2e_says_the_commits_only_it_has_and_they_are_found_after",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--detach"]);
            commit(&repo, "w.txt", "archived work");
            git(&repo, &["tag", "-am", "old", "archive"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["tag", "v1"]);
            git(&repo, &["reflog", "expire", "--expire=all", "--all"]);
            let mut d = Driver::open(&repo);
            let ask = |d: &mut Driver, tag: &str| {
                let action = d.app.delete_tags(vec![tag.to_string()]);
                d.app.request_destructive(action);
                for _ in 0..200 {
                    d.settle();
                    if !d.has_text_starting_with("Looking for commits in no other") {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            };
            ask(&mut d, "v1");
            assert!(
                !d.has_text_containing("in no other branch or tag"),
                "nothing goes"
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            ask(&mut d, "archive");
            assert!(
                d.has_text_containing("1 commit is in no other branch or tag, the last "),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Delete tag");
            d.run_until("the tag gone", |app| app.local_jobs_pending == 0);
            assert!(status_text(&d.app).starts_with("Deleted tag 'archive' (git tag archive "));
            d.app
                .execute_palette_command(PaletteCommand::FindLostCommits);
            d.run_until("the search", |app| app.reflog_state.lost.is_none());
            d.settle();
            assert!(
                d.has_text_containing("archived work (deleted tag 'archive': git tag archive "),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// These questions do not wait for the read: when it came the buttons moved, and a click on one just then did
/// nothing.
#[test]
#[allow(non_snake_case)]
fn tag_delete__e2e_the_buttons_stay_where_they_are_when_the_read_comes() {
    run_isolated!(
        "tag_delete__e2e_the_buttons_stay_where_they_are_when_the_read_comes",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let left = |count: usize, subject: &str| CommitsLeft {
                count,
                commits: vec![("0123456789abcdef".into(), format!("0123456 {subject}"))],
                tips: Vec::new(),
            };
            let long = "GEN-5908: keep the sensor fusion diagnostic within its interval ".repeat(4);
            let answers = [
                Ok(CommitsLeft::default()),
                Ok(left(1, "fix")),
                Ok(left(10_000, &long)),
                Err("more than 200 of them".to_string()),
            ];
            let hash = head_hash(&repo);
            for answer in answers {
                for question in 0..4 {
                    let (send, read) = crossbeam_channel::bounded(1);
                    let left = LeftRead::answered_by(read);
                    let two = vec!["one".to_string(), "two".to_string()];
                    let (modal, button) = match question {
                        0 => (
                            PromptModal::DeleteAllBranchesConfirm {
                                commit_hash: hash.clone(),
                                branches: two,
                                force: false,
                                left,
                            },
                            "Delete All (2 branches)",
                        ),
                        1 => (
                            PromptModal::DeleteAllTagsConfirm {
                                remotes_said: String::new(),
                                commit_hash: hash.clone(),
                                tags: two,
                                left,
                            },
                            "Delete All (2 tags)",
                        ),
                        2 => (
                            PromptModal::RemoveRemoteConfirm {
                                name: "origin".into(),
                                left,
                            },
                            "Remove 'origin'",
                        ),
                        _ => (
                            PromptModal::DestructiveConfirm {
                                action: d.app.delete_tags(vec!["one".into()]),
                                read: GuardRead::Names(left),
                            },
                            "Delete tag",
                        ),
                    };
                    d.app.prompt_modal = Some(modal);
                    d.settle_until_still();
                    let at = |d: &Driver| d.target(button).expect("the button");
                    let before = at(&d);
                    send.send(answer.clone()).expect("the read waits");
                    for frame in 0..4 {
                        d.step(Vec::new());
                        assert_eq!(before, at(&d), "{button}, frame {frame}: {answer:?}");
                    }
                    assert!(!d.has_text_starting_with("Looking for commits in no other"));
                    let problems = d.layout_problems();
                    assert!(problems.is_empty(), "{problems:#?}");
                    d.key(Key::Escape, Modifiers::NONE);
                    d.settle();
                }
            }
        }
    );
}

/// DOMANDE-8: *Commits on your local branches will not be affected*, and nothing of the others.
#[test]
#[allow(non_snake_case)]
fn remote_remove__e2e_says_the_commits_only_its_branches_have() {
    run_isolated!(
        "remote_remove__e2e_says_the_commits_only_its_branches_have",
        |area| {
            let repo = fixture_repo(area);
            let origin = area.join("origin");
            git(
                area,
                &[
                    "clone",
                    "-q",
                    repo.to_str().unwrap(),
                    origin.to_str().unwrap(),
                ],
            );
            git(&origin, &["config", "user.name", "Them"]);
            git(&origin, &["config", "user.email", "them@example.invalid"]);
            commit(&origin, "t.txt", "only on the server");
            git(
                &repo,
                &["remote", "add", "origin", origin.to_str().unwrap()],
            );
            git(&repo, &["fetch", "-q", "origin"]);
            let mut d = Driver::open(&repo);
            d.app.open_remove_remote("origin");
            d.run_until("what goes to be read", |app| {
                matches!(&app.prompt_modal, Some(PromptModal::RemoveRemoteConfirm { left, .. }) if !left.waits())
            });
            d.settle();
            assert!(
                d.has_text_containing("only on the server"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// SUBMODULE-1 and 4: the commit an update leaves, and what goes with the clone.
#[test]
#[allow(non_snake_case)]
fn submodule_update__e2e_says_the_commit_it_leaves_and_the_deletion_names_it() {
    run_isolated!(
        "submodule_update__e2e_says_the_commit_it_leaves_and_the_deletion_names_it",
        |area| {
            let f = submodule_fixture(area);
            let lib = f.parent.join("deps/lib");
            git(&lib, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&lib, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&lib, &["checkout", "-q", "--detach"]);
            let fix = commit(&lib, "fix.txt", "fix the parser");
            let mut d = Driver::open(&f.parent);
            d.settle();
            let root = d.app.repo_root.clone();
            d.app.update_submodule(&root, "deps/lib".into(), false);
            d.run_until("the update", |app| app.local_jobs_pending == 0);
            let status = status_text(&d.app);
            assert!(
                status.starts_with(
                    "Submodule 'deps/lib' is at its recorded commit. In submodule 'deps/lib', 1 commit \
                     is on no branch now, "
                ),
                "{status}"
            );
            assert!(status.contains(&fix[..7]), "{status}");
            d.app.open_delete_submodule("deps/lib");
            d.run_until("what it holds", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                d.has_text_containing("Only it has 1 commit on none of its remotes ("),
                "{:?}",
                d.visible_labels()
            );
            let send = format!("push origin {}:refs/heads/kept-{}", &fix[..12], &fix[..10]);
            assert!(d.has_text_containing(&send), "{:?}", d.visible_labels());
        }
    );
}
