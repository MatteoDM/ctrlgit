//! Settings, configuration, shortcuts and zoom.

use super::*;

/// The question of *Reset Defaults* is asked in place: leaving Settings with Esc closes it, and
/// it is not waiting there when Settings opens again (review 2026-11-18, phase 12).
#[test]
fn e2e_leaving_settings_closes_the_question_of_reset_defaults() {
    run_isolated!(
        "e2e_leaving_settings_closes_the_question_of_reset_defaults",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            let theme = d.app.config.ui_theme.clone();
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("\u{E038} Reset Defaults");
            d.settle();
            assert!(d.has("Reset preferences"), "{:?}", d.visible_labels());

            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.active_tab, AppTab::Graph);
            d.key(Key::Comma, Modifiers::CTRL);
            assert_eq!(d.app.active_tab, AppTab::Settings);
            assert!(!d.app.settings_state.confirm_reset);
            assert!(!d.has("Reset preferences"), "{:?}", d.visible_labels());
            assert!(d.has("\u{E038} Reset Defaults"));
            assert_eq!(d.app.config.ui_theme, theme, "nothing was reset");

            // Nor when Settings is left another way (Ctrl+, again).
            d.click_label("\u{E038} Reset Defaults");
            d.key(Key::Comma, Modifiers::CTRL);
            d.key(Key::Comma, Modifiers::CTRL);
            assert!(!d.has("Reset preferences"), "{:?}", d.visible_labels());
        }
    );
}

#[test]
fn e2e_tabs_menu_and_settings_round_trip() {
    run_isolated!("e2e_tabs_menu_and_settings_round_trip", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        assert_eq!(d.app.active_tab, AppTab::Graph);

        d.click_label("Compare");
        assert_eq!(d.app.active_tab, AppTab::Compare);

        d.click_label("Changes");
        assert_eq!(d.app.active_tab, AppTab::Graph);
        assert!(d.app.selected_hashes.contains("WORKTREE"));

        d.click_label("Graph");
        assert_eq!(d.app.active_tab, AppTab::Graph);

        d.click_label("File");
        d.click_label_below_toolbar("Settings");
        assert_eq!(d.app.active_tab, AppTab::Settings);
        assert_eq!(
            d.count_text("\u{E4F6} Exit Settings (Esc)"),
            1,
            "settings must expose a single exit button"
        );

        d.click_label("\u{E4F6} Exit Settings (Esc)");
        assert_eq!(d.app.active_tab, AppTab::Graph);

        d.key(Key::Comma, Modifiers::CTRL);
        assert_eq!(d.app.active_tab, AppTab::Settings);
        d.key(Key::Escape, Modifiers::NONE);
        assert_eq!(d.app.active_tab, AppTab::Graph);

        // The gear in the title bar goes in and out again, and stays where it was clicked:
        // Settings hides the panel toggles beside it, not their room.
        use crate::keys::Shortcut;
        let settings = Shortcut::Settings.hint("Settings");
        let exit_settings = Shortcut::Settings.hint("Exit Settings");
        let gear = d.target(&settings).expect("Settings gear");
        d.click_label(&settings);
        assert_eq!(d.app.active_tab, AppTab::Settings);
        assert!(!d.has(&Shortcut::ToggleSidebar.hint("Hide Left Sidebar")));
        let exit_gear = d.target(&exit_settings).expect("gear inside Settings");
        assert!(
            (exit_gear - gear).length() < 0.5,
            "the gear moved from {gear:?} to {exit_gear:?}"
        );
        d.click_label(&exit_settings);
        assert_eq!(d.app.active_tab, AppTab::Graph);
    });
}

#[test]
fn e2e_settings_can_disable_a_confirmation_and_the_action_runs_directly() {
    run_isolated!(
        "e2e_settings_can_disable_a_confirmation_and_the_action_runs_directly",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Confirmations");
            d.click_label("Discard all changes");
            assert!(!d.app.config.confirm_discard_all);
            assert!(
                d.app.config.confirm_discard_files,
                "other confirmations stay on"
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.active_tab, AppTab::Graph);

            d.click_label("Changes");
            d.click_discard_all();
            assert!(
                d.app.prompt_modal.is_none(),
                "no confirmation when disabled"
            );
            d.run_until("the working tree to be clean", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read restored file"),
                "bee\n"
            );
        },
    );
}

#[test]
fn e2e_settings_choose_how_the_date_column_writes_day_and_time() {
    run_isolated!(
        "e2e_settings_choose_how_the_date_column_writes_day_and_time",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let head_date = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| r.rows.iter().find(|row| row.date > 0))
                .map(|row| row.date)
                .expect("a commit in the graph");
            let local = chrono::DateTime::from_timestamp(head_date, 0)
                .expect("commit time")
                .with_timezone(&chrono::Local);
            // A new installation shows the day and the 24-hour time.
            let expected = local.format("%Y-%m-%d %H:%M").to_string();
            assert!(
                d.texts.iter().any(|hit| hit.text == expected),
                "the Date column shows `{expected}`"
            );

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Graph View");
            d.click_label("dd/mm/yyyy");
            d.click_label("12-hour (hh:mm AM/PM)");
            assert_eq!(d.app.config.graph_date_format, "dd/mm/yyyy");
            assert_eq!(d.app.config.graph_time_format, "12h");
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.active_tab, AppTab::Graph);

            d.settle();
            let expected = local.format("%d/%m/%Y %I:%M %p").to_string();
            assert!(
                d.texts.iter().any(|hit| hit.text == expected),
                "the Date column shows `{expected}`"
            );
        },
    );
}

