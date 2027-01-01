//! While a merge, a rebase, a cherry-pick, a revert or a patch is stopped, what would end it or
//! start another one is off and says why (decision D32); and what *Skip*, *Continue* and *Abort*
//! say is what they do.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

fn operation(app: &CtrlGitApp) -> Option<&str> {
    app.repo_state.as_ref()?.operation.as_deref()
}

fn quiet(app: &CtrlGitApp) -> bool {
    app.reads_pending == 0 && jobs_and_their_refresh_done(app) && !app.git_action_running()
}

/// `main` with three commits (`one.txt`, `two.txt`, `three.txt`) over a `base.txt`.
fn three_commits(area: &Path) -> PathBuf {
    let repo = area.join("three");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "t"]);
    git(&repo, &["config", "user.email", "t@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    for name in ["base", "one", "two", "three"] {
        commit(&repo, name);
    }
    repo
}

fn commit(repo: &Path, name: &str) {
    let file = format!("{name}.txt");
    fs::write(repo.join(&file), format!("{name}\n")).unwrap();
    git(repo, &["add", &file]);
    git(repo, &["commit", "-q", "-m", name]);
}

/// [`three_commits`], a rebase stopped to edit `one`.
fn stopped_to_edit(area: &Path) -> PathBuf {
    let repo = three_commits(area);
    let out = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["rebase", "-i", "HEAD~3"])
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak -e 1s/^pick/edit/")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    fs::write(repo.join("notes.txt"), "a change of its own\n").unwrap();
    repo
}

fn on_the_working_tree(d: &mut Driver) {
    d.app.selected_hashes = ["WORKTREE".to_string()].into_iter().collect();
    d.settle();
}

fn subjects(repo: &Path) -> String {
    git_stdout(repo, &["log", "--format=%s"])
        .trim()
        .replace('\n', " ")
}

#[test]
fn operation_banner__e2e_what_would_end_a_merge_is_off_with_the_reason() {
    run_isolated!(
        "operation_banner__e2e_what_would_end_a_merge_is_off_with_the_reason",
        |area| {
            let repo = merge_conflict_repo(area);
            fs::write(repo.join("conflict.txt"), "before\nboth\nafter\n").unwrap();
            git(&repo, &["add", "conflict.txt"]);
            fs::write(repo.join("mine.txt"), "mine\n").unwrap();
            let mut d = Driver::open(&repo);
            d.run_until("the merge", |app| operation(app) == Some("merge"));
            d.settle();
            // The toolbar's *Stash*, dimmed: its reason is its description.
            assert!(
                d.has("A merge is in progress: Continue or Abort it first, then stash"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Stash");
            assert_eq!(git_stdout(&repo, &["stash", "list"]), "");
            let context = d.app.palette_context();
            for command in [
                PaletteCommand::StashSave,
                PaletteCommand::StashStaged,
                PaletteCommand::MergeIntoCurrent,
                PaletteCommand::RebaseCurrentOnto,
                PaletteCommand::AmendLastCommit,
            ] {
                assert_eq!(
                    command.unavailable(&context),
                    Some("Finish or abort the operation in progress first"),
                    "{command:?}"
                );
            }
            let remote = PaletteContext {
                has_remotes: true,
                has_upstream: true,
                ..context
            };
            for command in [PaletteCommand::Pull, PaletteCommand::PullFrom] {
                assert!(command.unavailable(&remote).is_some(), "{command:?}");
            }
            // The commit's own menu, from its row.
            let head = head_hash(&repo);
            let row = d
                .commit_row(&head[..7], "current change")
                .expect("the row of HEAD");
            d.click_with(row, PointerButton::Secondary);
            for label in [
                "Create fixup! Commit for This",
                "Create squash! Commit for This...",
                "Revert 1 commit(s)",
                "Cherry-Pick 1 commit(s)...",
                "Reset 'main' to Here",
            ] {
                let shown = d
                    .visible_labels()
                    .into_iter()
                    .find(|shown| shown.ends_with(label))
                    .unwrap_or_else(|| panic!("{label}: {:?}", d.visible_labels()));
                assert_eq!(d.enabled(&shown), Some(false), "{label}");
            }
            d.key(Key::Escape, Modifiers::default());
            // The double of the toolbar's button, reached from code: refused, the merge there.
            d.app.quick_stash();
            d.run_until("the refusal", |app| {
                status_text(app).contains("Continue or Abort it first, then stash") && quiet(app)
            });
            assert!(repo.join(".git/MERGE_HEAD").exists());
            assert_eq!(git_stdout(&repo, &["stash", "list"]), "");
            // Unstage All takes the files out of the index, and the merge stays.
            d.app.execute_palette_command(PaletteCommand::UnstageAll);
            d.run_until("unstaged", |app| {
                status_text(app).contains("nstaged") && quiet(app)
            });
            assert!(repo.join(".git/MERGE_HEAD").exists());
            assert_eq!(operation(&d.app), Some("merge"));
            assert_eq!(git_stdout(&repo, &["diff", "--cached", "--name-only"]), "");
        }
    );
}

/// The same entries with nothing in progress: on.
#[test]
fn operation_banner__e2e_with_nothing_in_progress_the_same_entries_run() {
    run_isolated!(
        "operation_banner__e2e_with_nothing_in_progress_the_same_entries_run",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["add", "-A"]);
            let mut d = Driver::open(&repo);
            d.settle();
            let context = d.app.palette_context();
            for command in [
                PaletteCommand::StashSave,
                PaletteCommand::StashStaged,
                PaletteCommand::AmendLastCommit,
                PaletteCommand::MergeIntoCurrent,
            ] {
                assert_eq!(command.unavailable(&context), None, "{command:?}");
            }
            d.click_label("Stash");
            d.run_until("the stash", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0) && quiet(app)
            });
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
        }
    );
}

