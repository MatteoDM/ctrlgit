//! The drop menu of a branch dragged onto another (`branch.drag-and-drop`), with real git: each
//! entry names the branch it changes, the branch behind is fast-forwarded whichever way it was
//! dragged, and a force push asks first (decision of Q13).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

const FAST_FORWARD: &str = "\u{E6A6} Fast-forward";
const MERGE: &str = "\u{E280} Merge";
const REBASE: &str = "\u{E026} Rebase";
const PUSH: &str = "\u{E4C0} Push";
const PUSH_UPSTREAM: &str = "\u{E2E2} Push";
const FORCE_PUSH: &str = "\u{E4E0} Force Push";
const PULL_REQUEST: &str = "\u{E288} Create Pull Request";

/// The window on `repo`, with an untracked file the drops never touch (the driver waits for a
/// change to know the first read is in).
fn open(repo: &Path) -> Driver {
    fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
    Driver::open(repo)
}

/// Drops `source` on `target` and waits for what the menu asked git on its thread, if anything
/// (how branches past the rows loaded stand, whether a merge commits): on Windows git may answer
/// after the frames of the drop, and the menu is empty until then.
fn drop_answered(d: &mut Driver, source: &str, target: &str) {
    d.drag_label_onto(source, target);
    d.run_until("git's answer to the drop menu", |app| {
        app.branch_drop_menu
            .as_ref()
            .is_none_or(|menu| menu.read.is_none())
    });
}

/// The labels of the drop menu open, in order.
fn drop_menu_labels(d: &Driver) -> Vec<String> {
    d.app
        .branch_drop_menu
        .as_ref()
        .expect("the drop menu is open")
        .actions
        .iter()
        .map(|action| action.label())
        .collect()
}

/// Whether one entry of `labels` starts with `prefix`.
fn offers(labels: &[String], prefix: &str) -> bool {
    labels.iter().any(|label| label.starts_with(prefix))
}

/// Where local branch `name` points, as the window last read it.
fn branch_tip(app: &CtrlGitApp, name: &str) -> Option<String> {
    app.repo_state
        .as_ref()?
        .branches
        .iter()
        .find(|branch| branch.name == name)
        .map(|branch| branch.hash.clone())
}

/// `me`'s `main` behind `origin/main` by two commits pushed from another clone, fetched.
fn main_behind(area: &Path) -> (PathBuf, PathBuf, String) {
    let (origin, me) = origin_and_clone(area, "me");
    let other = clone_of(area, &origin, "other");
    for n in 0..2 {
        fs::write(other.join("theirs.txt"), format!("{n}\n")).expect("write theirs.txt");
        git(&other, &["add", "."]);
        git(&other, &["commit", "-qm", &format!("theirs {n}")]);
    }
    git(&other, &["push", "-q", "origin", "main"]);
    git(&me, &["fetch", "-q"]);
    let theirs = git_stdout(&me, &["rev-parse", "origin/main"])
        .trim()
        .to_string();
    (origin, me, theirs)
}

/// Matteo's gesture: `main`, behind, dragged onto `origin/main` brings `main` up to it. Rebase
/// and Merge, the same fast-forward, are not offered; nor the force push, whose lease would
/// refuse the commits `main` never had, nor a pull request for a branch with nothing new.
#[test]
fn branch_drag_and_drop__main_behind_dropped_on_origin_main_is_fast_forwarded() {
    run_isolated!(
        "branch_drag_and_drop__main_behind_dropped_on_origin_main_is_fast_forwarded",
        |area| {
            let (_origin, me, theirs) = main_behind(area);
            let mut d = open(&me);
            d.drag_label_onto("Local branch main", "Remote branch origin/main");
            let labels = drop_menu_labels(&d);
            assert_eq!(
                labels.first().map(String::as_str),
                Some("\u{E6A6} Fast-forward 'main' to 'origin/main'"),
                "{labels:?}"
            );
            assert!(!offers(&labels, MERGE), "{labels:?}");
            assert!(!offers(&labels, REBASE), "{labels:?}");
            assert!(!offers(&labels, PULL_REQUEST), "{labels:?}");
            assert!(!labels.iter().any(|l| l.starts_with(PUSH)), "{labels:?}");
            // A leased force push would be refused: every commit only origin/main has is one
            // main never had.
            assert!(!offers(&labels, FORCE_PUSH), "{labels:?}");
            d.click_label("\u{E6A6} Fast-forward 'main' to 'origin/main'");
            d.run_until("main fast-forwarded to origin/main", |app| {
                app.branch_drop_menu.is_none()
                    && branch_tip(app, "main").as_deref() == Some(theirs.as_str())
            });
            assert_eq!(git_stdout(&me, &["rev-parse", "main"]).trim(), theirs);
            assert!(me.join("theirs.txt").exists(), "the working tree moved too");
        },
    );
}

/// The other way, `origin/main` dropped on `main` behind it: only the fast-forward (no merge or
/// rebase doing the same), and no push back of a branch with nothing to push.
#[test]
fn branch_drag_and_drop__origin_main_dropped_on_main_behind_offers_only_the_fast_forward() {
    run_isolated!(
        "branch_drag_and_drop__origin_main_dropped_on_main_behind_offers_only_the_fast_forward",
        |area| {
            let (_origin, me, theirs) = main_behind(area);
            let mut d = open(&me);
            d.drag_label_onto("Remote branch origin/main", "Local branch main");
            let labels = drop_menu_labels(&d);
            assert_eq!(
                labels,
                [
                    "\u{E6A6} Fast-forward 'main' to 'origin/main'".to_string(),
                    "\u{E30C} Compare 'main' with 'origin/main'".to_string(),
                ]
            );
            d.click_label("\u{E6A6} Fast-forward 'main' to 'origin/main'");
            d.run_until("main fast-forwarded to origin/main", |app| {
                branch_tip(app, "main").as_deref() == Some(theirs.as_str())
            });
        },
    );
}

/// `origin/main` dropped on `main` ahead of it: *Push 'main' to 'origin/main'* (it was offered
/// only when `main` was behind, where it pushed nothing), no *set upstream* for the branch that
/// tracks it already, and no merge or rebase that would do nothing.
#[test]
fn branch_drag_and_drop__origin_main_dropped_on_main_ahead_pushes_main_there() {
    run_isolated!(
        "branch_drag_and_drop__origin_main_dropped_on_main_ahead_pushes_main_there",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            fs::write(me.join("mine.txt"), "mine\n").expect("write mine.txt");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "mine"]);
            let mine = git_stdout(&me, &["rev-parse", "main"]).trim().to_string();
            let mut d = open(&me);
            d.drag_label_onto("Remote branch origin/main", "Local branch main");
            let labels = drop_menu_labels(&d);
            assert_eq!(
                labels.first().map(String::as_str),
                Some("\u{E4C0} Push 'main' to 'origin/main'"),
                "{labels:?}"
            );
            assert!(!offers(&labels, FAST_FORWARD), "{labels:?}");
            assert!(!offers(&labels, MERGE), "{labels:?}");
            assert!(!offers(&labels, REBASE), "{labels:?}");
            assert!(
                !labels.iter().any(|l| l.contains("and set upstream")),
                "main tracks origin/main already: {labels:?}"
            );
            d.click_label("\u{E4C0} Push 'main' to 'origin/main'");
            d.run_until("main pushed", |app| {
                app.branch_drop_menu.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });
            assert_eq!(git_stdout(&origin, &["rev-parse", "main"]).trim(), mine);
        },
    );
}

