//! *External Tools*: the editor, the diff tool and the merge tool CtrlGit opens, each with its
//! presets (a ✓ on the installed ones), the command, and what it will run. Every look at the
//! system goes through [`crate::tool_probe`], on a thread: a frame only reads the answers.

use super::*;
use crate::tool_probe::{self, Probe};
use ctrlgit_core::difftool::DIFF_TOOL_PRESETS;

const EDITOR_PRESETS: [(&str, &str); 5] = [
    ("VS Code", "code"),
    ("Cursor", "cursor"),
    ("Zed", "zed"),
    ("Sublime", "subl"),
    ("IntelliJ", "idea"),
];

pub(super) fn render_external_tools_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;
    if matches_filter(
        filter,
        &[
            "editor", "vscode", "code", "cursor", "zed", "ide", "open in", "external", "tool",
        ],
    ) {
        changed |= render_editor_card(ui, config, state);
    }
    if matches_filter(
        filter,
        &[
            "diff",
            "difftool",
            "diff tool",
            "compare",
            "folder",
            "dir-diff",
            "meld",
            "kdiff3",
            "beyond",
            "winmerge",
            "external",
            "tool",
        ],
    ) {
        changed |= render_diff_tool_card(ui, config, state, repo_root);
    }
    if matches_filter(
        filter,
        &[
            "merge",
            "tool",
            "merge tool",
            "mergetool",
            "conflict",
            "3-way",
            "meld",
            "kdiff3",
            "beyond",
            "p4merge",
            "vscode",
            "external",
        ],
    ) {
        changed |= render_merge_tool_card(ui, config, state);
    }
    changed
}

/// A row of preset buttons: each named, a ✓ when its program is installed (looked up on the
/// thread), highlighted when it is the one set. Returns the command of the one clicked.
fn preset_row<'a>(
    ui: &mut Ui,
    label: &str,
    lead: impl FnOnce(&mut Ui),
    presets: impl Iterator<Item = (&'a str, &'a str, Probe)>,
    current: &str,
) -> Option<String> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(font_small())
                .color(text_muted()),
        );
        lead(ui);
        for (name, command, probe) in presets {
            let installed = matches!(tool_probe::get(ui.ctx(), &probe), Some(Ok(_)));
            let active = current.trim() == command;
            let text = if installed {
                format!("{name} \u{E182}")
            } else {
                name.to_string()
            };
            let color = if active {
                info()
            } else if installed {
                text_primary()
            } else {
                text_muted()
            };
            let button = egui::Button::new(
                egui::RichText::new(text).font(font_small()).color(color),
            )
            .fill(if active {
                bg_selected()
            } else {
                Color32::TRANSPARENT
            });
            let hover = if installed {
                format!("Use {name} (installed)\n{command}")
            } else {
                format!("Use {name} (not found on this system)\n{command}")
            };
            if ui.add(button).on_hover_text(hover).clicked() {
                picked = Some(command.to_string());
            }
        }
    });
    picked
}

/// What a probe answered, as the status line under a command: "still looking" first.
fn probe_status(
    ui: &mut Ui,
    answer: Option<tool_probe::Answer>,
    found: impl Fn(&tool_probe::Found) -> String,
    missing: impl Fn(String) -> String,
) {
    match answer {
        None => setting_status(ui, true, "Looking for it…"),
        Some(Ok(tool)) => setting_status(ui, true, &found(&tool)),
        Some(Err(why)) => setting_status(ui, false, &missing(why)),
    }
}

fn render_editor_card(ui: &mut Ui, config: &mut CtrlGitConfig, state: &mut SettingsState) -> bool {
    let mut changed = false;
    card_frame(
        ui,
        "External Editor",
        "The editor of Open in <editor> in the files' menus and of Repository → Open Repository in <editor>",
        |ui| {
            let presets = EDITOR_PRESETS
                .iter()
                .map(|(name, command)| (*name, *command, Probe::Editor(command.to_string())));
            if let Some(command) = preset_row(
                ui,
                "Quick presets:",
                |_| {},
                presets,
                &state.editor_command_input,
            ) {
                state.editor_command_input = command.clone();
                config.editor_command = command;
                changed = true;
            }
            ui.add_space(4.0);
            if setting_text_row(
                ui,
                "Editor executable command",
                "Executable name in PATH or full path to binary, with any arguments; quote a path with spaces (e.g. 'code', 'zed', '\"C:\\Program Files\\Sublime Text\\subl.exe\" -n')",
                Key::App("ctrlgit.editor.command"),
                &mut state.editor_command_input,
                "code",
            ) {
                config.editor_command = state.editor_command_input.clone();
                changed = true;
            }
            let probe = Probe::Editor(state.editor_command_input.clone());
            probe_status(
                ui,
                tool_probe::get(ui.ctx(), &probe),
                |tool| format!("Detected on system: {}", tool.path),
                |why| why,
            );
            ui.add_space(8.0);
            changed |= setting_toggle_row(
                ui,
                "Auto-open in editor when opening repository",
                "Automatically launch the configured editor whenever a repository is opened in CtrlGit",
                Key::App("ctrlgit.editor.autoOpen"),
                &mut config.auto_open_in_editor,
            );
        },
    );
    changed
}

