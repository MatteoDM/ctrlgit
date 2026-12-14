//! Building blocks shared by the right-hand panels (working changes and the conflicts panel), so
//! the same kind of element looks and behaves the same everywhere.

use crate::buttons::*;
use crate::theme::*;
use egui::{Color32, Response, Ui, vec2};

pub const ACTION_HEIGHT: f32 = 32.0;

/// The button of a section's header (`section_header`): a [`section_button`] and what its
/// hover says.
pub struct SectionAction<'a> {
    pub label: &'a str,
    pub color: Color32,
    pub enabled: bool,
    pub hover: &'a str,
}

/// What a section's header did this frame.
pub struct SectionHeader {
    /// The section is open: its rows are drawn only then.
    pub open: bool,
    /// Its button was clicked.
    pub clicked: bool,
}

/// The id under which the section `title` of repository `root` keeps whether it is open: the
/// repository's own until its tab closes ([`crate::view_state`]).
pub fn section_header_id(ctx: &egui::Context, root: &str, title: &str) -> egui::Id {
    egui::Id::unique(("panel-section", crate::view_state::of(ctx, root), title))
}

/// A section's header: its title on the left, opened and closed by a click on it or on its
/// arrow as the sidebar's sections are (`disclosure::section_title`), and the section's button,
/// if any, on the right; a click on it never closes the section.
/// Open until closed, each repository (`root`) keeping its own.
pub fn section_header(
    ui: &mut Ui,
    root: &str,
    title: &str,
    count: usize,
    color: Color32,
    action: Option<SectionAction>,
) -> SectionHeader {
    let tinted: Vec<&str> = action.iter().map(|action| action.label).collect();
    let buttons = buttons_size(ui, &tinted, &[]);
    let mut clicked = false;
    let open = ui
        .horizontal(|ui| {
            // As tall as its button, as the row grew to it when laid out from the right.
            header_row(
                ui,
                ui.spacing().interact_size.y.max(buttons.y),
                buttons,
                |ui| {
                    crate::disclosure::section_title(
                        ui,
                        section_header_id(ui.ctx(), root, title),
                        egui::RichText::new(format!("{title} ({count})"))
                            .font(font_body())
                            .strong(),
                        color,
                        true,
                        false,
                    )
                },
                |ui| {
                    if let Some(action) = action {
                        clicked = section_button(ui, action.label, action.color, action.enabled)
                            .on_hover_text(action.hover)
                            .clicked();
                    }
                },
            )
        })
        .inner;
    SectionHeader { open, clicked }
}

/// A section header's row across the width left, `height` tall: `title` in what the buttons
/// leave, then `buttons`, of `buttons_size` ([`buttons_size`]), flush right and laid out left to
/// right, the title and the buttons centred on the row (a button taller than the row stands out
/// of it above and below, as before).
///
/// The title comes first and the buttons go from left to right so that Tab reaches them in the
/// order they are read: egui hands the keyboard on in the order widgets are laid out, and a row
/// laid out from its right edge gave it to the buttons first, right to left, and to the title
/// last (review 2026-12-01b, B14). Measuring the buttons first keeps them where the row laid out
/// from the right drew them.
pub fn header_row<R>(
    ui: &mut Ui,
    height: f32,
    buttons_size: egui::Vec2,
    title: impl FnOnce(&mut Ui) -> R,
    buttons: impl FnOnce(&mut Ui),
) -> R {
    let ltr = egui::Layout::left_to_right(egui::Align::Center);
    let buttons_width = buttons_size.x;
    ui.allocate_ui_with_layout(vec2(ui.available_width(), height), ltr, |ui| {
        let row = ui.max_rect();
        let gap = if buttons_width > 0.0 {
            ui.spacing().item_spacing.x
        } else {
            0.0
        };
        let title_width = (row.width() - buttons_width - gap).max(0.0);
        let shown = ui
            .allocate_ui_with_layout(vec2(title_width, height), ltr, title)
            .inner;
        let left = (row.right() - buttons_width).max(row.left());
        let room = egui::Rect::from_min_max(egui::pos2(left, row.top()), row.right_bottom());
        ui.scope_builder(egui::UiBuilder::new().max_rect(room).layout(ltr), buttons);
        shown
    })
    .inner
}