/// Two local branches: the one dragged, behind the one it is dropped on, is fast-forwarded to it
/// (before, the menu only said the other one contained it).
#[test]
fn branch_drag_and_drop__the_local_branch_dragged_behind_is_fast_forwarded() {
    run_isolated!(
        "branch_drag_and_drop__the_local_branch_dragged_behind_is_fast_forwarded",
        |area| {
            let repo = fixture_repo(area);
            let topic = commit_on_branch(&repo, "topic", "topic.txt");
            let mut d = open(&repo);
            d.drag_label_onto("Local branch main", "Local branch topic");
            let labels = drop_menu_labels(&d);
            assert_eq!(
                labels.first().map(String::as_str),
                Some("\u{E6A6} Fast-forward 'main' to 'topic'"),
                "{labels:?}"
            );
            assert!(!offers(&labels, MERGE), "{labels:?}");
            assert_eq!(
                d.app.branch_drop_menu.as_ref().and_then(|m| m.note.clone()),
                None
            );
            d.click_label("\u{E6A6} Fast-forward 'main' to 'topic'");
            d.run_until("main fast-forwarded to topic", |app| {
                branch_tip(app, "main").as_deref() == Some(topic.as_str())
            });
            assert!(repo.join("topic.txt").exists());
        },
    );
}

/// A branch rewritten after it was pushed, dropped on its remote branch: they have diverged, so
/// the plain pushes git would refuse are not offered and the menu says what to do; *Force Push
/// (with lease)* opens **Confirm Force Push**, which says what it replaces, and pushes nothing
/// until *Force Push with Lease* is clicked.
#[test]
fn branch_drag_and_drop__a_force_push_from_the_menu_asks_first() {
    run_isolated!(
        "branch_drag_and_drop__a_force_push_from_the_menu_asks_first",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            fs::write(me.join("mine.txt"), "mine\n").expect("write mine.txt");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "mine"]);
            git(&me, &["push", "-q", "origin", "main"]);
            let pushed = git_stdout(&me, &["rev-parse", "main"]).trim().to_string();
            git(&me, &["commit", "-q", "--amend", "-m", "mine, reworded"]);
            let rewritten = git_stdout(&me, &["rev-parse", "main"]).trim().to_string();
            let mut d = open(&me);
            d.drag_label_onto("Local branch main", "Remote branch origin/main");
            let labels = drop_menu_labels(&d);
            assert!(!labels.iter().any(|l| l.starts_with(PUSH)), "{labels:?}");
            assert!(
                !labels.iter().any(|l| l.starts_with(PUSH_UPSTREAM)),
                "{labels:?}"
            );
            assert!(
                offers(&labels, MERGE) && offers(&labels, REBASE),
                "{labels:?}"
            );
            assert_eq!(
                d.app
                    .branch_drop_menu
                    .as_ref()
                    .and_then(|m| m.note.clone())
                    .as_deref(),
                Some(
                    "'main' and 'origin/main' have diverged: merge or rebase first, or force push."
                )
            );
            d.click_label("\u{E4E0} Force Push 'main' to 'origin/main'…");
            d.settle();
            match d.app.prompt_modal.as_ref() {
                Some(PromptModal::ForcePushConfirm {
                    branch,
                    reason,
                    dropped: Some(_),
                    ..
                }) => {
                    assert_eq!(branch, "main");
                    assert!(
                        reason.starts_with("Replaces 'origin/main' with 'main'"),
                        "{reason}"
                    );
                }
                _ => panic!("Confirm Force Push opens first"),
            }
            assert!(
                !d.has("Force Push (--force)"),
                "no unleased push for the drop"
            );
            assert_eq!(git_stdout(&origin, &["rev-parse", "main"]).trim(), pushed);
            d.click_label("Force Push with Lease");
            d.run_until("the force push", |app| {
                app.prompt_modal.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });
            assert_eq!(
                git_stdout(&origin, &["rev-parse", "main"]).trim(),
                rewritten
            );
        },
    );
}

/// A local branch dropped on a remote's row: as on the remote branch of its name when there is
/// one (`main`, behind, is fast-forwarded), published there when there is none.
#[test]
fn branch_drag_and_drop__a_branch_dropped_on_a_remote_row_acts_as_on_its_remote_branch() {
    run_isolated!(
        "branch_drag_and_drop__a_branch_dropped_on_a_remote_row_acts_as_on_its_remote_branch",
        |area| {
            let (origin, me, _theirs) = main_behind(area);
            git(&me, &["branch", "topic", "main"]);
            let topic = git_stdout(&me, &["rev-parse", "topic"]).trim().to_string();
            let mut d = open(&me);
            d.drag_label_onto("Local branch main", "Remote origin");
            let labels = drop_menu_labels(&d);
            assert_eq!(
                labels.first().map(String::as_str),
                Some("\u{E6A6} Fast-forward 'main' to 'origin/main'"),
                "{labels:?}"
            );
            assert!(!labels.iter().any(|l| l.starts_with(PUSH)), "{labels:?}");
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.branch_drop_menu.is_none());

            d.drag_label_onto("Local branch topic", "Remote origin");
            let labels = drop_menu_labels(&d);
            assert_eq!(
                labels,
                [
                    "\u{E4C0} Push 'topic' to 'origin/topic'".to_string(),
                    "\u{E2E2} Push 'topic' and set upstream to 'origin/topic'".to_string(),
                ]
            );
            d.click_label("\u{E2E2} Push 'topic' and set upstream to 'origin/topic'");
            d.run_until("topic published", |app| {
                app.branch_drop_menu.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });
            assert_eq!(git_stdout(&origin, &["rev-parse", "topic"]).trim(), topic);
            assert_eq!(
                git_stdout(&me, &["rev-parse", "--abbrev-ref", "topic@{upstream}"]).trim(),
                "origin/topic"
            );
        },
    );
}

