//! The information card of the selected commit: message, who wrote and committed it and when,
//! the branches and tags on it, its parents and a summary of the changed files.

use crate::icons::*;
use crate::inspector::{InspectorAction, InspectorState};
use crate::theme::*;
use chrono::{DateTime, Local};
use ctrlgit_core::types::{CommitDetail, RepoState};
use egui::{Align2, Color32, CornerRadius, Sense, Stroke, Ui, vec2};

/// "Wed 22 Oct 2026, 19:48" in local time.
pub fn format_date(timestamp: i64) -> String {
    DateTime::from_timestamp(timestamp, 0)
        .map(|date| date.with_timezone(&Local).format("%a %d %b %Y, %H:%M").to_string())
        .unwrap_or_default()
}

/// "just now", "5 minutes ago", "3 hours ago", "2 days ago", "4 months ago", "2 years ago".
pub fn relative_age(timestamp: i64, now: i64) -> String {
    let seconds = (now - timestamp).max(0);
    let (value, unit) = match seconds {
        0..60 => return "just now".to_string(),
        60..3_600 => (seconds / 60, "minute"),
        3_600..86_400 => (seconds / 3_600, "hour"),
        86_400..2_592_000 => (seconds / 86_400, "day"),
        2_592_000..31_536_000 => (seconds / 2_592_000, "month"),
        _ => (seconds / 31_536_000, "year"),
    };
    format!("{value} {unit}{} ago", if value == 1 { "" } else { "s" })
}

/// The part of a commit message after its subject line.
pub fn message_description(message: &str) -> &str {
    message.split_once('\n').map(|(_, rest)| rest.trim()).unwrap_or("")
}

/// Up to two initials of a name, for the avatar.
pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace().filter_map(|word| word.chars().next());
    let first = words.next();
    let last = words.next_back();
    [first, last]
        .into_iter()
        .flatten()
        .flat_map(char::to_uppercase)
        .collect()
}

/// A stable colour per person, so the same author always looks the same.
fn avatar_color(email: &str) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(64, 156, 220),
        Color32::from_rgb(76, 175, 120),
        Color32::from_rgb(214, 132, 60),
        Color32::from_rgb(170, 110, 220),
        Color32::from_rgb(214, 84, 140),
        Color32::from_rgb(60, 180, 190),
        Color32::from_rgb(190, 160, 50),
        Color32::from_rgb(120, 130, 220),
    ];
    let hash = email
        .to_lowercase()
        .bytes()
        .fold(0u32, |acc, byte| acc.wrapping_mul(31).wrapping_add(u32::from(byte)));
    PALETTE[hash as usize % PALETTE.len()]
}

pub fn avatar(ui: &mut Ui, name: &str, email: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let color = avatar_color(email);
    ui.painter().circle_filled(rect.center(), size / 2.0, color.linear_multiply(0.85));
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initials(name),
        egui::FontId::proportional(size * 0.42),
        Color32::WHITE,
    );
}

/// One person row: avatar, name and email, and the date with its age underneath.
fn person_row(ui: &mut Ui, role: &str, name: &str, email: &str, date: i64, now: i64) {
    ui.horizontal(|ui| {
        avatar(ui, name, email, 32.0);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(name).font(font_body()).strong().color(COLOR_TEXT_BRIGHT))
                        .truncate(),
                )
                .on_hover_text(format!("{role}: {name} <{email}>"));
            });
            ui.add(egui::Label::new(egui::RichText::new(email).font(font_small()).color(COLOR_TEXT_MUTED)).truncate());
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("{role} {} · {}", format_date(date), relative_age(date, now)))
                        .font(font_small())
                        .color(COLOR_TEXT_DIM),
                )
                .truncate(),
            );
        });
    });
}

fn chip(ui: &mut Ui, icon: Codicon, text: &str, color: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(color.linear_multiply(0.14))
        .stroke(Stroke::new(1.0, color.linear_multiply(0.7)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let (icon_rect, _) = ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
            paint_codicon(ui.painter(), icon_rect, icon, color);
            ui.label(egui::RichText::new(text).font(font_small()).color(color));
        })
        .response
}

fn small_heading(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(font_small()).color(COLOR_TEXT_DIM));
}

/// The description scrolls once it is taller than `state.message_height` and shrinks to fit when
/// it is shorter. The handle below it sets that height; double-click restores the default.
fn message_body(ui: &mut Ui, state: &mut InspectorState, hash: &str, description: &str) {
    let max_height = state.message_height.clamp(MESSAGE_MIN_HEIGHT, MESSAGE_MAX_HEIGHT);
    let output = ui
        .scope(|ui| {
            // A solid bar, shown whenever the message is cut off, not only on hover.
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::vertical()
                .id_salt(("commit_message", hash))
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(description).font(font_small()).color(COLOR_TEXT_MUTED))
                            .wrap(),
                    );
                })
        })
        .inner;
    let overflows = output.content_size.y > output.inner_rect.height() + 1.0;

    let (rect, handle) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::click_and_drag());
    handle.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Splitter, true, "Resize commit message"));
    let handle = handle.on_hover_text("Drag to show more or less of the message (double-click to reset)");
    let active = handle.hovered() || handle.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    // A short grip, more visible while the message is cut off or the handle is in use.
    let color = if active {
        COLOR_ACCENT
    } else if overflows {
        COLOR_TEXT_DIM
    } else {
        COLOR_BORDER
    };
    let center = rect.center();
    ui.painter().line_segment(
        [center - vec2(14.0, 0.0), center + vec2(14.0, 0.0)],
        Stroke::new(if active { 2.0 } else { 1.5 }, color),
    );
    // The height follows the pointer from where the drag began, not frame deltas: egui may lay a
    // frame out twice, and adding the delta on each pass would run ahead of the mouse.
    let start_id = handle.id.with("start_height");
    if handle.drag_started() {
        // Starting from what is shown, so a short message does not need a long drag to react.
        let shown = output.inner_rect.height().min(max_height);
        ui.data_mut(|data| data.insert_temp(start_id, shown));
    }
    if handle.dragged() {
        let start = ui.data(|data| data.get_temp::<f32>(start_id)).unwrap_or(max_height);
        let origin = ui.input(|input| input.pointer.press_origin());
        if let (Some(origin), Some(pointer)) = (origin, handle.interact_pointer_pos()) {
            state.message_height = (start + pointer.y - origin.y).clamp(MESSAGE_MIN_HEIGHT, MESSAGE_MAX_HEIGHT);
        }
    }
    if handle.drag_stopped() {
        state.message_height_changed = true;
    }
    if handle.double_clicked() {
        state.message_height = ctrlgit_core::config::default_commit_message_height();
        state.message_height_changed = true;
    }
}

