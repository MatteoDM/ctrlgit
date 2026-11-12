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

/// `main` and `incoming` each add a function at the end of a file: the merge stops with git's
/// conflict around the first lines only, the closing brace outside it.
fn two_functions_merge() -> TestRepo {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is after Unix epoch")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "ctrlgit_conflict_e2e_fn_{}_{}",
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
    let base = "fn first() {\n    1\n}\n";
    std::fs::write(root.join("a.rs"), base).expect("write base version");
    git(&root, &["add", "a.rs"]);
    git(&root, &["commit", "-qm", "base"]);
    git(&root, &["checkout", "-qb", "incoming"]);
    std::fs::write(
        root.join("a.rs"),
        format!("{base}\nfn incoming() {{\n    let v = compute();\n    b(v);\n}}\n"),
    )
    .expect("write incoming");
    git(&root, &["commit", "-qam", "incoming"]);
    git(&root, &["checkout", "-q", "main"]);
    std::fs::write(
        root.join("a.rs"),
        format!("{base}\nfn current() {{\n    let v = compute();\n    a(v);\n}}\n"),
    )
    .expect("write current");
    git(&root, &["commit", "-qam", "current"]);
    assert!(
        !git_output(&root, &["merge", "incoming"]).status.success(),
        "the merge stops at a conflict"
    );
    TestRepo(root)
}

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

/// The glyph of the conflict navigator's Next arrow.
const NEXT_CONFLICT: &str = "\u{E03E}";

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
        action = render_conflict_merge(ui, state);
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

/// Clicks the tick of a whole side, in the title of its pane.
fn tick_side(
    ctx: &egui::Context,
    state: &mut ConflictEditorState,
    letter: &str,
) -> Option<ConflictMergeAction> {
    let (_, frame) = render(ctx, state, Vec::new());
    let title = text_centers(&frame, letter)
        .into_iter()
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap_or_else(|| panic!("no side {letter}"));
    click_at(ctx, state, title)
}

