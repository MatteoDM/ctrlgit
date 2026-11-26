//! The app's two on/off controls, drawn in the theme's colors with the keyboard focus shown:
//!
//! - [`Switch`]: a setting that takes effect as soon as it is flipped (the Settings pages, the
//!   Preferences window), as the switches of iOS and GitKraken's settings;
//! - [`CheckBox`]: an option of what a button will do next (*Amend*, *Sign-off*, *Sign* and
//!   *Push* in the commit box, *Clone submodules too* in a dialog), an item ticked in a list, a
//!   column of the graph or an entry of a menu.
//!
//! Both are added like egui's `Checkbox` (`ui.add(Switch::new(&mut on, "Label"))`), toggle on a
//! click and on Space or Enter while they have the keyboard, and are named for screen readers
//! and tests by their label (or the name given to one without a label).

use crate::theme::*;
use egui::{
    Color32, CornerRadius, Rect, Response, Role, Sense, Stroke, Ui, Vec2, Widget, WidgetInfo,
    WidgetText, pos2, vec2,
};
use std::sync::Arc;

/// The text beside a control, laid out to wrap in the room left of `width`.
fn label_galley(ui: &Ui, label: &str, width: f32) -> Option<Arc<egui::Galley>> {
    (!label.is_empty()).then(|| {
        WidgetText::from(egui::RichText::new(label).font(font_body())).into_galley(
            ui,
            Some(egui::TextWrapMode::Wrap),
            width.max(1.0),
            egui::TextStyle::Body,
        )
    })
}

/// The height of the label's first row: the control sits beside it, not in the middle of a
/// label that wraps onto several rows.
fn first_row_height(galley: Option<&Arc<egui::Galley>>, fallback: f32) -> f32 {
    galley
        .and_then(|g| g.rows.first())
        .map_or(fallback, |row| row.height())
        .max(fallback)
}

/// The ring a control with the keyboard focus gets, around `rect`.
fn focus_ring(ui: &Ui, rect: Rect, radius: f32) {
    ui.painter().rect_stroke(
        rect.expand(2.0),
        CornerRadius::same((radius + 2.0).round().clamp(0.0, 255.0) as u8),
        Stroke::new(FOCUS_RING_WIDTH, focus_border()),
        egui::epaint::StrokeKind::Outside,
    );
}

/// A sliding on/off switch, with its label to the right; without one ([`Switch::named`]) the
/// row it sits in says what it does.
#[must_use = "a switch does nothing until it is added to a Ui"]
pub struct Switch<'a> {
    on: &'a mut bool,
    label: String,
    name: String,
    color: Option<Color32>,
}

impl<'a> Switch<'a> {
    pub fn new(on: &'a mut bool, label: impl Into<String>) -> Self {
        let label = label.into();
        Switch {
            on,
            name: label.clone(),
            label,
            color: None,
        }
    }

    /// A switch with no text beside it, named `name` for screen readers and tests.
    pub fn named(on: &'a mut bool, name: impl Into<String>) -> Self {
        Switch {
            on,
            label: String::new(),
            name: name.into(),
            color: None,
        }
    }

    /// The label in `color` instead of the text's (an option that warns).
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }
}

/// The track's size: a pill a little taller than the interface text, in the proportions of
/// an iOS switch (51 by 31 points).
pub(crate) fn track_size() -> Vec2 {
    let h = ui_px(20.0).round();
    vec2((h * 51.0 / 31.0).round(), h)
}

impl Widget for Switch<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let track = track_size();
        let gap = ui_px(8.0);
        let galley = label_galley(ui, &self.label, ui.available_width() - track.x - gap);
        let text_size = galley.as_ref().map_or(Vec2::ZERO, |g| g.size());
        let size = vec2(
            track.x
                + if galley.is_some() {
                    gap + text_size.x
                } else {
                    0.0
                },
            text_size.y.max(track.y).max(ui.spacing().interact_size.y),
        );
        let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
        if response.clicked() {
            *self.on = !*self.on;
            response.mark_changed();
        }
        let (on, enabled) = (*self.on, ui.is_enabled());
        let label_color = self.color.unwrap_or_else(text_primary);
        response.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, on, &self.name));
        if !ui.is_rect_visible(rect) {
            return response;
        }

        let row_h = first_row_height(galley.as_ref(), track.y);
        let top = if galley.as_ref().is_some_and(|g| g.rows.len() > 1) {
            rect.top() + (row_h - track.y) * 0.5
        } else {
            rect.center().y - track.y * 0.5
        };
        let track_rect = Rect::from_min_size(pos2(rect.left(), top), track);
        let t = ui.ctx().animate_bool_responsive(response.id, on);
        let hovered = response.hovered() && enabled;
        // Off, a grey track that reads on the theme's background; on, the accent. The knob is
        // white in both, filling the track's height, as the switches of iOS and GitKraken.
        let grey = mix(ui.visuals().widgets.inactive.bg_fill, text_muted(), 0.55);
        let off_fill = if hovered {
            mix(grey, text_primary(), 0.15)
        } else {
            grey
        };
        let on_fill = if hovered { accent_hover() } else { accent() };
        let fill = mix(off_fill, on_fill, t);
        let stroke = Stroke::NONE;
        let radius = track.y * 0.5;
        let corner = CornerRadius::same(radius.round() as u8);
        let painter = ui.painter();
        painter.rect(
            track_rect,
            corner,
            fill,
            stroke,
            egui::epaint::StrokeKind::Inside,
        );
        // The knob fills the track but for a thin edge (2 points of 31 on iOS).
        let knob_r = radius - (track.y * 2.0 / 31.0).max(1.5);
        let left = track_rect.left() + radius;
        let right = track_rect.right() - radius;
        let knob = pos2(left + (right - left) * t, track_rect.center().y);
        // A soft shadow under the knob lifts it off a light track.
        painter.circle_filled(
            knob + vec2(0.0, 0.75),
            knob_r + 0.5,
            Color32::from_black_alpha(50),
        );
        painter.circle_filled(knob, knob_r, Color32::WHITE);
        if response.has_focus() {
            focus_ring(ui, track_rect, radius);
        }
        if let Some(galley) = galley {
            let y = if galley.rows.len() > 1 {
                rect.top()
            } else {
                rect.center().y - galley.size().y * 0.5
            };
            ui.painter()
                .galley(pos2(track_rect.right() + gap, y), galley, label_color);
        }
        response
    }
}

