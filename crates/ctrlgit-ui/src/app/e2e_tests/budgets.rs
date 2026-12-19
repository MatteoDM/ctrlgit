//! The budgets of the quality page that are times (QA15, QA16, QA18, QA19), held by counts: what
//! a frame draws, what the window's thread asks and how many git processes run do not grow with
//! the repository. The times themselves are checked by `bench_budgets`, in release on the
//! reference machines: never here, where they say how loaded the machine is.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;
use ctrlgit_core::git::exec::take_window_thread_work;

/// A repository with much of everything the window lists: 700 commits, 400 branches and 1 500
/// files changed, in 30 folders.
fn repo_with_much_of_everything(area: &Path) -> PathBuf {
    let repo = long_history_repo(area);
    let head = head_hash(&repo);
    let refs: String = (0..400)
        .map(|n| format!("create refs/heads/topic/{n:03} {head}\n"))
        .collect();
    fs::write(area.join("refs"), refs).expect("write the refs to create");
    let made = Command::new("git")
        .args(["update-ref", "--stdin"])
        .current_dir(&repo)
        .stdin(fs::File::open(area.join("refs")).unwrap())
        .status()
        .expect("create the branches");
    assert!(made.success());
    for n in 0..1_500 {
        let folder = repo.join(format!("many/{:02}", n % 30));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("f{n:04}.txt")), "x\n").unwrap();
    }
    repo
}

fn wheel(d: &mut Driver, over: Pos2, delta: f32) {
    d.step(vec![Event::PointerMoved(over)]);
    d.step(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, delta),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    }]);
}

/// The last frame drew what fits on the screen, and the window's thread asked nothing to get it.
#[track_caller]
fn within_the_budget(d: &Driver, what: &str) {
    // About 90 rows of at most 8 texts in the three panels of a 1 000-point window; the lists
    // drawn whole would be 1 500 rows and more.
    assert!(d.texts.len() < 900, "{what}: {} texts", d.texts.len());
    assert!(d.widgets.len() < 900, "{what}: {} widgets", d.widgets.len());
    let work = take_window_thread_work();
    assert!(
        work.git.is_empty() && work.disk_reads.is_empty(),
        "{what}: {work:?}"
    );
}

/// QA15 and QA18: a frame of the graph, of the sidebar's lists and of the changes, still and
/// scrolling, costs what is on screen.
#[test]
fn graph_show__e2e_a_frame_draws_what_is_on_screen_whatever_the_repository() {
    run_isolated!(
        "graph_show__e2e_a_frame_draws_what_is_on_screen_whatever_the_repository",
        |area| {
            let repo = repo_with_much_of_everything(area);
            let mut d = Driver::open(&repo);
            d.run_until("the changes", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.len() > 1_500 && r.branches.len() > 400)
            });
            d.settle();
            take_window_thread_work();
            for tree in [true, false] {
                d.app.config.files_tree_view = tree;
                open_working_changes(&mut d.app);
                d.settle();
                for (over, name) in [
                    (pos2(120.0, 500.0), "the sidebar"),
                    (pos2(700.0, 500.0), "the graph"),
                    (pos2(d.viewport.x - 120.0, 500.0), "the changes"),
                ] {
                    for _ in 0..5 {
                        d.step(Vec::new());
                    }
                    within_the_budget(&d, &format!("{name}, still (tree: {tree})"));
                    for delta in [-300.0, -3_000.0, -1.0e6, 1.0e6] {
                        wheel(&mut d, over, delta);
                        within_the_budget(&d, &format!("{name}, scrolled by {delta}"));
                        d.settle();
                    }
                    take_window_thread_work();
                }
            }
        }
    );
}

/// QA16: opening runs the same git processes on a repository with much of everything as on one
/// with two commits, none of them on the window's thread.
#[test]
fn repo_open__e2e_the_git_processes_do_not_grow_with_the_repository() {
    run_isolated!(
        "repo_open__e2e_the_git_processes_do_not_grow_with_the_repository",
        |area| {
            let opened = |repo: &Path| {
                let before = last_git_command_id();
                take_window_thread_work();
                let d = Driver::open(repo);
                assert!(d.app.repo_state.is_some());
                let work = take_window_thread_work();
                assert!(
                    work.git.is_empty() && work.disk_reads.is_empty(),
                    "{work:?}"
                );
                git_commands_since(repo, before).len()
            };
            fs::create_dir_all(area.join("small")).unwrap();
            let small = opened(&fixture_repo(&area.join("small")));
            fs::create_dir_all(area.join("large")).unwrap();
            let large = opened(
                &canonical_path(&repo_with_much_of_everything(&area.join("large"))).unwrap(),
            );
            assert!(
                large <= small.max(1) + 1,
                "{small} git processes for the small repository, {large} for the large one"
            );
        }
    );
}

