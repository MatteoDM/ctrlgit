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

/// [`context_menu`] for a menu whose entries name what it acts on (a branch's: *Rebase 'x'
/// onto 'y'*, *Delete Branch 'x'*), which a long name makes wider or taller than the window:
/// its entries are cut with "…" at the window's width (the name whole on the heading's hover),
/// and its body scrolls inside the window, so its last entries stay reachable at a large font.
pub fn window_sized_context_menu<R>(
    response: &Response,
    key: impl std::hash::Hash + std::fmt::Debug,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    context_menu(response, key, |ui| within_window(ui, add_contents))
}

/// The body of a menu kept inside the window: see [`window_sized_context_menu`].
fn within_window<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let screen = ui.ctx().content_rect();
    // The menu's frame and a margin from the window's edges.
    ui.set_max_width((screen.width() - 40.0).max(160.0));
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
    let max_height = (screen.height() - 40.0).max(120.0);
    // As tall as its entries up to the window's height, even when opened low in the window:
    // egui then moves it up whole, as it did before it scrolled, instead of it scrolling in
    // the room below the pointer.
    from_the_top_when_opened(
        ui,
        egui::ScrollArea::vertical()
            .max_height(max_height)
            .min_scrolled_height(max_height)
            .auto_shrink([true, true]),
    )
    .show(ui, add_contents)
    .inner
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
