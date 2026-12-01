//! Opening and closing a section or a folder, the same way everywhere: the way the sidebar's
//! sections (LOCAL, REMOTE, TAGS, …) do it. The arrow and the title are one target, a click on
//! either opens or closes, the pointer is a hand over them and the arrow lights up, and the
//! buttons beside a title (*Stage all*, *Discard all*) keep their own clicks.
//!
//! The sidebar's sections are egui's `CollapsingState` headers (`show_header`): egui's toggle
//! button is the arrow, and the title beside it toggles the state too. A list whose rows
//! already know whether they are open (`FolderFold`) follows egui's arrow with
//! `toggle_with_title`, so that the arrow and the list agree. A section drawn by hand uses
//! `section_title`.

use egui::{Color32, CursorIcon, Id, Rect, Response, RichText, Sense, Ui, WidgetInfo, vec2};

/// The arrow of egui's collapsing headers, the one the sidebar's sections show: pointing right
/// when closed (`openness` 0), down when open (1), turning in between, in the middle of `rect`.
pub fn paint_arrow(ui: &Ui, rect: Rect, openness: f32, color: Color32) {
    let size = ui.spacing().icon_width * 0.75;
    let rect = Rect::from_center_size(rect.center(), vec2(size, size));
    let rotation = egui::remap(openness, 0.0..=1.0, -std::f32::consts::TAU / 4.0..=0.0);
    ui.painter()
        .add(egui::Shape::rotated_triangle(rect, rotation, color));
}

/// How much of a row the arrow before a title takes: the title starts this far to its right.
pub fn arrow_width(ui: &Ui) -> f32 {
    ui.spacing().icon_width + ui.spacing().icon_spacing
}

/// Whether section `id` is open: `default_open` until it is first opened or closed. Kept in
/// egui's memory, for the session.
pub fn is_open(ui: &Ui, id: Id, default_open: bool) -> bool {
    ui.ctx()
        .data_mut(|data| *data.get_persisted_mut_or(id, default_open))
}

/// Opens or closes section `id`.
pub fn set_open(ui: &Ui, id: Id, open: bool) {
    ui.ctx().data_mut(|data| data.insert_persisted(id, open));
}

/// Opens or closes section `id` when it is not already so: nothing stored on an ordinary frame.
fn store(ui: &Ui, id: Id, was: bool, open: bool) {
    if was != open {
        set_open(ui, id, open);
    }
}

/// The title of a section that opens and closes it: the arrow, then `title` shortened to the
/// room left in the row. Arrow, title and the room after it up to the row's buttons are one
/// target, as in the sidebar. `reveal`: open it whatever it was, because what the keyboard
/// stepped to is in it. Returns whether the section is open, after this frame's click.
pub fn section_title(
    ui: &mut Ui,
    id: Id,
    title: RichText,
    color: Color32,
    default_open: bool,
    reveal: bool,
) -> bool {
    let was = is_open(ui, id, default_open);
    let mut open = was || reveal;
    toggle_title(ui, id, title, color, &mut open, true);
    store(ui, id, was, open);
    open
}

