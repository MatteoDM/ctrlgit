//! Branches, tags, worktrees, submodules and the sidebar.

use super::*;
use crate::modals::command_palette::{PaletteCommand, PickKind};

#[test]
fn e2e_toolbar_branch_prompt_creates_and_checks_out_a_branch() {
    run_isolated!(
        "e2e_toolbar_branch_prompt_creates_and_checks_out_a_branch",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.click_label("Branch");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::CreateBranch { .. })
            ));

            d.type_text("feature-e2e");
            d.click_label("Create & Check Out");
            d.run_until("the branch to be created", |app| {
                app.prompt_modal.is_none()
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref())
                        == Some("feature-e2e")
            });
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "feature-e2e"
            );
        },
    );
}

#[test]
fn e2e_sidebar_checks_out_a_branch_from_its_context_menu() {
    run_isolated!(
        "e2e_sidebar_checks_out_a_branch_from_its_context_menu",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "topic"]);
            let mut d = Driver::open(&repo);

            d.context_click_label("Local branch topic");
            d.click_label("\u{E182} Check Out Branch");
            d.run_until("the branch checkout to finish", |app| {
                app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("topic")
            });
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "topic"
            );
        },
    );
}

#[test]
fn e2e_sidebar_deletes_a_merged_branch_from_its_context_menu() {
    run_isolated!(
        "e2e_sidebar_deletes_a_merged_branch_from_its_context_menu",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "old"]);
            let mut d = Driver::open(&repo);

            d.context_click_label("Local branch old");
            d.click_label("\u{E4A6} Delete Branch...");
            d.click_label("Delete branch");
            d.run_until("the branch to disappear from the sidebar state", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branches.iter().all(|b| b.name != "old"))
            });
            assert!(!git_stdout(&repo, &["branch", "--list", "old"]).contains("old"));
        },
    );
}

#[test]
fn e2e_a_worktree_is_added_next_to_the_repository_from_a_branch() {
    run_isolated!(
        "e2e_a_worktree_is_added_next_to_the_repository_from_a_branch",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "topic"]);
            let name = repo.file_name().unwrap().to_string_lossy().into_owned();
            let trees = repo.parent().unwrap().join(format!("{name}.worktrees"));
            let mut d = Driver::open(&repo);

            // An existing branch, checked out as itself in <repo>.worktrees/<branch>.
            d.context_click_label("Local branch topic");
            d.click_label("\u{E25E} Create Worktree...");
            assert!(
                matches!(&d.app.prompt_modal, Some(PromptModal::AddWorktree(form)) if form.reference == "topic")
            );
            d.click_label("Create Worktree");
            d.run_until("the worktree to be listed", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.worktrees.len() == 2)
            });
            assert_eq!(
                git_stdout(&trees.join("topic"), &["symbolic-ref", "HEAD"]).trim(),
                "refs/heads/topic"
            );

            // Checked out there now: refused before git runs, until a new branch is named.
            d.context_click_label("Local branch topic");
            d.click_label("\u{E25E} Create Worktree...");
            d.settle();
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.contains("'topic' is already checked out in"))
            );
            d.click_label("Create Worktree");
            assert!(
                d.app.prompt_modal.is_some(),
                "a refused worktree keeps the dialog open"
            );
            d.click_label("empty: check out the reference itself");
            d.type_text("feature/e2e");
            d.click_label("Create Worktree");
            d.run_until("the second worktree", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.worktrees.len() == 3)
            });
            let feature = trees.join("feature-e2e");
            assert_eq!(
                git_stdout(&feature, &["symbolic-ref", "HEAD"]).trim(),
                "refs/heads/feature/e2e"
            );
            assert_eq!(
                head_hash(&feature),
                head_hash(&repo),
                "topic starts at main's commit"
            );
        },
    );
}

#[test]
fn e2e_a_worktree_list_git_cannot_read_says_so_in_the_sidebar() {
    run_isolated!(
        "e2e_a_worktree_list_git_cannot_read_says_so_in_the_sidebar",
        |area| {
            // A list git could not read said "(No worktrees)" with no reason (roadmap, "Lista
            // dei worktree che non si legge"). A `locked` that is a folder fails every read.
            let repo = fixture_repo(area);
            let side = repo.parent().unwrap().join("side-tree");
            git(
                &repo,
                &["worktree", "add", "-q", "--detach", side.to_str().unwrap()],
            );
            let locked = repo.join(".git/worktrees/side-tree/locked");
            fs::create_dir(&locked).expect("make `locked` unreadable");
            let mut d = Driver::open(&repo);
            d.run_until("the failed read to reach the state", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.unread(ctrlgit_core::RepoPart::Worktrees).is_some())
            });
            d.settle();
            let row = "Can't read the worktrees";
            assert!(d.has(row), "{:?}", d.visible_labels());
            assert!(!d.has("  (No worktrees)"));

            // git's own words, in the row's tooltip.
            // The row's, on the left: the note above the graph has the same words.
            let rows = d.texts.iter().filter(|hit| hit.text == row);
            let at = rows
                .map(|hit| hit.center)
                .min_by(|a, b| a.x.total_cmp(&b.x));
            hover(&mut d, at.expect("the row"));
            // egui shows a tooltip once the pointer rests for half a second.
            for _ in 0..45 {
                d.step(Vec::new());
            }
            assert!(
                d.texts
                    .iter()
                    .any(|t| t.text.contains("read the list again")
                        && t.text.contains("failed to read")
                        && t.text.contains("locked")),
                "{:?}",
                d.visible_labels()
            );

            // The palette says why it can't offer a removal, not that there is nothing to remove.
            assert_eq!(
                PaletteCommand::RemoveWorktree.unavailable(&d.app.palette_context()),
                Some("The worktrees can't be read: see the note above the graph")
            );

            // Fixed, a refresh lists them again.
            fs::remove_dir(&locked).expect("make `locked` readable");
            d.key(Key::F5, Modifiers::NONE);
            d.run_until("the worktrees to be listed again", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.unread.is_empty() && r.worktrees.len() == 2)
            });
            d.settle();
            assert!(!d.has(row));
            assert_eq!(
                PaletteCommand::RemoveWorktree.unavailable(&d.app.palette_context()),
                None
            );
        },
    );
}

/// The *Remove Worktree* or *Prune Worktrees* dialog has read what goes.
fn wait_for_the_loss(d: &mut Driver) {
    d.run_until("what goes to be read", |app| match &app.prompt_modal {
        Some(PromptModal::RemoveWorktree(form)) => !form.loss.waits(),
        Some(PromptModal::PruneWorktrees(form)) => !form.read.waits(),
        _ => false,
    });
    d.settle_until_still();
}

#[test]
fn e2e_force_removing_a_worktree_asks_first() {
    run_isolated!("e2e_force_removing_a_worktree_asks_first", |area| {
        // `git worktree remove --force` deletes what is not committed there; it ran at the first
        // click (docs/reviews/CODE_REVIEW_2026-11.md, 5.3).
        let repo = fixture_repo(area);
        let side = repo.parent().unwrap().join("side-tree");
        git(
            &repo,
            &["worktree", "add", "-q", "--detach", side.to_str().unwrap()],
        );
        fs::write(side.join("work.txt"), "not committed\n").expect("write work.txt");
        let mut d = Driver::open(&repo);
        d.run_until("the worktree to be listed", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.worktrees.len() == 2)
        });
        d.settle_until_still();
        let row = format!(
            "Worktree detached at {}",
            &d.app.repo_state.as_ref().unwrap().worktrees[1].hash[..7]
        );
        d.context_click_label(&row);
        d.click_label("\u{E4A6} Remove This Worktree\u{2026}");
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::RemoveWorktree(_))
        ));
        let force = "Force (--force): delete uncommitted and untracked files and submodules too";
        assert_eq!(d.toggled(force), Some(false), "never forced unless ticked");
        wait_for_the_loss(&mut d);
        assert!(d.has_text_containing("0 changed and 1 untracked file(s)"));
        assert!(d.has("    work.txt"), "{:?}", d.visible_labels());
        d.click_label("Cancel");
        d.settle();
        assert!(side.join("work.txt").exists());

        // Without --force git would refuse: the button is off, and nothing is lost.
        d.context_click_label(&row);
        d.click_label("\u{E4A6} Remove This Worktree\u{2026}");
        wait_for_the_loss(&mut d);
        d.click_label("Remove Worktree");
        d.settle();
        assert!(d.app.prompt_modal.is_some(), "still asking");
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(side.join("work.txt").exists());

        d.context_click_label(&row);
        d.click_label("\u{E4A6} Remove This Worktree\u{2026}");
        wait_for_the_loss(&mut d);
        d.click_label(force);
        d.click_label("Remove Worktree");
        d.run_until("the worktree to be removed", |app| {
            app.local_jobs_pending == 0
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.worktrees.len() == 1)
        });
        assert!(!side.exists());
    });
}

#[test]
fn e2e_the_palette_prunes_a_worktree_whose_folder_was_deleted() {
    run_isolated!(
        "e2e_the_palette_prunes_a_worktree_whose_folder_was_deleted",
        |area| {
            // Only a sidebar action nobody created ran `git worktree prune` (docs/reviews/CODE_REVIEW_2026-11.md, 9.6).
            let repo = fixture_repo(area);
            let side = repo.parent().unwrap().join("gone-tree");
            git(
                &repo,
                &["worktree", "add", "-q", "--detach", side.to_str().unwrap()],
            );
            fs::remove_dir_all(&side).expect("delete the worktree's folder");
            let mut d = Driver::open(&repo);
            assert!(git_stdout(&repo, &["worktree", "list"]).contains("gone-tree"));
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::PruneWorktrees,
            );
            wait_for_the_loss(&mut d);
            d.click_label("Prune 1 Worktree");
            d.run_until("the prune to finish", |app| app.local_jobs_pending == 0);
            assert_eq!(
                status_text(&d.app),
                "Pruned 1 worktree whose folder is gone"
            );
            assert!(!git_stdout(&repo, &["worktree", "list"]).contains("gone-tree"));
        },
    );
}

#[test]
fn e2e_graph_context_menu_creates_a_branch_at_a_commit() {
    run_isolated!(
        "e2e_graph_context_menu_creates_a_branch_at_a_commit",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);

            d.context_click_label("base");
            d.click_label("\u{E3D4} Create Branch Here…");
            d.type_text("from-base");
            d.click_label("Create & Check Out");
            d.run_until("the branch to be created at the commit", |app| {
                app.prompt_modal.is_none()
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref())
                        == Some("from-base")
            });
            assert_eq!(git_stdout(&repo, &["rev-parse", "from-base"]).trim(), base);
        },
    );
}

#[test]
fn e2e_sidebar_merges_a_branch_into_the_current_one() {
    run_isolated!("e2e_sidebar_merges_a_branch_into_the_current_one", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["checkout", "-q", "-b", "feat"]);
        fs::write(repo.join("e.txt"), "feature\n").expect("write feature file");
        git(&repo, &["add", "e.txt"]);
        git(&repo, &["commit", "-qm", "feature commit"]);
        git(&repo, &["checkout", "-q", "main"]);
        let feature_head = git_stdout(&repo, &["rev-parse", "feat"]).trim().to_string();

        let mut d = Driver::open(&repo);
        d.context_click_label("Local branch feat");
        d.click_label("\u{E280} Merge 'feat' into 'main'");
        // The graph lists every branch, so the feature commit is visible before the merge runs;
        // wait for HEAD itself to reach it instead.
        d.run_until("the merge to land on main", |app| {
            !app.git_action_running()
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.head.as_deref() == Some(feature_head.as_str()))
        });
        assert!(repo.join("e.txt").exists());
        assert!(git_stdout(&repo, &["log", "--format=%s", "main"]).contains("feature commit"));
    });
}

#[test]
fn e2e_graph_creates_a_tag_at_a_commit() {
    run_isolated!("e2e_graph_creates_a_tag_at_a_commit", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);

        d.context_click_label("base");
        d.click_label("\u{E478} Create Tag Here…");
        d.type_text("v0.1-e2e");
        d.click_label("Create Tag");
        // The dialog closes at once and `git tag` runs in the background: wait for its result.
        d.run_until("the tag to be created", |app| {
            app.prompt_modal.is_none()
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.tags.iter().any(|t| t.name == "v0.1-e2e"))
        });
        let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
            .trim()
            .to_string();
        assert_eq!(
            git_stdout(&repo, &["rev-parse", "v0.1-e2e^{commit}"]).trim(),
            base
        );
    });
}

#[test]
fn e2e_sidebar_sections_stay_collapsed_across_repositories_and_restarts() {
    run_isolated!(
        "e2e_sidebar_sections_stay_collapsed_across_repositories_and_restarts",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(
                &other,
                &["commit", "-q", "--allow-empty", "-m", "other base"],
            );

            let mut d = Driver::open(&repo);
            d.settle();
            assert!(d.has("Local branch main"), "LOCAL starts expanded");
            d.click_label("LOCAL section");
            d.run_until("the collapse animation to finish", |app| {
                !app.sidebar_state.branches_open
            });
            assert!(!d.has("Local branch main"));

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository to load", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.rows.len() == 1)
            });
            d.settle();
            assert!(
                !d.app.sidebar_state.branches_open,
                "still collapsed in another repository"
            );
            assert!(!d.has("Local branch main"));

            // A restart reads the saved config.
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.sidebar_open_sections.get("local"), Some(&false));
            let restarted = crate::sidebar::SidebarState::with_saved_sections(&saved);
            assert!(!restarted.branches_open);
            assert!(
                restarted.remotes_open,
                "untouched sections keep their state"
            );
        },
    );
}

#[test]
fn e2e_long_active_branch_keeps_sidebar_badges_inside_a_narrow_sidebar() {
    run_isolated!(
        "e2e_long_active_branch_keeps_sidebar_badges_inside_a_narrow_sidebar",
        |area| {
            let repo = fixture_repo(area);
            let long = "feature/a-very-long-branch-name-that-does-not-fit-the-sidebar";
            git(&repo, &["checkout", "-q", "-b", long]);
            let mut d = Driver::open_with(&repo, |app| app.config.sidebar_width = 160.0);
            d.settle();

            let sidebar_right = d.app.config.sidebar_width;
            let badges: Vec<&TextHit> = d
                .texts
                .iter()
                .filter(|hit| matches!(hit.text.as_str(), "LOCAL" | "L"))
                .filter(|hit| hit.clip.contains(hit.center))
                .collect();
            assert_eq!(
                badges.len(),
                2,
                "one badge per local branch: {:?}",
                d.visible_labels()
            );
            for badge in badges {
                assert!(
                    badge.center.x < sidebar_right,
                    "badge at x={} is past the sidebar edge {sidebar_right}",
                    badge.center.x
                );
            }
        },
    );
}

#[test]
fn e2e_graph_branch_label_menu_renames_the_branch() {
    run_isolated!("e2e_graph_branch_label_menu_renames_the_branch", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["branch", "topic"]);
        let mut d = Driver::open(&repo);

        // The commit menu offers rename for each local branch on the commit.
        d.context_click_label("second");
        d.click_label("\u{E278} Branches on This Commit");
        assert!(
            d.has("\u{E3B4} Rename Branch 'topic'…"),
            "{:?}",
            d.visible_labels()
        );
        d.key(Key::Escape, Modifiers::NONE);

        // The label's own menu shows the branch's actions, rename included. topic is on main's
        // commit, counted after main's label: hovering it lists both.
        let main = d.target("Branch label main").expect("main label");
        hover(&mut d, main);
        d.context_click_label("Branch label topic");
        assert!(d.has("\u{E182} Check Out Branch"));
        assert!(d.has("\u{E4A6} Delete Branch..."));
        d.click_label("\u{E3B4} Rename Branch...");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::RenameBranch { .. })
        ));
        d.type_text("renamed");
        d.click_label("Rename Branch");
        d.run_until("the branch to be renamed", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.branches.iter().any(|b| b.name == "renamed"))
        });
        assert!(
            git_stdout(&repo, &["branch", "--list", "topic"])
                .trim()
                .is_empty()
        );
    });
}

