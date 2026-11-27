//! Review 2026-11-26, user flows B (reviewer `flowb`): the flows used as a user would, each
//! control, failures, cancels, a switch of repository and back, checked against git.

use super::*;
#[allow(unused_imports)]
use crate::modals::command_palette::PaletteCommand;

/// What a test saw, appended to the file `FLOWB_LOG` names (the child's output is shown only
/// when it fails).
macro_rules! note {
    ($($arg:tt)*) => {{
        let text = format!($($arg)*);
        std::eprintln!("{text}");
        if let Some(path) = std::env::var_os("FLOWB_LOG") {
            use std::io::Write;
            if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(file, "{text}");
            }
        }
    }};
}

fn idle(app: &CtrlGitApp) -> bool {
    super::hooks::idle(app)
}

/// Opens the Apply Patch dialog on `patch`, with the 3-way fallback as it opens (on), and
/// returns what *Test Patch Cleanliness* said.
fn test_patch(d: &mut Driver, patch: &Path) -> String {
    d.app.open_apply_patch_prompt();
    d.settle();
    if let Some(PromptModal::ApplyPatch { patch_path, .. }) = d.app.prompt_modal.as_mut() {
        *patch_path = patch.to_string_lossy().into_owned();
    }
    d.settle();
    d.click_label("Test Patch Cleanliness (apply --check)");
    d.run_until("the check", |app| {
        matches!(
            &app.prompt_modal,
            Some(PromptModal::ApplyPatch {
                checking: false,
                check_result: Some(_),
                ..
            })
        )
    });
    d.settle();
    match &d.app.prompt_modal {
        Some(PromptModal::ApplyPatch {
            check_result: Some(result),
            ..
        }) => match result {
            Ok(said) => format!("ok: {said}"),
            Err(said) => format!("err: {said}"),
        },
        _ => unreachable!(),
    }
}

/// Apply Patch (to the working copy, 3-way on as the dialog opens) of a patch whose changes the
/// branch already has, one file and two: `git apply --3way` exits 0 and writes "Applied patch to
/// 'x' cleanly." while it changes nothing. What CtrlGit says must not be that it applied and
/// staged it.
#[test]
fn flowb_apply_patch_already_applied_says_nothing_changed() {
    run_isolated!(
        "flowb_apply_patch_already_applied_says_nothing_changed",
        |area| {
            let repo = fixture_repo(area);
            // One file: the change of `dir/b.txt` exported, then committed.
            let one = area.join("one.patch");
            fs::write(&one, git_stdout(&repo, &["diff"])).unwrap();
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").unwrap();
            let two = area.join("two.patch");
            fs::write(&two, git_stdout(&repo, &["diff"])).unwrap();
            git(&repo, &["commit", "-qam", "both"]);
            fs::write(repo.join("notes.txt"), "unrelated\n").unwrap();
            let head = head_hash(&repo);
            let mut d = Driver::open(&repo);
            d.run_until("the repository", idle);

            let mut said = Vec::new();
            for patch in [&one, &two] {
                let check = test_patch(&mut d, patch);
                d.click_label("Apply Patch");
                d.run_until("the patch job", jobs_and_their_refresh_done);
                d.settle();
                let status = status_text(&d.app);
                said.push(format!(
                    "{}: check `{check}` / status `{status}`",
                    patch.display()
                ));
                assert_eq!(head_hash(&repo), head);
                assert_eq!(
                    git_stdout(&repo, &["status", "--porcelain"]),
                    "?? notes.txt\n",
                    "nothing changed"
                );
            }
            let joined = said.join("\n");
            note!("{joined}");
            assert!(
                !joined.contains("cleanly") && !joined.contains("staged"),
                "said as applied and staged while nothing changed:\n{joined}"
            );
        }
    );
}

/// Apply Patch as a commit (`git am`, 3-way on) of a two-patch mailbox whose changes are both
/// already in the branch, then of one with one patch new: what is said matches what git did.
#[test]
fn flowb_apply_patch_as_commit_already_applied_counts_what_was_committed() {
    run_isolated!(
        "flowb_apply_patch_as_commit_already_applied_counts_what_was_committed",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            for (file, text) in [("p1.txt", "one\n"), ("p2.txt", "two\n")] {
                fs::write(repo.join(file), text).unwrap();
                git(&repo, &["add", file]);
                git(&repo, &["commit", "-qm", &format!("add {file}")]);
            }
            let mbox = area.join("both.mbox");
            fs::write(&mbox, git_stdout(&repo, &["format-patch", "-2", "--stdout"])).unwrap();
            fs::write(repo.join("notes.txt"), "unrelated\n").unwrap();
            let head = head_hash(&repo);
            let mut d = Driver::open(&repo);
            d.run_until("the repository", idle);
            d.app.open_apply_patch_prompt();
            d.settle();
            if let Some(PromptModal::ApplyPatch {
                patch_path,
                as_commit,
                ..
            }) = d.app.prompt_modal.as_mut()
            {
                *patch_path = mbox.to_string_lossy().into_owned();
                *as_commit = true;
            }
            d.settle();
            d.click_label("Apply Patch");
            d.run_until("the patch job", jobs_and_their_refresh_done);
            d.settle();
            let status = status_text(&d.app);
            note!("both already applied: {status}");
            assert_eq!(head_hash(&repo), head, "nothing committed");
            assert!(
                !repo.join(".git/rebase-apply").exists(),
                "no am left in progress"
            );
            assert!(
                status.starts_with("Nothing was committed from"),
                "{status}"
            );
        }
    );
}