/// The arrow and `title`, one target `id` that flips `open` on a click (or Enter and Space once
/// focused with Tab), with a hand and the arrow lit over it; the arrow turns as egui's does. A
/// title shortened to fit says itself whole on hover. `fill`: the target takes the rest of the
/// row, as a section's title does beside its buttons; else only the arrow and the text. Never
/// wider than the row.
pub fn toggle_title(
    ui: &mut Ui,
    id: Id,
    title: RichText,
    color: Color32,
    open: &mut bool,
    fill: bool,
) -> Response {
    let arrow_w = ui.spacing().icon_width;
    let gap = arrow_width(ui) - arrow_w;
    let title_text = title.text().to_owned();
    let galley = egui::WidgetText::from(title.color(color)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (ui.available_width() - arrow_w - gap).max(0.0),
        egui::TextStyle::Body,
    );
    let height = galley.size().y.max(ui.spacing().interact_size.y);
    let content_w = arrow_w + gap + galley.size().x;
    let room = ui.available_width().max(0.0);
    let width = if fill { room } else { content_w.min(room) };
    // Its own id, not the place it is laid out at: the buttons before it in a right-to-left row
    // come and go (a selection's), and the click or the focus would go with the place.
    let (_, rect) = ui.allocate_space(vec2(width, height));
    let mut response = ui.interact(rect, id.with("disclosure"), Sense::click());
    if response.clicked() {
        *open = !*open;
    }
    let shown = *open;
    let named = galley.clone();
    response
        .widget_info(|| WidgetInfo::labeled(egui::Role::DisclosureTriangle, true, named.text()));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_expanded(shown));
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if galley.elided {
        response = response.on_hover_text(title_text);
    }
    let openness = ui.ctx().animate_bool_responsive(id.with("arrow"), shown);
    if ui.is_rect_visible(rect) {
        let arrow_rect = Rect::from_min_size(rect.min, vec2(arrow_w, rect.height()));
        let arrow_color = if response.hovered() || response.has_focus() {
            ui.visuals().widgets.hovered.fg_stroke.color
        } else {
            color
        };
        paint_arrow(ui, arrow_rect, openness, arrow_color);
        let text_pos = egui::pos2(
            rect.left() + arrow_w + gap,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(text_pos, galley, color);
    }
    response
}

/// A hand over egui's arrow (the toggle button of a `CollapsingState` header), as over the title
/// beside it: egui changes only the arrow's colour.
pub fn hand_over(arrow: &Response) {
    if arrow.hovered() {
        arrow.ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
}

/// Whether the section of `id` is open, with the click on the arrow and the one on the title
/// both counted. `header` is egui's header after `show_header`, its arrow's click already in
/// it; `title_clicked`: the title beside it was clicked this frame.
pub fn toggle_with_title<R>(
    header: &mut egui::collapsing_header::HeaderResponse<'_, R>,
    title_clicked: bool,
) -> bool {
    if title_clicked {
        header.toggle();
    }
    header.is_open()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws one frame with `input` and returns what `add` returned, and the rect it took.
    fn frame<R>(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> (R, Rect) {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut add = Some(add);
        let mut out = None;
        let mut output = ctx.run_ui(input, |ui| {
            if let Some(add) = add.take() {
                let returned = add(ui);
                out = Some((returned, ui.min_rect()));
            }
        });
        output.textures_delta.clear();
        out.expect("the frame ran")
    }

    fn unstaged(ui: &mut Ui) -> bool {
        section_title(
            ui,
            Id::unique("a-section"),
            RichText::new("Unstaged Files (2)"),
            Color32::YELLOW,
            true,
            false,
        )
    }

    #[test]
    fn a_section_title_opens_and_closes_on_a_click_on_its_arrow() {
        let ctx = egui::Context::default();
        let (first, rect) = frame(&ctx, vec![], unstaged);
        assert!(first, "open by default");
        let at = rect.left_center() + vec2(4.0, 0.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let click = || {
            frame(&ctx, vec![egui::Event::PointerMoved(at)], unstaged);
            frame(&ctx, vec![button(true)], unstaged);
            frame(&ctx, vec![button(false)], unstaged);
            frame(&ctx, vec![], unstaged).0
        };
        assert!(!click(), "closed by a click on its arrow");
        assert!(click(), "open again by a second click");
    }

    #[test]
    fn a_closed_section_opens_for_what_the_keyboard_stepped_to() {
        let ctx = egui::Context::default();
        let id = Id::unique("a-closed-section");
        let (shown, _) = frame(&ctx, vec![], |ui| {
            set_open(ui, id, false);
            let title = RichText::new("Staged Files (1)");
            section_title(ui, id, title, Color32::GREEN, true, true)
        });
        assert!(shown);
        let (kept, _) = frame(&ctx, vec![], |ui| is_open(ui, id, false));
        assert!(kept, "and stays open after");
    }
}