#[test]
fn e2e_graph_branch_label_checks_out_on_double_click_only() {
    run_isolated!(
        "e2e_graph_branch_label_checks_out_on_double_click_only",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "topic", "HEAD~1"]);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);

            d.click_label("Branch label topic");
            assert!(
                d.app.selected_hashes.contains(&base),
                "a single click selects the commit"
            );
            assert_eq!(
                d.app.repo_state.as_ref().and_then(|r| r.branch.as_deref()),
                Some("main")
            );

            let pos = d.target("Branch label topic").expect("topic label");
            d.double_click(pos);
            d.run_until(
                "the double-clicked branch to be checked out",
                current_branch_is("topic"),
            );
        },
    );
}

#[test]
fn e2e_dragging_a_graph_label_onto_a_sidebar_branch_offers_fast_forward() {
    run_isolated!(
        "e2e_dragging_a_graph_label_onto_a_sidebar_branch_offers_fast_forward",
        |area| {
            let repo = fixture_repo(area);
            let topic = commit_on_branch(&repo, "topic", "topic.txt");
            let mut d = Driver::open(&repo);

            d.drag_label_onto("Branch label topic", "Local branch main");
            let menu = d
                .app
                .branch_drop_menu
                .as_ref()
                .expect("drop menu opens where released");
            assert_eq!(
                (menu.source.as_str(), menu.target.as_str()),
                ("topic", "main")
            );
            // The merge would be the same fast-forward: not offered.
            assert!(!d.has("\u{E280} Merge 'topic' into 'main'"));
            d.click_label("\u{E6A6} Fast-forward 'main' to 'topic'");
            d.run_until("main to be fast-forwarded", |app| {
                app.branch_drop_menu.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.head.clone())
                        .as_deref()
                        == Some(topic.as_str())
            });
            assert_eq!(git_stdout(&repo, &["rev-parse", "main"]).trim(), topic);
            assert!(repo.join("dir/b.txt").exists());
        },
    );
}

/// Found in the real window, 2026-12-05: the drop menu's note about a branch checked out in
/// another worktree was a label of its justified layout, and egui spread its first row, broken
/// before the worktree's path, letter by letter across the menu.
#[test]
fn e2e_the_drop_menu_says_a_branch_is_in_another_worktree_in_plain_rows() {
    run_isolated!(
        "e2e_the_drop_menu_says_a_branch_is_in_another_worktree_in_plain_rows",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "topic", "topic.txt");
            let elsewhere = area.join("a-worktree-with-a-rather-long-folder-name");
            git(
                &repo,
                &[
                    "worktree",
                    "add",
                    "-q",
                    elsewhere.to_str().unwrap(),
                    "topic",
                ],
            );
            let mut d = Driver::open(&repo);
            d.run_until("the worktrees to be read", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.worktrees.len() == 2)
            });
            let before = d.texts.clone();

            d.drag_label_onto("Local branch topic", "Branch label main");
            assert!(
                d.app.branch_drop_menu.is_some(),
                "the drop menu opens: {:?}",
                d.visible_labels()
            );
            d.settle();
            assert!(
                d.texts.iter().any(|t| t
                    .text
                    .starts_with("'topic' is checked out in the worktree at")),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.overlay_problems(&before), Vec::<String>::new());
        },
    );
}

#[test]
fn e2e_dragging_a_sidebar_branch_onto_a_graph_label_merges_diverged_branches() {
    run_isolated!(
        "e2e_dragging_a_sidebar_branch_onto_a_graph_label_merges_diverged_branches",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "topic", "topic.txt");
            git(&repo, &["stash", "-q"]);
            fs::write(repo.join("main.txt"), "main\n").expect("write main file");
            git(&repo, &["add", "--", "main.txt"]);
            git(&repo, &["commit", "-qm", "main work"]);
            git(&repo, &["stash", "pop", "-q"]);
            let mut d = Driver::open(&repo);

            d.drag_label_onto("Local branch topic", "Branch label main");
            assert!(d.app.branch_drop_menu.is_some(), "{:?}", d.visible_labels());
            assert!(
                !d.has("\u{E6A6} Fast-forward 'main' to 'topic'"),
                "diverged branches cannot be fast-forwarded"
            );
            assert!(d.has("\u{E026} Rebase 'main' onto 'topic'"));
            d.click_label("\u{E280} Merge 'topic' into 'main'");
            d.run_until("the merge to finish", |app| {
                app.branch_drop_menu.is_none() && app.local_jobs_pending == 0 && !app.is_refreshing
            });
            let merged = Command::new("git")
                .args(["merge-base", "--is-ancestor", "topic", "main"])
                .current_dir(&repo)
                .status()
                .expect("run git merge-base");
            assert!(merged.success(), "main now contains topic");
        },
    );
}

#[test]
fn e2e_solo_mode_has_a_visible_exit_button() {
    run_isolated!("e2e_solo_mode_has_a_visible_exit_button", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["branch", "topic", "HEAD~1"]);
        let mut d = Driver::open(&repo);

        d.context_click_label("Branch label topic");
        d.click_label(&crate::labels::solo_in_graph("topic"));
        d.run_until("solo mode", |app| {
            app.solo_ref.as_deref() == Some("refs/heads/topic") && !app.is_refreshing
        });
        d.settle();
        // The branch's menu now offers the way out too.
        d.context_click_label("Branch label topic");
        assert!(d.has("\u{E4F6} Show All Branches (exit solo)"));
        d.key(Key::Escape, Modifiers::NONE);

        d.click_label("\u{E4F6} Show All Branches");
        assert!(d.app.solo_ref.is_none());
    });
}

#[test]
fn e2e_solo_mode_lays_out_only_the_branch() {
    run_isolated!("e2e_solo_mode_lays_out_only_the_branch", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "-q"]);
        git(&repo, &["checkout", "-q", "-b", "topic"]);
        let topic = commit_at(&repo, "2030-01-01T10:00:00", "topic.txt");
        git(&repo, &["checkout", "-q", "main"]);
        let newest = commit_at(&repo, "2030-01-02T10:00:00", "main.txt");
        git(&repo, &["stash", "pop", "-q"]);

        let mut d = Driver::open(&repo);
        d.settle();
        assert_eq!(d.app.graph_state.max_lanes, 2);

        d.context_click_label("Branch label main");
        d.click_label(&crate::labels::solo_in_graph("main"));
        d.run_until("solo mode on main", solo_loaded);
        d.settle();
        let rows = graph_hashes(&d.app);
        assert_eq!(rows.first(), Some(&newest));
        assert!(
            !rows.contains(&topic),
            "topic's commit is not main's history: {rows:?}"
        );
        assert_eq!(d.app.graph_state.max_lanes, 1, "one lane for one branch");
        assert!(!d.has("Branch label topic"), "{:?}", d.visible_labels());
    });
}

#[test]
fn e2e_solo_mode_shows_the_upstream_and_hides_other_branches() {
    run_isolated!(
        "e2e_solo_mode_shows_the_upstream_and_hides_other_branches",
        |area| {
            let repo = fixture_repo(area);
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = area.join("origin.git");
            git(
                &repo,
                &["remote", "add", "origin", &remote.to_string_lossy()],
            );
            git(&repo, &["push", "-q", "-u", "origin", "main"]);
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "-b", "topic"]);
            commit_at(&repo, "2030-01-01T10:00:00", "topic.txt");
            // origin/topic has a commit topic has not pulled yet.
            let pushed = commit_at(&repo, "2030-01-02T10:00:00", "pushed.txt");
            git(&repo, &["push", "-q", "-u", "origin", "topic"]);
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            git(&repo, &["checkout", "-q", "main"]);
            // A branch of its own, newer than everything else.
            git(&repo, &["checkout", "-q", "-b", "other"]);
            let other = commit_at(&repo, "2030-01-03T10:00:00", "other.txt");
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["stash", "pop", "-q"]);

            let mut d = Driver::open(&repo);
            d.settle();
            d.context_click_label("Branch label topic");
            d.click_label(&crate::labels::solo_in_graph("topic"));
            d.run_until("solo mode on topic", solo_loaded);
            d.settle();

            let rows = graph_hashes(&d.app);
            assert!(
                rows.contains(&pushed),
                "the upstream's commit stays in view: {rows:?}"
            );
            assert!(
                !rows.contains(&other),
                "another branch's commit is hidden: {rows:?}"
            );
            let labels = d.visible_labels();
            assert!(d.has("Branch label topic"), "{labels:?}");
            assert!(d.has("Remote branch label origin/topic"), "{labels:?}");
            // main and origin/main point into topic's history, but they are other branches.
            assert!(!d.has("Branch label main"), "{labels:?}");
            assert!(!d.has("Remote branch label origin/main"), "{labels:?}");
            assert!(
                d.app.graph_state.worktrees_by_hash.is_empty(),
                "the worktree of main is not labelled either"
            );

            d.click_label("\u{E4F6} Show All Branches");
            d.run_until("every branch again", solo_loaded);
            d.settle();
            assert!(graph_hashes(&d.app).contains(&other));
            assert!(d.has("Branch label main"));
        },
    );
}

#[test]
fn e2e_branch_tag_column_shows_the_first_label_and_opens_every_label_on_hover() {
    run_isolated!(
        "e2e_branch_tag_column_shows_the_first_label_and_opens_every_label_on_hover",
        |area| {
            let repo = repo_with_three_labels_on_head(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let labels = d.visible_labels();
            // The checked-out branch first, the others counted next to it.
            assert!(d.has("Branch label main"), "{labels:?}");
            assert!(d.has("2 more labels"), "{labels:?}");
            assert!(!d.has("Branch label topic"), "{labels:?}");
            assert!(!d.has("Tag label v1.0"), "{labels:?}");
            // In their own column, left of the graph, not in the commit message.
            let main = d.target("Branch label main").expect("main label");
            let header = d.text_center("BRANCH / TAG").expect("the column's header");
            let subject = d.text_center("second").expect("the commit's message");
            assert!(
                (main.x - header.x).abs() < 80.0 && main.x < subject.x - 60.0,
                "{main:?} {header:?} {subject:?}"
            );

            hover(&mut d, main);
            let labels = d.visible_labels();
            assert!(d.has("Branch label topic"), "{labels:?}");
            assert!(d.has("Tag label v1.0"), "{labels:?}");
            // Each label of the list has its own menu, and the list stays open while it is open.
            d.context_click_label("Branch label topic");
            assert!(
                d.has("\u{E3B4} Rename Branch..."),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.has("Tag label v1.0"), "{:?}", d.visible_labels());

            // Away from it, the list closes.
            hover(&mut d, subject);
            assert!(!d.has("Branch label topic"), "{:?}", d.visible_labels());
            assert!(d.has("Branch label main"));
        },
    );
}

#[test]
fn e2e_a_collapsed_branch_tag_column_still_shows_that_a_commit_has_labels() {
    run_isolated!(
        "e2e_a_collapsed_branch_tag_column_still_shows_that_a_commit_has_labels",
        |area| {
            let repo = repo_with_three_labels_on_head(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.graph_state.refs_width = crate::graph::canvas::MIN_REFS_COLUMN_WIDTH;
            });
            d.settle();
            // One chip with the number of labels in place of the name and the counter.
            let labels = d.visible_labels();
            assert!(d.has("Branch label main"), "{labels:?}");
            assert!(!d.has("2 more labels"), "{labels:?}");
            let main = d.target("Branch label main").expect("main label");
            assert!(
                d.texts
                    .iter()
                    .any(|t| t.text == "3" && t.rect.contains(main)),
                "{labels:?}"
            );

            hover(&mut d, main);
            let labels = d.visible_labels();
            assert!(d.has("Branch label topic"), "{labels:?}");
            assert!(d.has("Tag label v1.0"), "{labels:?}");
            // The whole names, though the column is narrower than any of them.
            assert!(labels.iter().any(|l| l == "topic"), "{labels:?}");
        },
    );
}

#[test]
fn e2e_hiding_the_branch_tag_column_puts_the_labels_before_the_message() {
    run_isolated!(
        "e2e_hiding_the_branch_tag_column_puts_the_labels_before_the_message",
        |area| {
            let repo = repo_with_three_labels_on_head(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let header = d.text_center("BRANCH / TAG").expect("the column's header");
            d.click_with(header, PointerButton::Secondary);
            d.click_label("Branch / Tag");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(!d.app.graph_state.show_refs);
            assert!(
                !d.app.config.show_refs,
                "the choice is saved with the other columns"
            );
            assert!(d.text_center("BRANCH / TAG").is_none());

            let labels = d.visible_labels();
            assert!(d.has("Branch label main"), "{labels:?}");
            assert!(d.has("2 more labels"), "{labels:?}");
            let main = d.target("Branch label main").expect("main label");
            let subject = d.text_center("second").expect("the commit's message");
            assert!(
                main.x < subject.x && (subject.y - main.y).abs() < 2.0,
                "{main:?} {subject:?}"
            );
        },
    );
}

#[test]
fn e2e_solo_mode_ends_when_the_branch_is_deleted() {
    run_isolated!("e2e_solo_mode_ends_when_the_branch_is_deleted", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["branch", "topic", "HEAD~1"]);
        let mut d = Driver::open(&repo);
        d.settle();
        d.context_click_label("Branch label topic");
        d.click_label(&crate::labels::solo_in_graph("topic"));
        d.run_until("solo mode on topic", solo_loaded);

        git(&repo, &["branch", "-q", "-D", "topic"]);
        d.app.refresh_state();
        d.run_until("solo mode to end", |app| {
            app.solo_ref.is_none() && solo_loaded(app)
        });
        assert_eq!(graph_hashes(&d.app).len(), 2, "every commit again");
    });
}

/// Inside a submodule, the top bar's first crumb is the one visible way back to the main
/// repository, at every window size (on a narrow one it is "↖" alone).
#[test]
fn e2e_a_submodule_returns_to_its_main_repository_from_the_top_bar() {
    run_isolated!(
        "e2e_a_submodule_returns_to_its_main_repository_from_the_top_bar",
        |area| {
            let source = area.join("library");
            fs::create_dir_all(&source).expect("create submodule source");
            git(&source, &["init", "-q", "-b", "main"]);
            git(
                &source,
                &[
                    "-c",
                    "user.name=E2E",
                    "-c",
                    "user.email=e2e@example.invalid",
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "library",
                ],
            );
            let main = area.join("superproject");
            fs::create_dir_all(&main).expect("create main repository");
            git(&main, &["init", "-q", "-b", "main"]);
            git(&main, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&main, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(
                &main,
                &[
                    "-c",
                    "protocol.file.allow=always",
                    "submodule",
                    "add",
                    "-q",
                    source.to_str().unwrap(),
                    LONG_RELEASE,
                ],
            );
            git(&main, &["commit", "-qm", "add the submodule"]);
            let sub = canonical_path(&main.join(LONG_RELEASE)).expect("canonicalize submodule");
            fs::write(sub.join("new.txt"), "a change\n").expect("write a change");
            let main = canonical_path(&main).expect("canonicalize main repository");

            for size in [vec2(1440.0, 900.0), vec2(1100.0, 760.0), vec2(860.0, 600.0)] {
                let mut d = Driver::open(&sub);
                d.viewport = size;
                d.settle();
                assert!(
                    d.app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.parent_repo.is_some())
                );
                assert_eq!(
                    d.widget_matches("Return to the main repository").len(),
                    1,
                    "[{}x{}] one way back, in the top bar",
                    size.x,
                    size.y
                );
                d.click_label("Return to the main repository");
                d.run_until("the main repository to open", |app| {
                    app.repo_state.as_ref().is_some_and(|r| {
                        canonical_path(Path::new(&r.root)).ok() == Some(main.clone())
                    })
                });
                d.settle();
                assert!(
                    !d.has("Return to the main repository"),
                    "no way back from the main repository"
                );
            }
        },
    );
}

