use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::types::{BlameLine, FileBlameResult, FileChange, RepoState, Submodule};
use ctrlgit_ui::console::{ConsoleDrawerState, render_console_drawer};
use ctrlgit_ui::graph::canvas::{
    GraphCanvasState, paint_dashed_bezier, paint_dashed_rect, paint_dashed_vertical_line,
    render_graph_canvas,
};
use ctrlgit_ui::graph::lanes::{GraphLayout, compute_graph_lanes, max_lane_count};
use ctrlgit_ui::icons::{
    Codicon, codicon_button, codicon_icon_button, codicon_icon_toggle_button, paint_codicon,
    ui_codicon,
};
use ctrlgit_ui::inspector::blame_view::{
    BlameHeat, TextOptions, TextRequests, render_clean_code, render_file_editor_view,
    render_interactive_blame,
};
use ctrlgit_ui::inspector::code_view::CodeViewState;
use ctrlgit_ui::inspector::conflict_merge::{ConflictEditorState, render_conflict_merge};
use ctrlgit_ui::inspector::diff_view::{
    DiffMode, DiffSelectionState, DiffViewOptions, SharedScrollX, diff_content_heights, parse_diff,
    render_diff_content, render_diff_viewer,
};
use ctrlgit_ui::inspector::file_tree::{
    FolderFold, TreeNode, render_repo_tree_node, render_tree_node, render_working_tree_node,
};
use ctrlgit_ui::inspector::{InspectorState, MultiCommitDetail, render_inspector};
use ctrlgit_ui::modals::clone_repo::CloneRepoModal;
use ctrlgit_ui::modals::preferences::{PreferencesModalState, render_preferences_modal};
use ctrlgit_ui::rebase_editor::{RebaseEditorKind, RebaseEditorState, render_rebase_editor};
use ctrlgit_ui::settings::{
    SettingsCategory, SettingsState, render_settings_content, render_settings_sidebar,
};
use ctrlgit_ui::sidebar::{SidebarState, render_sidebar};
use ctrlgit_ui::theme::{
    accent, configure_theme, font_body, font_code, font_heading, font_small, lane_color,
    paint_azzurrino_selection,
};
use egui::{Context, RawInput, Rect, Stroke, pos2, vec2};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A new folder name under the temporary directory, `<prefix>_<pid>_<n>_<time>`. The counter
/// tells apart the tests of this binary started in the same clock tick: on macOS the clock
/// counts microseconds, and two tests made the same repository at once ("File exists").
fn unique_temp_dir(prefix: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is after Unix epoch")
        .as_nanos();
    std::env::temp_dir().join(format!("{prefix}_{}_{seq}_{nonce}", std::process::id()))
}

fn frame(ctx: &Context, draw: impl FnMut(&mut egui::Ui)) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, draw);
    output.textures_delta.clear();
}

fn test_directory() -> PathBuf {
    let path = unique_temp_dir("ctrlgit_ui_public_e2e");
    fs::create_dir_all(&path).expect("create UI test directory");
    path
}

