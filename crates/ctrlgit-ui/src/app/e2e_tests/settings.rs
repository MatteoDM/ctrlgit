//! Settings, configuration, shortcuts and zoom.

use super::*;

/// **Save to <slot>**, **Copy → <slot>**, *Start from* and **Customize <preset>** wrote over the
/// colors of a custom slot without asking, and they were gone. Over a slot holding colors of its
/// own they now ask in place, *Replace the colors of '<slot>'?*: **Cancel** keeps them,
/// **Replace** writes (the slot's name kept). An empty slot, or one with the same colors, is
/// written without a question.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn settings_theme__replacing_the_colors_of_a_custom_slot_asks_first() {
    run_isolated!(
        "settings_theme__replacing_the_colors_of_a_custom_slot_asks_first",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            let dracula = crate::theme::preset("dracula").expect("preset").colors;
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Appearance");

            // An empty slot: written at once.
            d.click_label("Nord");
            d.settle();
            d.click_label("Save to Custom 2");
            d.settle();
            assert!(!d.has("Replace the colors of 'Custom 2'?"));
            d.click_label("Custom theme slot name");
            d.type_text("Aurora Nord");
            d.click_label("Accent hex");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("#12ab34");
            assert_eq!(d.app.config.custom_theme_2["accent"], "#12ab34");

            // Save to over it: asked, Cancel keeps the colors.
            d.click_label("Dracula");
            d.settle();
            d.click_label("Save to Aurora Nord");
            d.settle();
            assert!(
                d.has("Replace the colors of 'Aurora Nord'? They are kept nowhere else."),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.app.config.custom_theme_2["accent"], "#12ab34");
            assert_eq!(d.app.config.ui_theme, "dracula");
            d.click_label("Cancel");
            d.settle();
            assert!(!d.has("Replace the colors of 'Aurora Nord'? They are kept nowhere else."));
            assert_eq!(d.app.config.custom_theme_2["accent"], "#12ab34");

            // Replace: Dracula's colors, the name kept, the slot chosen.
            d.click_label("Save to Aurora Nord");
            d.settle();
            d.click_label("Replace");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_2_ID);
            assert_eq!(
                d.app.config.custom_theme_2["accent"],
                crate::theme::color_to_hex(dracula.accent)
            );
            assert_eq!(d.app.config.custom_theme_2["name"], "Aurora Nord");

            // Copy → over a slot with other colors, and Start from: asked too.
            d.click_label("Copy → Custom 3");
            d.settle();
            assert!(!d.has("Replace the colors of 'Custom 3'? They are kept nowhere else."));
            d.click_label("Custom 3");
            d.settle();
            d.click_label("Accent hex");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("#ee5522");
            d.click_label("Copy → Aurora Nord");
            d.settle();
            assert!(d.has("Replace the colors of 'Aurora Nord'? They are kept nowhere else."));
            d.click_label("Cancel");
            d.settle();
            d.click_label("Choose a preset…");
            d.settle();
            d.click_label("Nord");
            d.settle();
            assert!(
                d.has("Replace the colors of 'Custom 3'? They are kept nowhere else."),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.app.config.custom_theme_3["accent"], "#ee5522");

            // Asked in place, the question goes with the page: it is not waiting when Settings
            // opens again, nor after another page of Settings.
            let start_from_nord = |d: &mut Driver| {
                d.click_label("Choose a preset…");
                d.settle();
                d.click_label("Nord");
                d.settle();
                assert!(d.has("Replace the colors of 'Custom 3'? They are kept nowhere else."));
            };
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.active_tab, AppTab::Graph);
            d.key(Key::Comma, Modifiers::CTRL);
            d.settle();
            assert!(d.has("Choose a preset…"), "{:?}", d.visible_labels());
            assert!(!d.has("Replace the colors of 'Custom 3'? They are kept nowhere else."));
            start_from_nord(&mut d);
            d.click_label("General");
            d.settle();
            d.click_label("Appearance");
            d.settle();
            assert!(!d.has("Replace the colors of 'Custom 3'? They are kept nowhere else."));
            assert_eq!(d.app.config.custom_theme_3["accent"], "#ee5522");

            // Replace on Start from writes the preset's colors.
            start_from_nord(&mut d);
            d.click_label("Replace");
            d.settle();
            let nord = crate::theme::preset("nord").expect("preset").colors;
            assert_eq!(
                d.app.config.custom_theme_3["accent"],
                crate::theme::color_to_hex(nord.accent)
            );

            // Customize over Custom 1's own colors: asked too, Replace writes and chooses it.
            d.click_label("Dracula");
            d.settle();
            d.click_label("Customize Dracula");
            d.settle();
            assert!(!d.has("Replace the colors of 'Custom 1'? They are kept nowhere else."));
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_ID);
            d.click_label("Accent hex");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("#aa1100");
            d.click_label("Nord");
            d.settle();
            d.click_label("Customize Nord");
            d.settle();
            assert!(d.has("Replace the colors of 'Custom 1'? They are kept nowhere else."));
            assert_eq!(d.app.config.custom_theme_colors["accent"], "#aa1100");
            d.click_label("Replace");
            d.settle();
            assert_eq!(d.app.config.ui_theme, crate::theme::CUSTOM_THEME_ID);
            assert_eq!(
                d.app.config.custom_theme_colors["accent"],
                crate::theme::color_to_hex(nord.accent)
            );

            // Reset Defaults takes a question left waiting with it.
            d.click_label("Dracula");
            d.settle();
            d.click_label("Customize Dracula");
            d.settle();
            assert!(d.has("Replace the colors of 'Custom 1'? They are kept nowhere else."));
            d.click_label("\u{E038} Reset Defaults");
            d.settle();
            d.click_label("Reset preferences");
            d.settle();
            assert!(!d.has("Replace the colors of 'Custom 1'? They are kept nowhere else."));
        }
    );
}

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
            d.click_label("Discard All Changes");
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
            d.settle_until_still();
            d.click_label("Import settings");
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

