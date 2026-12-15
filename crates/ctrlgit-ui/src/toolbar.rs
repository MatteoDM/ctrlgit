//! The controls of the file bars (diff, file view, Compare) and of the file lists, one function
//! per action, so an action has one icon, one tooltip and one place whichever view shows it.
//!
//! The bars read the same way, left to right:
//!
//! - on the left, the way back, the [`file_steps`] and the file;
//! - on the right, the file's actions ([`reveal_button`], [`filter_graph_button`]), what to show
//!   of it ([`history_toggle`], [`edit_toggle`], [`blame_toggle`], [`find_button`]), how to show
//!   the text ([`whitespace_toggle`], [`full_file_toggle`], [`wrap_toggle`]), the
//!   [`change_steps`], the [`diff_style`], and last the way out.
//!
//! **Chevrons go from file to file, arrows move inside what is shown** (changes, matches,
//! conflicts). A control that doesn't apply to what is shown right now is dimmed rather than
//! hidden, so the others stay where the hand expects them.

use crate::icons::*;
use crate::inspector::diff_view::DiffMode;
use crate::keys::Shortcut;
use crate::theme::*;
use egui::{Response, Ui, vec2};

/// The icons of a bar, at the 13 px interface text.
pub(crate) const ICON: f32 = 14.0;
const BAR_HEIGHT: f32 = 28.0;
/// The room the file's name keeps before a bar splits in two rows.
const MIN_LEADING: f32 = 200.0;

/// A bar over a file or a stream of diffs: `trailing` first, laid out right to left, then
/// `leading`, left to right, with the width that is left (see [`crate::fit::row_with_trailing`]).
pub fn bar<R>(
    ui: &mut Ui,
    id_salt: &'static str,
    trailing: impl FnOnce(&mut Ui),
    leading: impl FnOnce(&mut Ui) -> R,
) -> R {
    crate::fit::row_with_trailing(
        ui,
        id_salt,
        MIN_LEADING,
        |ui| {
            ui.set_min_height(ui_px(BAR_HEIGHT));
            // Close together, as an editor's toolbar: the file's name needs the room more.
            ui.spacing_mut().item_spacing.x = 3.0;
            trailing(ui);
        },
        leading,
    )
}

/// `items` in the order to add them for them to read left to right in `ui`.
fn reading_order<T, const N: usize>(ui: &Ui, mut items: [T; N]) -> [T; N] {
    if ui.layout().main_dir() == egui::Direction::RightToLeft {
        items.reverse();
    }
    items
}

/// A Previous / Next pair, Previous on the left in either layout. Returns the step asked for:
/// `Some(true)` forward.
fn steps(
    ui: &mut Ui,
    size: f32,
    enabled: bool,
    previous: (Codicon, &str),
    next: (Codicon, &str),
) -> Option<bool> {
    let mut step = None;
    for (forward, (icon, tip)) in reading_order(ui, [(false, previous), (true, next)]) {
        if codicon_icon_button_enabled(ui, icon, size, enabled, tip).clicked() {
            step = Some(forward);
        }
    }
    step
}

/// Chevrons: the previous or the next file of the list.
pub fn file_steps(ui: &mut Ui) -> Option<bool> {
    let previous = Shortcut::PreviousFile.hint("Previous File");
    let next = Shortcut::NextFile.hint("Next File");
    steps(
        ui,
        ICON,
        true,
        (Codicon::ChevronUp, &previous),
        (Codicon::ChevronDown, &next),
    )
}

/// Chevrons: the previous or the next conflicted file.
pub fn conflict_file_steps(ui: &mut Ui, enabled: bool) -> Option<bool> {
    let previous = Shortcut::PreviousFile.hint("Previous conflicted file");
    let next = Shortcut::NextFile.hint("Next conflicted file");
    steps(
        ui,
        ICON,
        enabled,
        (Codicon::ChevronUp, &previous),
        (Codicon::ChevronDown, &next),
    )
}

/// Arrows: the previous or the next change.
pub fn change_steps(ui: &mut Ui, enabled: bool) -> Option<bool> {
    arrow_steps(
        ui,
        ICON,
        enabled,
        &crate::keys::Shortcut::PreviousChange.hint("Previous Change"),
        &crate::keys::Shortcut::NextChange.hint("Next Change"),
    )
}

/// Arrows: the previous or the next of what is searched or stepped through inside the view.
pub fn arrow_steps(
    ui: &mut Ui,
    size: f32,
    enabled: bool,
    previous: &str,
    next: &str,
) -> Option<bool> {
    steps(
        ui,
        size,
        enabled,
        (Codicon::ArrowUp, previous),
        (Codicon::ArrowDown, next),
    )
}

