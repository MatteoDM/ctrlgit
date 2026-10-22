use ctrlgit_core::ops::{
    get_conflict_versions, get_unresolved_conflict_paths, resolve_conflict_with_side,
    save_conflict_resolution,
};
use ctrlgit_ui::inspector::conflict_merge::{
    ConflictEditorState, ConflictMergeAction, Side, render_conflict_merge,
};
use egui::{Event, FullOutput, PointerButton, Pos2, RawInput, Rect, Shape, Vec2, vec2};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const VIEWPORT: Vec2 = vec2(1440.0, 900.0);

struct TestRepo(PathBuf);

impl TestRepo {
    fn conflicting_merge() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_conflict_e2e_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "CtrlGit E2E"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        git(
            &root,
            &["config", "user.email", "ctrlgit-e2e@example.invalid"],
        );
        std::fs::write(root.join("conflict.txt"), "before\nbase\nafter\n")
            .expect("write base version");
        git(&root, &["add", "conflict.txt"]);
        git(&root, &["commit", "-qm", "base"]);
        git(&root, &["checkout", "-qb", "incoming"]);
        std::fs::write(root.join("conflict.txt"), "before\nincoming\nafter\n")
            .expect("write incoming version");
        git(&root, &["commit", "-qam", "incoming change"]);
        git(&root, &["checkout", "-q", "main"]);
        std::fs::write(root.join("conflict.txt"), "before\ncurrent\nafter\n")
            .expect("write current version");
        git(&root, &["commit", "-qam", "current change"]);

        let merge = git_output(&root, &["merge", "incoming"]);
        assert!(
            !merge.status.success(),
            "the fixture merge must produce a conflict"
        );
        Self(root)
    }

    fn conflicting_binary_merge() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_binary_conflict_e2e_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "CtrlGit E2E"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        git(
            &root,
            &["config", "user.email", "ctrlgit-e2e@example.invalid"],
        );
        std::fs::write(root.join("keep-current.bin"), b"\0base-current")
            .expect("write current-side base");
        std::fs::write(root.join("keep-incoming.bin"), b"\0base-incoming")
            .expect("write incoming-side base");
        git(&root, &["add", "keep-current.bin", "keep-incoming.bin"]);
        git(&root, &["commit", "-qm", "base"]);
        git(&root, &["checkout", "-qb", "incoming"]);
        std::fs::write(root.join("keep-current.bin"), b"\0incoming-current")
            .expect("write incoming current-side variant");
        std::fs::write(root.join("keep-incoming.bin"), b"\0incoming-version")
            .expect("write incoming-side variant");
        git(&root, &["add", "keep-current.bin", "keep-incoming.bin"]);
        git(&root, &["commit", "-qm", "incoming changes"]);
        git(&root, &["checkout", "-q", "main"]);
        std::fs::write(root.join("keep-current.bin"), b"\0current-version")
            .expect("write current-side variant");
        std::fs::write(root.join("keep-incoming.bin"), b"\0current-incoming")
            .expect("write current incoming-side variant");
        git(&root, &["add", "keep-current.bin", "keep-incoming.bin"]);
        git(&root, &["commit", "-qm", "current changes"]);
        let merge = git_output(&root, &["merge", "incoming"]);
        assert!(
            !merge.status.success(),
            "the binary fixture merge must produce conflicts"
        );
        Self(root)
    }

    fn conflicting_mixed_merge() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_mixed_conflict_e2e_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "CtrlGit E2E"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        git(
            &root,
            &["config", "user.email", "ctrlgit-e2e@example.invalid"],
        );
        std::fs::write(
            root.join("conflict.txt"),
            "before\nbase-one\nbase-two\nafter\n",
        )
        .expect("write base version");
        git(&root, &["add", "conflict.txt"]);
        git(&root, &["commit", "-qm", "base"]);
        git(&root, &["checkout", "-qb", "incoming"]);
        std::fs::write(
            root.join("conflict.txt"),
            "before\nincoming-one\nincoming-two\nafter\n",
        )
        .expect("write incoming version");
        git(&root, &["commit", "-qam", "incoming change"]);
        git(&root, &["checkout", "-q", "main"]);
        std::fs::write(
            root.join("conflict.txt"),
            "before\ncurrent-one\ncurrent-two\nafter\n",
        )
        .expect("write current version");
        git(&root, &["commit", "-qam", "current change"]);
        let merge = git_output(&root, &["merge", "incoming"]);
        assert!(
            !merge.status.success(),
            "the mixed-selection fixture merge must produce a conflict"
        );
        Self(root)
    }

    fn conflicting_four_sections_merge() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_four_conflicts_e2e_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "CtrlGit E2E"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        git(
            &root,
            &["config", "user.email", "ctrlgit-e2e@example.invalid"],
        );

        let content = |side: &str| {
            let mut lines = vec!["before".to_string()];
            for index in 1..=4 {
                lines.push(format!("{side}-{index}-one"));
                lines.push(format!("{side}-{index}-two"));
                if index < 4 {
                    lines.extend((1..=5).map(|context| format!("context-{index}-{context}")));
                }
            }
            lines.push("after".to_string());
            format!("{}\n", lines.join("\n"))
        };

        std::fs::write(root.join("conflict.txt"), content("base")).expect("write base");
        git(&root, &["add", "conflict.txt"]);
        git(&root, &["commit", "-qm", "base"]);
        git(&root, &["checkout", "-qb", "incoming"]);
        std::fs::write(root.join("conflict.txt"), content("incoming")).expect("write incoming");
        git(&root, &["commit", "-qam", "incoming changes"]);
        git(&root, &["checkout", "-q", "main"]);
        std::fs::write(root.join("conflict.txt"), content("current")).expect("write current");
        git(&root, &["commit", "-qam", "current changes"]);
        let merge = git_output(&root, &["merge", "incoming"]);
        assert!(
            !merge.status.success(),
            "the four-section fixture merge must produce conflicts"
        );
        Self(root)
    }

    fn root(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove temporary repository");
    }
}