/// *Preferences: Import Settings…* opens the picker of **Import…**; the file chosen is asked about
/// in the Settings footer, a copy of `config.json` is kept first, and only the preferences of the
/// file are taken: trust, the repositories and the servers with their tokens stay (decision of
/// 18/12/2026, phase 3b). A file that is not a settings file is said with nothing asked.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn settings_import__e2e_asks_first_keeps_a_copy_and_what_belongs_here() {
    run_isolated!(
        "settings_import__e2e_asks_first_keeps_a_copy_and_what_belongs_here",
        |area| {
            let keychain = FakeKeychain::default();
            ctrlgit_core::secrets::use_keychain(Box::new(keychain.clone()));
            let repo = fixture_repo(area);
            let root = repo.to_string_lossy().into_owned();
            let mut config = CtrlGitConfig {
                trusted_repositories: vec!["here-key".into()],
                recent_repos: vec![root.clone()],
                ..Default::default()
            };
            config
                .integrations
                .custom_hosts
                .push(ctrlgit_core::config::ForgeAccountConfig {
                    host: "git.here.example".into(),
                    token: "here-token".into(),
                    ..ctrlgit_core::config::ForgeAccountConfig::default()
                });
            let mut d = Driver::open_with_config(&repo, config);
            ctrlgit_core::config::save_config(&mut d.app.config).expect("save");
            ctrlgit_core::secrets::flush(std::time::Duration::from_secs(10));
            assert_eq!(
                keychain.get("forge:git.here.example").as_deref(),
                Some("here-token")
            );
            let theme = d.app.config.ui_theme.clone();

            // Not a settings file: said, nothing asked.
            let bad = area.join("not-settings.json");
            fs::write(&bad, "[1, 2, 3]").expect("write");
            d.app.import_settings_pick_tx.send(bad).unwrap();
            d.settle();
            assert!(d.app.settings_state.confirm_import.is_none());
            assert!(
                d.app
                    .status_message
                    .as_ref()
                    .is_some_and(|(text, _)| text.starts_with("Failed to import settings")),
                "{:?}",
                d.app.status_message
            );

            let shared = area.join("shared-settings.json");
            fs::write(
                &shared,
                serde_json::json!({
                    "ctrlgit.configVersion": ctrlgit_core::config::CONFIG_SCHEMA_VERSION,
                    "ctrlgit.ui.theme": "light-plus",
                    "ctrlgit.security.trustedRepositories": ["there-key"],
                    "ctrlgit.recentRepos": [],
                    "ctrlgit.integrations": {"custom_hosts": []}
                })
                .to_string(),
            )
            .expect("write");

            // The palette opens the picker of Import…, in Settings.
            let dialogs_before = crate::dialog::DIALOGS_REQUESTED.with(|c| c.get());
            d.app
                .execute_palette_command(PaletteCommand::ImportSettings);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Settings);
            assert_eq!(
                crate::dialog::DIALOGS_REQUESTED.with(|c| c.get()),
                dialogs_before + 1
            );

            // Asked first; Cancel changes nothing.
            let question = "Import the settings of shared-settings.json? Your preferences, \
                            themes included, are replaced; repositories, categories, trusted \
                            repositories, what each repository hides and forge accounts are kept.";
            d.app.import_settings_pick_tx.send(shared.clone()).unwrap();
            // The footer scrolls to the question (the categories above it fill a short window).
            d.settle_until_still();
            assert!(d.has(question), "{:?}", d.visible_labels());
            d.click_label("Cancel");
            d.settle();
            assert!(!d.has(question));
            assert_eq!(d.app.config.ui_theme, theme);

            d.app.import_settings_pick_tx.send(shared.clone()).unwrap();
            d.settle_until_still();
            d.click_label("Import settings");
            d.settle();
            assert_eq!(
                d.app.config.ui_theme, "light-plus",
                "the file's preferences"
            );
            assert_eq!(d.app.config.trusted_repositories, ["here-key"]);
            assert_eq!(d.app.config.recent_repos, std::slice::from_ref(&root));
            assert_eq!(d.app.config.integrations.custom_hosts.len(), 1);
            ctrlgit_core::secrets::flush(std::time::Duration::from_secs(10));
            assert_eq!(
                keychain.get("forge:git.here.example").as_deref(),
                Some("here-token"),
                "no token removed"
            );

            // The settings as they were are kept in a dated copy, and said.
            let folder = ctrlgit_core::config::get_config_path()
                .parent()
                .expect("config folder")
                .to_path_buf();
            let copies: Vec<_> = fs::read_dir(&folder)
                .expect("config folder")
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| {
                            name.starts_with("config.") && name.ends_with(".json.bak")
                        })
                })
                .collect();
            assert_eq!(copies.len(), 1, "{copies:?}");
            let kept = fs::read_to_string(&copies[0]).expect("read the copy");
            assert!(kept.contains("here-key") && kept.contains(&format!("\"{theme}\"")));
            assert_eq!(
                d.app.status_message.as_ref().map(|(text, _)| text.clone()),
                Some(format!(
                    "Imported settings from {}. The settings as they were are in {}.",
                    shared.display(),
                    copies[0].display()
                ))
            );
            let saved = config_file();
            assert!(saved.contains("light-plus") && saved.contains("here-key"));
        }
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
                    // Nor can the notification of a refresh that ends late (a refused delete's).
                    d.run_until("the refresh under way", |app| {
                        !app.is_refreshing && !app.pending_full_refresh
                    });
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
                    "Diff, Blame & Merge",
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
            assert!(
                d.has("Right Inspector Default Width"),
                "{:?}",
                d.visible_labels()
            );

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