/// At the window a new installation opens with (1280×820) the Date column is narrower than the
/// day and the time: it cut the time off behind "…" (Windows verification of 2026-12-02). A
/// commit of this year now loses its year instead, an older one its time.
#[test]
fn e2e_a_narrow_date_column_drops_the_year_of_this_years_commits() {
    run_isolated!(
        "e2e_a_narrow_date_column_drops_the_year_of_this_years_commits",
        |area| {
            let repo = fixture_repo(area);
            for (clock, time) in [("24h", "%H:%M"), ("12h", "%I:%M %p")] {
                let config = CtrlGitConfig {
                    graph_time_format: clock.to_string(),
                    ..test_config()
                };
                let mut d = Driver::open_with_config(&repo, config);
                let head_date = d
                    .app
                    .repo_state
                    .as_ref()
                    .and_then(|r| r.rows.iter().find(|row| row.date > 0))
                    .map(|row| row.date)
                    .expect("a commit in the graph");
                let local = chrono::DateTime::from_timestamp(head_date, 0)
                    .expect("commit time")
                    .with_timezone(&chrono::Local);
                // The panels the window opens with leave the graph less room than here:
                // narrowing the window, the column goes from the whole date to the short ones,
                // then away, and never shows the date cut.
                let whole = local.format(&format!("%Y-%m-%d {time}")).to_string();
                let short = local.format(&format!("%m-%d {time}")).to_string();
                let day = local.format("%m-%d").to_string();
                let month = local.format("%m-").to_string();
                let mut short_seen = false;
                for width in (900..=1280).rev().step_by(10) {
                    d.viewport = vec2(width as f32, 760.0);
                    d.settle();
                    for hit in d
                        .texts
                        .iter()
                        .filter(|hit| hit.text.contains(&month) || hit.text.contains(&day))
                    {
                        assert!(
                            !hit.text.contains('\u{2026}'),
                            "{clock} at {width}: the Date column cut to `{}`",
                            hit.text
                        );
                        if hit.text.contains(&day) {
                            assert!(
                                hit.text == whole || hit.text == short || hit.text == day,
                                "{clock} at {width}: the Date column shows `{}`",
                                hit.text
                            );
                        }
                        short_seen |= hit.text == short || hit.text == day;
                    }
                }
                assert!(
                    short_seen,
                    "{clock}: the narrow Date column never showed `{short}`"
                );
                // Wide again, the year and the time.
                d.viewport = vec2(1920.0, 1080.0);
                d.settle();
                assert!(
                    d.texts.iter().any(|hit| hit.text == whole),
                    "{clock}: the wide Date column shows `{whole}`"
                );
            }
        },
    );
}

#[test]
fn e2e_commits_show_their_author_avatar_and_settings_turn_it_off() {
    run_isolated!(
        "e2e_commits_show_their_author_avatar_and_settings_turn_it_off",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            // "CtrlGit UI E2E": tests are offline, so the nodes show the initials.
            let initials_shown = |d: &Driver| d.texts.iter().any(|hit| hit.text == "CE");
            assert!(d.app.graph_state.show_avatars);
            assert!(
                initials_shown(&d),
                "a commit node shows its author's initials"
            );

            // With the author's picture on Gravatar, it replaces the initials.
            let email = "ui-e2e@example.invalid";
            let url = ctrlgit_core::avatars::picture_url(email);
            let picture = {
                let image = image::RgbImage::from_pixel(64, 64, image::Rgb([30, 120, 220]));
                let mut bytes = std::io::Cursor::new(Vec::new());
                image
                    .write_to(&mut bytes, image::ImageFormat::Png)
                    .expect("encode png");
                bytes.into_inner()
            };
            crate::avatars::start_for_test(
                &d.ctx,
                std::sync::Arc::new(move |jobs: &[(String, PathBuf)], _: &str| {
                    jobs.iter()
                        .map(|(asked, file)| {
                            if Some(asked) == url.as_ref() {
                                fs::write(file, &picture).expect("write the download");
                                ctrlgit_core::avatars::Download::Saved
                            } else {
                                ctrlgit_core::avatars::Download::Missing
                            }
                        })
                        .collect()
                }),
                ctrlgit_core::avatars::cache_dir(),
            );
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while crate::avatars::picture(email).is_none() && std::time::Instant::now() < deadline {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(
                crate::avatars::picture(email).is_some(),
                "the picture arrived"
            );
            d.settle();
            assert!(
                !initials_shown(&d),
                "the picture is drawn instead of the initials"
            );

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("\u{E30C} Filter settings...");
            d.type_text("gravatar");
            d.click_label("Avatars in the graph");
            assert!(!d.app.config.graph_avatars);
            d.click_label("Download profile pictures");
            assert!(!d.app.config.avatars_download);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(!d.app.graph_state.show_avatars, "plain dots again");
            assert!(
                crate::avatars::picture(email).is_none(),
                "no pictures while downloads are off"
            );
        },
    );
}

#[test]
fn e2e_the_interface_font_size_is_set_apart_from_the_code() {
    run_isolated!(
        "e2e_the_interface_font_size_is_set_apart_from_the_code",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let toolbar_label = |d: &Driver| text_rect(d, "Changes").height();
            let before = toolbar_label(&d);

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Appearance");
            assert!(
                d.texts.iter().any(|t| t.text == "Interface Font Size"),
                "the row is in Appearance"
            );
            assert_eq!(d.app.config.ui_font_size, 16.0);
            // What the slider sets, and saves.
            d.app.config.ui_font_size = 20.0;
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            assert!(toolbar_label(&d) > before + 1.0, "the interface text grows");
            assert_eq!(crate::theme::font_body().size, 20.0);
            let body = d.ctx.global_style().text_styles[&egui::TextStyle::Body].size;
            assert_eq!(body, 20.0, "egui's own text styles too");
            assert_eq!(
                crate::theme::editor_font_size(),
                d.app.config.editor_font_size,
                "the code keeps its size"
            );
        },
    );
}

/// Each page of Settings opens at its top, not where the page shown before was scrolled to;
/// so does a page come back to.
#[test]
fn e2e_a_settings_page_opens_at_its_top() {
    run_isolated!("e2e_a_settings_page_opens_at_its_top", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let theme_shown = |d: &Driver| {
            d.texts
                .iter()
                .any(|hit| hit.text == "Theme" && hit.clip.contains(hit.center))
        };
        d.key(Key::Comma, Modifiers::CTRL);
        d.click_label("Appearance");
        d.settle();
        assert!(theme_shown(&d), "the page's first card");

        let body = pos2(d.viewport.x * 0.7, d.viewport.y * 0.6);
        d.step(vec![Event::PointerMoved(body)]);
        for _ in 0..10 {
            d.step(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -400.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }]);
        }
        d.settle();
        assert!(!theme_shown(&d), "scrolled down");

        d.click_label("General");
        d.settle();
        d.click_label("Appearance");
        d.settle();
        assert!(theme_shown(&d), "back at the top");
    });
}

