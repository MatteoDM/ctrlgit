//! The merges, rebases and fast-forwards that git autostashes because its configuration says so
//! (`merge.autoStash`, `rebase.autoStash`) ask first when the autostash would delete something,
//! as a pull does (the release review of 2026-12-07, I2): one test for each way in. In each,
//! the committed file `x` is a folder holding an ignored `x/build.log`, which the autostash's
//! reset deletes and saves nowhere.

use super::hooks::{idle, open};
use super::*;
use crate::branch_menu::{BranchAction, DropAction};
use crate::modals::command_palette::PaletteCommand;
use crate::sidebar::SidebarAction;

/// `me`, a clone of `origin` with `x` committed and `*.log` ignored, and `feature`, one commit
/// ahead of `main` ("feature work", `feature.txt`), pushed and tracking `origin/feature`; `main`
/// checked out. With `setting`, that key of the git configuration is on. Then `x` becomes a
/// folder holding `x/build.log`. Returns the origin and the clone.
fn in_the_way(area: &Path, setting: Option<&str>) -> (PathBuf, PathBuf) {
    let (origin, me) = origin_and_clone(area, "me");
    fs::write(me.join("x"), "a file\n").expect("write x");
    fs::write(me.join(".gitignore"), "*.log\n").expect("write .gitignore");
    git(&me, &["add", "."]);
    git(&me, &["commit", "-qm", "x"]);
    git(&me, &["push", "-q", "origin", "main"]);
    git(&me, &["checkout", "-q", "-b", "feature"]);
    fs::write(me.join("feature.txt"), "feature\n").expect("write feature.txt");
    git(&me, &["add", "feature.txt"]);
    git(&me, &["commit", "-qm", "feature work"]);
    git(&me, &["push", "-q", "-u", "origin", "feature"]);
    git(&me, &["checkout", "-q", "main"]);
    if let Some(key) = setting {
        git(&me, &["config", key, "true"]);
    }
    fs::remove_file(me.join("x")).expect("delete x");
    fs::create_dir(me.join("x")).expect("create x/");
    fs::write(me.join("x/build.log"), "ignored\n").expect("write x/build.log");
    (origin, me)
}

/// The content of every file in the tests' bin, folders moved there included, sorted.
fn binned_files() -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            } else {
                found.push(fs::read_to_string(entry.path()).unwrap_or_default());
            }
        }
    }
    found.sort();
    found
}

/// `me` opened, its list of changes read.
fn opened(me: &Path) -> Driver {
    let mut d = open(me);
    d.settle();
    d.run_until("the list of changes", idle);
    d.settle_until_still();
    d
}

/// Waits for the autostash question, checks that it names `x/build.log`, the action `what` and
/// the setting `key` that turns the autostash on, and returns it.
fn asked(d: &mut Driver, what: &str, key: &str) -> String {
    asked_opening(d, &format!("Before the {what}"), key)
}

/// [`asked`] of a question that opens with `opening` ("Before the merge").
fn asked_opening(d: &mut Driver, opening: &str, key: &str) -> String {
    d.run_until("the autostash question", |app| {
        matches!(
            app.prompt_modal,
            Some(PromptModal::GitAutostashConfirm { .. })
        )
    });
    d.settle();
    assert!(
        d.has("Autostash Would Delete Files"),
        "{:?}",
        d.visible_labels()
    );
    let question = d
        .visible_labels()
        .into_iter()
        .find(|label| label.contains("To keep"))
        .unwrap_or_else(|| panic!("no question: {:?}", d.visible_labels()));
    let said = if key.ends_with(".mergeOptions") {
        format!("--autostash is in {key} of the git configuration")
    } else {
        format!("{key} is on in the git configuration")
    };
    assert!(
        question.starts_with(&format!("{opening}, git's autostash ({said}) saves"))
            && question.contains("(1 file):\n  x/build.log\n"),
        "{question}"
    );
    question
}

/// *Cancel*: nothing done, `HEAD` still `head`, `x/build.log` where it was, the bin empty.
fn cancelled(d: &mut Driver, me: &Path, head: &str) {
    d.click_label("Cancel");
    d.settle();
    d.run_until("nothing running", |app| app.reads_pending == 0 && idle(app));
    assert!(d.app.prompt_modal.is_none());
    assert_eq!(
        super::rewrite::rev(me, "HEAD"),
        head,
        "{}",
        status_text(&d.app)
    );
    assert_eq!(
        fs::read_to_string(me.join("x/build.log")).ok().as_deref(),
        Some("ignored\n")
    );
    assert!(binned_files().is_empty(), "{:?}", binned_files());
}