/// What each Settings page draws (its cards, its rows' titles and keys), page by page.
fn settings_pages_drawn(d: &mut Driver) -> Vec<(&'static str, crate::settings::Drawn)> {
    d.key(Key::Comma, Modifiers::CTRL);
    assert_eq!(d.app.active_tab, AppTab::Settings);
    let mut pages = Vec::new();
    for &page in crate::settings::SettingsCategory::all() {
        d.app.settings_state.active_category = page;
        d.settle();
        crate::settings::record_drawn(true);
        d.settle();
        pages.push((page.title(), crate::settings::record_drawn(false)));
    }
    pages
}

/// The rows of the table *Every setting* of `docs/spec/features/settings.md`: each key with the
/// pages its Section names (none for *not shown*).
fn settings_reference() -> Vec<(String, Vec<String>)> {
    let reference = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/spec/features/settings.md"),
    )
    .expect("read settings.md");
    let mut rows = Vec::new();
    for line in reference.lines().filter(|l| l.starts_with("| `ctrlgit.")) {
        let cells: Vec<&str> = line.trim_matches('|').split(" | ").collect();
        let key = cells[0].trim().trim_matches('`').to_string();
        let section = cells[2].trim();
        if section.starts_with("*not shown*") {
            rows.push((key, Vec::new()));
            continue;
        }
        // "SSH, Git & Identity (**Use CtrlGit's SSH Key**)": the pages, without what is in
        // parentheses; a page's own name may have a comma ("Diff, Blame & Merge").
        let mut outside = String::new();
        let mut depth = 0;
        for c in section.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ if depth == 0 => outside.push(c),
                _ => {}
            }
        }
        let mut titles: Vec<&str> = crate::settings::SettingsCategory::all()
            .iter()
            .map(|page| page.title())
            .collect();
        titles.sort_by_key(|title| std::cmp::Reverse(title.len()));
        let mut pages = Vec::new();
        for title in titles {
            if let Some(at) = outside.find(title) {
                outside.replace_range(at..at + title.len(), "");
                pages.push(title.to_string());
            }
        }
        assert!(
            outside.trim_matches([',', ' ']).is_empty(),
            "{key}: '{section}' names a page that is not one: '{outside}'"
        );
        rows.push((key, pages));
    }
    assert!(rows.len() > 100, "the table was read: {}", rows.len());
    rows
}