#[test]
fn e2e_annotated_and_signed_tag_creation_and_details() {
    run_isolated!(
        "e2e_annotated_and_signed_tag_creation_and_details",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            // 1. Open CreateTag modal from commit context menu
            d.context_click_label("second");
            d.click_label("\u{E478} Create Tag Here…");
            match d.app.prompt_modal.as_mut() {
                Some(PromptModal::CreateTag { name, message, .. }) => {
                    *name = "v1.2.0".into();
                    *message = "Release v1.2.0\n\n- Highlight 1\n- Highlight 2".into();
                }
                _ => panic!("expected CreateTag modal"),
            }
            d.settle();
            assert!(d.has("Create Annotated Tag"));

            // 2. Click Create Annotated Tag
            d.click_label("Create Annotated Tag");
            d.run_until("the annotated tag appears", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.tags.iter().any(|t| t.name == "v1.2.0"))
            });

            // 3. Inspect tag detail
            let detail = ctrlgit_core::ops::read_tag_detail(repo.to_str().unwrap(), "v1.2.0")
                .expect("read tag detail");
            assert_eq!(detail.name, "v1.2.0");
            assert!(detail.is_annotated);
            assert!(!detail.is_signed);
            assert!(
                detail
                    .message
                    .as_deref()
                    .unwrap()
                    .contains("Release v1.2.0")
            );
            assert!(detail.message.as_deref().unwrap().contains("- Highlight 1"));

            // 4. Open TagDetail modal, as the sidebar and the graph ask: read on a thread (the
            // signature check runs gpg), shown when it answers.
            d.app.open_tag_detail("v1.2.0".into());
            d.run_until("the tag details dialog opens", |app| {
            matches!(&app.prompt_modal, Some(PromptModal::TagDetail(shown)) if *shown == detail)
        });
            d.settle();
            assert!(d.has("Close"));
            assert!(d.has("v1.2.0"));
            assert!(d.has("(Annotated Tag)"));

            // 5. Close modal
            d.click_label("Close");
            assert!(d.app.prompt_modal.is_none());
        },
    );
}

/// Checking out a tag from the sidebar moves HEAD there (detached), not only the selection.
/// What needs a commit is off on a tag of a folder or of a file, with the reason, and a double click
/// runs nothing; what git allows stays.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn tag_checkout__a_tag_on_no_commit_is_refused_before_git_runs() {
    run_isolated!(
        "tag_checkout__a_tag_on_no_commit_is_refused_before_git_runs",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["tag", "-a", "-m", "x", "folder", "HEAD^{tree}"]);
            git(&repo, &["tag", "file", "HEAD:a.txt"]);
            git(&repo, &["tag", "fine", "HEAD"]);
            let mut d = Driver::open(&repo);
            d.click_label("TAGS section");
            d.settle();
            for (tag, names, has_files) in [
                ("folder", "a folder of files", true),
                ("file", "a file", false),
            ] {
                d.context_click_label(tag);
                d.settle();
                for (label, on) in [
                    ("\u{E182} Check Out Tag (Detached HEAD)", false),
                    ("\u{E3D4} Create Branch Here…", false),
                    ("\u{E0A0} Compare with 'main'", has_files),
                    ("\u{E00C} Export Tag as Archive…", has_files),
                    ("\u{E4C0} Push Tag to Remote", true),
                    ("\u{E4A6} Delete Tag…", true),
                ] {
                    assert_eq!(d.enabled(label), Some(on), "{tag}: {label}");
                }
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
                let asked = last_git_command_id();
                let ctx = d.ctx.clone();
                let checkout = SidebarAction::CheckoutTag(tag.to_string());
                d.app.handle_sidebar_action(&ctx, checkout);
                d.settle();
                let said = format!("The tag {tag} is on no commit: it names {names}");
                assert_eq!(
                    status_text(&d.app),
                    format!("{said}. Nothing was checked out.")
                );
                assert_eq!(git_commands_since(&repo, asked), Vec::<String>::new());
                // Nor is a CI status read for what is no commit, once it is pushed.
                assert!(d.app.tags_pushed_follow_up(&[tag.to_string()]).is_none());
            }
            assert!(d.app.tags_pushed_follow_up(&["fine".to_string()]).is_some());
        }
    );
}

#[test]
fn e2e_sidebar_checks_out_a_tag() {
    run_isolated!("e2e_sidebar_checks_out_a_tag", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["tag", "release-one", "HEAD~1"]);
        let tagged = git_stdout(&repo, &["rev-parse", "HEAD~1"])
            .trim()
            .to_string();
        let mut d = Driver::open(&repo);
        d.run_until("the tag", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.tags.iter().any(|t| t.name == "release-one"))
        });
        d.click_label("TAGS section");
        d.settle();
        // The graph draws the tag too: the sidebar's is the leftmost.
        let pos = d
            .texts
            .iter()
            .filter(|hit| hit.text == "release-one" && hit.clip.contains(hit.center))
            .map(|hit| hit.center)
            .min_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap_or_else(|| panic!("no tag in the sidebar: {:?}", d.visible_labels()));
        d.click_with(pos, PointerButton::Secondary);
        d.click_label("\u{E182} Check Out Tag (Detached HEAD)");
        d.run_until("the tag checkout", |app| {
            app.local_jobs_pending == 0
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.head.as_deref() == Some(tagged.as_str()))
        });
        assert_eq!(head_hash(&repo), tagged);
        assert!(
            git_stdout(&repo, &["branch", "--show-current"])
                .trim()
                .is_empty(),
            "detached"
        );
    });
}

/// A tag beside a branch of its name: *Check Out Tag* detaches HEAD at the tag. It passed the
/// bare name, which `git checkout` takes for the branch.
#[test]
#[allow(non_snake_case)]
fn tag_checkout__a_tag_beside_a_branch_of_its_name_detaches_at_the_tag() {
    run_isolated!(
        "tag_checkout__a_tag_beside_a_branch_of_its_name_detaches_at_the_tag",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["tag", "rel", "HEAD~1"]);
            git(&repo, &["branch", "rel", "HEAD"]);
            let tagged = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.run_until("the tag", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.tags.iter().any(|t| t.name == "rel"))
            });
            d.click_label("TAGS section");
            d.settle();
            // The sidebar's rows are the leftmost; the tag's comes after the branch's.
            let left = d
                .texts
                .iter()
                .filter(|hit| hit.text == "rel" && hit.clip.contains(hit.center))
                .map(|hit| hit.center.x)
                .fold(f32::INFINITY, f32::min);
            let pos = d
                .texts
                .iter()
                .filter(|hit| hit.text == "rel" && hit.clip.contains(hit.center))
                .map(|hit| hit.center)
                .filter(|center| center.x < left + 40.0)
                .max_by(|a, b| a.y.total_cmp(&b.y))
                .unwrap_or_else(|| panic!("no tag in the sidebar: {:?}", d.visible_labels()));
            d.click_with(pos, PointerButton::Secondary);
            d.click_label("\u{E182} Check Out Tag (Detached HEAD)");
            d.run_until("the tag checkout", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.head.as_deref() != Some(""))
                    && git_stdout(&repo, &["rev-parse", "HEAD"]).trim()
                        != git_stdout(&repo, &["rev-parse", "main"]).trim()
            });
            assert_eq!(head_hash(&repo), tagged);
            assert!(
                git_stdout(&repo, &["branch", "--show-current"])
                    .trim()
                    .is_empty(),
                "detached at the tag, not on the branch"
            );
        }
    );
}

#[test]
fn e2e_the_sidebar_steps_aside_while_two_commits_are_compared() {
    run_isolated!(
        "e2e_the_sidebar_steps_aside_while_two_commits_are_compared",
        |area| {
            // The comparison is a diff too: it gets the width the file diffs get.
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert!(d.app.is_sidebar_visible() && d.has("LOCAL"));
            open_compare(&mut d);
            assert!(!d.app.is_sidebar_visible());
            assert!(!d.has("LOCAL"), "the sidebar is not drawn");

            // Shown by hand, it stays until the comparison is left.
            d.key(Key::B, Modifiers::COMMAND | Modifiers::SHIFT);
            d.settle();
            assert!(d.app.is_sidebar_visible() && d.has("LOCAL"));
            d.click_label("Graph");
            d.settle();
            assert!(
                d.app.is_sidebar_visible() && d.has("LOCAL"),
                "back with the graph"
            );
            open_compare(&mut d);
            assert!(
                !d.app.is_sidebar_visible(),
                "hidden again for the next comparison"
            );
            assert!(
                d.app.config.show_sidebar,
                "the sidebar setting itself is untouched"
            );

            // Off in Settings: the sidebar stays.
            d.click_label("Graph");
            d.app.config.diff_hide_sidebar = false;
            open_compare(&mut d);
            assert!(d.app.is_sidebar_visible());
        },
    );
}

#[test]
fn e2e_the_history_opened_from_a_commit_on_another_branch_is_not_empty() {
    run_isolated!(
        "e2e_the_history_opened_from_a_commit_on_another_branch_is_not_empty",
        |area| {
            // The file doesn't exist from `HEAD`: the history must be the one of the branch on screen.
            let (repo, commits) = repo_with_a_file_on_another_branch(area);
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &commits[1], "new.txt");
            d.click_label("File History");
            d.run_until("the file's three commits", |app| {
                history_subjects(app).len() == 3
            });

            // The commit the diff came from is selected, with that diff beside it.
            d.run_until("the selected commit's diff", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.diff.as_ref().is_some_and(|(hash, diff)| {
                        *hash == commits[1] && diff.as_deref().is_ok_and(|d| d.contains("+beta"))
                    })
                })
            });
            d.settle();
            assert_eq!(d.app.file_history.as_ref().unwrap().selected, 1);
            assert!(
                d.has("feature 1") && d.has("feature 2") && d.has("feature 3"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("No commit has this file yet."));
            assert!(
                d.has_text_starting_with("on feature"),
                "where it is read from: {:?}",
                d.visible_labels()
            );

            d.key(Key::ArrowUp, Modifiers::NONE);
            d.run_until("the diff of the newest", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.diff
                        .as_ref()
                        .is_some_and(|(_, d)| d.as_deref().is_ok_and(|d| d.contains("+gamma")))
                })
            });
        },
    );
}

#[test]
fn e2e_the_history_can_be_read_from_another_branch_that_holds_the_commit() {
    run_isolated!(
        "e2e_the_history_can_be_read_from_another_branch_that_holds_the_commit",
        |area| {
            let (repo, commits) = repo_with_a_file_on_another_branch(area);
            git(&repo, &["branch", "-q", "short", &commits[1]]);
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &commits[0], "new.txt");
            d.click_label("File History");
            d.run_until("the history of the newest branch", |app| {
                !app.file_history.as_ref().is_some_and(|h| h.loading) && app.file_history.is_some()
            });
            d.settle();

            let start = d
                .app
                .file_history
                .as_ref()
                .unwrap()
                .start
                .clone()
                .expect("where it was read from");
            assert_eq!(start.branches.len(), 2, "{:?}", start.branches);
            let shown = start.rev.trim_start_matches("refs/heads/").to_string();
            let other = if shown == "short" { "feature" } else { "short" };
            d.click_label(&shown);
            d.settle();
            d.click_label(other);
            let expected = if other == "short" {
                vec!["feature 2", "feature 1"]
            } else {
                vec!["feature 3", "feature 2", "feature 1"]
            };
            d.run_until("the other branch's commits", |app| {
                history_subjects(app) == expected
            });

            // The choice stays, with the commit on screen selected.
            d.run_until("the commit opened from", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.selected_entry().is_some_and(|e| e.hash == commits[0]) && !h.loading
                })
            });
            assert!(
                d.app
                    .file_history
                    .as_ref()
                    .unwrap()
                    .start
                    .as_ref()
                    .is_some_and(|s| s.rev.ends_with(other) && s.branches.len() == 2)
            );
        },
    );
}

#[test]
fn e2e_the_refs_and_files_filters_keep_their_own_text() {
    run_isolated!(
        "e2e_the_refs_and_files_filters_keep_their_own_text",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.click_label("Filter refs...");
            d.type_text("main");
            d.settle();
            assert_eq!(d.app.sidebar_state.refs_filter, "main");

            // The files tab shows all its files: what was typed for the refs is not its filter.
            d.click_label("Files");
            d.run_until("the file list", |app| app.sidebar_state.files_loaded);
            d.settle();
            assert!(
                d.has("Filter files..."),
                "its box is empty: {:?}",
                d.visible_labels()
            );
            assert!(d.has("a.txt"), "{:?}", d.visible_labels());

            d.click_label("Filter files...");
            d.type_text("a.txt");
            d.settle();
            assert_eq!(d.app.sidebar_state.files_filter, "a.txt");
            assert_eq!(
                d.app.sidebar_state.refs_filter, "main",
                "the refs keep theirs"
            );
            assert!(!d.has("c.txt"), "{:?}", d.visible_labels());

            d.click_label("Refs");
            d.settle();
            assert!(
                !d.has("Filter refs..."),
                "its box holds what was typed for it"
            );
            assert_eq!(
                d.app.sidebar_state.files_filter, "a.txt",
                "the files keep theirs"
            );
        },
    );
}

#[test]
fn e2e_assume_unchanged_and_skip_worktree() {
    run_isolated!("e2e_assume_unchanged_and_skip_worktree", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        fs::write(repo.join("tracked.txt"), "hello world\n").expect("write tracked.txt");
        git(&repo, &["add", "tracked.txt"]);
        git(&repo, &["commit", "-qm", "initial commit"]);

        // Uncommitted file so driver.open succeeds with repo.changes > 0
        fs::write(repo.join("dummy.txt"), "dummy unstaged\n").expect("write dummy.txt");

        let repo_str = repo.to_string_lossy().to_string();

        // 1. Mark file as assume-unchanged via ops
        ctrlgit_core::ops::set_assume_unchanged(&repo_str, &["tracked.txt".to_string()], true)
            .expect("set assume-unchanged");

        let mut d = Driver::open(&repo);
        d.run_until("assume-unchanged is tracked in repo_state", |app| {
            app.repo_state.as_ref().is_some_and(|r| {
                r.working
                    .assume_unchanged
                    .contains(&"tracked.txt".to_string())
            })
        });
        d.settle();

        // Check section heading and badge
        assert!(
            d.has("Locally Ignored Files (1)"),
            "expected Locally Ignored Files section heading"
        );
        assert!(d.has("assumed"), "expected 'assumed' badge");
        assert!(d.has("tracked.txt"), "expected 'tracked.txt' in list");

        // 2. Open Command Palette and run ManageLocallyIgnored
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::ManageLocallyIgnored,
        );
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::LocallyIgnoredFiles { .. })
        ));
        assert!(d.has("Locally Ignored Files (update-index)"));
        assert!(d.has("[ASSUMED]"));

        // Close modal
        d.click_label("Close");
        d.settle();
        assert!(d.app.prompt_modal.is_none());

        // 3. Switch to skip-worktree
        ctrlgit_core::ops::set_assume_unchanged(&repo_str, &["tracked.txt".to_string()], false)
            .expect("clear assume-unchanged");
        ctrlgit_core::ops::set_skip_worktree(&repo_str, &["tracked.txt".to_string()], true)
            .expect("set skip-worktree");

        d.app.refresh_state();
        d.run_until("skip-worktree is tracked in repo_state", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.skip_worktree.contains(&"tracked.txt".to_string()))
        });
        d.settle();

        assert!(d.has("skipped"), "expected 'skipped' badge");

        // 4. Clear skip-worktree via Command Palette
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::ClearSkipWorktree,
        );
        d.run_until("skip-worktree cleared in repo_state", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.skip_worktree.is_empty())
        });
        d.settle();
        assert!(!d.has("skipped"));
    });
}

