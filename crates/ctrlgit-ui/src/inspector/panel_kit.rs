//! Building blocks shared by the right-hand panels (working changes and the conflicts panel), so
//! the same kind of element looks and behaves the same everywhere.

use crate::theme::*;
use egui::{Color32, CornerRadius, Response, Stroke, Ui, vec2};

/// Green of the button that completes the panel's main action (commit, continue).
const PRIMARY_FILL: Color32 = Color32::from_rgb(35, 134, 54);
const PRIMARY_STROKE: Color32 = Color32::from_rgb(46, 160, 67);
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
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(label).font(font_small()).color(color).strong())
            .fill(color.linear_multiply(0.12))
            .stroke(Stroke::new(1.0, color))
            .corner_radius(CornerRadius::same(3)),
    )
}

/// The panel's main action (commit, continue), full width of `width`.
pub fn primary_button(ui: &mut Ui, label: &str, enabled: bool, width: f32) -> Response {
    let button = egui::Button::new(
        egui::RichText::new(label)
            .font(font_body())
            .strong()
            .color(if enabled { Color32::WHITE } else { COLOR_TEXT_MUTED }),
    )
    .fill(if enabled { PRIMARY_FILL } else { COLOR_BG_TERTIARY })
    .stroke(Stroke::new(1.0, if enabled { PRIMARY_STROKE } else { COLOR_BORDER }))
    .corner_radius(CornerRadius::same(4))
    .min_size(vec2(width, ACTION_HEIGHT));
    ui.add_enabled(enabled, button)
}

/// An action that throws work away (abort), styled like the primary one in red.
pub fn danger_button(ui: &mut Ui, label: &str, width: f32) -> Response {
    ui.add(
        egui::Button::new(egui::RichText::new(label).font(font_body()).strong().color(Color32::WHITE))
            .fill(COLOR_DANGER.linear_multiply(0.85))
            .stroke(Stroke::new(1.0, COLOR_DANGER))
            .corner_radius(CornerRadius::same(4))
            .min_size(vec2(width, ACTION_HEIGHT)),
    )
}

/// "Commit Message" with a one-line summary and a multi-line description, shared by the
/// working-changes commit box and the merge commit of the conflicts panel.
pub fn message_editor(ui: &mut Ui, id: &str, summary: &mut String, description: &mut String, summary_hint: &str) {
    ui.add_sized(
        vec2(ui.available_width(), 30.0),
        egui::TextEdit::singleline(summary)
            .id_salt((id, "summary"))
            .hint_text(summary_hint),
    );
    ui.add_space(3.0);
    ui.add(
        egui::TextEdit::multiline(description)
            .id_salt((id, "description"))
            .desired_rows(4)
            .desired_width(f32::INFINITY)
            .hint_text("Description"),
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_split_and_join_back() {
        let (summary, description) = split_message("Merge branch 'x'\n\nConflicts:\n\tfile.c\n");
        assert_eq!(summary, "Merge branch 'x'");
        assert_eq!(description, "Conflicts:\n\tfile.c");
        assert_eq!(full_message(&summary, &description), "Merge branch 'x'\n\nConflicts:\n\tfile.c");
        assert_eq!(full_message("Only summary", "  "), "Only summary");
    }
}