/// Every setting the reference says is on a page is there, and only there, with its key in a
/// tooltip, the same on every row (interface review 0.33, D2 and D4); every key a row shows is
/// one of the reference; no description writes a key in its sentence.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn settings_open__every_setting_is_on_the_page_the_reference_names_with_its_key_in_a_tooltip() {
    run_isolated!(
        "settings_open__every_setting_is_on_the_page_the_reference_names_with_its_key_in_a_tooltip",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            let pages = settings_pages_drawn(&mut d);
            let reference = settings_reference();
            let shown_on = |key: &str| -> Vec<&str> {
                pages
                    .iter()
                    .filter(|(_, drawn)| {
                        drawn
                            .keys
                            .iter()
                            .any(|k| k == key || k.starts_with(&format!("{key}.")))
                    })
                    .map(|(page, _)| *page)
                    .collect()
            };
            let mut wrong = Vec::new();
            for (key, wanted) in &reference {
                let mut shown = shown_on(key);
                shown.sort();
                let mut wanted: Vec<&str> = wanted.iter().map(String::as_str).collect();
                wanted.sort();
                if shown != wanted {
                    wrong.push(format!(
                        "{key}: the reference says {wanted:?}, drawn on {shown:?}"
                    ));
                }
            }
            for (page, drawn) in &pages {
                for key in drawn.keys.iter().filter(|k| k.starts_with("ctrlgit.")) {
                    if !reference
                        .iter()
                        .any(|(k, _)| key == k || key.starts_with(&format!("{k}.")))
                    {
                        wrong.push(format!("{page}: {key} is no key of the reference"));
                    }
                }
            }
            // The key is in the tooltip, never in the sentence.
            let settings = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/settings");
            for entry in fs::read_dir(&settings).unwrap() {
                let path = entry.unwrap().path();
                if path.file_name().is_some_and(|n| n == "tests.rs") {
                    continue;
                }
                for (at, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
                    if line.contains("(ctrlgit.")
                        && line.contains('"')
                        && !line.trim().starts_with("//")
                    {
                        wrong.push(format!(
                            "{}:{}: a key in a description",
                            path.display(),
                            at + 1
                        ));
                    }
                }
            }
            assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        }
    );
}

/// The targeted review of 0.33, minor 11: *Model for Conflicts* names its own key in its
/// tooltip, `ctrlgit.ai.conflict_model`, not the messages' model's.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn ai_models__each_model_field_names_its_own_key() {
    run_isolated!("ai_models__each_model_field_names_its_own_key", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        let pages = settings_pages_drawn(&mut d);
        let (_, ai) = pages
            .iter()
            .find(|(page, _)| *page == crate::settings::SettingsCategory::AiAssistant.title())
            .expect("the AI Assistant page");
        let keys: std::collections::BTreeSet<&str> = ai
            .keys
            .iter()
            .map(String::as_str)
            .filter(|k| k.ends_with("model"))
            .collect();
        assert_eq!(
            keys.into_iter().collect::<Vec<_>>(),
            ["ctrlgit.ai.conflict_model", "ctrlgit.ai.model"]
        );
    });
}

