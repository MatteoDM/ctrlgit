//! The bisect view, shown in place of the graph while `git bisect` runs: the commit to test with
//! Good / Bad / Skip, how many candidates are left, the candidates with what is known about each,
//! and the first bad commit once it is found.

use crate::buttons::*;
use crate::icons::*;
use crate::inspector::commit_info::relative_age;
use crate::theme::*;
use ctrlgit_core::bisect::{BisectCommit, BisectMark, BisectPhase, BisectVerdict, BisectView};
use egui::{Align2, CornerRadius, Key, RichText, Sense, Stroke, vec2};

/// Why the bisect's buttons are off while git checks out its next commit.
const BISECT_BUSY: &str = "A bisect step is running: wait for it";

const ROW_HEIGHT: f32 = 26.0;

pub enum BisectAction {
    /// Mark a commit (the one checked out when `None`).
    Mark(BisectVerdict, Option<String>),
    /// End the bisect; select the first bad commit in the graph when `Some`.
    Finish(Option<String>),
    /// Show a commit's details in the inspector.
    Select(String),
}

/// `busy` while a git command runs: the answers wait for it. `off`: why the bisect takes none now
/// (`branch_menu::bisect_off`); a key still asks for one, and is told so. `keys_free` when no dialog, menu
/// or palette is on top: G, B and S answer only then.
pub fn render_bisect_view(
    ui: &mut egui::Ui,
    view: Option<&BisectView>,
    busy: bool,
    off: Option<&str>,
    keys_free: bool,
    selected: Option<&str>,
) -> Option<BisectAction> {
    let mut action = None;
    let Some(view) = view else {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.spinner();
            ui.label(RichText::new("Reading the bisect…").color(text_muted()));
        });
        return None;
    };
    let now = chrono::Utc::now().timestamp();
    let why = if busy { Some(BISECT_BUSY) } else { off };

    header(ui, view, why, &mut action);
    ui.add_space(8.0);
    match &view.phase {
        BisectPhase::Testing { .. } => {
            if let Some(current) = &view.current {
                test_card(ui, current, busy, why, now, &mut action);
            }
        }
        BisectPhase::Found { hash } => {
            let commit = view
                .rows
                .iter()
                .find(|(c, _)| &c.hash == hash)
                .map(|(c, _)| c);
            found_card(ui, commit, hash, why, now, &mut action);
        }
        BisectPhase::OnlySkipped => notice_card(
            ui,
            "Only skipped commits are left",
            "The first bad commit is the bad one or one of the skipped commits below: test one \
             of them (right-click it) or finish.",
            warning(),
        ),
        BisectPhase::NeedGood => notice_card(
            ui,
            "Pick a commit where it still worked",
            "Mark Good on the newest commit you know was fine. Git then checks out the commit \
             halfway between, and every answer halves the search.",
            info(),
        ),
        BisectPhase::NeedBad => notice_card(
            ui,
            "Pick a commit where it is broken",
            "Mark Bad on a commit that has the problem, usually the newest one.",
            info(),
        ),
    }
    ui.add_space(10.0);
    commit_list(ui, view, why, selected, now, &mut action);

    // G / B / S answer for the commit checked out, as long as no text field, dialog or menu has
    // the keyboard.
    if matches!(view.phase, BisectPhase::Testing { .. })
        && !busy
        && keys_free
        && !ui.ctx().egui_wants_keyboard_input()
    {
        let verdict = ui.input(|i| {
            if i.modifiers.any() {
                None
            } else if i.key_pressed(Key::G) {
                Some(BisectVerdict::Good)
            } else if i.key_pressed(Key::B) {
                Some(BisectVerdict::Bad)
            } else if i.key_pressed(Key::S) {
                Some(BisectVerdict::Skip)
            } else {
                None
            }
        });
        if let Some(verdict) = verdict {
            action = Some(BisectAction::Mark(verdict, None));
        }
    }
    action
}