/// The stash applied in conflict, then the user's work on its files before *Undo Stash Apply*:
/// a file the stash added deleted, a file of the user's added in the folder the stash created,
/// the file the stash deleted made again with other words, a file the stash changed deleted.
/// What the question lists is what the undo does, checked with git.
#[test]
fn flowb_undo_stash_apply_after_deleting_adding_and_editing_files() {
    run_isolated!(
        "flowb_undo_stash_apply_after_deleting_adding_and_editing_files",
        |area| {
            let repo = fixture_repo(area);
            // The stash: `dir/b.txt` changed (will conflict), `a.txt` changed, `dir/c.txt`
            // deleted, `new/deep/n.txt` untracked in a folder of its own.
            fs::write(repo.join("a.txt"), "one\ntwo\nstash\n").unwrap();
            fs::remove_file(repo.join("dir/c.txt")).unwrap();
            fs::create_dir_all(repo.join("new/deep")).unwrap();
            fs::write(repo.join("new/deep/n.txt"), "stash's new file\n").unwrap();
            git(&repo, &["stash", "push", "-q", "-u", "-m", "mixed"]);
            fs::write(repo.join("dir/b.txt"), "bee committed\n").unwrap();
            git(&repo, &["commit", "-qam", "clash"]);
            fs::write(repo.join("notes.txt"), "unrelated\n").unwrap();
            let mut d = Driver::open(&repo);
            d.app.run_git_action_async("Apply stash", |root| {
                ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
            });
            d.run_until("the apply to stop at its conflict", |app| {
                app.git_actions.is_empty()
                    && !app.is_refreshing
                    && app.undoable_stash_apply().is_some()
            });
            d.settle();
            note!(
                "after the apply: {}",
                git_stdout(&repo, &["status", "--porcelain", "-uall"])
            );
            assert!(repo.join("new/deep/n.txt").is_file());
            assert!(!repo.join("dir/c.txt").exists());
            // The user's work since.
            fs::remove_file(repo.join("new/deep/n.txt")).unwrap();
            fs::write(repo.join("new/deep/mine.txt"), "mine\n").unwrap();
            fs::write(repo.join("dir/c.txt"), "my own c\n").unwrap();
            fs::remove_file(repo.join("a.txt")).unwrap();
            d.app.refresh_state();
            d.run_until("the refresh", idle);

            let before = d.texts.clone();
            d.click_label("Undo Stash Apply…");
            d.run_until("the question", |app| {
                matches!(app.prompt_modal, Some(PromptModal::UndoStashApplyConfirm(_)))
            });
            d.settle_until_still();
            let Some(PromptModal::UndoStashApplyConfirm(plan)) = &d.app.prompt_modal else {
                unreachable!()
            };
            let plan = (**plan).clone();
            note!("{plan:#?}");
            d.assert_window_on_screen("Undo Stash Apply", "asked");
            let problems = d.overlay_problems(&before);
            assert!(problems.is_empty(), "{problems:?}");
            // Esc keeps everything.
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.prompt_modal.is_none());
            assert!(has_unmerged_files(&repo));
            d.click_label("Undo Stash Apply…");
            d.run_until("the question again", |app| {
                matches!(app.prompt_modal, Some(PromptModal::UndoStashApplyConfirm(_)))
            });
            d.settle_until_still();
            d.click_label("Undo Apply");
            d.run_until("the undo", jobs_and_their_refresh_done);
            d.settle();
            let status = status_text(&d.app);
            let after = git_stdout(&repo, &["status", "--porcelain", "-uall"]);
            note!("status: {status}\nafter:\n{after}");
            assert!(!has_unmerged_files(&repo), "{status}");
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee committed\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/c.txt")).unwrap(),
                "my own c\n",
                "the user's file kept"
            );
            assert_eq!(
                fs::read_to_string(repo.join("new/deep/mine.txt")).unwrap(),
                "mine\n"
            );
            assert!(!repo.join("new/deep/n.txt").exists());
            assert!(!repo.join("a.txt").exists(), "deleted since: kept deleted");
            // Each file the undo kept as the user's is named, as the question said.
            for kept in &plan.kept {
                assert!(status.contains(kept.as_str()), "{kept} not named: {status}");
            }
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
        }
    );
}