/// *Edit*, *Mixed Reset* to the commit before, a commit for each half, *Continue Rebase*: the way
/// the guide says, all in the window.
#[test]
fn operation_skip__e2e_is_off_at_an_edit_stop_and_the_commit_is_split_there() {
    run_isolated!(
        "operation_skip__e2e_is_off_at_an_edit_stop_and_the_commit_is_split_there",
        |area| {
            let repo = stopped_to_edit(area);
            let stopped = git_stdout(&repo, &["rev-parse", "--short", "HEAD"]);
            let mut d = Driver::open(&repo);
            d.run_until("the stop", |app| operation(app) == Some("rebase"));
            on_the_working_tree(&mut d);
            let skip = format!("Skip commit {}", stopped.trim());
            assert_eq!(d.enabled(&skip), Some(false), "{:?}", d.visible_labels());
            assert_eq!(
                PaletteCommand::SkipCommit.unavailable(&d.app.palette_context()),
                Some("Nothing to skip: this commit is already in the branch. Continue goes on")
            );
            const COMMIT: &str = "Commit staged changes, stay here";
            assert_eq!(d.enabled(COMMIT), Some(false), "nothing staged");
            // The reset of a split, as the commit's menu runs it.
            let before = git_stdout(&repo, &["rev-parse", "HEAD~1"]);
            git(&repo, &["reset", "-q", before.trim()]);
            fs::write(repo.join("half.txt"), "half\n").unwrap();
            git(&repo, &["add", "one.txt"]);
            d.app.refresh_incremental();
            d.run_until("the first half staged", |app| {
                quiet(app)
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.working.staged.len() == 1
                            && r.operation_detail.as_ref().is_some_and(|d| d.commit_split)
                    })
            });
            d.settle();
            assert!(
                d.has_text_starting_with("Commit them first, with "),
                "{:?}",
                d.visible_labels()
            );
            d.app.inspector_state.operation_summary = "one, first half".to_string();
            d.settle();
            d.click_label(COMMIT);
            d.run_until("the first commit", |app| {
                status_text(app).starts_with("Committed: the rebase waits") && quiet(app)
            });
            assert_eq!(operation(&d.app), Some("rebase"));
            git(&repo, &["add", "half.txt"]);
            d.app.refresh_incremental();
            d.run_until("the second half staged", |app| {
                quiet(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.staged.len() == 1)
            });
            d.app.inspector_state.operation_summary = "one, second half".to_string();
            d.settle();
            d.click_label(COMMIT);
            d.run_until("the second commit", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.is_empty())
                    && quiet(app)
            });
            d.click_label("Continue Rebase");
            d.run_until("the end", |app| operation(app).is_none() && quiet(app));
            assert_eq!(
                subjects(&repo),
                "three two one, second half one, first half base"
            );
        }
    );
}