/// Clicks the row of a conflict in the pane of `side`.
fn tick_block(ctx: &egui::Context, state: &mut ConflictEditorState, row: &str, side: Side) {
    let (_, frame) = render(ctx, state, Vec::new());
    let rows = text_centers(&frame, row);
    let at = match side {
        Side::Current => rows[0],
        Side::Incoming => rows[1],
    };
    click_at(ctx, state, at);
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

/// Top-left of the rendered text equal to `searched_text` in one source pane (above the output).
fn pane_line_pos(output: &FullOutput, side: Side, searched_text: &str) -> Pos2 {
    let output_heading_y = text_top(output, "Output");
    let midpoint = VIEWPORT.x / 2.0;
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Text(text)
                if text.galley.job.text == searched_text
                    && text.pos.y < output_heading_y
                    && match side {
                        Side::Current => text.pos.x < midpoint,
                        Side::Incoming => text.pos.x > midpoint,
                    } =>
            {
                Some(text.pos + egui::vec2(0.0, text.galley.rect.height() / 2.0))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("source line not rendered: {searched_text}"))
}

/// The checkbox that adds a source line to the output sits just left of the line's text.
fn check_center_for_line(output: &FullOutput, side: Side, line: &str) -> Pos2 {
    pane_line_pos(output, side, line) - egui::vec2(15.0, 0.0)
}

fn output_line_center(output: &FullOutput, line: &str) -> Pos2 {
    let output_heading_y = text_top(output, "Output");
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Text(text)
                if text.pos.y > output_heading_y && text.galley.job.text.contains(line) =>
            {
                // The output editor lays out the whole text as one galley: find the row.
                text.galley.rows.iter().find_map(|row| {
                    let row_text: String = row.row.glyphs.iter().map(|glyph| glyph.chr).collect();
                    (row_text == line).then(|| text.pos + row.rect().center().to_vec2())
                })
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("output line not rendered: {line}"))
}

#[test]
fn mixed_side_line_selection_can_be_saved_and_clears_the_conflict() {
    let repo = TestRepo::conflicting_mixed_merge();
    let root = repo.root().to_str().expect("UTF-8 temp path");
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict stages");
    let mut editor = ConflictEditorState::new("conflict.txt".into(), versions);
    let ctx = egui::Context::default();

    assert_eq!(
        click(&ctx, &mut editor, "Save and mark resolved"),
        None,
        "nothing picked yet"
    );
    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let current_one = check_center_for_line(&frame, Side::Current, "current-one");
    assert_eq!(click_at(&ctx, &mut editor, current_one), None);
    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let incoming_two = check_center_for_line(&frame, Side::Incoming, "incoming-two");
    assert_eq!(click_at(&ctx, &mut editor, incoming_two), None);

    assert_eq!(
        editor.proposal,
        "before\ncurrent-one\nincoming-two\nafter\n"
    );
    assert!(editor.can_save(), "picking lines resolves the conflict");
    assert_eq!(
        click(&ctx, &mut editor, "Save and mark resolved"),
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
fn save_stays_disabled_until_every_conflict_section_is_resolved() {
    let repo = TestRepo::conflicting_four_sections_merge();
    let root = repo.root().to_str().expect("UTF-8 temp path");
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict stages");
    let mut editor = ConflictEditorState::new("conflict.txt".into(), versions);
    let ctx = egui::Context::default();
    assert_eq!(editor.conflict_count(), 4);

    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let current_line = check_center_for_line(&frame, Side::Current, "current-1-one");
    assert_eq!(click_at(&ctx, &mut editor, current_line), None);
    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let incoming_line = check_center_for_line(&frame, Side::Incoming, "incoming-1-two");
    assert_eq!(click_at(&ctx, &mut editor, incoming_line), None);
    assert_eq!(editor.resolved_count(), 1);
    assert!(!editor.can_save());
    assert_eq!(click(&ctx, &mut editor, "Save and mark resolved"), None);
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

    // The tick in a pane's title resolves every remaining conflict from one side.
    assert_eq!(tick_side(&ctx, &mut editor, "A"), None);
    assert_eq!(editor.resolved_count(), 4);
    assert!(editor.can_save());
}

/// Typing in one conflict's output used to pause the line checkboxes of every conflict in the
/// file, and enabled "Save" with the conflicts not picked yet missing from the output.
#[test]
fn typing_in_one_conflict_keeps_the_others_pickable_and_unsavable() {
    let repo = TestRepo::conflicting_four_sections_merge();
    let root = repo.root().to_str().expect("UTF-8 temp path");
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict stages");
    let mut editor = ConflictEditorState::new("conflict.txt".into(), versions);
    let ctx = egui::Context::default();

    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let current_line = check_center_for_line(&frame, Side::Current, "current-1-one");
    assert_eq!(click_at(&ctx, &mut editor, current_line), None);
    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let typed_at = output_line_center(&frame, "current-1-one") + egui::vec2(200.0, 0.0);
    assert_eq!(click_at(&ctx, &mut editor, typed_at), None);
    render(&ctx, &mut editor, vec![Event::Text(" edited".into())]);
    assert!(
        editor.proposal.contains("current-1-one edited\n"),
        "{:?}",
        editor.proposal
    );
    assert!(editor.is_locked(0));
    assert!(!editor.can_save(), "three conflicts are still unresolved");
    assert_eq!(click(&ctx, &mut editor, "Save and mark resolved"), None);

    // The second conflict's checkboxes still work.
    assert_eq!(click(&ctx, &mut editor, NEXT_CONFLICT), None);
    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    let incoming_line = check_center_for_line(&frame, Side::Incoming, "incoming-2-one");
    assert_eq!(click_at(&ctx, &mut editor, incoming_line), None);
    assert_eq!(editor.choices[1].len(), 1, "the line was picked");
    assert!(
        editor.proposal.contains("current-1-one edited\n"),
        "the typed text stays"
    );
    assert!(
        editor
            .proposal
            .contains("context-1-5\nincoming-2-one\ncontext-2-1\n")
    );
    assert_eq!(editor.resolved_count(), 2);
    assert!(!editor.can_save());

    // The tick in a pane's title resolves the rest and leaves the edited conflict alone.
    assert_eq!(tick_side(&ctx, &mut editor, "A"), None);
    assert!(editor.can_save());
    assert_eq!(
        click(&ctx, &mut editor, "Save and mark resolved"),
        Some(ConflictMergeAction::Save)
    );
    save_conflict_resolution(root, "conflict.txt", &editor.proposal).expect("save resolution");
    let saved =
        std::fs::read_to_string(repo.root().join("conflict.txt")).expect("read resolved file");
    assert!(
        saved.contains("before\ncurrent-1-one edited\ncontext-1-1\n"),
        "{saved}"
    );
    assert!(
        saved.contains("current-4-one\ncurrent-4-two\nafter\n"),
        "{saved}"
    );
    assert!(
        !saved.contains("<<<<<<<") && !saved.contains(">>>>>>>"),
        "{saved}"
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
    let output_y = text_center(&frame, "Output").y;
    assert!(
        current_y < output_y && incoming_y < output_y,
        "both source panels should appear above the output editor: A={current_y}, B={incoming_y}, output={output_y}"
    );
    for letter in ["A", "B"] {
        assert!(
            !text_centers(&frame, letter).is_empty(),
            "side letter {letter}"
        );
    }
    assert!(!text_centers(&frame, "conflict 1 of 1").is_empty());
    let current = pane_line_pos(&frame, Side::Current, "current");
    let incoming = pane_line_pos(&frame, Side::Incoming, "incoming");
    assert!(
        (current.y - incoming.y).abs() < 1.0,
        "both sides of a conflict start on the same row"
    );
    let before_y = pane_line_pos(&frame, Side::Current, "before").y;
    let row_gap = (current.y - before_y).abs();
    assert!(
        row_gap < 60.0,
        "the context line and the conflict's first line have only the conflict's row between them, not a pane: gap={row_gap}"
    );
    let output_before = output_line_center(&frame, "before");
    assert!(
        output_before.y < VIEWPORT.y,
        "the output is visible below its heading"
    );

    // A line checkbox adds the line; clicking it again (now a ✓) removes it.
    let incoming_check = check_center_for_line(&frame, Side::Incoming, "incoming");
    assert_eq!(click_at(&ctx, &mut editor, incoming_check), None);
    assert_eq!(editor.proposal, "before\nincoming\nafter\n");
    assert!(editor.can_save(), "a picked line resolves the conflict");
    let (_, selected_frame) = render(&ctx, &mut editor, Vec::new());
    let checks: Vec<Pos2> = selected_frame
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.job.text == "\u{E182}" => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        checks.len(),
        3,
        "the line is ticked, and its block and its pane's title, being all of that side"
    );
    let selected_line = checks[2];
    assert_eq!(click_at(&ctx, &mut editor, selected_line), None);
    let unresolved = "before\n<<<<<<< A\ncurrent\n=======\nincoming\n>>>>>>> B\nafter\n";
    assert_eq!(
        editor.proposal, unresolved,
        "clicking the selected line again should remove it from the output, back to both sides between markers"
    );
    assert!(!editor.can_save());

    // The ticks in the titles of A and B follow the order they are clicked in.
    assert_eq!(tick_side(&ctx, &mut editor, "A"), None);
    assert_eq!(editor.proposal, "before\ncurrent\nafter\n");
    assert_eq!(tick_side(&ctx, &mut editor, "B"), None);
    assert_eq!(editor.proposal, "before\ncurrent\nincoming\nafter\n");
    let (_, both) = render(&ctx, &mut editor, Vec::new());
    assert!(!text_centers(&both, "1st").is_empty() && !text_centers(&both, "2nd").is_empty());
    assert_eq!(tick_side(&ctx, &mut editor, "A"), None);
    assert_eq!(tick_side(&ctx, &mut editor, "A"), None);
    assert_eq!(editor.proposal, "before\nincoming\ncurrent\nafter\n");

    // Clear Selections acts on the active conflict.
    assert_eq!(click(&ctx, &mut editor, "Clear Selections"), None);
    assert_eq!(editor.proposal, unresolved);
    assert_eq!(tick_side(&ctx, &mut editor, "B"), None);
    assert_eq!(editor.proposal, "before\nincoming\nafter\n");

    assert_eq!(
        click(&ctx, &mut editor, "Save and mark resolved"),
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

#[test]
fn the_output_can_be_edited_by_hand_and_saved() {
    let repo = TestRepo::conflicting_merge();
    let root = repo.root().to_str().expect("UTF-8 temp path");
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict stages");
    let mut editor = ConflictEditorState::new("conflict.txt".into(), versions);
    let ctx = egui::Context::default();

    assert_eq!(tick_side(&ctx, &mut editor, "B"), None);
    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    // Click at the end of the "incoming" output line and type.
    let line = output_line_center(&frame, "incoming");
    assert_eq!(
        click_at(&ctx, &mut editor, line + egui::vec2(200.0, 0.0)),
        None
    );
    render(
        &ctx,
        &mut editor,
        vec![Event::Text(" and current, merged by hand".into())],
    );
    assert_eq!(
        editor.proposal,
        "before\nincoming and current, merged by hand\nafter\n"
    );
    assert!(editor.has_manual_edits());
    let (_, frame) = render(&ctx, &mut editor, Vec::new());
    assert!(
        !text_centers(
            &frame,
            "\u{E3B4} This conflict was edited by hand: its A/B lines are locked so they do not overwrite your text."
        )
        .is_empty(),
        "the editor says that the edited conflict's A/B selections are locked"
    );
    assert!(
        editor.can_save(),
        "a hand-written resolution without markers can be saved"
    );

    // A conflict marker left in the text blocks saving.
    editor.proposal.push_str("=======\n");
    assert!(!editor.can_save());
    editor
        .proposal
        .truncate(editor.proposal.len() - "=======\n".len());

    assert_eq!(
        click(&ctx, &mut editor, "Save and mark resolved"),
        Some(ConflictMergeAction::Save)
    );
    save_conflict_resolution(root, "conflict.txt", &editor.proposal).expect("save hand edit");
    assert_eq!(
        std::fs::read_to_string(repo.root().join("conflict.txt")).expect("read resolved file"),
        "before\nincoming and current, merged by hand\nafter\n"
    );

    // "Discard edits" goes back to the A/B selections.
    let versions = get_conflict_versions(root, "conflict.txt");
    drop(versions);
    let mut fresh = ConflictEditorState::new(
        "conflict.txt".into(),
        ctrlgit_core::ops::ConflictVersions {
            base: None,
            current: None,
            incoming: None,
            working: Some("a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\nb\n".into()),
            working_error: None,
            whole_conflicts: None,
        },
    );
    fresh.proposal = "typed\n".into();
    assert_eq!(click(&ctx, &mut fresh, "Discard edits"), None);
    assert!(!fresh.has_manual_edits());
    assert_eq!(
        fresh.proposal,
        "a\n<<<<<<< A\nx\n=======\ny\n>>>>>>> B\nb\n"
    );
}

/// Where `line` sits in the output editor, and the visible area it is clipped to.
fn output_row(output: &FullOutput, line: &str) -> Option<(f32, Rect)> {
    let output_heading_y = text_top(output, "Output");
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Text(text)
                if text.pos.y > output_heading_y || clipped.clip_rect.min.y > output_heading_y =>
            {
                text.galley.rows.iter().find_map(|row| {
                    let row_text: String = row.row.glyphs.iter().map(|glyph| glyph.chr).collect();
                    (row_text == line).then(|| {
                        (
                            (text.pos + row.rect().center().to_vec2()).y,
                            clipped.clip_rect,
                        )
                    })
                })
            }
            _ => None,
        })
}

#[test]
fn the_output_centres_the_active_conflict_even_far_down_a_long_file() {
    let mut text = String::new();
    for index in 0..150 {
        text += &format!("context line {index}\n");
    }
    text += "<<<<<<< ours\nfirst ours\n=======\nfirst theirs\n>>>>>>> theirs\n";
    for index in 150..300 {
        text += &format!("context line {index}\n");
    }
    text += "<<<<<<< ours\nsecond ours\n=======\nsecond theirs\n>>>>>>> theirs\n";
    for index in 300..400 {
        text += &format!("context line {index}\n");
    }
    let mut editor = ConflictEditorState::new(
        "long.c".into(),
        ctrlgit_core::ops::ConflictVersions {
            base: None,
            current: None,
            incoming: None,
            working: Some(text),
            working_error: None,
            whole_conflicts: None,
        },
    );
    let ctx = egui::Context::default();
    let assert_centred = |frame: &FullOutput, line: &str| {
        let (y, clip) =
            output_row(frame, line).unwrap_or_else(|| panic!("{line} not in the output"));
        assert!(
            clip.y_range().contains(y),
            "{line} at y={y} is outside the output view {clip:?}"
        );
        let off_centre = (y - clip.center().y).abs();
        assert!(
            off_centre < clip.height() * 0.2,
            "{line} at y={y} should be near the middle of the output view {clip:?}"
        );
    };

    // The editor scrolls once it has laid the rows out, with egui's scroll animation: let a
    // second of frames go by.
    tick_block(&ctx, &mut editor, "Conflict 1: 1 line", Side::Current);
    let mut frame = render(&ctx, &mut editor, Vec::new()).1;
    for _ in 0..60 {
        frame = render(&ctx, &mut editor, Vec::new()).1;
    }
    assert_centred(&frame, "first ours");

    assert_eq!(click(&ctx, &mut editor, NEXT_CONFLICT), None);
    for _ in 0..60 {
        render(&ctx, &mut editor, Vec::new());
    }
    tick_block(&ctx, &mut editor, "Conflict 2: 1 line", Side::Incoming);
    for _ in 0..60 {
        frame = render(&ctx, &mut editor, Vec::new()).1;
    }
    assert_eq!(editor.active_conflict, 1);
    assert_centred(&frame, "second theirs");
}

/// The whole function of each side reaches the output: git alone leaves the shared `}` out of
/// its conflict, and keeping both sides of that loses one.
#[test]
fn keeping_both_new_functions_loses_no_line_of_either() {
    let repo = two_functions_merge();
    let root = repo.root().to_string_lossy().to_string();
    let written = std::fs::read_to_string(repo.root().join("a.rs")).expect("read the conflict");
    assert!(
        written.contains(">>>>>>> incoming\n}\n"),
        "git keeps the brace out of its conflict: {written}"
    );

    let versions = get_conflict_versions(&root, "a.rs").expect("read conflict versions");
    assert!(versions.whole_conflicts.is_some());
    let ctx = egui::Context::default();
    let mut editor = ConflictEditorState::new("a.rs".into(), versions);
    render(&ctx, &mut editor, Vec::new());
    let output = render(&ctx, &mut editor, Vec::new()).1;
    let rows = text_centers(&output, "Conflict 1: 5 lines, 3 alike");
    assert!(rows[0].x < rows[1].x, "A's block is on the left");
    tick_side(&ctx, &mut editor, "A");
    tick_side(&ctx, &mut editor, "B");

    let expected = "fn first() {\n    1\n}\n\nfn current() {\n    let v = compute();\n    a(v);\n}\n\nfn incoming() {\n    let v = compute();\n    b(v);\n}\n";
    assert_eq!(editor.proposal, expected);
    assert!(editor.can_save());
    save_conflict_resolution(&root, "a.rs", &editor.proposal).expect("save the resolution");
    assert_eq!(
        std::fs::read_to_string(repo.root().join("a.rs")).expect("read the result"),
        expected
    );
    assert!(
        get_unresolved_conflict_paths(&root)
            .expect("list conflicts")
            .is_empty()
    );
}

/// A whole side taken from a pane's title is only a start: each conflict keeps a tick of its own
/// for each side, and that tick concatenates in the order clicked too.
#[test]
fn every_conflict_can_go_its_own_way_after_taking_a_whole_side() {
    let repo = TestRepo::conflicting_four_sections_merge();
    let root = repo.root().to_str().expect("UTF-8 temp path");
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict stages");
    let mut editor = ConflictEditorState::new("conflict.txt".into(), versions);
    let ctx = egui::Context::default();
    let go_to_next = |editor: &mut ConflictEditorState| {
        assert_eq!(click(&ctx, editor, NEXT_CONFLICT), None);
        for _ in 0..60 {
            render(&ctx, editor, Vec::new());
        }
    };

    assert_eq!(tick_side(&ctx, &mut editor, "A"), None);
    assert_eq!(editor.resolved_count(), 4);

    // The second conflict keeps A and adds B after it.
    go_to_next(&mut editor);
    tick_block(&ctx, &mut editor, "Conflict 2:", Side::Incoming);

    // The third one has B first: A goes out and back in after B.
    go_to_next(&mut editor);
    tick_block(&ctx, &mut editor, "Conflict 3:", Side::Current);
    tick_block(&ctx, &mut editor, "Conflict 3:", Side::Incoming);
    tick_block(&ctx, &mut editor, "Conflict 3:", Side::Current);

    // The fourth one is B alone.
    go_to_next(&mut editor);
    tick_block(&ctx, &mut editor, "Conflict 4:", Side::Current);
    tick_block(&ctx, &mut editor, "Conflict 4:", Side::Incoming);

    let context = |index: usize| {
        (1..=5)
            .map(|line| format!("context-{index}-{line}\n"))
            .collect::<String>()
    };
    let expected = format!(
        "before\ncurrent-1-one\ncurrent-1-two\n{}current-2-one\ncurrent-2-two\nincoming-2-one\nincoming-2-two\n{}incoming-3-one\nincoming-3-two\ncurrent-3-one\ncurrent-3-two\n{}incoming-4-one\nincoming-4-two\nafter\n",
        context(1),
        context(2),
        context(3),
    );
    assert_eq!(editor.proposal, expected);
    assert_eq!(
        editor.active_conflict, 3,
        "the ticks act where they were clicked"
    );
    assert!(editor.can_save());
    assert_eq!(
        click(&ctx, &mut editor, "Save and mark resolved"),
        Some(ConflictMergeAction::Save)
    );
    save_conflict_resolution(root, "conflict.txt", &editor.proposal).expect("save the resolution");
    assert_eq!(
        std::fs::read_to_string(repo.root().join("conflict.txt")).expect("read the result"),
        expected
    );
}