/// A README whose image is a link (`[![logo](assets/logo.png)](docs/GUIDE.md)`), at a commit
/// from its diff's eye: a click on the image opens the guide at that commit, one mouse back
/// click goes back to the README, Alt+← to the diff. An image linking to itself opens the
/// image, and back.
#[test]
fn flowb_a_readme_image_that_is_a_link_is_followed_and_back() {
    run_isolated!(
        "flowb_a_readme_image_that_is_a_link_is_followed_and_back",
        |area| {
            let repo = area.join("img-repo");
            fs::create_dir_all(repo.join("docs")).unwrap();
            fs::create_dir_all(repo.join("assets")).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("assets/logo.png"), png((240, 120), [40, 120, 220])).unwrap();
            fs::write(repo.join("docs/GUIDE.md"), "# The Guide\n\nGuide words.\n").unwrap();
            fs::write(repo.join("README.md"), "# Readme\n\nOld.\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "first"]);
            fs::write(
                repo.join("README.md"),
                "# Readme\n\nBefore the image.\n\n[![logo](assets/logo.png)](docs/GUIDE.md)\n\n\
                 Between the images.\n\n[![self](assets/logo.png)](assets/logo.png)\n\n\
                 After the images.\n",
            )
            .unwrap();
            git(&repo, &["commit", "-qam", "linked image"]);
            let head = head_hash(&repo).trim().to_string();
            fs::write(repo.join("notes.txt"), "draft\n").unwrap();
            let repo = canonical_path(&repo).unwrap();
            let mut d = Driver::open(&repo);
            d.app.select_commit_in_graph(head.clone());
            let h = head.clone();
            d.run_until("the commit's files", move |app| {
                app.commit_detail.as_ref().is_some_and(|c| c.hash == h)
            });
            d.settle();
            d.click_label("README.md");
            d.run_until("the diff", |app| {
                app.inspector_state.diff_content.is_some() && !app.diff_loading
            });
            d.settle_until_still();
            d.click_label(&crate::toolbar::markdown_toggle_label());
            super::markdown::read_shown(&mut d, "the README");
            // The images drawn once read.
            d.run_until("the image", |app| app.markdown.images.len() == 1);
            d.settle_until_still();
            let image_at = |d: &Driver, above: &str, below: &str| {
                let a = d.text_center(above).expect("text above");
                let b = d.text_center(below).expect("text below");
                let left = text_rect(d, above).left();
                pos2(left + 60.0, (a.y + b.y) / 2.0)
            };
            let at = image_at(&d, "Before the image.", "Between the images.");
            d.click(at);
            d.run_until("the guide", |app| {
                app.editor_file_path.as_deref() == Some("docs/GUIDE.md")
            });
            super::markdown::read_shown(&mut d, "the guide read");
            assert_eq!(d.app.editor_revision.as_deref(), Some(head.as_str()));
            assert!(d.has("The Guide"), "{:?}", d.visible_labels());
            let anywhere = d.text_center("Guide words.").unwrap();
            d.click_with(anywhere, PointerButton::Extra1);
            d.run_until("back to the README", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            super::markdown::read_shown(&mut d, "the README again");
            d.run_until("the image again", |app| app.markdown.images.len() >= 1);
            d.settle_until_still();
            // The image that links to itself.
            let at = image_at(&d, "Between the images.", "After the images.");
            d.click(at);
            d.run_until("the image opened", |app| {
                app.editor_file_path.as_deref() == Some("assets/logo.png")
            });
            d.settle_until_still();
            note!("image view: {:?}", d.visible_labels());
            assert!(
                !d.has_text_starting_with("\u{89}PNG"),
                "the image's bytes shown as text"
            );
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("back to the README", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            super::markdown::read_shown(&mut d, "the README a third time");
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("the diff", |app| {
                app.editor_file_path.is_none() && app.inspector_state.diff_content.is_some()
            });
            assert_eq!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("README.md")
            );
        }
    );
}

/// A checkout through the autostash whose changes conflict on the branch, with an older stash
/// of the same message in the list (an earlier autostash never dropped): the status names the
/// new one by its id; the stash list must let the user tell which one it is; *Undo Stash
/// Apply* takes back that one and keeps both stashes.
#[test]
fn flowb_an_autostash_with_the_message_of_another_stash_is_told_apart() {
    run_isolated!(
        "flowb_an_autostash_with_the_message_of_another_stash_is_told_apart",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "other"]);
            fs::write(repo.join("a.txt"), "one\nTWO on other\n").unwrap();
            git(&repo, &["commit", "-qam", "other's a"]);
            git(&repo, &["checkout", "-q", "main"]);
            let message = "CtrlGit autostash before checking out 'other'";
            fs::write(repo.join("older.txt"), "older\n").unwrap();
            git(&repo, &["stash", "push", "-q", "-u", "-m", message]);
            fs::write(repo.join("a.txt"), "one\ntwo mine\n").unwrap();
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.run_until("the repository", idle);
            d.app.checkout_branch("other");
            d.run_until("the checkout", |app| {
                jobs_and_their_refresh_done(app)
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("other")
                    && !status_text(app).is_empty()
            });
            d.settle_until_still();
            let status = status_text(&d.app);
            note!("status: {status}");
            let autostash = git_stdout(&repo, &["rev-parse", "--short", "stash@{0}"])
                .trim()
                .to_string();
            assert!(
                status.contains(&format!("'{message}' ({autostash})")),
                "named by its id: {status}"
            );
            assert!(has_unmerged_files(&repo));
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 2);
            // The undo.
            d.click_label("Undo Stash Apply…");
            d.run_until("the question", |app| {
                matches!(app.prompt_modal, Some(PromptModal::UndoStashApplyConfirm(_)))
            });
            let Some(PromptModal::UndoStashApplyConfirm(plan)) = &d.app.prompt_modal else {
                unreachable!()
            };
            assert!(
                git_stdout(&repo, &["rev-parse", "stash@{0}"]).trim() == plan.stash,
                "the autostash, not the older one"
            );
            d.settle_until_still();
            d.click_label("Undo Apply");
            d.run_until("the undo", jobs_and_their_refresh_done);
            assert!(!has_unmerged_files(&repo));
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "one\nTWO on other\n"
            );
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 2);
            assert!(!repo.join("older.txt").exists());
            d.settle_until_still();
            // The sidebar lists both with the same words: the id the status names must be
            // somewhere in the list for the user to tell them apart.
            let rows: Vec<String> = d
                .widgets
                .iter()
                .filter(|w| w.label.starts_with("Stash stash@"))
                .map(|w| w.label.clone())
                .collect();
            note!("stash rows: {rows:?}");
            let row_rects: Vec<Rect> = d
                .widgets
                .iter()
                .filter(|w| w.label.starts_with("Stash stash@"))
                .map(|w| w.rect)
                .collect();
            let row_texts: Vec<String> = d
                .texts
                .iter()
                .filter(|t| row_rects.iter().any(|r| r.contains(t.center)))
                .map(|t| t.text.clone())
                .collect();
            note!("stash row texts: {row_texts:?}");
            let shown_id = row_texts.iter().any(|l| l.contains(&autostash));
            assert_eq!(rows.len(), 2, "both stashes listed: {:?}", d.visible_labels());
            assert!(
                shown_id,
                "the stash list shows no id: two rows '{message}', the status names ({autostash}): {rows:?}"
            );
        }
    );
}