/// How wide a header's buttons are side by side, the spacing between them included, and how tall
/// the tallest is: its tinted ones ([`section_button`], in `font_small`) and its small ones
/// (`Ui::small_button`, in the body font). A button is its label and `button_padding` around it,
/// none above and below a small one, and at least `interact_size.y` tall unless small: egui takes
/// its outline out of the padding (`Frame::apply_stroke_and_expansion_without_layout_shift`).
pub fn buttons_size(ui: &Ui, tinted: &[&str], small: &[&str]) -> egui::Vec2 {
    let padding = ui.spacing().button_padding;
    let body = egui::TextStyle::Body.resolve(ui.style());
    let label = |text: &str, font: egui::FontId| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
            .size()
    };
    let tinted = tinted.iter().map(|text| {
        let size = label(text, font_small());
        vec2(
            size.x + 2.0 * padding.x,
            (size.y + 2.0 * padding.y).max(ui.spacing().interact_size.y),
        )
    });
    let small = small.iter().map(|text| {
        let size = label(text, body.clone());
        vec2(size.x + 2.0 * padding.x, size.y)
    });
    let buttons: Vec<egui::Vec2> = tinted.chain(small).collect();
    let gaps = buttons.len().saturating_sub(1) as f32 * ui.spacing().item_spacing.x;
    vec2(
        buttons.iter().map(|size| size.x).sum::<f32>() + gaps,
        buttons.iter().map(|size| size.y).fold(0.0, f32::max),
    )
}

/// A small tinted button acting on a section, like "Stage all" or "Mark all resolved".
pub fn section_button(ui: &mut Ui, label: &str, color: Color32, enabled: bool) -> Response {
    ui.add_enabled(enabled, tinted_button(label, color))
}

/// What an empty list says in its place: one quiet line, shortened to the panel's width, with
/// an icon when the emptiness is good news ("Working tree clean").
pub fn empty_note(ui: &mut Ui, icon: Option<(crate::icons::Codicon, Color32)>, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        if let Some((icon, color)) = icon {
            crate::icons::ui_codicon(ui, icon, ui_px(13.0), color);
        }
        ui.add(
            egui::Label::new(
                egui::RichText::new(text)
                    .font(font_small())
                    .color(text_muted()),
            )
            .truncate(),
        );
    });
}

/// The panel's main action (commit, continue), full width of `width`.
pub fn primary_button(ui: &mut Ui, label: &str, enabled: bool, width: f32) -> Response {
    let size = vec2(width, ACTION_HEIGHT);
    if enabled {
        return ui.add(solid_button(label, Tone::Success).min_size(size));
    }
    // What can't be done yet says what is missing: its words stay legible on a neutral fill,
    // where the action's own colour, faded, would leave them a dim green on green.
    ui.add_enabled(
        false,
        egui::Button::new(
            egui::RichText::new(label)
                .font(font_body())
                .color(text_bright()),
        )
        .fill(bg_tertiary())
        .min_size(size),
    )
}

/// An action that throws work away (abort), styled like the primary one in red.
pub fn danger_button(ui: &mut Ui, label: &str, width: f32) -> Response {
    ui.add(solid_button(label, Tone::Danger).min_size(vec2(width, ACTION_HEIGHT)))
}

/// "Commit Message" with a one-line summary and a multi-line description, shared by the
/// working-changes commit box and the merge commit of the conflicts panel. Returns whether
/// either field has the keyboard.
/// What the message editor did this frame.
pub struct MessageEditor {
    /// The summary or the description has the keyboard.
    pub focused: bool,
    /// ↑ (`true`, an older message) or ↓ pressed in the summary, for the box's history.
    pub history_step: Option<bool>,
}

