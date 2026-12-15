//! The keyboard shortcuts as the window names them: in the menus, the command palette, the
//! tooltips and the *Shortcuts* page of Settings. One name per shortcut, written here once,
//! so the places that show a key can't disagree with each other (`app/shortcuts.rs` reads the
//! keys; a test there presses each one named here).
//!
//! The names follow the platform: `Ctrl+Shift+P` on Windows and Linux, `⇧⌘P` on macOS, where
//! `app/shortcuts.rs` takes Command for Ctrl (`modifiers.command`).

/// A shortcut of the main window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shortcut {
    CommandPalette,
    GoToFile,
    Find,
    ToggleSidebar,
    ToggleInspector,
    ToggleConsole,
    /// The terminal drawer, ``Ctrl+` `` on every platform (``⌃` `` on macOS), as the editors
    /// professionals use open their integrated terminal.
    ToggleTerminal,
    WordWrap,
    MarkdownPreview,
    Undo,
    Redo,
    OpenRepository,
    CloneRepository,
    Settings,
    Reflog,
    NewTab,
    /// The file shown, else the tab (`close_view_or_tab`).
    CloseTab,
    /// *File → Quit*: `Ctrl+Q`, `⌘Q` on macOS.
    Quit,
    NextTab,
    PreviousTab,
    Refresh,
    ZoomIn,
    ZoomOut,
    ActualSize,
    ReturnToParent,
    Commit,
    Save,
    Copy,
    SelectAll,
    PreviousFile,
    NextFile,
    /// Drop the commits selected in the graph, or delete the refs picked in the sidebar (asking
    /// first): only where the keys are the graph's or the sidebar's ([`delete_pressed`]).
    Delete,
    /// Redo's other keys, `Ctrl+Shift+Z` (`⇧⌘Z`), as the editors have it.
    RedoAlternate,
    /// Zoom In's other keys, `Ctrl+=`: the `+` key without Shift.
    ZoomInAlternate,
    /// Close what is on top, go back to the graph, or drop a selection: Esc everywhere.
    Escape,
    /// The next block of changed lines of a diff (in Compare on through the next files), the
    /// next conflict in the merge tool.
    NextChange,
    PreviousChange,
    /// The previous match of a find bar (Enter is the next).
    PreviousMatch,
    /// Stage (or unstage) the file shown and show the next one.
    StageAndNext,
    BisectGood,
    BisectBad,
    BisectSkip,
    RebasePick,
    RebaseReword,
    RebaseEdit,
    RebaseSquash,
    RebaseFixup,
    /// `fixup -C`: the commit's message replaces the one it is folded into.
    RebaseFixupMessage,
    RebaseDrop,
    /// `exec`: a command run after the commit.
    RebaseExec,
    RebaseMoveUp,
    RebaseMoveDown,
}

/// Where a shortcut's keys are read. Keys of the window are unique; two views can give the same
/// keys their own meanings (S skips in Bisect and squashes in the rebase editor), as long as no
/// key of the window has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyScope {
    Window,
    Diff,
    FindBar,
    WorkingChanges,
    Bisect,
    RebaseEditor,
}

/// A modifier as the shortcut is written: `Command` is Ctrl, or ⌘ on macOS; `Control` is the
/// Control key on every platform (Ctrl+Tab: ⌘Tab belongs to macOS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modifier {
    Control,
    Alt,
    Shift,
    Command,
}