/// Someone else's commits on the remote branch: *Force Push with Lease* refuses them, and what it says
/// points to a merge or a rebase, not to the plain `--force` the dialog does not offer here.
#[test]
fn branch_drag_and_drop__a_refused_force_push_says_to_merge_or_rebase_first() {
    run_isolated!(
        "branch_drag_and_drop__a_refused_force_push_says_to_merge_or_rebase_first",
        |area| {
            let (origin, me, theirs) = main_behind(area);
            fs::write(me.join("mine.txt"), "mine\n").expect("write mine.txt");
            git(&me, &["add", "mine.txt"]);
            git(&me, &["commit", "-qm", "mine"]);
            let mut d = open(&me);
            d.drag_label_onto("Local branch main", "Remote branch origin/main");
            d.click_label("\u{E4E0} Force Push 'main' to 'origin/main'…");
            d.settle();
            d.click_label("Force Push with Lease");
            d.run_until("the force push refused", |app| {
                app.prompt_modal.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });
            let said = status_text(&d.app);
            // What matters first, where the status bar shows it at 1280 points: refused, nothing
            // pushed, someone else's commit; not git's error (the targeted review of 0.32, minor 18).
            assert!(
                said.starts_with("Nothing pushed: 'origin/main' has 2 commit(s) 'main' never had"),
                "{said}"
            );
            assert!(said.contains("Merge or rebase them first."), "{said}");
            assert!(
                !said.contains("--force") && !said.contains("Git error"),
                "{said}"
            );
            assert!(crate::app::is_failure_status(&said), "{said}");
            // A window 1280 pixels wide shows those words in the status bar, not elided.
            d.viewport = vec2(1280.0, 800.0) / ctrlgit_core::config::UI_ZOOM_BASE;
            d.settle();
            let key = "Nothing pushed: 'origin/main' has 2 commit(s) 'main' never had";
            let shown = d
                .texts
                .iter()
                .find(|hit| hit.text.starts_with(ctrlgit_core::ops::NOTHING_PUSHED))
                .map(|hit| hit.rows.first().copied().unwrap_or_default())
                .expect("the status bar shows the refusal");
            assert!(
                shown > key.chars().count(),
                "{shown} characters shown of {said}"
            );
            assert_eq!(git_stdout(&origin, &["rev-parse", "main"]).trim(), theirs);
        },
    );
}

/// The remote moved since it was last fetched: the push the menu offered is refused, and the
/// status says in one sentence what to do, not only git's words (the targeted review of 0.32,
/// minor 20).
#[test]
fn branch_drag_and_drop__a_push_the_remote_refuses_says_to_fetch_and_integrate_first() {
    run_isolated!(
        "branch_drag_and_drop__a_push_the_remote_refuses_says_to_fetch_and_integrate_first",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            fs::write(other.join("theirs.txt"), "theirs\n").expect("write theirs.txt");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "theirs"]);
            git(&other, &["push", "-q", "origin", "main"]);
            let theirs = git_stdout(&other, &["rev-parse", "HEAD"])
                .trim()
                .to_string();
            fs::write(me.join("mine.txt"), "mine\n").expect("write mine.txt");
            git(&me, &["add", "mine.txt"]);
            git(&me, &["commit", "-qm", "mine"]);
            let mut d = open(&me);
            d.drag_label_onto("Local branch main", "Remote branch origin/main");
            d.click_label("\u{E4C0} Push 'main' to 'origin/main'");
            d.run_until("the push refused", |app| {
                app.branch_drop_menu.is_none() && jobs_and_their_refresh_done(app)
            });
            let said = status_text(&d.app);
            assert_eq!(
                said,
                "Nothing pushed: 'origin/main' has commits 'main' lacks. Fetch, then merge or rebase 'main' and push again.",
            );
            assert!(crate::app::is_failure_status(&said), "{said}");
            assert_eq!(git_stdout(&origin, &["rev-parse", "main"]).trim(), theirs);
        },
    );
}

/// With `push.followTags`, the push the remote refuses for the branch still sends the
/// annotated tag on it: the status says the tag went and what was not done, never *Nothing
/// pushed*, and the tag's label knows it is on `origin` before any fetch (the targeted review of
/// 0.33, I1).
#[test]
fn branch_drag_and_drop__a_refused_push_that_sent_a_tag_says_so_and_marks_it_published() {
    run_isolated!(
        "branch_drag_and_drop__a_refused_push_that_sent_a_tag_says_so_and_marks_it_published",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            let other = clone_of(area, &origin, "other");
            fs::write(other.join("theirs.txt"), "theirs\n").expect("write theirs.txt");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "theirs"]);
            git(&other, &["push", "-q", "origin", "main"]);
            fs::write(me.join("mine.txt"), "mine\n").expect("write mine.txt");
            git(&me, &["add", "mine.txt"]);
            git(&me, &["commit", "-qm", "mine"]);
            git(&me, &["tag", "-a", "rel", "-m", "release"]);
            git(&me, &["config", "push.followTags", "true"]);
            let mut d = open(&me);
            d.drag_label_onto("Local branch main", "Remote branch origin/main");
            d.click_label("\u{E4C0} Push 'main' to 'origin/main'");
            d.run_until("the push refused and the tag read as published", |app| {
                app.branch_drop_menu.is_none()
                    && jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.tags_on_remotes.contains_key("rel"))
            });
            assert!(
                git_stdout(&origin, &["tag", "-l"])
                    .lines()
                    .any(|t| t == "rel"),
                "git pushed the tag"
            );
            let said = status_text(&d.app);
            assert_eq!(
                said,
                "Pushed tag 'rel'; not done: 'origin/main' has commits 'main' lacks. Fetch, then merge or rebase 'main' and push again.",
            );
            assert!(crate::app::is_failure_status(&said), "{said}");
            let on = &d.app.repo_state.as_ref().unwrap().tags_on_remotes["rel"];
            assert_eq!(on.same_commit, vec!["origin".to_string()]);
        },
    );
}

/// A merge into a branch not checked out checks it out first; git then refuses the merge (a
/// change in the working tree it would overwrite): the status says which branch is checked out
/// now (the targeted review of 0.32, minor 23).
#[test]
fn branch_drag_and_drop__a_refused_merge_into_another_branch_says_it_is_checked_out_now() {
    run_isolated!(
        "branch_drag_and_drop__a_refused_merge_into_another_branch_says_it_is_checked_out_now",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            commit_on(&me, "main", "shared.txt");
            git(&me, &["branch", "into", "main"]);
            git(&me, &["branch", "topic", "main"]);
            commit_on(&me, "into", "into.txt");
            git(&me, &["checkout", "-q", "topic"]);
            fs::write(me.join("shared.txt"), "topic\n").expect("write shared.txt");
            git(&me, &["commit", "-qam", "topic"]);
            git(&me, &["checkout", "-q", "main"]);
            // Carried over by the checkout of `into`, overwritten by the merge of `topic`.
            fs::write(me.join("shared.txt"), "mine\n").expect("write shared.txt");
            let mut d = Driver::open(&me);
            d.drag_label_onto("Local branch topic", "Local branch into");
            d.click_label("\u{E280} Merge 'topic' into 'into'");
            d.run_until("the merge refused", jobs_and_their_refresh_done);
            let said = status_text(&d.app);
            assert!(
                said.starts_with(
                    "Merge into 'into' failed: 'into' is checked out now, no longer 'main'. "
                ),
                "{said}"
            );
            assert!(said.contains("would be overwritten"), "{said}");
            assert_eq!(
                git_stdout(&me, &["branch", "--show-current"]).trim(),
                "into"
            );
            assert_eq!(fs::read_to_string(me.join("shared.txt")).unwrap(), "mine\n");
        },
    );
}