/// *Stash Anyway*: `x/build.log` goes to the bin, then the action runs; `HEAD` is then `head`,
/// the deletion of `x` put back by the autostash, and the status starts with `said`.
fn stashed_anyway(d: &mut Driver, me: &Path, head: &str, said: &str) {
    d.click_label("Stash Anyway");
    d.run_until("the action and its refresh", |app| {
        idle(app) && jobs_and_their_refresh_done(app)
    });
    assert_eq!(
        super::rewrite::rev(me, "HEAD"),
        head,
        "{}",
        status_text(&d.app)
    );
    assert_eq!(binned_files(), ["ignored\n"]);
    assert!(!me.join("x").exists(), "the deletion of x is put back");
    let status = status_text(&d.app);
    assert!(
        status.starts_with(said)
            && status.contains(&format!(
                "'x/' is in the {}",
                ctrlgit_core::trash::bin_name()
            )),
        "{status}"
    );
    // The release review of 0.30.1, minor 1: "…may need a force push.; 'x/' is in the Trash".
    assert!(!status.contains(".;"), "{status}");
}

/// *Merge into Current* of a branch's menu (and of the *Merge* dialog, the same code):
/// `merge.autoStash` asks; *Cancel* does nothing, *Stash Anyway* bins and merges.
#[test]
fn e2e_merge_into_current_with_merge_autostash_asks_first() {
    run_isolated!(
        "e2e_merge_into_current_with_merge_autostash_asks_first",
        |area| {
            let (_, me) = in_the_way(area, Some("merge.autoStash"));
            let (main, feature) = (
                super::rewrite::rev(&me, "main"),
                super::rewrite::rev(&me, "feature"),
            );
            let mut d = opened(&me);
            let ctx = d.ctx.clone();
            let merge = |d: &mut Driver| {
                d.app
                    .handle_branch_action(&ctx, BranchAction::MergeIntoCurrent("feature".into()))
            };
            merge(&mut d);
            asked(&mut d, "merge", "merge.autoStash");
            d.exercise_window("Autostash Would Delete Files", &[]);
            cancelled(&mut d, &me, &main);
            merge(&mut d);
            asked(&mut d, "merge", "merge.autoStash");
            stashed_anyway(&mut d, &me, &feature, "Merged 'feature'");
        }
    );
}

/// The sidebar's *Merge* of a branch.
#[test]
fn e2e_the_sidebar_merge_with_merge_autostash_asks_first() {
    run_isolated!(
        "e2e_the_sidebar_merge_with_merge_autostash_asks_first",
        |area| {
            let (_, me) = in_the_way(area, Some("merge.autoStash"));
            let main = super::rewrite::rev(&me, "main");
            let mut d = opened(&me);
            let ctx = d.ctx.clone();
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::MergeBranch("feature".into()));
            asked(&mut d, "merge", "merge.autoStash");
            cancelled(&mut d, &me, &main);
        }
    );
}

/// *Rebase Current onto* of a branch's menu (and of the *Rebase* dialog): `rebase.autoStash`
/// asks, and `merge.autoStash` alone does not (git's rebase reads only its own setting).
#[test]
fn e2e_rebase_current_onto_with_rebase_autostash_asks_first() {
    run_isolated!(
        "e2e_rebase_current_onto_with_rebase_autostash_asks_first",
        |area| {
            let (_, me) = in_the_way(area, Some("rebase.autoStash"));
            let (main, feature) = (
                super::rewrite::rev(&me, "main"),
                super::rewrite::rev(&me, "feature"),
            );
            let mut d = opened(&me);
            let ctx = d.ctx.clone();
            let rebase = |d: &mut Driver| {
                d.app
                    .handle_branch_action(&ctx, BranchAction::RebaseCurrentOnto("feature".into()))
            };
            rebase(&mut d);
            asked(&mut d, "rebase", "rebase.autoStash");
            cancelled(&mut d, &me, &main);
            rebase(&mut d);
            asked(&mut d, "rebase", "rebase.autoStash");
            stashed_anyway(&mut d, &me, &feature, "Rebased onto 'feature'");
        }
    );
}

/// The sidebar's *Rebase onto*.
#[test]
fn e2e_the_sidebar_rebase_with_rebase_autostash_asks_first() {
    run_isolated!(
        "e2e_the_sidebar_rebase_with_rebase_autostash_asks_first",
        |area| {
            let (_, me) = in_the_way(area, Some("rebase.autoStash"));
            let main = super::rewrite::rev(&me, "main");
            let mut d = opened(&me);
            let ctx = d.ctx.clone();
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::RebaseOnto("feature".into()));
            asked(&mut d, "rebase", "rebase.autoStash");
            cancelled(&mut d, &me, &main);
        }
    );
}

/// *Fast-forward* of a branch's menu: `merge.autoStash` asks, *Stash Anyway* bins and moves.
#[test]
fn e2e_the_branch_menu_fast_forward_with_merge_autostash_asks_first() {
    run_isolated!(
        "e2e_the_branch_menu_fast_forward_with_merge_autostash_asks_first",
        |area| {
            let (_, me) = in_the_way(area, Some("merge.autoStash"));
            let (main, feature) = (
                super::rewrite::rev(&me, "main"),
                super::rewrite::rev(&me, "feature"),
            );
            let mut d = opened(&me);
            let ctx = d.ctx.clone();
            let forward = |d: &mut Driver| {
                d.app
                    .handle_branch_action(&ctx, BranchAction::FastForwardCurrent("feature".into()))
            };
            forward(&mut d);
            asked(&mut d, "fast-forward", "merge.autoStash");
            cancelled(&mut d, &me, &main);
            forward(&mut d);
            asked(&mut d, "fast-forward", "merge.autoStash");
            stashed_anyway(&mut d, &me, &feature, "Fast-forwarded to 'feature'");
        }
    );
}