/// The toolbar's *Stash* and the palette's two at an `edit`: the rebase stays, and *Continue* ends it.
#[test]
fn stash_save__e2e_runs_at_an_edit_stop_and_continue_ends_the_rebase() {
    run_isolated!(
        "stash_save__e2e_runs_at_an_edit_stop_and_continue_ends_the_rebase",
        |area| {
            let repo = stopped_to_edit(area);
            fs::write(repo.join("base.txt"), "mine\n").unwrap();
            git(&repo, &["add", "base.txt"]);
            let mut d = Driver::open(&repo);
            d.run_until("the stop", |app| operation(app) == Some("rebase"));
            on_the_working_tree(&mut d);
            let context = d.app.palette_context();
            for command in [PaletteCommand::StashSave, PaletteCommand::StashStaged] {
                assert_eq!(command.unavailable(&context), None, "{command:?}");
            }
            d.click_label("Stash");
            d.run_until("the stash", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0) && quiet(app)
            });
            assert_eq!(operation(&d.app), Some("rebase"));
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
            on_the_working_tree(&mut d);
            d.click_label("Continue Rebase");
            d.run_until("the end", |app| operation(app).is_none() && quiet(app));
            assert_eq!(subjects(&repo), "three two one base");
            git(&repo, &["stash", "pop", "-q"]);
            assert_eq!(fs::read_to_string(repo.join("base.txt")).unwrap(), "mine\n");
        }
    );
}

#[test]
fn operation_abort__e2e_the_question_names_the_commits_made_at_the_stop() {
    run_isolated!(
        "operation_abort__e2e_the_question_names_the_commits_made_at_the_stop",
        |area| {
            let repo = stopped_to_edit(area);
            commit(&repo, "mine");
            let mine = git_stdout(&repo, &["rev-parse", "--short", "HEAD"]);
            let mut d = Driver::open(&repo);
            d.run_until("the stop", |app| operation(app) == Some("rebase"));
            on_the_working_tree(&mut d);
            d.click_label("Abort Rebase");
            d.run_until("the read", |app| app.reads_pending == 0);
            d.settle();
            let said = d.visible_labels().join("\n");
            assert!(
                said.contains("1 commit made during the rebase, beside those it replayed, goes off the branch too")
                    && said.contains(&format!("{} mine", mine.trim())),
                "{said}"
            );
            d.click_label("Abort rebase");
            d.run_until("aborted", |app| operation(app).is_none() && quiet(app));
            assert_eq!(subjects(&repo), "three two one base");
        }
    );
}

/// *Discard All* at a conflict of a rebase, then *Continue Rebase*: the commit would be left out
/// with no word (DOMANDE-3).
#[test]
fn operation_continue_operation__e2e_with_nothing_staged_asks_before_leaving_the_commit_out() {
    run_isolated!(
        "operation_continue_operation__e2e_with_nothing_staged_asks_before_leaving_the_commit_out",
        |area| {
            let repo = merge_conflict_repo(area);
            git(&repo, &["merge", "--abort"]);
            let incoming = git_stdout(&repo, &["for-each-ref", "--format=%(refname:short)"]);
            let other = incoming.lines().find(|name| *name != "main").unwrap();
            assert!(!git_output_ok(&repo, &["rebase", other]));
            git(&repo, &["reset", "-q", "--hard"]);
            fs::write(repo.join("notes.txt"), "a change of its own\n").unwrap();
            let mut d = Driver::open(&repo);
            d.run_until("the stop", |app| operation(app) == Some("rebase"));
            on_the_working_tree(&mut d);
            assert!(
                d.has_text_starting_with("Nothing is staged for commit "),
                "{:?}",
                d.visible_labels()
            );
            let before = head_hash(&repo);
            d.click_label("Continue Rebase");
            d.run_until("the question", |app| app.reads_pending == 0);
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Skip Commit"));
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("leaves it out of the branch. Skip it?"))
            );
            d.click_label("Keep commit");
            d.settle();
            assert_eq!(operation(&d.app), Some("rebase"));
            assert_eq!(head_hash(&repo), before);
        }
    );
}

/// *Abort* when what goes with it can't be read (a filter that fails): said, and still a choice
/// (V5C-5).
#[test]
fn operation_abort__e2e_an_unreadable_working_tree_leaves_the_choice() {
    run_isolated!(
        "operation_abort__e2e_an_unreadable_working_tree_leaves_the_choice",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge", in_merge_with_conflicts);
            on_the_working_tree(&mut d);
            // A filter required for a file changed on disk, which fails.
            fs::write(
                repo.join(".git/info/attributes"),
                "other.dat filter=broken\n",
            )
            .unwrap();
            git(&repo, &["config", "filter.broken.clean", "false"]);
            git(&repo, &["config", "filter.broken.required", "true"]);
            git(
                &repo,
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    "100644",
                    "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391",
                    "other.dat",
                ],
            );
            fs::write(repo.join("other.dat"), "changed\n").unwrap();
            d.click_label("Abort Merge");
            d.run_until("the read", |app| app.reads_pending == 0);
            d.settle();
            let said = d.visible_labels();
            assert!(
                said.iter()
                    .any(|label| label.starts_with("Could not check what goes with it: work")),
                "{said:?}"
            );
            assert!(d.has("Abort merge anyway"), "{said:?}");
            assert!(!d.has("Abort merge"));
        }
    );
}