fn render_diff_tool_card(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
) -> bool {
    let mut changed = false;
    card_frame(
        ui,
        "External Diff Tool",
        "What Open in Diff Tool runs, through git difftool: in the files' menus, the commits' menu (the whole commit as two folders) and the palette",
        |ui| {
            let presets = DIFF_TOOL_PRESETS.iter().map(|preset| {
                (
                    preset.name,
                    preset.command,
                    Probe::Program(preset.command.to_string()),
                )
            });
            // "Git's diff.tool" first: an empty command, git's own choice.
            let git_own = state.diff_tool_input.trim().is_empty();
            let mut git_clicked = false;
            let lead = |ui: &mut Ui| {
                let button = egui::Button::new(
                    egui::RichText::new("Git's diff.tool")
                        .font(font_small())
                        .color(if git_own { info() } else { text_primary() }),
                )
                .fill(if git_own {
                    bg_selected()
                } else {
                    Color32::TRANSPARENT
                });
                git_clicked = ui
                    .add(button)
                    .on_hover_text(
                        "Let git choose: its diff.guitool or merge.guitool, else diff.tool or merge.tool, with difftool.<name>.cmd and .path, as git difftool does on the command line",
                    )
                    .clicked();
            };
            let current = state.diff_tool_input.clone();
            if let Some(command) = preset_row(ui, "Presets:", lead, presets, &current) {
                state.diff_tool_input = command.clone();
                config.diff_tool_command = command;
                changed = true;
            }
            if git_clicked {
                state.diff_tool_input.clear();
                config.diff_tool_command.clear();
                changed = true;
            }
            ui.add_space(4.0);
            if setting_text_row(
                ui,
                "Diff tool command",
                "Program and arguments; $LOCAL and $REMOTE are replaced by the two files compared (two folders for a whole commit). Empty uses the tool git is set to, else the first installed preset.",
                Key::App("ctrlgit.diffTool.command"),
                &mut state.diff_tool_input,
                "meld $LOCAL $REMOTE",
            ) {
                config.diff_tool_command = state.diff_tool_input.trim().to_string();
                changed = true;
            }
            let input = state.diff_tool_input.trim().to_string();
            let probe = Probe::DiffTool {
                root: repo_root.to_string(),
                command: input.clone(),
            };
            probe_status(
                ui,
                tool_probe::get(ui.ctx(), &probe),
                |tool| {
                    if tool.path.starts_with("git difftool") {
                        format!("Will run {}", tool.path)
                    } else if input.is_empty() {
                        format!(
                            "Using the first installed preset: {} → {}",
                            tool.name, tool.path
                        )
                    } else {
                        format!("Will run {} → {}", tool.name, tool.path)
                    }
                },
                |why| {
                    // Said on the page that fixes it: no "go to Settings".
                    if why.contains("terminal") {
                        why
                    } else if input.is_empty() {
                        "git has no diff.tool and no preset is installed: pick one above or type a command".to_string()
                    } else {
                        "This program was not found in PATH".to_string()
                    }
                },
            );
            if !input.is_empty() && !(input.contains("$LOCAL") && input.contains("$REMOTE")) {
                setting_status(
                    ui,
                    false,
                    "The command needs $LOCAL and $REMOTE: the tool would not know what to compare",
                );
            }
        },
    );
    changed
}

/// Presets with their install status, the editable command, and what it resolves to.
fn render_merge_tool_card(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
) -> bool {
    let mut changed = false;
    card_frame(
        ui,
        "External Merge Tool",
        "The 3-way merge tool of Open in <tool>: in the conflicted files' menus, the merge tool and the palette",
        |ui| {
            let presets = MERGE_TOOL_PRESETS.iter().map(|preset| {
                (
                    preset.name,
                    preset.command,
                    Probe::Program(preset.command.to_string()),
                )
            });
            if let Some(command) =
                preset_row(ui, "Presets:", |_| {}, presets, &state.merge_tool_input)
            {
                state.merge_tool_input = command.clone();
                config.merge_tool_command = command;
                changed = true;
            }
            ui.add_space(4.0);
            if setting_text_row(
                ui,
                "Merge tool command",
                "Program and arguments; $BASE, $LOCAL (A, checked out), $REMOTE (B, incoming) and $MERGED (the file to write) are replaced by the files. Leave empty to use the first installed preset.",
                Key::App("ctrlgit.mergeTool.command"),
                &mut state.merge_tool_input,
                "code --wait --merge $LOCAL $REMOTE $BASE $MERGED",
            ) {
                config.merge_tool_command = state.merge_tool_input.trim().to_string();
                changed = true;
            }
            let input = state.merge_tool_input.trim().to_string();
            let probe = Probe::MergeTool(input.clone());
            probe_status(
                ui,
                tool_probe::get(ui.ctx(), &probe),
                |tool| {
                    let prefix = if input.is_empty() {
                        "Using the first installed preset: "
                    } else {
                        "Will run "
                    };
                    format!("{prefix}{} → {}", tool.name, tool.path)
                },
                |_| {
                    if input.is_empty() {
                        "No preset is installed: pick one above or type a command".to_string()
                    } else {
                        "This program was not found in PATH".to_string()
                    }
                },
            );
            if !input.is_empty() && !input.contains("$MERGED") {
                setting_status(
                    ui,
                    false,
                    "The command has no $MERGED: the tool will not know which file to write.",
                );
            }
        },
    );
    changed
}
