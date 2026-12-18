//! Tags and the remotes (`tag.remote-tags`, `tag.delete`): a local tag a remote has carries a
//! cloud, one a remote has on another commit a warning, and a tag deleted here that a remote
//! has stays on screen as the remote's, or the question says it is not known (the 0.33 plan,
//! phase 4).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

const CLOUD: char = '\u{E1AA}';
const WARNING: char = '\u{E4E0}';

/// `me`, a clone of `origin` made by git (its tag list never read), with `release-1` published
/// on its commit, and a second remote `broken` that cannot be fetched, as one that asks for a
/// password in the background.
fn published_with_a_broken_remote(area: &Path) -> PathBuf {
    let (_origin, me) = origin_and_clone(area, "me");
    git(&me, &["tag", "release-1"]);
    git(&me, &["push", "-q", "origin", "release-1"]);
    let missing = area.join("missing.git");
    git(
        &me,
        &["remote", "add", "broken", missing.to_str().expect("UTF-8")],
    );
    me
}

/// The window on `repo` with TAGS open, and an untracked file the driver waits for to know the
/// first read is in.
fn open(repo: &Path) -> Driver {
    fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
    Driver::open_with(repo, |app| app.sidebar_state.tags_open = true)
}

/// [`open`] with the background fetch due at once.
fn open_with_the_background_fetch(repo: &Path) -> Driver {
    fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
    Driver::open_with(repo, |app| {
        app.sidebar_state.tags_open = true;
        app.next_auto_fetch = Instant::now();
    })
}

/// Opens the list of the labels of the commit whose first label is `first` (the column shows one
/// and counts the others).
fn expand_labels(d: &mut Driver, first: &str) {
    let at = d
        .target(first)
        .unwrap_or_else(|| panic!("no {first}; visible: {:?}", d.visible_labels()));
    hover(d, at);
}

/// The text of the dialog on screen that contains `start`, whole.
fn dialog_text_with(d: &Driver, start: &str) -> String {
    d.texts
        .iter()
        .find(|hit| hit.text.contains(start))
        .map(|hit| hit.text.clone())
        .unwrap_or_else(|| panic!("no text with {start:?}; visible: {:?}", d.visible_labels()))
}

/// Matteo's case (14/12/2026): a tag deleted from the graph vanished though `origin` still has
/// it, because the background fetch failed on another remote and the tag list was never read.
/// Now `origin`'s list is read, the question says `origin` has it, and the tag stays as a
/// dashed remote tag.
#[test]
fn tag_delete__a_tag_deleted_from_the_graph_stays_as_the_remotes_after_a_failed_background_fetch() {
    run_isolated!(
        "tag_delete__a_tag_deleted_from_the_graph_stays_as_the_remotes_after_a_failed_background_fetch",
        |area| {
            let me = published_with_a_broken_remote(area);
            let mut d = open_with_the_background_fetch(&me);
            d.run_until("the background fetch to read origin's tags", |app| {
                app.auto_fetch_running.is_none()
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.remote_tag_lists_read
                            .iter()
                            .any(|remote| remote == "origin")
                    })
            });
            d.settle();
            expand_labels(&mut d, "Branch label main");
            d.context_click_label("Tag label release-1");
            d.click_label("\u{E4A6} Delete Tag 'release-1'…");
            d.settle();
            let question = dialog_text_with(&d, "Delete tag 'release-1'");
            assert!(
                question.contains("origin has it: the next fetch brings it back"),
                "{question}"
            );
            d.click_label("Delete tag");
            d.run_until("the tag to stay as origin's", |app| {
                app.local_jobs_pending == 0
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.tags.is_empty()
                            && r.remote_only_tags.iter().any(|t| t.name == "release-1")
                    })
            });
            d.settle();
            assert!(d.has("Remote tag release-1"), "TAGS lists it");
            expand_labels(&mut d, "Branch label main");
            assert!(
                d.has("Remote tag label release-1"),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

/// No list read yet (no fetch since a clone made by git): the question does not promise a copy
/// on the remote, it says it is not known.
#[test]
fn tag_delete__the_question_says_when_the_remotes_tags_were_never_read() {
    run_isolated!(
        "tag_delete__the_question_says_when_the_remotes_tags_were_never_read",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            git(&me, &["tag", "release-1"]);
            git(&me, &["push", "-q", "origin", "release-1"]);
            let mut d = open(&me);
            d.settle();
            expand_labels(&mut d, "Branch label main");
            d.context_click_label("Tag label release-1");
            d.click_label("\u{E4A6} Delete Tag 'release-1'…");
            d.settle();
            let question = dialog_text_with(&d, "Delete tag 'release-1'");
            assert!(
                question.contains("Whether origin has it is not known"),
                "{question}"
            );
            assert!(!question.contains("stays"), "{question}");
        },
    );
}

