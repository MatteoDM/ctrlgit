//! *Keyboard Shortcuts*: every key of the window and the mouse gestures.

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
        description: "Show Settings in place of the repository, or go back to it",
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
        description: "The Repositories window on its Clone tab: from a URL or from a hosting account, with progress and cancel",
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
        keys: Keys::Of(&[Shortcut::NewTab]),
        action: "New Tab",
        context: "Global",
        description: "A tab with the first screen, as the tab bar's +: the repository opened, cloned or created from it takes its place",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::CloseTab]),
        action: "Close",
        context: "File / Global",
        description: "Close the file shown; with none, close the tab (a repository's only tab stays open)",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Quit]),
        action: "Quit",
        context: "Global",
        description: "Close CtrlGit, as File → Quit: edits, picks and plans not saved are asked about first",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::NextTab, Shortcut::PreviousTab]),
        action: "Switch Repository Tab",
        context: "Global",
        description: "Cycle forward or backward through open repository tabs",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Reflog]),
        action: "Reflog Explorer",
        context: "Global",
        description: "Show the Reflog Explorer, or go back to the graph from it: inspect and restore previous HEAD states",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::ToggleInspector, Shortcut::ToggleSidebar]),
        action: "Toggle Inspector / Sidebar",
        context: "Global",
        description: "Show or hide the right-hand Inspector panel (the first keys) or the left-hand Sidebar (the second)",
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
        description: crate::app::UNDO_DOES,
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Redo, Shortcut::RedoAlternate]),
        action: "Redo Git Action",
        context: "Global",
        description: "Restore what the last Undo reverted (either keys)",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Find]),
        action: "Find",
        context: "Diff / File / Merge tool / Graph",
        description: "In a diff, a file or the merge tool: the find bar (match case, whole word, regular expression; Enter goes to the next match); elsewhere: search commits by message, author or SHA",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::PreviousMatch]),
        action: "Previous Match",
        context: "Find bar",
        description: "Go back to the match before, as Enter goes to the next one; in the graph's search also ↑ (↓ for the next)",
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
        keys: Keys::Text("↑ / ↓  ·  Enter"),
        action: "Move Through the Refs",
        context: "Sidebar",
        description: "After a click on a branch, tag, worktree or stash: select the row above or below (its commit shows in the graph), Enter checks it out (or opens the worktree), Esc gives the keys back to the graph",
    },
    ShortcutDef {
        keys: Keys::Of(&[
            Shortcut::ZoomIn,
            Shortcut::ZoomInAlternate,
            Shortcut::ZoomOut,
            Shortcut::ActualSize,
        ]),
        action: "Zoom In / Out / Reset",
        context: "Global",
        description: "Scale the whole window by 10% steps, or back to 100%",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::ToggleConsole]),
        action: "Toggle Git Console",
        context: "Global",
        description: "Open or close bottom drawer with git command output and logs",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::ToggleTerminal]),
        action: "Toggle Terminal Drawer",
        context: "Global",
        description: "Open or close the integrated terminal at the repository root (a shell of its own, not the system terminal)",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::Escape]),
        action: "Exit / Cancel / Return",
        context: "Global",
        description: "Exit Settings, close the diff or the file shown, close a dialog, or clear a multi-selection",
    },
    ShortcutDef {
        keys: Keys::Text("Mouse Back"),
        action: "Back to Graph",
        context: "Diff / File / Settings / Markdown preview",
        description: "One step back a click (Thumb / Extra button 1): close the diff, the file or the merge tool shown, or exit Settings; in the Markdown preview, back along the links followed first, then to the diff it was opened from. The keys of Back (the next row) do the same when no text field has them",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::ReturnToParent]),
        action: "Back",
        context: "Diff / File / Settings / Submodule",
        description: "As the mouse's back button: close the diff, the file or the merge tool shown, or exit Settings; in the Markdown preview, back along the links followed, then to the diff it was opened from; in a submodule opened in CtrlGit with nothing of these shown, open the repository that contains it again",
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
        keys: Keys::Text("↑ / ↓  ·  Page Up / Page Down  ·  Home / End"),
        action: "Scroll the Preview",
        context: "Markdown preview",
        description: "With the pointer over the preview, or after a click in it: a line, a screen, or the top and the end of the page",
    },
    ShortcutDef {
        keys: Keys::Text("↑ / ↓"),
        action: "Navigate Files / Lists / Commits",
        context: "Global / Inspector / Reflog",
        description: "Step through the files of the inspector and of the diff shown, the entries of the Reflog Explorer, the pages of Settings, or the commits of the graph",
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
        description: "Save the file being edited, or the merge tool's Output and mark it resolved",
    },
    ShortcutDef {
        keys: Keys::Of(&[Shortcut::StageAndNext]),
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
        keys: Keys::Of(&[Shortcut::PreviousChange, Shortcut::NextChange]),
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
        keys: Keys::Of(&[
            Shortcut::RebasePick,
            Shortcut::RebaseReword,
            Shortcut::RebaseEdit,
            Shortcut::RebaseSquash,
            Shortcut::RebaseFixup,
            Shortcut::RebaseFixupMessage,
            Shortcut::RebaseDrop,
            Shortcut::RebaseExec,
            Shortcut::RebaseMoveUp,
            Shortcut::RebaseMoveDown,
        ]),
        action: "Rebase: Pick / Reword / Edit / Squash / Fixup / Fixup -C / Drop / Run, Move",
        context: "Rebase Editor",
        description: "Set the action of the selected rows (Ctrl/Shift + Click or Shift + ↑ / ↓ select several; Delete or Backspace drops them), or move the row up and down, in the interactive rebase editor",
    },
    ShortcutDef {
        keys: Keys::Of(&[
            Shortcut::BisectGood,
            Shortcut::BisectBad,
            Shortcut::BisectSkip,
        ]),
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
        "Keyboard Shortcuts",
        &format!(
            "Global keys wait while a dialog, the palette or a menu is open; in the terminal drawer only {} and {} pass",
            Shortcut::CommandPalette.label(),
            Shortcut::ToggleTerminal.label()
        ),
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
                        // "Ctrl + Click" is "⌘ + Click" on macOS.
                        egui::RichText::new(crate::keys::platform_text(sc.description))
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

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    /// The page says what Undo takes back in the card's words, as its button and menu entry do:
    /// it promised to undo staging, and called it *revert* (interface review of 0.33, E1).
    #[test]
    fn undo_undo__the_shortcuts_page_says_what_undo_undoes() {
        let undo = SHORTCUTS
            .iter()
            .find(|def| matches!(def.keys, Keys::Of([Shortcut::Undo])))
            .expect("Undo's row");
        assert_eq!(undo.description, crate::app::UNDO_DOES);
        assert!(!undo.description.contains("staging"));
    }

    /// The page has one name, the one of Help's entry, and its rows the words of the interface
    /// (interface review 0.33, D3: four names, "Reflog Timeline", "Up / Down" beside "↑ / ↓").
    #[test]
    fn settings_shortcuts__the_page_has_one_name_and_the_words_of_the_interface() {
        assert_eq!(SettingsCategory::Shortcuts.title(), "Keyboard Shortcuts");
        let source = include_str!("shortcuts.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        let menu = include_str!("../app/top_bar.rs");
        assert!(menu.contains("ui.button(\"Keyboard Shortcuts\")"));
        for old in ["Cheat Sheet", "Keyboard & Navigation"] {
            assert!(!source.contains(&format!("\"{old}")), "{old}");
        }
        for def in SHORTCUTS {
            let keys = match def.keys {
                Keys::Text(text) => text,
                _ => "",
            };
            for text in [def.action, def.context, def.description, keys] {
                // Spaces as drawn: "Up  /  Down" is the same words.
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                for avoided in [
                    "Reflog Timeline",
                    "Repository Management",
                    "Up / Down",
                    "Escape",
                    "center diff",
                ] {
                    assert!(!text.contains(avoided), "{text}");
                }
            }
        }
    }
}
