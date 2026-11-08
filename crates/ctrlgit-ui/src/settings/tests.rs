use super::*;

#[test]
fn the_git_on_path_is_looked_up_once_not_every_frame() {
    let ctx = egui::Context::default();
    let mut config = CtrlGitConfig::default();
    let mut state = SettingsState::default();
    let mut frame = |state: &mut SettingsState| {
        let mut texts = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_git_executable_row(ui, &mut config, state);
        });
        output.textures_delta.clear();
        for clipped in &output.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                texts.push(text.galley.text().to_string());
            }
        }
        texts
    };
    frame(&mut state);
    let found = state
        .system_git
        .clone()
        .expect("looked up on the first frame");
    assert_eq!(found, ctrlgit_core::git::exec::find_system_git().ok());
    // What the page shows comes from that answer from then on: say git went missing.
    state.system_git = Some(None);
    for _ in 0..3 {
        let texts = frame(&mut state);
        assert!(
            texts.iter().any(|t| t == "git was not found on PATH"),
            "{texts:?}"
        );
    }
}

#[test]
fn test_settings_categories_coverage() {
    let all = SettingsCategory::all();
    assert_eq!(all.len(), 12);
    assert!(all.contains(&SettingsCategory::Integrations));
    for cat in all {
        assert!(!cat.title().is_empty());
        assert!(!cat.description().is_empty());
    }
}

#[test]
fn test_matches_filter() {
    assert!(matches_filter(None, &["rebase", "pull"]));
    assert!(matches_filter(Some("rebase"), &["rebase", "pull"]));
    assert!(matches_filter(Some("REBASE"), &["rebase", "pull"]));
    assert!(!matches_filter(Some("cherry"), &["rebase", "pull"]));
}

#[test]
fn test_shortcuts_definitions() {
    assert!(!SHORTCUTS.is_empty());
    for sc in SHORTCUTS {
        assert!(!sc.keys.is_empty());
        assert!(!sc.action.is_empty());
        assert!(!sc.description.is_empty());
    }
}

#[test]
fn test_integrations_pull_request_setting_filter_and_defaults() {
    assert!(matches_filter(
        Some("pull"),
        &[
            "integration",
            "integrations",
            "forge",
            "github",
            "gitlab",
            "azure",
            "devops",
            "cloud",
            "token",
            "pat",
            "account",
            "enterprise",
            "remote",
            "pull",
            "request",
            "pr",
            "mr",
            "review",
        ]
    ));
    assert!(matches_filter(
        Some("review"),
        &[
            "integration",
            "integrations",
            "forge",
            "github",
            "gitlab",
            "azure",
            "devops",
            "cloud",
            "token",
            "pat",
            "account",
            "enterprise",
            "remote",
            "pull",
            "request",
            "pr",
            "mr",
            "review",
        ]
    ));
    let config = CtrlGitConfig::default();
    assert_eq!(config.integrations.pr_state_filter, "open");
    assert_eq!(config.integrations.pr_sidebar_limit, 25);
    assert!(config.integrations.pr_include_drafts);
}

#[test]
fn test_editor_setting_filter_and_defaults() {
    assert!(matches_filter(
        Some("vscode"),
        &["editor", "vscode", "code"]
    ));
    assert!(matches_filter(
        Some("editor"),
        &["editor", "vscode", "code"]
    ));
    let config = CtrlGitConfig::default();
    assert_eq!(config.editor_command, "code");
    assert!(!config.auto_open_in_editor);
}