/// The sidebar's *Fast-forward*.
#[test]
fn e2e_the_sidebar_fast_forward_with_merge_autostash_asks_first() {
    run_isolated!(
        "e2e_the_sidebar_fast_forward_with_merge_autostash_asks_first",
        |area| {
            let (_, me) = in_the_way(area, Some("merge.autoStash"));
            let main = super::rewrite::rev(&me, "main");
            let mut d = opened(&me);
            let ctx = d.ctx.clone();
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::FastForward("feature".into()));
            asked(&mut d, "fast-forward", "merge.autoStash");
            cancelled(&mut d, &me, &main);
        }
    );
}

/// The graph's commit menu: *Fast-forward 'main' to this commit*, *Merge into 'main'* and
/// *Rebase 'main' onto this*, each clicked in the menu of `feature`'s commit.
#[test]
fn e2e_the_graph_menu_merge_rebase_and_fast_forward_with_autostash_ask_first() {
    run_isolated!(
        "e2e_the_graph_menu_merge_rebase_and_fast_forward_with_autostash_ask_first",
        |area| {
            let (_, me) = in_the_way(area, Some("merge.autoStash"));
            git(&me, &["config", "rebase.autoStash", "true"]);
            let main = super::rewrite::rev(&me, "main");
            let mut d = opened(&me);
            for (item, what, key) in [
                (
                    "\u{E6A6} Fast-forward 'main' to this commit",
                    "fast-forward",
                    "merge.autoStash",
                ),
                ("\u{E280} Merge into 'main'", "merge", "merge.autoStash"),
                (
                    "\u{E026} Rebase 'main' onto this",
                    "rebase",
                    "rebase.autoStash",
                ),
            ] {
                d.context_click_label("feature work");
                d.click_label(item);
                asked(&mut d, what, key);
                cancelled(&mut d, &me, &main);
            }
        }
    );
}

/// Dragging a branch onto another: *Fast-forward*, *Merge* and *Rebase* of the drop menu. A
/// fast-forward of a branch not checked out moves it with a fetch, which touches no file: asked
/// nothing.
#[test]
fn e2e_dropped_branches_merged_rebased_or_fast_forwarded_with_autostash_ask_first() {
    run_isolated!(
        "e2e_dropped_branches_merged_rebased_or_fast_forwarded_with_autostash_ask_first",
        |area| {
            let (_, me) = in_the_way(area, Some("merge.autoStash"));
            git(&me, &["config", "rebase.autoStash", "true"]);
            git(&me, &["branch", "behind", "main"]);
            let (main, feature) = (
                super::rewrite::rev(&me, "main"),
                super::rewrite::rev(&me, "feature"),
            );
            let mut d = opened(&me);
            for (action, what, key) in [
                (
                    DropAction::FastForward {
                        branch: "main".into(),
                        to: "feature".into(),
                    },
                    "fast-forward",
                    "merge.autoStash",
                ),
                (
                    DropAction::Merge {
                        source: "feature".into(),
                        into: "main".into(),
                    },
                    "merge",
                    "merge.autoStash",
                ),
                (
                    DropAction::Rebase {
                        branch: "main".into(),
                        onto: "feature".into(),
                    },
                    "rebase",
                    "rebase.autoStash",
                ),
            ] {
                d.app.run_drop_action(action);
                asked(&mut d, what, key);
                cancelled(&mut d, &me, &main);
            }
            d.app.run_drop_action(DropAction::FastForward {
                branch: "behind".into(),
                to: "feature".into(),
            });
            d.settle();
            d.run_until("the fast-forward and its refresh", |app| {
                app.reads_pending == 0 && idle(app) && jobs_and_their_refresh_done(app)
            });
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(super::rewrite::rev(&me, "behind"), feature);
            assert_eq!(super::rewrite::rev(&me, "HEAD"), main);
            assert!(me.join("x/build.log").is_file());
        }
    );
}

/// How the question of the checkout of `origin/feature` opens: the autostash runs in the
/// fast-forward that follows the checkout (the release review of 0.30.1, minor 17).
const FAST_FORWARD_AFTER_CHECKOUT: &str =
    "After the checkout, before 'feature' is fast-forwarded to 'origin/feature'";