#[test]
fn e2e_settings_pick_a_theme_and_customize_its_colors() {
    run_isolated!(
        "e2e_settings_pick_a_theme_and_customize_its_colors",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let dracula = crate::theme::preset("dracula").expect("preset").colors;

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Appearance");
            d.click_label("Dracula");
            d.settle();
            assert_eq!(d.app.config.ui_theme, "dracula");
            assert_eq!(crate::theme::bg_primary(), dracula.bg_primary);
            assert_eq!(d.ctx.global_style().visuals.panel_fill, dracula.bg_primary);
            assert_eq!(
                ctrlgit_core::config::load_config().ui_theme,
                "dracula",
                "saved"
            );

            d.click_label("Customize Dracula");
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_ID);
            assert_eq!(
                crate::theme::resolve_theme("custom", &d.app.config.custom_theme_colors),
                dracula,
                "the custom theme starts from the preset"
            );

            d.click_label("Accent hex");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("#ff8800");
            assert_eq!(d.app.config.custom_theme_colors["accent"], "#ff8800");
            assert_eq!(
                crate::theme::accent(),
                egui::Color32::from_rgb(0xff, 0x88, 0x00)
            );
            assert_eq!(
                crate::theme::bg_primary(),
                dracula.bg_primary,
                "other colors kept"
            );

            d.click_label("Dark+");
            d.settle();
            assert_eq!(crate::theme::accent(), crate::theme::DARK_PLUS.accent);
            assert_eq!(
                d.app.config.custom_theme_colors["accent"], "#ff8800",
                "the custom colors are kept for later"
            );
        },
    );
}

#[test]
fn e2e_settings_three_theme_slots_and_export_import_portability() {
    run_isolated!(
        "e2e_settings_three_theme_slots_and_export_import_portability",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let nord = crate::theme::preset("nord").expect("preset").colors;

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Appearance");

            // Select Nord and save it into Custom 2
            d.click_label("Nord");
            d.settle();
            d.click_label("Save to Custom 2");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            assert_eq!(crate::theme::bg_primary(), nord.bg_primary);

            // Customize Accent in Custom 2, give the slot a custom name, and copy to Custom 3
            d.click_label("Custom theme slot name");
            d.type_text("Aurora Nord");
            assert_eq!(d.app.config.custom_theme_2["name"], "Aurora Nord");

            d.click_label("Accent hex");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("#12ab34");
            assert_eq!(d.app.config.custom_theme_2["accent"], "#12ab34");
            assert_eq!(
                d.app.config.custom_theme_2["name"], "Aurora Nord",
                "editing colors keeps the slot's custom name"
            );
            assert_eq!(
                crate::theme::accent(),
                egui::Color32::from_rgb(0x12, 0xab, 0x34)
            );

            d.click_label("Copy → Custom 3");
            d.settle();
            assert_eq!(d.app.config.custom_theme_3["accent"], "#12ab34");

            // Switch to Custom 3 via the slot switcher and tweak its accent
            d.click_label("Custom 3");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_3_ID);
            d.click_label("Accent hex");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("#ee5522");
            assert_eq!(d.app.config.custom_theme_3["accent"], "#ee5522");
            assert_eq!(
                crate::theme::accent(),
                egui::Color32::from_rgb(0xee, 0x55, 0x22)
            );

            // Switch back to Custom 2 ("Aurora Nord")
            d.click_label("Aurora Nord");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            assert_eq!(
                crate::theme::accent(),
                egui::Color32::from_rgb(0x12, 0xab, 0x34)
            );

            // Verify clicking the Export / Import buttons requests the OS file dialogs
            let dialogs_before = crate::dialog::DIALOGS_REQUESTED.with(|c| c.get());
            d.click_label("\u{EE52} Export…");
            assert_eq!(
                crate::dialog::DIALOGS_REQUESTED.with(|c| c.get()),
                dialogs_before + 1
            );
            d.click_label("\u{E010} Import…");
            assert_eq!(
                crate::dialog::DIALOGS_REQUESTED.with(|c| c.get()),
                dialogs_before + 2
            );

            // Export full settings to a file
            let export_path = area.join("exported-settings.json");
            d.app
                .export_settings_pick_tx
                .send(export_path.clone())
                .unwrap();
            d.settle();
            assert!(export_path.exists(), "settings file exported");

            // Reset to defaults, then import the exported settings file. The reset asks first,
            // and keeps what belongs to the repositories (docs/reviews/CODE_REVIEW_2026-11.md, 5.5).
            d.app.config.repo_groups = vec![ctrlgit_core::config::RepoGroup {
                name: "Work".into(),
                repos: vec![repo.to_string_lossy().into_owned()],
            }];
            d.app.config.trusted_repositories = vec!["trusted-key".into()];
            d.app.config.recent_repos = vec![repo.to_string_lossy().into_owned()];
            let recent = d.app.config.recent_repos.clone();
            d.click_label("\u{E038} Reset Defaults");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            d.click_label("Cancel");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            assert!(!d.app.settings_state.confirm_reset);
            d.click_label("\u{E038} Reset Defaults");
            d.click_label("Reset preferences");
            d.settle();
            assert_eq!(d.app.config.recent_repos, recent);
            assert_eq!(d.app.config.repo_groups.len(), 1);
            assert_eq!(d.app.config.trusted_repositories, ["trusted-key"]);
            assert_eq!(d.app.config.ui_theme, "dark-plus");
            assert!(d.app.config.custom_theme_2.is_empty());

            d.app
                .import_settings_pick_tx
                .send(export_path.clone())
                .unwrap();
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            assert_eq!(d.app.config.custom_theme_2["name"], "Aurora Nord");
            assert_eq!(d.app.config.custom_theme_2["accent"], "#12ab34");
            assert_eq!(d.app.config.custom_theme_3["accent"], "#ee5522");
            assert_eq!(
                crate::theme::accent(),
                egui::Color32::from_rgb(0x12, 0xab, 0x34)
            );
        },
    );
}

#[test]
fn e2e_settings_turn_off_the_built_in_reader() {
    run_isolated!("e2e_settings_turn_off_the_built_in_reader", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        assert!(ctrlgit_core::git::inproc::enabled());

        d.key(Key::Comma, Modifiers::CTRL);
        d.click_label("Git only");
        assert!(!d.app.config.git_in_process_reads);
        d.settle();
        assert!(
            !ctrlgit_core::git::inproc::enabled(),
            "reads go through git once the setting is off"
        );

        d.click_label("Built-in fast reader (gitoxide) + git");
        d.settle();
        assert!(d.app.config.git_in_process_reads);
        assert!(ctrlgit_core::git::inproc::enabled());
    });
}