pub fn message_editor(
    ui: &mut Ui,
    id: &str,
    summary: &mut String,
    description: &mut String,
    summary_hint: &str,
    focus: bool,
) -> MessageEditor {
    // A summary getting long shows its length beside the field, which makes room for it:
    // nothing is ever drawn over the text.
    let note = summary_length_note(summary.chars().count());
    // The fields' state (caret, undo history) is the repository's: the same box of another
    // repository undid into this one's message (review 2026-11-18, M36).
    let root: String = ui
        .ctx()
        .data(|d| d.get_temp(egui::Id::unique("ctrlgit_active_repo_root")))
        .unwrap_or_default();
    // The row is named: the field's own id hangs from it, and must not move when a line
    // appears above the editor (the warning under Amend), or the caret would be lost.
    let summary = ui
        .push_id((id, "summary row"), |ui| {
            ui.horizontal(|ui| {
            let note_w = note.as_ref().map_or(0.0, |(text, _)| {
                crate::fit::text_width(ui, text, font_small()) + ui.spacing().item_spacing.x
            });
            let field = ui.add_sized(
                vec2((ui.available_width() - note_w).max(40.0), 30.0),
                egui::TextEdit::singleline(summary)
                    .id_salt((id, "summary", &root))
                    .hint_text(summary_hint),
            );
            if focus {
                field.request_focus();
            }
            if let Some((text, color)) = note {
                ui.add(
                    egui::Label::new(egui::RichText::new(text).font(font_small()).color(color))
                        .selectable(false),
                )
                .on_hover_text(
                    "Characters in the summary. Short logs show about 50, and past 72 many tools cut it.",
                );
            }
            field
            })
            .inner
        })
        .inner;
    ui.add_space(3.0);
    let description = ui.add(
        egui::TextEdit::multiline(description)
            .id_salt((id, "description", &root))
            .desired_rows(4)
            .desired_width(f32::INFINITY)
            .hint_text("Description"),
    );
    // In the one-line summary ↑ and ↓ would only go to its ends: they go through the
    // history of the messages written before.
    let history_step = if summary.has_focus() {
        ui.input(|i| {
            if !i.modifiers.is_none() {
                None
            } else if i.key_pressed(egui::Key::ArrowUp) {
                Some(true)
            } else if i.key_pressed(egui::Key::ArrowDown) {
                Some(false)
            } else {
                None
            }
        })
    } else {
        None
    };
    MessageEditor {
        focused: summary.has_focus() || description.has_focus(),
        history_step,
    }
}

/// From how many characters a summary shows its length, and past how many it is long: the 50
/// and 72 of git's own conventions (`git log --oneline`, mail subjects).
pub const SUMMARY_NOTED_FROM: usize = 50;
pub const SUMMARY_LONG_FROM: usize = 72;

/// The length of a summary that is getting long, and the colour to write it in: quiet up to
/// 72 characters, the warning colour past them. Nothing for a short one.
fn summary_length_note(length: usize) -> Option<(String, Color32)> {
    (length > SUMMARY_NOTED_FROM).then(|| {
        let color = if length > SUMMARY_LONG_FROM {
            warning()
        } else {
            text_muted()
        };
        (length.to_string(), color)
    })
}

/// Joins a summary and a description into a commit message.
pub fn full_message(summary: &str, description: &str) -> String {
    if description.trim().is_empty() {
        summary.trim().to_string()
    } else {
        format!("{}\n\n{}", summary.trim(), description.trim())
    }
}

/// Splits a commit message into its summary line and the rest.
pub fn split_message(message: &str) -> (String, String) {
    let mut lines = message.lines();
    let summary = lines.next().unwrap_or_default().trim().to_string();
    let description = lines.collect::<Vec<_>>().join("\n").trim().to_string();
    (summary, description)
}

/// The scroll offset that puts `top..bottom` (a change, a row) in the middle of a view `view_h`
/// tall. One taller than the view starts `margin` below the view's top instead, so its
/// beginning shows rather than its middle.
pub fn centred_offset(top: f32, bottom: f32, view_h: f32, margin: f32) -> f32 {
    let centred = (top + bottom - view_h) * 0.5;
    centred.min(top - margin).max(0.0)
}

