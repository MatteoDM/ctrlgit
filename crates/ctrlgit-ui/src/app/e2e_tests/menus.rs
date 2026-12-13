//! Context menus and the graph's lists of labels: how wide they are, what they cut and what
//! they show whole, frame by frame (plan of 0.33, phase 1).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

/// How a label's name is drawn on one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NameDrawn {
    /// Cut with "…", in its cell.
    Cut,
    /// Whole, in the list opened over the cell.
    Whole,
    /// Not drawn (the frame a list is measured on is invisible).
    Absent,
}

fn name_drawn(d: &Driver, name: &str) -> NameDrawn {
    let chars = name.chars().count();
    let hits: Vec<&TextHit> = d.texts.iter().filter(|t| t.text == name).collect();
    if hits.iter().any(|t| t.rows.iter().sum::<usize>() >= chars) {
        NameDrawn::Whole
    } else if hits.is_empty() {
        NameDrawn::Absent
    } else {
        NameDrawn::Cut
    }
}

/// The text drawn whole somewhere on screen (a tooltip), not cut with "…".
fn drawn_whole(d: &Driver, text: &str) -> bool {
    let chars = text.chars().count();
    d.texts
        .iter()
        .any(|t| t.text == text && t.rows.iter().sum::<usize>() >= chars)
}

/// The menu that has `entry` is open (the entry drawn, cut or not).
fn has_entry_menu_open(d: &Driver, entry: &str) -> bool {
    d.texts.iter().filter(|t| t.text == entry).count() >= 1
}

/// Where the last frame asked for the next one (`file:line`).
fn repaint_causes(d: &Driver) -> Vec<String> {
    d.ctx
        .repaint_causes()
        .iter()
        .map(|cause| format!("{}:{}", cause.file, cause.line))
        .collect()
}

/// The frames' states, with the runs of one state folded: `[Cut, Absent, Whole]` for a name
/// that opened once and stayed.
fn runs(states: &[NameDrawn]) -> Vec<NameDrawn> {
    let mut out: Vec<NameDrawn> = Vec::new();
    for state in states {
        if out.last() != Some(state) {
            out.push(*state);
        }
    }
    out
}

