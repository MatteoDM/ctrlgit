//! The changes git sets aside before a pull or a merge, through the window (phase 2 of the plan by
//! roots): said when they come back, and offered when they were left where no list shows them.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::hooks::{idle, open};
use super::*;
use crate::app::hidden_autostash::SET_ASIDE_IN_NO_LIST;
use crate::modals::command_palette::PaletteCommand;
use ctrlgit_core::ops::PUT_IN_THE_STASH_LIST;

/// `me` with `a.txt` changed, one commit behind an origin that adds `f.bin`, which a filter `smudge`
/// writes.
fn behind_with_a_filter(area: &Path, smudge: &str) -> PathBuf {
    let (origin, me) = origin_and_clone(area, "me");
    let them = clone_of(area, &origin, "them");
    fs::write(them.join(".gitattributes"), "*.bin filter=held\n").unwrap();
    fs::write(them.join("f.bin"), "data\n").unwrap();
    git(&them, &["add", "."]);
    git(&them, &["commit", "-qm", "theirs"]);
    git(&them, &["push", "-q", "origin", "HEAD:main"]);
    git(&me, &["config", "filter.held.clean", "cat"]);
    git(&me, &["config", "filter.held.smudge", smudge]);
    git(&me, &["config", "filter.held.required", "true"]);
    fs::write(me.join("a.txt"), "base\nMINE\n").unwrap();
    me
}

#[test]
fn sync_pull__e2e_a_failed_pull_says_the_changes_are_back() {
    run_isolated!(
        "sync_pull__e2e_a_failed_pull_says_the_changes_are_back",
        |area| {
            let me = behind_with_a_filter(area, "false");
            let mut d = open(&me);
            d.app.execute_palette_command(PaletteCommand::PullMerge);
            d.run_until("the pull", |app| {
                idle(app) && status_text(app).contains("failed")
            });
            d.settle_until_still();
            let said = status_text(&d.app);
            assert!(
                said.starts_with(
                    "Pull (merge) failed: Your uncommitted changes are back in the files."
                ) || said
                    .starts_with("Pull failed: Your uncommitted changes are back in the files."),
                "{said}"
            );
            assert_eq!(
                fs::read_to_string(me.join("a.txt")).unwrap(),
                "base\nMINE\n"
            );
            assert!(!d.has(SET_ASIDE_IN_NO_LIST), "{:?}", d.visible_labels());
        }
    );
}

#[cfg(unix)]
#[test]
fn sync_pull__e2e_a_cancelled_pull_says_the_changes_are_back() {
    run_isolated!(
        "sync_pull__e2e_a_cancelled_pull_says_the_changes_are_back",
        |area| {
            let running = area.join("running");
            let me = behind_with_a_filter(
                area,
                &format!("touch '{}'; sleep 20; cat", running.display()),
            );
            let mut d = open(&me);
            d.app.execute_palette_command(PaletteCommand::PullMerge);
            d.run_until("the filter", |_| running.exists());
            d.click_label("Cancel");
            d.run_until("the cancel", |app| {
                idle(app) && status_text(app).contains("cancelled")
            });
            d.settle_until_still();
            let said = status_text(&d.app);
            assert!(
                said.contains("Your uncommitted changes are back in the files."),
                "{said}"
            );
            assert!(!said.contains("Created autostash"), "{said}");
            assert_eq!(
                fs::read_to_string(me.join("a.txt")).unwrap(),
                "base\nMINE\n"
            );
        }
    );
}

/// Left by a pull of a terminal, or by a CtrlGit killed meanwhile: said on opening, put in the list
/// with a click; a pull before it is refused.
#[test]
fn stash_autostash_left__e2e_is_said_on_opening_and_put_in_the_list() {
    run_isolated!(
        "stash_autostash_left__e2e_is_said_on_opening_and_put_in_the_list",
        |area| {
            let me = behind_with_a_filter(area, "cat");
            let held = git_stdout(&me, &["stash", "create"]).trim().to_string();
            git(&me, &["update-ref", "MERGE_AUTOSTASH", &held]);
            git(&me, &["checkout", "-q", "--", "."]);
            fs::write(me.join("note.txt"), "a note\n").unwrap();
            let mut d = open(&me);
            assert!(d.has(SET_ASIDE_IN_NO_LIST), "{:?}", d.visible_labels());

            d.app.execute_palette_command(PaletteCommand::PullMerge);
            d.run_until("the refusal", |app| {
                idle(app) && status_text(app).contains("Nothing was pulled")
            });
            d.settle();

            d.click_label(PUT_IN_THE_STASH_LIST);
            d.run_until("the stash", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.stashes.len() == 1 && !repo.changes_set_aside)
            });
            d.settle_until_still();
            assert!(!d.has(SET_ASIDE_IN_NO_LIST));
            let said = status_text(&d.app);
            assert!(
                said.starts_with("Your uncommitted changes are in the stash list"),
                "{said}"
            );
            assert_eq!(
                git_stdout(&me, &["rev-parse", "stash@{0}"]).trim(),
                held,
                "the very same"
            );
        }
    );
}

/// Nothing set aside, a merge in progress with its autostash: no note.
#[test]
fn stash_autostash_left__e2e_is_not_said_while_a_merge_waits() {
    run_isolated!(
        "stash_autostash_left__e2e_is_not_said_while_a_merge_waits",
        |area| {
            let (_, me) = origin_and_clone(area, "me");
            git(&me, &["checkout", "-qb", "side"]);
            fs::write(me.join("b.txt"), "side\n").unwrap();
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "side"]);
            git(&me, &["checkout", "-q", "main"]);
            fs::write(me.join("b.txt"), "main\n").unwrap();
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "main"]);
            fs::write(me.join("a.txt"), "base\nMINE\n").unwrap();
            // Stops on the conflict of `b.txt`: git exits 1.
            let _ = std::process::Command::new("git")
                .args(["merge", "-q", "--autostash", "side"])
                .current_dir(&me)
                .output()
                .expect("run git merge");
            assert!(me.join(".git/MERGE_AUTOSTASH").exists());
            let mut d = Driver::open_with(&me, |_| {});
            d.settle();
            assert!(!d.has(SET_ASIDE_IN_NO_LIST), "{:?}", d.visible_labels());
        }
    );
}