fn header(
    ui: &mut egui::Ui,
    view: &BisectView,
    why: Option<&str>,
    action: &mut Option<BisectAction>,
) {
    egui::Frame::new()
        .fill(bg_tertiary())
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            crate::fit::row_with_trailing(
                ui,
                "bisect_header",
                240.0,
                |ui| {
                    if !matches!(view.phase, BisectPhase::Found { .. })
                        && crate::buttons::add_or_why(
                            ui,
                            why,
                            tinted_button("Stop Bisect", danger()),
                        )
                        .on_hover_text("End the bisect and check out the branch it started from")
                        .clicked()
                    {
                        *action = Some(BisectAction::Finish(None));
                    }
                },
                |ui| {
                    ui.label(
                        RichText::new("Bisect")
                            .font(font_heading())
                            .strong()
                            .color(text_bright()),
                    );
                    ui.add_space(8.0);
                    let summary = match &view.phase {
                        BisectPhase::Testing { remaining, steps } => format!(
                            "{remaining} commit{} left to check · about {steps} more answer{}",
                            if *remaining == 1 { "" } else { "s" },
                            if *steps == 1 { "" } else { "s" }
                        ),
                        BisectPhase::Found { .. } => "Search complete".to_string(),
                        BisectPhase::OnlySkipped => "Only skipped commits left".to_string(),
                        BisectPhase::NeedGood => {
                            "Searching for the first bad commit: mark a good one".to_string()
                        }
                        BisectPhase::NeedBad => {
                            "Searching for the first bad commit: mark a bad one".to_string()
                        }
                    };
                    let room = ui.available_width();
                    let galley =
                        crate::fit::elided(ui, &summary, font_body(), text_secondary(), room);
                    ui.label(galley);
                },
            );
        });
}

fn card(ui: &mut egui::Ui, tone: egui::Color32, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(mix(chrome(), tone, 0.06))
        .stroke(Stroke::new(1.0, tone.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(WINDOW_RADIUS))
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

/// Short hash, subject, author and age of `commit`.
fn commit_summary(ui: &mut egui::Ui, commit: &BisectCommit, now: i64) {
    ui.horizontal(|ui| {
        egui::Frame::new()
            .fill(accent().gamma_multiply(0.2))
            .corner_radius(CornerRadius::same(RADIUS))
            .inner_margin(egui::Margin::symmetric(6, 1))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(&commit.short)
                        .font(font_code())
                        .color(text_bright()),
                );
            });
        let room = ui.available_width();
        let subject = crate::fit::elided(ui, &commit.subject, font_heading(), text_bright(), room);
        ui.label(subject).on_hover_text(&commit.subject);
    });
    ui.label(
        RichText::new(format!(
            "{} · {}",
            commit.author,
            relative_age(commit.date, now)
        ))
        .font(font_small())
        .color(text_muted()),
    );
}

fn test_card(
    ui: &mut egui::Ui,
    commit: &BisectCommit,
    busy: bool,
    why: Option<&str>,
    now: i64,
    action: &mut Option<BisectAction>,
) {
    card(ui, accent(), |ui| {
        ui.label(
            RichText::new("TEST THIS COMMIT")
                .font(font_small())
                .strong()
                .color(accent()),
        );
        ui.add_space(4.0);
        commit_summary(ui, commit, now);
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "It is checked out in the working tree: build it or run your test (Terminal and \
                 Editor are in the toolbar), then say how it went.",
            )
            .font(font_small())
            .color(text_secondary()),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let size = vec2(104.0, 30.0);
            let answers = [
                (
                    solid_button("\u{E182} Good", Tone::Success),
                    BisectVerdict::Good,
                    crate::keys::Shortcut::BisectGood.hint("The problem is not there"),
                ),
                (
                    solid_button("\u{E4F6} Bad", Tone::Danger),
                    BisectVerdict::Bad,
                    crate::keys::Shortcut::BisectBad.hint("The problem is there"),
                ),
                (
                    egui::Button::new(RichText::new("Skip").font(font_body())).into(),
                    BisectVerdict::Skip,
                    crate::keys::Shortcut::BisectSkip
                        .hint("This commit can't be tested, for example it doesn't build"),
                ),
            ];
            for (button, verdict, hint) in answers {
                if crate::buttons::add_or_why(ui, why, button.min_size(size))
                    .on_hover_text(hint)
                    .clicked()
                {
                    *action = Some(BisectAction::Mark(verdict, None));
                }
            }
            if busy {
                ui.spinner();
            }
        });
    });
}