#[test]
fn patch_apply__e2e_a_patch_git_could_not_apply_is_never_said_resolved() {
    run_isolated!(
        "patch_apply__e2e_a_patch_git_could_not_apply_is_never_said_resolved",
        |area| {
            let repo = three_commits(area);
            git(&repo, &["checkout", "-q", "-b", "side"]);
            fs::write(repo.join("base.txt"), "base\nthe fix\n").unwrap();
            git(&repo, &["commit", "-q", "-am", "the fix"]);
            let patch = git_stdout(&repo, &["format-patch", "-1", "--stdout"]);
            fs::write(area.join("fix.patch"), patch).unwrap();
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("base.txt"), "something else\n").unwrap();
            git(&repo, &["commit", "-q", "-am", "another line"]);
            let file = area.join("fix.patch");
            assert!(!git_output_ok(&repo, &["am", file.to_str().unwrap()]));
            fs::write(repo.join("notes.txt"), "a change of its own\n").unwrap();
            let mut d = Driver::open(&repo);
            d.run_until("the patch", |app| operation(app) == Some("am"));
            on_the_working_tree(&mut d);
            let resolved = |d: &Driver| {
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("onflicts resolved"))
            };
            assert!(
                d.has_text_starting_with("Nothing of this patch is staged"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!resolved(&d), "{:?}", d.visible_labels());
            // Work of the user's staged: said for what *Continue* does with it.
            fs::write(repo.join("mine.txt"), "mine\n").unwrap();
            git(&repo, &["add", "mine.txt"]);
            d.app.refresh_incremental();
            d.run_until("staged", |app| {
                quiet(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.staged.len() == 1)
            });
            d.settle();
            assert!(
                d.has_text_starting_with("No conflict is left. Continue Patch commits"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!resolved(&d), "{:?}", d.visible_labels());
        }
    );
}

/// [`three_commits`] and a rebase of the last two onto another branch, git made to exit by a filter
/// in the step that writes `two.txt` (`edit`: the todo list's `sed`): what *Cancel* leaves.
fn cut_in_the_second(area: &Path, edit: &str) -> PathBuf {
    let repo = three_commits(area);
    git(&repo, &["branch", "topic"]);
    git(&repo, &["checkout", "-q", "-b", "other", "HEAD~3"]);
    commit(&repo, "elsewhere");
    git(&repo, &["checkout", "-q", "topic"]);
    fs::write(repo.join(".git/info/attributes"), "two.txt filter=held\n").unwrap();
    git(&repo, &["config", "filter.held.clean", "cat"]);
    git(&repo, &["config", "filter.held.required", "true"]);
    git(&repo, &["config", "filter.held.smudge", "false"]);
    let out = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["rebase", "-i", "other"])
        .env("GIT_SEQUENCE_EDITOR", edit)
        .output()
        .unwrap();
    assert!(!out.status.success(), "it was to stop");
    git(&repo, &["config", "--remove-section", "filter.held"]);
    fs::remove_file(repo.join(".git/info/attributes")).unwrap();
    // As *Discard all* leaves it.
    git(&repo, &["reset", "-q", "--hard"]);
    git(&repo, &["clean", "-fdq"]);
    fs::write(repo.join("notes.txt"), "a change of its own\n").unwrap();
    repo
}

