//! *Shortcuts*: the cheat sheet of every keyboard shortcut.

use super::*;

pub(super) struct ShortcutDef {
    pub(super) keys: &'static str,
    pub(super) action: &'static str,
    pub(super) context: &'static str,
    pub(super) description: &'static str,
}

pub(super) const SHORTCUTS: &[ShortcutDef] = &[
    ShortcutDef {
        keys: "Ctrl + ,",
        action: "Open / Exit Settings",
        context: "Global",
        description: "Toggle full-workbench application preferences and configuration",
    },
    ShortcutDef {
        keys: "Ctrl + O",
        action: "Open Repository",
        context: "Global",
        description: "Choose a repository folder with the system file dialog",
    },
    ShortcutDef {
        keys: "Ctrl + Shift + O",
        action: "Clone Repository",
        context: "Global",
        description: "Repository Management on its Clone tab: from a URL or from a hosting account, with progress and cancel",
    },
    ShortcutDef {
        keys: "Ctrl + P",
        action: "Quick File Open",
        context: "Global",
        description: "Fuzzy-find and open any tracked repository file in the built-in viewer/editor",
    },
    ShortcutDef {
        keys: "Ctrl + Shift + P",
        action: "Command Palette",
        context: "Global",
        description: "Search and execute Git operations, view toggles, and repository commands",
    },
    ShortcutDef {
        keys: "Ctrl + T  ·  Ctrl + W",
        action: "New / Close Repository Tab",
        context: "Global",
        description: "Open another repository in a new top-bar tab, or close the active tab",
    },
    ShortcutDef {
        keys: "Ctrl + Tab  /  Ctrl + Shift + Tab",
        action: "Switch Repository Tab",
        context: "Global",
        description: "Cycle forward or backward through open repository tabs",
    },
    ShortcutDef {
        keys: "Ctrl + H",
        action: "Toggle Reflog Timeline",
        context: "Global",
        description: "Open or close the Git Reflog recovery timeline to inspect and restore previous HEAD states",
    },
    ShortcutDef {
        keys: "Ctrl + B  ·  Ctrl + Shift + B",
        action: "Toggle Inspector / Sidebar",
        context: "Global",
        description: "Show or hide the right-hand Inspector panel (Ctrl+B) or left-hand Sidebar (Ctrl+Shift+B)",
    },
    ShortcutDef {
        keys: "F5",
        action: "Refresh Repository",
        context: "Global",
        description: "Reload git status, branches, worktrees, and commit history from disk",
    },
    ShortcutDef {
        keys: "Ctrl + Z",
        action: "Undo Git Action",
        context: "Global",
        description: "Revert the most recent staging, commit, or branch action",
    },
    ShortcutDef {
        keys: "Ctrl + Shift + Z  /  Ctrl + Y",
        action: "Redo Git Action",
        context: "Global",
        description: "Restore what the last Undo reverted",
    },
    ShortcutDef {
        keys: "Ctrl + F",
        action: "Find",
        context: "Diff / File / Merge tool / Graph",
        description: "In a diff, a file or the merge tool: the find bar (match case, whole word, regular expression, Enter / Shift+Enter); elsewhere: search commits by message, author or SHA, as in GitKraken",
    },
    ShortcutDef {
        keys: "↑ / ↓  ·  Page Up / Page Down  ·  Home / End",
        action: "Move Through Commits",
        context: "Graph",
        description: "Select the previous or next commit, a page further, or the first or last row",
    },
    ShortcutDef {
        keys: "Ctrl + +  /  Ctrl + -  /  Ctrl + 0",
        action: "Zoom In / Out / Reset",
        context: "Global",
        description: "Scale the whole window by 10% steps, or back to 100%",
    },
    ShortcutDef {
        keys: "Ctrl + `  /  Ctrl + J",
        action: "Toggle Git Console",
        context: "Global",
        description: "Open or close bottom drawer with git command output and logs",
    },
    ShortcutDef {
        keys: "Escape",
        action: "Exit / Cancel / Return",
        context: "Global",
        description: "Exit Settings, close center diff preview, dismiss modals, or clear multi-selection",
    },
    ShortcutDef {
        keys: "Mouse Back",
        action: "Back to Graph",
        context: "Diff / Settings",
        description: "Return directly to commit graph (Thumb / Extra button 1)",
    },
    ShortcutDef {
        keys: "Alt + Left",
        action: "Back to Graph",
        context: "Diff",
        description: "Navigate back from center diff viewer to graph canvas",
    },
    ShortcutDef {
        keys: "Alt + Z",
        action: "Toggle Word Wrap",
        context: "Diff / File / Compare",
        description: "Wrap long lines instead of scrolling sideways",
    },
    ShortcutDef {
        keys: "Up  /  Down",
        action: "Navigate Files / Lists / Commits",
        context: "Global / Inspector / Reflog",
        description: "Step through files in Inspector and Diff preview, entries in Reflog, categories in Settings, or commits in Graph",
    },
    ShortcutDef {
        keys: "Space",
        action: "Stage / Unstage the File Shown",
        context: "Working Changes",
        description: "Stage the unstaged file shown (or the files selected), or unstage a staged one, and show the next file of the list",
    },
    ShortcutDef {
        keys: "Alt + Up  /  Alt + Down",
        action: "Previous / Next File",
        context: "Diff / Compare / File View",
        description: "Step directly to the previous or next changed file across diff viewer, file viewer, and compare streams",
    },
    ShortcutDef {
        keys: "Shift + F7  /  F7",
        action: "Previous / Next Change",
        context: "Diff / Compare / Merge Tool",
        description: "Jump to the previous or next block of changed lines; in Compare it goes on through the following files, in the merge tool through the conflicts, also from the Output and the find bar",
    },
    ShortcutDef {
        keys: "Drag  ·  Shift + Arrows  ·  Double-Click",
        action: "Select Text",
        context: "Diff / File",
        description: "Select text as in an editor (a line from its number); its other occurrences are highlighted and marked in the overview ruler; right-click to stage, unstage or discard the lines it touches, or copy it",
    },
    ShortcutDef {
        keys: "Ctrl + C  ·  Ctrl + A",
        action: "Copy / Select All",
        context: "Diff / File",
        description: "Copy the selected text, or select the whole side",
    },
    ShortcutDef {
        keys: "Ctrl + Click",
        action: "Toggle Multi-Selection",
        context: "Graph / Files / Sidebar",
        description: "Select multiple commits for combined compare, files for bulk staging/discarding, or stashes, branches and tags to drop or delete together",
    },
    ShortcutDef {
        keys: "Shift + Click",
        action: "Range Selection",
        context: "Graph / Files / Sidebar",
        description: "Select a contiguous range of commits, files, or sidebar stashes, branches and tags",
    },
    ShortcutDef {
        keys: "Delete",
        action: "Drop / Delete Picked Refs",
        context: "Sidebar",
        description: "Drop the stashes, or delete the branches or tags, picked with Ctrl/Shift + Click (asks first); Esc drops the picks",
    },
    ShortcutDef {
        keys: "Right-Click",
        action: "Context Menu",
        context: "Sidebar / Graph / Files",
        description: "Open contextual actions for branches, tags, commits, submodules, or worktrees",
    },
    ShortcutDef {
        keys: "G / B / S",
        action: "Bisect: Good / Bad / Skip",
        context: "Bisect",
        description: "Answer for the commit being tested while the Bisect view is open",
    },
    ShortcutDef {
        keys: "Double-Click",
        action: "Reset Splitter Width",
        context: "Splitters",
        description: "Reset left sidebar or right inspector splitters to standard default width",
    },
];