/// The *Locally Ignored Files* section stays inside the inspector. Its header used to ask for
/// the title plus the whole width: egui then moved the panel's left edge, and the graph was
/// drawn over the inspector (seen on the Linux kernel, its case-colliding files skipped).
#[test]
fn e2e_locally_ignored_files_stay_inside_the_inspector() {
    run_isolated!(
        "e2e_locally_ignored_files_stay_inside_the_inspector",
        |area| {
            let repo = area.join("repo");
            let dir = repo.join("tools/memory-model/litmus-tests");
            fs::create_dir_all(&dir).expect("create the folders");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            let long = "tools/memory-model/litmus-tests/Z6.0+pooncelock+poonceLock+pombonce.litmus";
            fs::write(repo.join(long), "C Z6.0\n").expect("write the long file");
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "initial commit"]);
            fs::write(repo.join("dummy.txt"), "dummy unstaged\n").expect("write dummy.txt");
            let repo_str = repo.to_string_lossy().to_string();
            ctrlgit_core::ops::set_skip_worktree(&repo_str, &[long.to_string()], true)
                .expect("set skip-worktree");

            let inspector_width = 300.0;
            let mut d =
                Driver::open_with(&repo, |app| app.config.inspector_width = inspector_width);
            d.run_until("the skipped file in repo_state", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.skip_worktree.is_empty())
            });
            d.settle();

            let panel_left = VIEWPORT.x - inspector_width;
            let restore = d
                .widgets
                .iter()
                .find(|w| w.label == "Restore all")
                .expect("the Restore all button")
                .rect;
            assert!(
                restore.right() <= VIEWPORT.x && restore.left() >= panel_left,
                "Restore all ({restore:?}) inside the inspector ({panel_left}..{})",
                VIEWPORT.x
            );
            let title = d
                .texts
                .iter()
                .find(|hit| hit.text.contains("Locally Ignored"))
                .expect("the section title");
            assert!(
                title.center.x > panel_left,
                "the section title ({:?}) inside the inspector, not under the graph",
                title.center
            );
        }
    );
}

#[test]
fn e2e_submodule_add_deinit_and_sync() {
    run_isolated!("e2e_submodule_add_deinit_and_sync", |area| {
        let parent = area.join("parent");
        let child = area.join("child");
        fs::create_dir_all(&parent).expect("create parent");
        fs::create_dir_all(&child).expect("create child");

        // Child repo setup
        git(&child, &["init", "-q", "-b", "main"]);
        git(&child, &["config", "user.name", "CtrlGit Submodule E2E"]);
        git(&child, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&child, &["config", "core.autocrlf", "false"]);
        fs::write(child.join("lib.txt"), "submodule library content\n").unwrap();
        git(&child, &["add", "lib.txt"]);
        git(&child, &["commit", "-qm", "child initial"]);

        // Parent repo setup
        git(&parent, &["init", "-q", "-b", "main"]);
        git(&parent, &["config", "user.name", "CtrlGit Submodule E2E"]);
        git(&parent, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&parent, &["config", "core.autocrlf", "false"]);
        git(&parent, &["config", "protocol.file.allow", "always"]);
        fs::write(parent.join("README.md"), "# Parent Repo\n").unwrap();
        git(&parent, &["add", "README.md"]);
        git(&parent, &["commit", "-qm", "parent initial"]);

        // Make an uncommitted change so Driver::open succeeds
        fs::write(parent.join("working.txt"), "working changes\n").unwrap();

        let mut d = Driver::open(&parent);
        d.settle();

        // 1. Verify SUBMODULES section is visible even when empty
        assert!(d.has("SUBMODULES"), "expected SUBMODULES header");
        assert!(d.has("  (No submodules)"), "expected empty placeholder");

        // 2. Open Add Submodule modal via PaletteCommand
        d.app
            .execute_palette_command(crate::modals::command_palette::PaletteCommand::AddSubmodule);
        d.settle();
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::AddSubmodule { .. })
        ));
        assert!(
            d.has("Add Submodule"),
            "expected Add Submodule dialog title"
        );

        // Close modal
        d.click_label("Cancel");
        d.settle();
        assert!(d.app.prompt_modal.is_none());

        // 3. Add submodule via core ops
        let parent_str = parent.to_string_lossy().to_string();
        let child_str = child.to_string_lossy().to_string();
        ctrlgit_core::ops::add_submodule(
            &parent_str,
            &child_str,
            "deps/child",
            Some("main"),
            &ctrlgit_core::ops::NestedTrust::default(),
        )
        .expect("add submodule");

        // Refresh app state
        d.app.refresh_state();
        d.run_until("submodule appears in repo_state", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.submodules.iter().any(|s| s.path == "deps/child"))
        });
        d.settle();

        assert!(d.has("SUBMODULES"), "expected SUBMODULES header");
        assert!(d.has("deps/child"), "expected child submodule in list");
        assert!(d.has("Sync all"), "expected Sync all quick button");
        assert!(d.has("Update all"), "expected Update all quick button");

        // 4. Open Deinit Submodule modal
        d.app.open_deinit_submodule("deps/child");
        d.run_until("the deinit dialog's read", |app| {
            matches!(&app.prompt_modal, Some(PromptModal::DeinitSubmodule(form)) if form.lost.is_some())
        });
        d.settle();
        assert!(
            d.has("Deinitialize Submodule"),
            "expected Deinitialize Submodule modal title"
        );
        assert!(d.has("Force (--force: delete its uncommitted work too)"));

        // Close deinit modal
        d.click_label("Cancel");
        d.settle();
        assert!(d.app.prompt_modal.is_none());

        // 5. Run SyncAllSubmodules palette command
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::SyncAllSubmodules,
        );
        d.settle();

        // 6. Run UpdateAllSubmodules palette command
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::UpdateAllSubmodules,
        );
        d.settle();
    });
}

#[test]
fn e2e_reflog_explorer() {
    run_isolated!("e2e_reflog_explorer", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit Reflog E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        // Commit 1
        fs::write(repo.join("file1.txt"), "first line\n").unwrap();
        git(&repo, &["add", "file1.txt"]);
        git(&repo, &["commit", "-qm", "initial commit"]);

        // Commit 2
        fs::write(repo.join("file2.txt"), "second line\n").unwrap();
        git(&repo, &["add", "file2.txt"]);
        git(&repo, &["commit", "-qm", "second commit"]);

        // Checkout a new branch
        git(&repo, &["checkout", "-q", "-b", "feature"]);
        fs::write(repo.join("feature.txt"), "feature data\n").unwrap();
        git(&repo, &["add", "feature.txt"]);
        git(&repo, &["commit", "-qm", "feature commit"]);

        // Working change so Driver::open succeeds
        fs::write(repo.join("working.txt"), "uncommitted\n").unwrap();

        let mut d = Driver::open(&repo);
        d.settle();

        // 1. Verify Reflog tab exists in primary tabs
        assert!(d.has("Reflog"), "expected Reflog primary tab");

        // 2. Click Reflog tab
        d.click_label("Reflog");
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Reflog);

        // Verify Reflog Explorer UI elements
        assert!(d.has("Reflog Explorer"), "expected Reflog Explorer header");
        assert!(d.has("Ref:"), "expected Ref: label");
        assert!(d.has("Filter:"), "expected Filter: label");
        assert!(d.has("HEAD@{0}"), "expected HEAD selector");
        assert!(d.has("feature commit"), "expected feature commit message");
        assert!(d.has("commit"), "expected commit action badge");

        // 3. Open Command Palette and switch to Graph
        d.app
            .execute_palette_command(crate::modals::command_palette::PaletteCommand::FindInGraph);
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Graph);

        // 4. Open Reflog via Command Palette
        d.app
            .execute_palette_command(crate::modals::command_palette::PaletteCommand::OpenReflog);
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Reflog);

        // 5. Test filter box
        d.app.reflog_state.filter = "initial".to_string();
        d.settle();
        assert!(
            d.has("initial commit"),
            "expected initial commit under filter"
        );
        assert!(
            !d.has("feature commit"),
            "feature commit should be filtered out"
        );

        // Clear filter
        d.click_label("Clear filter");
        d.settle();
        assert!(
            d.has("feature commit"),
            "feature commit should be visible again"
        );

        // 6. Test row selection loading commit into Inspector
        d.click_label("feature commit");
        d.run_until("the commit details", |app| app.commit_detail.is_some());
        d.settle();
        assert_eq!(d.app.selected_hashes.len(), 1);

        // 7. View in Graph
        d.app
            .execute_palette_command(crate::modals::command_palette::PaletteCommand::FindInGraph);
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Graph);
    });
}

#[test]
fn e2e_muted_branches_and_rerere_info() {
    run_isolated!("e2e_muted_branches_and_rerere_info", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Mute Rerere E2E"]);
        git(
            &repo,
            &["config", "user.email", "mute-rerere-e2e@example.invalid"],
        );

        fs::write(repo.join("base.txt"), "base content\n").unwrap();
        git(&repo, &["add", "base.txt"]);
        git(&repo, &["commit", "-qm", "Base commit on main"]);

        git(&repo, &["checkout", "-qb", "feature-xyz"]);
        fs::write(repo.join("feat.txt"), "feat content\n").unwrap();
        git(&repo, &["add", "feat.txt"]);
        git(&repo, &["commit", "-qm", "Exclusive feature commit"]);

        git(&repo, &["checkout", "-q", "main"]);
        fs::write(repo.join("file1.txt"), "uncommitted work\n").unwrap();

        let repo_str = repo.to_str().unwrap();
        let rerere = ctrlgit_core::ops::get_rerere_info(repo_str);
        assert_eq!(rerere.cache_count, 0);

        ctrlgit_core::ops::rerere_set_enabled(repo_str, true).unwrap();
        let rerere_after = ctrlgit_core::ops::get_rerere_info(repo_str);
        assert!(rerere_after.enabled);

        git(&repo, &["tag", "v1.0.0"]);
        let mut d = Driver::open(&repo);
        assert!(
            d.app
                .repo_state
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .any(|r| r.subject == "Exclusive feature commit")
        );

        // 1. Mute the feature branch
        let ctx = d.ctx.clone();
        d.app
            .handle_branch_action(&ctx, BranchAction::ToggleMute("feature-xyz".to_string()));
        d.run_until("feature branch to be muted and state refreshed", |app| {
            !app.is_refreshing && app.muted_branches.contains("feature-xyz")
        });

        // Verify that the exclusive feature commit is no longer present in rows
        let rows = &d.app.repo_state.as_ref().unwrap().rows;
        assert!(
            !rows.iter().any(|r| r.subject == "Exclusive feature commit"),
            "muted branch commit must be hidden from graph rows"
        );
        assert!(
            rows.iter().any(|r| r.subject == "Base commit on main"),
            "main base commit must remain visible"
        );

        // Verify that muted branch chip is not in branches_by_hash
        assert!(
            !d.app
                .graph_state
                .branches_by_hash
                .values()
                .any(|branches| branches.iter().any(|b| b.name == "feature-xyz"))
        );

        // 2. Hide tags
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleHideTags);
        d.run_until("tags to be hidden", |app| {
            !app.is_refreshing && app.hide_tags
        });
        assert!(
            d.app.graph_state.tags_by_hash.is_empty(),
            "tags must be hidden in graph canvas"
        );

        // 3. Hide stashes
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleHideStashes);
        d.run_until("stashes to be hidden", |app| {
            !app.is_refreshing && app.hide_stashes
        });
        assert!(
            d.app.graph_state.stashes_by_hash.is_empty(),
            "stashes must be hidden in graph canvas"
        );

        // 4. Unmute all elements via banner
        d.click_label(crate::app::SHOW_ALL_HIDDEN);
        d.run_until("all elements to be unmuted", |app| {
            !app.is_refreshing
                && app.muted_branches.is_empty()
                && !app.hide_tags
                && !app.hide_stashes
        });

        // Verify exclusive feature commit is back
        let rows_back = &d.app.repo_state.as_ref().unwrap().rows;
        assert!(
            rows_back
                .iter()
                .any(|r| r.subject == "Exclusive feature commit"),
            "unmuted branch commit must reappear in graph"
        );
        assert!(
            !d.app.graph_state.tags_by_hash.is_empty(),
            "tags must reappear in graph canvas"
        );

        // 5. Test ToggleMuteAllLocalBranches
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteAllLocalBranches);
        d.run_until("all local branches to be muted", |app| {
            !app.is_refreshing
                && app.muted_branches.contains("main")
                && app.muted_branches.contains("feature-xyz")
        });

        // Toggle again to unmute all local branches
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteAllLocalBranches);
        d.run_until("all local branches to be unmuted", |app| {
            !app.is_refreshing
                && !app.muted_branches.contains("main")
                && !app.muted_branches.contains("feature-xyz")
        });
    });
}

/// When HEAD is detached (e.g. checked out at a specific commit), the graph displays
/// a checked-out branch label for HEAD on that commit.
#[test]
fn e2e_graph_shows_head_label_when_detached() {
    run_isolated!("e2e_graph_shows_head_label_when_detached", |area| {
        let repo = fixture_repo(area);
        let head = head_hash(&repo);
        git(&repo, &["checkout", "-q", "--detach"]);
        let mut d = Driver::open(&repo);
        d.run_until("detached HEAD in repo_state", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.branch.is_none() && r.head.as_deref() == Some(head.as_str()))
        });
        d.settle();
        assert!(
            d.has("Branch label HEAD"),
            "HEAD label should be visible on detached commit: {:?}",
            d.visible_labels()
        );
    });
}

/// When opening a submodule repository (which is typically in detached HEAD), its graph
/// displays a checked-out branch label for HEAD.
#[test]
fn e2e_submodule_graph_shows_head_label() {
    run_isolated!("e2e_submodule_graph_shows_head_label", |area| {
        let upstream = area.join("upstream");
        fs::create_dir_all(&upstream).expect("create upstream dir");
        git(&upstream, &["init", "-q", "-b", "main"]);
        git(&upstream, &["config", "user.name", "CtrlGit UI E2E"]);
        git(
            &upstream,
            &["config", "user.email", "ui-e2e@example.invalid"],
        );
        git(&upstream, &["config", "core.autocrlf", "false"]);
        fs::write(upstream.join("sub.txt"), "hello from sub\n").expect("write sub.txt");
        git(&upstream, &["add", "sub.txt"]);
        git(&upstream, &["commit", "-qm", "sub commit"]);
        let sub_head = head_hash(&upstream);

        let parent = area.join("parent");
        fs::create_dir_all(&parent).expect("create parent dir");
        git(&parent, &["init", "-q", "-b", "main"]);
        git(&parent, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&parent, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&parent, &["config", "core.autocrlf", "false"]);
        fs::write(parent.join("readme.txt"), "parent repo\n").expect("write readme");
        git(&parent, &["add", "readme.txt"]);
        git(&parent, &["commit", "-qm", "parent initial"]);

        git(
            &parent,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                upstream.to_str().unwrap(),
                "mysub",
            ],
        );
        git(&parent, &["commit", "-qm", "add submodule"]);

        let sub_path = canonical_path(&parent.join("mysub")).expect("canonicalize submodule");
        // Detach HEAD in the submodule, as git submodule update / recursive clones leave them
        git(&sub_path, &["checkout", "-q", "--detach"]);
        // With changes, so the HEAD label sits on the commit under the WIP row
        fs::write(sub_path.join("sub.txt"), "hello changed\n").expect("edit sub.txt");
        let mut d = Driver::open(&sub_path);
        d.run_until("submodule repo_state", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.head.as_deref() == Some(sub_head.as_str()))
        });
        d.settle();
        assert!(
            d.has("Branch label HEAD"),
            "HEAD label should be visible in submodule: {:?}",
            d.visible_labels()
        );
    });
}

#[test]
fn e2e_a_branch_deleted_while_another_is_hidden_leaves_the_graph_whole() {
    run_isolated!(
        "e2e_a_branch_deleted_while_another_is_hidden_leaves_the_graph_whole",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "topic", "topic.txt");
            commit_on_branch(&repo, "hidden", "hidden.txt");
            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
            d.run_until("the branch to be hidden", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| !r.rows.iter().any(|row| row.subject == "hidden work"))
            });

            // Deleted elsewhere (a terminal, another tool): the graph is read on the refs there are now.
            git(&repo, &["branch", "-q", "-D", "topic"]);
            d.app.refresh_state();
            d.run_until("the deleted branch to be gone", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branches.iter().all(|b| b.name != "topic"))
            });
            let subjects: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .map(|r| r.subject.clone())
                .collect();
            assert!(
                subjects.contains(&"second".to_string()) && subjects.contains(&"base".to_string()),
                "{subjects:?}"
            );
            assert!(
                !subjects.contains(&"hidden work".to_string()),
                "still hidden: {subjects:?}"
            );

            // A branch made since is shown, the hidden one deleted is forgotten.
            commit_on_branch(&repo, "fresh", "fresh.txt");
            git(&repo, &["branch", "-q", "-D", "hidden"]);
            d.app.refresh_state();
            d.run_until("the new branch", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.iter().any(|row| row.subject == "fresh work"))
            });
            assert!(
                d.app.muted_branches.is_empty(),
                "{:?}",
                d.app.muted_branches
            );
            assert!(d.app.sidebar_state.muted_branches.is_empty());
        },
    );
}