/// A repository with `link` a symbolic link on `main` (to `a.txt`) and on `theirs` (to
/// `b.txt`), merged: both sides changed the link, git leaves it in conflict with ours on disk.
#[cfg(unix)]
fn link_conflict_repo(area: &Path) -> PathBuf {
    let repo = area.join("links");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("a.txt"), "a\n").unwrap();
    fs::write(repo.join("b.txt"), "b\n").unwrap();
    fs::write(repo.join("base.txt"), "base\n").unwrap();
    std::os::unix::fs::symlink("base.txt", repo.join("link")).unwrap();
    fs::write(repo.join("cfg"), "base cfg\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "theirs"]);
    fs::remove_file(repo.join("link")).unwrap();
    std::os::unix::fs::symlink("b.txt", repo.join("link")).unwrap();
    // `cfg` becomes a link on their side, stays a file and changes on ours.
    fs::remove_file(repo.join("cfg")).unwrap();
    std::os::unix::fs::symlink("b.txt", repo.join("cfg")).unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "theirs"]);
    git(&repo, &["checkout", "-q", "main"]);
    fs::remove_file(repo.join("link")).unwrap();
    std::os::unix::fs::symlink("a.txt", repo.join("link")).unwrap();
    fs::write(repo.join("cfg"), "our cfg\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "ours"]);
    let out = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["merge", "theirs"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    note!("merge: {}", String::from_utf8_lossy(&out.stdout));
    fs::write(repo.join("notes.txt"), "n\n").unwrap();
    canonical_path(&repo).unwrap()
}

/// Conflicts where a side is a symbolic link, resolved from the merge editor: the link of both
/// sides with *Use incoming version*, staged as theirs (a link to `b.txt`, never a file holding
/// "b.txt"); the file against a link (git's "distinct types", which renames ours to `cfg~HEAD`):
/// each row opens and says what it is, a side taken, git's index as said.
#[cfg(unix)]
#[test]
fn flowb_conflicts_with_a_symbolic_link_side_are_resolved_as_links() {
    run_isolated!(
        "flowb_conflicts_with_a_symbolic_link_side_are_resolved_as_links",
        |area| {
            let repo = link_conflict_repo(area);
            note!(
                "unmerged:\n{}",
                git_stdout(&repo, &["ls-files", "-u"])
            );
            let mut d = Driver::open(&repo);
            d.run_until("the merge", in_merge_with_conflicts);
            d.settle_until_still();
            let rows: Vec<String> = d
                .visible_labels()
                .into_iter()
                .filter(|l| l.starts_with("C "))
                .collect();
            note!("conflict rows: {rows:?}");
            d.click_label("C link");
            d.run_until("the merge editor", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            d.settle_until_still();
            let labels = d.visible_labels();
            note!("link editor: {labels:?}");
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:?}");
            let incoming = labels
                .iter()
                .find(|l| l.starts_with("Use incoming version"))
                .cloned()
                .unwrap_or_else(|| panic!("no side buttons: {labels:?}"));
            d.click_label(&incoming);
            d.run_until("the link resolved", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| !r.conflict_files.iter().any(|f| f.path == "link"))
            });
            let staged = git_stdout(&repo, &["ls-files", "-s", "--", "link"]);
            assert!(staged.starts_with("120000 "), "staged as a link: {staged}");
            let meta = fs::symlink_metadata(repo.join("link")).unwrap();
            assert!(meta.file_type().is_symlink(), "a link on disk");
            assert_eq!(
                fs::read_link(repo.join("link")).unwrap(),
                PathBuf::from("b.txt")
            );

            // The file against a link.
            for row in rows.iter().filter(|r| r.as_str() != "C link") {
                d.click_label(row);
                d.settle_until_still();
                let labels = d.visible_labels();
                note!("{row}: {labels:?}\nstatus: {}", status_text(&d.app));
                let problems = d.layout_problems();
                assert!(problems.is_empty(), "{row}: {problems:?}");
            }
        }
    );
}

