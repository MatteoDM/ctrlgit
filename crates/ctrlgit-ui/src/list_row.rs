//! A row of a list that changes under the pointer. egui gives a click to the widget that was pressed, known by
//! its id, and a row laid out like any widget gets one from its place in the list: when the list moved between
//! the press and the release, as a refresh moves it, the click went to the row that had come to that place. The
//! id made here is of what the row shows, wherever it is: the click is on what was pressed, or on nothing when
//! that is gone.

use egui::{Rect, Response, Sense, Ui, Vec2};
use std::fmt::Debug;
use std::hash::Hash;

/// The room of a row that shows `what` (`("commit", hash)`), and what the user does on it.
pub(crate) fn of(
    ui: &mut Ui,
    size: Vec2,
    what: impl Hash + Debug,
    sense: Sense,
) -> (Rect, Response) {
    let (_, rect) = ui.allocate_space(size);
    let id = ui.make_persistent_id(("row of", what));
    (rect, ui.interact(rect, id, sense))
}