/// The string literals of a Rust source, without comments, each with its line: a text written
/// over several lines with `\` is one text.
fn string_literals(source: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut line = 1;
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        let next = chars.get(at + 1).copied();
        if c == '\n' {
            line += 1;
            at += 1;
        } else if c == '/' && next == Some('/') {
            while at < chars.len() && chars[at] != '\n' {
                at += 1;
            }
        } else if c == '/' && next == Some('*') {
            while at + 1 < chars.len() && !(chars[at] == '*' && chars[at + 1] == '/') {
                line += usize::from(chars[at] == '\n');
                at += 1;
            }
            at += 2;
        } else if c == '\'' {
            // A character ('"', '\n', '→'), or a lifetime ('a), which has no closing quote.
            if next == Some('\\') {
                at += 2;
                while at < chars.len() && chars[at] != '\'' {
                    at += 1;
                }
                at += 1;
            } else if chars.get(at + 2) == Some(&'\'') {
                at += 3;
            } else {
                at += 1;
            }
        } else if c == 'r'
            && (next == Some('"') || next == Some('#'))
            && !chars
                .get(at.wrapping_sub(1))
                .is_some_and(|p| p.is_alphanumeric() || *p == '_')
        {
            let mut hashes = 0;
            let mut i = at + 1;
            while chars.get(i) == Some(&'#') {
                hashes += 1;
                i += 1;
            }
            if chars.get(i) != Some(&'"') {
                at += 1;
                continue;
            }
            let start_line = line;
            let mut text = String::new();
            i += 1;
            loop {
                if i >= chars.len() {
                    break;
                }
                if chars[i] == '"' && (0..hashes).all(|h| chars.get(i + 1 + h) == Some(&'#')) {
                    i += 1 + hashes;
                    break;
                }
                line += usize::from(chars[i] == '\n');
                text.push(chars[i]);
                i += 1;
            }
            out.push((start_line, text));
            at = i;
        } else if c == '"' {
            let start_line = line;
            let mut text = String::new();
            at += 1;
            while at < chars.len() && chars[at] != '"' {
                if chars[at] == '\\' {
                    match chars.get(at + 1) {
                        // The continuation: the next line's indentation is not in the text
                        // (after `\r\n` too: the Windows checkout's line endings).
                        Some('\n') | Some('\r') => {
                            line += 1;
                            at += 2;
                            if chars.get(at - 1) == Some(&'\r') && chars.get(at) == Some(&'\n') {
                                at += 1;
                            }
                            while chars.get(at).is_some_and(|c| *c == ' ' || *c == '\t') {
                                at += 1;
                            }
                            continue;
                        }
                        Some(escaped) => {
                            text.push('\\');
                            text.push(*escaped);
                            at += 2;
                            continue;
                        }
                        None => break,
                    }
                }
                line += usize::from(chars[at] == '\n');
                text.push(chars[at]);
                at += 1;
            }
            at += 1;
            out.push((start_line, text));
        } else {
            at += 1;
        }
    }
    out
}

