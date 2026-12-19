//! What a view of a file shows in its place while the file, or its blame, is read on a thread,
//! and when it can't be shown: too large, or the reason.

use crate::theme::*;
use egui::Ui;
use std::time::{Duration, Instant};

/// A read that ends before this shows nothing in between: most do, and a spinner for a few
/// frames would only flash.
pub const SAID_AFTER: Duration = Duration::from_millis(150);

/// What a view of a whole file says while it is read.
pub const READING: &str = "Reading the file…";

/// The whole text of a file for a view of it, read on a thread.
#[derive(Debug, Clone)]
pub enum FileText {
    /// Being read since.
    Reading(Instant),
    Text(std::sync::Arc<str>),
    /// Over `ops::DIFF_SIZE_LIMIT`, and not read unless asked: its size in bytes.
    TooLarge(u64),
    /// Why there is no text to show.
    Failed(String),
}

/// `what` ("Reading the file…") with a spinner, in the middle of the view; nothing for the
/// first [`SAID_AFTER`] of the read started at `since`.
pub fn render_reading(ui: &mut Ui, what: &str, since: Instant) {
    let left = SAID_AFTER.saturating_sub(since.elapsed());
    if !left.is_zero() {
        ui.ctx().request_repaint_after(left);
        return;
    }
    centered(ui, |ui| {
        ui.spinner();
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(what)
                .font(font_body())
                .color(text_muted()),
        );
    });
}

/// Why nothing is shown, in the middle of the view.
pub fn render_why(ui: &mut Ui, why: &str) {
    centered(ui, |ui| {
        ui.label(
            egui::RichText::new(why)
                .font(font_body())
                .color(text_muted()),
        );
    });
}

/// The place of a text too large to read unasked: `what` ("This diff") of `size` bytes, and why
/// it waits; `true` when the user asks to see it anyway.
pub fn render_too_large(ui: &mut Ui, what: &str, size: u64) -> bool {
    let mut show = false;
    centered(ui, |ui| {
        ui.label(
            egui::RichText::new(format!(
                "{what} is too large to show ({}).",
                ctrlgit_core::hex_diff::format_byte_size(size as usize)
            ))
            .font(font_heading())
            .color(text_primary()),
        );
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(
                "Its lines would take several times that in memory, and the window would stall \
                 while they are laid out.",
            )
            .font(font_small())
            .color(text_muted()),
        );
        ui.add_space(12.0);
        show = ui.button("Show Anyway").clicked();
    });
    show
}

fn centered(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.35).clamp(24.0, 260.0));
        add(ui);
    });
}