/// The gesture of a drop of a branch on its upstream, without the drag (the targeted review of
/// 0.32, minor 22): *Git: Fast-forward Branch to Its Upstream…* lists the branches behind their
/// upstream with nothing of their own, and the menu of such a branch offers it; neither checks
/// it out. A branch with commits of its own is not offered.
#[test]
fn branch_fast_forward__a_branch_behind_its_upstream_from_the_palette_and_its_menu() {
    run_isolated!(
        "branch_fast_forward__a_branch_behind_its_upstream_from_the_palette_and_its_menu",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            for name in ["one", "two", "own"] {
                git(&me, &["branch", name, "main"]);
                git(&me, &["push", "-q", "-u", "origin", name]);
            }
            let other = clone_of(area, &origin, "other");
            for name in ["one", "two", "own"] {
                git(&other, &["checkout", "-q", name]);
                fs::write(other.join(format!("{name}.txt")), "theirs\n").expect("write");
                git(&other, &["add", "."]);
                git(&other, &["commit", "-qm", name]);
                git(&other, &["push", "-q", "origin", name]);
            }
            commit_on(&me, "own", "mine.txt");
            git(&me, &["fetch", "-q"]);
            // A branch whose upstream is a local branch (`branch.local.remote = .`).
            git(&me, &["branch", "-q", "--track", "local", "main"]);
            commit_on(&me, "main", "ahead.txt");
            let mut d = open(&me);

            super::palette::palette_with(&mut d, "fast-forward branch to its upstream");
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::FastForwardToUpstream)
            );
            let offered: Vec<(&str, &str)> = d
                .app
                .command_palette
                .pick_items
                .iter()
                .map(|item| (item.value.as_str(), item.detail.as_str()))
                .collect();
            assert_eq!(
                offered,
                [
                    ("local", "1 behind 'main'"),
                    ("one", "1 behind 'origin/one'"),
                    ("two", "1 behind 'origin/two'")
                ]
            );
            d.type_text("one");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("'one' fast-forwarded", jobs_and_their_refresh_done);
            assert_eq!(
                git_stdout(&me, &["rev-parse", "one"]),
                git_stdout(&me, &["rev-parse", "origin/one"])
            );
            assert_eq!(
                git_stdout(&me, &["branch", "--show-current"]).trim(),
                "main"
            );
            assert_eq!(status_text(&d.app), "Fast-forwarded 'one' to 'origin/one'");

            d.context_click_label("Local branch own");
            assert!(
                !d.visible_labels()
                    .iter()
                    .any(|l| l.contains("Fast-forward 'own'")),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.context_click_label("Local branch two");
            d.click_label("\u{E6A6} Fast-forward 'two' to 'origin/two'");
            d.run_until("'two' fast-forwarded", jobs_and_their_refresh_done);
            assert_eq!(
                git_stdout(&me, &["rev-parse", "two"]),
                git_stdout(&me, &["rev-parse", "origin/two"])
            );

            // The counter-review of phase 4: the local upstream is `main`, not `refs/remotes/main`.
            d.context_click_label("Local branch local");
            d.click_label("\u{E6A6} Fast-forward 'local' to 'main'");
            d.run_until("'local' fast-forwarded", jobs_and_their_refresh_done);
            assert_eq!(
                git_stdout(&me, &["rev-parse", "local"]),
                git_stdout(&me, &["rev-parse", "main"]),
                "{}",
                status_text(&d.app)
            );
            assert_eq!(
                git_stdout(&me, &["branch", "--show-current"]).trim(),
                "main"
            );

            super::palette::palette_with(&mut d, "fast-forward branch to its upstream");
            assert!(
                d.has("No branch is behind its upstream without commits of its own: Fetch first"),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

/// `count` commits more on `repo`'s `main`, one a second (`git fast-import`), each writing its
/// number in `touching` when given, else changing no file.
fn main_longer_by(repo: &Path, count: usize, touching: Option<&str>) {
    main_longer_by_from(repo, count, touching, 1_700_000_000);
}

/// [`main_longer_by`] with the first commit made at `date` (seconds), the next ones a second
/// apart each.
fn main_longer_by_from(repo: &Path, count: usize, touching: Option<&str>, date: u64) {
    use std::io::Write as _;
    let mut stream = String::new();
    for n in 0..count {
        let message = format!("main {n}");
        let from = if n == 0 {
            "from refs/heads/main^0\n"
        } else {
            ""
        };
        let change = touching.map_or(String::new(), |file| {
            let content = format!("{n}\n");
            format!("M 100644 inline {file}\ndata {}\n{content}", content.len())
        });
        stream.push_str(&format!(
            "commit refs/heads/main\ncommitter E2E <e2e@example.invalid> {} +0000\ndata {}\n{message}\n{from}{change}\n",
            date + n as u64,
            message.len()
        ));
    }
    let mut import = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    import
        .stdin
        .take()
        .expect("fast-import's input")
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    git(repo, &["reset", "-q", "--hard", "main"]);
}

/// A commit of `file` on `branch` of `repo`, which is left checked out on `main`.
fn commit_on(repo: &Path, branch: &str, file: &str) {
    git(repo, &["checkout", "-q", branch]);
    fs::write(repo.join(file), format!("{file}\n")).expect("write the file");
    git(repo, &["add", "--", file]);
    git(repo, &["commit", "-qm", file]);
    git(repo, &["checkout", "-q", "main"]);
}

/// The review of 0.32, I1: two branches that diverged in the first rows of a history longer than
/// the page loaded (their base one commit below) are said diverged, as over the whole history:
/// no fast-forward or plain push that git refuses, the note says so. Before, the walk that
/// could not reach the roots answered "not known", and the menu offered both.
#[test]
fn branch_drag_and_drop__branches_diverged_atop_a_history_longer_than_the_page_are_said_diverged() {
    run_isolated!(
        "branch_drag_and_drop__branches_diverged_atop_a_history_longer_than_the_page_are_said_diverged",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            main_longer_by(&me, 300, None);
            git(&me, &["push", "-q", "origin", "main"]);
            git(&me, &["branch", "div", "main"]);
            git(&me, &["push", "-q", "-u", "origin", "div"]);
            let other = clone_of(area, &origin, "other");
            commit_on(&other, "div", "theirs.txt");
            git(&other, &["push", "-q", "origin", "div"]);
            commit_on(&me, "div", "mine.txt");
            git(&me, &["branch", "aaa", "main"]);
            git(&me, &["branch", "bbb", "main"]);
            commit_on(&me, "aaa", "aaa.txt");
            commit_on(&me, "bbb", "bbb.txt");
            git(&me, &["fetch", "-q"]);
            fs::write(me.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
            let mut d = Driver::open_with_config(
                &me,
                CtrlGitConfig {
                    initial_load_commits: 100,
                    ..test_config()
                },
            );
            let rows = d.app.repo_state.as_ref().map_or(0, |repo| repo.rows.len());
            // What read the rows, and why more were asked: the whole history was there once on
            // CI (macOS, 0.34 phase 4b), probably from
            // `graph_load_more__rows_read_before_the_first_frame_ask_for_no_page`.
            assert!(
                rows < 300,
                "a page of the history: {rows} rows, commit limit {}; the reads:\n{}",
                d.app.commit_limit,
                crate::test_trace::notes("graph")
            );
            let note = |d: &Driver| {
                d.app
                    .branch_drop_menu
                    .as_ref()
                    .and_then(|menu| menu.note.clone())
            };

            drop_answered(&mut d, "Local branch div", "Remote branch origin/div");
            let labels = drop_menu_labels(&d);
            assert!(!offers(&labels, FAST_FORWARD), "{labels:?}");
            assert!(!labels.iter().any(|l| l.starts_with(PUSH)), "{labels:?}");
            assert!(
                offers(&labels, MERGE) && offers(&labels, REBASE) && offers(&labels, FORCE_PUSH),
                "{labels:?}"
            );
            assert_eq!(
                note(&d).as_deref(),
                Some("'div' and 'origin/div' have diverged: merge or rebase first, or force push.")
            );
            d.key(Key::Escape, Modifiers::NONE);

            drop_answered(&mut d, "Remote branch origin/div", "Local branch div");
            let labels = drop_menu_labels(&d);
            assert!(!offers(&labels, FAST_FORWARD), "{labels:?}");
            assert!(!labels.iter().any(|l| l.starts_with(PUSH)), "{labels:?}");
            assert!(offers(&labels, MERGE), "{labels:?}");
            d.key(Key::Escape, Modifiers::NONE);

            drop_answered(&mut d, "Local branch aaa", "Local branch bbb");
            let labels = drop_menu_labels(&d);
            assert!(!offers(&labels, FAST_FORWARD), "{labels:?}");
            assert!(
                offers(&labels, MERGE) && offers(&labels, REBASE),
                "{labels:?}"
            );
            d.key(Key::Escape, Modifiers::NONE);

            // A branch ahead is still known as such.
            drop_answered(&mut d, "Local branch aaa", "Local branch main");
            let labels = drop_menu_labels(&d);
            assert_eq!(
                labels.first().map(String::as_str),
                Some("\u{E6A6} Fast-forward 'main' to 'aaa'"),
                "{labels:?}"
            );
        },
    );
}

/// The review of 0.32, I9: *Rebase 'topic' onto 'other'*, `topic` not checked out and a file
/// changed in the working tree, is refused as `git rebase other topic` refuses it, before it
/// switches: `main` stays checked out with its change, `topic` does not move. Before, CtrlGit
/// checked `topic` out first and then the rebase was refused, leaving `topic` checked out.
#[test]
fn branch_drag_and_drop__a_refused_rebase_of_another_branch_leaves_the_branch_checked_out() {
    run_isolated!(
        "branch_drag_and_drop__a_refused_rebase_of_another_branch_leaves_the_branch_checked_out",
        |area| {
            let repo = fixture_repo(area); // dir/b.txt changed
            let topic = commit_on_branch(&repo, "topic", "topic.txt");
            commit_on_branch(&repo, "other", "other.txt");
            let mut d = open(&repo);
            d.drag_label_onto("Local branch topic", "Local branch other");
            d.click_label("\u{E026} Rebase 'topic' onto 'other'");
            d.run_until("the rebase refused", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && status_text(app).contains("Rebase failed")
            });
            let said = status_text(&d.app);
            assert!(said.contains("unstaged changes"), "{said}");
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "main"
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "topic"]).trim(), topic);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read dir/b.txt"),
                "bee changed\n"
            );
            assert!(!repo.join("topic.txt").exists());

            // With `rebase.autoStash` git stashes the change, rebases `topic` and puts the change
            // back there: `topic` is checked out, with it.
            git(&repo, &["config", "rebase.autoStash", "true"]);
            d.drag_label_onto("Local branch topic", "Local branch other");
            d.click_label("\u{E026} Rebase 'topic' onto 'other'");
            d.run_until("the rebase", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && status_text(app).starts_with("Rebased 'topic' onto 'other'")
            });
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "topic"
            );
            assert!(git_output_ok(
                &repo,
                &["merge-base", "--is-ancestor", "other", "topic"]
            ));
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read dir/b.txt"),
                "bee changed\n"
            );
        },
    );
}