fn git_output(root: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git")
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = git_output(root, args);
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn render(
    ctx: &egui::Context,
    state: &mut ConflictEditorState,
    events: Vec<Event>,
) -> (Option<ConflictMergeAction>, FullOutput) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, VIEWPORT)),
        events,
        ..Default::default()
    };
    let mut action = None;
    let mut output = ctx.run_ui(input, |ui| {
        action = render_conflict_merge(ui, state, true);
    });
    output.textures_delta.clear();
    (action, output)
}

fn text_center(output: &FullOutput, searched_text: &str) -> Pos2 {
    text_centers(output, searched_text)
        .into_iter()
        .next()
        .unwrap_or_else(|| {
            let rendered: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Text(text) => Some(text.galley.job.text.as_str()),
                    _ => None,
                })
                .collect();
            panic!("rendered text not found: {searched_text}; rendered: {rendered:?}")
        })
}

fn text_centers(output: &FullOutput, searched_text: &str) -> Vec<Pos2> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.job.text.contains(searched_text) => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .collect()
}

fn text_top(output: &FullOutput, searched_text: &str) -> f32 {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.job.text.contains(searched_text) => Some(text.pos.y),
            _ => None,
        })
        .unwrap_or_else(|| panic!("rendered text not found: {searched_text}"))
}

fn click(
    ctx: &egui::Context,
    state: &mut ConflictEditorState,
    label: &str,
) -> Option<ConflictMergeAction> {
    let (_, initial) = render(ctx, state, Vec::new());
    let position = text_center(&initial, label);
    click_at(ctx, state, position)
}

fn click_at(
    ctx: &egui::Context,
    state: &mut ConflictEditorState,
    position: Pos2,
) -> Option<ConflictMergeAction> {
    let button = PointerButton::Primary;
    let pressed = Event::PointerButton {
        pos: position,
        button,
        pressed: true,
        modifiers: Default::default(),
    };
    render(ctx, state, vec![Event::PointerMoved(position), pressed]);
    let released = Event::PointerButton {
        pos: position,
        button,
        pressed: false,
        modifiers: Default::default(),
    };
    render(ctx, state, vec![Event::PointerMoved(position), released]).0
}

#[test]
fn binary_conflict_ui_can_choose_current_and_incoming_versions() {
    let repo = TestRepo::conflicting_binary_merge();
    let root = repo.root().to_str().expect("UTF-8 temp path");
    let ctx = egui::Context::default();

    for (path, side, expected) in [
        (
            "keep-current.bin",
            Side::Current,
            b"\0current-version".as_slice(),
        ),
        (
            "keep-incoming.bin",
            Side::Incoming,
            b"\0incoming-version".as_slice(),
        ),
    ] {
        let versions = get_conflict_versions(root, path).expect("read binary conflict stages");
        assert!(versions.working.is_none());
        assert!(versions.working_error.is_some());
        let mut editor = ConflictEditorState::new(path.to_string(), versions);
        assert_eq!(editor.conflict_count(), 0);

        let (_, frame) = render(&ctx, &mut editor, Vec::new());
        assert!(
            text_centers(&frame, "Use current version").len() == 1,
            "current-side choice should be visible for binary conflicts"
        );
        assert!(
            text_centers(&frame, "Use incoming version").len() == 1,
            "incoming-side choice should be visible for binary conflicts"
        );
        let choice_label = match side {
            Side::Current => "Use current version",
            Side::Incoming => "Use incoming version",
        };
        assert_eq!(
            click(&ctx, &mut editor, choice_label),
            Some(ConflictMergeAction::UseSide(side))
        );
        resolve_conflict_with_side(root, path, side == Side::Current)
            .expect("stage selected binary version");
        assert_eq!(
            std::fs::read(repo.root().join(path)).expect("read resolved binary file"),
            expected
        );
    }

    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining binary conflicts")
            .is_empty()
    );
}