fn found_card(
    ui: &mut egui::Ui,
    commit: Option<&BisectCommit>,
    hash: &str,
    why: Option<&str>,
    now: i64,
    action: &mut Option<BisectAction>,
) {
    card(ui, danger(), |ui| {
        ui.horizontal(|ui| {
            let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            paint_codicon(ui.painter(), icon, Codicon::Warning, danger());
            ui.label(
                RichText::new("FIRST BAD COMMIT")
                    .font(font_small())
                    .strong()
                    .color(danger()),
            );
        });
        ui.add_space(4.0);
        match commit {
            Some(commit) => commit_summary(ui, commit, now),
            None => {
                ui.label(RichText::new(hash).font(font_code()).color(text_bright()));
            }
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new("Finishing ends the bisect and checks out the branch you started from.")
                .font(font_small())
                .color(text_secondary()),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if crate::buttons::add_or_why(
                ui,
                why,
                solid_button("Finish and Show in Graph", Tone::Accent).min_size(vec2(0.0, 30.0)),
            )
            .clicked()
            {
                *action = Some(BisectAction::Finish(Some(hash.to_string())));
            }
            if crate::buttons::add_or_why(
                ui,
                why,
                egui::Button::new("Finish").min_size(vec2(0.0, 30.0)),
            )
            .clicked()
            {
                *action = Some(BisectAction::Finish(None));
            }
        });
    });
}

fn notice_card(ui: &mut egui::Ui, title: &str, text: &str, tone: egui::Color32) {
    card(ui, tone, |ui| {
        ui.label(
            RichText::new(title)
                .font(font_heading())
                .strong()
                .color(text_bright()),
        );
        ui.label(
            RichText::new(text)
                .font(font_small())
                .color(text_secondary()),
        );
    });
}