/// A history filtered by path is read with `--parents`: each row's parents are the nearest
/// commits shown, and git's simplification drops the side of a merge that took nothing of it for
/// the path. `side`, merged into `main` with `-s ours`, is then reached by no row of `main`,
/// whose rows and `side`'s leave the page at the same commit: the rows must not prove them
/// diverged (they can't tell), and *Fast-forward 'side' to 'main'* stays offered.
#[test]
fn branch_drag_and_drop__a_history_filtered_by_path_never_proves_two_branches_diverged() {
    run_isolated!(
        "branch_drag_and_drop__a_history_filtered_by_path_never_proves_two_branches_diverged",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create the repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f.txt"), "base\n").expect("write f.txt");
            git(&repo, &["add", "f.txt"]);
            git(&repo, &["commit", "-qm", "base"]);
            main_longer_by(&repo, 300, Some("f.txt"));
            git(&repo, &["checkout", "-q", "-b", "side"]);
            fs::write(repo.join("f.txt"), "side\n").expect("write f.txt");
            git(&repo, &["commit", "-qam", "side"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("f.txt"), "main\n").expect("write f.txt");
            git(&repo, &["commit", "-qam", "main"]);
            git(
                &repo,
                &[
                    "merge", "-q", "-s", "ours", "--no-ff", "side", "-m", "merge",
                ],
            );
            fs::write(repo.join("f.txt"), "after\n").expect("write f.txt");
            git(&repo, &["commit", "-qam", "after"]);
            let repo = canonical_path(&repo).expect("canonical repository");
            fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
            let mut d = Driver::open_with_config(
                &repo,
                CtrlGitConfig {
                    initial_load_commits: 100,
                    ..test_config()
                },
            );
            d.app.set_graph_path_filter(Some("f.txt".to_string()));
            d.run_until("the history filtered by f.txt", |app| {
                !app.is_refreshing
                    && app.repo_state.as_ref().is_some_and(|repo| {
                        matches!(repo.filter, Some(ctrlgit_core::types::Filter::Path { .. }))
                            && repo.rows.first().is_some_and(|row| row.subject == "after")
                    })
            });
            d.settle();
            let state = d.app.repo_state.as_ref().expect("the repository read");
            assert!(state.rows.len() < 300, "a page: {} rows", state.rows.len());
            assert!(
                !state.rows.iter().any(|row| row.subject == "merge"),
                "the merge is simplified away"
            );

            drop_answered(&mut d, "Local branch side", "Local branch main");
            let labels = drop_menu_labels(&d);
            assert!(
                labels
                    .iter()
                    .any(|l| l == "\u{E6A6} Fast-forward 'side' to 'main'"),
                "{labels:?}"
            );
        },
    );
}

