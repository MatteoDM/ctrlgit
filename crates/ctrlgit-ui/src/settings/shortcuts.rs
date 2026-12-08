//! *Shortcuts*: the cheat sheet of every keyboard shortcut.

use super::*;
use crate::keys::Shortcut;

pub(super) struct ShortcutDef {
    pub(super) keys: Keys,
    pub(super) action: &'static str,
    pub(super) context: &'static str,
    pub(super) description: &'static str,
}

/// The keys of a row: shortcuts of the window, named by [`crate::keys`] as the menus and the
/// command palette name them, or a free text for what is not one (a click, keys of a list).
pub(super) enum Keys {
    Of(&'static [Shortcut]),
    Text(&'static str),
}

impl Keys {
    /// As the row shows them on this platform.
    pub(super) fn display(&self) -> String {
        match self {
            Keys::Of(shortcuts) => shortcuts
                .iter()
                .map(|shortcut| shortcut.label())
                .collect::<Vec<_>>()
                .join("  /  "),
            Keys::Text(text) => crate::keys::platform_text(text),
        }
    }
}

pub(super) const SHORTCUTS: &[ShortcutDef] = &[
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Settings]),
        action: "Open / Exit Settings",
        context: "Global",
        description: "Toggle full-workbench application preferences and configuration",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::OpenRepository]),
        action: "Open Repository",
        context: "Global",
        description: "Choose a repository folder with the system file dialog",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::CloneRepository]),
        action: "Clone Repository",
        context: "Global",
        description: "Repository Management on its Clone tab: from a URL or from a hosting account, with progress and cancel",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::GoToFile]),
        action: "Quick File Open",
        context: "Global",
        description: "Fuzzy-find and open any tracked repository file in the built-in viewer/editor",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::CommandPalette]),
        action: "Command Palette",
        context: "Global",
        description: "Search and execute Git operations, view toggles, and repository commands",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::NewTab, Shortcut::CloseTab]),
        action: "New / Close Repository Tab",
        context: "Global",
        description: "Open another repository in a new top-bar tab (as Open Repository and the tab bar's +), or close the active tab",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::NextTab, Shortcut::PreviousTab]),
        action: "Switch Repository Tab",
        context: "Global",
        description: "Cycle forward or backward through open repository tabs",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Reflog]),
        action: "Toggle Reflog Timeline",
        context: "Global",
        description: "Open or close the Git Reflog recovery timeline to inspect and restore previous HEAD states",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::ToggleInspector, Shortcut::ToggleSidebar]),
        action: "Toggle Inspector / Sidebar",
        context: "Global",
        description: "Show or hide the right-hand Inspector panel (Ctrl+B) or left-hand Sidebar (Ctrl+Shift+B)",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Refresh]),
        action: "Refresh Repository",
        context: "Global",
        description: "Reload git status, branches, worktrees, and commit history from disk",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Undo]),
        action: "Undo Git Action",
        context: "Global",
        description: "Revert the most recent staging, commit, or branch action",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Redo]),
        action: "Redo Git Action",
        context: "Global",
        description: "Restore what the last Undo reverted (Ctrl+Shift+Z works too)",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Find]),
        action: "Find",
        context: "Diff / File / Merge tool / Graph",
        description: "In a diff, a file or the merge tool: the find bar (match case, whole word, regular expression, Enter / Shift+Enter); elsewhere: search commits by message, author or SHA",
    },
    ShortcutDef {
        keys: Keys::Text("↑ / ↓  ·  Page Up / Page Down  ·  Home / End"),
        action: "Move Through Commits",
        context: "Graph",
        description: "Select the previous or next commit, a page further, or the first or last row",
    },
    ShortcutDef {
        keys: Keys::Text("Shift + ↑ / ↓  ·  Enter"),
        action: "Select a Range / Open the Commit",
        context: "Graph",
        description: "Stretch the selection along the history, as Shift + Click does; Enter opens the selected commit's first file, as a double-click",
    },
    ShortcutDef {
        keys: Keys::Text("Shift + Wheel"),
        action: "Scroll the Lanes Sideways",
        context: "Graph",
        description: "With the pointer over the commit list, when its lanes are wider than the Graph column (a trackpad's sideways swipe works too)",
    },
    ShortcutDef {
        keys: Keys::Text("↑ / ↓  ·  Enter  ·  Esc"),
        action: "Move Through the Refs",
        context: "Sidebar",
        description: "After a click on a branch, tag, worktree or stash: select the row above or below (its commit shows in the graph), Enter checks it out (or opens the worktree), Esc gives the keys back to the graph",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::ZoomIn, Shortcut::ZoomOut, Shortcut::ActualSize]),
        action: "Zoom In / Out / Reset",
        context: "Global",
        description: "Scale the whole window by 10% steps, or back to 100%",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::ToggleConsole]),
        action: "Toggle Git Console",
        context: "Global",
        description: "Open or close bottom drawer with git command output and logs (Ctrl+` works too)",
    },
    ShortcutDef {
        keys: Keys::Text("Escape"),
        action: "Exit / Cancel / Return",
        context: "Global",
        description: "Exit Settings, close center diff preview, dismiss modals, or clear multi-selection",
    },
    ShortcutDef {
        keys: Keys::Text("Mouse Back"),
        action: "Back to Graph",
        context: "Diff / File / Settings / Markdown preview",
        description: "One step back a click (Thumb / Extra button 1): close the diff, the file or the merge tool shown, or exit Settings; in the Markdown preview, back along the links followed first, then to the diff it was opened from. Alt+Left does the same when no text field has the keys",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::ReturnToParent]),
        action: "Return to the Main Repository",
        context: "Submodule / Worktree",
        description: "From a submodule opened in CtrlGit, open the repository that contains it again; a diff or a file shown closes first (the mouse's back button works too)",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::WordWrap]),
        action: "Toggle Word Wrap",
        context: "Diff / File / Compare",
        description: "Wrap long lines instead of scrolling sideways",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::MarkdownPreview]),
        action: "Toggle Markdown Preview",
        context: "File / Diff of a .md file",
        description: "Show a Markdown file as it reads, with its links and images, or its source",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::ReturnToParent]),
        action: "Back Along the Preview's Links",
        context: "Markdown preview",
        description: "Go back to the page shown before the last link followed in the preview, then to the diff the preview was opened from (the mouse's back button works too)",
    },
    ShortcutDef {
        keys: Keys::Text("↑ / ↓  ·  Page Up / Page Down  ·  Home / End"),
        action: "Scroll the Preview",
        context: "Markdown preview",
        description: "With the pointer over the preview, or after a click in it: a line, a screen, or the top and the end of the page",
    },
    ShortcutDef {
        keys: Keys::Text("Up  /  Down"),
        action: "Navigate Files / Lists / Commits",
        context: "Global / Inspector / Reflog",
        description: "Step through files in Inspector and Diff preview, entries in Reflog, categories in Settings, or commits in Graph",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Commit]),
        action: "Commit",
        context: "Working Changes",
        description: "Commit the staged changes with the message typed, from the message or when no other field has the keys",
    },
    ShortcutDef {
        keys: Keys::Text("↑ / ↓"),
        action: "Previous Commit Messages",
        context: "Commit Summary",
        description: "Bring back the messages written before in this repository, the newest first, also those of a commit git refused; ↓ past the newest gives back the message being written",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Save]),
        action: "Save the File",
        context: "File / Compare / Merge Tool",
        description: "Save the file being edited, or the merge tool's Output",
    },
    ShortcutDef {
        keys: Keys::Text("Space"),
        action: "Stage / Unstage the File Shown",
        context: "Working Changes",
        description: "Stage the unstaged file shown (or the files selected), or unstage a staged one, and show the next file of the list",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::PreviousFile, Shortcut::NextFile]),
        action: "Previous / Next File",
        context: "Diff / Compare / File View",
        description: "Step directly to the previous or next changed file across diff viewer, file viewer, and compare streams",
    },
    ShortcutDef {
        keys: Keys::Text("Shift + F7  /  F7"),
        action: "Previous / Next Change",
        context: "Diff / Compare / Merge Tool",
        description: "Jump to the previous or next block of changed lines; in Compare it goes on through the following files, in the merge tool through the conflicts, also from the Output and the find bar",
    },
    ShortcutDef {
        keys: Keys::Text("Drag  ·  Shift + Arrows  ·  Double-Click"),
        action: "Select Text",
        context: "Diff / File",
        description: "Select text as in an editor (a line from its number); its other occurrences are highlighted and marked in the overview ruler; right-click to stage, unstage or discard the lines it touches, or copy it",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Copy, Shortcut::SelectAll]),
        action: "Copy / Select All",
        context: "Diff / File / Compare",
        description: "Copy the selected text, or select the whole side (in Compare, the diff under the pointer)",
    },
    ShortcutDef {
        keys: Keys::Text("Ctrl + Click"),
        action: "Toggle Multi-Selection",
        context: "Graph / Files / Sidebar",
        description: "Select multiple commits for combined compare, files for bulk staging/discarding, or stashes, branches and tags to drop or delete together",
    },
    ShortcutDef {
        keys: Keys::Text("Shift + Click"),
        action: "Range Selection",
        context: "Graph / Files / Sidebar",
        description: "Select a contiguous range of commits, files, or sidebar stashes, branches and tags",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Delete]),
        action: "Drop Commits / Delete Picked Refs",
        context: "Graph / Sidebar",
        description: "In the graph: drop the selected commits from the branch checked out (asks first; Undo puts them back). In the sidebar: drop the stashes, or delete the branches or tags, picked with Ctrl/Shift + Click (asks first); Esc drops the picks",
    },
    ShortcutDef {
        keys: Keys::Text("Right-Click"),
        action: "Context Menu",
        context: "Sidebar / Graph / Files",
        description: "Open contextual actions for branches, tags, commits, submodules, or worktrees",
    },
    ShortcutDef {
        keys: Keys::Text("P / R / E / S / F / C / D / X  ·  Ctrl + ↑ / ↓"),
        action: "Rebase: Pick / Reword / Edit / Squash / Fixup / Fixup -C / Drop / Run, Move",
        context: "Rebase Editor",
        description: "Set the action of the selected rows (Ctrl/Shift + Click or Shift + ↑ / ↓ select several; Delete or Backspace drops them), or move the row up and down, in the interactive rebase editor",
    },
    ShortcutDef {
        keys: Keys::Text("G / B / S"),
        action: "Bisect: Good / Bad / Skip",
        context: "Bisect",
        description: "Answer for the commit being tested while the Bisect view is open",
    },
    ShortcutDef {
        keys: Keys::Text("Double-Click"),
        action: "Reset Splitter Width",
        context: "Splitters",
        description: "Reset left sidebar or right inspector splitters to standard default width",
    },
    ShortcutDef {
        keys: Keys::Text("Any Key  ·  Click  ·  Wheel"),
        action: "Skip the Startup Animation",
        context: "Startup",
        description: "Skip the animation the window opens with; the key, click or wheel turn reaches nothing under it",
    },
];