#[test]
fn e2e_settings_choose_a_custom_git_executable() {
    run_isolated!("e2e_settings_choose_a_custom_git_executable", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let system_git = ctrlgit_core::git::exec::find_system_git().expect("git on PATH");

        d.key(Key::Comma, Modifiers::CTRL);
        assert!(!d.app.config.git_use_custom_executable);
        assert!(d.has(&format!("Will run {}", system_git.display())));

        d.click_label("Custom");
        assert!(d.app.config.git_use_custom_executable);
        d.settle();
        assert!(d.has("No path yet: the git on PATH is used"));
        assert_eq!(
            ctrlgit_core::git::exec::find_git().expect("git"),
            system_git
        );

        // What the Browse… dialog sends back.
        let missing = area.join("no-such-git");
        d.app.git_executable_pick_tx.send(missing.clone()).unwrap();
        d.settle();
        assert_eq!(d.app.config.git_executable_path, missing.to_string_lossy());
        assert_eq!(
            d.app.settings_state.git_executable_input,
            missing.to_string_lossy()
        );
        assert_eq!(
            ctrlgit_core::config::load_config().git_executable_path,
            missing.to_string_lossy(),
            "saved"
        );
        assert!(d.has("No file at this path: git commands will fail"));
        assert_eq!(ctrlgit_core::git::exec::find_git().expect("git"), missing);
        assert!(
            ctrlgit_core::git_exec(&repo, &["status"]).is_err(),
            "git commands run the chosen executable"
        );

        d.click_label("System git (PATH)");
        d.settle();
        assert!(!d.app.config.git_use_custom_executable);
        assert_eq!(
            d.app.config.git_executable_path,
            missing.to_string_lossy(),
            "kept for later"
        );
        assert_eq!(
            ctrlgit_core::git::exec::find_git().expect("git"),
            system_git
        );
        assert!(ctrlgit_core::git_exec(&repo, &["status"]).is_ok());
    });
}