/// The counter-review of 0.32's I9: *Rebase 'topic' onto 'other'*, `topic` not checked out and
/// adding `t`, which the working tree has untracked. `git rebase other topic` would replay the
/// commit onto `other`, stop on `t` with HEAD detached, and neither *Abort* nor *Skip* would get
/// out; the checkout CtrlGit ran first refused instead. Refused as that checkout refused, before
/// anything runs: `main` stays checked out, no rebase in progress, `t` untouched. With a tracked
/// change too and `rebase.autoStash`, the same refusal, before git stashes anything.
#[test]
fn branch_drag_and_drop__a_rebase_of_another_branch_that_would_overwrite_an_untracked_file_is_refused()
 {
    run_isolated!(
        "branch_drag_and_drop__a_rebase_of_another_branch_that_would_overwrite_an_untracked_file_is_refused",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create the repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f.txt"), "base\n").expect("write f.txt");
            git(&repo, &["add", "f.txt"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", "topic"]);
            fs::write(repo.join("t.txt"), "topic\n").expect("write t.txt");
            git(&repo, &["add", "t.txt"]);
            git(&repo, &["commit", "-qm", "T"]);
            git(&repo, &["checkout", "-q", "-b", "other", "main"]);
            fs::write(repo.join("o.txt"), "other\n").expect("write o.txt");
            git(&repo, &["add", "o.txt"]);
            git(&repo, &["commit", "-qm", "O"]);
            git(&repo, &["checkout", "-q", "main"]);
            let repo = canonical_path(&repo).expect("canonical repository");
            fs::write(repo.join("t.txt"), "mine\n").expect("write t.txt");
            let topic = git_stdout(&repo, &["rev-parse", "topic"])
                .trim()
                .to_string();
            let mut d = open(&repo);
            let refused = |d: &mut Driver, what: &str| {
                d.drag_label_onto("Local branch topic", "Local branch other");
                d.click_label("\u{E026} Rebase 'topic' onto 'other'");
                d.run_until(what, |app| {
                    app.local_jobs_pending == 0
                        && !app.is_refreshing
                        && app.prompt_modal.is_none()
                        && status_text(app).contains("Rebase failed")
                });
                let said = status_text(&d.app);
                assert!(said.contains("'t.txt'"), "{said}");
                assert!(said.contains("would be overwritten"), "{said}");
                assert_eq!(
                    git_stdout(&repo, &["branch", "--show-current"]).trim(),
                    "main"
                );
                assert!(
                    !repo.join(".git/rebase-merge").exists(),
                    "no rebase in progress"
                );
                assert!(
                    !repo.join(".git/rebase-apply").exists(),
                    "no rebase in progress"
                );
                assert_eq!(git_stdout(&repo, &["rev-parse", "topic"]).trim(), topic);
                assert_eq!(
                    fs::read_to_string(repo.join("t.txt")).expect("read t.txt"),
                    "mine\n"
                );
            };
            refused(&mut d, "the rebase refused");

            git(&repo, &["config", "rebase.autoStash", "true"]);
            fs::write(repo.join("f.txt"), "changed\n").expect("write f.txt");
            d.key(Key::F5, Modifiers::NONE);
            d.run_until("the change read", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "f.txt"))
            });
            refused(&mut d, "the rebase with autostash refused");
            assert_eq!(
                fs::read_to_string(repo.join("f.txt")).expect("read f.txt"),
                "changed\n"
            );
            assert_eq!(git_stdout(&repo, &["stash", "list"]).trim(), "");
        },
    );
}

