//! A menu entry, a button of the action bar or of a Settings page that is off says why on hover
//! (milestone M5 outside the palette; interface review of 0.33, A7): 92 of 143 `add_enabled`
//! had no reason, and the user met git's error after the click instead. This test reads the
//! sources of the menus, the action bar, the panels around the graph and the Settings pages, and
//! fails on an `add_enabled` or `add_enabled_ui` with no `on_disabled_hover_text` in the lines of
//! its call: what turns a control off takes `crate::buttons::add_or_why` or `ui_or_why`, which
//! take the reason with the condition.
//!
//! The dialogs (`app/prompt_modal.rs`, `modals/`) are not read: their buttons are off until a
//! field is filled, and the field says what it lacks under it. Test code is not read.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod source_scan;

use source_scan::{code_lines, rust_files, test_only};
use std::path::Path;

/// The files and folders read, under `src/`: where menus, the bars and the Settings pages are.
const READ: &[&str] = &[
    "app.rs",
    "app/top_bar.rs",
    "app/status_bar.rs",
    "app/graph_tab.rs",
    "app/repo_tab_bar.rs",
    "branch_menu.rs",
    "bisect_panel.rs",
    "toolbar.rs",
    "graph",
    "sidebar",
    "inspector/mod.rs",
    "inspector/file_tree.rs",
    "inspector/diff_view.rs",
    "inspector/blame_view.rs",
    "settings",
];

/// How many lines after `add_enabled` its call may take before the reason.
const CALL_LINES: usize = 14;

#[test]
fn app_context_menus__no_entry_is_off_without_a_reason() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    for place in READ {
        let path = src.join(place);
        if path.is_dir() {
            rust_files(&path, &mut files);
        } else {
            assert!(path.is_file(), "{place} is gone: update READ");
            files.push(path);
        }
    }
    let mut silent = Vec::new();
    for file in &files {
        let name = file
            .strip_prefix(&src)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        if test_only(&name) {
            continue;
        }
        let source = std::fs::read_to_string(file).expect("read a source file");
        let lines = code_lines(&source);
        for (at, (number, line)) in lines.iter().enumerate() {
            if !(line.contains("add_enabled(") || line.contains("add_enabled_ui(")) {
                continue;
            }
            let said = lines[at..(at + CALL_LINES).min(lines.len())]
                .iter()
                .any(|(_, line)| line.contains("on_disabled_hover_text"));
            if !said {
                silent.push(format!("{name}:{number}: {}", line.trim()));
            }
        }
    }
    assert!(
        silent.is_empty(),
        "turned off without saying why (use crate::buttons::add_or_why or ui_or_why):\n{}",
        silent.join("\n")
    );
}
