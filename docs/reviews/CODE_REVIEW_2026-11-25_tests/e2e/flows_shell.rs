//! Exploratory tests of the review of 2026-11-25 (reviewer `shell`): window, tabs, dialogs and
//! settings.

#[allow(unused_imports)]
use super::*;
use crate::app::repo_tab_bar::HIDDEN_TABS_MENU;

/// The texts a dialog drew (those not on screen before it opened), and whether they stay inside
/// its window, as `e2e_wide_dialogs_keep_their_title_bar_over_their_content` checks.
fn dialog_overflow(d: &Driver, before: &[TextHit], title: &str) -> Vec<String> {
    let shown: Vec<&TextHit> = d
        .texts
        .iter()
        .filter(|t| {
            !before
                .iter()
                .any(|b| b.text == t.text && (b.rect.min - t.rect.min).length() < 1.0)
        })
        .collect();
    let Some(window) = d
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique(Some(std::borrow::Cow::Borrowed(title)))))
    else {
        return vec![format!("{title}: no window")];
    };
    let mut problems = Vec::new();
    if let Some(heading) = shown.iter().find(|t| t.text == title)
        && (window.center().x - heading.center.x).abs() >= 3.0
    {
        problems.push(format!(
            "{title}: title centred at {} over the window {:?}",
            heading.center.x,
            window.x_range()
        ));
    }
    for t in shown.iter().filter(|t| t.text != title) {
        let in_field = t.clip.width() < window.width() - 4.0;
        let seen = if in_field {
            t.rect.intersect(t.clip)
        } else {
            t.rect
        };
        if seen.left() < window.left() - 0.5 || seen.right() > window.right() + 0.5 {
            problems.push(format!(
                "{title}: `{}` {:?} past the window {:?}",
                t.text,
                seen.x_range(),
                window.x_range()
            ));
        }
    }
    problems
}

/// Dialogs added since the review of 18/11 that put a branch name in a button or a line that
/// does not wrap: the fix of f140987 ("dialogs with a long branch name fit their window") covered
/// nine dialogs, not these.
#[test]
fn flows_shell_new_dialogs_with_a_long_branch_name_fit_their_window() {
    run_isolated!(
        "flows_shell_new_dialogs_with_a_long_branch_name_fit_their_window",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            d.settle();
            let long = "feature/JIRA-1234-refactor-authentication-flow";
            let dialogs = [
                (
                    "Checkout Cancelled",
                    PromptModal::CheckoutCancelled(Box::new(
                        crate::app::half_done::CancelledCheckout {
                            target: long.into(),
                            from: Some("release/2026-11-hotfix-payment-gateway".into()),
                            paths: vec!["a.txt".into(), "dir/b.txt".into()],
                            stash: None,
                            autostash: false,
                        },
                    )),
                ),
                (
                    "Confirm Force Push",
                    PromptModal::ForcePushConfirm {
                        branch: long.into(),
                        reason: "The remote branch has commits yours does not".into(),
                        replace: None,
                    },
                ),
            ];
            let mut problems = Vec::new();
            for (title, modal) in dialogs {
                d.app.prompt_modal = None;
                d.settle();
                let before = d.texts.clone();
                d.app.prompt_modal = Some(modal);
                d.settle();
                problems.extend(dialog_overflow(&d, &before, title));
            }
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        }
    );
}