/// Every "Settings → Page → Card" a text of CtrlGit writes names a page, and a card or a row of
/// that page, as they are drawn (interface review 0.33, D5): a reference to a place that is not
/// there is a dead end written down.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn settings_open__every_reference_to_settings_names_a_page_and_a_card_that_exist() {
    run_isolated!(
        "settings_open__every_reference_to_settings_names_a_page_and_a_card_that_exist",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            let pages = settings_pages_drawn(&mut d);
            let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
            let mut files = Vec::new();
            fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
                for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        rust_files(&path, out);
                    } else if path.extension().is_some_and(|e| e == "rs") {
                        out.push(path);
                    }
                }
            }
            rust_files(&crates.join("ctrlgit-core/src"), &mut files);
            rust_files(&crates.join("ctrlgit-ui/src"), &mut files);
            let longest = |text: &str, names: &mut dyn Iterator<Item = &str>| -> Option<usize> {
                names
                    .filter(|name| !name.is_empty() && text.starts_with(name))
                    .map(str::len)
                    .max()
            };
            let mut wrong = Vec::new();
            let mut checked = 0;
            for file in files
                .iter()
                .filter(|f| !f.components().any(|c| c.as_os_str() == "e2e_tests"))
            {
                let source = fs::read_to_string(file).unwrap();
                for (line, text) in string_literals(&source) {
                    for (at, _) in text.match_indices("Settings → ") {
                        let rest = &text[at + "Settings → ".len()..];
                        if rest.starts_with('{') {
                            continue;
                        }
                        checked += 1;
                        let place = format!("{}:{line}: {text}", file.display());
                        let Some((page, drawn)) = pages
                            .iter()
                            .filter(|(page, _)| rest.starts_with(page))
                            .max_by_key(|(page, _)| page.len())
                        else {
                            wrong.push(format!("{place}\n    no page"));
                            continue;
                        };
                        // A row the sentence names is on the page it names, not on another
                        // (a setting moved: "Move discarded files … is off (Settings → …)").
                        let start = |row: &str| -> String { row.chars().take(20).collect() };
                        for (other, other_drawn) in pages.iter().filter(|(other, _)| other != page)
                        {
                            for row in other_drawn.rows.iter().filter(|row| row.len() >= 16) {
                                let start = start(row);
                                if text.contains(&start)
                                    && !drawn.rows.iter().any(|mine| mine.starts_with(&start))
                                {
                                    wrong.push(format!("{place}\n    '{row}' is on {other}"));
                                }
                            }
                        }
                        let mut rest = &rest[page.len()..];
                        while let Some(deeper) = rest.strip_prefix(" → ") {
                            if deeper.starts_with('{') {
                                break;
                            }
                            let mut names =
                                drawn.cards.iter().chain(&drawn.rows).map(String::as_str);
                            // A name with a value in it ("… to the {bin}"): its text up to the
                            // value.
                            if let Some((fixed, _)) = deeper.split_once('{')
                                && !fixed.contains(" → ")
                            {
                                if !names.any(|name| name.starts_with(fixed)) {
                                    wrong.push(format!("{place}\n    no card or row on {page}"));
                                }
                                break;
                            }
                            match longest(deeper, &mut names) {
                                Some(len) => rest = &deeper[len..],
                                None => {
                                    wrong.push(format!("{place}\n    no card or row on {page}"));
                                    break;
                                }
                            }
                        }
                    }
                    if text.contains("Settings > ") {
                        wrong.push(format!(
                            "{}:{line}: write Settings → , not >",
                            file.display()
                        ));
                    }
                }
            }
            assert!(checked > 50, "the references were read: {checked}");
            assert!(
                wrong.is_empty(),
                "{} wrong:\n{}",
                wrong.len(),
                wrong.join("\n")
            );
        }
    );
}

/// The search of Settings finds the rows of every page, those of Cloud & Forge Integrations,
/// SSH, Git LFS and Keyboard Shortcuts too (interface review 0.33, D5).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn settings_open__the_search_finds_the_rows_of_every_page() {
    run_isolated!(
        "settings_open__the_search_finds_the_rows_of_every_page",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            // A row found by the words of its description, which no card has as keywords.
            for (page, row, words) in [
                (
                    "Cloud & Forge Integrations",
                    "Load the list automatically",
                    "at each refresh",
                ),
                ("SSH", "Strict host key checking", "never seen"),
                ("Git LFS", "Prune retention period (days)", "this-many days"),
                ("General", "Fetch button", "arrow beside it"),
            ] {
                d.key(Key::Comma, Modifiers::CTRL);
                d.app.settings_state.search_query = words.into();
                d.settle();
                d.settle();
                assert!(
                    d.has(row),
                    "{page}: '{row}' not found: {:?}",
                    d.visible_labels()
                );
                d.app.settings_state.search_query.clear();
                d.key(Key::Escape, Modifiers::NONE);
            }
            d.key(Key::Comma, Modifiers::CTRL);
            d.app.settings_state.search_query = "command palette".into();
            d.settle();
            // A row of the page, not its name in the column.
            assert!(d.has("Command Palette"), "{:?}", d.visible_labels());
        }
    );
}