/// The scroll offset that brings row `row` of a list (rows `pitch` apart) into a view `view_h`
/// tall now scrolled to `offset`, or `None` when it is in view. A row near the view (an arrow
/// key, held down) scrolls just enough to show it at the edge; one farther away comes to the
/// middle. For lists that draw only the rows in view, where the row can't reveal itself.
pub fn reveal_row_offset(row: usize, pitch: f32, offset: f32, view_h: f32) -> Option<f32> {
    let top = row as f32 * pitch;
    let bottom = top + pitch;
    if view_h <= 0.0 {
        return Some(top);
    }
    if top >= offset - 0.5 && bottom <= offset + view_h + 0.5 {
        return None;
    }
    let near = view_h * 0.5;
    if top < offset && top >= offset - near {
        Some(top)
    } else if bottom > offset + view_h && bottom <= offset + view_h + near {
        Some(bottom - view_h)
    } else {
        Some(centred_offset(top, bottom, view_h, 0.0))
    }
}

/// Takes the space of a `height`-point row without drawing it when it is out of view, and
/// returns `true` then: a list of thousands of files costs what its visible rows cost.
pub fn skip_offscreen_row(ui: &mut Ui, height: f32) -> bool {
    let rect = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
    if ui.is_rect_visible(rect) {
        return false;
    }
    ui.allocate_space(rect.size());
    true
}

/// The width a list keeps free on its right for egui's scroll bar, so that the buttons at the end
/// of its rows are never under the bar and stay put whether the list scrolls or not.
///
/// egui's default scroll bars float: they take no width from the content, so a row's last
/// `bar_width` points lie under the bar when the list scrolls, and the bar, made after the rows,
/// takes the pointer there whether it shows thin or wide (its sensing rect is always the widest
/// one). The lane is the bar at its widest, with `bar_inner_margin` between it and the rows. A
/// solid bar (`ScrollStyle::solid`, not CtrlGit's) takes its own width from the content while the
/// content scrolls: nothing is kept for it.
pub fn scroll_bar_lane(ui: &Ui) -> f32 {
    let scroll = ui.spacing().scroll;
    if scroll.floating {
        scroll.bar_outer_margin + scroll.bar_width + scroll.bar_inner_margin
    } else {
        0.0
    }
}

/// Narrows the content of a vertical `ScrollArea` by `scroll_bar_lane`. Called first thing in
/// the area's content, before anything is laid out. The area must not shrink sideways to its
/// content (`auto_shrink([false, _])`): one that does narrows with it and draws its bar over the
/// rows again, 14 points to the left.
pub fn keep_clear_of_scroll_bar(ui: &mut Ui) {
    let width = (ui.available_width() - scroll_bar_lane(ui)).max(0.0);
    ui.set_max_width(width);
}

