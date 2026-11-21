//! The bar of the open repositories under the title bar: a tab for each one, the "+" that opens
//! another, and, when the tabs don't all fit in the window, a menu of the ones left out.
//!
//! A tab is never cut: the bar shows the tabs that fit whole, in their order, and lists the
//! others in the menu of the arrow beside the "+" (as VS Code's "…" lists the editors its tab
//! bar has no room for). The tab of the repository shown is always on the bar: when it is one of
//! those that don't fit, it takes the place of the last ones that do. The "+" and the arrow keep
//! their room at the right end of the bar, so neither is ever pushed out of the window.
//!
//! Each frame the bar lays out the tabs' names (egui keeps the laid out text, so a name is
//! measured once) and adds their widths: nothing it does asks git or the disk.

use super::*;
use egui::{Color32, Galley};
use std::sync::Arc;

/// Room between two tabs, and before the buttons after the last one.
const TAB_SPACING: f32 = 4.0;

/// The accessible name of the arrow that lists the tabs left out of the bar.
pub(super) const HIDDEN_TABS_MENU: &str = "More Repository Tabs";

/// What a tab shows of its repository: the name, `*` when it has changes, and the branch.
/// Read from the state the app already holds (the repository shown and the ones kept in the
/// background); a tab whose repository has not been read yet shows its folder's name.
pub(super) struct RepoTabFace<'a> {
    pub path: &'a str,
    pub label: String,
    pub active: bool,
}

/// The size of a tab's parts at the interface's text size.
struct TabMetrics {
    pad_left: f32,
    pad_right: f32,
    /// Between the icon, the name and the close button.
    gap: f32,
    icon: f32,
    close: Arc<Galley>,
    height: f32,
}

impl TabMetrics {
    fn new(ui: &egui::Ui) -> Self {
        let close = ui
            .painter()
            .layout_no_wrap("×".to_owned(), font_body(), text_dim());
        let text_h = ui.fonts_mut(|fonts| fonts.row_height(&font_small()));
        let icon = ui_px(12.0);
        Self {
            pad_left: 8.0,
            pad_right: 6.0,
            gap: 6.0,
            icon,
            height: (text_h.max(close.size().y).max(icon) + 6.0).round() + 2.0,
            close,
        }
    }

    /// The width of a tab whose name is `label_w` wide.
    fn width(&self, label_w: f32) -> f32 {
        (self.pad_left
            + self.icon
            + self.gap
            + label_w
            + self.gap
            + self.close.size().x
            + self.pad_right)
            .ceil()
    }

    /// The room a tab of width `width` leaves to its name.
    fn label_room(&self, width: f32) -> f32 {
        width
            - (self.pad_left
                + self.icon
                + self.gap
                + self.gap
                + self.close.size().x
                + self.pad_right)
    }
}

/// Which tabs the bar shows, in their order, given each tab's width, the one of the repository
/// shown, the room for the tabs when all of them fit (`room`) and when the menu's arrow takes
/// its place too (`room_with_menu`). The tabs not returned go to the menu.
///
/// The tabs that fit whole are shown from the first; when the active one is not among them, it
/// takes the place of the last ones until it fits. An active tab wider than the bar by itself is
/// shown alone (and its name shortened with "…" to fit).
pub(super) fn fit_tabs(
    widths: &[f32],
    active: Option<usize>,
    spacing: f32,
    room: f32,
    room_with_menu: f32,
) -> Vec<usize> {
    let total: f32 = widths.iter().sum::<f32>() + spacing * widths.len().saturating_sub(1) as f32;
    if total <= room {
        return (0..widths.len()).collect();
    }
    let mut shown = Vec::new();
    let mut used = 0.0;
    for (index, width) in widths.iter().enumerate() {
        let next = if shown.is_empty() {
            *width
        } else {
            used + spacing + width
        };
        if next > room_with_menu {
            break;
        }
        shown.push(index);
        used = next;
    }
    if let Some(active) = active.filter(|active| !shown.contains(active)) {
        let width = widths[active];
        while let Some(&last) = shown.last() {
            if used + spacing + width <= room_with_menu {
                break;
            }
            shown.pop();
            used = if shown.is_empty() {
                0.0
            } else {
                used - spacing - widths[last]
            };
        }
        shown.push(active);
    }
    shown
}

