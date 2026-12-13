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
const FORCE_PUSH: &str = "\u{E4E0} Force Push (with lease)";
const PULL_REQUEST: &str = "\u{E288} Create Pull Request";

/// The window on `repo`, with an untracked file the drops never touch (the driver waits for a
/// change to know the first read is in).
fn open(repo: &Path) -> Driver {
    fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
    Driver::open(repo)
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
/// until *Force with Lease* is clicked.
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
            d.click_label("\u{E4E0} Force Push (with lease) 'main' to 'origin/main'");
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
            assert!(!d.has("Force (--force)"), "no unleased push for the drop");
            assert_eq!(git_stdout(&origin, &["rev-parse", "main"]).trim(), pushed);
            d.click_label("Force with Lease (Safe)");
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

/// Someone else's commits on the remote branch: *Force with Lease* refuses them, and what it says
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
            d.click_label("\u{E4E0} Force Push (with lease) 'main' to 'origin/main'");
            d.settle();
            d.click_label("Force with Lease (Safe)");
            d.run_until("the force push refused", |app| {
                app.prompt_modal.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });
            let said = status_text(&d.app);
            assert!(said.contains("Merge or rebase them first"), "{said}");
            assert!(!said.contains("--force"), "{said}");
            assert_eq!(git_stdout(&origin, &["rev-parse", "main"]).trim(), theirs);
        },
    );
}
