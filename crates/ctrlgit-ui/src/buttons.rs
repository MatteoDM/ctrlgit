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

/// A colored button. A fill of its own turns off what egui does to a button under the pointer
/// or with the keyboard, so this draws those states itself: lighter when hovered, darker while
/// pressed, a ring while it has the focus. Add it like the `egui::Button` it wraps.
#[must_use = "a button does nothing until it is added to a Ui"]
pub struct ToneButton {
    button: egui::Button<'static>,
    /// Whether the button has a fill of its own, and so needs its states drawn here.
    colored: bool,
}

impl ToneButton {
    fn colored(button: egui::Button<'static>) -> Self {
        Self {
            button,
            colored: true,
        }
    }

    /// The smallest size the button takes, like `egui::Button::min_size`.
    pub fn min_size(mut self, min_size: egui::Vec2) -> Self {
        self.button = self.button.min_size(min_size);
        self
    }
}

/// A plain button among colored ones (a row of answers laid out alike): egui draws its states.
impl From<egui::Button<'static>> for ToneButton {
    fn from(button: egui::Button<'static>) -> Self {
        Self {
            button,
            colored: false,
        }
    }
}

impl egui::Widget for ToneButton {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let response = ui.add(self.button);
        // Disabled, egui only fades a colored button a little, and a dialog's main action still
        // looked ready: the fill is washed toward the window's background as well.
        if self.colored && !response.enabled() && ui.is_rect_visible(response.rect) {
            ui.painter().rect_filled(
                response.rect,
                CornerRadius::same(RADIUS),
                ui.visuals().window_fill.gamma_multiply(0.6),
            );
        }
        if self.colored && response.enabled() && ui.is_rect_visible(response.rect) {
            let radius = CornerRadius::same(RADIUS);
            if response.is_pointer_button_down_on() {
                ui.painter()
                    .rect_filled(response.rect, radius, Color32::from_black_alpha(48));
            } else if response.hovered() {
                ui.painter().rect_filled(response.rect, radius, overlay(22));
            }
            paint_focus_ring(ui, &response, response.rect);
        }
        response
    }
}

/// A filled button for a dialog's or panel's main action.
pub fn solid_button(label: impl Into<String>, tone: Tone) -> ToneButton {
    let fill = tone.fill();
    ToneButton::colored(
        egui::Button::new(
            egui::RichText::new(label)
                .font(font_body())
                .strong()
                .color(text_on(fill)),
        )
        .fill(fill)
        .stroke(Stroke::new(1.0, mix(fill, tone.color(), 0.5)))
        .corner_radius(CornerRadius::same(RADIUS)),
    )
}

/// A small outlined button tinted with `color`, for actions on a section or a list
/// ("Stage all", "Discard Selected", "↖ Main").
pub fn tinted_button(label: impl Into<String>, color: Color32) -> ToneButton {
    ToneButton::colored(
        egui::Button::new(
            egui::RichText::new(label)
                .font(font_small())
                .color(color)
                .strong(),
        )
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.8)))
        .corner_radius(CornerRadius::same(RADIUS)),
    )
}