/// The checkout of a remote branch whose local branch tracks it and is behind: the checkout
/// fast-forwards it with `git merge --ff-only`, which `merge.autoStash` makes stash first.
/// Asked; *Stash Anyway* bins, checks out and fast-forwards.
#[test]
fn e2e_checking_out_a_remote_branch_that_fast_forwards_asks_first() {
    run_isolated!(
        "e2e_checking_out_a_remote_branch_that_fast_forwards_asks_first",
        |area| {
            let (origin, me) = in_the_way(area, Some("merge.autoStash"));
            let other = clone_of(area, &origin, "other");
            git(&other, &["checkout", "-q", "feature"]);
            fs::write(other.join("more.txt"), "more\n").expect("write more.txt");
            git(&other, &["add", "more.txt"]);
            git(&other, &["commit", "-qm", "more feature work"]);
            git(&other, &["push", "-q", "origin", "feature"]);
            git(&me, &["fetch", "-q"]);
            let (main, remote) = (
                super::rewrite::rev(&me, "main"),
                super::rewrite::rev(&me, "origin/feature"),
            );
            let mut d = opened(&me);
            d.app.checkout_branch("origin/feature");
            asked_opening(&mut d, FAST_FORWARD_AFTER_CHECKOUT, "merge.autoStash");
            cancelled(&mut d, &me, &main);
            d.app.checkout_branch("origin/feature");
            asked_opening(&mut d, FAST_FORWARD_AFTER_CHECKOUT, "merge.autoStash");
            stashed_anyway(
                &mut d,
                &me,
                &remote,
                "Checked out 'feature' and fast-forwarded it to 'origin/feature'",
            );
            assert_eq!(
                git_stdout(&me, &["branch", "--show-current"]).trim(),
                "feature"
            );
        }
    );
}

/// The same checkout when the window read `feature` as up to date and a fetch then moved
/// `origin/feature`: whether the checkout fast-forwards is decided with the branches as they are
/// when it runs, so it still asks. Then, with `feature` up to date, it asks nothing.
#[test]
fn e2e_checking_out_a_remote_branch_decides_from_the_branches_as_they_are() {
    run_isolated!(
        "e2e_checking_out_a_remote_branch_decides_from_the_branches_as_they_are",
        |area| {
            let (origin, me) = in_the_way(area, Some("merge.autoStash"));
            let main = super::rewrite::rev(&me, "main");
            let mut d = opened(&me);
            let other = clone_of(area, &origin, "other");
            git(&other, &["checkout", "-q", "feature"]);
            fs::write(other.join("more.txt"), "more\n").expect("write more.txt");
            git(&other, &["add", "more.txt"]);
            git(&other, &["commit", "-qm", "more feature work"]);
            git(&other, &["push", "-q", "origin", "feature"]);
            git(&me, &["fetch", "-q"]);
            d.app.checkout_branch("origin/feature");
            asked_opening(&mut d, FAST_FORWARD_AFTER_CHECKOUT, "merge.autoStash");
            cancelled(&mut d, &me, &main);

            git(&me, &["branch", "-f", "feature", "origin/feature"]);
            let remote = super::rewrite::rev(&me, "origin/feature");
            let remote = remote.as_str();
            d.app.refresh_state();
            d.run_until("the branches read again", |app| {
                app.repo_state.as_ref().is_some_and(|repo| {
                    repo.branches
                        .iter()
                        .any(|b| b.name == "feature" && b.hash == remote)
                })
            });
            d.settle_until_still();
            d.app.checkout_branch("origin/feature");
            d.run_until("the checkout and its refresh", |app| {
                app.reads_pending == 0 && idle(app) && jobs_and_their_refresh_done(app)
            });
            assert!(d.app.prompt_modal.is_none(), "{}", status_text(&d.app));
            assert_eq!(super::rewrite::rev(&me, "HEAD"), remote);
            assert_eq!(
                git_stdout(&me, &["branch", "--show-current"]).trim(),
                "feature"
            );
            assert_eq!(
                fs::read_to_string(me.join("x/build.log")).ok().as_deref(),
                Some("ignored\n")
            );
            assert!(binned_files().is_empty(), "{:?}", binned_files());
        }
    );
}

/// `origin/feature` one commit ahead of `feature` (another clone pushed `more.txt`), fetched:
/// the checkout of `origin/feature` fast-forwards `feature`. Returns that commit.
fn feature_moved_on(area: &Path, origin: &Path, me: &Path) -> String {
    let other = clone_of(area, origin, "other");
    git(&other, &["checkout", "-q", "feature"]);
    fs::write(other.join("more.txt"), "more\n").expect("write more.txt");
    git(&other, &["add", "more.txt"]);
    git(&other, &["commit", "-qm", "more feature work"]);
    git(&other, &["push", "-q", "origin", "feature"]);
    git(me, &["fetch", "-q"]);
    super::rewrite::rev(me, "origin/feature")
}