/// Roadmap (low priority): *Create Pull Request* left open while pull requests are turned off.
/// Turning them off closes the *Pull Requests* dialog; the window that creates one stays and can
/// still send the request.
#[test]
fn flows_shell_create_pull_request_window_closes_when_pull_requests_are_turned_off() {
    run_isolated!(
        "flows_shell_create_pull_request_window_closes_when_pull_requests_are_turned_off",
        |area| {
            let repo = fixture_repo(area);
            // A hosting service on 127.0.0.1 where nothing listens: every read fails at once,
            // nothing leaves the machine.
            let server = "http://127.0.0.1:9";
            git(
                &repo,
                &["remote", "add", "origin", &format!("{server}/acme/app.git")],
            );
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            let mut d = Driver::open(&repo);
            d.app.config.forge_ci_status = false;
            d.app
                .config
                .integrations
                .custom_hosts
                .push(ctrlgit_core::config::ForgeAccountConfig {
                    host: server.to_string(),
                    username: "ada".to_string(),
                    token: "srv-token".to_string(),
                    kind: Some(ctrlgit_core::hosting::HostingKind::GitHubEnterprise),
                    ..Default::default()
                });
            ctrlgit_core::config::save_config(&d.app.config).expect("save the account");
            d.app.refresh_state();
            d.run_until("feature checked out", current_branch_is("feature"));
            d.app.open_create_pull_request("feature", Some("main"));
            d.settle();
            assert!(d.app.create_pr.is_some(), "the window opens");

            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::TogglePullRequests,
            );
            d.settle();
            assert!(!d.app.config.pull_requests_enabled, "pull requests are off");
            assert!(
                d.app.create_pr.is_none(),
                "Create Pull Request is still open with pull requests turned off: {:?}",
                d.app.create_pr.as_ref().map(|w| w.head.label())
            );
        }
    );
}

/// The arrow's menu of the tabs left out of the bar, open while the bar lays its tabs out again
/// (the tab shown gets wider: a refresh adds `*` or the branch changes): it stays open.
#[test]
fn flows_shell_hidden_tabs_menu_stays_open_when_the_bar_is_laid_out_again() {
    run_isolated!(
        "flows_shell_hidden_tabs_menu_stays_open_when_the_bar_is_laid_out_again",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.sidebar_state.show_repo_manager = false;
            let root = d.app.repo_root.clone();
            let mut tabs = vec![root.clone()];
            for i in 0..12 {
                let filler = area.join(format!("firmware-platform-library-{i:02}"));
                tabs.push(filler.to_string_lossy().to_string());
            }
            d.app.open_repo_tabs = tabs;
            d.viewport = vec2(1100.0, 760.0);
            d.settle_until_still();
            d.click_label(HIDDEN_TABS_MENU);
            let items = |d: &Driver| {
                d.widgets
                    .iter()
                    .filter(|w| w.role == Role::MenuItem)
                    .count()
            };
            let before = items(&d);
            assert!(before > 0, "the menu lists the tabs left out");
            // Control: a label a little wider, the same tabs on the bar: the menu stays.
            if let Some(state) = d.app.repo_state.as_mut() {
                state.branch = Some("mainx".into());
            }
            d.step(Vec::new());
            d.step(Vec::new());
            assert_eq!(items(&d), before, "control: the same tabs on the bar");

            // The tab shown gets wider, as when its branch changes under it.
            if let Some(state) = d.app.repo_state.as_mut() {
                state.branch = Some("feature/a-much-longer-branch-name-than-main".into());
            }
            d.step(Vec::new());
            d.step(Vec::new());
            let after = items(&d);
            assert!(
                after > 0,
                "the menu closed when the bar was laid out again ({before} items before)"
            );
        }
    );
}

/// The startup animation played from the palette while a text field has the keyboard: the key
/// that skips it types nothing, and the keys after it do.
#[test]
fn flows_shell_the_key_that_skips_the_animation_types_nothing() {
    run_isolated!(
        "flows_shell_the_key_that_skips_the_animation_types_nothing",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            d.app
                .execute_palette_command(crate::modals::PaletteCommand::CreateBranch);
            d.settle();
            assert!(d.has("Branch name"), "{:?}", d.visible_labels());
            d.type_text("ab");
            d.app.play_startup_animation(crate::splash::Pace::Cinematic);
            // The dialog open skips it at once; the keys typed while it fades reach nothing.
            d.step(vec![
                Event::Key {
                    key: Key::C,
                    physical_key: Some(Key::C),
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
                Event::Text("c".into()),
            ]);
            d.run_until("the animation gone", |app| app.splash.is_none());
            d.type_text("d");
            let typed = match &d.app.prompt_modal {
                Some(PromptModal::CreateBranch { name, .. }) => name.clone(),
                other => panic!("Create Branch closed: {:?}", other.is_some()),
            };
            assert_eq!(typed, "abd", "the key that skipped it typed nothing");
        }
    );
}