/// A check box in the theme's colors, its label to the right. In a menu it takes the menu's
/// width and lights up under the pointer, as the menu's other entries do.
#[must_use = "a check box does nothing until it is added to a Ui"]
pub struct CheckBox<'a> {
    checked: &'a mut bool,
    label: String,
    color: Option<Color32>,
    shortcut: Option<String>,
}

impl<'a> CheckBox<'a> {
    pub fn new(checked: &'a mut bool, label: impl Into<String>) -> Self {
        CheckBox {
            checked,
            label: label.into(),
            color: None,
            shortcut: None,
        }
    }

    /// The keys that do the same, at the right of a menu's entry, as a button's
    /// `shortcut_text`.
    pub fn shortcut(mut self, keys: impl Into<String>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    /// The label in `color` instead of the text's (an option that warns).
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }
}

impl Widget for CheckBox<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let side = ui_px(14.0).round();
        let gap = ui_px(6.0);
        let in_menu = ui.layout().horizontal_justify();
        let pad = if in_menu {
            ui.spacing().button_padding.x
        } else {
            0.0
        };
        let keys = self.shortcut.as_ref().map(|keys| {
            WidgetText::from(egui::RichText::new(keys).font(font_body())).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            )
        });
        let keys_w = keys.as_ref().map_or(0.0, |keys| {
            keys.size().x + ui.spacing().item_spacing.x * 2.0
        });
        // A menu's entry with its keys stays on one line, as a button's does: the menu takes
        // the width it needs.
        let label_room = if keys.is_some() {
            f32::INFINITY
        } else {
            ui.available_width() - side - gap - pad * 2.0
        };
        let galley = label_galley(ui, &self.label, label_room);
        let text_size = galley.as_ref().map_or(Vec2::ZERO, |g| g.size());
        let mut size = vec2(
            pad * 2.0
                + side
                + if galley.is_some() {
                    gap + text_size.x
                } else {
                    0.0
                }
                + keys_w,
            text_size.y.max(side).max(ui.spacing().interact_size.y),
        );
        if in_menu {
            size.x = size.x.max(ui.available_width());
        }
        let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
        if response.clicked() {
            *self.checked = !*self.checked;
            response.mark_changed();
        }
        let (checked, enabled) = (*self.checked, ui.is_enabled());
        let label_color = self.color.unwrap_or_else(text_primary);
        response
            .widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, checked, &self.label));
        if !ui.is_rect_visible(rect) {
            return response;
        }

        let hovered = response.hovered() && enabled;
        let widgets = &ui.visuals().widgets;
        if in_menu && hovered {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(RADIUS),
                widgets.hovered.weak_bg_fill,
            );
        }
        let row_h = first_row_height(galley.as_ref(), side);
        let top = if galley.as_ref().is_some_and(|g| g.rows.len() > 1) {
            rect.top() + (row_h - side) * 0.5
        } else {
            rect.center().y - side * 0.5
        };
        let box_rect = Rect::from_min_size(pos2(rect.left() + pad, top), Vec2::splat(side));
        let t = ui.ctx().animate_bool_responsive(response.id, checked);
        let on_fill = if hovered { accent_hover() } else { accent() };
        let fill = mix(ui.visuals().extreme_bg_color, on_fill, t);
        let edge = if hovered {
            widgets.hovered.bg_stroke.color
        } else {
            widgets.inactive.bg_stroke.color
        };
        let corner = CornerRadius::same(RADIUS_SMALL + 1);
        ui.painter().rect(
            box_rect,
            corner,
            fill,
            Stroke::new(1.0, mix(edge, on_fill, t)),
            egui::epaint::StrokeKind::Inside,
        );
        if checked {
            let r = box_rect.shrink(side * 0.22);
            let mark = on_accent().gamma_multiply(t.max(0.3));
            ui.painter().add(egui::Shape::line(
                vec![
                    pos2(r.left(), r.center().y + r.height() * 0.02),
                    pos2(r.left() + r.width() * 0.38, r.bottom() - r.height() * 0.08),
                    pos2(r.right(), r.top() + r.height() * 0.08),
                ],
                Stroke::new((side / 8.0).max(1.5), mark),
            ));
        }
        if response.has_focus() {
            focus_ring(ui, box_rect, f32::from(RADIUS_SMALL + 1));
        }
        if let Some(galley) = galley {
            let y = if galley.rows.len() > 1 {
                rect.top()
            } else {
                rect.center().y - galley.size().y * 0.5
            };
            ui.painter()
                .galley(pos2(box_rect.right() + gap, y), galley, label_color);
        }
        if let Some(keys) = keys {
            let at = pos2(
                rect.right() - pad - keys.size().x,
                rect.center().y - keys.size().y * 0.5,
            );
            ui.painter()
                .galley(at, keys, ui.visuals().weak_text_color());
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::{Role as AkRole, Toggled};
    use egui::{Event, Key, Modifiers, PointerButton, RawInput};

    /// One frame of a window with a switch and a check box, given `events`: where each was
    /// drawn and what accessibility tree it gave.
    struct Panel {
        ctx: egui::Context,
        switch: bool,
        check: bool,
        clock: f64,
    }

    impl Panel {
        fn new() -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            Panel {
                ctx,
                switch: false,
                check: false,
                clock: 0.0,
            }
        }

        /// Runs a frame with `events`; returns the rects of the two controls and the nodes
        /// (role, name, toggled) of the tree.
        fn frame(
            &mut self,
            events: Vec<Event>,
        ) -> ([Rect; 2], Vec<(AkRole, String, Option<Toggled>)>) {
            // A frame is 1/60 s: a press and its release a second apart are no click.
            self.clock += 1.0 / 60.0;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 200.0))),
                events,
                time: Some(self.clock),
                focused: true,
                ..Default::default()
            };
            let (switch, check) = (&mut self.switch, &mut self.check);
            let mut rects = [Rect::NOTHING; 2];
            let mut output = self.ctx.run_ui(input, |ui| {
                rects[0] = ui.add(Switch::new(switch, "Fetch on open")).rect;
                rects[1] = ui.add(CheckBox::new(check, "Amend")).rect;
            });
            output.textures_delta.clear();
            let nodes = output
                .platform_output
                .accesskit_update
                .map(|update| {
                    update
                        .nodes
                        .iter()
                        .filter_map(|(_, node)| {
                            Some((node.role(), node.label()?.to_string(), node.toggled()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            (rects, nodes)
        }

        fn click(&mut self, at: egui::Pos2) {
            self.frame(vec![Event::PointerMoved(at)]);
            for pressed in [true, false] {
                self.frame(vec![Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }

        fn key(&mut self, key: Key, modifiers: Modifiers) {
            for pressed in [true, false] {
                self.frame(vec![Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers,
                }]);
            }
        }
    }

    #[test]
    fn the_switch_and_the_check_box_are_named_and_toggle_on_a_click_and_on_the_keyboard() {
        let mut panel = Panel::new();
        let (rects, nodes) = panel.frame(Vec::new());
        assert!(
            nodes.contains(&(AkRole::Switch, "Fetch on open".into(), Some(Toggled::False))),
            "{nodes:?}"
        );
        assert!(
            nodes.contains(&(AkRole::CheckBox, "Amend".into(), Some(Toggled::False))),
            "{nodes:?}"
        );

        panel.click(rects[0].center());
        panel.click(rects[1].center());
        assert!(panel.switch && panel.check, "a click toggles each");
        let (_, nodes) = panel.frame(Vec::new());
        assert!(nodes.contains(&(AkRole::Switch, "Fetch on open".into(), Some(Toggled::True))));
        assert!(nodes.contains(&(AkRole::CheckBox, "Amend".into(), Some(Toggled::True))));

        // Tab to the switch, Space turns it off; Tab to the check box, Enter unticks it.
        panel.ctx.memory_mut(|m| m.surrender_focus(egui::Id::NULL));
        panel.key(Key::Tab, Modifiers::NONE);
        panel.key(Key::Space, Modifiers::NONE);
        assert!(!panel.switch, "Space toggles the switch with the keyboard");
        assert!(panel.check);
        panel.key(Key::Tab, Modifiers::NONE);
        panel.key(Key::Enter, Modifiers::NONE);
        assert!(
            !panel.check,
            "Enter toggles the check box with the keyboard"
        );
        assert!(!panel.switch);
    }

    #[test]
    fn a_switch_without_a_label_is_named_for_its_row() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut on = true;
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.add(Switch::named(&mut on, "Show avatars"));
        });
        output.textures_delta.clear();
        let update = output.platform_output.accesskit_update.expect("a tree");
        assert!(update.nodes.iter().any(|(_, node)| {
            node.role() == AkRole::Switch
                && node.label() == Some("Show avatars")
                && node.toggled() == Some(Toggled::True)
        }));
    }
}