/// REBASE-2: the panel said *All conflicts resolved*, and *Continue Rebase* left the commit out.
#[test]
fn operation_continue_operation__e2e_a_commit_git_was_stopped_in_is_said_and_applied_again() {
    run_isolated!(
        "operation_continue_operation__e2e_a_commit_git_was_stopped_in_is_said_and_applied_again",
        |area| {
            let repo = cut_in_the_second(area, "true");
            let two = git_stdout(&repo, &["rev-parse", "--short", "topic~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.run_until("the rebase", |app| operation(app) == Some("rebase"));
            on_the_working_tree(&mut d);
            let labels = d.visible_labels();
            assert!(
                d.has_text_starting_with(&format!(
                    "Git was stopped while it was applying commit {two}"
                )),
                "{labels:?}"
            );
            assert!(
                !d.has_text_starting_with("\u{E182} All conflicts resolved"),
                "{labels:?}"
            );

            // Its message is its own: none to write.
            assert_eq!(d.enabled("Continue Rebase"), Some(true), "{labels:?}");
            // With a part of it staged too: *Continue commits them*, it said, and refused.
            fs::write(repo.join("part.txt"), "part\n").unwrap();
            git(&repo, &["add", "part.txt"]);
            d.app.refresh_incremental();
            d.run_until("the file staged", |app| {
                quiet(app) && (app.repo_state.as_ref()).is_some_and(|r| r.working.staged.len() == 1)
            });
            d.settle();
            assert!(
                d.has_text_starting_with(&format!(
                    "Git was stopped while it was applying commit {two}"
                )),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.enabled("Continue Rebase"), Some(true));
            git(&repo, &["reset", "-q"]);
            fs::remove_file(repo.join("part.txt")).unwrap();
            d.app.refresh_incremental();
            d.run_until("the file gone", |app| {
                quiet(app) && (app.repo_state.as_ref()).is_some_and(|r| r.working.staged.is_empty())
            });
            d.settle();
            d.click_label("Continue Rebase");
            d.run_until("the end", |app| quiet(app) && operation(app).is_none());
            assert_eq!(subjects(&repo), "three two one elsewhere base");
        }
    );
}

/// In a `squash` it can't be done again for sure: only *Abort* is there, and says so.
#[test]
fn operation_continue_operation__e2e_is_off_where_a_rebase_cannot_go_on() {
    run_isolated!(
        "operation_continue_operation__e2e_is_off_where_a_rebase_cannot_go_on",
        |area| {
            let repo = cut_in_the_second(area, "sed -i.bak 2s/^pick/squash/");
            let mut d = Driver::open(&repo);
            d.run_until("the rebase", |app| operation(app) == Some("rebase"));
            on_the_working_tree(&mut d);
            assert!(
                d.has_text_starting_with("Git was stopped in the middle of a 'squash' step"),
                "{:?}",
                d.visible_labels()
            );
            d.app.inspector_state.operation_summary = "a title".to_string();
            d.settle();
            assert_eq!(d.enabled("Continue Rebase"), Some(false));
            assert_eq!(d.enabled("Continue Rebase…"), Some(false), "the bar's");
            assert_eq!(d.enabled("Abort Rebase"), Some(true));
            assert_eq!(
                crate::modals::command_palette::PaletteCommand::ContinueOperation
                    .unavailable(&d.app.palette_context()),
                Some(crate::inspector::operation_panel::NOTHING_TO_CONTINUE)
            );
        }
    );
}

/// A merge git had made, stopped as it put the changes back: the panel says it, and ends it with no other
/// commit and no message to write.
#[test]
fn operation_continue_operation__e2e_a_merge_git_had_made_is_ended() {
    run_isolated!(
        "operation_continue_operation__e2e_a_merge_git_had_made_is_ended",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "."]);
            git(&repo, &["checkout", "-q", "-b", "side"]);
            fs::write(repo.join("side.txt"), "side\n").unwrap();
            git(&repo, &["add", "side.txt"]);
            git(&repo, &["commit", "-qm", "side"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["merge", "-q", "--no-ff", "-m", "merged", "side"]);
            let merged = git_stdout(&repo, &["rev-parse", "HEAD"]);
            let side = git_stdout(&repo, &["rev-parse", "side"]);
            fs::write(repo.join(".git/MERGE_HEAD"), side).unwrap();
            fs::write(repo.join(".git/MERGE_MSG"), "merged\n").unwrap();
            fs::write(repo.join("a.txt"), "MINE\n").unwrap();
            let stash = git_stdout(&repo, &["stash", "create"]);
            git(&repo, &["checkout", "-q", "--", "a.txt"]);
            git(&repo, &["update-ref", "MERGE_AUTOSTASH", stash.trim()]);
            fs::write(repo.join("scratch.txt"), "untracked\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("the merge", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.operation.is_some())
            });
            d.settle();
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.contains("Git had already done this merge")),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.enabled("Abort Merge"), Some(false));
            d.click_label("End Merge");
            d.run_until("the end", |app| {
                jobs_and_their_refresh_done(app)
                    && !app.git_action_running()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.operation.is_none())
            });
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), merged);
            assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "MINE\n");
            assert_eq!(git_stdout(&repo, &["stash", "list"]), "");
        }
    );
}

/// [`three_commits`], a rebase begun in a terminal with `list`, stopped at its first line that stops.
fn terminals_rebase(area: &Path, onto: &str, list: &str) -> PathBuf {
    let repo = three_commits(area);
    if onto != "HEAD" {
        git(&repo, &["branch", "other", "HEAD~1"]);
        git(&repo, &["checkout", "-q", "other"]);
        fs::write(repo.join("three.txt"), "another\n").unwrap();
        git(&repo, &["add", "three.txt"]);
        git(&repo, &["commit", "-q", "-m", "another"]);
    }
    let picked = head_hash(&repo);
    let file = area.join("the-list");
    fs::write(&file, list.replace("PICKED", &picked)).unwrap();
    let editor = format!("cp '{}'", file.display().to_string().replace('\\', "/"));
    let _ = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["rebase", "-i", onto])
        .env("GIT_SEQUENCE_EDITOR", editor)
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    assert!(repo.join(".git/rebase-merge").exists());
    fs::write(repo.join("notes.txt"), "a change of its own\n").unwrap();
    repo
}