/// `main` (checked out), `topic` adding `added` (paths) and `other` adding `o.txt`, each off
/// `base`.
fn topic_adding(area: &Path, added: &[&str]) -> PathBuf {
    let repo = area.join("repo");
    fs::create_dir_all(&repo).expect("create the repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("f.txt"), "base\n").expect("write f.txt");
    git(&repo, &["add", "f.txt"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    for path in added {
        let file = repo.join(path);
        fs::create_dir_all(file.parent().expect("a folder")).expect("create its folder");
        fs::write(&file, "topic\n").expect("write the file");
        git(&repo, &["add", path]);
    }
    git(&repo, &["commit", "-qm", "T"]);
    git(&repo, &["checkout", "-q", "-b", "other", "main"]);
    fs::write(repo.join("o.txt"), "other\n").expect("write o.txt");
    git(&repo, &["add", "o.txt"]);
    git(&repo, &["commit", "-qm", "O"]);
    git(&repo, &["checkout", "-q", "main"]);
    canonical_path(&repo).expect("canonical repository")
}

/// *Rebase 'topic' onto 'other'* from the drop menu, until it is done or refused: what the
/// status line says.
fn rebase_topic_onto_other(d: &mut Driver) -> String {
    d.drag_label_onto("Local branch topic", "Local branch other");
    d.click_label("\u{E026} Rebase 'topic' onto 'other'");
    d.run_until("the rebase done or refused", |app| {
        app.local_jobs_pending == 0
            && !app.is_refreshing
            && app.prompt_modal.is_none()
            && (status_text(app).contains("Rebase failed")
                || status_text(app).starts_with("Rebased"))
    });
    status_text(&d.app)
}

/// Refused before anything ran: `main` checked out, no rebase in progress, `topic` where it was.
fn nothing_rebased(repo: &Path, topic: &str) {
    assert_eq!(
        git_stdout(repo, &["branch", "--show-current"]).trim(),
        "main"
    );
    assert!(
        !repo.join(".git/rebase-merge").exists(),
        "no rebase in progress"
    );
    assert!(
        !repo.join(".git/rebase-apply").exists(),
        "no rebase in progress"
    );
    assert_eq!(git_stdout(repo, &["rev-parse", "topic"]).trim(), topic);
}

/// The counter-review of 0.32's I9, again: `topic` adds `d/x.txt` where the working tree has an
/// untracked file `d`. git would stop at the commit, with HEAD detached and no way back; refused
/// first, naming `d`. An empty folder where `topic` adds a file, which git replaces, is not.
#[test]
fn branch_drag_and_drop__a_rebase_of_another_branch_adding_under_an_untracked_file_is_refused() {
    run_isolated!(
        "branch_drag_and_drop__a_rebase_of_another_branch_adding_under_an_untracked_file_is_refused",
        |area| {
            let repo = topic_adding(area, &["d/x.txt", "e"]);
            fs::write(repo.join("d"), "mine\n").expect("write d");
            fs::create_dir(repo.join("e")).expect("create e");
            let topic = git_stdout(&repo, &["rev-parse", "topic"])
                .trim()
                .to_string();
            let mut d = open(&repo);
            let said = rebase_topic_onto_other(&mut d);
            assert!(
                said.contains("the untracked file 'd' would be overwritten by 'topic'"),
                "{said}"
            );
            nothing_rebased(&repo, &topic);
            assert_eq!(
                fs::read_to_string(repo.join("d")).expect("read d"),
                "mine\n"
            );

            fs::remove_file(repo.join("d")).expect("remove d");
            let said = rebase_topic_onto_other(&mut d);
            assert!(said.starts_with("Rebased 'topic' onto 'other'"), "{said}");
            assert!(repo.join("e").is_file(), "the empty folder replaced");
        },
    );
}

/// With `status.showUntrackedFiles=no` the window lists no untracked file, and the file `topic`
/// adds is there all the same: refused first as with them listed.
#[test]
fn branch_drag_and_drop__a_rebase_of_another_branch_looks_for_untracked_files_git_does_not_list() {
    run_isolated!(
        "branch_drag_and_drop__a_rebase_of_another_branch_looks_for_untracked_files_git_does_not_list",
        |area| {
            let repo = topic_adding(area, &["t.txt"]);
            git(&repo, &["config", "status.showUntrackedFiles", "no"]);
            fs::write(repo.join("t.txt"), "mine\n").expect("write t.txt");
            // A tracked change the driver waits for, the untracked files being hidden.
            fs::write(repo.join("f.txt"), "changed\n").expect("write f.txt");
            git(&repo, &["config", "rebase.autoStash", "true"]);
            let topic = git_stdout(&repo, &["rev-parse", "topic"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            assert!(
                !d.app.repo_state.as_ref().is_some_and(|r| r
                    .working
                    .unstaged
                    .iter()
                    .any(|f| f.status == "?")),
                "no untracked file listed"
            );
            let said = rebase_topic_onto_other(&mut d);
            assert!(
                said.contains("the untracked file 't.txt' would be overwritten by 'topic'"),
                "{said}"
            );
            nothing_rebased(&repo, &topic);
            assert_eq!(
                fs::read_to_string(repo.join("t.txt")).expect("read t.txt"),
                "mine\n"
            );
            assert_eq!(git_stdout(&repo, &["stash", "list"]).trim(), "");
        },
    );
}

/// Paths that change kind with tracked files are not untracked files in the way: `topic`
/// replaces the tracked file `t` with `t/x` and the tracked folder `d/` (`d/y`) with a file `d`,
/// and the rebase runs as with git.
#[test]
fn branch_drag_and_drop__a_rebase_of_another_branch_replacing_tracked_files_by_folders_runs() {
    run_isolated!(
        "branch_drag_and_drop__a_rebase_of_another_branch_replacing_tracked_files_by_folders_runs",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(repo.join("d")).expect("create the repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("t"), "file\n").expect("write t");
            fs::write(repo.join("d/y"), "y\n").expect("write d/y");
            git(&repo, &["add", "t", "d/y"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", "topic"]);
            git(&repo, &["rm", "-q", "t", "d/y"]);
            fs::create_dir(repo.join("t")).expect("create t/");
            fs::write(repo.join("t/x"), "x\n").expect("write t/x");
            fs::write(repo.join("d"), "file\n").expect("write d");
            git(&repo, &["add", "t/x", "d"]);
            git(&repo, &["commit", "-qm", "T"]);
            git(&repo, &["checkout", "-q", "-b", "other", "main"]);
            fs::write(repo.join("o.txt"), "other\n").expect("write o.txt");
            git(&repo, &["add", "o.txt"]);
            git(&repo, &["commit", "-qm", "O"]);
            git(&repo, &["checkout", "-q", "main"]);
            let repo = canonical_path(&repo).expect("canonical repository");
            let mut d = open(&repo);
            let said = rebase_topic_onto_other(&mut d);
            assert!(said.starts_with("Rebased 'topic' onto 'other'"), "{said}");
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "topic"
            );
            assert!(repo.join("t/x").is_file() && repo.join("d").is_file());
        },
    );
}

/// The residue of I1 of the review of 0.32: a branch whose tip is past the page loaded can't be
/// placed by the rows. The menu says it reads, asks git on a thread
/// (`git merge-base --is-ancestor`, once each way), then offers what git's answer says: the fast-forward of
/// a branch only behind, the merge of one diverged, never both fast-forwards.
#[test]
fn branch_drag_and_drop__tips_past_the_page_are_placed_by_git_on_a_thread() {
    run_isolated!(
        "branch_drag_and_drop__tips_past_the_page_are_placed_by_git_on_a_thread",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            // Dated after the first commit, as a real history is: a commit dated before its
            // parent pulls the whole history into the first page.
            let first: u64 = git_stdout(&me, &["log", "-1", "--format=%ct"])
                .trim()
                .parse()
                .expect("the first commit's date");
            main_longer_by_from(&me, 300, None, first + 1);
            git(&me, &["branch", "behind", "main~250"]);
            // `diverged`: main~250 and a commit of its own, as old as it.
            let base = git_stdout(&me, &["rev-parse", "main~250"])
                .trim()
                .to_string();
            let old = first + 51;
            let mut import = Command::new("git")
                .arg("-C")
                .arg(&me)
                .args(["fast-import", "--quiet"])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .expect("start git fast-import");
            {
                use std::io::Write as _;
                import
                    .stdin
                    .take()
                    .expect("stdin")
                    .write_all(
                        format!(
                            "commit refs/heads/diverged\ncommitter E2E <e2e@example.invalid> {old} +0000\ndata 3\nold\nfrom {base}\n\n"
                        )
                        .as_bytes(),
                    )
                    .expect("write the commit");
            }
            assert!(import.wait().expect("git fast-import").success());
            fs::write(me.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
            let mut d = Driver::open_with_config(
                &me,
                CtrlGitConfig {
                    initial_load_commits: 100,
                    ..test_config()
                },
            );
            let answered = |app: &CtrlGitApp| {
                app.branch_drop_menu
                    .as_ref()
                    .is_some_and(|menu| menu.read.is_none())
            };

            let rows = d.app.repo_state.as_ref().map_or(0, |repo| repo.rows.len());
            assert!(rows < 250, "a page of the history: {rows} rows");
            d.drag_label_onto("Local branch behind", "Local branch main");
            let reading = d
                .app
                .branch_drop_menu
                .as_ref()
                .expect("the drop menu is open");
            if reading.read.is_some() {
                assert!(reading.actions.is_empty(), "{:?}", reading.actions);
                assert_eq!(
                    reading.note.as_deref(),
                    Some("Reading how 'behind' and 'main' stand in the history…")
                );
            }
            d.run_until("git's answer", answered);
            let labels = drop_menu_labels(&d);
            assert_eq!(
                labels.first().map(String::as_str),
                Some("\u{E6A6} Fast-forward 'behind' to 'main'"),
                "{labels:?}"
            );
            assert!(
                !labels
                    .iter()
                    .any(|l| l == "\u{E6A6} Fast-forward 'main' to 'behind'"),
                "{labels:?}"
            );
            assert!(!offers(&labels, MERGE), "{labels:?}");
            d.key(Key::Escape, Modifiers::NONE);

            d.drag_label_onto("Local branch diverged", "Local branch main");
            d.run_until("git's answer", answered);
            let labels = drop_menu_labels(&d);
            assert!(!offers(&labels, FAST_FORWARD), "{labels:?}");
            assert!(
                offers(&labels, MERGE) && offers(&labels, REBASE),
                "{labels:?}"
            );
            // Asked with what git answers in milliseconds on a long history, not by counting it.
            let asked: Vec<String> = ctrlgit_core::get_git_command_log()
                .into_iter()
                .map(|entry| entry.command)
                .collect();
            assert!(
                asked.iter().any(|c| c.contains("merge-base --is-ancestor")),
                "{asked:#?}"
            );
            assert!(
                !asked.iter().any(|c| c.contains("rev-list --left-right")),
                "{asked:#?}"
            );
            d.key(Key::Escape, Modifiers::NONE);

            // Closed while git reads, the menu stops it: a git that would answer in a minute.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let (slow, started) = (area.join("slow-git"), area.join("started"));
                fs::write(
                    &slow,
                    format!(
                        "#!/bin/sh\ncase \"$*\" in *--is-ancestor*) : > '{}'; exec sleep 60;; esac\nexec git \"$@\"\n",
                        started.display()
                    ),
                )
                .expect("write the slow git");
                fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).expect("chmod");
                d.app.config.git_use_custom_executable = true;
                d.app.config.git_executable_path = slow.to_string_lossy().into_owned();
                d.settle();
                ctrlgit_core::clear_git_command_log();
                d.drag_label_onto("Local branch diverged", "Local branch main");
                d.run_until("git to start reading", |_| started.exists());
                d.key(Key::Escape, Modifiers::NONE);
                assert!(d.app.branch_drop_menu.is_none());
                d.run_until("the read to stop", |_| {
                    ctrlgit_core::get_git_command_log()
                        .iter()
                        .any(|entry| entry.command.contains("--is-ancestor") && !entry.success)
                });
            }
        },
    );
}

/// `merge.ff=false`: `main` behind `topic` gets the fast-forward and, as `git merge` would make
/// there, the merge commit; dropped, the merge makes one (the roadmap's *Il trascinamento con
/// `merge.ff=false`*).
#[test]
fn branch_drag_and_drop__with_merge_ff_false_the_merge_commit_is_offered_too() {
    run_isolated!(
        "branch_drag_and_drop__with_merge_ff_false_the_merge_commit_is_offered_too",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            git(&me, &["branch", "topic", "main"]);
            commit_on(&me, "topic", "topic.txt");
            git(&me, &["config", "merge.ff", "false"]);
            let mut d = open(&me);
            d.drag_label_onto("Local branch topic", "Local branch main");
            d.run_until("the configuration read", |app| {
                app.branch_drop_menu
                    .as_ref()
                    .is_some_and(|menu| menu.read.is_none())
            });
            let labels = drop_menu_labels(&d);
            assert_eq!(
                &labels[..2],
                [
                    "\u{E6A6} Fast-forward 'main' to 'topic'".to_string(),
                    "\u{E280} Merge 'topic' into 'main'".to_string(),
                ]
            );
            d.click_label("\u{E280} Merge 'topic' into 'main'");
            d.run_until("the merge commit", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.rows.first())
                        .is_some_and(|row| row.parents.len() == 2)
            });
            assert_eq!(
                git_stdout(&me, &["rev-list", "--parents", "-1", "main"])
                    .split_whitespace()
                    .count(),
                3,
                "a merge commit"
            );
        },
    );
}

/// The targeted review of 0.32, minor 10: the pointer stays on the row dropped on, and its
/// tooltip came up over the drop menu after the release, until the pointer moved. The menu is a
/// popup of the panels' layer now: egui shows none of their tooltips while it is open.
#[test]
fn branch_drag_and_drop__the_row_dropped_on_shows_no_tooltip_over_the_menu() {
    run_isolated!(
        "branch_drag_and_drop__the_row_dropped_on_shows_no_tooltip_over_the_menu",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            git(&me, &["branch", "topic", "main"]);
            commit_on(&me, "topic", "topic.txt");
            let mut d = open(&me);
            d.drag_label_onto("Local branch topic", "Local branch main");
            assert!(d.app.branch_drop_menu.is_some());
            // A second and a half without moving: past egui's tooltip delay.
            for _ in 0..90 {
                d.step(Vec::new());
            }
            d.settle();
            let tooltip = d
                .visible_labels()
                .into_iter()
                .find(|label| label.starts_with("Local branch: main"));
            assert_eq!(tooltip, None);
            assert!(
                d.has("\u{E6A6} Fast-forward 'main' to 'topic'"),
                "the menu is shown"
            );
        },
    );
}