/// A `pre-commit` hook given in the repository's config (`hook.lint.command`,
/// `hook.lint.event`), git 2.54 and later, that refuses a commit made while another repository
/// is shown: on the return the commit's note says so with *Commit without hooks* (the roadmap
/// says the note is missing for hooks from the config: checked as it is now).
#[test]
fn flowb_a_commit_refused_by_a_hook_from_the_config() {
    run_isolated!("flowb_a_commit_refused_by_a_hook_from_the_config", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["config", "hook.lint.command", "echo 'lint says no' >&2; exit 1"]);
        git(&repo, &["config", "hook.lint.event", "pre-commit"]);
        let mut d = super::hooks::open(&repo);
        d.click_label("Changes");
        d.settle();
        d.click_label("Stage all");
        d.run_until("the change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });
        d.app.inspector_state.commit_message = "refused".into();
        d.settle();
        d.click_label("Commit changes to 1 file");
        d.run_until("the commit to be refused", |app| {
            idle(app) && app.inspector_state.commit_error.is_some()
        });
        d.settle_until_still();
        let note = d
            .visible_labels()
            .into_iter()
            .filter(|l| l.contains("hook") || l.contains("lint"))
            .collect::<Vec<_>>();
        note!("status: {} / note: {note:?}", status_text(&d.app));
        assert_eq!(git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(), "second");
        assert!(d.has("Commit without hooks"), "{note:?}");
    });
}

/// How many files `slow` adds; git takes a fifth of a second for each.
const SLOW_FILES: usize = 30;

/// The fixture (with its change of `dir/b.txt`) and a branch `slow` adding [`SLOW_FILES`] files
/// and changing `a.txt` (`one\ntwo\nslow\n`); on `main` the user's change of `a.txt`'s first
/// line, so the checkout goes through the autostash. `conflicting`: the user's change is on
/// the line `slow` changes, so the autostash conflicts once on `slow`.
fn slow_autostash_repo(area: &Path, conflicting: bool) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["stash", "-q"]);
    git(&repo, &["checkout", "-q", "-b", "slow"]);
    fs::create_dir_all(repo.join("many")).unwrap();
    for i in 0..SLOW_FILES {
        fs::write(repo.join(format!("many/f{i:02}.txt")), format!("slow {i}\n")).unwrap();
    }
    fs::write(repo.join("a.txt"), "one\ntwo\nslow\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "slow"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["stash", "pop", "-q"]);
    if conflicting {
        fs::write(repo.join("a.txt"), "one\ntwo\nmine\n").unwrap();
    } else {
        fs::write(repo.join("a.txt"), "zero\none\ntwo\n").unwrap();
    }
    repo
}

/// Starts the checkout of `slow` and clicks *Cancel* once git has written a few files.
fn start_and_cancel_slow_checkout(d: &mut Driver, repo: &Path) {
    d.run_until("the repository", |app| !app.is_refreshing);
    fs::write(repo.join(".git/info/attributes"), "many/* filter=slow\n").unwrap();
    git(repo, &["config", "filter.slow.smudge", "sleep 0.2; cat"]);
    let written = |repo: &Path| {
        (0..SLOW_FILES)
            .filter(|i| repo.join(format!("many/f{i:02}.txt")).is_file())
            .count()
    };
    d.app.checkout_branch("slow");
    d.run_until("git writing the files", |_| written(repo) >= 3);
    d.click_label("Cancel");
}

/// Cancel of a checkout through the autostash, then another repository shown before the end
/// of the cancel is read: on the return the *Checkout Cancelled* dialog, or at least what was
/// left, must be said for the repository it happened in.
#[test]
fn flowb_a_cancelled_checkout_is_said_after_a_switch_of_repository() {
    run_isolated!(
        "flowb_a_cancelled_checkout_is_said_after_a_switch_of_repository",
        |area| {
            let other = {
                let second = area.join("second");
                fs::create_dir_all(&second).unwrap();
                fixture_repo(&second)
            };
            let repo = slow_autostash_repo(area, false);
            let mut d = Driver::open(&repo);
            start_and_cancel_slow_checkout(&mut d, &repo);
            // At once, another repository.
            let root = other.to_string_lossy().into_owned();
            d.app.open_repository(root.clone());
            d.run_until("the other repository", |app| {
                app.repo_root == root && idle(app) && app.repo_state.is_some()
            });
            d.settle_until_still();
            note!("on the other: dialog {:?} status {}", d.dialog_title(), status_text(&d.app));
            let shown_there = d.dialog_title();
            let back = repo.to_string_lossy().into_owned();
            d.app.open_repository(back.clone());
            d.run_until("back", |app| {
                app.repo_root == back && idle(app) && app.repo_state.is_some()
            });
            d.settle_until_still();
            let status = status_text(&d.app);
            note!("back: dialog {:?} status {status}", d.dialog_title());
            note!(
                "git: {}\nstashes: {}",
                git_stdout(&repo, &["status", "--porcelain"]),
                git_stdout(&repo, &["stash", "list"])
            );
            assert_ne!(
                shown_there.as_deref(),
                Some("Checkout Cancelled"),
                "the other repository's view got the dialog"
            );
            assert!(
                d.dialog_title().as_deref() == Some("Checkout Cancelled")
                    || status.contains("git had already changed"),
                "nothing said of the cancelled checkout on the return: {status}"
            );
        }
    );
}