const RUN_THEM: &str = "Run the Commands of This Rebase?";

/// *Continue Rebase* of the bar over the graph and of the palette: the question, *Cancel* and `Esc`
/// run nothing, the answer runs them, and the next stop goes on without a question.
#[test]
fn operation_continue_operation__e2e_the_commands_of_a_terminals_rebase_are_shown_and_asked_about()
{
    run_isolated!(
        "operation_continue_operation__e2e_the_commands_of_a_terminals_rebase_are_shown_and_asked_about",
        |area| {
            let command = "echo a >> .git/ran";
            let repo = terminals_rebase(
                area,
                "HEAD",
                &format!("break\nexec {command}\nbreak\nexec {command}\n"),
            );
            let ran = || fs::read_to_string(repo.join(".git/ran")).unwrap_or_default();
            let mut d = Driver::open(&repo);
            d.run_until("the rebase", |app| operation(app) == Some("rebase"));
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "nothing asked when it opens");

            for how in ["the bar", "the palette"] {
                if how == "the bar" {
                    d.click_label("Continue Rebase");
                } else {
                    d.app
                        .execute_palette_command(PaletteCommand::ContinueOperation);
                }
                d.run_until("the question", |app| {
                    app.prompt_modal.is_some() && quiet(app)
                });
                d.settle();
                assert!(d.has(RUN_THEM), "{how}: {:?}", d.visible_labels());
                assert!(
                    d.has(&format!("exec, 2 times   {command}")),
                    "{how}: {:?}",
                    d.visible_labels()
                );
                assert!(
                    status_text(&d.app).starts_with("Nothing was continued: "),
                    "{how}: {}",
                    status_text(&d.app)
                );
                if how == "the bar" {
                    d.click_label("Cancel");
                } else {
                    d.key(Key::Escape, Modifiers::default());
                }
                d.settle();
                assert!(d.app.prompt_modal.is_none(), "{how}");
                assert_eq!(ran(), "", "{how}");
                assert_eq!(operation(&d.app), Some("rebase"), "{how}");
            }

            d.click_label("Continue Rebase");
            d.run_until("the question", |app| {
                app.prompt_modal.is_some() && quiet(app)
            });
            d.settle();
            d.click_label("Run them and continue");
            d.run_until("the next stop", |app| {
                quiet(app) && status_text(app).contains("completed")
            });
            assert_eq!(ran(), "a\n");
            d.settle();
            d.click_label("Continue Rebase");
            d.run_until("the end", |app| quiet(app) && operation(app).is_none());
            assert!(d.app.prompt_modal.is_none(), "asked once");
            assert_eq!(ran(), "a\na\n");
        }
    );
}

/// *Skip commit* asks after its own question, and throws nothing away before the answer.
#[test]
fn operation_skip__e2e_the_commands_of_the_steps_left_are_asked_about() {
    run_isolated!(
        "operation_skip__e2e_the_commands_of_the_steps_left_are_asked_about",
        |area| {
            let repo = terminals_rebase(area, "main", "pick PICKED\nexec echo a >> .git/ran\n");
            let mut d = Driver::open(&repo);
            d.run_until("the rebase", |app| operation(app) == Some("rebase"));
            d.settle();
            d.app.execute_palette_command(PaletteCommand::SkipCommit);
            d.run_until("what goes is read", |app| {
                quiet(app)
                    && app
                        .prompt_modal
                        .as_ref()
                        .is_some_and(|m| prompt_modal::guard_read_of(m).is_some())
            });
            d.settle();
            d.click_label("Skip commit");
            d.run_until("the question", |app| {
                matches!(app.prompt_modal, Some(PromptModal::RunCommandsAhead { .. })) && quiet(app)
            });
            d.settle();
            assert!(!repo.join(".git/ran").exists());
            assert!(
                fs::read_to_string(repo.join("three.txt"))
                    .unwrap()
                    .contains("<<<<<<<"),
                "the conflict is still there"
            );
            d.click_label("Run them and skip");
            d.run_until("the end", |app| quiet(app) && operation(app).is_none());
            assert_eq!(fs::read_to_string(repo.join(".git/ran")).unwrap(), "a\n");
        }
    );
}