fn commit_list(
    ui: &mut egui::Ui,
    view: &BisectView,
    why: Option<&str>,
    selected: Option<&str>,
    now: i64,
    action: &mut Option<BisectAction>,
) {
    let title = match view.phase {
        BisectPhase::NeedGood | BisectPhase::NeedBad => "COMMITS TO PICK FROM".to_string(),
        _ => {
            let candidates = view
                .rows
                .iter()
                .filter(|(_, m)| *m != BisectMark::Good)
                .count()
                + view.more;
            format!("CANDIDATES ({candidates}) AND GOOD COMMITS")
        }
    };
    ui.label(
        RichText::new(title)
            .font(font_small())
            .strong()
            .color(text_muted()),
    );
    ui.add_space(2.0);
    let current = view.current.as_ref().map(|c| c.hash.as_str());
    let testing = matches!(view.phase, BisectPhase::Testing { .. });
    let pick_verdict = match view.phase {
        BisectPhase::NeedBad => BisectVerdict::Bad,
        _ => BisectVerdict::Good,
    };
    egui::ScrollArea::vertical()
        .id_salt("bisect_rows")
        .auto_shrink([false, false])
        .show_rows(
            ui,
            ROW_HEIGHT,
            view.rows.len() + usize::from(view.more > 0),
            |ui, range| {
                // Mark Good / Mark Bad stay left of the scroll bar (review 2026-12-01b, B13).
                crate::inspector::panel_kit::keep_clear_of_scroll_bar(ui);
                for index in range {
                    let Some((commit, mark)) = view.rows.get(index) else {
                        ui.label(
                            RichText::new(format!("… {} more candidates", view.more))
                                .font(font_small())
                                .color(text_muted()),
                        );
                        continue;
                    };
                    let is_current = testing && current == Some(commit.hash.as_str());
                    let row = commit_row(
                        ui,
                        commit,
                        *mark,
                        pick_verdict,
                        why,
                        is_current,
                        selected == Some(commit.hash.as_str()),
                        now,
                    );
                    let response = row.response;
                    if row.pick_clicked && why == Some(BISECT_BUSY) {
                        // Its answer waits for the one running.
                    } else if row.pick_clicked {
                        *action = Some(BisectAction::Mark(pick_verdict, Some(commit.hash.clone())));
                    } else if response.clicked() {
                        *action = Some(BisectAction::Select(commit.hash.clone()));
                    }
                    if *mark != BisectMark::Pickable {
                        crate::popup::context_menu(
                            &response,
                            ("bisect-commit", &commit.hash),
                            |ui| {
                                for (label, verdict) in [
                                    ("Mark as Good", BisectVerdict::Good),
                                    ("Mark as Bad", BisectVerdict::Bad),
                                    ("Skip", BisectVerdict::Skip),
                                ] {
                                    if crate::buttons::add_or_why(ui, why, egui::Button::new(label))
                                        .clicked()
                                    {
                                        *action = Some(BisectAction::Mark(
                                            verdict,
                                            Some(commit.hash.clone()),
                                        ));
                                        crate::popup::close(ui);
                                    }
                                }
                            },
                        );
                    }
                }
            },
        );
}

struct RowResponse {
    response: egui::Response,
    pick_clicked: bool,
}