/// The Settings column has the width of its longest page name: none is cut, whatever width the
/// sidebar of the repository was given and at the largest interface text (interface review
/// 0.33, D1: "Cloud & Forge Integra…" and "Submodules & Worktr…" at 1600 px).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn settings_open__every_page_name_is_whole_in_the_column() {
    run_isolated!(
        "settings_open__every_page_name_is_whole_in_the_column",
        |area| {
            let repo = fixture_repo(area);
            let largest = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            for (sidebar, font) in [(160.0, None), (240.0, None), (160.0, Some(largest))] {
                let mut d = Driver::open_with(&repo, |app| app.config.sidebar_width = sidebar);
                if let Some(font) = font {
                    d.app.config.ui_font_size = font;
                    crate::theme::set_ui_font_size(&d.ctx, font);
                }
                d.key(Key::Comma, Modifiers::CTRL);
                d.settle();
                for page in crate::settings::SettingsCategory::all() {
                    assert!(
                        d.texts.iter().any(|t| t.text == page.title()
                            && (t.rect.intersect(t.clip).width() - t.rect.width()).abs() < 0.5),
                        "sidebar {sidebar}, font {font:?}: '{}' is not whole: {:?}",
                        page.title(),
                        d.texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>()
                    );
                }
                // Its edge moves neither it nor the repository's sidebar (the counter-review).
                if font.is_none() {
                    let edge = d.app.perf_sidebar_rect.expect("the column").right();
                    d.drag(pos2(edge, 400.0), pos2(edge + 120.0, 400.0));
                    d.settle();
                    assert_eq!(d.app.config.sidebar_width, sidebar);
                }
                // Back on the graph, the sidebar is the width it was given.
                d.key(Key::Comma, Modifiers::CTRL);
                d.settle();
                assert!(
                    (d.app.side_panels.left_drawn() - sidebar).abs() < 1.0,
                    "{}",
                    d.app.side_panels.left_drawn()
                );
            }
        }
    );
}

/// The window *CtrlGit Preferences*, drawn at every frame and opened only by the tests, is gone
/// with its file (interface review 0.33, D6): Settings is the one page of preferences.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn settings_open__there_is_one_page_of_preferences() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    assert!(!src.join("modals/preferences.rs").exists());
    let mut found = Vec::new();
    let mut stack = vec![src];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !path.components().any(|c| c.as_os_str() == "e2e_tests")
            {
                let text = fs::read_to_string(&path).unwrap();
                for word in [
                    "CtrlGit Preferences",
                    "PreferencesModalState",
                    "render_preferences_modal",
                ] {
                    if text.contains(word) {
                        found.push(format!("{}: {word}", path.display()));
                    }
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:?}");
}

/// The Git LFS page has one button that pulls the LFS files (interface review 0.33, D2:
/// *Download Them* and *Pull LFS Files* did the same).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn lfs_pull__the_git_lfs_page_has_one_button_that_pulls() {
    let page =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/settings/lfs.rs"))
            .unwrap();
    assert_eq!(page.matches("Some(LfsAction::Pull)").count(), 1);
    assert!(!page.contains("Download Them"));
}

/// What a description of the Settings promised and the code did not do (interface review 0.33,
/// D5): dates shown relative, a zoom only at startup, an autostash only for a rebase, a diff
/// that went with no confirmation whatever Ask before sending said. The same of the tooltips the
/// documents' pass of 16/12/2026 found wrong, wherever they are.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn settings_open__no_description_promises_what_the_code_does_not_do() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/settings");
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let text = fs::read_to_string(entry.path()).unwrap();
        for false_text in [
            "relative or formatted",
            "window at startup",
            "before rebase and restore",
            "It goes with no confirmation",
            "below the main toolbar",
            "Preview / Source",
            "Editor → Font size",
            "Help > ",
            // Selected lines are staged from the diff with the hidden changes.
            "staging single lines then needs it on",
            // `diff.guitool` and `merge.guitool` come first.
            "its diff.tool (else merge.tool)",
            "Empty uses git's diff.tool",
        ] {
            if text.contains(false_text) {
                found.push(format!("{}: {false_text}", entry.path().display()));
            }
        }
    }
    assert!(found.is_empty(), "{found:?}");
    // The stash gets a message of its own; *Put Back* deletes the folders the checkout made too.
    assert!(
        crate::labels::QUICK_STASH_DOES.contains(crate::labels::QUICK_STASH_MESSAGE),
        "{}",
        crate::labels::QUICK_STASH_DOES
    );
    let put_back =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app/half_done.rs"))
            .unwrap();
    assert!(!put_back.contains("git clean -f,"));
    assert!(put_back.contains("git clean -fd,"));
}