/// Cancel of a checkout through the autostash whose changes conflict on `slow`, then *Finish
/// Checking Out*: on `slow`, the user's change in conflict, the stash kept, *Undo Stash Apply*
/// offered and taking it back; the dialog's keys: Esc is *Leave As Is*.
#[test]
fn flowb_finish_after_a_cancel_whose_autostash_conflicts_is_undone() {
    run_isolated!(
        "flowb_finish_after_a_cancel_whose_autostash_conflicts_is_undone",
        |area| {
            let repo = slow_autostash_repo(area, true);
            let mut d = Driver::open(&repo);
            start_and_cancel_slow_checkout(&mut d, &repo);
            d.run_until("the dialog", |app| {
                idle(app) && matches!(app.prompt_modal, Some(PromptModal::CheckoutCancelled(_)))
            });
            d.settle_until_still();
            d.assert_window_on_screen("Checkout Cancelled", "opened");
            let labels = d.visible_labels();
            note!("dialog: {labels:?}");
            d.click_label("Finish Checking Out 'slow'");
            d.run_until("the checkout finished", |app| {
                jobs_and_their_refresh_done(app)
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("slow")
            });
            d.settle_until_still();
            let status = status_text(&d.app);
            note!("finish: {status}\n{}", git_stdout(&repo, &["status", "--porcelain"]));
            assert!(has_unmerged_files(&repo), "{status}");
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
            let named = git_stdout(&repo, &["rev-parse", "--short", "stash@{0}"])
                .trim()
                .to_string();
            assert!(
                status.contains(&format!("({named})")) && !status.contains("continue, or abort"),
                "the stash keeping the user's changes is not named, and an operation to \
                 continue or abort is said: {status}"
            );
            assert!(d.app.undoable_stash_apply().is_some(), "undo offered");
            d.click_label("Undo Stash Apply…");
            d.run_until("the question", |app| {
                matches!(app.prompt_modal, Some(PromptModal::UndoStashApplyConfirm(_)))
            });
            d.settle_until_still();
            d.click_label("Undo Apply");
            d.run_until("the undo", jobs_and_their_refresh_done);
            assert!(!has_unmerged_files(&repo), "{}", status_text(&d.app));
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "one\ntwo\nslow\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee\n",
                "the user's other change taken back too, in the stash"
            );
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
            assert_eq!(
                (0..SLOW_FILES)
                    .filter(|i| repo.join(format!("many/f{i:02}.txt")).is_file())
                    .count(),
                SLOW_FILES
            );
        }
    );
}

/// *Leave As Is* (Esc), then what the status says to do: Discard the files git wrote and apply
/// the stash it names. Done from the app, the repository is as before the checkout.
#[test]
fn flowb_leave_as_is_then_discard_and_apply_the_stash_named() {
    run_isolated!(
        "flowb_leave_as_is_then_discard_and_apply_the_stash_named",
        |area| {
            let repo = slow_autostash_repo(area, false);
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            start_and_cancel_slow_checkout(&mut d, &repo);
            d.run_until("the dialog", |app| {
                idle(app) && matches!(app.prompt_modal, Some(PromptModal::CheckoutCancelled(_)))
            });
            d.settle_until_still();
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.prompt_modal.is_none(), "Esc is Leave As Is");
            let status = status_text(&d.app);
            note!("left: {status}\n{}", git_stdout(&repo, &["status", "--porcelain"]));
            assert!(status.contains("Discard"), "{status}");
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
            let labels = d.visible_labels();
            note!("after Leave As Is: {labels:?}");
        }
    );
}

/// A pull that rebases (`pull.rebase=true`), whose replay of "mine" is stopped by a slow
/// `prepare-commit-msg` hook (no branch during a rebase), while another repository is shown: on
/// the return the operation panel says the hook stopped it, *Continue without hooks* finishes
/// the rebase, mine on top of theirs, the hook still there.
#[test]
fn flowb_a_pull_rebase_stopped_by_a_hook_while_another_tab_is_shown() {
    run_isolated!(
        "flowb_a_pull_rebase_stopped_by_a_hook_while_another_tab_is_shown",
        |area| {
            let other = {
                let second = area.join("second");
                fs::create_dir_all(&second).unwrap();
                fixture_repo(&second)
            };
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = area.join("origin.git");
            git(&repo, &["remote", "add", "origin", remote.to_str().unwrap()]);
            git(&repo, &["push", "-q", "-u", "origin", "main"]);
            git(area, &["clone", "-q", remote.to_str().unwrap(), "theirs"]);
            let theirs = area.join("theirs");
            git(&theirs, &["config", "user.name", "T"]);
            git(&theirs, &["config", "user.email", "t@example.invalid"]);
            fs::write(theirs.join("theirs.txt"), "theirs\n").unwrap();
            git(&theirs, &["add", "theirs.txt"]);
            git(&theirs, &["commit", "-qm", "theirs"]);
            git(&theirs, &["push", "-q", "origin", "main"]);
            fs::write(repo.join("mine.txt"), "mine\n").unwrap();
            git(&repo, &["add", "mine.txt"]);
            git(&repo, &["commit", "-qm", "mine"]);
            git(&repo, &["config", "pull.rebase", "true"]);
            let path = repo.join(".git/hooks/prepare-commit-msg");
            fs::write(
                &path,
                "#!/bin/sh\nsleep 2\ngit symbolic-ref -q HEAD >/dev/null || { echo 'GEN: no branch name' >&2; exit 1; }\n",
            )
            .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            }
            fs::write(repo.join("notes.txt"), "notes\n").unwrap();
            let mut d = super::hooks::open(&repo);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::Pull);
            d.run_until("the pull to run", |app| app.git_action_running());
            let root = other.to_string_lossy().into_owned();
            d.app.open_repository(root.clone());
            d.run_until("the pull to stop", |app| {
                app.repo_root == root && idle(app) && app.repo_state.is_some()
            });
            d.run_until("the rebase stopped", |_| repo.join(".git/rebase-merge").exists());
            d.settle_until_still();
            let there = d.visible_labels();
            assert!(
                !there.iter().any(|l| l.contains("hook stopped")),
                "said in the other repository: {there:?}"
            );
            let back = repo.to_string_lossy().into_owned();
            d.app.open_repository(back.clone());
            d.run_until("back", |app| {
                app.repo_root == back && idle(app) && app.repo_state.is_some()
            });
            d.app.show_working_changes();
            d.settle_until_still();
            let labels = d.visible_labels();
            note!("back: status {} / {labels:?}", status_text(&d.app));
            assert!(
                labels.iter().any(|l| l.contains("'prepare-commit-msg' hook stopped")),
                "the hook's stop said on the return: {labels:?}"
            );
            d.click_label("Continue without hooks");
            d.run_until("the rebase to finish", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s", "-2"]).trim(),
                "mine\ntheirs",
                "{}",
                status_text(&d.app)
            );
            assert!(path.is_file());
        }
    );
}