/// The release review of 0.30.1, minor 4: whether the checkout of a remote branch
/// fast-forwards was decided from the branches the window last read. `feature` took
/// `origin/feature` as its upstream in a terminal after that read, and the checkout clicked at
/// once (no refresh between: the watcher ignores `.git/config`) asked nothing, and git's
/// autostash deleted `x/build.log`. Now decided on the thread as the checkout decides: asked.
/// Without `merge.autoStash`, nothing is asked and no git process runs before the checkout,
/// something in the way or not.
#[test]
fn e2e_a_remote_checkout_asks_after_an_upstream_set_in_a_terminal() {
    run_isolated!(
        "e2e_a_remote_checkout_asks_after_an_upstream_set_in_a_terminal",
        |area| {
            let (origin, me) = in_the_way(area, Some("merge.autoStash"));
            let remote = feature_moved_on(area, &origin, &me);
            let main = super::rewrite::rev(&me, "main");
            git(&me, &["branch", "--unset-upstream", "feature"]);
            let mut d = opened(&me);
            assert!(
                d.app.repo_state.as_ref().is_some_and(|repo| repo
                    .branches
                    .iter()
                    .any(|b| b.name == "feature" && b.upstream.is_none())),
                "the window read feature without its upstream"
            );
            // In a terminal, then the checkout at once.
            git(&me, &["branch", "-u", "origin/feature", "feature"]);
            d.app.checkout_branch("origin/feature");
            asked_opening(&mut d, FAST_FORWARD_AFTER_CHECKOUT, "merge.autoStash");
            cancelled(&mut d, &me, &main);

            // Without the setting: no question, no git process before the checkout, and git's
            // fast-forward leaves `x/build.log` alone.
            git(&me, &["config", "merge.autoStash", "false"]);
            ctrlgit_core::clear_git_command_log();
            d.app.checkout_branch("origin/feature");
            // The checkout's own first command: how far `feature` is from `origin/feature`.
            let before = commands_before(&mut d, "--left-right --count refs/heads/feature");
            assert!(before.is_empty(), "{before:#?}");
            assert!(d.app.prompt_modal.is_none(), "{}", status_text(&d.app));
            assert_eq!(super::rewrite::rev(&me, "HEAD"), remote);
            assert_eq!(
                fs::read_to_string(me.join("x/build.log")).ok().as_deref(),
                Some("ignored\n")
            );
        }
    );
}

/// *Finish Checking Out* of the dialog a cancelled checkout leaves checks out again, and the
/// checkout of a remote branch fast-forwards its local branch: with `merge.autoStash` it asked
/// nothing, and git's autostash deleted `x/build.log` (the release review of 2026-12-07, what
/// the fix of I2 left). Asked as the toolbar's checkout is; *Cancel* does nothing, *Stash
/// Anyway* bins, checks out and fast-forwards.
#[test]
fn e2e_finish_checking_out_a_remote_branch_asks_first() {
    run_isolated!(
        "e2e_finish_checking_out_a_remote_branch_asks_first",
        |area| {
            let (origin, me) = in_the_way(area, Some("merge.autoStash"));
            let remote = feature_moved_on(area, &origin, &me);
            let main = super::rewrite::rev(&me, "main");
            let mut d = opened(&me);
            let root = d.app.repo_root.clone();
            let cancelled_checkout = || {
                PromptModal::CheckoutCancelled(Box::new(crate::app::half_done::CancelledCheckout {
                    what: crate::app::half_done::CheckingOut::switch("origin/feature"),
                    arrival: "origin/feature".into(),
                    from: Some("main".into()),
                    switched: None,
                    paths: Vec::new(),
                    stash: None,
                    autostash: false,
                    failed: None,
                }))
            };
            d.app.open_dialog(root.clone(), cancelled_checkout());
            d.settle();
            d.click_label("Finish Checking Out 'origin/feature'");
            asked_opening(&mut d, FAST_FORWARD_AFTER_CHECKOUT, "merge.autoStash");
            cancelled(&mut d, &me, &main);
            d.app.open_dialog(root, cancelled_checkout());
            d.settle();
            d.click_label("Finish Checking Out 'origin/feature'");
            asked_opening(&mut d, FAST_FORWARD_AFTER_CHECKOUT, "merge.autoStash");
            stashed_anyway(
                &mut d,
                &me,
                &remote,
                "Checked out 'feature' and fast-forwarded it to 'origin/feature'",
            );
        }
    );
}

/// `me` on `pr-7`, its pull request's branch, one commit behind the pull request's commits on
/// a Bitbucket Data Center server (`refs/pull-requests/7/from` of `origin`, fetched by git
/// alone): its checkout brings `pr-7` up to date with `git merge --ff-only FETCH_HEAD`.
fn on_a_pull_request_branch(area: &Path) -> (PathBuf, String) {
    on_a_pull_request_branch_with(area, Some("merge.autoStash"))
}

/// [`on_a_pull_request_branch`], with `setting` on.
fn on_a_pull_request_branch_with(area: &Path, setting: Option<&str>) -> (PathBuf, String) {
    let (origin, me) = in_the_way(area, setting);
    let feature = super::rewrite::rev(&me, "feature");
    git(
        &origin,
        &["update-ref", "refs/pull-requests/7/from", &feature],
    );
    git(&me, &["branch", "pr-7", "main"]);
    git(&me, &["checkout", "-q", "pr-7"]);
    (me, feature)
}