fn commit_row(
    ui: &mut egui::Ui,
    commit: &BisectCommit,
    mark: BisectMark,
    pick_verdict: BisectVerdict,
    why: Option<&str>,
    is_current: bool,
    selected: bool,
    now: i64,
) -> RowResponse {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let mut pick_clicked = false;
    if !ui.is_rect_visible(rect) {
        return RowResponse {
            response,
            pick_clicked,
        };
    }
    let painter = ui.painter_at(rect);
    if selected {
        paint_azzurrino_selection(&painter, rect.shrink2(vec2(0.0, 1.0)));
    } else if is_current {
        painter.rect_filled(
            rect.shrink2(vec2(0.0, 1.0)),
            CornerRadius::same(RADIUS),
            accent().gamma_multiply(0.14),
        );
    } else if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(RADIUS), bg_hover());
    }

    // What is known about the commit.
    let mark_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        crate::theme::icon_size(),
    );
    let (mark_text, mark_color) = match mark {
        BisectMark::Good => {
            paint_codicon(&painter, mark_rect, Codicon::Check, success());
            ("good", success())
        }
        BisectMark::Bad => {
            paint_codicon(&painter, mark_rect, Codicon::Close, danger());
            ("bad", danger())
        }
        BisectMark::Skipped => {
            paint_codicon(&painter, mark_rect, Codicon::Minus, text_muted());
            ("skipped", text_muted())
        }
        BisectMark::Untested if is_current => {
            painter.circle_filled(mark_rect.center(), 4.5, accent());
            painter.circle_stroke(mark_rect.center(), 6.5, Stroke::new(1.0, accent()));
            ("testing", accent())
        }
        BisectMark::Untested => {
            painter.circle_stroke(mark_rect.center(), 4.0, Stroke::new(1.2, text_dim()));
            ("", text_dim())
        }
        BisectMark::Pickable => {
            painter.circle_stroke(mark_rect.center(), 4.0, Stroke::new(1.2, text_dim()));
            ("", text_dim())
        }
    };

    let mut x = rect.left() + 30.0;
    painter.text(
        egui::pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        &commit.short,
        font_code(),
        text_muted(),
    );
    x += 70.0;
    if !mark_text.is_empty() {
        let galley = painter.layout_no_wrap(mark_text.to_string(), font_small(), mark_color);
        let pill = egui::Rect::from_min_size(
            egui::pos2(x, rect.center().y - 8.0),
            vec2(galley.size().x + 10.0, 16.0),
        );
        painter.rect_filled(
            pill,
            CornerRadius::same(RADIUS),
            mark_color.gamma_multiply(0.16),
        );
        painter.galley(pill.center() - galley.size() / 2.0, galley, mark_color);
        x = pill.right() + 8.0;
    }

    // Right: age, author, and the pick button while choosing the missing good or bad commit.
    let mut right = rect.right() - 8.0;
    if mark == BisectMark::Pickable {
        // The pick marks the missing end: good while waiting for a good commit, bad otherwise.
        let (label, word, color, tooltip) = match pick_verdict {
            BisectVerdict::Bad => (
                "Mark Bad",
                "bad",
                danger(),
                "Mark this commit as bad: it has the problem",
            ),
            _ => (
                "Mark Good",
                "good",
                success(),
                "Mark this commit as good: it did not have the problem",
            ),
        };
        let color = if why.is_none() { color } else { text_muted() };
        let galley = painter.layout_no_wrap(label.to_string(), font_small(), color);
        let button = egui::Rect::from_min_max(
            egui::pos2(right - galley.size().x - 16.0, rect.top() + 3.0),
            egui::pos2(right, rect.bottom() - 3.0),
        );
        let pick = ui
            .interact(
                button,
                ui.make_persistent_id(("bisect_pick", &commit.hash)),
                Sense::click(),
            )
            .on_hover_text(why.unwrap_or(tooltip));
        let name = format!("Mark {} {word}", commit.short);
        let pick = accessible(pick, egui::Role::Button, None, &name);
        if why.is_some() {
            pick.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, false, name.as_str())
            });
        }
        painter.rect_filled(
            button,
            CornerRadius::same(RADIUS),
            color.gamma_multiply(if pick.hovered() && why.is_none() {
                0.3
            } else {
                0.16
            }),
        );
        painter.galley(button.center() - galley.size() / 2.0, galley, color);
        pick_clicked = pick.clicked();
        right = button.left() - 8.0;
    }
    // The subject comes first: age and author only take what it does not need.
    let spare = right - x - 160.0;
    let age = relative_age(commit.date, now);
    let age_galley = painter.layout_no_wrap(age, font_small(), text_muted());
    if spare > age_galley.size().x + 12.0 {
        painter.galley(
            egui::pos2(
                right - age_galley.size().x,
                rect.center().y - age_galley.size().y / 2.0,
            ),
            age_galley.clone(),
            text_muted(),
        );
        right -= age_galley.size().x + 12.0;
        let author_room = (right - x - 200.0).clamp(0.0, 160.0);
        if author_room > 40.0 {
            let author =
                crate::fit::elided(ui, &commit.author, font_small(), text_muted(), author_room);
            painter.galley(
                egui::pos2(
                    right - author.size().x,
                    rect.center().y - author.size().y / 2.0,
                ),
                author.clone(),
                text_muted(),
            );
            right -= author.size().x + 12.0;
        }
    }
    let subject_color = if is_current || selected {
        text_bright()
    } else {
        text_primary()
    };
    crate::fit::paint_elided(
        &painter,
        egui::pos2(x, rect.center().y),
        egui::Align::Min,
        &commit.subject,
        font_body(),
        subject_color,
        (right - x).max(0.0),
    );

    let response = accessible(
        response,
        egui::Role::Button,
        Some(selected),
        &format!("{} {}", commit.short, commit.subject),
    );
    RowResponse {
        response,
        pick_clicked,
    }
}