/// What a click on the bar asked for.
enum TabClick {
    Switch,
    Close,
}

impl CtrlGitApp {
    /// The faces of the open tabs, in the bar's order.
    pub(super) fn repo_tab_faces(&self) -> Vec<RepoTabFace<'_>> {
        self.open_repo_tabs
            .iter()
            .map(|path| {
                let active = *path == self.repo_root;
                let state = if active {
                    self.repo_state.as_ref()
                } else {
                    self.repo_cache
                        .iter()
                        .find(|cached| cached.root == *path)
                        .map(|cached| &cached.state)
                };
                let label = match state {
                    Some(state) => {
                        let mut label = state.name.clone();
                        if state.changes > 0 {
                            label.push('*');
                        }
                        let branch = state.branch.as_deref().unwrap_or("HEAD");
                        label.push_str(&format!(" ({branch})"));
                        label
                    }
                    None if active => format!("{} (HEAD)", repo_display_name(path)),
                    None => repo_display_name(path),
                };
                RepoTabFace {
                    path,
                    label,
                    active,
                }
            })
            .collect()
    }

    pub(super) fn render_repo_tabs_bar(
        &mut self,
        ui: &mut egui::Ui,
        next_open_repo: &mut Option<String>,
        next_close_tab: &mut Option<usize>,
    ) {
        let mut close_tab_idx: Option<usize> = None;
        let mut switch_to_tab: Option<String> = None;
        let mut trigger_new_tab = false;

        {
            let faces = self.repo_tab_faces();
            let metrics = TabMetrics::new(ui);
            let galleys: Vec<Arc<Galley>> = faces
                .iter()
                .map(|face| {
                    ui.painter().layout_no_wrap(
                        face.label.clone(),
                        font_small(),
                        tab_text_color(face.active),
                    )
                })
                .collect();
            let widths: Vec<f32> = galleys
                .iter()
                .map(|galley| metrics.width(galley.size().x))
                .collect();
            // The "+" and the arrow are icon buttons, as wide as they are high.
            let button = ui_px(12.0) + 6.0;
            let room = ui.available_width() - TAB_SPACING - button;
            let room_with_menu = room - TAB_SPACING - button;
            let active = faces.iter().position(|face| face.active);
            let shown = fit_tabs(&widths, active, TAB_SPACING, room, room_with_menu);
            let hidden: Vec<usize> = (0..faces.len()).filter(|i| !shown.contains(i)).collect();

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = TAB_SPACING;
                let room = if hidden.is_empty() {
                    room
                } else {
                    room_with_menu
                };
                for &index in &shown {
                    let face = &faces[index];
                    let width = widths[index].min(room.max(metrics.width(0.0)));
                    let galley = if width < widths[index] {
                        crate::fit::elided(
                            ui,
                            &face.label,
                            font_small(),
                            tab_text_color(face.active),
                            metrics.label_room(width),
                        )
                    } else {
                        galleys[index].clone()
                    };
                    match repo_tab(ui, &metrics, face, galley, width) {
                        Some(TabClick::Switch) if !face.active => {
                            switch_to_tab = Some(face.path.to_owned());
                        }
                        Some(TabClick::Close) => close_tab_idx = Some(index),
                        _ => {}
                    }
                }
                let mut buttons = |ui: &mut egui::Ui| {
                    if crate::icons::codicon_icon_button(
                        ui,
                        Codicon::Add,
                        12.0,
                        &crate::keys::Shortcut::NewTab.hint("Open repository in a new tab"),
                    )
                    .clicked()
                    {
                        trigger_new_tab = true;
                    }
                    if !hidden.is_empty()
                        && let Some(path) =
                            hidden_tabs_menu(ui, &metrics, &faces, &galleys, &hidden)
                    {
                        switch_to_tab = Some(path);
                    }
                };
                if hidden.is_empty() {
                    // Everything fits: the "+" follows the last tab, as in a browser.
                    buttons(ui);
                } else {
                    // The arrow and the "+" at the right end, where they stay while the tabs
                    // shown change.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), buttons);
                }
            });
        }

        if let Some(target) = switch_to_tab {
            *next_open_repo = Some(target);
        }
        if let Some(idx) = close_tab_idx {
            *next_close_tab = Some(idx);
        }
        if trigger_new_tab {
            self.open_repository_dialog();
        }
    }
}

