//! The two editors a file's menu offers: CtrlGit's own (*Edit in CtrlGit*) and the external
//! one of Settings, named as its maker names it (*Open in VS Code*), disabled with the reason
//! when it isn't found.
//!
//! The menus are drawn by panels that don't hold the configuration: the app publishes the
//! external editor once per frame ([`publish`]), from the answers `ctrlgit_core` keeps (no
//! PATH lookup on a frame), and the menus read it.

use egui::{Context, Id, Ui};
use std::sync::Arc;

/// The external editor as the menus show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalEditor {
    /// The command set in Settings.
    pub command: String,
    /// Its name ("VS Code").
    pub name: String,
    /// Its program was found.
    pub available: bool,
}

/// What a file's menu asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorChoice {
    /// CtrlGit's own editor.
    BuiltIn,
    /// The external editor.
    External,
}

fn slot() -> Id {
    Id::unique("ctrlgit_external_editor")
}

/// Makes the editor of `command` the one the menus offer, for this frame.
pub fn publish(ctx: &Context, command: &str) {
    let available = ctrlgit_core::is_editor_available(command);
    let known: Option<Arc<ExternalEditor>> = ctx.data(|d| d.get_temp(slot()));
    if known
        .as_ref()
        .is_some_and(|known| known.command == command && known.available == available)
    {
        return;
    }
    let editor = Arc::new(ExternalEditor {
        command: command.to_string(),
        name: ctrlgit_core::ops::editor_display_name(command),
        available,
    });
    ctx.data_mut(|d| d.insert_temp(slot(), editor));
}

/// The external editor the app published; `None` before it did (a panel drawn on its own).
pub fn current(ctx: &Context) -> Option<Arc<ExternalEditor>> {
    ctx.data(|d| d.get_temp(slot()))
}

/// The label of the external editor's entry: "Open in VS Code".
pub fn open_label(name: &str) -> String {
    format!("Open in {name}")
}

/// The reason the external editor's entry is disabled.
pub fn missing_reason(editor: &ExternalEditor) -> String {
    format!(
        "'{}' was not found. Choose an editor in Settings → General → External Code Editor",
        editor.command.trim()
    )
}

/// The two entries of a file's menu: *Edit in CtrlGit*, then *Open in <editor>*. Closes the
/// menu on a click and says which.
pub fn file_menu_entries(ui: &mut Ui) -> Option<EditorChoice> {
    let mut choice = None;
    if ui
        .button("Edit in CtrlGit")
        .on_hover_text(format!(
            "Edit the file in CtrlGit's own editor ({} saves)",
            crate::keys::Shortcut::Save.label()
        ))
        .clicked()
    {
        choice = Some(EditorChoice::BuiltIn);
    }
    if let Some(choice_external) = external_entry(ui, open_label) {
        choice = Some(choice_external);
    }
    if choice.is_some() {
        crate::popup::close(ui);
    }
    choice
}

/// The external editor's entry alone, labelled by `label` from its name; disabled with the
/// reason when it isn't found.
pub fn external_entry(ui: &mut Ui, label: impl Fn(&str) -> String) -> Option<EditorChoice> {
    let editor = current(ui.ctx())?;
    let response = ui
        .add_enabled(editor.available, egui::Button::new(label(&editor.name)))
        .on_hover_text(format!(
            "Open it in {}, the external editor of Settings",
            editor.name
        ))
        .on_disabled_hover_text(missing_reason(&editor));
    response.clicked().then_some(EditorChoice::External)
}
