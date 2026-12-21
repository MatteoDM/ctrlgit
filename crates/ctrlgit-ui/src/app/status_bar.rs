//! The status bar at the bottom of the window.

use super::*;

/// Width of the separator between the repository path and the branch name.
const STATUS_BRANCH_SEPARATOR_W: f32 = 6.0;

/// The percentage of the largest zoom (`UI_ZOOM_MAX`).
const ZOOM_WIDEST: &str = "180%";

/// Width of the zoom's percentage, between its `-` and `+`: the widest one it shows (the
/// largest zoom, "180%") in the small font, at the font size chosen, and never less than before.
/// A fixed 38 pt let "100%" run over both buttons at the largest font.
fn zoom_pct_w(ui: &egui::Ui) -> f32 {
    (crate::fit::text_width(ui, ZOOM_WIDEST, font_small()) + 8.0)
        .ceil()
        .max(38.0)
}

/// Whether the status bar still shows `message`, said at `said`: a failure stays longer than
/// other news, and as long as the pointer is on it. So does a warning: something done, and a
/// hook after it failed.
pub(super) fn still_shown((message, said): &(String, Instant)) -> bool {
    let long = is_failure_status(message) || is_warning_status(message);
    said.elapsed() < Duration::from_secs(if long { 15 } else { 5 })
}

impl CtrlGitApp {
    /// The status bar at the bottom: repository on the left, notification in the middle, tools and
    /// the zoom on the right.
    pub(super) fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let _bar = egui::Panel::bottom("status_bar")
            .frame(bar_frame(ui.style()))
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // As tall as the notification badge, so the bar and the panels above it don't
                    // jump when a notification comes and goes.
                    ui.set_min_height(ui_px(20.0) + 12.0);
                    let avail_w = ui.available_width();
                    let (logs_len, err_count) = ctrlgit_core::get_git_command_log_summary();
                    let is_open = self.console_state.is_open;

                    let is_very_narrow = avail_w < 500.0;
                    // The zoom's percentage grows with the font: at a large font the full labels
                    // and the zoom don't fit their share of a narrow window, and the zoom's −
                    // went out of it. The short labels then, as in a narrower window.
                    let zoom_w = (ui_px(14.0) + 6.0) * 2.0 + zoom_pct_w(ui) + 2.0 * 2.0 + 8.0;
                    let full_w = crate::fit::text_width(
                        ui,
                        &format!("Git Console ({logs_len})"),
                        font_body(),
                    ) + crate::fit::text_width(ui, "Terminal", font_body())
                        + 2.0 * (26.0 + 16.0)
                        + 8.0
                        + zoom_w;
                    let is_narrow = avail_w < 700.0 || full_w > avail_w * 0.55;

                    let mut console_label = if is_narrow {
                        format!("Console ({})", logs_len)
                    } else {
                        format!("Git Console ({})", logs_len)
                    };
                    if err_count > 0 {
                        console_label.push_str(&format!(" \u{E4E0} {}", err_count));
                    }

                    let has_status_msg = self.status_message.as_ref().is_some_and(still_shown);

                    // 1. Calculate space for Right Tools (Console, Terminal). The external
                    // editor is in the Repository menu and the toolbar.
                    let mut tools_w = 0.0;
                    tools_w +=
                        crate::fit::text_width(ui, &console_label, font_body()) + 26.0 + 16.0;
                    tools_w += if is_very_narrow {
                        32.0
                    } else {
                        crate::fit::text_width(ui, "Terminal", font_body()) + 26.0 + 16.0
                    } + 8.0;
                    // A newer CtrlGit: its version, linked to its page (an icon alone when narrow).
                    let update = self
                        .update_notice()
                        .map(|release| (format!("CtrlGit {}", release.version), release.clone()));
                    if let Some((label, _)) = &update {
                        tools_w += if is_very_narrow {
                            32.0
                        } else {
                            crate::fit::text_width(ui, label, font_body()) + 26.0 + 16.0
                        } + 8.0;
                    }
                    // The zoom, beside the Terminal button, where the window has room for it.
                    let show_zoom = !is_very_narrow;
                    if show_zoom {
                        // Two icon buttons, the percentage between them, and the rule.
                        tools_w += zoom_w;
                    }
                    let tools_w = tools_w.min((avail_w * 0.55).max(70.0));