/// The two diff styles, unified on the left. Returns the one clicked.
pub fn diff_style(ui: &mut Ui, mode: DiffMode, enabled: bool) -> Option<DiffMode> {
    let styles = [
        (DiffMode::Unified, Codicon::DiffUnified, "Unified Diff"),
        (
            DiffMode::SideBySide,
            Codicon::DiffSplit,
            "Side-by-Side Diff",
        ),
    ];
    let mut clicked = None;
    for (style, icon, tip) in reading_order(ui, styles) {
        if codicon_icon_toggle_button_enabled(ui, icon, ICON, enabled, mode == style, tip).clicked()
        {
            clicked = Some(style);
        }
    }
    clicked
}

/// The hexadecimal view of a binary file, or of any file.
pub fn hex_toggle(ui: &mut Ui, on: bool, enabled: bool) -> bool {
    let tip = if on {
        "Switch to Text Diff"
    } else {
        "Switch to Hex Diff"
    };
    codicon_icon_toggle_button_enabled(ui, Codicon::Binary, ICON, enabled, on, tip).clicked()
}

pub fn wrap_toggle(ui: &mut Ui, on: bool, enabled: bool) -> bool {
    codicon_icon_toggle_button_enabled(
        ui,
        Codicon::WordWrap,
        ICON,
        enabled,
        on,
        &Shortcut::WordWrap.hint("Word Wrap"),
    )
    .clicked()
}

pub fn full_file_toggle(ui: &mut Ui, full: bool, enabled: bool) -> bool {
    let tip = if full {
        "Show Changes Only"
    } else {
        "Show Full File"
    };
    codicon_icon_toggle_button_enabled(ui, Codicon::Unfold, ICON, enabled, full, tip).clicked()
}

pub fn whitespace_toggle(ui: &mut Ui, shown: bool, enabled: bool) -> bool {
    let tip = "Show Leading/Trailing Whitespace Differences";
    codicon_icon_toggle_button_enabled(ui, Codicon::Whitespace, ICON, enabled, shown, tip).clicked()
}

/// Opens the Ctrl+F bar of the view.
pub fn find_button(ui: &mut Ui, enabled: bool) -> bool {
    codicon_icon_button_enabled(
        ui,
        Codicon::Search,
        ICON,
        enabled,
        &crate::keys::Shortcut::Find.hint("Find"),
    )
    .clicked()
}

/// The Markdown preview's switch, one eye in the diff's bar and in the file view's, in the same
/// place: lit while the preview is on, a click turns it on or off. Returns whether it was
/// clicked. Before, the file view had an eye and a *Source* button of its own, and the eye
/// moved there from the diff's bar.
pub fn markdown_toggle(ui: &mut Ui, preview: bool) -> bool {
    codicon_icon_toggle_button_enabled(
        ui,
        Codicon::Eye,
        ICON,
        true,
        preview,
        &markdown_toggle_label(),
    )
    .clicked()
}

/// The preview's switch's name, the same lit or not, as the other switches of the bars.
pub fn markdown_toggle_label() -> String {
    Shortcut::MarkdownPreview.hint("Markdown Preview")
}

/// The preview's switch of its Mermaid diagrams, for the session.
pub fn diagrams_toggle(ui: &mut Ui, on: bool) -> bool {
    let tip = if on {
        "Show Mermaid Diagrams as Code"
    } else {
        "Draw Mermaid Diagrams"
    };
    codicon_icon_toggle_button_enabled(ui, Codicon::ListTree, ICON, true, on, tip).clicked()
}

/// The edit switch of a file read at a commit: there to say why it can't be edited.
pub fn edit_toggle_read_only(ui: &mut Ui) {
    codicon_icon_toggle_button_enabled(
        ui,
        Codicon::Edit,
        ICON,
        false,
        false,
        "This is the file as committed: open it from the working tree to edit it",
    );
}

pub fn blame_toggle(ui: &mut Ui, on: bool, enabled: bool) -> bool {
    codicon_icon_toggle_button_enabled(ui, Codicon::Blame, ICON, enabled, on, "Toggle Git Blame")
        .clicked()
}

/// The name of the button that edits the file: "Edit File (Ctrl+S saves)".
pub fn edit_file_label() -> String {
    format!("Edit File ({} saves)", Shortcut::Save.label())
}

/// The working-tree copy of the file, in the built-in editor.
pub fn edit_toggle(ui: &mut Ui, on: bool, enabled: bool) -> bool {
    codicon_icon_toggle_button_enabled(ui, Codicon::Edit, ICON, enabled, on, &edit_file_label())
        .clicked()
}

/// The file as a commit has it, which can't be edited.
pub fn committed_file_toggle(ui: &mut Ui, on: bool, enabled: bool) -> bool {
    codicon_icon_toggle_button_enabled(
        ui,
        Codicon::File,
        ICON,
        enabled,
        on,
        "Show the File as Committed",
    )
    .clicked()
}

pub fn history_toggle(ui: &mut Ui, on: bool) -> bool {
    codicon_icon_toggle_button(ui, Codicon::History, ICON, on, "File History").clicked()
}

pub fn filter_graph_button(ui: &mut Ui) -> bool {
    codicon_icon_button(ui, Codicon::Filter, ICON, "Filter Graph by this File").clicked()
}

