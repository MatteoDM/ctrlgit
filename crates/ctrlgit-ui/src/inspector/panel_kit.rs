//! Building blocks shared by the right-hand panels (working changes and the conflicts panel), so
//! the same kind of element looks and behaves the same everywhere.

use crate::buttons::*;
use crate::theme::*;
use egui::{Color32, Response, Ui, vec2};

pub const ACTION_HEIGHT: f32 = 32.0;

/// "▼ Title (n)" on the left and the section's actions, laid out right to left, on the right.
pub fn section_header(
    ui: &mut Ui,
    title: &str,
    count: usize,
    color: Color32,
    actions: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            actions(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("▼ {title} ({count})"))
                            .font(font_body())
                            .color(color)
                            .strong(),
                    )
                    .truncate(),
                );
            });
        });
    });
}

/// A small tinted button acting on a section, like "Stage all" or "Mark all resolved".
pub fn section_button(ui: &mut Ui, label: &str, color: Color32, enabled: bool) -> Response {
    ui.add_enabled(enabled, tinted_button(label, color))
}

/// The panel's main action (commit, continue), full width of `width`.
pub fn primary_button(ui: &mut Ui, label: &str, enabled: bool, width: f32) -> Response {
    ui.add_enabled(
        enabled,
        solid_button(label, Tone::Success).min_size(vec2(width, ACTION_HEIGHT)),
    )
}

/// An action that throws work away (abort), styled like the primary one in red.
pub fn danger_button(ui: &mut Ui, label: &str, width: f32) -> Response {
    ui.add(solid_button(label, Tone::Danger).min_size(vec2(width, ACTION_HEIGHT)))
}

/// "Commit Message" with a one-line summary and a multi-line description, shared by the
/// working-changes commit box and the merge commit of the conflicts panel. Returns whether
/// either field has the keyboard.
pub fn message_editor(
    ui: &mut Ui,
    id: &str,
    summary: &mut String,
    description: &mut String,
    summary_hint: &str,
) -> bool {
    let summary = ui.add_sized(
        vec2(ui.available_width(), 30.0),
        egui::TextEdit::singleline(summary)
            .id_salt((id, "summary"))
            .hint_text(summary_hint),
    );
    ui.add_space(3.0);
    let description = ui.add(
        egui::TextEdit::multiline(description)
            .id_salt((id, "description"))
            .desired_rows(4)
            .desired_width(f32::INFINITY)
            .hint_text("Description"),
    );
    summary.has_focus() || description.has_focus()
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