#[test]
fn drawing_and_graph_public_apis_render_without_a_window() {
    let ctx = Context::default();
    configure_theme(&ctx);
    // Body text at the default interface size; the others keep their proportions to it.
    let body = ctrlgit_core::config::default_ui_font_size();
    assert_eq!(font_body().size, body);
    for (font, at_13) in [
        (font_code(), 12.5),
        (font_heading(), 14.5),
        (font_small(), 11.5),
    ] {
        assert!((font.size - at_13 * body / 13.0).abs() < 0.01, "{font:?}");
    }
    assert_eq!(lane_color(0), lane_color(16));

    let repo = RepoState {
        root: "/tmp/repo".into(),
        ..Default::default()
    };
    let mut layout = GraphLayout::new();
    let first = layout.next("commit-2", &["commit-1".into()], false);
    let second = layout.next("commit-1", &[], false);
    assert_eq!(first.col, second.col);
    let rows = vec![];
    let computed = compute_graph_lanes(&rows, None, true, &HashSet::new());
    assert_eq!(computed.len(), 1);
    assert_eq!(max_lane_count(&computed), 1);

    let mut canvas_state = GraphCanvasState::default();
    let selected = HashSet::new();
    frame(&ctx, |ui| {
        let rect = Rect::from_min_size(ui.min_rect().min, vec2(50.0, 20.0));
        paint_azzurrino_selection(ui.painter(), rect);
        paint_codicon(ui.painter(), rect, Codicon::GitCommit, accent());
        ui_codicon(ui, Codicon::Search, 16.0, accent());
        codicon_button(ui, Codicon::GitCommit, "Commit");
        codicon_icon_button(ui, Codicon::Close, 12.0, "Close");
        codicon_icon_toggle_button(ui, Codicon::Eye, 12.0, true, "Toggle");
        paint_dashed_rect(ui.painter(), rect, accent());
        paint_dashed_vertical_line(
            ui.painter(),
            rect.left(),
            rect.top(),
            rect.bottom(),
            Stroke::new(1.0, accent()),
        );
        paint_dashed_bezier(
            ui.painter(),
            rect.left_top(),
            rect.center_top(),
            rect.center_bottom(),
            rect.right_bottom(),
            Stroke::new(1.0, accent()),
        );
        assert!(
            render_graph_canvas(
                ui,
                &mut canvas_state,
                &repo,
                &selected,
                true,
                true,
                ("", "")
            )
            .is_none()
        );
    });
}