#[test]
fn e2e_settings_a_custom_git_path_is_used_once_confirmed() {
    run_isolated!(
        "e2e_settings_a_custom_git_path_is_used_once_confirmed",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let system_git = ctrlgit_core::git::exec::find_system_git().expect("git on PATH");

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Custom");
            d.settle();
            d.click_label(if cfg!(windows) {
                r"C:\Program Files\Git\cmd\git.exe"
            } else {
                "/usr/local/bin/git"
            });
            let typed = system_git.to_string_lossy().to_string();
            let (partial, rest) = typed.split_at(typed.len() / 2);
            d.type_text(partial);
            d.settle();
            assert_eq!(d.app.settings_state.git_executable_input, partial);
            assert_eq!(d.app.config.git_executable_path, "", "not used while typed");
            assert_eq!(
                ctrlgit_core::git::exec::find_git().expect("git"),
                system_git
            );
            assert_eq!(
                ctrlgit_core::config::load_config().git_executable_path,
                "",
                "not saved"
            );

            d.type_text(rest);
            d.settle();
            assert!(
                d.has(&format!("Press Enter to run {typed}")),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.app.config.git_executable_path, "");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(d.app.config.git_executable_path, typed);
            assert_eq!(
                ctrlgit_core::config::load_config().git_executable_path,
                typed,
                "saved"
            );
            assert_eq!(
                ctrlgit_core::git::exec::find_git().expect("git"),
                system_git
            );
            assert!(
                d.has(&format!("Will run {typed}")),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

/// Menus, dialogs and Settings with very long names: nothing in them is drawn over other text of
/// theirs or squeezed into a narrow column.
#[test]
fn e2e_menus_dialogs_and_settings_survive_very_long_names() {
    run_isolated!(
        "e2e_menus_dialogs_and_settings_survive_very_long_names",
        |area| {
            let repo = long_names_repo(area);
            // Outside any folder, so its row is listed directly under LOCAL, and with a commit of
            // its own, so deleting it asks for confirmation instead of running at once.
            let hotfix =
                "EVIVCU_D010_00_0_hotfix_for_the_customer_escalation_with_a_very_long_name";
            let tree = git_stdout(&repo, &["rev-parse", "main^{tree}"])
                .trim()
                .to_string();
            let commit = Command::new("git")
                .args([
                    "commit-tree",
                    &tree,
                    "-p",
                    "main",
                    "-m",
                    "Hotfix for the customer escalation",
                ])
                .current_dir(&repo)
                .output()
                .expect("create the hotfix commit");
            let commit = String::from_utf8_lossy(&commit.stdout).trim().to_string();
            git(&repo, &["branch", hotfix, &commit]);
            let fix_short = git_stdout(&repo, &["rev-parse", "--short=7", LONG_BRANCH])
                .trim()
                .to_string();
            let mut problems = Vec::new();
            for size in [vec2(1440.0, 900.0), vec2(1100.0, 760.0), vec2(860.0, 600.0)] {
                let mut d = Driver::open_with(&repo, |app| app.sidebar_state.branches_open = true);
                d.viewport = size;
                d.settle();
                let tag = |what: &str| format!("[{}x{} {what}]", size.x, size.y);
                let mut overlay = |d: &mut Driver, what: &str, open: &dyn Fn(&mut Driver)| {
                    // Otherwise background text that is still loading counts as part of the overlay.
                    // A file's or a commit's menu looks the diff tool up once, on a thread, with
                    // a `git config` the console counts: done first, it can't move the status
                    // bar's text under the menu.
                    let _ = crate::external_editor::diff_tool_state(&d.ctx);
                    crate::tool_probe::settle();
                    d.settle_until_still();
                    let before = d.texts.clone();
                    open(d);
                    d.settle_until_still();
                    for problem in d.overlay_problems(&before) {
                        problems.push(format!("{} {problem}", tag(what)));
                    }
                };

                let branch_row = format!("Local branch {hotfix}");
                overlay(&mut d, "branch menu", &|d| {
                    d.context_click_label(&branch_row)
                });
                overlay(&mut d, "rename dialog", &|d| {
                    d.click_label("\u{E3B4} Rename Branch...")
                });
                d.click_label("Cancel");
                d.settle();
                assert!(d.app.prompt_modal.is_none(), "the rename dialog closes");
                overlay(&mut d, "branch menu again", &|d| {
                    d.context_click_label(&branch_row)
                });
                overlay(&mut d, "delete dialog", &|d| {
                    d.click_label("\u{E4A6} Delete Branch...");
                    d.click_label("Delete branch");
                    // `git branch -d` runs in the background and refuses; the dialog follows.
                    d.run_until("the delete dialog", |app| {
                        matches!(
                            app.prompt_modal,
                            Some(PromptModal::DeleteBranchConfirm { .. })
                        )
                    });
                });
                d.click_label("Cancel (Esc)");
                d.settle();
                assert!(d.app.prompt_modal.is_none(), "the delete dialog closes");
                overlay(&mut d, "commit menu", &|d| {
                    let pos = d
                        .commit_row(&fix_short, "Hotfix for the customer escalation")
                        .expect("commit row visible");
                    d.click_with(pos, PointerButton::Secondary);
                });
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();

                d.key(Key::Comma, Modifiers::CTRL);
                for category in [
                    "General",
                    "Git & Identity",
                    "Diff & Blame",
                    "Editor & Line Endings",
                ] {
                    d.click_label(category);
                    d.settle();
                    for problem in d.layout_problems() {
                        problems.push(format!(
                            "{} {problem}",
                            tag(&format!("settings {category}"))
                        ));
                    }
                }
                // A self-hosted server with a very long URL, and the sentence of a failed test.
                d.app.config.integrations.custom_hosts = vec![ctrlgit_core::config::ForgeAccountConfig {
                    host: "https://azure-devops-server-of-the-customer-escalation.corp.example.internal:8443/tfs".to_string(),
                    kind: Some(ctrlgit_core::hosting::HostingKind::AzureDevOpsServer),
                    collection: "DefaultCollection".to_string(),
                    token: "pat".to_string(),
                    ..ctrlgit_core::config::ForgeAccountConfig::default()
                }];
                d.app.settings_state.forge_active_tab = crate::settings::ForgeTab::Custom;
                d.app.settings_state.forge_test_target =
                    Some(crate::settings::ForgeTestTarget::Server(0));
                d.app.settings_state.forge_test_status = Some(Err(
                    "Azure DevOps Server: not found (HTTP 404) at https://azure-devops-server-of-the-customer-escalation.corp.example.internal:8443/tfs/DefaultCollection/_apis/connectionData. Check the server URL, the organization or collection.".to_string(),
                ));
                d.click_label("Cloud & Forge Integrations");
                d.settle();
                assert!(d.has("Self-hosted Servers"), "{:?}", d.visible_labels());
                for problem in d.layout_problems() {
                    problems.push(format!("{} {problem}", tag("settings self-hosted servers")));
                }
            }
            problems.dedup();
            assert!(
                problems.is_empty(),
                "{} layout problems:\n{}",
                problems.len(),
                problems.join("\n")
            );
        },
    );
}

/// The Settings gear sits left of the panel toggles in the title bar, and the zoom left of the
/// Terminal button in the status bar.
#[test]
fn e2e_status_bar_zoom_controls_adjust_and_persist_zoom() {
    run_isolated!(
        "e2e_status_bar_zoom_controls_adjust_and_persist_zoom",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();

            use crate::keys::Shortcut;
            let zoom_in_label = Shortcut::ZoomIn.hint("Zoom In");
            let zoom_out_label = Shortcut::ZoomOut.hint("Zoom Out");
            let zoom_out = d.target(&zoom_out_label).expect("Zoom Out button");
            let zoom_pct = d.target("100%").expect("100% zoom indicator");
            let zoom_in = d.target(&zoom_in_label).expect("Zoom In button");
            // The status bar's Terminal, not the action bar's above the graph.
            let terminal = d
                .widget_matches("Terminal")
                .iter()
                .map(|w| w.center)
                .max_by(|a, b| a.y.total_cmp(&b.y))
                .expect("Terminal button");
            let gear = d
                .target(&Shortcut::Settings.hint("Settings"))
                .expect("Settings gear");
            let sidebar_btn = d
                .target(&Shortcut::ToggleSidebar.hint("Hide Left Sidebar"))
                .expect("Left sidebar toggle");
            let inspector_btn = d
                .target(&Shortcut::ToggleInspector.hint("Hide Inspector Panel"))
                .expect("Inspector toggle");

            assert!(
                zoom_out.x < zoom_pct.x
                    && zoom_pct.x < zoom_in.x
                    && zoom_in.x < terminal.x
                    && [zoom_out.y, zoom_pct.y, zoom_in.y]
                        .iter()
                        .all(|y| (y - terminal.y).abs() < 2.0),
                "the zoom sits left of Terminal in the status bar: out={zoom_out:?}, pct={zoom_pct:?}, in={zoom_in:?}, terminal={terminal:?}"
            );
            assert!(
                gear.x < sidebar_btn.x
                    && sidebar_btn.x < inspector_btn.x
                    && (gear.y - sidebar_btn.y).abs() < 2.0
                    && gear.y < zoom_in.y,
                "the gear sits left of the panel toggles in the title bar: gear={gear:?}, sb={sidebar_btn:?}, insp={inspector_btn:?}"
            );

            // 100% is the window scaled by the base, 110%.
            assert!((d.ctx.zoom_factor() - ctrlgit_core::config::UI_ZOOM_BASE).abs() < 0.005);

            d.click_label(&zoom_in_label);
            d.settle();
            assert!((d.app.config.ui_zoom_factor - 1.1).abs() < 0.005);
            assert!((d.ctx.zoom_factor() - 1.1 * ctrlgit_core::config::UI_ZOOM_BASE).abs() < 0.005);
            assert!(d.has("110%"));

            let saved = ctrlgit_core::config::load_config();
            assert!(
                (saved.ui_zoom_factor - 1.1).abs() < 0.005,
                "zoom factor is saved to config.json: {}",
                saved.ui_zoom_factor
            );

            let mut restarted = Driver::open_with_config(&repo, saved);
            restarted.settle();
            assert!(
                (restarted.ctx.zoom_factor() - 1.1 * ctrlgit_core::config::UI_ZOOM_BASE).abs()
                    < 0.005
            );
            assert!(restarted.has("110%"));

            restarted.click_label(&zoom_out_label);
            restarted.settle();
            restarted.click_label(&zoom_out_label);
            restarted.settle();
            assert!((restarted.app.config.ui_zoom_factor - 0.9).abs() < 0.005);
            assert!(restarted.has("90%"));

            restarted.click_label("Reset Zoom");
            restarted.settle();
            assert!((restarted.app.config.ui_zoom_factor - 1.0).abs() < 0.005);
            assert!(restarted.has("100%"));
            let reset_saved = ctrlgit_core::config::load_config();
            assert!((reset_saved.ui_zoom_factor - 1.0).abs() < 0.005);

            // The keyboard steps the same 10%, and Ctrl+0 comes back to 100%.
            restarted.key(Key::Equals, Modifiers::CTRL);
            assert!((restarted.app.config.ui_zoom_factor - 1.1).abs() < 0.005);
            assert!(restarted.has("110%"));
            restarted.key(Key::Minus, Modifiers::CTRL);
            restarted.key(Key::Minus, Modifiers::CTRL);
            assert!((restarted.app.config.ui_zoom_factor - 0.9).abs() < 0.005);
            restarted.key(Key::Num0, Modifiers::CTRL);
            assert!((restarted.app.config.ui_zoom_factor - 1.0).abs() < 0.005);
            assert!(
                (restarted.ctx.zoom_factor() - ctrlgit_core::config::UI_ZOOM_BASE).abs() < 0.005
            );
        },
    );
}

/// Tree or Path is chosen in any list or in Settings, and stays after a restart.
#[test]
fn e2e_the_file_list_view_is_a_setting_kept_after_a_restart() {
    run_isolated!(
        "e2e_the_file_list_view_is_a_setting_kept_after_a_restart",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert_eq!(d.toggled("Tree View"), Some(true));
            d.click_label("Path View");
            assert!(!d.app.config.files_tree_view);
            assert!(!d.app.inspector_state.tree_mode);
            assert!(
                !ctrlgit_core::config::load_config().files_tree_view,
                "saved"
            );

            let mut restarted =
                Driver::open_with_config(&repo, ctrlgit_core::config::load_config());
            assert_eq!(restarted.toggled("Path View"), Some(true));

            // Settings changes it too, and the lists follow.
            restarted.key(Key::Comma, Modifiers::CTRL);
            restarted.click_label("\u{E30C} Filter settings...");
            restarted.type_text("file list");
            restarted.settle();
            restarted.click_label("Tree");
            assert!(restarted.app.config.files_tree_view);
            restarted.key(Key::Escape, Modifiers::NONE);
            restarted.settle();
            assert!(restarted.app.inspector_state.tree_mode);
            assert!(ctrlgit_core::config::load_config().files_tree_view, "saved");
        },
    );
}

#[test]
fn e2e_the_identity_applied_from_settings_says_when_git_refuses_it() {
    run_isolated!(
        "e2e_the_identity_applied_from_settings_says_when_git_refuses_it",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Git & Identity");
            d.app.settings_state.git_name_input = "Someone Else".to_string();
            let applied = |d: &mut Driver| {
                d.app.settings_state.feedback_message = None;
                d.click_label("Apply to Current Repository");
                d.run_until("the identity to be written", |app| {
                    app.local_jobs_pending == 0 && app.settings_state.feedback_message.is_some()
                });
                d.app
                    .settings_state
                    .feedback_message
                    .clone()
                    .expect("a message")
                    .0
            };

            // Another git holds the configuration: git refuses, and the page says so.
            let lock = repo.join(".git/config.lock");
            fs::write(&lock, "").expect("lock the config");
            let message = applied(&mut d);
            assert!(
                message.starts_with("Could not set the git identity"),
                "{message}"
            );
            assert_eq!(
                git_stdout(&repo, &["config", "user.name"]).trim(),
                "CtrlGit UI E2E"
            );

            fs::remove_file(&lock).expect("unlock the config");
            let message = applied(&mut d);
            assert_eq!(message, "Updated the repository's git identity");
            assert_eq!(
                git_stdout(&repo, &["config", "user.name"]).trim(),
                "Someone Else"
            );
        },
    );
}