                    // 2. Budget space for Left repo/branch info vs Center status notification
                    let rem_w = (avail_w - tools_w - 16.0).max(20.0);
                    let (left_w, badge_w) = if has_status_msg {
                        // As wide as its words, up to a share of the bar: a failure, which is
                        // read whole and not guessed from its first words, gets the larger one.
                        let (words, failed, binned) = self.status_message.as_ref().map_or(
                            (0.0, false, false),
                            |(msg, _)| {
                                let first = msg.lines().next().unwrap_or_default();
                                (
                                    crate::fit::text_width(ui, first, font_small()) + 40.0,
                                    is_failure_status(msg) || is_warning_status(msg),
                                    says_what_the_bin_took(msg),
                                )
                            },
                        );
                        let room = if is_narrow {
                            (rem_w * 0.40).clamp(60.0, 180.0)
                        } else if self.status_message.as_ref().is_some_and(|(msg, _)| {
                            msg.ends_with(super::shortcuts::PICKS_NOT_SAVED)
                        }) {
                            // The merge tool's picks not saved: what to do is at its end, and
                            // in the real window it was cut after its first words (phase 9b of
                            // the 0.34).
                            (rem_w * 0.75).clamp(80.0, 900.0)
                        } else if failed {
                            (rem_w * 0.60).clamp(80.0, 520.0)
                        } else if binned {
                            // Where the files went comes last ("…; 'logo.png' as it was is in
                            // the Trash"): it gets the room to be read on the bar (the release
                            // review of 2026-12-07, minor 22).
                            (rem_w * 0.60).clamp(80.0, 720.0)
                        } else {
                            (rem_w * 0.45).clamp(80.0, 260.0)
                        };
                        // A message of several lines shows them joined: it takes the room.
                        let several = self
                            .status_message
                            .as_ref()
                            .is_some_and(|(msg, _)| msg.trim().contains('\n'));
                        let bw = if several {
                            room
                        } else {
                            words.clamp(60.0, room)
                        };
                        let lw = (rem_w - bw - 8.0).max(10.0);
                        (lw, bw)
                    } else {
                        (rem_w, 0.0)
                    };