impl Shortcut {
    /// Every shortcut, for the tests that check each one is shown and works.
    pub const ALL: &'static [Shortcut] = &[
        Shortcut::CommandPalette,
        Shortcut::GoToFile,
        Shortcut::Find,
        Shortcut::ToggleSidebar,
        Shortcut::ToggleInspector,
        Shortcut::ToggleConsole,
        Shortcut::ToggleTerminal,
        Shortcut::WordWrap,
        Shortcut::MarkdownPreview,
        Shortcut::Undo,
        Shortcut::Redo,
        Shortcut::OpenRepository,
        Shortcut::CloneRepository,
        Shortcut::Settings,
        Shortcut::Reflog,
        Shortcut::NewTab,
        Shortcut::CloseTab,
        Shortcut::Quit,
        Shortcut::NextTab,
        Shortcut::PreviousTab,
        Shortcut::Refresh,
        Shortcut::ZoomIn,
        Shortcut::ZoomOut,
        Shortcut::ActualSize,
        Shortcut::ReturnToParent,
        Shortcut::Commit,
        Shortcut::Save,
        Shortcut::Copy,
        Shortcut::SelectAll,
        Shortcut::PreviousFile,
        Shortcut::NextFile,
        Shortcut::Delete,
        Shortcut::RedoAlternate,
        Shortcut::ZoomInAlternate,
        Shortcut::Escape,
        Shortcut::NextChange,
        Shortcut::PreviousChange,
        Shortcut::PreviousMatch,
        Shortcut::StageAndNext,
        Shortcut::BisectGood,
        Shortcut::BisectBad,
        Shortcut::BisectSkip,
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
    ];

    /// Where the keys are read.
    pub fn scope(self) -> KeyScope {
        match self {
            Shortcut::NextChange | Shortcut::PreviousChange => KeyScope::Diff,
            Shortcut::PreviousMatch => KeyScope::FindBar,
            Shortcut::StageAndNext => KeyScope::WorkingChanges,
            Shortcut::BisectGood | Shortcut::BisectBad | Shortcut::BisectSkip => KeyScope::Bisect,
            Shortcut::RebasePick
            | Shortcut::RebaseReword
            | Shortcut::RebaseEdit
            | Shortcut::RebaseSquash
            | Shortcut::RebaseFixup
            | Shortcut::RebaseFixupMessage
            | Shortcut::RebaseDrop
            | Shortcut::RebaseExec
            | Shortcut::RebaseMoveUp
            | Shortcut::RebaseMoveDown => KeyScope::RebaseEditor,
            _ => KeyScope::Window,
        }
    }

    fn parts(self) -> (&'static [Modifier], &'static str) {
        use Modifier::*;
        match self {
            Shortcut::CommandPalette => (&[Shift, Command], "P"),
            Shortcut::GoToFile => (&[Command], "P"),
            Shortcut::Find => (&[Command], "F"),
            Shortcut::ToggleSidebar => (&[Shift, Command], "B"),
            Shortcut::ToggleInspector => (&[Command], "B"),
            Shortcut::ToggleConsole => (&[Command], "J"),
            Shortcut::ToggleTerminal => (&[Control], "`"),
            Shortcut::WordWrap => (&[Alt], "Z"),
            Shortcut::MarkdownPreview => (&[Shift, Command], "V"),
            Shortcut::Undo => (&[Command], "Z"),
            Shortcut::Redo => (&[Command], "Y"),
            Shortcut::OpenRepository => (&[Command], "O"),
            Shortcut::CloneRepository => (&[Shift, Command], "O"),
            Shortcut::Settings => (&[Command], ","),
            Shortcut::Reflog => (&[Command], "H"),
            Shortcut::NewTab => (&[Command], "T"),
            Shortcut::CloseTab => (&[Command], "W"),
            Shortcut::Quit => (&[Command], "Q"),
            Shortcut::NextTab => (&[Control], "Tab"),
            Shortcut::PreviousTab => (&[Control, Shift], "Tab"),
            Shortcut::Refresh => (&[], "F5"),
            Shortcut::ZoomIn => (&[Command], "+"),
            Shortcut::ZoomOut => (&[Command], "-"),
            Shortcut::ActualSize => (&[Command], "0"),
            Shortcut::ReturnToParent => (&[Alt], "Left"),
            Shortcut::Commit => (&[Command], "Enter"),
            Shortcut::Save => (&[Command], "S"),
            Shortcut::Copy => (&[Command], "C"),
            Shortcut::SelectAll => (&[Command], "A"),
            Shortcut::PreviousFile => (&[Alt], "Up"),
            Shortcut::NextFile => (&[Alt], "Down"),
            Shortcut::Delete => (&[], "Delete"),
            Shortcut::RedoAlternate => (&[Shift, Command], "Z"),
            Shortcut::ZoomInAlternate => (&[Command], "="),
            Shortcut::Escape => (&[], "Esc"),
            Shortcut::NextChange => (&[], "F7"),
            Shortcut::PreviousChange => (&[Shift], "F7"),
            Shortcut::PreviousMatch => (&[Shift], "Enter"),
            Shortcut::StageAndNext => (&[], "Space"),
            Shortcut::BisectGood => (&[], "G"),
            Shortcut::BisectBad => (&[], "B"),
            Shortcut::BisectSkip => (&[], "S"),
            Shortcut::RebasePick => (&[], "P"),
            Shortcut::RebaseReword => (&[], "R"),
            Shortcut::RebaseEdit => (&[], "E"),
            Shortcut::RebaseSquash => (&[], "S"),
            Shortcut::RebaseFixup => (&[], "F"),
            Shortcut::RebaseFixupMessage => (&[], "C"),
            Shortcut::RebaseDrop => (&[], "D"),
            Shortcut::RebaseExec => (&[], "X"),
            Shortcut::RebaseMoveUp => (&[Command], "Up"),
            Shortcut::RebaseMoveDown => (&[Command], "Down"),
        }
    }

    /// The shortcut's name on this platform: `Ctrl+Shift+P`, or `⇧⌘P` on macOS.
    pub fn label(self) -> String {
        self.label_for(cfg!(target_os = "macos"))
    }

    /// The name on macOS (`mac`) or on the other platforms, whichever runs the code.
    pub fn label_for(self, mac: bool) -> String {
        let (modifiers, key) = self.parts();
        if mac {
            // Apple's order: Control, Option, Shift, Command, then the key, with no separator.
            let mut text = String::new();
            for (modifier, symbol) in [
                (Modifier::Control, "⌃"),
                (Modifier::Alt, "⌥"),
                (Modifier::Shift, "⇧"),
                (Modifier::Command, "⌘"),
            ] {
                if modifiers.contains(&modifier) {
                    text.push_str(symbol);
                }
            }
            text.push_str(match key {
                "Left" => "←",
                "Up" => "↑",
                "Down" => "↓",
                "Enter" => "↩",
                "Tab" => "⇥",
                // The key Mac keyboards name delete (Backspace): [`delete_pressed`].
                "Delete" => "⌫",
                other => other,
            });
            text
        } else {
            let mut parts: Vec<&str> = Vec::new();
            for (modifier, name) in [
                (Modifier::Control, "Ctrl"),
                (Modifier::Command, "Ctrl"),
                (Modifier::Shift, "Shift"),
                (Modifier::Alt, "Alt"),
            ] {
                if modifiers.contains(&modifier) && !parts.contains(&name) {
                    parts.push(name);
                }
            }
            parts.push(key);
            parts.join("+")
        }
    }

    /// `text` followed by the shortcut in brackets, for a tooltip: "Find (Ctrl+F)".
    pub fn hint(self, text: &str) -> String {
        format!("{text} ({})", self.label())
    }
}