/// After a fetch, a tag `origin` has on its commit carries a cloud, in the graph and in TAGS; one
/// `origin` has on another commit a warning naming that commit; one never pushed neither.
#[test]
fn tag_remote_tags__a_published_tag_has_a_cloud_and_a_moved_one_a_warning() {
    run_isolated!(
        "tag_remote_tags__a_published_tag_has_a_cloud_and_a_moved_one_a_warning",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            let base = head_hash(&me);
            git(&me, &["tag", "published"]);
            git(&me, &["tag", "moved"]);
            git(&me, &["push", "-q", "origin", "published", "moved"]);
            fs::write(me.join("b.txt"), "b\n").expect("write b.txt");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "second"]);
            git(&me, &["tag", "-f", "moved"]);
            git(&me, &["tag", "local-only"]);
            ctrlgit_core::ops::fetch(&me.to_string_lossy(), false).expect("fetch");
            let mut d = open(&me);
            d.run_until("origin's tags", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.tags_on_remotes.contains_key("moved"))
            });
            d.settle();
            // Where a label's mark is: after its name, at its right end (a remote branch's
            // label has a cloud at its left end, under the list of labels).
            let rect_of = |d: &Driver, label: &str| {
                let rect = d
                    .widgets
                    .iter()
                    .find(|w| w.label == label)
                    .map(|w| w.rect)
                    .unwrap_or_else(|| panic!("no {label}; visible: {:?}", d.visible_labels()));
                Rect::from_min_max(pos2(rect.right() - 20.0, rect.top()), rect.max)
            };
            expand_labels(&mut d, "Remote branch label origin/main");
            let published = rect_of(&d, "Tag label published");
            assert!(d.icon_in(CLOUD, published), "a cloud on 'published'");
            assert!(!d.icon_in(WARNING, published));
            expand_labels(&mut d, "Branch label main");
            let moved = rect_of(&d, "Tag label moved");
            assert!(d.icon_in(WARNING, moved), "a warning on 'moved'");
            assert!(!d.icon_in(CLOUD, moved));
            let local = rect_of(&d, "Tag label local-only");
            assert!(!d.icon_in(CLOUD, local) && !d.icon_in(WARNING, local));

            // The warning says where origin has it.
            hover(&mut d, moved.left_center() - vec2(40.0, 0.0));
            let short = &base[..7];
            assert!(
                d.visible_labels().iter().any(|text| text.contains(&format!(
                    "On origin 'moved' points to {short}, not to this commit"
                ))),
                "{:?}",
                d.visible_labels()
            );

            // TAGS: the same marks on the rows, left of the graph.
            hover(&mut d, pos2(5.0, 5.0));
            let graph_left = d
                .text_center("BRANCH / TAG")
                .expect("the column's header")
                .x
                - 40.0;
            let row_of = |d: &Driver, name: &str| {
                let text = d
                    .texts
                    .iter()
                    .filter(|hit| hit.text == name && hit.center.x < graph_left)
                    .min_by(|a, b| a.center.x.total_cmp(&b.center.x))
                    .unwrap_or_else(|| panic!("no TAGS row {name}"));
                Rect::from_min_max(
                    pos2(0.0, text.rect.top() - 2.0),
                    pos2(graph_left, text.rect.bottom() + 2.0),
                )
            };
            assert!(d.icon_in(CLOUD, row_of(&d, "published")));
            assert!(d.icon_in(WARNING, row_of(&d, "moved")));
        },
    );
}