pub fn reveal_button(ui: &mut Ui) -> bool {
    codicon_icon_button(
        ui,
        Codicon::FolderOpen,
        ICON,
        "Reveal in File Manager (Open in Folder)",
    )
    .clicked()
}

/// The way back to the graph; narrow, the file's name needs its room and it is only an icon.
pub fn back_to_graph(ui: &mut Ui, narrow: bool) -> bool {
    if narrow {
        codicon_icon_button(ui, Codicon::ArrowLeft, ICON, "Back to the Graph (Esc)").clicked()
    } else {
        crate::app::render_tab_item(ui, false, Codicon::GitCommit, "Graph (Esc)", None)
    }
}

pub fn close_button(ui: &mut Ui, tip: &str) -> bool {
    codicon_icon_button(ui, Codicon::Close, ICON, tip).clicked()
}

/// What the built-in editor says of the file and its Save button. Returns whether Save was
/// clicked.
pub fn edit_state(ui: &mut Ui, dirty: bool) -> bool {
    let (label, color) = if dirty {
        ("Editing ●", warning())
    } else {
        ("Editing", info())
    };
    let save = egui::Button::new(
        egui::RichText::new(crate::keys::Shortcut::Save.hint("Save"))
            .font(font_small())
            .color(if dirty { success() } else { text_dim() })
            .strong(),
    );
    let state = |ui: &mut Ui| {
        ui.label(
            egui::RichText::new(label)
                .font(font_small())
                .color(color)
                .strong(),
        );
    };
    let right_to_left = ui.layout().main_dir() == egui::Direction::RightToLeft;
    if !right_to_left {
        state(ui);
    }
    let clicked =
        crate::buttons::add_or_why(ui, (!dirty).then_some("No changes to save"), save).clicked();
    if right_to_left {
        state(ui);
    }
    clicked
}

/// Collapse All while something is open, Expand All once nothing is. `what` is plural, like
/// "Folders". Returns whether it was clicked.
pub fn fold_all_button(ui: &mut Ui, any_open: bool, what: &str) -> bool {
    fold_all_button_enabled(ui, any_open, what, true)
}

/// [`fold_all_button`] in a row where it stays while there is nothing to fold.
pub fn fold_all_button_enabled(ui: &mut Ui, any_open: bool, what: &str, enabled: bool) -> bool {
    let (icon, tip) = if any_open {
        (Codicon::CollapseAll, format!("Collapse All {what}"))
    } else {
        (Codicon::ExpandAll, format!("Expand All {what}"))
    };
    codicon_icon_button_enabled(ui, icon, ICON, enabled, &tip).clicked()
}

/// How a list shows its files: `Some(true)` asks for the tree, `Some(false)` for one path per
/// file.
pub fn file_view_toggle(ui: &mut Ui, tree: bool) -> Option<bool> {
    let views = [
        (false, Codicon::ListFlat, "Path View"),
        (true, Codicon::ListTree, "Tree View"),
    ];
    let mut clicked = None;
    for (view, icon, tip) in reading_order(ui, views) {
        if codicon_icon_toggle_button(ui, icon, ICON, view == tree, tip).clicked() {
            clicked = Some(view);
        }
    }
    clicked
}

/// A filter's text field, `width` wide whether it is empty or not: its ✕ is inside it, so
/// typing moves nothing around it.
pub fn filter_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let clear = ui_px(18.0);
    let margin = egui::Margin {
        left: 4,
        right: clear as i8 + 2,
        top: 2,
        bottom: 2,
    };
    let field = ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .margin(margin)
            .desired_width(width),
    );
    // Enter ends the typing here: it is not also a key of what is drawn after the field (the
    // graph would open the selected commit's diff), whose own check runs once the field has
    // let the focus go, in this same frame.
    if field.lost_focus() {
        ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    }
    if !text.is_empty() {
        let rect = egui::Rect::from_center_size(
            egui::pos2(
                field.rect.right() - clear / 2.0 - 1.0,
                field.rect.center().y,
            ),
            vec2(clear, clear),
        );
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        if codicon_icon_button(&mut inside, Codicon::Close, 10.0, "Clear filter").clicked() {
            text.clear();
            field.request_focus();
        }
    }
    field
}

/// A list's filter: the search icon and the field, which takes the width `actions` leave. The
/// actions are laid out first, right to left, so they never leave the row.
pub fn filter_row(ui: &mut Ui, text: &mut String, hint: &str, actions: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            actions(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui_codicon(ui, Codicon::Search, ui_px(14.0), text_muted());
                let width = ui.available_width().max(40.0);
                filter_field(ui, text, hint, width);
            });
        });
    });
}

/// Selects the whole text of a field as its dialog opens: a rename starts from the old name,
/// which typing replaces and an arrow key keeps to edit.
pub fn select_all(ui: &egui::Ui, field: &egui::Response, text: &str) {
    let mut state = egui::TextEdit::load_state(ui.ctx(), field.id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(text.chars().count()),
        )));
    state.store(ui.ctx(), field.id);
}