#[test]
fn e2e_a_hidden_branch_renamed_stays_hidden() {
    run_isolated!("e2e_a_hidden_branch_renamed_stays_hidden", |area| {
        let repo = fixture_repo(area);
        commit_on_branch(&repo, "hidden", "hidden.txt");
        let mut d = Driver::open(&repo);
        let ctx = d.ctx.clone();
        d.app
            .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
        d.run_until("the branch to be hidden", |app| {
            !app.is_refreshing && app.muted_branches.contains("hidden")
        });

        d.context_click_label("Local branch hidden");
        d.click_label("\u{E3B4} Rename Branch...");
        d.type_text("renamed");
        d.click_label("Rename Branch");
        d.run_until("the rename", |app| {
            !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.branches.iter().any(|b| b.name == "renamed"))
        });
        assert!(
            d.app.muted_branches.contains("renamed") && !d.app.muted_branches.contains("hidden")
        );
        let rows = &d.app.repo_state.as_ref().unwrap().rows;
        assert!(
            !rows.iter().any(|r| r.subject == "hidden work"),
            "still hidden in the graph"
        );
    });
}

#[test]
fn e2e_a_branch_created_at_a_commit_takes_the_changes_git_would_refuse_along() {
    run_isolated!(
        "e2e_a_branch_created_at_a_commit_takes_the_changes_git_would_refuse_along",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("lines.txt"), "1\n2\n3\n4\n5\n").expect("write lines");
            git(&repo, &["add", "lines.txt"]);
            git(&repo, &["commit", "-qm", "five lines"]);
            let five = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            fs::write(repo.join("lines.txt"), "one\n2\n3\n4\n5\n").expect("change the first line");
            git(&repo, &["add", "lines.txt"]);
            git(&repo, &["commit", "-qm", "first line"]);
            // The last line changed here, the first one differs between the commits: git refuses.
            fs::write(repo.join("lines.txt"), "one\n2\n3\n4\nmine\n")
                .expect("change the last line");
            let mut d = Driver::open(&repo);

            d.context_click_label("five lines");
            d.click_label("\u{E3D4} Create Branch Here…");
            d.type_text("feature/carried");
            d.click_label("Create & Check Out");
            // The branch shows as soon as a refresh sees it, while the job still applies the
            // stash again: wait for the job too (it failed so under load).
            d.run_until("the branch to be checked out", |app| {
                app.prompt_modal.is_none()
                    && app.local_jobs_pending == 0
                    && !app.git_action_running()
                    && !app.is_refreshing
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref())
                        == Some("feature/carried")
            });
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]).trim(), five);
            assert_eq!(
                fs::read_to_string(repo.join("lines.txt")).unwrap(),
                "1\n2\n3\n4\nmine\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
            assert!(git_stdout(&repo, &["stash", "list"]).is_empty());
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|(m, _)| m.clone())
                .unwrap_or_default();
            assert!(status.contains("stashed and applied again"), "{status}");
        },
    );
}

#[test]
fn e2e_branches_with_slashes_sit_in_folders_that_close_and_hide_together() {
    run_isolated!(
        "e2e_branches_with_slashes_sit_in_folders_that_close_and_hide_together",
        |area| {
            let repo = fixture_repo(area);
            for name in ["fix/one", "fix/ui/two", "fix/ui/three"] {
                git(&repo, &["branch", name]);
            }
            let mut d = Driver::open(&repo);
            d.settle();
            assert!(d.target("Branch folder fix").is_some());
            assert!(d.target("Branch folder fix/ui").is_some());
            assert!(d.target("Local branch fix/ui/two").is_some());
            // The rows show the last part of the name.
            assert!(d.texts.iter().any(|hit| hit.text == "two"));

            d.click_label("Branch folder fix/ui");
            assert!(d.target("Local branch fix/ui/two").is_none(), "closed");
            assert!(
                d.target("Local branch fix/one").is_some(),
                "its parent stays open"
            );
            d.click_label("Branch folder fix");
            assert!(d.target("Branch folder fix/ui").is_none());
            d.click_label("Branch folder fix");
            d.click_label("Branch folder fix/ui");
            assert!(
                d.target("Local branch fix/ui/three").is_some(),
                "open again"
            );

            let ctx = d.ctx.clone();
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::ToggleMuteBranchFolder {
                    folder: "fix/ui".to_string(),
                    branches: vec!["fix/ui/two".to_string(), "fix/ui/three".to_string()],
                },
            );
            let hidden: HashSet<String> = ["fix/ui/two", "fix/ui/three"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            assert_eq!(d.app.muted_branches, hidden);
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::ToggleMuteBranchFolder {
                    folder: "fix/ui".to_string(),
                    branches: vec!["fix/ui/two".to_string(), "fix/ui/three".to_string()],
                },
            );
            assert!(d.app.muted_branches.is_empty(), "all hidden: shown again");
        },
    );
}

#[test]
fn e2e_a_returning_repository_whose_cache_hid_other_refs_is_read_again() {
    run_isolated!(
        "e2e_a_returning_repository_whose_cache_hid_other_refs_is_read_again",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "hidden", "hidden.txt");
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(
                &other,
                &["commit", "-q", "--allow-empty", "-m", "other base"],
            );
            let other = canonical_path(&other).expect("canonicalize second repository");

            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();
            let ctx = d.ctx.clone();
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
            d.run_until("the branch to be hidden", |app| {
                !app.is_refreshing && app.muted_branches.contains("hidden")
            });
            d.app.open_repository(other.to_string_lossy().into_owned());
            // What it runs is looked at first, on a thread.
            d.settle();
            d.run_until("the second repository", |app| !app.is_refreshing);
            // Unhidden meanwhile (another window, the file edited): the cached rows lack its commits.
            d.app.config.graph_hidden_refs.remove(&root);
            d.app.open_repository(root);
            d.run_until("the first repository read again", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.iter().any(|row| row.subject == "hidden work"))
            });
            assert!(d.app.muted_branches.is_empty());
        },
    );
}

#[test]
fn e2e_a_hidden_branch_checked_out_keeps_its_label_in_the_graph() {
    run_isolated!(
        "e2e_a_hidden_branch_checked_out_keeps_its_label_in_the_graph",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "hidden", "hidden.txt");
            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("hidden".to_string()));
            d.run_until("the branch to be hidden", |app| {
                !app.is_refreshing && app.muted_branches.contains("hidden")
            });
            d.settle();
            let labelled = |app: &CtrlGitApp| {
                app.graph_state
                    .branches_by_hash
                    .values()
                    .any(|branches| branches.iter().any(|b| b.name == "hidden"))
            };
            assert!(!labelled(&d.app));

            d.app.checkout_branch("hidden");
            d.run_until("the checkout", |app| {
                !app.is_refreshing
                    && app.local_jobs_pending == 0
                    && current_branch_is("hidden")(app)
            });
            d.settle();
            assert!(labelled(&d.app), "the working tree's branch is labelled");
            assert!(
                d.app.muted_branches.contains("hidden"),
                "and still hidden once left"
            );
            let rows = &d.app.repo_state.as_ref().unwrap().rows;
            assert!(
                rows.iter().any(|r| r.subject == "hidden work"),
                "its commits are shown"
            );
        },
    );
}

#[test]
fn e2e_deleting_all_branches_on_a_commit_keeps_unmerged_ones_unless_forced() {
    run_isolated!(
        "e2e_deleting_all_branches_on_a_commit_keeps_unmerged_ones_unless_forced",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "side", "side.txt");
            git(&repo, &["branch", "extra", "side"]);
            let mut d = Driver::open(&repo);
            let open_dialog = |d: &mut Driver| {
                d.context_click_label("side work");
                d.click_label("\u{E278} Branches on This Commit");
                d.click_label("\u{E4A6} Delete All 2 Local Branches…");
                assert!(
                    matches!(
                        d.app.prompt_modal,
                        Some(PromptModal::DeleteAllBranchesConfirm { .. })
                    ),
                    "{:?}",
                    d.visible_labels()
                );
            };

            open_dialog(&mut d);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(local_branches(&repo), ["extra", "main", "side"]);

            // `git branch -d` keeps a branch main does not contain, and says so as a failure.
            open_dialog(&mut d);
            d.click_label("Delete All (2 branches)");
            d.run_until("the refused deletion", |app| {
                app.local_jobs_pending == 0 && status_text(app).starts_with("Deleted branches:")
            });
            let status = status_text(&d.app);
            assert!(status.contains("not done: "), "{status}");
            assert!(is_failure_status(&status), "{status}");
            assert_eq!(local_branches(&repo), ["extra", "main", "side"]);

            open_dialog(&mut d);
            d.click_label("Force delete (-D) unmerged branches");
            d.click_label("Delete All (2 branches)");
            d.run_until("both branches to go", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branches.len() == 1)
            });
            assert_eq!(local_branches(&repo), ["main"]);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read b.txt"),
                "bee changed\n",
                "the uncommitted change is kept"
            );
        },
    );
}

#[test]
fn e2e_deleting_all_tags_on_a_commit_asks_first() {
    run_isolated!("e2e_deleting_all_tags_on_a_commit_asks_first", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["tag", "v1", "HEAD~1"]);
        git(
            &repo,
            &["tag", "-a", "-m", "release", "v1-annotated", "HEAD~1"],
        );
        let mut d = Driver::open(&repo);
        let open_dialog = |d: &mut Driver| {
            d.context_click_label("base");
            d.click_label("\u{E478} Tags on This Commit");
            d.click_label("\u{E4A6} Delete All 2 Tags…");
            assert!(
                matches!(
                    d.app.prompt_modal,
                    Some(PromptModal::DeleteAllTagsConfirm { .. })
                ),
                "{:?}",
                d.visible_labels()
            );
        };

        open_dialog(&mut d);
        d.click_label("Cancel (Esc)");
        d.settle();
        assert!(d.app.prompt_modal.is_none());
        assert_eq!(git_stdout(&repo, &["tag"]), "v1\nv1-annotated\n");

        open_dialog(&mut d);
        d.click_label("Delete All (2 tags)");
        d.run_until("the tags to go", |app| {
            app.local_jobs_pending == 0
                && app.repo_state.as_ref().is_some_and(|r| r.tags.is_empty())
        });
        assert_eq!(git_stdout(&repo, &["tag"]), "");
        assert_eq!(status_text(&d.app), "Deleted tags: 2");
    });
}

#[test]
fn e2e_sidebar_picked_branches_and_tags_are_deleted_after_confirmation() {
    run_isolated!(
        "e2e_sidebar_picked_branches_and_tags_are_deleted_after_confirmation",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "merged", "HEAD~1"]);
            commit_on_branch(&repo, "unmerged", "unmerged.txt");
            for tag in ["t1", "t2", "t3"] {
                git(&repo, &["tag", tag]);
            }
            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();
            let picked = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();

            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::DeleteBranches(picked(&["merged", "unmerged"])),
            );
            d.settle();
            assert!(d.has("Delete Branches"), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(local_branches(&repo), ["main", "merged", "unmerged"]);

            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::DeleteBranches(picked(&["merged", "unmerged"])),
            );
            d.settle();
            d.click_label("Delete branches");
            d.run_until("the merged branch to go", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branches.iter().all(|b| b.name != "merged"))
            });
            assert_eq!(
                local_branches(&repo),
                ["main", "unmerged"],
                "`-d` keeps the branch with commits main does not have"
            );
            assert!(is_failure_status(&status_text(&d.app)));

            d.app
                .handle_sidebar_action(&ctx, SidebarAction::DeleteTags(picked(&["t1", "t2"])));
            d.settle();
            assert!(d.has("Delete Tags"), "{:?}", d.visible_labels());
            d.click_label("Cancel");
            d.settle();
            assert_eq!(git_stdout(&repo, &["tag"]), "t1\nt2\nt3\n");
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::DeleteTags(picked(&["t1", "t2"])));
            d.settle();
            d.click_label("Delete tags");
            d.run_until("two tags to go", |app| {
                app.local_jobs_pending == 0
                    && app.repo_state.as_ref().is_some_and(|r| r.tags.len() == 1)
            });
            assert_eq!(git_stdout(&repo, &["tag"]), "t3\n");

            d.app
                .handle_sidebar_action(&ctx, SidebarAction::DeleteTag("t3".to_string()));
            d.settle();
            assert!(d.has("Delete Tag"), "{:?}", d.visible_labels());
            d.click_label("Delete tag");
            d.run_until("the last tag to go", |app| {
                app.local_jobs_pending == 0
                    && app.repo_state.as_ref().is_some_and(|r| r.tags.is_empty())
            });
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Deleted tag 't3' (git tag t3 "),
                "{status}"
            );
        },
    );
}

#[test]
fn e2e_dropping_a_branch_merges_it_into_a_branch_not_checked_out() {
    run_isolated!(
        "e2e_dropping_a_branch_merges_it_into_a_branch_not_checked_out",
        |area| {
            // The drop menu offers "Merge 'topic' into 'other'" with `other` not checked out: the
            // merge checks `other` out first, like `git checkout other && git merge topic`.
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "topic", "topic.txt");
            commit_on_branch(&repo, "other", "other.txt");
            let main_before = git_stdout(&repo, &["rev-parse", "main"]);
            let mut d = Driver::open(&repo);

            d.drag_label_onto("Local branch topic", "Local branch other");
            assert!(d.app.branch_drop_menu.is_some(), "{:?}", d.visible_labels());
            d.click_label("\u{E280} Merge 'topic' into 'other'");
            d.run_until("the merge on other", |app| {
                app.branch_drop_menu.is_none()
                    && app.local_jobs_pending == 0
                    && current_branch_is("other")(app)
            });
            assert!(git_output_ok(
                &repo,
                &["merge-base", "--is-ancestor", "topic", "other"]
            ));
            assert_eq!(git_stdout(&repo, &["rev-parse", "main"]), main_before);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read b.txt"),
                "bee changed\n",
                "the uncommitted change goes along to 'other'"
            );
        },
    );
}

#[test]
fn e2e_branch_menu_fast_forwards_and_rebases_the_current_branch() {
    run_isolated!(
        "e2e_branch_menu_fast_forwards_and_rebases_the_current_branch",
        |area| {
            let repo = fixture_repo(area);
            let ahead = commit_on_branch(&repo, "ahead", "ahead.txt");
            git(&repo, &["branch", "upstream", "main"]);
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "upstream"]);
            fs::write(repo.join("upstream.txt"), "upstream\n").expect("write upstream.txt");
            git(&repo, &["add", "upstream.txt"]);
            git(&repo, &["commit", "-qm", "upstream work"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["stash", "pop", "-q"]);
            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();

            d.app
                .handle_sidebar_action(&ctx, SidebarAction::FastForward("ahead".to_string()));
            d.run_until("main to reach ahead", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.head.as_deref() == Some(ahead.as_str()))
            });
            assert_eq!(head_hash(&repo), ahead);

            // Like `git rebase upstream`: refused with unstaged changes, nothing touched...
            let rebase = |d: &mut Driver| {
                d.app.handle_branch_action(
                    &ctx,
                    BranchAction::RebaseCurrentOnto("upstream".to_string()),
                );
                // The configuration is read on a thread first when the list may be old
                // (`rebase.autoStash`, the release review of 2026-12-07, I2): the job is queued
                // after it.
                d.run_until("the rebase to end", |app| {
                    app.reads_pending == 0
                        && app.local_jobs_pending == 0
                        && status_text(app).starts_with("Rebase")
                });
                status_text(&d.app)
            };
            let status = rebase(&mut d);
            assert!(is_failure_status(&status), "{status}");
            assert!(status.contains("unstaged changes"), "{status}");
            assert_eq!(head_hash(&repo), ahead);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read b.txt"),
                "bee changed\n"
            );

            // ...unless the user's git configuration says to stash them around it.
            git(&repo, &["config", "rebase.autoStash", "true"]);
            d.app.status_message = None;
            let status = rebase(&mut d);
            assert!(status.starts_with("Rebased onto"), "{status}");
            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s", "-2", "main"]),
                "ahead work\nupstream work\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read b.txt"),
                "bee changed\n",
                "the uncommitted change survives the rebase"
            );
        },
    );
}