#[test]
fn file_diff_blame_and_tree_public_apis_render_headlessly() {
    let ctx = Context::default();
    let diff = "diff --git a/file.rs b/file.rs\nindex abc..def 100644\n--- a/file.rs\n+++ b/file.rs\n@@ -1,2 +1,2 @@\n keep\n-old\n+new\n";
    let parsed = parse_diff(diff);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].lines.len(), 3);
    assert_eq!(
        diff_content_heights(diff).0,
        4.0 + 24.0 + 2.0 + 3.0 * ctrlgit_ui::theme::editor_row_height()
    );
    let mut selection = DiffSelectionState::default();
    let mut unified = DiffMode::Unified;
    let mut split_mode = DiffMode::SideBySide;

    let file = FileChange {
        status: "M".into(),
        path: "src/file.rs".into(),
        old_path: None,
    };
    let paths = vec!["src/file.rs".to_string(), "src/nested/other.rs".to_string()];
    let tree = TreeNode::build_tree(std::slice::from_ref(&file));
    let path_tree = TreeNode::build_tree_from_paths(&paths);
    assert_eq!(
        TreeNode::collect_all_folder_paths(&path_tree),
        ["src", "src/nested"]
    );
    let mut expanded = HashSet::from(["src".to_string()]);
    let mut selected_files = HashSet::new();
    let mut last_clicked = None;
    let blame = FileBlameResult {
        path: "src/file.rs".into(),
        revision: None,
        lines: vec![BlameLine {
            hash: "0123456789abcdef".into(),
            author: "E2E User".into(),
            date: 1_700_000_000,
            summary: "initial".into(),
            committed: true,
            previous: None,
        }],
        content: vec!["fn main() {}".into()],
    };
    let mut toggle_blame = false;
    let mut close = false;
    let mut selected_commit = None;
    let mut conflict = ConflictEditorState::new(
        "conflict.rs".into(),
        ctrlgit_core::ops::ConflictVersions {
            base: Some("base\n".into()),
            current: Some("ours\n".into()),
            incoming: Some("theirs\n".into()),
            working: Some("<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> branch\n".into()),
            working_error: None,
            whole_conflicts: None,
            symbolic_link: false,
        },
    );

    let diff_text: std::sync::Arc<str> = diff.into();
    let file_text: std::sync::Arc<str> = "fn main() {}\n".into();
    frame(&ctx, |ui| {
        assert!(
            render_diff_viewer(
                ui,
                &diff_text,
                "src/file.rs",
                &mut unified,
                &mut selection,
                true,
                false,
                DiffViewOptions::default(),
            )
            .is_none()
        );
        let drawn = render_diff_content(
            ui,
            &diff_text,
            "src/file.rs",
            DiffMode::Unified,
            DiffViewOptions::default(),
            None,
            None,
            None,
        );
        let serial = drawn.as_ref().map(|drawn| drawn.serial);
        assert!(
            serial.is_some(),
            "a diff drawn the first time gives its change marks"
        );
        assert!(
            render_diff_content(
                ui,
                &diff_text,
                "src/file.rs",
                DiffMode::Unified,
                DiffViewOptions::default(),
                serial,
                None,
                None,
            )
            .is_none(),
            "not again for the same layout"
        );
        let wrapped = DiffViewOptions {
            word_wrap: true,
            ..Default::default()
        };
        render_diff_content(
            ui,
            &diff_text,
            "src/file.rs",
            DiffMode::Unified,
            wrapped,
            None,
            None,
            None,
        );
        assert!(
            render_diff_viewer(
                ui,
                &diff_text,
                "src/file.rs",
                &mut split_mode,
                &mut selection,
                false,
                true,
                DiffViewOptions {
                    word_wrap: true,
                    ignore_trim_whitespace: true,
                    ..Default::default()
                },
            )
            .is_none()
        );
        render_diff_content(
            ui,
            &diff_text,
            "src/file.rs",
            DiffMode::SideBySide,
            DiffViewOptions::default(),
            None,
            None,
            None,
        );
        render_diff_content(
            ui,
            &diff_text,
            "src/file.rs",
            DiffMode::SideBySide,
            wrapped,
            None,
            None,
            None,
        );
        // Side by side in a stream that scrolls its diffs sideways together.
        let mut shared = SharedScrollX {
            offset: 30.0,
            max: 0.0,
        };
        render_diff_content(
            ui,
            &diff_text,
            "src/file.rs",
            DiffMode::SideBySide,
            DiffViewOptions::default(),
            None,
            Some(&mut shared),
            None,
        );
        render_clean_code(
            ui,
            "src/file.rs",
            &file_text,
            false,
            &mut CodeViewState::default(),
        );
        let heat = BlameHeat::from_config(&CtrlGitConfig::default());
        assert!(heat.is_some(), "the age heat-map is on by default");
        render_interactive_blame(
            ui,
            "src/file.rs",
            &blame,
            heat,
            &mut selected_commit,
            Ok(()),
            &mut None,
        );
        render_file_editor_view(
            ui,
            "/tmp",
            "src/file.rs",
            &file_text,
            Some(&blame),
            false,
            true,
            heat,
            &mut toggle_blame,
            &mut close,
            &mut selected_commit,
            &TextOptions {
                word_wrap: true,
                encoding: "UTF-8",
                encoding_guessed: false,
                invalid_text: false,
                history_active: false,
                image_shown: false,
                markdown: false,
                preview: false,
                revision: None,
                diagrams: false,
            },
            &mut TextRequests::default(),
            &mut CodeViewState::default(),
            &mut |_| {},
        );

        let mut scroll = false;
        for node in tree.values() {
            let _ = render_repo_tree_node(ui, node, None, &mut expanded, 0);
            let _ = render_tree_node(ui, node, None);
            let _ = render_working_tree_node(
                ui,
                node,
                None,
                &mut selected_files,
                &mut last_clicked,
                std::slice::from_ref(&file),
                false,
                &[],
                &[],
                &mut FolderFold::default(),
                &mut scroll,
                Default::default(),
            );
        }
        let _ = render_conflict_merge(ui, &mut conflict);
    });
}

