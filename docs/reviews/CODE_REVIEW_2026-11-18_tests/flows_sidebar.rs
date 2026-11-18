//! Exploratory tests of the reviewer `sidebar` (review of 2026-11-18): the Repositories view,
//! the settings and the app shell. A failing test here reproduces a finding.

use super::*;
use std::time::Instant;

/// The middle of the row of the repository `name` in the Repositories view.
fn row_of(d: &Driver, name: &str) -> Pos2 {
    let right = d.app.config.sidebar_width.clamp(140.0, 600.0);
    d.texts
        .iter()
        .filter(|hit| hit.text == name && hit.center.x < right && hit.center.y > TOOLBAR_HEIGHT)
        .map(|hit| hit.center)
        .next_back()
        .unwrap_or_else(|| panic!("no row {name}: {:?}", d.visible_labels()))
}

fn group_names(d: &Driver) -> Vec<String> {
    d.app
        .config
        .repo_groups
        .iter()
        .map(|g| g.name.clone())
        .collect()
}

// Finding: *Rename Category* accepts the name of another category (`AppConfig::rename_group`
// checks nothing), leaving two categories with one name; every action then finds the first by
// name, so a repository dropped on the second lands in the first.
#[test]
fn flows_sidebar_renaming_a_category_to_a_taken_name_keeps_names_unique() {
    run_isolated!(
        "flows_sidebar_renaming_a_category_to_a_taken_name_keeps_names_unique",
        |area| {
            // Repositories: [repo, other]; Work: [third].
            let (mut d, root, _other, third) = super::repos::repositories_in_categories(area, true);
            d.click_label("Category Options: Work");
            d.click_label("\u{E3B4} Rename Category");
            assert_eq!(d.app.sidebar_state.editing_group.as_deref(), Some("Work"));
            d.app.sidebar_state.edit_group_buffer = "Repositories".into();
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            let names = group_names(&d);
            // Dropping `repo` on the lower "Repositories" (the renamed Work) is a move into it.
            let lower = d
                .texts
                .iter()
                .filter(|hit| hit.text == "Repositories" && hit.center.y > 100.0)
                .map(|hit| hit.center)
                .fold(None::<Pos2>, |best, p| match best {
                    Some(b) if b.y >= p.y => Some(b),
                    _ => Some(p),
                })
                .expect("the lower category's header");
            d.drag(row_of(&d, "repo"), lower);
            d.settle();
            let groups = d.app.config.repo_groups.clone();
            assert!(
                names.iter().collect::<std::collections::HashSet<_>>().len() == names.len(),
                "two categories with one name after the rename: {names:?}; after dropping \
                 `repo` on the second one, the groups are {groups:?} (status {:?}) — \
                 `repo` ({root}) should be with `third` ({third})",
                d.app.status_message.as_ref().map(|(m, _)| m.clone())
            );
        }
    );
}

// Finding: `external_editor::publish` (app.rs, every frame) calls `is_editor_available`, which
// looks a command it has not seen up in PATH synchronously; typing in Settings → External
// Tools → *Editor executable command* gives it a new command on every keystroke, so each
// keystroke's frame walks PATH on the UI thread (three times on Windows, `.cmd` and `.exe`).
#[test]
fn flows_sidebar_a_new_editor_command_is_not_looked_up_on_the_frame() {
    run_isolated!(
        "flows_sidebar_a_new_editor_command_is_not_looked_up_on_the_frame",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            // A long PATH (as on a developer's Windows machine), kept under the 128 KiB a
            // variable may have so that git still starts.
            let real = std::env::var("PATH").unwrap_or_default();
            let bogus: Vec<String> = (0..14000).map(|i| format!("/q{i:x}")).collect();
            // SAFETY: the child process of this one test; its threads only read the variable.
            unsafe {
                std::env::set_var("PATH", format!("{real}:{}", bogus.join(":")));
            }
            // Measured warm, as the frames below run it.
            assert!(ctrlgit_core::get_editor_detected_path("zz-ctrlgit-probe-w").is_none());
            let started = Instant::now();
            assert!(ctrlgit_core::get_editor_detected_path("zz-ctrlgit-probe-x").is_none());
            let lookup = started.elapsed();

            let mut frames = Vec::new();
            for typed in ["zz-ctrlgit-a", "zz-ctrlgit-ab", "zz-ctrlgit-abc"] {
                // What the Settings field writes on each keystroke.
                d.app.config.editor_command = typed.to_string();
                let started = Instant::now();
                d.step(Vec::new());
                frames.push(started.elapsed());
                let started = Instant::now();
                d.step(Vec::new());
                frames.push(started.elapsed());
            }
            // SAFETY: as above.
            unsafe {
                std::env::set_var("PATH", real);
            }
            let new_command: Vec<_> = frames.iter().step_by(2).collect();
            let same_command: Vec<_> = frames.iter().skip(1).step_by(2).collect();
            eprintln!(
                "one PATH lookup {lookup:?}; frames with a new command {new_command:?}, \
                 then with the same {same_command:?}"
            );
            // The quickest frame with a new command against the slowest with the same one.
            let quickest_new = **new_command.iter().min().unwrap();
            let slowest_same = **same_command.iter().max().unwrap();
            assert!(
                quickest_new < slowest_same + lookup / 2,
                "every frame with a new editor command took at least {quickest_new:?}, one with \
                 the same at most {slowest_same:?}: the PATH lookup ({lookup:?}) ran on the frame"
            );
        }
    );
}
