//! Closing the menu or popup a click was in.
//!
//! egui's `Ui::close` closes the first closable container above the `Ui`, whatever it is. Inside a
//! menu, a context menu or a combo box's list that is the menu, as meant; anywhere else it is the
//! next one up, which in a `Window` is the window's body: called after a combo box, outside its
//! list, it folded the Create Pull Request window down to its title bar for the rest of the
//! session. `Ui::close` is therefore disallowed (`clippy.toml`), and the code says what it closes:
//! [`close`] for the menu or popup it is in, `Ui::close_kind` for anything else.
//!
//! A context menu is kept open under an id, and egui's `Response::context_menu` takes the
//! widget's: for a row of a list made with `allocate_exact_size`, a counter of the frame, so the
//! open menu belongs to a place in the list, not to what was right-clicked. When a refresh or a
//! fetch added a row above, the same menu showed the branch, commit or file now in that place
//! and acted on it (review 2026-11-18, A7, A8, A13). `Response::context_menu` is disallowed
//! (`clippy.toml`): [`context_menu`] keeps the menu under a key naming what it is for.

use egui::{InnerResponse, Response, Ui, UiKind};

/// Closes the menu or popup `ui` is in (a menu, a context menu, a combo box's list): the nearest
/// one above it, and never a window, a panel or a collapsing section. Called anywhere else it
/// closes nothing, and in a debug build (the tests) it panics, so that the call is moved inside
/// the menu it was meant for.
pub fn close(ui: &Ui) {
    let kind = ui
        .stack()
        .iter()
        .filter_map(|frame| frame.kind())
        .find(|kind| matches!(kind, UiKind::Menu | UiKind::Popup));
    match kind {
        Some(kind) => ui.close_kind(kind),
        None => {
            debug_assert!(
                false,
                "popup::close outside a menu or popup: it would close nothing"
            );
            log::warn!("popup::close outside a menu or popup");
        }
    }
}

/// The id a context menu is kept open under: what it is for, never where it is drawn.
fn menu_id(key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique(("ctrlgit-context-menu", key))
}

/// The context menu of `response`, opened by a secondary click, kept open under `key`: what
/// the menu acts on and the list it is in (`("local-branch", name)`, `("unstaged-file",
/// path)`), unique among the menus of a frame. When the list changes while the menu is open,
/// the menu stays with the row of that key, wherever it is drawn now, or closes when the row is
/// gone. A widget whose id is already its own (`ui.interact` with a persistent id) passes its
/// `response.id`.
pub fn context_menu<R>(
    response: &Response,
    key: impl std::hash::Hash + std::fmt::Debug,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    egui::Popup::context_menu(response)
        .id(menu_id(key))
        .show(add_contents)
}

/// The widest a menu that names what it acts on gets, in points at the default interface font
/// size (it grows with the font), less on a narrow window: its entries are cut with "…" past it and
/// shown whole on hover. Before, such a menu was as wide as the window, a remote branch's or a
/// file's *Filter Graph by '…'* with a long path too (review of 0.31, minor 18).
pub const MENU_MAX_WIDTH: f32 = 420.0;

/// [`context_menu`] for a menu whose entries name what it acts on (a branch's: *Rebase 'x'
/// onto 'y'*, *Delete Branch 'x'*; a file's *Filter Graph by 'path'*), which a long name made
/// wider or taller than the window: it is as wide as its longest entry up to [`MENU_MAX_WIDTH`]
/// (less on a narrow window), measured when it opens; its entries are cut with "…" past it and
/// shown whole in a tooltip on hover, and its body scrolls inside the window, so its last
/// entries stay reachable at a large font.
pub fn window_sized_context_menu<R>(
    response: &Response,
    key: impl std::hash::Hash + std::fmt::Debug,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    context_menu(response, key, |ui| within_window(ui, add_contents))
}

/// The widest a window-sized menu gets in this window: [`MENU_MAX_WIDTH`] at this font size,
/// less the room the window lacks (the menu's frame and a margin from its edges).
pub fn menu_width(ctx: &egui::Context) -> f32 {
    let screen = ctx.content_rect();
    (MENU_MAX_WIDTH * crate::theme::ui_font_scale_from_default())
        .min(screen.width() - 40.0)
        .max(160.0)
}

