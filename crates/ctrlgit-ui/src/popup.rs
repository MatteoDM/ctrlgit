//! Closing the menu or popup a click was in.
//!
//! egui's `Ui::close` closes the first closable container above the `Ui`, whatever it is. Inside a
//! menu, a context menu or a combo box's list that is the menu, as meant; anywhere else it is the
//! next one up, which in a `Window` is the window's body: called after a combo box, outside its
//! list, it folded the Create Pull Request window down to its title bar for the rest of the
//! session. `Ui::close` is therefore disallowed (`clippy.toml`), and the code says what it closes:
//! [`close`] for the menu or popup it is in, `Ui::close_kind` for anything else.

use egui::{Ui, UiKind};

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