/// The message typed in the panel is still there after *Cancel*.
#[test]
fn operation_continue_operation__e2e_cancel_keeps_the_message_typed_in_the_panel() {
    run_isolated!(
        "operation_continue_operation__e2e_cancel_keeps_the_message_typed_in_the_panel",
        |area| {
            let repo = terminals_rebase(area, "main", "pick PICKED\nexec echo a >> .git/ran\n");
            fs::write(repo.join("three.txt"), "both\n").unwrap();
            git(&repo, &["add", "three.txt"]);
            let mut d = Driver::open(&repo);
            d.run_until("the rebase", |app| operation(app) == Some("rebase"));
            on_the_working_tree(&mut d);
            d.app.inspector_state.operation_summary = "typed".to_string();
            d.app.inspector_state.operation_description = "and more".to_string();
            d.settle();
            d.app
                .execute_palette_command(PaletteCommand::ContinueOperation);
            d.run_until("the question", |app| {
                app.prompt_modal.is_some() && quiet(app)
            });
            d.settle();
            d.click_label("Cancel");
            d.settle();
            assert_eq!(d.app.inspector_state.operation_summary, "typed");
            assert_eq!(d.app.inspector_state.operation_description, "and more");
            d.app
                .execute_palette_command(PaletteCommand::ContinueOperation);
            d.run_until("the question", |app| {
                app.prompt_modal.is_some() && quiet(app)
            });
            d.settle();
            d.click_label("Run them and continue");
            d.run_until("the end", |app| quiet(app) && operation(app).is_none());
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%B"]).trim(),
                "typed\n\nand more"
            );
        }
    );
}

/// A command is shown to its end, whatever its length; and a *Continue* refused in a repository left
/// meanwhile opens no question later, over another action.
#[test]
fn operation_continue_operation__e2e_the_question_is_whole_and_about_the_action_just_asked() {
    run_isolated!(
        "operation_continue_operation__e2e_the_question_is_whole_and_about_the_action_just_asked",
        |area| {
            let command = format!("true {}; echo a >> .git/ran", "x".repeat(3000));
            let repo = terminals_rebase(area, "HEAD", &format!("break\nexec {command}\n"));
            let other = area.join("other");
            fs::create_dir_all(&other).unwrap();
            // The name the app opens it by: the temporary folder may be a link, or have a short one.
            let other =
                ctrlgit_core::git::discover::canonical_path(&three_commits(&other)).unwrap();
            // Trusted, it opens at once: looked at first, it would wait for the question to close.
            let key =
                ctrlgit_core::trust::trust_key(other.to_str().unwrap()).expect("a repository");
            let config = CtrlGitConfig {
                trusted_repositories: vec![key],
                ..test_config()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.run_until("the rebase", |app| operation(app) == Some("rebase"));
            d.settle();
            d.app
                .execute_palette_command(PaletteCommand::ContinueOperation);
            d.run_until("the question", |app| {
                app.prompt_modal.is_some() && quiet(app)
            });
            d.settle();
            // Longer than what shows at once: the list scrolls.
            let whole = format!("exec   {command}");
            assert!(d.texts.iter().any(|hit| hit.text == whole));
            d.key(Key::Escape, Modifiers::default());
            d.settle();

            d.app
                .execute_palette_command(PaletteCommand::ContinueOperation);
            d.app.open_repository(other.display().to_string());
            assert_eq!(d.app.repo_root, other.display().to_string());
            d.run_until("the other repository", |app| {
                app.repo_root == other.display().to_string()
                    && app.repo_state.is_some()
                    && app.git_actions.is_empty()
            });
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert!(d.app.commands_to_ask.lock().unwrap().is_empty());
            assert!(!repo.join(".git/ran").exists());
        }
    );
}

/// The changes became unreadable while the question was open: its answer runs nothing, and says why.
#[test]
fn operation_continue_operation__e2e_the_answer_runs_nothing_once_the_changes_cannot_be_read() {
    run_isolated!(
        "operation_continue_operation__e2e_the_answer_runs_nothing_once_the_changes_cannot_be_read",
        |area| {
            let repo = terminals_rebase(area, "HEAD", "break\nexec echo a >> .git/ran\n");
            let mut d = Driver::open(&repo);
            d.run_until("the rebase", |app| operation(app) == Some("rebase"));
            d.settle();
            d.click_label("Continue Rebase");
            d.run_until("the question", |app| {
                app.prompt_modal.is_some() && quiet(app)
            });
            fs::write(repo.join(".git/index"), "not an index\n").unwrap();
            d.app.refresh_incremental();
            d.run_until("the failed read", |app| {
                let repo = app.repo_state.as_ref();
                repo.is_some_and(|repo| {
                    repo.unread(ctrlgit_core::types::RepoPart::Changes)
                        .is_some()
                })
            });
            d.settle();
            assert!(d.has(RUN_THEM), "{:?}", d.visible_labels());
            d.click_label("Run them and continue");
            d.settle();
            assert!(!d.app.git_action_running());
            let said = status_text(&d.app);
            assert!(said.starts_with("Not now: the changes"), "{said}");
            assert!(!repo.join(".git/ran").exists());
        }
    );
}

/// A file fixed after a command that failed, and not staged: git goes on over none, so nothing is asked
/// about the commands first. *Run them and continue* went on with nothing.
#[test]
fn operation_continue_operation__e2e_no_command_is_asked_about_when_nothing_can_go_on() {
    run_isolated!(
        "operation_continue_operation__e2e_no_command_is_asked_about_when_nothing_can_go_on",
        |area| {
            let repo = terminals_rebase(area, "HEAD", "exec false\nexec echo a >> .git/ran\n");
            let file = fs::read_dir(&repo)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|e| e == "txt") && !p.ends_with("notes.txt"))
                .unwrap();
            fs::write(&file, "fixed\n").unwrap();
            let mut d = Driver::open(&repo);
            d.run_until("the rebase", |app| operation(app) == Some("rebase"));
            d.settle();
            d.app
                .execute_palette_command(PaletteCommand::ContinueOperation);
            d.run_until("an answer", quiet);
            d.settle();
            assert!(!d.has(RUN_THEM), "{:?}", d.visible_labels());
            let said = status_text(&d.app);
            assert!(said.contains("files are changed and not staged"), "{said}");
            assert!(!repo.join(".git/ran").exists());
        }
    );
}