const MESSAGE_MIN_HEIGHT: f32 = 32.0;
const MESSAGE_MAX_HEIGHT: f32 = 1200.0;

/// Renders the card; clicking a parent asks to select it.
pub fn render_commit_info(
    ui: &mut Ui,
    state: &mut InspectorState,
    repo: &RepoState,
    d: &CommitDetail,
) -> Option<InspectorAction> {
    let mut action = None;
    let now = chrono::Utc::now().timestamp();

    ui.add_space(4.0);
    ui.add(
        egui::Label::new(egui::RichText::new(&d.subject).font(font_heading()).strong().color(Color32::WHITE))
            .wrap(),
    );
    let description = message_description(&d.body);
    if !description.is_empty() {
        ui.add_space(2.0);
        message_body(ui, state, &d.hash, description);
    }
    ui.add_space(8.0);

    person_row(ui, "Authored", &d.author, &d.email, d.date, now);
    // The committer only differs after a rebase, cherry-pick or amend by someone else.
    let committed_apart = d.committer != d.author || d.committer_email != d.email || (d.commit_date - d.date).abs() > 60;
    if committed_apart && !d.committer.is_empty() {
        ui.add_space(6.0);
        person_row(ui, "Committed", &d.committer, &d.committer_email, d.commit_date, now);
    }

    // Branches and tags on this commit.
    let branches: Vec<&str> = repo.branches.iter().filter(|b| b.hash == d.hash).map(|b| b.name.as_str()).collect();
    let remotes: Vec<&str> = repo
        .remote_branches
        .iter()
        .filter(|b| b.hash == d.hash)
        .map(|b| b.name.as_str())
        .collect();
    let tags: Vec<&str> = repo.tags.iter().filter(|t| t.hash == d.hash).map(|t| t.name.as_str()).collect();
    if !branches.is_empty() || !remotes.is_empty() || !tags.is_empty() {
        ui.add_space(8.0);
        small_heading(ui, "On");
        ui.horizontal_wrapped(|ui| {
            for name in branches {
                chip(ui, Codicon::GitBranch, name, COLOR_ACCENT);
            }
            for name in remotes {
                chip(ui, Codicon::Cloud, name, COLOR_TEXT_MUTED);
            }
            for name in tags {
                chip(ui, Codicon::Tag, name, COLOR_WARNING);
            }
        });
    }

    // Parents: one, or two (or more) for a merge; clicking one selects it.
    if !d.parents.is_empty() {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            small_heading(ui, if d.parents.len() > 1 { "Merge of" } else { "Parent" });
            for parent in &d.parents {
                let short = &parent[..7.min(parent.len())];
                let response = ui
                    .add(
                        egui::Button::new(egui::RichText::new(short).font(font_code()).color(COLOR_ACCENT_CYAN))
                            .frame(false),
                    )
                    .on_hover_text(format!("Select parent {parent}"));
                if response.clicked() {
                    action = Some(InspectorAction::SelectCommit(parent.clone()));
                }
            }
        });
    }

    // What changed, by kind, in the same colours as the file list.
    let count = |status: &str| d.files.iter().filter(|file| file.status == status).count();
    let kinds = [
        ("added", count("A"), COLOR_SUCCESS),
        ("modified", count("M"), COLOR_WARNING),
        ("deleted", count("D"), COLOR_DANGER),
        ("renamed", count("R"), COLOR_ACCENT_PURPLE),
    ];
    if kinds.iter().any(|(_, n, _)| *n > 0) {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            small_heading(ui, "Changes");
            for (label, n, color) in kinds {
                if n > 0 {
                    ui.label(egui::RichText::new(format!("{n} {label}")).font(font_small()).color(color));
                }
            }
        });
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_read_naturally() {
        let now = 1_000_000_000;
        assert_eq!(relative_age(now - 20, now), "just now");
        assert_eq!(relative_age(now - 60, now), "1 minute ago");
        assert_eq!(relative_age(now - 5 * 3_600, now), "5 hours ago");
        assert_eq!(relative_age(now - 2 * 86_400, now), "2 days ago");
        assert_eq!(relative_age(now - 400 * 86_400, now), "1 year ago");
        assert_eq!(relative_age(now + 100, now), "just now", "clock skew is not negative");
    }

    #[test]
    fn the_description_leaves_the_subject_out() {
        assert_eq!(message_description("subject"), "");
        assert_eq!(message_description("subject\n\nwhy it changed\nmore"), "why it changed\nmore");
    }

    #[test]
    fn initials_take_first_and_last_names() {
        assert_eq!(initials("Matteo Dal Molin"), "MM");
        assert_eq!(initials("ada"), "A");
        assert_eq!(initials(""), "");
    }
}