pub(super) fn render_shortcuts_section(ui: &mut Ui, filter: Option<&str>) {
    // A search no shortcut matches shows no card: headers over an empty table said nothing,
    // and kept the page from saying that the search found nothing.
    let shows = |sc: &ShortcutDef| {
        matches_filter(
            filter,
            &[&sc.keys.display(), sc.action, sc.context, sc.description],
        )
    };
    if filter.is_some() && !SHORTCUTS.iter().any(shows) {
        return;
    }
    card_frame(
        ui,
        "Keyboard & Navigation Shortcuts",
        "Quick reference cheatsheet for productivity shortcuts",
        |ui| {
            // One entry per shortcut: its keys and where it works on a line (wrapping when
            // they are many), then what it does, wrapped. The three-column table never wrapped
            // its last column and ran past the window at any font size (24/11/2026).
            for (i, sc) in SHORTCUTS.iter().filter(|sc| shows(sc)).enumerate() {
                if i > 0 {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
                ui.horizontal_wrapped(|ui| {
                    render_key_chips(ui, &sc.keys.display());
                    ui.add_space(6.0);
                    render_scope_badge(ui, sc.context);
                });
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(sc.action)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    )
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(sc.description)
                            .font(font_small())
                            .color(text_muted()),
                    )
                    .wrap(),
                );
            }
        },
    );
}