fn plus_center_for_line(output: &FullOutput, side: Side, line: &str) -> Pos2 {
    let source = text_center(output, line);
    let midpoint = VIEWPORT.x / 2.0;
    text_centers(output, "＋")
        .into_iter()
        .filter(|center| match side {
            Side::Current => center.x < midpoint,
            Side::Incoming => center.x > midpoint,
        })
        .min_by(|left, right| {
            (left.y - source.y)
                .abs()
                .total_cmp(&(right.y - source.y).abs())
        })
        .unwrap_or_else(|| panic!("line selection control not found for {line}"))
}

#[test]
fn mixed_side_line_selection_can_be_saved_and_clears_the_conflict() {
    let repo = TestRepo::conflicting_mixed_merge();
    let root = repo.root().to_str().expect("UTF-8 temp path");
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict stages");
    let mut editor = ConflictEditorState::new("conflict.txt".into(), versions);
    let ctx = egui::Context::default();

    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let current_one = plus_center_for_line(&frame, Side::Current, "current-one");
    assert_eq!(click_at(&ctx, &mut editor, current_one), None);
    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let incoming_two = plus_center_for_line(&frame, Side::Incoming, "incoming-two");
    assert_eq!(click_at(&ctx, &mut editor, incoming_two), None);

    assert_eq!(
        editor.proposal,
        "before\ncurrent-one\nincoming-two\nafter\n"
    );
    assert!(
        !editor.can_save(),
        "the conflict must be explicitly marked resolved before Save is enabled"
    );
    assert_eq!(click(&ctx, &mut editor, "Save"), None);
    assert_eq!(click(&ctx, &mut editor, "Mark conflict resolved"), None);
    assert!(editor.can_save());
    assert_eq!(
        click(&ctx, &mut editor, "Save"),
        Some(ConflictMergeAction::Save)
    );
    save_conflict_resolution(root, "conflict.txt", &editor.proposal)
        .expect("write and stage mixed-side resolution");

    assert_eq!(
        std::fs::read_to_string(repo.root().join("conflict.txt")).expect("read resolved file"),
        "before\ncurrent-one\nincoming-two\nafter\n"
    );
    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining conflicts")
            .is_empty()
    );
    assert_eq!(
        git(repo.root(), &["show", ":0:conflict.txt"]).trim_end(),
        "before\ncurrent-one\nincoming-two\nafter",
        "the resolved content must be present in the staged index"
    );
}

#[test]
fn save_stays_disabled_until_every_conflict_section_is_reviewed() {
    let repo = TestRepo::conflicting_four_sections_merge();
    let root = repo.root().to_str().expect("UTF-8 temp path");
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict stages");
    let mut editor = ConflictEditorState::new("conflict.txt".into(), versions);
    let ctx = egui::Context::default();
    assert_eq!(editor.conflict_count(), 4);

    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let current_line = plus_center_for_line(&frame, Side::Current, "current-1-one");
    assert_eq!(click_at(&ctx, &mut editor, current_line), None);
    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let incoming_line = plus_center_for_line(&frame, Side::Incoming, "incoming-1-two");
    assert_eq!(click_at(&ctx, &mut editor, incoming_line), None);
    assert_eq!(click(&ctx, &mut editor, "Mark conflict resolved"), None);
    assert!(!editor.can_save());
    assert_eq!(click(&ctx, &mut editor, "Save"), None);
    assert_eq!(
        get_unresolved_conflict_paths(root).expect("list unresolved conflicts"),
        ["conflict.txt"]
    );
    assert!(
        !git_output(repo.root(), &["show", ":0:conflict.txt"])
            .status
            .success(),
        "incomplete resolutions must not create a stage-0 index entry"
    );
}