/// A search of the settings that finds nothing says so and offers the way back.
#[test]
fn e2e_a_settings_search_without_results_says_so() {
    run_isolated!("e2e_a_settings_search_without_results_says_so", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.key(Key::Comma, Modifiers::CTRL);
        d.click_label("\u{E30C} Filter settings...");
        d.type_text("font");
        assert!(!d.has("No setting matches"), "a search with results");

        d.key(Key::A, Modifiers::COMMAND);
        d.type_text("zzqqxx");
        assert!(d.has("No setting matches"), "{:?}", d.visible_labels());
        assert_eq!(d.layout_problems(), Vec::<String>::new());

        d.click_label("Clear Search");
        assert!(d.app.settings_state.search_query.is_empty());
        assert!(!d.has("No setting matches"));
    });
}

/// The search finds a setting by the words of its row, not only by its card's keywords, and
/// a card found by the words of its rows alone shows only those rows.
#[test]
fn e2e_a_settings_search_finds_rows_by_their_words_and_shows_only_them() {
    run_isolated!(
        "e2e_a_settings_search_finds_rows_by_their_words_and_shows_only_them",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("\u{E30C} Filter settings...");
            d.type_text("file views");
            d.settle();
            assert!(
                d.has("Hide Left Sidebar in File Views"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                !d.has("Show Left Sidebar"),
                "the card's other rows step aside: {:?}",
                d.visible_labels()
            );
            assert!(!d.has("Interface Font Size"));
            assert_eq!(d.layout_problems(), Vec::<String>::new());

            // A search of the card's own words still shows all of it.
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("sidebar");
            d.settle();
            assert!(d.has("Show Left Sidebar"), "{:?}", d.visible_labels());
            assert!(d.has("Hide Left Sidebar in File Views"));

            // No search: every row again.
            d.click_label("Clear filter");
            d.settle();
            d.click_label("Appearance");
            d.settle();
            assert!(d.has("Interface Font Size"));
        },
    );
}

/// Review 2026-11-18, B15 (Matteo, 2026-11-18: it takes effect at once): *Sign every commit* is a
/// switch like the others, so switching it writes `commit.gpgSign` in the repository open, with
/// no *Apply*, and the commit box's *Sign* follows it.
#[test]
fn flowc_the_sign_every_commit_switch_takes_effect_like_the_other_switches() {
    run_isolated!(
        "flowc_the_sign_every_commit_switch_takes_effect_like_the_other_switches",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app
                .execute_palette_command(crate::modals::PaletteCommand::OpenIdentitySettings);
            d.app.settings_state.search_query = "signing".into();
            d.settle();
            d.click_label("Sign every commit");
            d.run_until("commit.gpgSign to be read back on", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.identity.sign_commits)
            });
            assert_eq!(
                git_stdout(&repo, &["config", "--local", "commit.gpgsign"]).trim(),
                "true"
            );
            d.click_label("Sign every commit");
            d.run_until("commit.gpgSign to be read back off", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| !repo.identity.sign_commits)
            });
            assert_eq!(
                git_stdout(&repo, &["config", "--local", "commit.gpgsign"]).trim(),
                "false"
            );
            assert!(!d.app.settings_state.sign_commits_input);
            assert!(d.has("commit.gpgSign, written in this repository when switched. Off: a commit is signed only when Sign is ticked beside the commit button"));
        }
    );
}