fn tab_text_color(active: bool) -> Color32 {
    if active {
        text_bright()
    } else {
        text_primary()
    }
}

/// Draws a tab `width` wide with its name already laid out, and says what a click on it asked
/// for: a click on the name shows its repository, the "×" or a middle click closes it.
fn repo_tab(
    ui: &mut egui::Ui,
    metrics: &TabMetrics,
    face: &RepoTabFace<'_>,
    galley: Arc<Galley>,
    width: f32,
) -> Option<TabClick> {
    let (rect, _) = ui.allocate_exact_size(vec2(width, metrics.height), Sense::hover());
    let id = ui.scope_id().with(("repo_tab", face.path));
    let close_w = metrics.close.size().x;
    let close_rect = Rect::from_min_max(
        pos2(
            rect.right() - metrics.pad_right - close_w - 3.0,
            rect.top() + 2.0,
        ),
        pos2(rect.right() - 2.0, rect.bottom() - 2.0),
    );
    let tab_rect = Rect::from_min_max(rect.min, pos2(close_rect.left(), rect.bottom()));
    let tab = ui.interact(tab_rect, id.with("name"), Sense::click());
    let close = ui.interact(close_rect, id.with("close"), Sense::click());
    let hovered = tab.hovered() || close.hovered();
    if tab.hovered() || close.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if face.active {
            chrome()
        } else if hovered {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else {
            bg_secondary()
        };
        let stroke = if face.active {
            accent()
        } else {
            border_subtle()
        };
        painter.rect(
            rect,
            CornerRadius {
                nw: 4,
                ne: 4,
                sw: 2,
                se: 2,
            },
            fill,
            Stroke::new(1.0, stroke),
            egui::epaint::StrokeKind::Inside,
        );
        let icon_rect = Rect::from_center_size(
            pos2(
                rect.left() + metrics.pad_left + metrics.icon / 2.0,
                rect.center().y,
            ),
            vec2(metrics.icon, metrics.icon),
        );
        paint_codicon(
            painter,
            icon_rect,
            Codicon::Repo,
            if face.active { accent() } else { text_dim() },
        );
        let text_pos = pos2(
            icon_rect.right() + metrics.gap,
            rect.center().y - galley.size().y / 2.0,
        );
        painter.galley(text_pos, galley, tab_text_color(face.active));
        if close.hovered() {
            painter.rect_filled(
                close_rect,
                CornerRadius::same(crate::theme::RADIUS_SMALL),
                bg_active(),
            );
        }
        let close_color = if close.hovered() {
            text_bright()
        } else if face.active {
            text_primary()
        } else {
            text_dim()
        };
        painter.galley(
            pos2(
                close_rect.center().x - close_w / 2.0,
                rect.center().y - metrics.close.size().y / 2.0,
            ),
            metrics.close.clone(),
            close_color,
        );
    }

    let tab = crate::icons::accessible(tab, egui::Role::Tab, Some(face.active), &face.label)
        .on_hover_text(face.path);
    let close = crate::icons::accessible(
        close,
        egui::Role::Button,
        None,
        &format!("Close {}", face.label),
    )
    .on_hover_text("Close the tab (middle-click the tab also closes it)");
    if close.clicked() || tab.middle_clicked() {
        Some(TabClick::Close)
    } else if tab.clicked() {
        Some(TabClick::Switch)
    } else {
        None
    }
}