/// The sidebar's checkout of a pull request whose branch is checked out: asked first;
/// *Stash Anyway* bins, fetches and fast-forwards.
#[test]
fn e2e_the_sidebar_checkout_of_a_pull_request_with_merge_autostash_asks_first() {
    run_isolated!(
        "e2e_the_sidebar_checkout_of_a_pull_request_with_merge_autostash_asks_first",
        |area| {
            let (me, feature) = on_a_pull_request_branch(area);
            let before = super::rewrite::rev(&me, "HEAD");
            let mut d = opened(&me);
            let ctx = d.ctx.clone();
            d.app.sidebar_state.forge_provider = ctrlgit_core::ForgeProvider::BitbucketDataCenter;
            let checkout = |d: &mut Driver| {
                d.app.handle_sidebar_action(
                    &ctx,
                    SidebarAction::CheckoutPullRequest(7, "feature".into(), String::new()),
                )
            };
            checkout(&mut d);
            asked(&mut d, "checkout", "merge.autoStash");
            cancelled(&mut d, &me, &before);
            checkout(&mut d);
            asked(&mut d, "checkout", "merge.autoStash");
            stashed_anyway(&mut d, &me, &feature, "Checked out PR #7: Updated 'pr-7'");
        }
    );
}

/// With `merge.autoStash` off and `--autostash` in the pull request branch's `mergeOptions`,
/// git's merge still autostashes: asked first, the question naming those options.
#[test]
fn e2e_a_pull_request_checkout_asks_when_its_branch_options_autostash() {
    run_isolated!(
        "e2e_a_pull_request_checkout_asks_when_its_branch_options_autostash",
        |area| {
            let (me, _) = on_a_pull_request_branch_with(area, None);
            git(&me, &["config", "branch.pr-7.mergeOptions", "--autostash"]);
            let before = super::rewrite::rev(&me, "HEAD");
            let mut d = opened(&me);
            let ctx = d.ctx.clone();
            d.app.sidebar_state.forge_provider = ctrlgit_core::ForgeProvider::BitbucketDataCenter;
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::CheckoutPullRequest(7, "feature".into(), String::new()),
            );
            asked(&mut d, "checkout", "branch.pr-7.mergeOptions");
            cancelled(&mut d, &me, &before);
        }
    );
}

/// The *Checkout* button of the pull requests' dialog.
#[test]
fn e2e_the_dialog_checkout_of_a_pull_request_with_merge_autostash_asks_first() {
    run_isolated!(
        "e2e_the_dialog_checkout_of_a_pull_request_with_merge_autostash_asks_first",
        |area| {
            let (me, feature) = on_a_pull_request_branch(area);
            let before = super::rewrite::rev(&me, "HEAD");
            let mut d = opened(&me);
            d.app.sidebar_state.forge_provider = ctrlgit_core::ForgeProvider::BitbucketDataCenter;
            d.app.sidebar_state.pull_requests_loading = false;
            d.app.sidebar_state.pull_requests_error = None;
            d.app.sidebar_state.pull_requests = vec![ctrlgit_core::PullRequestItem {
                number: 7,
                title: "Add the feature".to_string(),
                author: "alice".to_string(),
                head_ref: "feature".to_string(),
                base_ref: "main".to_string(),
                state: ctrlgit_core::PullRequestState::Open,
                is_draft: false,
                url: String::new(),
                updated_at: String::new(),
                head_sha: feature,
                head_repo: String::new(),
            }];
            d.app
                .execute_palette_command(PaletteCommand::CheckoutPullRequest);
            d.settle();
            assert!(d.has("Add the feature"), "{:?}", d.visible_labels());
            d.click_label("Check Out");
            asked(&mut d, "checkout", "merge.autoStash");
            cancelled(&mut d, &me, &before);
        }
    );
}

/// The git commands run from the click on, before the action's own command (`needle`).
fn commands_before(d: &mut Driver, needle: &str) -> Vec<String> {
    d.run_until("the action and its refresh", |app| {
        app.reads_pending == 0 && idle(app) && jobs_and_their_refresh_done(app)
    });
    let log: Vec<String> = ctrlgit_core::get_git_command_log()
        .into_iter()
        .map(|entry| entry.command)
        .collect();
    assert!(
        log.iter().any(|command| command.contains(needle)),
        "{needle} did not run: {log:#?}"
    );
    log.into_iter()
        .take_while(|command| !command.contains(needle))
        .collect()
}