#[test]
fn e2e_removing_a_worktree_says_first_that_files_set_aside_there_wait() {
    run_isolated!(
        "e2e_removing_a_worktree_says_first_that_files_set_aside_there_wait",
        |area| {
            let repo = fixture_repo(area);
            let side = repo.parent().unwrap().join("side-tree");
            git(
                &repo,
                &["worktree", "add", "-q", "--detach", side.to_str().unwrap()],
            );
            // A copy a restore kept in the worktree's Git directory.
            let git_dir =
                PathBuf::from(git_stdout(&side, &["rev-parse", "--absolute-git-dir"]).trim());
            let run = git_dir.join(ctrlgit_core::ops::SET_ASIDE_DIR).join("1");
            fs::create_dir_all(run.join("files/gen")).expect("make the run");
            fs::write(run.join("list"), b"gen/f1\0").expect("write its list");
            fs::write(run.join("kept"), b"gen/f1").expect("mark it kept");
            fs::write(run.join("files/gen/f1"), "MY BUILD OUTPUT\n").expect("write the copy");
            let mut d = Driver::open(&repo);
            d.run_until("the worktree to be listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.worktrees.len() == 2)
            });
            let side_path = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.worktrees.iter().find(|w| !w.main))
                .map(|w| w.path.clone())
                .expect("the side worktree is listed");
            let ctx = d.ctx.clone();
            let ask = |d: &mut Driver| {
                d.app.handle_sidebar_action(
                    &ctx,
                    SidebarAction::RemoveWorktreePrompt {
                        path: side_path.clone(),
                        delete_branch: false,
                        delete_remote: false,
                    },
                );
                wait_for_the_loss(d);
            };
            ask(&mut d);
            let note = format!(
                "{} Untracked files set aside for a rebase there wait in",
                Codicon::Warning.glyph()
            );
            assert!(d.has_text_starting_with(&note), "{:?}", d.visible_labels());
            assert!(d.layout_problems().is_empty(), "{:?}", d.layout_problems());
            d.click_label("Remove Worktree");
            d.run_until("the refusal", |app| app.local_jobs_pending == 0);
            let status = status_text(&d.app);
            assert!(is_failure_status(&status), "{status}");
            assert!(status.contains("Nothing was removed"), "{status}");
            assert!(side.exists(), "the worktree stays");
            assert!(run.join("files/gen/f1").exists(), "the copy stays");

            // Moved out by hand: no note, and the worktree goes.
            fs::remove_file(run.join("files/gen/f1")).expect("take the copy");
            ask(&mut d);
            assert!(!d.has_text_starting_with(&note), "{:?}", d.visible_labels());
            d.click_label("Remove Worktree");
            d.run_until("the removal", |app| app.local_jobs_pending == 0);
            assert!(!side.exists(), "{}", status_text(&d.app));
        }
    );
}

#[test]
fn e2e_removing_a_worktree_with_changes_needs_force_and_a_lock_stops_it() {
    run_isolated!(
        "e2e_removing_a_worktree_with_changes_needs_force_and_a_lock_stops_it",
        |area| {
            let repo = fixture_repo(area);
            let side = repo.parent().unwrap().join("side-tree");
            git(
                &repo,
                &["worktree", "add", "-q", "--detach", side.to_str().unwrap()],
            );
            fs::write(side.join("work.txt"), "not committed\n").expect("write work.txt");
            let mut d = Driver::open(&repo);
            d.run_until("the worktree to be listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.worktrees.len() == 2)
            });
            // As the sidebar passes it: the path git lists (forward slashes on Windows), not a
            // canonical one with backslashes, which names no worktree there.
            let side_path = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.worktrees.iter().find(|w| !w.main))
                .map(|w| w.path.clone())
                .expect("the side worktree is listed");
            let ctx = d.ctx.clone();
            let ask = |d: &mut Driver| {
                d.app.handle_sidebar_action(
                    &ctx,
                    SidebarAction::RemoveWorktreePrompt {
                        path: side_path.clone(),
                        delete_branch: false,
                        delete_remote: false,
                    },
                );
                wait_for_the_loss(d);
            };
            let remove = |d: &mut Driver| {
                ask(d);
                d.click_label("Remove Worktree");
                d.run_until("the removal to end", |app| app.local_jobs_pending == 0);
            };

            // `git worktree remove` refuses while the worktree has untracked files: the button is off
            // without Force.
            remove(&mut d);
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "{:?}", d.visible_labels());
            d.click_label("Cancel");
            d.settle();
            assert!(side.join("work.txt").exists());

            fs::remove_file(side.join("work.txt")).expect("remove work.txt");
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::LockWorktreePrompt(side_path.clone()));
            d.settle();
            d.type_text("on a USB disk");
            d.click_label("Cancel");
            d.settle();
            assert!(!git_stdout(&repo, &["worktree", "list", "--porcelain"]).contains("locked"));
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::LockWorktreePrompt(side_path.clone()));
            d.settle();
            d.type_text("on a USB disk");
            d.click_label("Lock Worktree");
            d.run_until("the lock", |app| {
                app.prompt_modal.is_none() && app.local_jobs_pending == 0
            });
            assert!(
                git_stdout(&repo, &["worktree", "list", "--porcelain"])
                    .contains("locked on a USB disk"),
                "{}",
                status_text(&d.app)
            );

            // Locked: the dialog says so, and git refuses.
            d.run_until("the lock in the list", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.worktrees.iter().any(|w| w.locked.is_some()))
            });
            ask(&mut d);
            assert!(
                d.has_text_starting_with(&format!("{} It is locked", Codicon::Lock.glyph())),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Remove Worktree");
            d.run_until("git's refusal", |app| app.local_jobs_pending == 0);
            assert!(
                is_failure_status(&status_text(&d.app)),
                "{}",
                status_text(&d.app)
            );
            assert!(side.exists(), "a locked worktree is not removed");

            d.app
                .handle_sidebar_action(&ctx, SidebarAction::UnlockWorktree(side_path.clone()));
            d.run_until("the unlock", |app| app.local_jobs_pending == 0);
            remove(&mut d);
            d.run_until("the worktree to go from the list", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.worktrees.len() == 1)
            });
            assert!(!side.exists());
        },
    );
}

/// A click on a branch of the sidebar gives it the arrow keys: each row reached is selected
/// as a click would, Enter checks the branch out, and Esc gives the keys back to the graph.
#[test]
fn e2e_the_sidebar_rows_are_reached_with_the_arrows_and_enter_checks_out() {
    run_isolated!(
        "e2e_the_sidebar_rows_are_reached_with_the_arrows_and_enter_checks_out",
        |area| {
            let repo = fixture_repo(area);
            let feature = commit_on_branch(&repo, "feature", "f.txt");
            let other = commit_on_branch(&repo, "other", "o.txt");
            let main = head_hash(&repo);
            let mut d = Driver::open(&repo);
            let selected = |d: &Driver| d.app.selected_hashes.iter().cloned().collect::<Vec<_>>();

            d.click_label("Local branch feature");
            d.settle();
            assert_eq!(selected(&d), std::slice::from_ref(&feature));
            assert!(d.app.sidebar_state.keys.active, "the sidebar has the keys");

            // feature, main, other: ↓ goes to main, ↓ to other, ↑ back to main.
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.settle();
            assert_eq!(
                selected(&d),
                std::slice::from_ref(&main),
                "↓ selects the next branch"
            );
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.settle();
            assert_eq!(selected(&d), std::slice::from_ref(&other));
            d.key(Key::ArrowUp, Modifiers::NONE);
            d.settle();
            assert_eq!(
                selected(&d),
                std::slice::from_ref(&main),
                "↑ selects the previous one"
            );
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.settle();

            // Enter checks out the branch with the cursor, as a double-click does.
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the checkout of other", current_branch_is("other"));

            // Esc gives the keys back: ↓ moves the graph's selection, not the sidebar's.
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(!d.app.sidebar_state.keys.active);
        },
    );
}

/// The upstream of `branch` in the loaded state, as the sidebar shows it.
fn upstream_in_app(app: &CtrlGitApp, branch: &str) -> Option<String> {
    app.repo_state
        .as_ref()?
        .branches
        .iter()
        .find(|b| b.name == branch)?
        .upstream
        .as_ref()
        .map(|u| u.name.clone())
}

/// *Set Upstream...* in a branch's menu, and the palette for the branch checked out, track a
/// remote branch without pushing anything; *Unset Upstream* stops it.
#[test]
fn e2e_the_upstream_of_a_branch_is_set_and_unset_without_a_push() {
    run_isolated!(
        "e2e_the_upstream_of_a_branch_is_set_and_unset_without_a_push",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            // 'topic' is on the remote, but was pushed without -u: it tracks nothing.
            git(&me, &["checkout", "-q", "-b", "topic"]);
            fs::write(me.join("t.txt"), "topic\n").expect("write t.txt");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "topic work"]);
            git(&me, &["push", "-q", "origin", "topic"]);
            git(&me, &["checkout", "-q", "main"]);
            let on_origin = git_stdout(&origin, &["for-each-ref"]);
            // Driver::open waits for a change to show.
            fs::write(me.join("scratch.txt"), "a change\n").expect("write scratch.txt");
            let mut d = Driver::open(&me);
            d.run_until("the remote branches", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.remote_branches.iter().any(|b| b.name == "origin/topic"))
            });

            // The sidebar's row: the same menu as the graph's label.
            d.context_click_label("Local branch topic");
            assert!(
                !d.has(crate::branch_menu::UNSET_UPSTREAM),
                "nothing to unset: {:?}",
                d.visible_labels()
            );
            d.click_label(crate::branch_menu::SET_UPSTREAM);
            assert_eq!(d.app.command_palette.pick_kind, Some(PickKind::SetUpstream));
            assert!(d.has("Upstream of 'topic' (nothing is pushed)"));
            let offered: Vec<&str> = d
                .app
                .command_palette
                .pick_items
                .iter()
                .map(|item| item.value.as_str())
                .collect();
            assert_eq!(
                offered,
                ["origin/topic", "origin/main"],
                "its own name first"
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("'topic' to track 'origin/topic'", |app| {
                upstream_in_app(app, "topic").as_deref() == Some("origin/topic")
            });
            assert_eq!(
                git_stdout(&me, &["rev-parse", "--abbrev-ref", "topic@{upstream}"]).trim(),
                "origin/topic"
            );

            d.context_click_label("Local branch topic");
            d.click_label(crate::branch_menu::UNSET_UPSTREAM);
            d.run_until("'topic' to track nothing", |app| {
                upstream_in_app(app, "topic").is_none()
            });
            assert!(!git_output_ok(
                &me,
                &["config", "--get", "branch.topic.merge"]
            ));

            // The palette works on the branch checked out.
            let context = d.app.palette_context();
            assert_eq!(PaletteCommand::UnsetUpstream.unavailable(&context), None);
            d.app.execute_palette_command(PaletteCommand::UnsetUpstream);
            d.run_until("'main' to track nothing", |app| {
                upstream_in_app(app, "main").is_none()
            });
            assert_eq!(
                PaletteCommand::UnsetUpstream.unavailable(&d.app.palette_context()),
                Some("The current branch has no upstream")
            );
            d.app.execute_palette_command(PaletteCommand::SetUpstream);
            d.settle();
            d.type_text("origin/main");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("'main' to track 'origin/main' again", |app| {
                upstream_in_app(app, "main").as_deref() == Some("origin/main")
            });
            assert_eq!(
                git_stdout(&origin, &["for-each-ref"]),
                on_origin,
                "nothing was pushed"
            );
        }
    );
}
/// *Clean Up Branches…* (the LOCAL section's menu, and the palette) lists the branches merged
/// into the one checked out and those whose remote branch is gone, ticked as git would delete
/// them with `-d`; Cancel deletes nothing, and the not merged go only with `-D` ticked.
#[test]
fn e2e_merged_and_gone_branches_are_cleaned_up_after_a_confirmation() {
    run_isolated!(
        "e2e_merged_and_gone_branches_are_cleaned_up_after_a_confirmation",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            git(&me, &["branch", "merged"]);
            git(&me, &["checkout", "-q", "-b", "squashed"]);
            fs::write(me.join("s.txt"), "squashed\n").expect("write s.txt");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "squashed work"]);
            git(&me, &["push", "-q", "-u", "origin", "squashed"]);
            git(&me, &["checkout", "-q", "main"]);
            git(&origin, &["branch", "-D", "squashed"]);
            git(&me, &["fetch", "-q", "--prune"]);
            fs::write(me.join("scratch.txt"), "a change\n").expect("write scratch.txt");
            let mut d = Driver::open(&me);

            d.context_click_label("LOCAL section");
            d.click_label(crate::sidebar::CLEAN_UP_BRANCHES);
            d.run_until("the clean-up dialog", |app| {
                matches!(app.prompt_modal, Some(PromptModal::CleanUpBranches(_)))
            });
            assert!(d.has("Delete 1 Branch"), "{:?}", d.visible_labels());
            assert!(d.has("merged"));
            assert!(d.has("squashed"));
            d.click_label("Cancel (Esc)");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(local_branches(&me), ["main", "merged", "squashed"]);

            assert_eq!(
                PaletteCommand::CleanUpBranches.unavailable(&d.app.palette_context()),
                None
            );
            d.app
                .execute_palette_command(PaletteCommand::CleanUpBranches);
            d.run_until("the clean-up dialog again", |app| {
                matches!(app.prompt_modal, Some(PromptModal::CleanUpBranches(_)))
            });
            d.click_label("Also delete the 1 not merged (git branch -D): their commits stay only in the reflog");
            d.click_label("Delete 2 Branches (1 with -D)");
            d.run_until("the branches to go", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branches.len() == 1)
            });
            assert_eq!(local_branches(&me), ["main"]);
        }
    );
}

/// *Preview Merge and Rebase Conflicts...* in a branch's menu says what a merge or a rebase
/// would leave in conflict, without touching the files, and its buttons run either.
#[test]
fn e2e_conflicts_are_previewed_before_a_merge_and_the_merge_runs_from_there() {
    run_isolated!(
        "e2e_conflicts_are_previewed_before_a_merge_and_the_merge_runs_from_there",
        |area| {
            let repo = merge_conflict_repo(area);
            git(&repo, &["merge", "--abort"]);
            let head = head_hash(&repo);
            let other = "incoming";
            fs::write(repo.join("scratch.txt"), "untracked\n").expect("write scratch.txt");
            let mut d = Driver::open(&repo);

            d.context_click_label(&format!("Local branch {other}"));
            d.click_label(crate::branch_menu::PREVIEW_CONFLICTS);
            d.run_until("the preview", |app| {
                matches!(app.prompt_modal, Some(PromptModal::ConflictPreview(_)))
            });
            assert!(d.has("1 file in conflict:"), "{:?}", d.visible_labels());
            // The rebase replayed commit by commit needs `merge-tree` onto a tree (git 2.45,
            // `MERGE_TREE_TREES_GIT`); an older git says why it shows the merge alone.
            let replays =
                ctrlgit_core::ops::git_version(&d.app.repo_root).is_none_or(|(major, minor, _)| {
                    (major, minor) >= ctrlgit_core::ops::MERGE_TREE_TREES_GIT
                });
            let rebase_said = if replays {
                "Stops at commit 1 of 1"
            } else {
                "1 commit(s) to replay. This Git is older than"
            };
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.starts_with(rebase_said)),
                "the rebase too, {rebase_said:?}: {:?}",
                d.visible_labels()
            );
            assert_eq!(head_hash(&repo), head, "nothing ran");
            assert!(!has_unmerged_files(&repo));

            d.click_label(&format!("Merge '{other}'"));
            d.run_until("the merge to stop on its conflict", in_merge_with_conflicts);
        }
    );
}