/// Draws with `row` the rows of a list of `count` rows, each `height` points tall, that are in
/// view, and takes the place of the others in one step before them and one after: a list of
/// 50 000 files costs what its visible rows cost, where `skip_offscreen_row` still takes a step
/// per row. `keep` is a row drawn wherever it is, the one being brought into view.
///
/// A row can move the cursor less than its height and the spacing (buttons allocated inside
/// it end higher): the rows out of view take the step the rows drawn last frame took, so the
/// list looks as when every row was drawn.
pub fn rows_in_view(
    ui: &mut Ui,
    count: usize,
    height: f32,
    keep: Option<usize>,
    mut row: impl FnMut(&mut Ui, usize),
) {
    let spacing = ui.spacing().item_spacing.y;
    let pitch_id = ui.scope_id().with(("rows_in_view_pitch", height.to_bits()));
    let pitch = ui
        .data(|d| d.get_temp::<f32>(pitch_id))
        .unwrap_or(height + spacing);
    let top = ui.cursor().min.y;
    let clip = ui.clip_rect();
    let first = (((clip.top() - top) / pitch).floor().max(0.0) as usize).min(count);
    let end = (((clip.bottom() - top) / pitch).ceil().max(0.0) as usize).clamp(first, count);
    let mut next = 0;
    let mut measured = None;
    let mut draw = |ui: &mut Ui, index: usize| {
        skip_rows(ui, index - next, pitch, spacing);
        let row_top = ui.cursor().min.y;
        row(ui, index);
        measured.get_or_insert(ui.cursor().min.y - row_top);
        next = index + 1;
    };
    let keep = keep.filter(|&index| index < count && !(first..end).contains(&index));
    if let Some(index) = keep.filter(|&index| index < first) {
        draw(ui, index);
    }
    for index in first..end {
        draw(ui, index);
    }
    if let Some(index) = keep.filter(|&index| index >= end) {
        draw(ui, index);
    }
    skip_rows(ui, count - next, pitch, spacing);
    if let Some(step) = measured.filter(|step| *step > 0.0 && (step - pitch).abs() > 0.01) {
        ui.data_mut(|d| d.insert_temp(pitch_id, step));
        ui.ctx().request_repaint();
    }
}

