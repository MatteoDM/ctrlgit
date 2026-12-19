use super::*;

#[test]
fn test_settings_categories_coverage() {
    let all = SettingsCategory::all();
    assert_eq!(all.len(), 14);
    assert!(all.contains(&SettingsCategory::Integrations));
    assert!(all.contains(&SettingsCategory::ExternalTools));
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
        assert!(!sc.keys.display().is_empty());
        assert!(!sc.action.is_empty());
        assert!(!sc.description.is_empty());
    }
}

/// Every shortcut of the window is on the Shortcuts page, named as the menus and the palette
/// name it: none is written there by hand.
#[test]
fn every_shortcut_of_the_window_is_on_the_shortcuts_page() {
    use crate::keys::Shortcut;
    for shortcut in Shortcut::ALL {
        assert!(
            SHORTCUTS
                .iter()
                .any(|sc| matches!(sc.keys, shortcuts::Keys::Of(list) if list.contains(shortcut))),
            "{shortcut:?} is missing from the Shortcuts page"
        );
    }
    for sc in SHORTCUTS {
        if let shortcuts::Keys::Text(text) = sc.keys {
            for shortcut in Shortcut::ALL {
                let keys = shortcut.label_for(false).replace('+', " + ");
                assert!(
                    !text.split("  ").any(|part| part.trim() == keys),
                    "'{text}' writes {shortcut:?} by hand"
                );
            }
        }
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

/// A server removed while an answer for another is on its way: the answer follows its server,
/// not the index, and a key being made for the removed one is added to no other.
#[test]
fn what_waits_for_a_server_follows_it_when_one_before_it_is_removed() {
    use ctrlgit_core::hosting::HostingKind;
    let cloud = ForgeTestTarget::Cloud(HostingKind::GitHub);
    assert_eq!(cloud.after_server_removed(0), Some(cloud));
    assert_eq!(
        ForgeTestTarget::Server(0).after_server_removed(1),
        Some(ForgeTestTarget::Server(0))
    );
    assert_eq!(ForgeTestTarget::Server(1).after_server_removed(1), None);
    assert_eq!(
        ForgeTestTarget::Server(2).after_server_removed(1),
        Some(ForgeTestTarget::Server(1))
    );

    let mut ssh = SshPageState::default();
    ssh.add_after_generate = Some(ForgeTestTarget::Server(1));
    let said = |target| ssh::UploadAnswer {
        target,
        fingerprint: "SHA256:x".into(),
        answer: Ok("Added the key".into()),
    };
    ssh.upload_answers = vec![
        said(ForgeTestTarget::Server(1)),
        said(ForgeTestTarget::Server(2)),
        said(cloud),
    ];
    ssh.server_removed(1);
    assert_eq!(ssh.add_after_generate, None);
    let targets: Vec<_> = ssh.upload_answers.iter().map(|a| a.target).collect();
    assert_eq!(targets, [ForgeTestTarget::Server(1), cloud]);

    ssh.add_after_generate = Some(ForgeTestTarget::Server(3));
    ssh.server_removed(0);
    assert_eq!(ssh.add_after_generate, Some(ForgeTestTarget::Server(2)));
}

/// The targeted review of 0.33, minor 24: the description of *Diff, Blame & Merge* names what
/// its title promises, the merge tool, and the Markdown preview it also holds.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn settings_open__the_diff_page_says_it_holds_the_merge_tool() {
    let description = SettingsCategory::DiffBlame.description();
    assert!(description.contains("merge tool"), "{description}");
    assert!(description.contains("blame"), "{description}");
    assert!(description.contains("Markdown preview"), "{description}");
}