/// The body of a menu kept inside the window: see [`window_sized_context_menu`]. A menu opened
/// from a button (`egui::Popup::menu`) puts its body in it the same way.
///
/// As wide as its longest entry up to [`menu_width`]: the frame that measures the menu offers
/// that much, and the frames after it the width measured. Offering the cap on every frame
/// made every menu that wide, since its entries and separators fill the width offered.
pub fn within_window<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let cap = menu_width(ui.ctx());
    if ui.is_sizing_pass() {
        ui.set_max_width(cap);
    } else {
        ui.set_max_width(ui.available_width().min(cap));
    }
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
    let screen = ui.ctx().content_rect();
    let max_height = (screen.height() - 40.0).max(120.0);
    let layer = ui.layer_id();
    let first_shape = ui
        .ctx()
        .graphics(|g| g.get(layer).map_or(0, |list| list.next_idx().0));
    // As tall as its entries up to the window's height, even when opened low in the window:
    // egui then moves it up whole, as it did before it scrolled, instead of it scrolling in
    // the room below the pointer.
    let inner = from_the_top_when_opened(
        ui,
        egui::ScrollArea::vertical()
            .max_height(max_height)
            .min_scrolled_height(max_height)
            .auto_shrink([true, true]),
    )
    .show(ui, add_contents)
    .inner;
    whole_on_hover(ui.ctx(), layer, &cut_texts(ui.ctx(), layer, first_shape));
    inner
}

/// The texts cut with "…" among the shapes `layer` got from `first_shape` on: where each is
/// drawn and its whole text.
fn cut_texts(
    ctx: &egui::Context,
    layer: egui::LayerId,
    first_shape: usize,
) -> Vec<(egui::Rect, String)> {
    fn collect(shape: &egui::Shape, out: &mut Vec<(egui::Rect, String)>) {
        match shape {
            egui::Shape::Text(text) if text.galley.elided => {
                out.push((text.visual_bounding_rect(), text.galley.job.text.clone()));
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    ctx.graphics_mut(|g| {
        if let Some(list) = g.get_mut(layer) {
            for idx in first_shape..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(idx), |clipped| {
                    collect(&clipped.shape, &mut out);
                });
            }
        }
    });
    out
}

/// Shows the whole text of the entry under the pointer when it was cut with "…" (`cut`, in the
/// menu's `layer`), in a tooltip after the one the entry may have of its own. A label cut
/// shows its own (egui's `show_tooltip_when_elided`): only an entry that is clicked, not
/// dragged, gets one here.
fn whole_on_hover(ctx: &egui::Context, layer: egui::LayerId, cut: &[(egui::Rect, String)]) {
    if cut.is_empty() {
        return;
    }
    // The menu's own area senses clicks too, over the whole menu: the pointer on a separator,
    // on a label or on a disabled entry hovers it. Only the smallest widget around a cut text
    // is that text's entry.
    let menu_area = layer.id.with("move");
    let hovered: Vec<egui::WidgetRect> = ctx.viewport(|vp| {
        vp.interact_widgets
            .hovered
            .iter()
            .filter_map(|id| vp.this_pass.widgets.get(*id).copied())
            .filter(|w| {
                w.layer_id == layer
                    && w.id != menu_area
                    && w.sense.senses_click()
                    && !w.sense.senses_drag()
            })
            .collect()
    });
    let entry = cut.iter().find_map(|(rect, text)| {
        hovered
            .iter()
            .filter(|w| w.rect.contains(rect.center()))
            .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()))
            .map(|w| (*w, text))
    });
    if let Some((widget, text)) = entry {
        let Some(response) = ctx.read_response(widget.id) else {
            return;
        };
        // The icon of the icon font the entry starts with says nothing more here.
        let text = text
            .trim_start_matches(|c: char| ('\u{E000}'..='\u{F8FF}').contains(&c))
            .trim_start();
        if widget.enabled {
            response.on_hover_text(text);
        } else {
            response.on_disabled_hover_text(text);
        }
    }
}

/// `area`, the body of a menu or a dialog kept under a fixed id, scrolled back to its top on the
/// frame it opens: egui keeps a scroll area's offset under its id, and the menu opened again
/// showed the entries where it was left, its first ones out of view.
pub fn from_the_top_when_opened(ui: &Ui, area: egui::ScrollArea) -> egui::ScrollArea {
    let seen = ui.scope_id().with("ctrlgit-menu-drawn-on-pass");
    let pass = ui.ctx().cumulative_pass_nr();
    let last = ui.data(|d| d.get_temp::<u64>(seen));
    ui.data_mut(|d| d.insert_temp(seen, pass));
    if last.is_none_or(|last| last + 1 < pass) {
        area.vertical_scroll_offset(0.0)
    } else {
        area
    }
}

/// Whether the context menu kept under `key` ([`context_menu`]) is open.
pub fn context_menu_open(ctx: &egui::Context, key: impl std::hash::Hash + std::fmt::Debug) -> bool {
    egui::Popup::is_id_open(ctx, menu_id(key))
}