/// Takes the place of `rows` rows, as drawing them would: each row's height and the spacing
/// after it.
fn skip_rows(ui: &mut Ui, rows: usize, pitch: f32, spacing: f32) {
    if rows > 0 {
        ui.allocate_space(vec2(ui.available_width(), rows as f32 * pitch - spacing));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_comes_to_the_middle_unless_it_is_taller_than_the_view() {
        // 20 points tall, far down a 400-point view: its middle at the view's middle.
        assert_eq!(centred_offset(1000.0, 1020.0, 400.0, 30.0), 810.0);
        // Near the start: never above the content.
        assert_eq!(centred_offset(50.0, 70.0, 400.0, 30.0), 0.0);
        // Taller than the view: its start shows, `margin` below the view's top.
        assert_eq!(centred_offset(1000.0, 1600.0, 400.0, 30.0), 970.0);
    }

    #[test]
    fn a_row_stepped_to_scrolls_just_into_view_and_one_far_away_to_the_middle() {
        let (pitch, view_h) = (20.0, 200.0);
        // Rows 10..20 are in view at offset 200.
        assert_eq!(reveal_row_offset(12, pitch, 200.0, view_h), None);
        // The rows just below and above: shown at the edge, as an arrow key held down walks.
        assert_eq!(reveal_row_offset(20, pitch, 200.0, view_h), Some(220.0));
        assert_eq!(reveal_row_offset(9, pitch, 200.0, view_h), Some(180.0));
        // A few rows past the edge (several key presses in one frame): still at the edge.
        assert_eq!(reveal_row_offset(23, pitch, 200.0, view_h), Some(280.0));
        // Far away: in the middle.
        assert_eq!(reveal_row_offset(100, pitch, 200.0, view_h), Some(1910.0));
        assert_eq!(reveal_row_offset(0, pitch, 2000.0, view_h), Some(0.0));
        // The list not laid out yet: the row at the top.
        assert_eq!(reveal_row_offset(7, pitch, 0.0, 0.0), Some(140.0));
    }

    /// 50 000 rows: only those in view are drawn, each where a list drawing every row would
    /// put it, the content keeps the height of all of them, and the row to bring into view is
    /// drawn wherever it is.
    #[test]
    fn a_long_list_draws_the_rows_in_view_where_they_belong() {
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(300.0, 400.0),
            )),
            ..Default::default()
        };
        let frame = |offset: f32, keep: Option<usize>| {
            let mut drawn = Vec::new();
            let mut content = 0.0;
            let mut output = ctx.run_ui(input(), |ui| {
                let out = egui::ScrollArea::vertical()
                    .vertical_scroll_offset(offset)
                    .show(ui, |ui| {
                        let spacing = ui.spacing().item_spacing.y;
                        let origin = ui.cursor().min.y;
                        rows_in_view(ui, 50_000, 20.0, keep, |ui, index| {
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(100.0, 20.0), egui::Sense::hover());
                            let expected = origin + index as f32 * (20.0 + spacing);
                            assert!(
                                (rect.top() - expected).abs() < 0.5,
                                "row {index} at {}, not {expected}",
                                rect.top()
                            );
                            drawn.push(index);
                        });
                    });
                content = out.content_size.y;
            });
            output.textures_delta.clear();
            (drawn, content)
        };
        let spacing = ctx.global_style().spacing.item_spacing.y;
        let (drawn, content) = frame(0.0, None);
        assert_eq!(drawn.first(), Some(&0));
        assert!(drawn.len() <= 22, "{} rows drawn", drawn.len());
        assert!((content - (50_000.0 * (20.0 + spacing) - spacing)).abs() < 1.0);

        let (drawn, _) = frame(20_000.0 * (20.0 + spacing), Some(49_999));
        assert!(drawn.contains(&20_000) && drawn.contains(&20_010));
        assert_eq!(drawn.last(), Some(&49_999), "the row to bring into view");
        assert!(drawn.len() <= 23, "{} rows drawn", drawn.len());

        let (drawn, _) = frame(20_000.0 * (20.0 + spacing), Some(3));
        assert_eq!(drawn.first(), Some(&3));
    }

    /// The working changes' rows end with buttons allocated inside them, so each moves the
    /// cursor less than its height and the spacing: the rows out of view take the step the rows
    /// drawn take, and the rows still fill the view after a long scroll (they stopped short).
    #[test]
    fn rows_that_step_less_than_their_height_still_fill_the_view() {
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(300.0, 400.0),
            )),
            ..Default::default()
        };
        let mut drawn = Vec::new();
        let mut bottom = 0.0;
        let mut view = egui::Rect::NOTHING;
        for _ in 0..3 {
            drawn.clear();
            let mut output = ctx.run_ui(input(), |ui| {
                let out = egui::ScrollArea::vertical()
                    .vertical_scroll_offset(100_000.0)
                    .show(ui, |ui| {
                        rows_in_view(ui, 50_000, 20.0, None, |ui, index| {
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(100.0, 20.0), egui::Sense::hover());
                            // A button in the row, ending above the row's bottom.
                            let button =
                                egui::Rect::from_center_size(rect.center(), vec2(16.0, 16.0));
                            ui.allocate_rect(button, egui::Sense::click());
                            bottom = rect.bottom();
                            drawn.push(index);
                        });
                    });
                view = out.inner_rect;
            });
            output.textures_delta.clear();
        }
        assert!(drawn.len() > 10, "{} rows drawn", drawn.len());
        assert!(
            bottom >= view.bottom(),
            "the last row drawn ({bottom}) reaches the bottom of the view ({})",
            view.bottom()
        );
    }

    #[test]
    fn only_a_summary_getting_long_shows_its_length() {
        assert_eq!(summary_length_note(0), None);
        assert_eq!(summary_length_note(SUMMARY_NOTED_FROM), None);
        let (text, quiet) = summary_length_note(SUMMARY_NOTED_FROM + 1).expect("noted");
        assert_eq!(text, "51");
        let (_, at_limit) = summary_length_note(SUMMARY_LONG_FROM).expect("noted");
        assert_eq!(quiet, at_limit, "72 characters are still fine");
        let (text, long) = summary_length_note(SUMMARY_LONG_FROM + 1).expect("noted");
        assert_eq!(text, "73");
        assert_eq!(long, warning());
        assert_ne!(long, quiet);
    }

    #[test]
    fn messages_split_and_join_back() {
        let (summary, description) = split_message("Merge branch 'x'\n\nConflicts:\n\tfile.c\n");
        assert_eq!(summary, "Merge branch 'x'");
        assert_eq!(description, "Conflicts:\n\tfile.c");
        assert_eq!(
            full_message(&summary, &description),
            "Merge branch 'x'\n\nConflicts:\n\tfile.c"
        );
        assert_eq!(full_message("Only summary", "  "), "Only summary");
    }
}