#[test]
fn app_panels_settings_and_modals_render_headlessly() {
    let ctx = Context::default();
    let repo = RepoState {
        root: "/tmp/repo".into(),
        name: "repo".into(),
        ..Default::default()
    };
    let mut config = CtrlGitConfig::default();
    let mut sidebar = SidebarState::default();
    let mut inspector = InspectorState::default();
    let multi_detail = MultiCommitDetail {
        count: 2,
        pair: true,
        base: "abcdef123456".into(),
        target: "123456abcdef".into(),
        files: vec![],
        loading: false,
    };
    let mut settings = SettingsState::default();
    let mut console = ConsoleDrawerState {
        is_open: true,
        ..Default::default()
    };
    let area = test_directory();
    let mut clone_repo = CloneRepoModal::new(Some(area.clone()), true);
    clone_repo.open(Some(area.clone()));
    clone_repo.set_destination_dir(area.clone());
    clone_repo.folder_name_input = "clone-target".into();
    assert_eq!(clone_repo.target_directory(), area.join("clone-target"));
    let mut preferences = PreferencesModalState { is_open: true };
    let mut rebase_editor = RebaseEditorState::new(
        RebaseEditorKind::Branch {
            branch: "main".into(),
            base: None,
            base_label: "its root commit".into(),
            published: true,
        },
        vec![
            ctrlgit_core::PlanCommit {
                hash: "abcdef1234567890".into(),
                author: "Ada Lovelace".into(),
                email: "ada@example.invalid".into(),
                date: 0,
                message: "first commit".into(),
            },
            ctrlgit_core::PlanCommit {
                hash: "1234567890abcdef".into(),
                author: "Ada Lovelace".into(),
                email: "ada@example.invalid".into(),
                date: 0,
                message: "second commit".into(),
            },
        ],
        &["1234567890abcdef".to_string()].into_iter().collect(),
    );

    assert_eq!(SettingsCategory::all().len(), 14);
    assert!(SettingsCategory::all().contains(&SettingsCategory::ExternalTools));
    for category in SettingsCategory::all() {
        assert!(!category.title().is_empty());
        assert!(!category.description().is_empty());
        let _ = category.icon();
    }

    frame(&ctx, |ui| {
        let _ = render_sidebar(ui, &mut sidebar, &repo, &|_, _| None, &mut config);
        let _ = render_inspector(
            ui,
            &mut inspector,
            &repo,
            &|_, _| None,
            None,
            Some(&multi_detail),
        );
        render_console_drawer(ui, &mut console);
        render_settings_sidebar(ui, &mut settings, &mut config);
        for category in SettingsCategory::all() {
            settings.active_category = *category;
            let _ =
                render_settings_content(ui, &mut config, &mut settings, Some(&repo), &repo.root);
        }
        assert!(
            clone_repo
                .render(&ctx, &mut config, &mut settings)
                .is_none()
        );
        assert!(!render_preferences_modal(
            &ctx,
            &mut preferences,
            &mut config
        ));
        assert!(render_rebase_editor(ui, &mut rebase_editor, true).is_none());
    });

    clone_repo.close();
    assert!(
        clone_repo
            .render(&ctx, &mut config, &mut settings)
            .is_none()
    );
    fs::remove_dir_all(area).expect("remove UI test directory");
}

#[test]
fn submodule_sidebar_badges_show_conflicts_and_commit_direction() {
    for (conflicted, ahead, behind, expected) in [
        (true, Some(0), Some(0), "\u{E4E0} conflict"),
        (false, Some(2), Some(0), "2↑"),
        (false, Some(0), Some(2), "2↓"),
    ] {
        let ctx = Context::default();
        let repo = RepoState {
            root: "/tmp/repo".into(),
            name: "repo".into(),
            submodules: vec![Submodule {
                path: "vendor/dependency".into(),
                parent: "/tmp/repo".into(),
                name: "dependency".into(),
                url: "file:///tmp/dependency".into(),
                branch: Some("main".into()),
                recorded: Some("parent-recorded".into()),
                staged: None,
                head: Some("submodule-head".into()),
                head_branch: Some("main".into()),
                ahead,
                behind,
                changes: Some(0),
                untracked: Some(0),
                initialized: true,
                conflicted,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut config = CtrlGitConfig::default();
        let mut sidebar = SidebarState {
            submodules_open: true,
            ..Default::default()
        };
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 800.0))),
                ..Default::default()
            },
            |ui| {
                let _ = render_sidebar(ui, &mut sidebar, &repo, &|_, _| None, &mut config);
            },
        );
        let rendered_text: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.job.text.as_str()),
                _ => None,
            })
            .collect();
        output.textures_delta.clear();
        assert!(
            rendered_text.iter().any(|text| text.contains(expected)),
            "expected submodule badge {expected:?}, rendered {rendered_text:?}"
        );
    }
}