/// A branch with a 100-character name dragged in a 900x700 window: the drop menu keeps the rule
/// of the menus that name what they act on, as wide as its longest entry up to 420 points, the
/// names cut with "…", and inside the window (review of the 0.33, minor 2: its entries were 952
/// points wide, past the window's edge).
#[test]
fn branch_drag_and_drop__the_menu_keeps_to_the_menu_width_inside_a_narrow_window() {
    run_isolated!(
        "branch_drag_and_drop__the_menu_keeps_to_the_menu_width_inside_a_narrow_window",
        |area| {
            const LONG: &str = "feature/PLATFORM-1111-replace-the-legacy-authentication-flow-with-the-device-code-flow-and-rotate-keys";
            let (_origin, me) = origin_and_clone(area, "me");
            git(&me, &["branch", LONG, "main"]);
            git(&me, &["checkout", "-q", LONG]);
            fs::write(me.join("topic.txt"), "topic\n").expect("write topic.txt");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "topic"]);
            git(&me, &["checkout", "-q", "main"]);
            let mut d = open(&me);
            d.viewport = vec2(900.0, 700.0);
            d.settle_until_still();
            drop_answered(&mut d, &format!("Local branch {LONG}"), "Local branch main");
            d.settle();
            let entries: Vec<(String, Rect)> = d
                .widgets
                .iter()
                .filter(|w| w.role == Role::Button && w.label.contains("feature/PLATFORM"))
                .map(|w| (w.label.clone(), w.rect))
                .collect();
            assert!(!entries.is_empty(), "{:?}", d.visible_labels());
            let widest = crate::popup::menu_width(&d.ctx) + 4.0;
            for (label, rect) in &entries {
                assert!(
                    rect.width() <= widest,
                    "{label}: {} > {widest}",
                    rect.width()
                );
                assert!(
                    rect.left() >= 0.0 && rect.right() <= d.viewport.x,
                    "{label}: {rect:?} outside the {:?} window",
                    d.viewport
                );
            }
        }
    );
}