/// Git is stopped in a hook of a commit in ISO-8859-1, and the rebase goes on with no message typed: the
/// commit says what it said, in its encoding. An accent came out as a mark of what can't be read.
#[cfg(unix)]
#[test]
fn operation_continue_operation__e2e_a_message_in_another_encoding_stays_after_git_was_killed() {
    run_isolated!(
        "operation_continue_operation__e2e_a_message_in_another_encoding_stays_after_git_was_killed",
        |area| {
            use std::io::Write;
            use std::os::unix::fs::PermissionsExt;
            let repo = three_commits(area);
            git(&repo, &["config", "i18n.commitEncoding", "ISO-8859-1"]);
            // What git prints is in another one: the commit is not.
            git(&repo, &["config", "i18n.logOutputEncoding", "UTF-8"]);
            git(&repo, &["checkout", "-qb", "topic", "HEAD~1"]);
            fs::write(repo.join("new.txt"), "new\n").unwrap();
            git(&repo, &["add", "new.txt"]);
            let mut commit = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["commit", "-qF", "-"])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            commit
                .stdin
                .take()
                .unwrap()
                .write_all(b"caf\xe9\n")
                .unwrap();
            assert!(commit.wait().unwrap().success());
            assert_eq!(
                git_stdout(
                    &repo,
                    &[
                        "-c",
                        "i18n.logOutputEncoding=UTF-8",
                        "log",
                        "-1",
                        "--format=%s"
                    ]
                )
                .trim(),
                "caf\u{e9}"
            );
            let other = git_stdout(&repo, &["rev-parse", "main"]).trim().to_string();
            let hook = repo.join(".git/hooks/prepare-commit-msg");
            fs::create_dir_all(hook.parent().unwrap()).unwrap();
            fs::write(
                &hook,
                "#!/bin/sh\n[ -e .git/once ] && exit 0\ntouch .git/once\nkill -9 $PPID\n",
            )
            .unwrap();
            fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
            let _ = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["rebase", &other])
                .output()
                .unwrap();
            assert!(repo.join(".git/rebase-merge").exists());
            for lock in ["index.lock", "HEAD.lock"] {
                let _ = fs::remove_file(repo.join(".git").join(lock));
            }
            fs::write(repo.join("notes.txt"), "a change of its own\n").unwrap();
            let key = ctrlgit_core::trust::trust_key(repo.to_str().unwrap()).unwrap();
            let mut d = Driver::open_with_config(
                &repo,
                CtrlGitConfig {
                    trusted_repositories: vec![key],
                    ..test_config()
                },
            );
            d.run_until("the rebase", |app| operation(app) == Some("rebase"));
            d.settle();
            d.app
                .execute_palette_command(PaletteCommand::ContinueOperation);
            d.run_until("the end", quiet);
            d.settle();
            let said = git_stdout(
                &repo,
                &[
                    "-c",
                    "i18n.logOutputEncoding=UTF-8",
                    "log",
                    "-1",
                    "--format=%s",
                ],
            );
            assert_eq!(
                (operation(&d.app), said.trim()),
                (None, "caf\u{e9}"),
                "STATUS {}",
                status_text(&d.app)
            );
        }
    );
}