/// A tag only a remote has offers to delete it from each remote that has it, whatever the
/// remote's name (interface review 0.33, B8: before, only from one called `origin`).
#[test]
fn tag_delete__a_tag_only_a_remote_has_is_deleted_from_that_remote_whatever_its_name() {
    run_isolated!(
        "tag_delete__a_tag_only_a_remote_has_is_deleted_from_that_remote_whatever_its_name",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            git(&me, &["remote", "rename", "origin", "upstream"]);
            git(&me, &["tag", "release-1"]);
            git(&me, &["push", "-q", "upstream", "release-1"]);
            ctrlgit_core::ops::fetch(&me.to_string_lossy(), false).expect("fetch");
            git(&me, &["tag", "-d", "release-1"]);
            let mut d = open(&me);
            d.run_until("upstream's tags", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remote_only_tags.iter().any(|t| t.name == "release-1"))
            });
            d.settle();
            d.context_click_label("Remote tag release-1");
            assert!(
                d.has("\u{E4A6} Delete Tag from 'upstream'…"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("\u{E4A6} Delete Tag from 'upstream'…");
            assert!(
                matches!(
                    &d.app.prompt_modal,
                    Some(PromptModal::DeleteRemoteTagConfirm { tag, remote })
                        if tag == "release-1" && remote == "upstream"
                ),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// The targeted review of 0.33, minor 3: in the list of a commit's labels the graph opens on
/// hover, a tag with a warning or a cloud says what the remotes have, as its single badge and
/// its TAGS row do, even when its name is not shortened there.
#[test]
fn tag_remote_tags__a_marked_tag_among_a_commits_labels_says_what_the_remote_has() {
    run_isolated!(
        "tag_remote_tags__a_marked_tag_among_a_commits_labels_says_what_the_remote_has",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            let base = head_hash(&me);
            git(&me, &["tag", "moved"]);
            fs::write(me.join("b.txt"), "b\n").expect("write b.txt");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "second"]);
            git(&me, &["tag", "published"]);
            git(&me, &["push", "-q", "origin", "main", "moved", "published"]);
            git(&me, &["tag", "-f", "moved"]);
            git(
                &me,
                &["branch", "a-branch-with-a-much-longer-name-than-the-tags"],
            );
            ctrlgit_core::ops::fetch(&me.to_string_lossy(), false).expect("fetch");
            let mut d = open(&me);
            d.run_until("origin's tags", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.tags_on_remotes.contains_key("moved")
                        && r.tags_on_remotes.contains_key("published")
                })
            });
            d.settle();
            let short = &base[..7];
            for (tag, said) in [
                (
                    "moved",
                    format!("On origin 'moved' points to {short}, not to this commit"),
                ),
                ("published", "Also on origin".to_string()),
            ] {
                hover(&mut d, pos2(5.0, 5.0));
                expand_labels(&mut d, "Branch label main");
                let label = format!("Tag label {tag}");
                let rect = d
                    .widgets
                    .iter()
                    .find(|w| w.label == label)
                    .map(|w| w.rect)
                    .unwrap_or_else(|| panic!("no {label}; visible: {:?}", d.visible_labels()));
                hover(&mut d, rect.center());
                for _ in 0..60 {
                    d.clock += 1.0 / 60.0;
                    d.step(Vec::new());
                }
                // The tooltip painted over the graph (TAGS' rows name it too, as accessible text).
                let tooltip = format!("Tag: '{tag}'");
                assert!(
                    d.texts
                        .iter()
                        .any(|t| t.text.starts_with(&tooltip) && t.text.contains(&said)),
                    "{tag}: {said:?} not shown; visible: {:?}",
                    d.visible_labels()
                );
            }
        },
    );
}