/// Matteo, 13/12/2026: with a commit's menu open, the pointer on a cut label opened its list;
/// moved on to another cut label, that one opened and closed on every frame, too fast to see,
/// and the row only looked darker. Both lists stayed open while any menu was, and the one place
/// that remembers the open list took the last row drawn: the list under the pointer was dropped
/// every other frame. Frame by frame, each label now has one look: the one left closes, the one
/// under the pointer opens once and stays, and nothing is drawn again while nothing changes.
#[test]
fn graph_ref_labels__with_the_commit_menu_open_a_second_cut_label_opens_once_and_stays() {
    run_isolated!(
        "graph_ref_labels__with_the_commit_menu_open_a_second_cut_label_opens_once_and_stays",
        |area| {
            let repo = fixture_repo(area);
            for n in 3..=5 {
                fs::write(repo.join("a.txt"), format!("{n}\n")).expect("write a.txt");
                // `dir/b.txt` stays changed in the working tree: the driver waits for it.
                git(&repo, &["add", "a.txt"]);
                git(&repo, &["commit", "-qm", &format!("commit {n}")]);
            }
            let upper = "feature/PLATFORM-1111-replace-the-legacy-authentication-flow";
            let lower = "feature/PLATFORM-3333-move-the-session-store-to-the-new-cluster";
            git(&repo, &["branch", upper, "HEAD~1"]);
            git(&repo, &["branch", lower, "HEAD~3"]);
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            // What asks for the next frames at rest: the periodic refresh, seconds away.
            let at_rest = repaint_causes(&d);
            assert_eq!(
                name_drawn(&d, upper),
                NameDrawn::Cut,
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(
                name_drawn(&d, lower),
                NameDrawn::Cut,
                "{:?}",
                d.visible_labels()
            );

            // The menu of the lowest commit, opened on its message, away from the labels.
            let base = d
                .text_center("base")
                .unwrap_or_else(|| panic!("no row `base`: {:?}", d.visible_labels()));
            d.click_with(base + vec2(40.0, 0.0), PointerButton::Secondary);
            let menu_open = |d: &Driver| d.has_text_starting_with("\u{E182} Checkout Commit");
            assert!(menu_open(&d), "no commit menu: {:?}", d.visible_labels());

            // The lower label first: its list opens over its cell.
            let lower_chip = d
                .target(&format!("Branch label {lower}"))
                .expect("the lower label");
            hover(&mut d, lower_chip);
            assert_eq!(
                name_drawn(&d, lower),
                NameDrawn::Whole,
                "{:?}",
                d.visible_labels()
            );

            // Then the upper one, frame by frame.
            let upper_chip = d
                .target(&format!("Branch label {upper}"))
                .expect("the upper label");
            let mut upper_frames = Vec::new();
            let mut lower_frames = Vec::new();
            d.step(vec![Event::PointerMoved(upper_chip)]);
            for _ in 0..40 {
                upper_frames.push(name_drawn(&d, upper));
                lower_frames.push(name_drawn(&d, lower));
                d.step(Vec::new());
            }
            let upper_runs = runs(&upper_frames);
            assert!(
                upper_runs == [NameDrawn::Whole]
                    || upper_runs == [NameDrawn::Absent, NameDrawn::Whole]
                    || upper_runs == [NameDrawn::Cut, NameDrawn::Whole]
                    || upper_runs == [NameDrawn::Cut, NameDrawn::Absent, NameDrawn::Whole],
                "the upper label opens once and stays: {upper_frames:?}"
            );
            assert_eq!(
                runs(&lower_frames).last(),
                Some(&NameDrawn::Cut),
                "the lower label closes: {lower_frames:?}"
            );
            assert!(
                runs(&lower_frames).len() <= 2,
                "the lower label closes once: {lower_frames:?}"
            );
            assert!(
                menu_open(&d),
                "the commit menu stays open: {:?}",
                d.visible_labels()
            );

            // Still, with the menu and the list open, nothing more asks for another frame.
            d.settle();
            let causes = repaint_causes(&d);
            assert!(
                causes.iter().all(|cause| at_rest.contains(cause)),
                "the window redraws while nothing changes: {causes:?}, at rest {at_rest:?}"
            );
        },
    );
}

/// The review of 0.31 (minor 18): the menu of a remote branch, and a file's *Filter Graph by
/// '…'* with a long path, were as wide as the window. A menu that names what it acts on is as
/// wide as its longest entry up to [`crate::popup::MENU_MAX_WIDTH`], its entries cut with "…"
/// past it and shown whole on hover: on the entry, not anywhere else in the menu.
#[test]
fn app_context_menus__a_remote_branch_and_a_long_path_keep_to_420_points_whole_on_hover() {
    run_isolated!(
        "app_context_menus__a_remote_branch_and_a_long_path_keep_to_420_points_whole_on_hover",
        |area| {
            let repo = fixture_repo(area);
            let path = "services/authentication/oauth2/device-code/refresh-tokens/signing-keys/rotation/every-thirty-days/integration-suite/fixtures-v2-new/expected-body.json";
            assert_eq!(path.chars().count(), 150);
            let file = repo.join(path);
            fs::create_dir_all(file.parent().unwrap()).expect("create the folders");
            fs::write(&file, "{}\n").expect("write the file");
            git(&repo, &["add", path]);
            git(&repo, &["commit", "-qm", "third"]);
            git(
                &repo,
                &[
                    "remote",
                    "add",
                    "origin",
                    "https://example.invalid/repo.git",
                ],
            );
            git(
                &repo,
                &["update-ref", "refs/remotes/origin/feature", "HEAD~1"],
            );
            git(&repo, &["tag", "v1.0", "HEAD~2"]);
            let mut d = Driver::open(&repo);
            d.viewport = vec2(1600.0, 1000.0);
            d.settle_until_still();
            let widest = crate::popup::MENU_MAX_WIDTH + 4.0;

            // The menu of origin/feature's label in the graph.
            d.context_click_label("Remote branch label origin/feature");
            let entries: Vec<&Widget> = d
                .widgets
                .iter()
                .filter(|w| w.role == Role::Button && w.label.contains("'origin/feature'"))
                .collect();
            assert!(!entries.is_empty(), "no menu: {:?}", d.visible_labels());
            for entry in &entries {
                assert!(
                    entry.rect.width() <= widest,
                    "`{}` is {} points wide",
                    entry.label,
                    entry.rect.width()
                );
            }
            d.key(Key::Escape, Modifiers::NONE);

            // A menu of short entries keeps to them.
            d.context_click_label("Tag label v1.0");
            let entries: Vec<&Widget> = d
                .widgets
                .iter()
                .filter(|w| w.role == Role::Button && w.label.contains("'v1.0'"))
                .collect();
            assert!(!entries.is_empty(), "no menu: {:?}", d.visible_labels());
            for entry in &entries {
                assert!(
                    entry.rect.width() < crate::popup::MENU_MAX_WIDTH - 60.0,
                    "`{}` is {} points wide",
                    entry.label,
                    entry.rect.width()
                );
            }
            d.key(Key::Escape, Modifiers::NONE);

            // A file's menu in Compare, with its 150-character path.
            open_compare(&mut d);
            let name = "expected-body.json";
            let filter = format!("Filter Graph by '{path}'");
            // The diff's header has a button of that name too: the entry is the one the menu
            // brings.
            let before: Vec<Rect> = d.widget_matches(&filter).iter().map(|w| w.rect).collect();
            d.context_click_label(name);
            let entry = d
                .widget_matches(&filter)
                .iter()
                .map(|w| w.rect)
                .find(|rect| !before.contains(rect))
                .unwrap_or_else(|| panic!("no `{filter}`: {:?}", d.visible_labels()));
            assert!(
                entry.width() <= widest,
                "`{filter}` is {} points wide",
                entry.width()
            );
            assert!(!drawn_whole(&d, &filter), "the entry is cut with \"…\"");

            // The pointer on the menu's margin, beside the entry: no entry's text there.
            d.step(vec![Event::PointerMoved(
                entry.left_center() - vec2(3.0, 0.0),
            )]);
            for _ in 0..90 {
                d.clock += 1.0 / 60.0;
                d.step(Vec::new());
            }
            assert!(
                has_entry_menu_open(&d, &filter),
                "the menu stays open: {:?}",
                d.visible_labels()
            );
            assert!(
                !drawn_whole(&d, &filter),
                "a tooltip on the menu's margin: {:?}",
                d.visible_labels()
            );

            // On hover, the whole path.
            d.step(vec![Event::PointerMoved(entry.center())]);
            let mut shown = false;
            for _ in 0..120 {
                d.clock += 1.0 / 60.0;
                d.step(Vec::new());
                if drawn_whole(&d, &filter) {
                    shown = true;
                    break;
                }
            }
            assert!(
                shown,
                "no tooltip with the whole entry: {:?}",
                d.visible_labels()
            );
        },
    );
}
