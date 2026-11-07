//! The few button looks the app uses, so the same kind of action looks the same everywhere and
//! follows the theme: plain buttons come from egui's visuals (see `theme::Palette::visuals`),
//! these are the colored ones.

use crate::theme::*;
use egui::{Color32, CornerRadius, Stroke};

/// What a colored button does, which picks its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// The usual next step (clone, compare, close settings).
    Accent,
    /// Completes the work (commit, continue, stage).
    Success,
    /// Risky but recoverable (force with lease, unstage).
    Warning,
    /// Throws work away (delete, discard, abort).
    Danger,
    /// Comparisons and stashes.
    Purple,
}

impl Tone {
    pub fn color(self) -> Color32 {
        match self {
            Tone::Accent => accent(),
            Tone::Success => success(),
            Tone::Warning => warning(),
            Tone::Danger => danger(),
            Tone::Purple => purple(),
        }
    }

    /// The solid fill: the accent as the theme defines it, the other colors (chosen to read as
    /// text) toned down towards the background.
    pub fn fill(self) -> Color32 {
        match self {
            Tone::Accent => accent(),
            tone => mix(bg_primary(), tone.color(), 0.78),
        }
    }
}

/// A filled button for a dialog's or panel's main action.
pub fn solid_button(label: impl Into<String>, tone: Tone) -> egui::Button<'static> {
    let fill = tone.fill();
    egui::Button::new(
        egui::RichText::new(label)
            .font(font_body())
            .strong()
            .color(text_on(fill)),
    )
    .fill(fill)
    .stroke(Stroke::new(1.0, mix(fill, tone.color(), 0.5)))
    .corner_radius(CornerRadius::same(RADIUS))
}

/// A small outlined button tinted with `color`, for actions on a section or a list
/// ("Stage all", "Discard Selected", "↖ Main").
pub fn tinted_button(label: impl Into<String>, color: Color32) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label)
            .font(font_small())
            .color(color)
            .strong(),
    )
    .fill(color.gamma_multiply(0.14))
    .stroke(Stroke::new(1.0, color.gamma_multiply(0.8)))
    .corner_radius(CornerRadius::same(RADIUS))
}

/// [`tinted_button`] around text already laid out, such as a name shortened to fit.
pub fn tinted_galley_button(
    galley: std::sync::Arc<egui::Galley>,
    color: Color32,
) -> egui::Button<'static> {
    egui::Button::new(galley)
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.8)))
        .corner_radius(CornerRadius::same(RADIUS))
}

/// One segment of a small switch ("Tree" / "Path"): highlighted while selected.
pub fn segment_button(label: impl Into<String>, selected: bool) -> egui::Button<'static> {
    let text = egui::RichText::new(label).font(font_small());
    let button = if selected {
        egui::Button::new(text.color(text_bright())).fill(bg_selected())
    } else {
        egui::Button::new(text.color(text_muted())).fill(Color32::TRANSPARENT)
    };
    button.corner_radius(CornerRadius::same(RADIUS))
}