/// The hex fields of a custom theme show their whole value at every interface font size and
/// window width: a fixed width cut the last digit with a larger font ("#cca70", seen in the real
/// window, 24/11/2026), and the colors' names, never shortened, ran under the next column.
#[test]
fn e2e_custom_theme_hex_fields_show_their_whole_value() {
    run_isolated!(
        "e2e_custom_theme_hex_fields_show_their_whole_value",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Appearance");
            d.click_label("Dracula");
            d.click_label("Customize Dracula");
            let low = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.start();
            let high = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            for (width, size) in [800.0, 1024.0, 1280.0, 1440.0]
                .into_iter()
                .flat_map(|w| [low, 16.0, high].map(|s| (w, s)))
            {
                d.viewport = vec2(width, 2400.0);
                d.app.config.ui_font_size = size;
                crate::theme::set_ui_font_size(&d.ctx, size);
                d.settle();
                let hex: Vec<&TextHit> = d
                    .texts
                    .iter()
                    .filter(|t| {
                        t.text.len() == 7
                            && t.text.starts_with('#')
                            && t.text[1..].chars().all(|c| c.is_ascii_hexdigit())
                            && t.clip.intersects(t.rect)
                    })
                    .collect();
                assert!(
                    hex.len() >= 5,
                    "hex fields shown {width} wide at {size} px: {}",
                    hex.len()
                );
                // Nor does a color's name run under the next column's swatch, or the last
                // column widen the page past the window ("Title bar, status bar anc", the
                // values of the sliders below cut at the right, seen 24/11/2026).
                let problems = d.layout_problems();
                assert!(
                    problems.is_empty(),
                    "{width} wide, at {size} px: {problems:#?}"
                );
                let past: Vec<&str> = d
                    .texts
                    .iter()
                    .filter(|t| t.clip.intersects(t.rect) && t.rect.right() > width + 0.5)
                    .map(|t| t.text.as_str())
                    .collect();
                assert!(
                    past.is_empty(),
                    "{width} wide, at {size} px, past the window's right edge: {past:?}"
                );
                for t in hex {
                    assert!(
                        t.rect.right() <= t.clip.right() + 0.5,
                        "{width} wide, at {size} px `{}` is cut: text ends at {}, its field at {}",
                        t.text,
                        t.rect.right(),
                        t.clip.right()
                    );
                }
            }
        }
    );
}

/// Every page of Settings fits the narrowest window at every interface font size: nothing past
/// the right edge (text or control), no text over other text, and no control dropped far below
/// its row. The rows with a slider kept 220 px for the slider and its value, too little at 22 px:
/// the page grew past the window and *Panel Sizing & Dimensions*' subtitle and values were cut
/// (24/11/2026); a control put below its text was then centred in the whole height left,
/// a screen below (counter-review of the same day).
#[test]
fn e2e_every_settings_page_fits_the_narrowest_window() {
    run_isolated!(
        "e2e_every_settings_page_fits_the_narrowest_window",
        |area| {
            // Rows drawn only with some state: a server ssh trusts (a long name), a link rule,
            // an AI provider that asks for a key.
            let ssh_dir = area.join(".ssh");
            fs::create_dir_all(&ssh_dir).unwrap();
            fs::write(
                ssh_dir.join("known_hosts"),
                format!(
                    "git.platform-team.internal.example.com,10.120.33.4 {}\n",
                    super::ssh::GITHUB_KEY
                ),
            )
            .unwrap();
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app
                .config
                .forge_autolinks
                .push(ctrlgit_core::autolinks::AutolinkRule {
                    prefix: "PLATFORM-".into(),
                    url: "https://jira.platform-team.example.com/browse/PLATFORM-<num>".into(),
                });
            d.app.config.ai.provider = ctrlgit_core::ai::AiProvider::OpenAi;
            d.key(Key::Comma, Modifiers::CTRL);
            let low = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.start();
            let high = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            // The window's minimum, 800 px, in points at the default zoom (100% is
            // `UI_ZOOM_BASE` points per pixel). Zoomed in as well, the narrowest window leaves the
            // pages too little room beside the categories: in docs/ROADMAP.md.
            let widths = [800.0 / ctrlgit_core::config::UI_ZOOM_BASE];
            // Below the title bar and its menus, which are not part of Settings.
            let top = 40.0;
            // Above what is pinned to the bottom of the window: the status bar, and the
            // Export / Import buttons under the categories.
            let bottom_bar = 6000.0 - 260.0;
            let mut found = Vec::new();
            for &page in crate::settings::SettingsCategory::all() {
                for (width, size) in widths
                    .into_iter()
                    .flat_map(|width| [low, 16.0, high].map(|size| (width, size)))
                {
                    // Tall enough to show every row of the longest page.
                    d.viewport = vec2(width, 6000.0);
                    d.app.config.ui_font_size = size;
                    crate::theme::set_ui_font_size(&d.ctx, size);
                    d.app.settings_state.active_category = page;
                    d.settle();
                    if page == crate::settings::SettingsCategory::Ssh {
                        d.run_until("the known hosts to be read", |app| {
                            app.settings_state.ssh.known_hosts.is_some()
                        });
                    }
                    let at = format!("{} {width:.0} wide at {size} px", page.title());
                    let past: Vec<&str> = d
                        .texts
                        .iter()
                        // A value scrolled inside its field is cut by the field, whose clip
                        // ends before the window's edge: not a page wider than the window.
                        .filter(|t| {
                            t.center.y > top
                                && t.clip.intersects(t.rect)
                                && t.rect.right() > width + 0.5
                                && t.clip.right() >= width - 2.0
                        })
                        .map(|t| t.text.as_str())
                        .collect();
                    if !past.is_empty() {
                        found.push(format!("{at}, text past the right edge: {past:?}"));
                    }
                    // A control pushed wholly past the edge draws no text there; its
                    // accessibility node still says where it is. (Containers span the window.)
                    let controls_past: Vec<String> = d
                        .widgets
                        .iter()
                        .filter(|w| {
                            w.center.y > top
                                && w.rect.width() < width * 0.9
                                && w.rect.right() > width + 0.5
                        })
                        .map(|w| format!("{} {:?}", w.label, w.rect.x_range()))
                        .collect();
                    if !controls_past.is_empty() {
                        found.push(format!(
                            "{at}, controls past the right edge: {controls_past:?}"
                        ));
                    }
                    // Nor a field squeezed by what is beside it (the API key's field was 32 px
                    // wide, its text unreadable).
                    let squeezed: Vec<String> = d
                        .widgets
                        .iter()
                        .filter(|w| {
                            matches!(w.role, Role::TextInput | Role::PasswordInput)
                                && w.center.y > top
                                && w.rect.width() < 60.0
                        })
                        .map(|w| format!("{} {:.0} px", w.label, w.rect.width()))
                        .collect();
                    if !squeezed.is_empty() {
                        found.push(format!("{at}, fields too narrow: {squeezed:?}"));
                    }
                    let problems: Vec<String> = d
                        .layout_problems()
                        .into_iter()
                        .filter(|p| {
                            // The title bar's menus are not Settings (checked elsewhere).
                            !p.starts_with("`File`")
                                && !p.starts_with("`Repository`")
                                && !p.starts_with("`View`")
                        })
                        .collect();
                    if !problems.is_empty() {
                        found.push(format!("{at}: {problems:#?}"));
                    }
                    // Rows follow each other: a gap of a screen means something was laid out
                    // in all the height left instead of its own row.
                    let mut rects: Vec<Rect> = d
                        .texts
                        .iter()
                        .filter(|t| {
                            (top..bottom_bar).contains(&t.center.y) && t.clip.intersects(t.rect)
                        })
                        .map(|t| t.rect)
                        .chain(
                            d.widgets
                                .iter()
                                .filter(|w| {
                                    (top..bottom_bar).contains(&w.center.y)
                                        && w.rect.height() < 300.0
                                })
                                .map(|w| w.rect),
                        )
                        .collect();
                    rects.sort_by(|a, b| a.top().total_cmp(&b.top()));
                    let mut bottom = f32::MIN;
                    for rect in rects {
                        if bottom > f32::MIN && rect.top() - bottom > 120.0 {
                            found.push(format!(
                                "{at}: {:.0} px of nothing above y = {:.0}",
                                rect.top() - bottom,
                                rect.top()
                            ));
                        }
                        bottom = bottom.max(rect.bottom());
                    }
                }
            }
            assert!(found.is_empty(), "{}", found.join("\n"));
        }
    );
}