/// The arrow that lists the tabs left out of the bar, in the bar's order, each drawn as its tab
/// is (the icon, the name with `*` when it has changes, the branch). Returns the repository of
/// the one chosen.
fn hidden_tabs_menu(
    ui: &mut egui::Ui,
    metrics: &TabMetrics,
    faces: &[RepoTabFace<'_>],
    galleys: &[Arc<Galley>],
    hidden: &[usize],
) -> Option<String> {
    let count = hidden.len();
    let arrow = crate::icons::codicon_icon_button(ui, Codicon::ChevronDown, 12.0, "");
    let arrow = crate::icons::accessible(arrow, egui::Role::Button, None, HIDDEN_TABS_MENU)
        .on_hover_text(if count == 1 {
            "1 more repository tab".to_owned()
        } else {
            format!("{count} more repository tabs")
        });
    let mut chosen = None;
    egui::Popup::menu(&arrow).show(|ui| {
        let icon = metrics.icon;
        let widest = hidden
            .iter()
            .map(|&index| galleys[index].size().x)
            .fold(0.0, f32::max);
        let width = (8.0 + icon + metrics.gap + widest + 8.0)
            .min(ui_px(420.0))
            .min(ui.ctx().content_rect().width() - 32.0);
        ui.set_width(width);
        for &index in hidden {
            let face = &faces[index];
            let (rect, row) = ui.allocate_exact_size(vec2(width, list_row_h()), Sense::click());
            if ui.is_rect_visible(rect) {
                let painter = ui.painter();
                if row.hovered() || row.has_focus() {
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(crate::theme::RADIUS_ROW),
                        ui.visuals().widgets.hovered.weak_bg_fill,
                    );
                }
                let icon_rect = Rect::from_center_size(
                    pos2(rect.left() + 8.0 + icon / 2.0, rect.center().y),
                    vec2(icon, icon),
                );
                paint_codicon(painter, icon_rect, Codicon::Repo, text_dim());
                let left = icon_rect.right() + metrics.gap;
                let galley = crate::fit::elided(
                    ui,
                    &face.label,
                    font_small(),
                    text_primary(),
                    rect.right() - 8.0 - left,
                );
                painter.galley(
                    pos2(left, rect.center().y - galley.size().y / 2.0),
                    galley,
                    text_primary(),
                );
            }
            if row.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let row = crate::icons::accessible(row, egui::Role::MenuItem, None, &face.label)
                .on_hover_text(face.path);
            if row.clicked() {
                chosen = Some(face.path.to_owned());
                crate::popup::close(ui);
            }
        }
    });
    chosen
}

#[cfg(test)]
mod tests {
    use super::fit_tabs;

    #[test]
    fn every_tab_shows_when_they_all_fit() {
        assert_eq!(
            fit_tabs(&[100.0, 100.0, 100.0], Some(2), 4.0, 308.0, 280.0),
            [0, 1, 2]
        );
    }

    #[test]
    fn the_tabs_that_fit_whole_show_and_the_others_go_to_the_menu() {
        // 307 is too little for the three; with the arrow 280 holds two whole ones.
        assert_eq!(
            fit_tabs(&[100.0, 100.0, 100.0], Some(0), 4.0, 307.0, 280.0),
            [0, 1]
        );
        // Room for one: the active one, not the first.
        assert_eq!(
            fit_tabs(&[100.0, 100.0, 100.0], Some(1), 4.0, 307.0, 203.0),
            [1]
        );
        assert_eq!(
            fit_tabs(&[100.0, 100.0, 100.0], None, 4.0, 307.0, 203.0),
            [0]
        );
    }

    #[test]
    fn the_active_tab_takes_the_place_of_the_last_ones_that_fit() {
        assert_eq!(fit_tabs(&[100.0; 6], Some(5), 4.0, 400.0, 310.0), [0, 1, 5]);
        // A wide active tab takes the place of two.
        assert_eq!(
            fit_tabs(
                &[100.0, 100.0, 100.0, 100.0, 180.0],
                Some(4),
                4.0,
                420.0,
                400.0
            ),
            [0, 1, 4]
        );
    }

    #[test]
    fn an_active_tab_wider_than_the_bar_shows_alone() {
        assert_eq!(
            fit_tabs(&[100.0, 900.0, 100.0], Some(1), 4.0, 500.0, 470.0),
            [1]
        );
        assert_eq!(fit_tabs(&[900.0, 100.0], Some(0), 4.0, 500.0, 470.0), [0]);
    }
}