/// Whether the key of [`Shortcut::Delete`] was pressed, with no modifier: Delete, and on macOS
/// also the key its keyboards name delete (egui's Backspace), as Finder and Mail take it.
pub fn delete_pressed(input: &egui::InputState) -> bool {
    input.modifiers.is_none()
        && (input.key_pressed(egui::Key::Delete)
            || (cfg!(target_os = "macos") && input.key_pressed(egui::Key::Backspace)))
}

/// A key written in a free text (the Shortcuts page's keys that are not shortcuts of the
/// window: F7 in a diff, Ctrl+Click in a list), named for the platform as [`Shortcut::label`]
/// does: on macOS `Ctrl` is ⌘, `Alt` is ⌥ and `Shift` is ⇧.
pub fn platform_text(text: &str) -> String {
    platform_text_for(text, cfg!(target_os = "macos"))
}

pub fn platform_text_for(text: &str, mac: bool) -> String {
    if !mac {
        return text.to_string();
    }
    text.replace("Ctrl", "⌘")
        .replace("Alt", "⌥")
        .replace("Shift", "⇧")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_named_for_each_platform() {
        assert_eq!(Shortcut::CommandPalette.label_for(false), "Ctrl+Shift+P");
        assert_eq!(Shortcut::CommandPalette.label_for(true), "⇧⌘P");
        assert_eq!(Shortcut::PreviousTab.label_for(false), "Ctrl+Shift+Tab");
        assert_eq!(Shortcut::PreviousTab.label_for(true), "⌃⇧⇥");
        assert_eq!(Shortcut::ReturnToParent.label_for(false), "Alt+Left");
        assert_eq!(Shortcut::ReturnToParent.label_for(true), "⌥←");
        assert_eq!(Shortcut::Refresh.label_for(true), "F5");
        assert_eq!(Shortcut::Settings.label_for(false), "Ctrl+,");
        assert_eq!(Shortcut::Delete.label_for(false), "Delete");
        assert_eq!(Shortcut::Delete.label_for(true), "⌫");
        assert_eq!(
            Shortcut::Find.hint("Find"),
            format!("Find ({})", Shortcut::Find.label())
        );
        assert_eq!(platform_text_for("Ctrl + Click", true), "⌘ + Click");
        assert_eq!(platform_text_for("Ctrl + Click", false), "Ctrl + Click");
    }

    /// Two shortcuts share keys only in two views of their own: never with a key of the window,
    /// nor in one view (interface review 0.33, C3: F7, Space, Ctrl+Shift+Z, G / B / S and the
    /// rebase letters were outside this list, so this test never saw them).
    #[test]
    fn no_two_shortcuts_share_keys() {
        for (i, a) in Shortcut::ALL.iter().enumerate() {
            for b in &Shortcut::ALL[i + 1..] {
                for mac in [false, true] {
                    let shared = a.label_for(mac) == b.label_for(mac);
                    let apart = a.scope() != b.scope()
                        && a.scope() != KeyScope::Window
                        && b.scope() != KeyScope::Window;
                    assert!(!shared || apart, "{a:?} and {b:?} have the same keys");
                }
            }
        }
    }

    /// No text of the window writes "Ctrl+" itself: the key comes from [`Shortcut`], named as
    /// the platform names it (⌘ on macOS). Tests and this file aside.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn settings_shortcuts__no_text_writes_ctrl_by_hand() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        let mut stack = vec![src.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    if !path.ends_with("e2e_tests") {
                        stack.push(path);
                    }
                    continue;
                }
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                if path.extension().is_none_or(|ext| ext != "rs")
                    || name == "keys.rs"
                    || name == "tests.rs"
                    || name.ends_with("_tests.rs")
                {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                for (number, line) in text.lines().enumerate() {
                    if line.trim_start().starts_with("#[cfg(test)]") {
                        break;
                    }
                    let code = line.split("//").next().unwrap_or_default();
                    // In a literal: after an odd number of quotes.
                    if let Some(at) = code.find("Ctrl+")
                        && code[..at].matches('"').count() % 2 == 1
                    {
                        found.push(format!("{}:{}", path.display(), number + 1));
                    }
                }
            }
        }
        assert!(found.is_empty(), "\"Ctrl+\" written by hand: {found:#?}");
    }
}