fn render_scope_badge(ui: &mut Ui, context: &str) {
    let font = font_small();
    let text_w = ui
        .painter()
        .layout_no_wrap(context.to_string(), font.clone(), info())
        .size()
        .x;
    let badge_w = (text_w + 14.0).max(56.0);
    // As tall as its text, with a little room: 18 px held the default font only.
    let badge_h = (font.size * 1.3 + 4.0).max(18.0);
    let (badge_rect, _) = ui.allocate_exact_size(vec2(badge_w, badge_h), Sense::hover());
    ui.painter().rect_filled(
        badge_rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        bg_hover(),
    );
    ui.painter().rect_stroke(
        badge_rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        Stroke::new(1.0, border()),
        egui::epaint::StrokeKind::Inside,
    );
    ui.painter().text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        context,
        font,
        info(),
    );
}

fn render_key_chips(ui: &mut Ui, keys_str: &str) {
    // Wrapped: a shortcut of many keys ran past a narrow window.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 0.0);
        let tokens: Vec<&str> = keys_str.split_whitespace().collect();
        for tok in tokens {
            if tok == "+" || tok == "/" {
                ui.label(
                    egui::RichText::new(tok)
                        .font(font_small())
                        .color(text_muted()),
                );
            } else {
                let text_w = ui
                    .painter()
                    .layout_no_wrap(tok.to_string(), font_small(), Color32::WHITE)
                    .size()
                    .x;
                // As tall as its key's name, as the scope badge.
                let chip_h = (font_small().size * 1.3 + 4.0).max(18.0);
                let (rect, _) = ui.allocate_exact_size(vec2(text_w + 10.0, chip_h), Sense::hover());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(crate::theme::RADIUS_ROW),
                    bg_tertiary(),
                );
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(crate::theme::RADIUS_ROW),
                    Stroke::new(1.0, border()),
                    egui::epaint::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    tok,
                    font_small(),
                    text_bright(),
                );
            }
        }
    });
}
