//! The keyboard in the refs sidebar: a click on a row gives the sidebar the arrow keys, which
//! then move from row to row (each row reached is selected, as a click would), `Enter` does
//! what a double-click does (check out the branch or the tag, open the worktree), and `Esc` or a
//! click outside gives the keys back to the graph.
//!
//! The rows are drawn in order every frame, so the row after (or before) the one with the
//! cursor is found while drawing: nothing is listed or kept per row. When the sidebar doesn't
//! have the keys, a row costs one comparison.

use egui::{Id, Key, Modifiers, Rect, Response, Ui};

fn every_row_id() -> Id {
    Id::unique("ctrlgit-sidebar-every-row")
}

/// Whether the sidebar draws the rows out of view this frame (read once per list).
pub fn draw_every_row(ui: &Ui) -> bool {
    ui.data(|d| d.get_temp::<bool>(every_row_id()).unwrap_or(false))
}

/// What the keys ask of the row being drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAsk {
    /// The cursor just reached the row: select it, as a click does.
    Select,
    /// `Enter` on the row: what a double-click does.
    Activate,
}

#[derive(Debug, Default)]
pub struct RowKeys {
    /// The sidebar has the arrow keys and `Enter`.
    pub active: bool,
    cursor: Option<Id>,
    /// An arrow pressed this frame, not yet applied: `true` down.
    step: Option<bool>,
    /// The cursor's row went by with ↓: the next row drawn takes it.
    take_next: bool,
    /// The row drawn before the current one, for ↑.
    last_seen: Option<Id>,
    /// The cursor moved up to a row drawn earlier: it is selected next frame.
    moved: bool,
    enter: bool,
    /// The cursor's row was drawn this frame.
    seen: bool,
}

impl RowKeys {
    /// At the start of the sidebar's frame. `keys_free`: no dialog, menu or palette has the
    /// keyboard. `area`: the sidebar, where a click keeps the keys.
    pub fn begin(&mut self, ui: &mut Ui, keys_free: bool, area: Rect) {
        // Rows out of view are not drawn ([`note_skipped`]): the cursor's may be one of them,
        // scrolled away, not gone. The frame of a key draws them all, and finds it or not.
        let skipped = ui
            .data_mut(|d| d.remove_temp::<bool>(skipped_id()))
            .unwrap_or(false);
        if !self.seen && !skipped {
            // Its row is gone (a branch deleted, a section closed): start from the next click.
            self.cursor = None;
        }
        self.seen = self.cursor.is_none();
        self.take_next = false;
        self.last_seen = None;
        if !self.active {
            return;
        }
        let clicked_outside = ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|pos| !area.contains(pos))
        });
        let escape = keys_free && ui.input(|i| i.key_pressed(Key::Escape));
        if clicked_outside || escape || self.cursor.is_none() {
            self.active = false;
            return;
        }
        if !keys_free || ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        // Taken here, so the graph drawn after the sidebar doesn't move its selection too.
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                self.step = Some(true);
            } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                self.step = Some(false);
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                self.enter = true;
            }
        });
    }

    /// Says to the rows drawn by helpers that don't see the state (the branch trees) whether to
    /// draw those out of view too ([`Self::needs_every_row`]).
    pub fn publish(&self, ui: &Ui) {
        let every = self.needs_every_row();
        ui.data_mut(|d| d.insert_temp(every_row_id(), every));
    }

    /// Whether this frame must draw the rows out of view too: an arrow is being applied, and
    /// the row before or after the cursor may be one of them. Only on the frames of a key.
    pub fn needs_every_row(&self) -> bool {
        self.active && (self.step.is_some() || self.take_next || self.moved)
    }

    /// A row the keys can reach, `id` its identity (stable across frames: built from its kind
    /// and name), `resp` its response. Draws the cursor on it and says what the keys ask.
    pub fn row(&mut self, ui: &Ui, id: Id, resp: &Response) -> Option<RowAsk> {
        if resp.clicked() || resp.secondary_clicked() {
            self.active = true;
            self.cursor = Some(id);
            self.seen = true;
            self.last_seen = Some(id);
            return None;
        }
        if !self.active {
            return None;
        }
        let mut ask = None;
        if self.take_next {
            self.take_next = false;
            self.cursor = Some(id);
            ask = Some(RowAsk::Select);
            resp.scroll_to_me(None);
        }
        if self.cursor == Some(id) {
            self.seen = true;
            match self.step.take() {
                Some(true) => self.take_next = true,
                Some(false) => {
                    if let Some(previous) = self.last_seen {
                        self.cursor = Some(previous);
                        self.moved = true;
                        ui.ctx().request_repaint();
                    }
                }
                None if self.moved => {
                    self.moved = false;
                    resp.scroll_to_me(None);
                    ask = Some(RowAsk::Select);
                }
                None if self.enter => {
                    self.enter = false;
                    ask = Some(RowAsk::Activate);
                }
                None => {}
            }
            if self.cursor == Some(id) {
                ui.painter().rect_stroke(
                    resp.rect.shrink(1.0),
                    egui::CornerRadius::same(crate::theme::RADIUS),
                    egui::Stroke::new(1.5, crate::theme::focus_border()),
                    egui::epaint::StrokeKind::Inside,
                );
            }
        }
        self.last_seen = Some(id);
        ask
    }

    /// After the rows: an arrow or `Enter` no row took (the last row and ↓) is dropped.
    pub fn end(&mut self) {
        self.step = None;
        self.enter = false;
        self.take_next = false;
    }
}

fn skipped_id() -> egui::Id {
    egui::Id::unique("sidebar_rows_skipped")
}

/// A row out of view was not drawn this frame: the cursor's may be one of those (read by
/// [`RowKeys::begin`] next frame).
pub fn note_skipped(ui: &Ui) {
    ui.data_mut(|d| d.insert_temp(skipped_id(), true));
}