/// [`tinted_button`] around text already laid out, such as a name shortened to fit.
pub fn tinted_galley_button(galley: std::sync::Arc<egui::Galley>, color: Color32) -> ToneButton {
    ToneButton::colored(
        egui::Button::new(galley)
            .fill(color.gamma_multiply(0.14))
            .stroke(Stroke::new(1.0, color.gamma_multiply(0.8)))
            .corner_radius(CornerRadius::same(RADIUS)),
    )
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

/// Adds `widget`, off when `why` says why it can't act now: a dimmed control says why on hover,
/// never only after a click (milestone M5; interface review of 0.33, A7). The menus, the action
/// bar and the Settings pages use this, not `add_enabled` with a condition alone
/// (`no_menu_entry_is_off_without_a_reason`).
pub fn add_or_why(
    ui: &mut egui::Ui,
    why: Option<&str>,
    widget: impl egui::Widget,
) -> egui::Response {
    let response = ui.add_enabled(why.is_none(), widget);
    match why {
        Some(why) => response.on_disabled_hover_text(why),
        None => response,
    }
}

/// [`add_or_why`] for several entries at once: what `add` draws is off, and says `why` on
/// hover, when `why` is set.
pub fn ui_or_why<R>(
    ui: &mut egui::Ui,
    why: Option<&str>,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let shown = ui.add_enabled_ui(why.is_none(), add);
    match why {
        Some(why) => {
            egui::InnerResponse::new(shown.inner, shown.response.on_disabled_hover_text(why))
        }
        None => shown,
    }
}

/// The label of a menu entry that deletes or discards: red, as every such entry is (interface
/// review 0.33, X2), and muted while it can't run. The entry asks first, through
/// `request_destructive` or a dialog of its own.
pub fn danger_item(label: impl Into<String>, enabled: bool) -> egui::RichText {
    egui::RichText::new(label).color(if enabled { danger() } else { text_muted() })
}

/// The label of a menu entry that rewrites what a remote has (a force push): in the warning's
/// color (interface review 0.33, X12 and B2), muted while it can't run. The entry asks first.
pub fn warning_item(label: impl Into<String>, enabled: bool) -> egui::RichText {
    egui::RichText::new(label).color(if enabled { warning() } else { text_muted() })
}

/// A question asked in place, under what it is about, framed in the warning color: the
/// question, then *Cancel* and `yes`. `Some(true)` on `yes`, `Some(false)` on *Cancel*, `None`
/// while it waits. For what is removed from CtrlGit's own lists (a category, a server, a
/// token), where a dialog over the window would hide what is asked about.
pub fn inline_question(ui: &mut egui::Ui, question: &str, yes: &str) -> Option<bool> {
    let mut answer = None;
    egui::Frame::new()
        .inner_margin(egui::Margin::same(6))
        .corner_radius(CornerRadius::same(RADIUS_ROW))
        .stroke(Stroke::new(1.0, warning()))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(question)
                        .font(font_small())
                        .color(warning()),
                )
                .wrap(),
            );
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
                if ui.button(yes).clicked() {
                    answer = Some(true);
                }
            });
        });
    answer
}

/// Where [`copy_with_status`] leaves what the status bar says, for the app to show.
const COPIED: &str = "ctrlgit-copied";
/// The root of the repository shown, for [`copy_path_items`].
const SHOWN_ROOT: &str = "ctrlgit-shown-root";

/// Copies `text` and says so in the status bar, as every copy does (interface review 0.33, X13:
/// *Copy Remote URL* and *Copy File Path* copied in silence).
pub fn copy_with_status(ctx: &egui::Context, text: String, said: String) {
    ctx.copy_text(text);
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(COPIED), said));
    ctx.request_repaint();
}

/// What the last [`copy_with_status`] said, once.
pub fn take_copied(ctx: &egui::Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::unique(COPIED)))
}

/// Keeps the root of the repository shown, for the menus that copy a full path: written when
/// it changes, an `Arc` cloned otherwise.
pub fn set_shown_root(ctx: &egui::Context, root: &str) {
    ctx.data_mut(|d| {
        let id = egui::Id::unique(SHOWN_ROOT);
        if d.get_temp::<std::sync::Arc<str>>(id).as_deref() != Some(root) {
            d.insert_temp(id, std::sync::Arc::<str>::from(root));
        }
    });
}

/// *Copy Relative Path* and *Copy Full Path* of a file or folder of the repository shown, the
/// same two entries in every menu that copies a path (interface review 0.33, X13: *Copy File
/// Path* copied the relative one).
pub fn copy_path_items(ui: &mut egui::Ui, path: &str) {
    if ui.button("Copy Relative Path").clicked() {
        copy_with_status(
            ui.ctx(),
            path.to_string(),
            format!("Copied the relative path: {path}"),
        );
        crate::popup::close(ui);
    }
    let root = ui
        .ctx()
        .data(|d| d.get_temp::<std::sync::Arc<str>>(egui::Id::unique(SHOWN_ROOT)))
        .unwrap_or_default();
    if !root.is_empty() && ui.button("Copy Full Path").clicked() {
        let full = std::path::Path::new(&*root)
            .join(path)
            .to_string_lossy()
            .to_string();
        copy_with_status(
            ui.ctx(),
            full.clone(),
            format!("Copied the full path: {full}"),
        );
        crate::popup::close(ui);
    }
}