#[test]
fn conflict_editor_selects_side_and_stages_resolution_from_real_git_conflict() {
    let repo = TestRepo::conflicting_merge();
    let root = repo.root().to_str().expect("UTF-8 temp path");
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict stages");
    let mut editor = ConflictEditorState::new("conflict.txt".into(), versions);
    let ctx = egui::Context::default();

    assert_eq!(editor.conflict_count(), 1);
    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let current_y = text_center(&frame, "Current (ours)").y;
    let incoming_y = text_center(&frame, "Incoming (theirs)").y;
    let output_y = text_center(&frame, "Output ·").y;
    assert!(
        current_y < output_y && incoming_y < output_y,
        "both source panels should appear above the output editor: A={current_y}, B={incoming_y}, output={output_y}"
    );
    assert!(
        frame.shapes.iter().any(|shape| match &shape.shape {
            Shape::Text(text) => text.galley.job.text.contains("current"),
            _ => false,
        }),
        "current-side content must be rendered"
    );
    assert!(
        frame.shapes.iter().any(|shape| match &shape.shape {
            Shape::Text(text) => text.galley.job.text.contains("incoming"),
            _ => false,
        }),
        "incoming-side content must be rendered"
    );
    let before_y = text_centers(&frame, "before")
        .iter()
        .map(|center| center.y)
        .fold(f32::MAX, f32::min);
    let row_gap = (current_y - before_y).abs();
    assert!(
        row_gap < 40.0,
        "consecutive source rows must be one line apart, not a full pane apart: gap={row_gap}"
    );
    let output_heading_y = text_top(&frame, "Output ·");
    let output_text_y = text_centers(&frame, "before")
        .into_iter()
        .map(|center| center.y)
        .find(|y| *y > output_heading_y)
        .expect("editable output content must be rendered below its heading");
    assert!(
        output_text_y < VIEWPORT.y,
        "the editable output content must be visible below its heading: output text y={}, heading y={}",
        output_text_y,
        output_heading_y
    );

    let plus_buttons = text_centers(&frame, "＋");
    assert_eq!(plus_buttons.len(), 2, "one line control per merge side");
    assert!(
        plus_buttons[0].x < VIEWPORT.x / 2.0 && plus_buttons[1].x > VIEWPORT.x / 2.0,
        "both source controls must remain visible in their own columns: {plus_buttons:?}"
    );
    assert_eq!(click_at(&ctx, &mut editor, plus_buttons[1]), None);
    assert_eq!(
        editor.proposal, "before\nincoming\nafter\n",
        "the incoming line-level plus should contribute the selected line"
    );
    assert!(!editor.completed[0], "a line selection still needs review");
    let (_, selected_frame) = render(&ctx, &mut editor, Vec::new());
    assert_eq!(
        text_centers(&selected_frame, "✓").len(),
        1,
        "a selected source line should be visibly checked"
    );
    let selected_line = text_center(&selected_frame, "✓");
    assert_eq!(click_at(&ctx, &mut editor, selected_line), None);
    assert_eq!(
        editor.proposal, "before\nafter\n",
        "clicking the selected line again should remove it from the output"
    );
    let (_, deselected_frame) = render(&ctx, &mut editor, Vec::new());
    let plus_buttons = text_centers(&deselected_frame, "＋");
    assert_eq!(plus_buttons.len(), 2);
    assert_eq!(click_at(&ctx, &mut editor, plus_buttons[1]), None);
    assert_eq!(editor.proposal, "before\nincoming\nafter\n");
    assert_eq!(click(&ctx, &mut editor, "Clear selections"), None);
    assert_eq!(editor.proposal, "before\nafter\n");
    let (_, cleared_frame) = render(&ctx, &mut editor, Vec::new());
    let plus_buttons = text_centers(&cleared_frame, "＋");
    assert_eq!(click_at(&ctx, &mut editor, plus_buttons[0]), None);
    assert_eq!(editor.proposal, "before\ncurrent\nafter\n");
    assert_eq!(click(&ctx, &mut editor, "Mark conflict resolved"), None);
    assert!(editor.completed[0], "marking the conflict reviews it");

    assert_eq!(click(&ctx, &mut editor, "Clear selections"), None);
    let (_, cleared_frame) = render(&ctx, &mut editor, Vec::new());
    let plus_buttons = text_centers(&cleared_frame, "＋");
    assert_eq!(click_at(&ctx, &mut editor, plus_buttons[1]), None);
    assert_eq!(editor.proposal, "before\nincoming\nafter\n");
    assert_eq!(click(&ctx, &mut editor, "Mark conflict resolved"), None);
    assert!(editor.completed[0]);

    assert_eq!(
        click(&ctx, &mut editor, "Save"),
        Some(ConflictMergeAction::Save)
    );
    save_conflict_resolution(root, "conflict.txt", &editor.proposal)
        .expect("save and stage UI-selected resolution");

    assert_eq!(
        std::fs::read_to_string(repo.root().join("conflict.txt")).expect("read resolved file"),
        "before\nincoming\nafter\n"
    );
    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining conflicts")
            .is_empty()
    );
    assert_eq!(
        git(repo.root(), &["show", ":0:conflict.txt"]),
        "before\nincoming\nafter\n"
    );
}
