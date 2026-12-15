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
        "'{}' was not found. Choose an editor in Settings → External Tools",
        editor.command.trim()
    )
}

/// The two entries of a file's menu: *Edit in CtrlGit*, then *Open in <editor>*. Closes the
/// menu on a click and says which.
pub fn file_menu_entries(ui: &mut Ui) -> Option<EditorChoice> {
    file_menu_entries_labelled(ui, "Edit in CtrlGit", open_label)
}

/// The label of the external editor's entry in a commit's file menu, which opens the file of
/// the working tree and not the version the commit has: "Open Working-Tree File in VS Code".
pub fn open_working_tree_label(name: &str) -> String {
    format!("Open Working-Tree File in {name}")
}

/// [`file_menu_entries`] with the labels given: a commit's file menu names the working tree's
/// file, which is what the two editors open.
pub fn file_menu_entries_labelled(
    ui: &mut Ui,
    built_in: &str,
    external: impl Fn(&str) -> String,
) -> Option<EditorChoice> {
    let mut choice = None;
    if ui
        .button(built_in)
        .on_hover_text(format!(
            "Edit the file in CtrlGit's own editor ({} saves)",
            crate::keys::Shortcut::Save.label()
        ))
        .clicked()
    {
        choice = Some(EditorChoice::BuiltIn);
    }
    if let Some(choice_external) = external_entry(ui, external) {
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

/// The repository and the command of Settings the diff tool runs with, published by the app
/// once per frame (two strings), for the menus' *Open in Diff Tool*.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ToolPlace {
    root: String,
    command: String,
}

fn diff_slot() -> Id {
    Id::unique("ctrlgit_diff_tool_place")
}

fn merge_slot() -> Id {
    Id::unique("ctrlgit_merge_tool_place")
}

fn publish_place(ctx: &Context, slot: Id, root: &str, command: &str) {
    let known: Option<Arc<ToolPlace>> = ctx.data(|d| d.get_temp(slot));
    if known
        .as_ref()
        .is_some_and(|known| known.root == root && known.command == command)
    {
        return;
    }
    let place = Arc::new(ToolPlace {
        root: root.to_string(),
        command: command.to_string(),
    });
    ctx.data_mut(|d| d.insert_temp(slot, place));
}

/// Makes the diff and merge tools of Settings the ones the menus offer, in `root`.
pub fn publish_tools(ctx: &Context, root: &str, diff_tool: &str, merge_tool: &str) {
    publish_place(ctx, diff_slot(), root, diff_tool);
    publish_place(ctx, merge_slot(), root, merge_tool);
}

/// The label of the diff tool's entry in the files' menus.
pub const OPEN_IN_DIFF_TOOL: &str = "Open in Diff Tool";

/// What the diff tool of Settings is, as far as known: `None` while it is looked up (on a
/// thread, asked only when a menu or the palette shows it), else its name or why there is
/// none.
pub fn diff_tool_state(ctx: &Context) -> Option<Result<String, String>> {
    let place: Arc<ToolPlace> = ctx.data(|d| d.get_temp(diff_slot()))?;
    crate::tool_probe::get(
        ctx,
        &crate::tool_probe::Probe::DiffTool {
            root: place.root.clone(),
            command: place.command.clone(),
        },
    )
    .map(|answer| answer.map(|found| found.name))
}

/// Whether the diff tool that would run compares folders; `true` while it is looked up. The
/// tool found by itself, with nothing in Settings, can be VS Code, which compares files only:
/// *Open Commit in Diff Tool* failed after the click (review 2026-11-18, B4).
pub fn diff_tool_compares_folders(ctx: &Context) -> bool {
    let Some(place): Option<Arc<ToolPlace>> = ctx.data(|d| d.get_temp(diff_slot())) else {
        return true;
    };
    crate::tool_probe::get(
        ctx,
        &crate::tool_probe::Probe::DiffTool {
            root: place.root.clone(),
            command: place.command.clone(),
        },
    )
    .is_none_or(|answer| answer.is_err() || answer.is_ok_and(|found| found.folders))
}

/// Why a whole commit can't go to the diff tool: it compares files, not folders.
pub fn diff_tool_folders_reason(ctx: &Context) -> Option<String> {
    (!diff_tool_compares_folders(ctx)).then(|| {
        let name = match diff_tool_state(ctx) {
            Some(Ok(name)) => name,
            _ => "The diff tool".to_string(),
        };
        format!(
            "{name} compares files, not folders: choose a tool such as Meld or Beyond Compare in Settings → External Tools"
        )
    })
}

/// *Open in Diff Tool* (`label`), disabled with the reason when `blocked` says why this file
/// can't go, or when no diff tool is found. Closes the menu and says whether it was clicked.
pub fn diff_tool_entry(ui: &mut Ui, label: &str, blocked: Option<&str>) -> bool {
    let state = diff_tool_state(ui.ctx());
    let missing = match &state {
        Some(Err(why)) => Some(why.clone()),
        _ => None,
    };
    let reason = blocked.map(str::to_string).or(missing);
    let hover = match &state {
        Some(Ok(name)) => format!("Compare it in {name} (git difftool)"),
        _ => "Compare it in the diff tool of Settings (git difftool)".to_string(),
    };
    let response = ui
        .add_enabled(reason.is_none(), egui::Button::new(label))
        .on_hover_text(hover)
        .on_disabled_hover_text(reason.unwrap_or_default());
    let clicked = response.clicked();
    if clicked {
        crate::popup::close(ui);
    }
    clicked
}

/// The external merge tool of Settings: its name for the menus ("Meld"), or why there is none.
/// `None` while the first installed preset is looked up.
pub fn merge_tool_state(ctx: &Context) -> Option<Result<String, String>> {
    let place: Arc<ToolPlace> = ctx.data(|d| d.get_temp(merge_slot()))?;
    crate::tool_probe::get(
        ctx,
        &crate::tool_probe::Probe::MergeTool(place.command.clone()),
    )
    .map(|answer| answer.map(|found| found.name))
}

/// *Open in <merge tool>* in a conflicted file's menu: the external 3-way merge tool,
/// disabled with the reason when none is found. Closes the menu and says whether it was
/// clicked.
pub fn merge_tool_entry(ui: &mut Ui) -> bool {
    let state = merge_tool_state(ui.ctx());
    let (label, reason) = match &state {
        Some(Ok(name)) => (format!("Open in {name}"), None),
        Some(Err(why)) => (
            crate::labels::OPEN_IN_EXTERNAL_MERGE_TOOL.to_string(),
            Some(why.clone()),
        ),
        None => (crate::labels::OPEN_IN_EXTERNAL_MERGE_TOOL.to_string(), None),
    };
    let response = ui
        .add_enabled(reason.is_none(), egui::Button::new(label))
        .on_hover_text(
            "Resolve the file in the external 3-way merge tool of Settings; when it closes, the file is marked resolved if no conflict markers are left",
        )
        .on_disabled_hover_text(reason.unwrap_or_default());
    let clicked = response.clicked();
    if clicked {
        crate::popup::close(ui);
    }
    clicked
}