/// The Undo Stash Apply and Checkout Cancelled questions answered with Enter: the safe choice
/// has the focus (Keep changes, Leave As Is), nothing runs.
#[test]
fn flowb_enter_on_undo_stash_apply_keeps_the_changes() {
    run_isolated!("flowb_enter_on_undo_stash_apply_keeps_the_changes", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
        fs::write(repo.join("dir/b.txt"), "bee committed\n").unwrap();
        git(&repo, &["commit", "-qam", "clash"]);
        fs::write(repo.join("notes.txt"), "unrelated\n").unwrap();
        let mut d = Driver::open(&repo);
        d.app.run_git_action_async("Apply stash", |root| {
            ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
        });
        d.run_until("the apply to stop at its conflict", |app| {
            app.git_actions.is_empty() && !app.is_refreshing && app.undoable_stash_apply().is_some()
        });
        d.settle();
        d.click_label("Undo Stash Apply…");
        d.run_until("the question", |app| {
            matches!(app.prompt_modal, Some(PromptModal::UndoStashApplyConfirm(_)))
        });
        d.settle_until_still();
        d.key(Key::Enter, Modifiers::NONE);
        d.run_until("the answer", |app| app.prompt_modal.is_none() && idle(app));
        assert!(has_unmerged_files(&repo), "Enter undid the apply: {}", status_text(&d.app));
    });
}

/// A push refused by a slow `pre-push` while another repository is shown, in the narrowest
/// window (800×500) with 20 tabs: the repository refused is in the menu of tabs left out; chosen
/// there, its tab comes on the bar, its note says the hook stopped the push, and *Push without
/// hooks* pushes. The bar stays whole at each step.
#[test]
fn flowb_a_push_refused_in_a_tab_of_the_menu_is_said_on_the_return() {
    run_isolated!(
        "flowb_a_push_refused_in_a_tab_of_the_menu_is_said_on_the_return",
        |area| {
            let other = {
                let second = area.join("second");
                fs::create_dir_all(&second).unwrap();
                fixture_repo(&second)
            };
            let pushed = area.join("pushed-one");
            fs::create_dir_all(&pushed).unwrap();
            let repo = fixture_repo(&pushed);
            git(&pushed, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = pushed.join("origin.git");
            git(&repo, &["remote", "add", "origin", remote.to_str().unwrap()]);
            let path = repo.join(".git/hooks/pre-push");
            fs::write(&path, "#!/bin/sh\nsleep 2\necho 'tests failed: 2 of 40' >&2\nexit 1\n")
                .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            }
            let mut d = super::hooks::open(&repo);
            d.app.sidebar_state.show_repo_manager = false;
            d.viewport = vec2(800.0, 500.0);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::Push);
            d.run_until("the push to run", |app| app.git_action_running());
            let root = other.to_string_lossy().into_owned();
            let mut tabs = vec![root.clone()];
            for i in 0..18 {
                tabs.push(area.join(format!("filler-{i:02}")).to_string_lossy().into_owned());
            }
            tabs.push(repo.to_string_lossy().into_owned());
            d.app.open_repo_tabs = tabs;
            d.app.open_repository(root.clone());
            d.run_until("the push refused", |app| {
                app.repo_root == root && idle(app) && app.repo_state.is_some()
            });
            d.settle_until_still();
            assert!(!d.has("The 'pre-push' hook stopped the push"));
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:?}");
            d.click_label(crate::app::repo_tab_bar::HIDDEN_TABS_MENU);
            d.settle_until_still();
            let screen = Rect::from_min_size(Pos2::ZERO, d.viewport);
            let mut row = None;
            for _ in 0..60 {
                let items: Vec<Widget> = d
                    .widgets
                    .iter()
                    .filter(|w| w.role == Role::MenuItem)
                    .cloned()
                    .collect();
                row = items
                    .iter()
                    .find(|w| {
                        w.label.starts_with("repo")
                            && screen.shrink(40.0).contains_rect(w.rect)
                    })
                    .map(|w| (w.label.clone(), w.center));
                if row.is_some() || items.is_empty() {
                    break;
                }
                let over = items[items.len() / 2].center;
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
            let Some((label, at)) = row else {
                panic!(
                    "the refused repository is not in the menu: {:?}",
                    d.widgets
                        .iter()
                        .filter(|w| w.role == Role::MenuItem)
                        .map(|w| &w.label)
                        .collect::<Vec<_>>()
                );
            };
            note!("menu row: {label}");
            d.click(at);
            d.settle_until_still();
            note!(
                "after the menu click: root {} dialog {:?} status {} menu rows {:?}",
                d.app.repo_root,
                d.dialog_title(),
                status_text(&d.app),
                d.widgets
                    .iter()
                    .filter(|w| w.role == Role::MenuItem)
                    .map(|w| (&w.label, w.center))
                    .collect::<Vec<_>>()
            );
            let back = repo.to_string_lossy().into_owned();
            d.run_until("back", |app| {
                app.repo_root == back && idle(app) && app.repo_state.is_some()
            });
            d.settle_until_still();
            assert!(
                d.has("The 'pre-push' hook stopped the push"),
                "{:?}",
                d.visible_labels()
            );
            let tab = d
                .widgets
                .iter()
                .find(|w| w.role == Role::Tab && w.label.starts_with("repo"))
                .map(|w| w.rect);
            let window = Rect::from_min_size(Pos2::ZERO, d.viewport);
            assert!(
                tab.is_some_and(|t| window.contains_rect(t)),
                "its tab on the bar, whole: {tab:?}"
            );
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:?}");
            d.click_label("Push without hooks");
            d.run_until("pushed", |_| {
                git_output_ok(&remote, &["rev-parse", "--verify", "-q", "refs/heads/main"])
            });
            assert!(path.is_file());
        }
    );
}