/// Bitbucket and Azure DevOps, never tried with a real account, say *Preview* wherever the
/// service is chosen: the clone window's list and its connect form, the account tabs of
/// Settings with their note, and the services of a self-hosted server. GitHub and GitLab don't.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn account_connect__e2e_bitbucket_and_azure_devops_say_preview_where_the_service_is_chosen() {
    run_isolated!(
        "account_connect__e2e_bitbucket_and_azure_devops_say_preview_where_the_service_is_chosen",
        |area| {
            ctrlgit_core::secrets::use_keychain(Box::new(FakeKeychain::default()));
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle_until_still();
            let before = d.texts.clone();

            // The clone window: Bitbucket.org, Bitbucket Data Center, Azure DevOps and Azure
            // DevOps Server.
            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            d.settle();
            assert_eq!(d.count_text("Preview"), 4, "{:?}", d.visible_labels());
            d.click_label("Bitbucket.org");
            d.settle();
            assert!(
                d.has_text_starting_with(
                    "\u{E4E0} Preview: CtrlGit has not been tried with a real Bitbucket.org account yet."
                ),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("GitLab.com");
            d.settle();
            assert!(d.has("Connect GitLab.com"), "{:?}", d.visible_labels());
            assert!(
                !d.has_text_starting_with("\u{E4E0} Preview:"),
                "GitLab is no preview"
            );
            let problems = d.overlay_problems(&before);
            assert!(problems.is_empty(), "{problems:#?}");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // Settings: the Bitbucket and Azure DevOps tabs, and the note in their page.
            d.app.active_tab = AppTab::Settings;
            d.app.settings_state.active_category = crate::settings::SettingsCategory::Integrations;
            d.settle();
            assert_eq!(d.count_text("Preview"), 2, "{:?}", d.visible_labels());
            assert!(
                !d.has_text_starting_with("Preview: CtrlGit"),
                "GitHub is no preview"
            );
            // The mark right of the Azure DevOps tab.
            let tab = text_rect(&d, "Azure DevOps");
            let badge = d
                .texts
                .iter()
                .filter(|hit| hit.text == "Preview" && hit.rect.left() >= tab.right())
                .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
                .expect("a Preview mark right of the Azure DevOps tab")
                .rect
                .center();
            hover(&mut d, badge);
            // egui shows a tooltip once the pointer rests for half a second.
            for _ in 0..45 {
                d.step(Vec::new());
            }
            assert!(
                d.has_text_starting_with(
                    "Preview: CtrlGit has not been tried with a real Azure DevOps account yet."
                ),
                "the mark says what it means on hover: {:?}",
                d.visible_labels()
            );
            hover(&mut d, pos2(5.0, 5.0));
            d.click_label("Azure DevOps");
            d.settle();
            assert!(
                d.has_text_starting_with(
                    "Preview: CtrlGit has not been tried with a real Azure DevOps account yet."
                ),
                "{:?}",
                d.visible_labels()
            );

            // A self-hosted server: Bitbucket Data Center and Azure DevOps Server.
            d.click_label("Self-hosted servers");
            d.settle();
            assert_eq!(d.count_text("Preview"), 4, "{:?}", d.visible_labels());
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:#?}");

            // The accounts an SSH key is added to, and the account a repository is created on
            // (the targeted review of 0.33, minor 12).
            use ctrlgit_core::hosting::HostingKind;
            for kind in [HostingKind::Bitbucket, HostingKind::GitLab] {
                let account = d.app.config.integrations.cloud_account_mut(kind);
                let account = account.expect("a cloud account");
                account.enabled = true;
                account.token = "t0ken".into();
            }
            d.app.settings_state.active_category = crate::settings::SettingsCategory::Ssh;
            // Tall enough for the card of the accounts, at the end of the page.
            d.viewport = vec2(1440.0, 2400.0);
            d.settle();
            assert_eq!(d.count_text("Preview"), 1, "{:?}", d.visible_labels());
            d.viewport = vec2(1440.0, 900.0);
            d.app.active_tab = AppTab::Graph;
            d.settle();
            let before = d.texts.clone();
            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            d.click_label("Init");
            d.click_label("Create on a service");
            d.settle();
            let marks = d.count_text("Preview");
            d.click_label("Choose…");
            d.settle();
            assert_eq!(
                d.count_text("Preview"),
                marks + 1,
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Bitbucket.org");
            d.settle();
            assert_eq!(
                d.count_text("Preview"),
                marks + 1,
                "beside the account chosen: {:?}",
                d.visible_labels()
            );
            let problems = d.overlay_problems(&before);
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}
