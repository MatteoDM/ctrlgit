//! Exploratory tests of the review of 2026-11-25 (reviewer `gitsem`).

use super::rewrite::{drop_fixture, rev};
#[allow(unused_imports)]
use super::*;
use crate::modals::command_palette::PaletteCommand;

/// A stash applied in conflict leaves files unmerged and no operation in progress. The palette
/// still offers *Git: Drop Selected Commits…* (and `Delete` asks the question), while git will
/// refuse the drop after the confirmation ("Cannot autostash", or "Cannot do a keep reset in
/// the middle of a merge"): a prerequisite the app already knows (`has_conflicts`).
#[test]
fn e2e_gitsem_drop_is_not_offered_while_a_stash_apply_left_conflicts() {
    run_isolated!(
        "e2e_gitsem_drop_is_not_offered_while_a_stash_apply_left_conflicts",
        |area| {
            let repo = drop_fixture(area);
            git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
            fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
            git(&repo, &["commit", "-qam", "clash"]);
            let applied = std::process::Command::new("git")
                .args(["stash", "apply"])
                .current_dir(&repo)
                .output()
                .expect("git stash apply");
            assert!(!applied.status.success(), "the apply conflicts");
            let mut d = Driver::open(&repo);
            d.run_until("the conflict to be read", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.conflict_files.is_empty())
            });
            // The conflict editor holds the middle: the commit is selected as a graph click does.
            d.app.selected_hashes = [rev(&repo, "HEAD~2")].into_iter().collect();
            d.settle();
            let said = PaletteCommand::DropSelectedCommits.unavailable(&d.app.palette_context());
            assert!(
                said.is_some(),
                "Git: Drop Selected Commits… is offered with files in conflict (git refuses it after the question)"
            );
        }
    );
}