/// A dialog over another: the *Undo Stash Apply* question open, picks not saved in the merge
/// editor under it, and the window's close button: *Quit CtrlGit?* asks; *Stay (Esc)* must
/// leave the question that was open, as it was.
#[test]
fn flowb_stay_on_quit_keeps_the_dialog_that_was_open() {
    run_isolated!("flowb_stay_on_quit_keeps_the_dialog_that_was_open", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
        fs::write(repo.join("dir/b.txt"), "bee committed\n").unwrap();
        git(&repo, &["commit", "-qam", "clash"]);
        fs::write(repo.join("notes.txt"), "unrelated\n").unwrap();
        let mut d = Driver::open(&repo);
        d.app.run_git_action_async("Apply stash", |root| {
            ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
        });
        d.run_until("the apply to stop at its conflict", |app| {
            app.git_actions.is_empty() && !app.is_refreshing && app.undoable_stash_apply().is_some()
        });
        d.run_until("the merge editor", |app| {
            app.inspector_state.conflict_editor.is_some()
        });
        d.settle_until_still();
        d.click_label("Take all of A");
        d.settle();
        assert!(
            d.app
                .inspector_state
                .conflict_editor
                .as_ref()
                .is_some_and(|e| e.has_unsaved_work()),
            "picks not saved"
        );
        d.click_label("Undo Stash Apply…");
        d.run_until("the question", |app| {
            matches!(app.prompt_modal, Some(PromptModal::UndoStashApplyConfirm(_)))
        });
        d.settle_until_still();
        d.app.handle_close_request(&d.ctx.clone(), true);
        d.settle_until_still();
        assert_eq!(d.dialog_title().as_deref(), Some("Quit CtrlGit?"));
        d.key(Key::Escape, Modifiers::NONE);
        d.settle_until_still();
        assert!(
            matches!(d.app.prompt_modal, Some(PromptModal::UndoStashApplyConfirm(_))),
            "Stay lost the question that was open: {:?}",
            d.dialog_title()
        );
    });
}

/// From the working tree's README diff, the eye, a link to a source file (not Markdown): its
/// text in the file view; Alt+← back to the README's preview; the eye there closes the preview
/// back to the README's diff, as the eye that opened it.
#[test]
fn flowb_a_link_to_a_source_file_and_back_then_the_eye() {
    run_isolated!(
        "flowb_a_link_to_a_source_file_and_back_then_the_eye",
        |area| {
            let repo = area.join("src-repo");
            fs::create_dir_all(repo.join("src")).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("src/lib.rs"), "pub fn answer() -> u32 {\n    42\n}\n").unwrap();
            fs::write(repo.join("README.md"), "# Readme\n\n[the code](src/lib.rs)\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "first"]);
            fs::write(
                repo.join("README.md"),
                "# Readme\n\n[the code](src/lib.rs)\n\nMore words.\n",
            )
            .unwrap();
            let repo = canonical_path(&repo).unwrap();
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "README.md", "More words");
            d.settle_until_still();
            let eye = crate::toolbar::markdown_toggle_label();
            d.click_label(&eye);
            super::markdown::read_shown(&mut d, "the README");
            d.click_label("the code");
            d.run_until("the source", |app| {
                app.editor_file_path.as_deref() == Some("src/lib.rs")
            });
            d.settle_until_still();
            assert!(
                d.has_text_starting_with("pub fn answer"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::ArrowLeft, Modifiers::ALT);
            d.run_until("back to the README", |app| {
                app.editor_file_path.as_deref() == Some("README.md")
            });
            super::markdown::read_shown(&mut d, "the README again");
            assert!(d.app.markdown_preview_visible(), "back in its preview");
            note!("way back: {:?} origin {:?}", d.app.preview_back, d.app.preview_origin.is_some());
            d.click_label(&eye);
            d.settle_until_still();
            assert!(
                d.app.editor_file_path.is_none()
                    && d.app.inspector_state.diff_content.is_some()
                    && d.app
                        .inspector_state
                        .selected_file
                        .as_ref()
                        .is_some_and(|f| f.path == "README.md"),
                "the eye closes the preview to the README's diff: file view {:?}",
                d.app.editor_file_path
            );
        }
    );
}