/// A repository with `count` submodules, each a commit after the one recorded.
fn repo_with_submodules(area: &Path, count: usize) -> PathBuf {
    fs::create_dir_all(area).unwrap();
    let repo = canonical_path(&fixture_repo(area)).unwrap();
    let mut gitmodules = String::new();
    for i in 0..count {
        let path = format!("subs/s{i:02}");
        let sub = repo.join(&path);
        fs::create_dir_all(&sub).unwrap();
        git(&sub, &["init", "-q", "-b", "main"]);
        git(&sub, &["config", "user.name", "Test"]);
        git(&sub, &["config", "user.email", "test@example.invalid"]);
        git(&sub, &["commit", "-q", "--allow-empty", "-m", "recorded"]);
        let link = format!("160000,{},{path}", head_hash(&sub));
        git(&repo, &["update-index", "--add", "--cacheinfo", &link]);
        git(&sub, &["commit", "-q", "--allow-empty", "-m", "after"]);
        gitmodules.push_str(&format!(
            "[submodule \"{path}\"]\n\tpath = {path}\n\turl = ../{path}\n"
        ));
    }
    fs::write(repo.join(".gitmodules"), gitmodules).unwrap();
    git(&repo, &["add", ".gitmodules"]);
    git(&repo, &["commit", "-qm", "submodules"]);
    repo
}

/// QA66: opening, the check before *Trust This Repository?* included, runs as many git processes
/// with many submodules as with two: with 600 there were 1 804 (0.34 plan, phase 7).
#[test]
fn repo_open__e2e_the_git_processes_do_not_grow_with_the_submodules() {
    run_isolated!(
        "repo_open__e2e_the_git_processes_do_not_grow_with_the_submodules",
        |area| {
            let opened = |count: usize| {
                let repo = repo_with_submodules(&area.join(format!("with{count}")), count);
                let before = last_git_command_id();
                let ctx = egui::Context::default();
                let app = CtrlGitApp::started(&ctx, Some(repo.clone()), bench_config());
                let mut d = Driver::around(ctx, app);
                d.run_until("the graph", |app| {
                    app.repo_state.as_ref().is_some_and(|r| !r.rows.is_empty())
                });
                let submodules = &d.app.repo_state.as_ref().unwrap().submodules;
                assert_eq!(submodules.len(), count);
                assert!(submodules.iter().all(|s| s.ahead == Some(1)));
                ctrlgit_core::get_git_command_log()
                    .into_iter()
                    .filter(|entry| {
                        entry.id > before && Path::new(&entry.repo_path).starts_with(&repo)
                    })
                    .map(|entry| entry.command)
                    .collect::<Vec<_>>()
            };
            let (few, many) = (opened(2), opened(12));
            assert_eq!(few.len(), many.len(), "{few:#?}\n{many:#?}");
        }
    );
}

/// QA19: a click on a file's diff, on stage and on a file's discard asks nothing on the window's
/// thread; its git processes are the action's, however many files are changed.
#[test]
fn stage_files__e2e_a_click_on_diff_stage_or_discard_leaves_the_window_thread_alone() {
    run_isolated!(
        "stage_files__e2e_a_click_on_diff_stage_or_discard_leaves_the_window_thread_alone",
        |area| {
            let repo = repo_with_much_of_everything(area);
            let mut d = Driver::open(&repo);
            open_working_changes(&mut d.app);
            d.app.config.files_tree_view = false;
            d.settle_until_still();
            crate::tool_probe::settle();
            take_window_thread_work();

            let before = last_git_command_id();
            d.click_label("dir/b.txt");
            d.run_until("its diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| diff.contains("+bee changed"))
            });
            within_the_budget(&d, "a diff");
            assert_eq!(git_commands_since(&repo, before), Vec::<String>::new());

            let idle = |app: &CtrlGitApp| app.local_jobs_pending == 0 && !app.is_refreshing;
            let before = last_git_command_id();
            d.click_label("Stage many/00/f0000.txt");
            d.run_until("the file staged", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.staged.len() == 1)
            });
            within_the_budget(&d, "a stage");
            let ran = git_commands_since(&repo, before);
            assert!(ran.len() <= 2, "{ran:?}");

            let before = last_git_command_id();
            d.click_label("Discard changes… dir/b.txt");
            d.settle();
            d.click_label("Discard changes");
            d.run_until("the file discarded", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| !r.working.unstaged.iter().any(|f| f.path == "dir/b.txt"))
            });
            within_the_budget(&d, "a discard");
            let ran = git_commands_since(&repo, before);
            assert!(ran.len() <= 12, "{ran:?}");
        }
    );
}