                    // Zone A: Left Repository Path & Active Branch (Strictly clipped and truncated)
                    ui.allocate_ui_with_layout(
                        vec2(left_w, ui_px(20.0)),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                            // The branch's room is set aside first, up to half the zone; a long path is
                            // then shortened into what is left instead of squeezing the branch to nothing.
                            let branch = self
                                .repo_state
                                .as_ref()
                                .and_then(|state| state.branch.as_deref());
                            // Besides the name: the separator, the icon and the gaps between the
                            // path, separator, icon and name (plus a pixel of rounding).
                            let branch_chrome = STATUS_BRANCH_SEPARATOR_W
                                + 13.0
                                + 3.0 * ui.spacing().item_spacing.x
                                + 2.0;
                            let branch_room = match branch {
                                Some(branch) if left_w >= 160.0 => {
                                    (crate::fit::text_width(ui, branch, font_small())
                                        + branch_chrome)
                                        .min(left_w * 0.5)
                                }
                                _ => 0.0,
                            };
                            ui.allocate_ui_with_layout(
                                vec2((left_w - branch_room).max(10.0), ui_px(20.0)),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&self.repo_root)
                                                .font(font_small())
                                                .color(text_dim()),
                                        )
                                        .truncate(),
                                    );
                                },
                            );

                            if left_w >= 160.0
                                && let Some(branch) =
                                    self.repo_state.as_ref().and_then(|r| r.branch.as_ref())
                            {
                                ui.add(
                                    egui::Separator::default().spacing(STATUS_BRANCH_SEPARATOR_W),
                                );
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                                paint_codicon(
                                    ui.painter(),
                                    icon_rect,
                                    Codicon::GitBranch,
                                    success(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(branch)
                                            .font(font_small())
                                            .color(success())
                                            .strong(),
                                    )
                                    .truncate(),
                                );
                            }
                        },
                    );

                    // Zone B: Center Notification Badge (Dedicated isolated rect, no overlap with repo root or tools)
                    if has_status_msg && let Some((ref msg, _)) = self.status_message {
                        let failure = is_failure_status(msg);
                        let (icon, tone) = if failure {
                            (Codicon::Error, danger())
                        } else if is_warning_status(msg) {
                            (Codicon::Warning, warning())
                        } else if is_success_status(msg) {
                            (Codicon::Check, success())
                        } else {
                            (Codicon::Info, info())
                        };
                        let one_line = msg
                            .split('\n')
                            .map(str::trim)
                            .filter(|line| !line.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        let badge = ui.allocate_ui_with_layout(
                            vec2(badge_w, ui_px(20.0)),
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                                egui::Frame::new()
                                    .fill(mix(bg_primary(), tone, 0.12))
                                    .stroke(Stroke::new(1.0, tone.linear_multiply(0.4)))
                                    .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                                            let (ic_rect, _) = ui.allocate_exact_size(
                                                vec2(12.0, 12.0),
                                                Sense::hover(),
                                            );
                                            paint_codicon(ui.painter(), ic_rect, icon, tone);
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&one_line)
                                                        .font(font_small())
                                                        .color(tone)
                                                        .strong(),
                                                )
                                                .truncate()
                                                .selectable(false),
                                            );
                                        });
                                    });
                            },
                        );
                        let badge = ui.interact(
                            badge.response.rect,
                            egui::Id::unique("ctrlgit_status_badge"),
                            Sense::click(),
                        );
                        // A warning came from a command too (the hook's whole output is there).
                        let opens_console = failure
                            || (is_warning_status(msg)
                                && !msg.starts_with(crate::app::PERF_REPORT_STOPPED)
                                && !msg.ends_with(super::shortcuts::PICKS_NOT_SAVED)
                                && !msg.ends_with(super::shortcuts::STILL_BEING_SAVED));
                        let tip = if opens_console {
                            format!("{msg}\n\nClick to open the Git Console")
                        } else {
                            msg.clone()
                        };
                        let badge = badge.on_hover_ui(|ui| {
                            ui.set_max_width(ui_px(560.0));
                            ui.label(tip);
                        });
                        if badge.hovered()
                            && let Some((_, time)) = self.status_message.as_mut()
                        {
                            *time = Instant::now();
                        }
                        if opens_console && badge.clicked() {
                            self.console_state.is_open = true;
                            self.terminal_state.is_open = false;
                        }
                        if opens_console {
                            badge.on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    }

                    // Zone C: Right Tools (Console, Terminal, zoom)
                    let right_alloc_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        vec2(right_alloc_w, ui_px(20.0)),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));

                            // Console Drawer Toggle Button in Status Bar
                            let console_btn = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(&console_label)
                                        .font(font_small())
                                        .color(if err_count > 0 {
                                            danger()
                                        } else if is_open {
                                            text_bright()
                                        } else {
                                            text_muted()
                                        })
                                        .strong(),
                                )
                                .fill(if is_open {
                                    bg_selected()
                                } else {
                                    egui::Color32::TRANSPARENT
                                }),
                            );
                            if console_btn
                                .on_hover_text(
                                    crate::keys::Shortcut::ToggleConsole
                                        .hint("Toggle Git Console"),
                                )
                                .clicked()
                            {
                                self.console_state.is_open = !self.console_state.is_open;
                                if self.console_state.is_open {
                                    self.terminal_state.is_open = false;
                                }
                            }

                            let (icon_rect, _) =
                                ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            paint_codicon(
                                ui.painter(),
                                icon_rect,
                                Codicon::Terminal,
                                if is_open { accent() } else { text_muted() },
                            );

                            ui.separator();

                            // Integrated terminal, sliding up over the graph, in the open repository
                            let term_open = self.terminal_state.is_open;
                            let term_tooltip =
                                "Toggle the integrated terminal at the repository root";
                            // No repository: no folder to start the shell in. Off, and said
                            // why (interface review of 0.33, F1).
                            let term_why = self
                                .repo_root
                                .is_empty()
                                .then_some(crate::modals::command_palette::NO_REPO);
                            let term_btn = if is_very_narrow {
                                crate::buttons::ui_or_why(ui, term_why, |ui| {
                                    codicon_icon_button(ui, Codicon::Terminal, 12.0, term_tooltip)
                                })
                                .inner
                            } else {
                                let btn = crate::buttons::add_or_why(
                                    ui,
                                    term_why,
                                    egui::Button::new(
                                        egui::RichText::new("Terminal")
                                            .font(font_small())
                                            .color(if term_open {
                                                text_bright()
                                            } else {
                                                text_muted()
                                            })
                                            .strong(),
                                    )
                                    .fill(if term_open {
                                        bg_selected()
                                    } else {
                                        egui::Color32::TRANSPARENT
                                    }),
                                );
                                let (t_icon_rect, _) =
                                    ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                paint_codicon(
                                    ui.painter(),
                                    t_icon_rect,
                                    Codicon::Terminal,
                                    if term_open { accent() } else { text_muted() },
                                );
                                btn
                            };
                            if term_btn
                                .on_hover_text(
                                    crate::keys::Shortcut::ToggleTerminal.hint(term_tooltip),
                                )
                                .clicked()
                            {
                                self.terminal_state.toggle();
                                // In place of the console: one drawer at a time.
                                if self.terminal_state.is_open {
                                    self.console_state.is_open = false;
                                }
                            }

                            if show_zoom {
                                ui.separator();
                                self.render_zoom_controls(ui);
                            }

                            if let Some((label, release)) = &update {
                                ui.separator();
                                let tip = format!(
                                    "{label} is available (you have {}). Click to open its page on GitHub; CtrlGit does not update itself",
                                    ctrlgit_core::config::APP_VERSION
                                );
                                let button = if is_very_narrow {
                                    codicon_icon_button(ui, Codicon::ArrowUp, 12.0, &tip)
                                } else {
                                    let button = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new(label)
                                                .font(font_small())
                                                .color(info())
                                                .strong(),
                                        )
                                        .fill(egui::Color32::TRANSPARENT),
                                    );
                                    let (icon_rect, _) =
                                        ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                    paint_codicon(ui.painter(), icon_rect, Codicon::ArrowUp, info());
                                    button
                                };
                                if button
                                    .on_hover_text(tip)
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    crate::external::open(ui.ctx(), release.url.clone(), |error| {
                                        format!("Could not open the release page: {error}")
                                    });
                                }
                            }
                        },
                    );
                });
            });
        // The tests check that nothing above runs under the bar, against its own edge.
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(status_bar_rect_id(), _bar.response.rect));
    }

    /// Compact `- 100% +` zoom control in the status bar, beside the Terminal button. Called
    /// inside a right-to-left layout, so `+` is added first, then the percentage button (click to
    /// reset to default), then `-`.
    fn render_zoom_controls(&mut self, ui: &mut egui::Ui) {
        let zoom = normalize_zoom_factor(self.config.ui_zoom_factor);
        let pct = (zoom * 100.0).round() as i32;
        let can_zoom_in = zoom < UI_ZOOM_MAX - 0.005;
        let can_zoom_out = zoom > UI_ZOOM_MIN + 0.005;

        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;

            if codicon_icon_button_enabled(
                ui,
                Codicon::Plus,
                14.0,
                can_zoom_in,
                &crate::keys::Shortcut::ZoomIn.hint("Zoom In"),
            )
            .clicked()
            {
                self.set_zoom_factor(ui.ctx(), zoom + UI_ZOOM_STEP);
            }

            let pct_label = format!("{pct}%");
            let (pct_rect, pct_resp) =
                ui.allocate_exact_size(vec2(zoom_pct_w(ui), 20.0), Sense::click());
            if ui.is_rect_visible(pct_rect) {
                let fg = if pct_resp.is_pointer_button_down_on() {
                    ui.visuals().widgets.active.fg_stroke.color
                } else if pct_resp.hovered() {
                    ui.painter().rect_filled(
                        pct_rect,
                        CornerRadius::same(crate::theme::RADIUS),
                        ui.visuals().widgets.hovered.bg_fill,
                    );
                    ui.visuals().widgets.hovered.fg_stroke.color
                } else {
                    ui.visuals().widgets.inactive.fg_stroke.color
                };
                ui.painter().text(
                    pct_rect.center(),
                    Align2::CENTER_CENTER,
                    &pct_label,
                    font_small(),
                    fg,
                );
            }
            let pct_resp = pct_resp.on_hover_text("Reset Zoom (100%)");
            let pct_resp = accessible(pct_resp, egui::Role::Button, None, "Reset Zoom");
            if pct_resp.clicked() {
                self.set_zoom_factor(ui.ctx(), UI_ZOOM_DEFAULT);
            }

            if codicon_icon_button_enabled(
                ui,
                Codicon::Minus,
                14.0,
                can_zoom_out,
                &crate::keys::Shortcut::ZoomOut.hint("Zoom Out"),
            )
            .clicked()
            {
                self.set_zoom_factor(ui.ctx(), zoom - UI_ZOOM_STEP);
            }
        });
    }
}

/// Where the tests find the status bar's rect.
#[cfg(test)]
pub(crate) fn status_bar_rect_id() -> egui::Id {
    egui::Id::unique("ctrlgit.test.status_bar_rect")
}

#[cfg(test)]
mod zoom_tests {
    #[test]
    fn the_widest_percentage_is_the_largest_zoom() {
        let largest = (ctrlgit_core::config::UI_ZOOM_MAX * 100.0).round() as i32;
        assert_eq!(super::ZOOM_WIDEST, format!("{largest}%"));
    }
}