/// Without the settings, nothing changes: a merge asks nothing and starts no git process before
/// its `git merge`, whether the list of changes is fresh or may be old, and whether something
/// stands in the way or not (the configuration is read in process). With `merge.autoStash` on
/// and something in the way, the history is read with git before the question.
#[test]
fn e2e_a_merge_without_the_autostash_settings_starts_no_git_process_first() {
    run_isolated!(
        "e2e_a_merge_without_the_autostash_settings_starts_no_git_process_first",
        |area| {
            let (_, me) = in_the_way(area, None);
            let root_path = me.clone();
            // Nothing in the way first: `x` back as it was.
            fs::remove_dir_all(me.join("x")).expect("remove x/");
            git(&me, &["checkout", "-q", "--", "x"]);
            // A change of the user's that the merge leaves alone.
            fs::write(me.join("a.txt"), "base, changed\n").expect("edit a.txt");
            let mut d = opened(&me);
            let root = d.app.repo_root.clone();
            let merge_and_back = |d: &mut Driver, fresh: bool| -> Vec<String> {
                d.app.refresh_state();
                d.run_until("the list of changes", idle);
                d.app.working_read_at = Some(if fresh {
                    std::time::Instant::now()
                } else {
                    std::time::Instant::now() - Duration::from_secs(10)
                });
                assert_eq!(d.app.shown_list_may_be_old(&root), !fresh);
                ctrlgit_core::clear_git_command_log();
                d.app.merge_into_current(&root, "feature".into());
                let before = commands_before(d, " merge ");
                assert!(d.app.prompt_modal.is_none());
                assert_eq!(
                    super::rewrite::rev(&root_path, "HEAD"),
                    super::rewrite::rev(&root_path, "feature"),
                    "{}",
                    status_text(&d.app)
                );
                git(&root_path, &["reset", "-q", "--keep", "HEAD~1"]);
                before
            };
            let mut counts = Vec::new();
            for fresh in [true, false] {
                let before = merge_and_back(&mut d, fresh);
                assert!(before.is_empty(), "fresh {fresh}: {before:#?}");
                counts.push(before.len());
            }
            // Something in the way, the settings off: git's merge leaves `x/` alone.
            fs::remove_file(me.join("x")).expect("delete x");
            fs::create_dir(me.join("x")).expect("create x/");
            fs::write(me.join("x/build.log"), "ignored\n").expect("write x/build.log");
            for fresh in [true, false] {
                let before = merge_and_back(&mut d, fresh);
                // Its reset would delete `x/` if git refused the merge: whether it is a merge at
                // all is asked first (`ops::refused_merge`), and nothing of the autostash.
                assert_eq!(
                    before,
                    ["git merge-base --is-ancestor HEAD feature"],
                    "in the way, fresh {fresh}"
                );
                assert!(me.join("x/build.log").is_file());
                counts.push(before.len());
            }
            // `merge.autoStash` on: the history, then the question.
            git(&me, &["config", "merge.autoStash", "true"]);
            let mut asked_counts = Vec::new();
            for fresh in [true, false] {
                d.app.refresh_state();
                d.run_until("the list of changes", idle);
                d.app.working_read_at = Some(if fresh {
                    std::time::Instant::now()
                } else {
                    std::time::Instant::now() - Duration::from_secs(10)
                });
                ctrlgit_core::clear_git_command_log();
                d.app.merge_into_current(&root, "feature".into());
                asked(&mut d, "merge", "merge.autoStash");
                let log: Vec<String> = ctrlgit_core::get_git_command_log()
                    .into_iter()
                    .map(|entry| entry.command)
                    .collect();
                assert!(
                    !log.iter().any(|command| command.contains(" merge ")),
                    "{log:#?}"
                );
                asked_counts.push(log);
                d.click_label("Cancel");
                d.run_until("nothing running", |app| app.reads_pending == 0 && idle(app));
            }
            eprintln!(
                "git processes before `git merge`, settings off (fresh, old, in the way fresh, \
                 in the way old): {counts:?}; merge.autoStash on and in the way, before the \
                 question: fresh {:?}, old {:?}",
                asked_counts[0], asked_counts[1]
            );
        }
    );
}

/// `origin/main` one commit ahead of `me` (another clone pushed `theirs.txt`), fetched: a pull
/// has something to merge. Returns that commit.
fn theirs_pushed(area: &Path, origin: &Path, me: &Path) -> String {
    let other = clone_of(area, origin, "other");
    fs::write(other.join("theirs.txt"), "theirs\n").expect("write theirs.txt");
    git(&other, &["add", "theirs.txt"]);
    git(&other, &["commit", "-qm", "theirs"]);
    git(&other, &["push", "-q", "origin", "main"]);
    git(me, &["fetch", "-q"]);
    super::rewrite::rev(&other, "HEAD")
}

/// Whether the git the window runs reads `pull.autoStash` (2.51 and later), once its check
/// answered (it is what the pull's question reads too, with no git process).
fn git_reads_pull_autostash(d: &mut Driver) -> bool {
    d.run_until("the git check", |app| app.git_check.installation.is_some());
    ctrlgit_core::ops::git_version(&d.app.repo_root)
        .is_none_or(|(major, minor, _)| (major, minor) >= ctrlgit_core::ops::PULL_AUTOSTASH_GIT)
}