/// *Range-Diff* (`git range-diff`) of a branch with its version before its last rewrite: from
/// the branch's menu and from the palette (the branch checked out).
#[test]
fn e2e_range_diff_compares_a_rewritten_branch_with_its_previous_version() {
    run_isolated!(
        "e2e_range_diff_compares_a_rewritten_branch_with_its_previous_version",
        |area| {
            let repo = fixture_repo(area);
            // `topic`: a commit, then the same commit with another message (topic@{1} is the
            // first one).
            git(&repo, &["branch", "topic"]);
            git(&repo, &["checkout", "-q", "topic"]);
            fs::write(repo.join("t.txt"), "topic\n").expect("write t.txt");
            git(&repo, &["add", "t.txt"]);
            git(&repo, &["commit", "-qm", "topic work"]);
            git(
                &repo,
                &["commit", "-q", "--amend", "-m", "topic work, reworded"],
            );
            git(&repo, &["checkout", "-q", "main"]);
            let changed = |app: &CtrlGitApp| {
                app.range_diff.as_ref().is_some_and(|r| {
                    matches!(&r.window.pairs, Some(Ok(pairs))
                        if pairs.len() == 1 && pairs[0].kind == ctrlgit_core::ops::RangeDiffKind::Changed)
                })
            };
            let mut d = Driver::open(&repo);

            d.context_click_label("Local branch topic");
            d.click_label("\u{E0A0} Range-Diff with Previous Version…");
            d.run_until("the two versions compared", changed);
            let window = &d.app.range_diff.as_ref().unwrap().window;
            assert_eq!(
                (window.old.as_str(), window.new.as_str()),
                ("topic@{1}", "topic")
            );
            assert_eq!(window.base, "main", "since the main line");
            d.settle();
            assert!(
                d.has("0 the same, 1 changed, 0 only in the old version, 0 only in the new one"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.range_diff.is_none());

            // The palette, on the branch checked out: main's previous version is its first
            // commit, and with no other main line the two are compared from where they part.
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            d.type_text("range-diff current branch");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("main compared with main@{1}", |app| {
                app.range_diff.as_ref().is_some_and(|r| {
                    r.window.old == "main@{1}"
                        && r.window.base.is_empty()
                        && matches!(&r.window.pairs, Some(Ok(pairs))
                            if pairs.len() == 1 && pairs[0].kind == ctrlgit_core::ops::RangeDiffKind::Added)
                })
            });
        }
    );
}

/// *Range-Diff* of a branch beside a tag of its name, since a main line whose remote branch has
/// a local branch of its name beside it (`origin/main`): git takes the tag for the branch and
/// the local branch for the base, and compared other commits.
#[test]
#[allow(non_snake_case)]
fn compare_range_diff__the_branch_and_its_base_are_the_ones_meant_beside_names_of_the_other_kind() {
    run_isolated!(
        "compare_range_diff__the_branch_and_its_base_are_the_ones_meant_beside_names_of_the_other_kind",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "-b", "topic"]);
            fs::write(repo.join("t.txt"), "topic\n").expect("write t.txt");
            git(&repo, &["add", "t.txt"]);
            git(&repo, &["commit", "-qm", "topic work"]);
            git(
                &repo,
                &["commit", "-q", "--amend", "-m", "topic work, reworded"],
            );
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["tag", "topic", "main~1"]);
            // main is behind origin/main (a commit with main's tree), and a local branch
            // `origin/main` stands a commit before main.
            let ahead = git_stdout(
                &repo,
                &[
                    "commit-tree",
                    "HEAD^{tree}",
                    "-p",
                    "HEAD",
                    "-m",
                    "on the remote",
                ],
            );
            git(
                &repo,
                &["remote", "add", "origin", "https://example.invalid/r.git"],
            );
            git(
                &repo,
                &["update-ref", "refs/remotes/origin/main", ahead.trim()],
            );
            git(&repo, &["config", "branch.main.remote", "origin"]);
            git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
            git(&repo, &["branch", "origin/main", "main~1"]);
            let mut d = Driver::open(&repo);
            assert_eq!(d.app.range_diff_base("topic"), "refs/remotes/origin/main");

            d.context_click_label("Local branch topic");
            d.click_label("\u{E0A0} Range-Diff with Previous Version…");
            d.run_until("the two versions of topic compared", |app| {
                app.range_diff.as_ref().is_some_and(|r| {
                    matches!(&r.window.pairs, Some(Ok(pairs))
                        if pairs.len() == 1 && pairs[0].kind == ctrlgit_core::ops::RangeDiffKind::Changed
                            && pairs[0].subject.starts_with("topic work"))
                })
            });
        }
    );
}

/// Review 2026-11-18, A7: a branch's menu opened in the sidebar, then the list changes under it
/// (another tool creates a branch that sorts above it, a refresh reads it): the menu still acts
/// on the branch it was opened on. It used to belong to the row's place in the list, and
/// *Check Out Branch* checked out the branch now there.
#[test]
fn e2e_a_branch_menu_acts_on_its_branch_when_the_list_changes_under_it() {
    run_isolated!(
        "e2e_a_branch_menu_acts_on_its_branch_when_the_list_changes_under_it",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "b-one"]);
            git(&repo, &["branch", "c-two"]);
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            d.context_click_label("Local branch c-two");
            assert!(
                d.has("\u{E182} Check Out Branch"),
                "{:?}",
                d.visible_labels()
            );

            git(&repo, &["branch", "a-new"]);
            d.app.refresh_state();
            d.run_until("a-new listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.branches.iter().any(|b| b.name == "a-new"))
            });
            d.settle_until_still();
            assert!(d.has("\u{E182} Check Out Branch"), "the menu stays open");
            d.click_label("\u{E182} Check Out Branch");
            d.run_until("a checkout", |app| {
                app.repo_state
                    .as_ref()
                    .and_then(|r| r.branch.as_deref())
                    .is_some_and(|b| b != "main")
                    || app.prompt_modal.is_some()
            });
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
                "c-two",
                "the menu opened on c-two checked out another branch"
            );
        }
    );
}

/// A checkout git could not finish because a file is in use (review 2026-11-20, W1): git exits
/// 0 with HEAD on the branch and the file as it was. The status says so, as a failure that names
/// the file, never "Checked out". The file in use is a read-only folder on Linux and macOS (not
/// for root, which the test then skips) and on Windows the file opened with read sharing only,
/// as Excel or Visual Studio open it.
#[test]
fn e2e_a_checkout_with_a_file_in_use_says_so_and_does_not_report_success() {
    run_isolated!(
        "e2e_a_checkout_with_a_file_in_use_says_so_and_does_not_report_success",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-qb", "other"]);
            fs::write(repo.join("dir/c.txt"), "cee on other\n").expect("change dir/c.txt");
            git(&repo, &["commit", "-qam", "other"]);
            git(&repo, &["checkout", "-q", "main"]);
            // A change for the Changes tab, which the checkout carries along.
            fs::write(repo.join("note.txt"), "note\n").expect("write note.txt");

            #[cfg(windows)]
            let _in_use = {
                use std::os::windows::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1) // FILE_SHARE_READ: no deleting or replacing it
                    .open(repo.join("dir/c.txt"))
                    .expect("open dir/c.txt without sharing its deletion")
            };
            #[cfg(not(windows))]
            struct ReadOnly(std::path::PathBuf);
            #[cfg(not(windows))]
            impl Drop for ReadOnly {
                fn drop(&mut self) {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
                }
            }
            #[cfg(not(windows))]
            let _in_use = {
                use std::os::unix::fs::PermissionsExt;
                let folder = repo.join("dir");
                fs::set_permissions(&folder, fs::Permissions::from_mode(0o555))
                    .expect("make dir read-only");
                let in_use = ReadOnly(folder.clone());
                if fs::write(folder.join(".probe"), "").is_ok() {
                    eprintln!("skipped: a read-only folder does not stop this user (root)");
                    let _ = fs::remove_file(folder.join(".probe"));
                    return;
                }
                in_use
            };

            let mut d = Driver::open(&repo);
            d.context_click_label("Local branch other");
            d.click_label("\u{E182} Check Out Branch");
            d.run_until(
                "the checkout to finish and the repository to be read",
                |app| {
                    app.local_jobs_pending == 0
                        && !app.is_refreshing
                        && app.repo_state.as_ref().and_then(|r| r.branch.as_deref())
                            == Some("other")
                },
            );

            let status = d
                .app
                .status_message
                .as_ref()
                .map(|(m, _)| m.clone())
                .unwrap_or_default();
            assert_eq!(
                status,
                "Switched to 'other', but 'dir/c.txt' could not be updated: another program may have it open. Close it, then use Discard on that file to bring the branch's version."
            );
            assert!(is_failure_status(&status), "shown as a failure: {status}");
            assert!(!status.contains("Checked out"), "{status}");
            // The list shows what git left: the file with main's content, a change to discard.
            assert_eq!(fs::read_to_string(repo.join("dir/c.txt")).unwrap(), "cee\n");
            assert!(
                d.app.repo_state.as_ref().is_some_and(|r| r
                    .working
                    .unstaged
                    .iter()
                    .any(|f| f.path == "dir/c.txt")),
                "dir/c.txt listed as changed"
            );
        }
    );
}

/// After a checkout git did only in part (a file in use, review 2026-11-20, W1), HEAD is on the
/// branch: *Update submodules after checkout* still brings the submodules to the commits the
/// branch records, and the status keeps the checkout's message whole, still a failure.
#[test]
fn e2e_the_submodules_follow_a_checkout_with_a_file_in_use_and_its_message_stays() {
    run_isolated!(
        "e2e_the_submodules_follow_a_checkout_with_a_file_in_use_and_its_message_stays",
        |area| {
            let source = area.join("library");
            fs::create_dir_all(&source).expect("create submodule source");
            git(&source, &["init", "-q", "-b", "main"]);
            for message in ["one", "two"] {
                git(
                    &source,
                    &[
                        "-c",
                        "user.name=E2E",
                        "-c",
                        "user.email=e2e@example.invalid",
                        "commit",
                        "-q",
                        "--allow-empty",
                        "-m",
                        message,
                    ],
                );
            }
            let one = git_stdout(&source, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let two = git_stdout(&source, &["rev-parse", "HEAD"])
                .trim()
                .to_string();

            // `main` records the library at "one"; `other` at "two", with dir/c.txt changed.
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(
                &repo,
                &[
                    "-c",
                    "protocol.file.allow=always",
                    "submodule",
                    "add",
                    "-q",
                    source.to_str().unwrap(),
                    "lib",
                ],
            );
            let lib = repo.join("lib");
            git(&lib, &["checkout", "-q", &one]);
            git(&repo, &["add", "lib"]);
            git(&repo, &["commit", "-qm", "the library"]);
            git(&repo, &["checkout", "-qb", "other"]);
            git(&lib, &["checkout", "-q", &two]);
            fs::write(repo.join("dir/c.txt"), "cee on other\n").expect("change dir/c.txt");
            git(&repo, &["add", "lib", "dir/c.txt"]);
            git(&repo, &["commit", "-qm", "other"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&lib, &["checkout", "-q", &one]);
            assert_eq!(git_stdout(&repo, &["status", "--porcelain"]), "");
            // A change for the Changes tab, which the checkout carries along.
            fs::write(repo.join("note.txt"), "note\n").expect("write note.txt");

            #[cfg(windows)]
            let _in_use = {
                use std::os::windows::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1) // FILE_SHARE_READ: no deleting or replacing it
                    .open(repo.join("dir/c.txt"))
                    .expect("open dir/c.txt without sharing its deletion")
            };
            #[cfg(not(windows))]
            struct ReadOnly(std::path::PathBuf);
            #[cfg(not(windows))]
            impl Drop for ReadOnly {
                fn drop(&mut self) {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
                }
            }
            #[cfg(not(windows))]
            let _in_use = {
                use std::os::unix::fs::PermissionsExt;
                let folder = repo.join("dir");
                fs::set_permissions(&folder, fs::Permissions::from_mode(0o555))
                    .expect("make dir read-only");
                let in_use = ReadOnly(folder.clone());
                if fs::write(folder.join(".probe"), "").is_ok() {
                    eprintln!("skipped: a read-only folder does not stop this user (root)");
                    let _ = fs::remove_file(folder.join(".probe"));
                    return;
                }
                in_use
            };

            let mut d = Driver::open_with(&repo, |app| {
                app.config.submodules_update_after_checkout = true;
            });
            d.context_click_label("Local branch other");
            d.click_label("\u{E182} Check Out Branch");
            d.run_until("the checkout and the submodule update to finish", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("other")
                    && app
                        .status_message
                        .as_ref()
                        .is_some_and(|(m, _)| m.contains("submodules"))
            });

            let status = d
                .app
                .status_message
                .as_ref()
                .map(|(m, _)| m.clone())
                .unwrap_or_default();
            assert_eq!(
                status,
                "Switched to 'other', but 'dir/c.txt' could not be updated: another program may have it open. Close it, then use Discard on that file to bring the branch's version. The submodules were updated."
            );
            assert!(is_failure_status(&status), "still a failure: {status}");
            assert_eq!(
                git_stdout(&lib, &["rev-parse", "HEAD"]).trim(),
                two,
                "the library is at the commit 'other' records"
            );
            assert_eq!(fs::read_to_string(repo.join("dir/c.txt")).unwrap(), "cee\n");
        }
    );
}

/// The menu of a branch with a long name at the narrowest window (800×600) and the largest font:
/// its entries that name the branch are cut with "…" inside the window instead of running past
/// its edge, and the menu, taller than the window, scrolls to *Delete Branch* (review
/// 2026-11-25, B22).
#[test]
fn e2e_the_menu_of_a_long_named_branch_fits_the_narrowest_window() {
    run_isolated!(
        "e2e_the_menu_of_a_long_named_branch_fits_the_narrowest_window",
        |area| {
            let repo = fixture_repo(area);
            let long = "feature/PLATFORM-98765-replace-the-legacy-authentication-flow-with-oauth2-device-code-and-refresh-tokens";
            git(&repo, &["branch", long]);
            let mut d = Driver::open(&repo);
            let largest = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            d.app.config.ui_font_size = largest;
            crate::theme::set_ui_font_size(&d.ctx, largest);
            d.viewport = vec2(800.0, 600.0) / ctrlgit_core::config::UI_ZOOM_BASE;
            d.settle_until_still();
            let screen = d.ctx.content_rect();
            let before = d.texts.clone();
            d.context_click_label(&format!("Local branch {long}"));
            d.settle_until_still();

            // The entries naming the branch, drawn by the menu.
            let named: Vec<&TextHit> = d
                .texts
                .iter()
                .filter(|t| t.text.contains("PLATFORM") && t.text != long)
                .filter(|t| {
                    !before
                        .iter()
                        .any(|b| b.text == t.text && (b.rect.min - t.rect.min).length() < 1.0)
                })
                .collect();
            assert!(!named.is_empty(), "no menu: {:?}", d.visible_labels());
            let mut problems: Vec<String> = named
                .iter()
                .filter(|t| !screen.expand(0.5).contains_rect(t.rect.intersect(t.clip)))
                .map(|t| format!("`{}` drawn past the window at {:?}", t.text, t.rect))
                .collect();
            problems.extend(
                named
                    .iter()
                    .filter(|t| t.rect.right() > t.clip.right() + 0.5)
                    .map(|t| format!("`{}` cut without \"…\" at {:?}", t.text, t.clip.x_range())),
            );
            // Shortened: fewer characters drawn than the entry has (the rest is the "…").
            let shortened = |t: &TextHit| t.rows.len() == 1 && t.rows[0] < t.text.chars().count();
            if !named.iter().any(|t| shortened(t)) {
                problems.push(format!(
                    "no entry shortened with \"…\": {:?}",
                    named.iter().map(|t| &t.text).collect::<Vec<_>>()
                ));
            }

            // Delete Branch, the last entries, reached with the wheel.
            let delete = "\u{E4A6} Delete Branch...";
            let mut reached = false;
            // Over the menu's first entry: the menu stays where it is while its body scrolls.
            let over = d
                .widget_matches("\u{E182} Check Out Branch")
                .first()
                .map(|w| w.center)
                .unwrap_or_else(|| panic!("no Check Out entry: {:?}", d.visible_labels()));
            for _ in 0..40 {
                if let Some(w) = d.widget_matches(delete).first()
                    && screen.contains_rect(w.rect)
                {
                    reached = true;
                    break;
                }
                d.step(vec![Event::PointerMoved(over)]);
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -80.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                d.settle_until_still();
            }
            if !reached {
                problems.push(format!(
                    "`Delete Branch` not reachable: {:?}",
                    d.widget_matches(delete).first().map(|w| w.rect)
                ));
            }
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// One branch deleted from the sidebar or from the graph's commit menu is asked first, as
/// several are, red in both; with *Delete branch* off in Confirmations it goes at once
/// (interface review 0.33, X2).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn branch_delete__e2e_one_branch_is_asked_first_from_the_sidebar_and_the_graph() {
    run_isolated!(
        "branch_delete__e2e_one_branch_is_asked_first_from_the_sidebar_and_the_graph",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "old", "HEAD~1"]);
            git(&repo, &["branch", "older", "HEAD~1"]);
            let mut d = Driver::open(&repo);
            let asked = |app: &CtrlGitApp, name: &str| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::DestructiveConfirm {
                        action: crate::app::prompt_modal::DestructiveAction::DeleteBranch { name: n },
                        ..
                    }) if n == name
                )
            };

            // The sidebar: asked, and Cancel keeps it.
            d.context_click_label("Local branch old");
            d.click_label("\u{E4A6} Delete Branch...");
            assert!(asked(&d.app, "old"), "{:?}", d.app.prompt_modal);
            assert!(d.has(
                "Delete branch 'old'? Git deletes it only when its commits are merged; if they \
                 are not, you are asked again before Force Delete."
            ));
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(git_stdout(&repo, &["branch", "--list", "old"]).contains("old"));

            // The graph's commit menu: asked the same way.
            d.context_click_label("base");
            d.click_label("\u{E278} Branches on This Commit");
            d.click_label("\u{E4A6} Delete Branch 'old'…");
            assert!(asked(&d.app, "old"), "{:?}", d.app.prompt_modal);
            d.click_label("Delete branch");
            d.run_until("old deleted", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branches.iter().all(|b| b.name != "old"))
            });

            // Turned off: at once.
            d.app.config.confirm_delete_branch = false;
            d.context_click_label("Local branch older");
            d.click_label("\u{E4A6} Delete Branch...");
            assert!(d.app.prompt_modal.is_none(), "not asked when turned off");
            d.run_until("older deleted", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branches.iter().all(|b| b.name != "older"))
            });
        },
    );
}