/// Settings → Appearance sets the startup animation's pace or turns it off, and plays it now;
/// while it plays, a key skips it and does nothing else, and the seals take turns.
#[test]
fn e2e_the_startup_animation_is_set_in_appearance_and_a_key_only_skips_it() {
    run_isolated!(
        "e2e_the_startup_animation_is_set_in_appearance_and_a_key_only_skips_it",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert!(d.app.splash.is_none(), "a test's window opens without it");

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("\u{E30C} Filter settings...");
            d.type_text("startup animation");
            d.settle();
            d.click_label("Quick");
            assert_eq!(d.app.config.startup_animation, "quick");
            d.click_label("Off");
            assert_eq!(d.app.config.startup_animation, "off");

            let next = d.app.config.startup_animation_next;
            d.click_label("Play");
            d.settle();
            let splash = d.app.splash.as_ref().expect("Play shows it, even when off");
            assert_eq!(splash.variant(), crate::splash::variant_for(next));
            assert_eq!(
                d.app.config.startup_animation_next,
                crate::splash::next_after(splash.variant()),
                "the next start shows the next seal"
            );
            assert!(
                d.has("Skip the startup animation"),
                "{:?}",
                d.visible_labels()
            );

            // Esc leaves Settings, but not while it is what skips the animation.
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.splash.as_ref().is_some_and(|s| s.is_leaving()));
            assert_eq!(d.app.active_tab, AppTab::Settings);
            d.run_until("the animation faded out", |app| app.splash.is_none());
            assert_eq!(
                d.app.config.startup_animation, "off",
                "Play changes nothing"
            );
        },
    );
}

/// *View: Play Startup Animation* plays the next seal over the window; it ends by itself.
#[test]
fn e2e_the_palette_plays_the_startup_animation() {
    run_isolated!("e2e_the_palette_plays_the_startup_animation", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.app
            .execute_palette_command(crate::modals::PaletteCommand::PlayStartupAnimation);
        d.settle();
        assert_eq!(d.app.splash.as_ref().map(|s| s.variant()), Some(0));
        d.run_until("the animation ended", |app| app.splash.is_none());
        d.app
            .execute_palette_command(crate::modals::PaletteCommand::PlayStartupAnimation);
        assert_eq!(d.app.splash.as_ref().map(|s| s.variant()), Some(1));

        // A dialog opened while it plays is not left under it.
        d.app
            .execute_palette_command(crate::modals::PaletteCommand::CreateBranch);
        d.step(Vec::new());
        assert!(d.app.splash.as_ref().is_none_or(|s| s.is_leaving()));
        d.run_until("the animation gone", |app| app.splash.is_none());
        assert!(d.has("Branch name"), "{:?}", d.visible_labels());
    });
}

/// *Clear Token…* and a server's *Remove…* ask first, in place: a token cleared has to be made
/// again on the service (interface review 0.33, B4).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn account_connect__e2e_clear_token_and_remove_server_ask_first() {
    run_isolated!(
        "account_connect__e2e_clear_token_and_remove_server_ask_first",
        |area| {
            ctrlgit_core::secrets::use_keychain(Box::new(FakeKeychain::default()));
            let repo = fixture_repo(area);
            let mut config = CtrlGitConfig::default();
            config.integrations.github.token = "gh-sample-token".into();
            config
                .integrations
                .custom_hosts
                .push(ctrlgit_core::config::ForgeAccountConfig {
                    host: "git.example.internal".into(),
                    kind: Some(ctrlgit_core::hosting::HostingKind::GitLab),
                    ..ctrlgit_core::config::ForgeAccountConfig::default()
                });
            let mut d = Driver::open_with_config(&repo, config);
            d.app.active_tab = AppTab::Settings;
            d.app.settings_state.active_category = crate::settings::SettingsCategory::Integrations;
            d.run_until("the Git Credential Manager check", |app| {
                app.settings_state.gcm.installed.is_some()
            });
            d.settle();

            d.click_label("\u{E4A6} Clear Token…");
            d.settle();
            assert_eq!(
                d.app.config.integrations.github.token, "gh-sample-token",
                "asked first"
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.starts_with("Clear the saved token? It is not revoked on")),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Clear Token");
            d.settle();
            assert!(d.app.config.integrations.github.token.is_empty());

            d.click_label("Self-hosted servers");
            d.settle();
            d.click_label("\u{E4F6} Remove…");
            d.settle();
            assert_eq!(
                d.app.config.integrations.custom_hosts.len(),
                1,
                "asked first"
            );
            d.click_label("Cancel");
            d.settle();
            assert_eq!(
                d.app.config.integrations.custom_hosts.len(),
                1,
                "Cancel keeps it"
            );
            d.click_label("\u{E4F6} Remove…");
            d.settle();
            d.click_label("Remove Server");
            d.settle();
            assert!(d.app.config.integrations.custom_hosts.is_empty());
        }
    );
}