/// The release review of 0.30.1, I1: with *Pull with autostash* off and only `pull.autoStash`
/// on in the git configuration, git 2.51 and later autostash a pull all the same, and the Pull
/// asks first; *Cancel* does nothing, *Stash Anyway* bins `x/build.log` and pulls. An older git
/// ignores the setting: nothing is asked, and its merge leaves `x/` alone.
#[test]
fn e2e_a_pull_with_pull_autostash_asks_first() {
    run_isolated!("e2e_a_pull_with_pull_autostash_asks_first", |area| {
        let (origin, me) = in_the_way(area, Some("pull.autoStash"));
        let theirs = theirs_pushed(area, &origin, &me);
        let main = super::rewrite::rev(&me, "main");
        let mut d = opened(&me);
        d.app.config.pull_autostash = false;
        if !git_reads_pull_autostash(&mut d) {
            eprintln!("this git ignores pull.autoStash: no question");
            d.app.execute_palette_command(PaletteCommand::PullMerge);
            d.run_until("the pull and its refresh", |app| {
                app.reads_pending == 0 && idle(app) && jobs_and_their_refresh_done(app)
            });
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(super::rewrite::rev(&me, "HEAD"), theirs);
            assert!(me.join("x/build.log").is_file());
            return;
        }
        let pull_asks = |d: &mut Driver| {
            d.app.execute_palette_command(PaletteCommand::PullMerge);
            d.run_until("the autostash question", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::GitAutostashConfirm { .. })
                )
            });
            d.settle();
            let question = d
                .visible_labels()
                .into_iter()
                .find(|label| label.contains("To keep"))
                .unwrap_or_else(|| panic!("no question: {:?}", d.visible_labels()));
            assert!(
                question.starts_with(
                    "Before the pull, git's autostash (pull.autoStash is on in the git \
                     configuration) saves"
                ) && question.contains("(1 file):\n  x/build.log\n"),
                "{question}"
            );
        };
        pull_asks(&mut d);
        cancelled(&mut d, &me, &main);
        pull_asks(&mut d);
        stashed_anyway(&mut d, &me, &theirs, "Pull (merge) completed");
    });
}

/// Without the autostash settings a pull with *Pull with autostash* off asks nothing and starts
/// no git process before its `git pull`, something in the way or not; with `pull.autoStash`
/// set to false over `merge.autoStash` (git 2.51 and later do not autostash) neither: the
/// setting is read in process, and the git's version is the one the window's check read.
#[test]
fn e2e_a_pull_without_the_autostash_settings_starts_no_git_process_first() {
    run_isolated!(
        "e2e_a_pull_without_the_autostash_settings_starts_no_git_process_first",
        |area| {
            let (origin, me) = in_the_way(area, None);
            let theirs = theirs_pushed(area, &origin, &me);
            let main = super::rewrite::rev(&me, "main");
            // Nothing in the way first: `x` back as it was.
            fs::remove_dir_all(me.join("x")).expect("remove x/");
            git(&me, &["checkout", "-q", "--", "x"]);
            fs::write(me.join("feature.txt"), "mine\n").expect("write feature.txt");
            let mut d = opened(&me);
            d.app.config.pull_autostash = false;
            let reads_pull_autostash = git_reads_pull_autostash(&mut d);
            let root = d.app.repo_root.clone();
            let pull_and_back = |d: &mut Driver| -> Vec<String> {
                d.app.refresh_state();
                d.run_until("the list of changes", idle);
                d.app.working_read_at = Some(std::time::Instant::now());
                assert!(!d.app.shown_list_may_be_old(&root));
                ctrlgit_core::clear_git_command_log();
                d.app.execute_palette_command(PaletteCommand::PullMerge);
                d.run_until("the pull and its refresh", |app| {
                    app.reads_pending == 0 && idle(app) && jobs_and_their_refresh_done(app)
                });
                assert!(d.app.prompt_modal.is_none());
                assert_eq!(
                    super::rewrite::rev(&me, "HEAD"),
                    theirs,
                    "{}",
                    status_text(&d.app)
                );
                let log: Vec<String> = ctrlgit_core::get_git_command_log()
                    .into_iter()
                    .map(|entry| entry.command)
                    .collect();
                git(&me, &["reset", "-q", "--keep", &main]);
                log.into_iter()
                    .take_while(|command| !command.contains(" pull "))
                    .collect()
            };
            let before = pull_and_back(&mut d);
            assert!(before.is_empty(), "nothing in the way: {before:#?}");
            // Something in the way, the settings off: git's merge leaves `x/` alone.
            fs::remove_file(me.join("x")).expect("delete x");
            fs::create_dir(me.join("x")).expect("create x/");
            fs::write(me.join("x/build.log"), "ignored\n").expect("write x/build.log");
            let before = pull_and_back(&mut d);
            // In steps, to look at what was fetched before it is merged (`ops::refused_merge`):
            // nothing of the autostash is read.
            let in_steps = |before: &[String]| {
                let steps = [
                    "git merge-base --is-ancestor ",
                    "git merge --no-autostash ",
                    "git remote",
                    "git ls-remote ",
                ];
                assert_eq!(before[0], "git fetch --update-head-ok --prune");
                let other = before[1..]
                    .iter()
                    .find(|run| !steps.iter().any(|step| run.starts_with(step)));
                assert_eq!(other, None, "{before:#?}");
            };
            in_steps(&before);
            assert!(me.join("x/build.log").is_file());
            if reads_pull_autostash {
                git(&me, &["config", "merge.autoStash", "true"]);
                git(&me, &["config", "pull.autoStash", "false"]);
                let before = pull_and_back(&mut d);
                in_steps(&before);
                assert!(me.join("x/build.log").is_file());
            }
        }
    );
}