/// At 700 px the bar of what the graph hides keeps its sentence left of *Show All*, cut with
/// "…" and whole on hover, with one eye (interface review 0.33, F2: the text ran under the
/// button, and an eye in the text made two).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_hide_ref__e2e_the_hidden_bar_fits_700_px_with_one_eye() {
    run_isolated!(
        "graph_hide_ref__e2e_the_hidden_bar_fits_700_px_with_one_eye",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "feature-xyz"]);
            let mut d = Driver::open(&repo);
            d.viewport = vec2(700.0, 800.0);
            let ctx = d.ctx.clone();
            d.app
                .handle_branch_action(&ctx, BranchAction::ToggleMute("feature-xyz".to_string()));
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleHideTags);
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleHideStashes);
            d.run_until("all hidden", |app| {
                !app.is_refreshing && app.hide_tags && app.hide_stashes
            });
            d.settle_until_still();
            let button = d
                .widget_matches(crate::app::SHOW_ALL_HIDDEN)
                .first()
                .map(|w| w.rect)
                .unwrap_or_else(|| panic!("Show All: {:?}", d.visible_labels()));
            let sentence = d
                .texts
                .iter()
                .find(|hit| hit.text.starts_with("Elements hidden in graph"))
                .unwrap_or_else(|| panic!("the sentence: {:?}", d.visible_labels()));
            assert!(
                sentence.rect.right() <= button.left(),
                "the sentence {:?} stops before the button {:?}",
                sentence.rect,
                button
            );
            assert!(
                !d.texts.iter().any(|hit| hit.text.contains('\u{E220}')),
                "one eye, painted"
            );
        }
    );
}

/// The menu of a commit starts with what is done every day; renaming and deleting the branches
/// and tags on it are last, in their submenus, never at the top (interface review 0.33, X3).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_commit_menu__deletions_are_last_in_submenus_of_their_own() {
    run_isolated!(
        "graph_commit_menu__deletions_are_last_in_submenus_of_their_own",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "side", "side.txt");
            git(&repo, &["branch", "extra", "side"]);
            git(&repo, &["tag", "v-side", "side"]);
            let mut d = Driver::open(&repo);
            d.context_click_label("side work");
            d.settle();
            let y = |d: &Driver, label: &str| {
                d.widget_matches(label)
                    .first()
                    .map(|w| w.center.y)
                    .unwrap_or_else(|| panic!("no {label}: {:?}", d.visible_labels()))
            };
            let check_out = y(&d, &format!("\u{E182} {}", crate::labels::CHECK_OUT_COMMIT));
            let branches = y(&d, "\u{E278} Branches on This Commit");
            let tags = y(&d, "\u{E478} Tags on This Commit");
            assert!(
                check_out < branches && branches < tags,
                "{check_out} {branches} {tags}"
            );
            // Nothing that deletes is on the menu itself.
            let deletions: Vec<String> = d
                .widgets
                .iter()
                .filter(|w| w.label.contains("Delete") || w.label.contains("Drop"))
                .map(|w| w.label.clone())
                .collect();
            assert!(deletions.is_empty(), "{deletions:?}");
            d.click_label("\u{E278} Branches on This Commit");
            assert!(
                d.has("\u{E4A6} Delete Branch 'extra'…"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// The menu of a commit has only what acts on it (interface review 0.33, B6): no list of the
/// stashes (it is on the row of the uncommitted changes), and with HEAD detached the reset is
/// off and says why, since no branch would move.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_commit_menu__has_only_what_acts_on_the_commit() {
    run_isolated!(
        "graph_commit_menu__has_only_what_acts_on_the_commit",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "--detach", "HEAD"]);
            fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
            let mut d = Driver::open(&repo);
            d.context_click_label("base");
            d.settle();
            // The stashes go on the changes' row: none in a commit's menu, whatever its name.
            assert!(
                !d.visible_labels().iter().any(|l| l.contains("Stashes")),
                "{:?}",
                d.visible_labels()
            );
            let reset = format!("\u{E038} {}", crate::labels::reset_to_here("HEAD"));
            assert_eq!(d.enabled(&reset), Some(false), "{:?}", d.visible_labels());
            drop(d);

            // Stopped in a rebase, HEAD is detached and a reset is how a commit is split.
            fs::remove_file(repo.join("scratch.txt")).expect("remove scratch.txt");
            git(&repo, &["checkout", "-q", "main"]);
            let stopped = std::process::Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["rebase", "-q", "--exec", "false", "HEAD~1"])
                .output()
                .expect("run git rebase");
            assert!(!stopped.status.success(), "the exec stops the rebase");
            // A change for the driver to wait on, as for the first window.
            fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
            let mut d = Driver::open(&repo);
            d.run_until("the rebase to be read", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.is_some())
            });
            d.context_click_label("base");
            d.settle();
            assert_eq!(d.enabled(&reset), Some(true), "{:?}", d.visible_labels());
        }
    );
}

/// The targeted review of 0.33, decision D4: a stash's row has no fast-forward, merge, rebase or
/// reset of the branch to the stash's commit (a merge commit whose parent is the index), whose
/// menu the graph would otherwise offer as for any commit ahead of the branch. Nor a cherry-pick
/// or a revert of it (0.34 plan, phase 8): *Apply Stash* is the way. A commit's row still has
/// them, and with a stash among the commits selected both say why they are off.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_commit_menu__a_stash_row_offers_nothing_that_takes_its_commit_for_one_of_the_history() {
    run_isolated!(
        "graph_commit_menu__a_stash_row_offers_nothing_that_takes_its_commit_for_one_of_the_history",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "parked work"]);
            git(&repo, &["checkout", "-q", "-b", "older", "HEAD~1"]);
            fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
            let mut d = Driver::open(&repo);
            d.run_until("the stash in the graph", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.stashes.is_empty())
            });
            d.settle();
            let offered = |d: &Driver| -> Vec<String> {
                d.visible_labels()
                    .into_iter()
                    .filter(|l| {
                        l.contains("Fast-forward 'older'")
                            || l.contains("Merge into 'older'")
                            || l.contains("Rebase 'older' onto this")
                            || l.contains(&crate::labels::reset_to_here("older"))
                            || l.contains("Cherry-Pick 1 commit(s)")
                            || l.contains("Revert 1 commit(s)")
                    })
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect()
            };
            d.context_click_label("parked work");
            d.settle();
            assert!(d.has("Stash: stash@{0}"), "{:?}", d.visible_labels());
            assert_eq!(
                offered(&d),
                Vec::<String>::new(),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // `second`, a commit ahead of `older`: all six.
            d.context_click_label("second");
            d.settle();
            assert_eq!(offered(&d).len(), 6, "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // Both selected.
            d.click_label("second");
            d.settle();
            let stash = text_rect(&d, "parked work").center();
            d.ctrl_click(stash);
            d.settle();
            d.context_click_label("second");
            d.settle();
            assert!(d.has("2 commits selected"), "{:?}", d.visible_labels());
            let at = text_rect(&d, "\u{E830} Cherry-Pick 2 commit(s)...").center();
            hover(&mut d, at);
            for _ in 0..45 {
                d.step(Vec::new());
            }
            assert!(
                d.has("A stash is selected: apply it from STASHES"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// A stash among the commits selected: *Copy 2 Commit Hashes* copies its id with the commit's,
/// newest first, as the menu of its own row copies it; only Cherry-Pick and Revert are off
/// (review of the 0.34, minor 14).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_commit_menu__copy_hashes_with_a_stash_selected_copies_its_id_too() {
    run_isolated!(
        "graph_commit_menu__copy_hashes_with_a_stash_selected_copies_its_id_too",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "parked work"]);
            fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
            let rev = |name: &str| git_stdout(&repo, &["rev-parse", name]).trim().to_string();
            let mut d = Driver::open(&repo);
            d.run_until("the stash in the graph", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.stashes.is_empty())
            });
            d.settle();
            d.click_label("second");
            d.settle();
            let stash = text_rect(&d, "parked work").center();
            d.ctrl_click(stash);
            d.settle();
            d.context_click_label("second");
            d.settle();
            let copy = "\u{E1CA} Copy 2 Commit Hashes";
            assert_eq!(d.enabled(copy), Some(true), "{:?}", d.visible_labels());
            assert_eq!(
                d.enabled("\u{E830} Cherry-Pick 2 commit(s)..."),
                Some(false)
            );
            d.click_label(copy);
            d.settle();
            assert_eq!(
                d.copied.as_deref(),
                Some(format!("{}\n{}", rev("stash@{0}"), rev("HEAD")).as_str())
            );
        }
    );
}

/// The targeted review of 0.33, minor 22: a branch's menu names the branch to hide, show or solo
/// in the graph (*Hide Branch 'topic' in Graph*, as tags and stashes are named), in Title Case;
/// a remote branch's menu too.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_hide_ref__a_branchs_menu_names_it_to_hide_show_or_solo() {
    run_isolated!(
        "graph_hide_ref__a_branchs_menu_names_it_to_hide_show_or_solo",
        |area| {
            let (_origin, repo) = origin_and_clone(area, "me");
            git(&repo, &["branch", "topic"]);
            fs::write(repo.join("scratch.txt"), "scratch\n").expect("write scratch.txt");
            let mut d = Driver::open(&repo);
            d.settle();
            d.context_click_label("Local branch topic");
            assert!(
                d.has("\u{E220} Hide Branch 'topic' in Graph"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has("\u{E47C} Solo Branch 'topic' in Graph"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("\u{E47C} Solo this Branch in Graph"));
            d.click_label("\u{E220} Hide Branch 'topic' in Graph");
            d.run_until("topic hidden", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| crate::branch_menu::is_muted(r, "topic"))
                    && !app.is_refreshing
            });
            d.settle();
            d.context_click_label("Local branch topic");
            assert!(
                d.has("\u{E220} Show Branch 'topic' in Graph"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            d.context_click_label("Remote branch origin/main");
            assert!(
                d.has("\u{E220} Hide Branch 'origin/main' in Graph"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("\u{E47C} Solo Branch 'origin/main' in Graph"));
        }
    );
}

/// A repository stopped at the *Edit* of a rebase of `topic`, with nothing in conflict.
fn rebase_stopped_at_an_edit(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["checkout", "-q", "--", "."]);
    git(&repo, &["checkout", "-qb", "topic"]);
    for name in ["t1", "t2", "t3"] {
        fs::write(repo.join(name), name).unwrap();
        git(&repo, &["add", name]);
        git(&repo, &["commit", "-qm", name]);
    }
    let out = Command::new("git")
        .args(["rebase", "-q", "-i", "main"])
        .current_dir(&repo)
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak -e '2s/^pick/edit/'")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    fs::write(repo.join("wip.txt"), "mine\n").unwrap();
    repo
}

/// While a rebase is stopped nothing is checked out: a double click says why and asks nothing,
/// the menus and the dialogs have the entry off with the reason, and the branches stay.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn branch_checkout__e2e_off_with_the_reason_while_a_rebase_is_stopped() {
    run_isolated!(
        "branch_checkout__e2e_off_with_the_reason_while_a_rebase_is_stopped",
        |area| {
            let repo = rebase_stopped_at_an_edit(area);
            let refs = git_stdout(&repo, &["for-each-ref"]);
            let head = head_hash(&repo);
            let mut d = Driver::open_with(&repo, |app| app.config.show_sidebar = true);
            d.run_until("the rebase", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.operation.is_some())
            });
            d.settle();
            const WHY: &str = "A rebase is in progress: Continue or Abort it first, then check out";
            let row = d.target("Local branch main").expect("main's row");
            d.double_click(row);
            d.run_until("the refusal", |app| {
                jobs_and_their_refresh_done(app) && status_text(app).contains(WHY)
            });
            assert!(d.app.prompt_modal.is_none());

            d.context_click_label("Local branch main");
            d.settle();
            let entry = "\u{E182} Check Out Branch";
            assert_eq!(d.enabled(entry), Some(false), "{:?}", d.visible_labels());
            let at = d.target(entry).unwrap();
            hover_for_the_tooltip(&mut d, at);
            assert!(d.has(WHY), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            d.app.open_dialog(
                d.app.repo_root.clone(),
                PromptModal::CreateBranch {
                    at: "HEAD".into(),
                    name: "new".into(),
                },
            );
            d.settle();
            // A branch can be made all the same: to keep a commit, without going to it.
            assert!(
                d.has("A rebase is in progress: the branch is created, and not checked out."),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(git_stdout(&repo, &["for-each-ref"]), refs);
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            d.run_until("the branch", jobs_and_their_refresh_done);
            assert_eq!(status_text(&d.app), "Created 'new'");
            assert_eq!(git_stdout(&repo, &["rev-parse", "new"]).trim(), head);
            assert!(d.app.repo_state.as_ref().unwrap().operation.is_some());
            assert_eq!(head_hash(&repo), head);
        }
    );
}

/// What the window last read is not the last word: the rebase aborted in a terminal since, the
/// double click checks out. And during a bisect every entry is there.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn branch_checkout__e2e_on_again_when_the_operation_ended_and_during_a_bisect() {
    run_isolated!(
        "branch_checkout__e2e_on_again_when_the_operation_ended_and_during_a_bisect",
        |area| {
            let repo = rebase_stopped_at_an_edit(area);
            let mut d = Driver::open(&repo);
            assert!(d.app.repo_state.as_ref().unwrap().operation.is_some());
            git(&repo, &["rebase", "--abort"]);
            d.app.checkout_branch("main");
            d.run_until("the checkout", |app| {
                jobs_and_their_refresh_done(app) && current_branch_is("main")(app)
            });
            git(&repo, &["checkout", "-q", "topic"]);
            git(&repo, &["bisect", "start", "HEAD", "HEAD~3"]);
            d.app.refresh_state();
            d.run_until("the bisect", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.bisect.is_some())
            });
            d.settle();
            assert_eq!(
                crate::branch_menu::checkout_off(d.app.repo_state.as_ref().unwrap()),
                None
            );
            d.app.checkout_branch("main");
            d.run_until("the checkout during the bisect", |app| {
                jobs_and_their_refresh_done(app) && current_branch_is("main")(app)
            });
        }
    );
}