pub(super) fn render_shortcuts_section(ui: &mut Ui, filter: Option<&str>) {
    // A search no shortcut matches shows no card: headers over an empty table said nothing,
    // and kept the page from saying that the search found nothing.
    let shows = |sc: &ShortcutDef| {
        matches_filter(filter, &[sc.keys, sc.action, sc.context, sc.description])
    };
    if filter.is_some() && !SHORTCUTS.iter().any(shows) {
        return;
    }
    card_frame(
        ui,
        "Keyboard & Navigation Shortcuts",
        "Quick reference cheatsheet for productivity shortcuts",
        |ui| {
            egui::Grid::new("settings_shortcuts_grid")
                .num_columns(3)
                .spacing(vec2(16.0, 8.0))
                .striped(false)
                .show(ui, |ui| {
                    // Header row
                    ui.label(
                        egui::RichText::new("SHORTCUT KEY")
                            .font(font_small())
                            .strong()
                            .color(text_muted()),
                    );
                    ui.label(
                        egui::RichText::new("SCOPE")
                            .font(font_small())
                            .strong()
                            .color(text_muted()),
                    );
                    ui.label(
                        egui::RichText::new("ACTION & DESCRIPTION")
                            .font(font_small())
                            .strong()
                            .color(text_muted()),
                    );
                    ui.end_row();

                    // Rows
                    for sc in SHORTCUTS {
                        if !shows(sc) {
                            continue;
                        }

                        // Column 1: Key chips
                        render_key_chips(ui, sc.keys);

                        // Column 2: Scope badge (properly sized to text)
                        render_scope_badge(ui, sc.context);

                        // Column 3: Action + description
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(sc.action)
                                    .font(font_body())
                                    .strong()
                                    .color(text_primary()),
                            );
                            ui.label(
                                egui::RichText::new(format!("— {}", sc.description))
                                    .font(font_small())
                                    .color(text_muted()),
                            );
                        });
                        ui.end_row();
                    }
                });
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
    let (badge_rect, _) = ui.allocate_exact_size(vec2(badge_w, 18.0), Sense::hover());
    ui.painter()
        .rect_filled(badge_rect, CornerRadius::same(3), bg_hover());
    ui.painter().rect_stroke(
        badge_rect,
        CornerRadius::same(3),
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
    ui.horizontal(|ui| {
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
                let (rect, _) = ui.allocate_exact_size(vec2(text_w + 10.0, 18.0), Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(3), bg_tertiary());
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(3),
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
