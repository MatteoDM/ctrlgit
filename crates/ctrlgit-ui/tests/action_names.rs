//! One action, one name (interface review 0.33, B1 and B2; rules R10.12 and R10.13). The actions
//! menus, buttons and the palette offer most (checkout, force push, stash, reset, the file
//! manager, the merge tool, LFS locks, hiding in the graph) had three to six names: who looked
//! for the name of a menu in the palette or the guide did not find it. Their names are written
//! once, in `src/labels.rs`, with the table in `docs/spec/glossary.md` (*Action names*).
//!
//! This test reads the sources of `ctrlgit-ui` (not the tests) and fails on a text that names
//! one of these actions another way: each name it replaced is listed below with the one to use.
//! A new action that gets a second name adds the old one here.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod source_scan;

use regex::Regex;
use source_scan::{code_lines, rust_files, test_only};
use std::path::Path;

/// Another name of an action (a regular expression over the text of a string literal), and the
/// name of `labels.rs` to use instead.
const OTHER_NAMES: &[(&str, &str)] = &[
    // Checkout: "Check Out", the verb, in two words.
    (
        r"\bCheckout (Branch|branch|Tag|tag|Commit|Local|as\b|'|\{)",
        "Check Out … (labels::CHECK_OUT_*)",
    ),
    (r"& Checkout", "labels::CREATE_AND_CHECK_OUT"),
    (r"^Checkout$", "labels::CHECK_OUT"),
    (r"\\u\{E182\} Check out", "Check Out … (labels::check_out*)"),
    (
        r"Switch to [Bb]ranch",
        "labels::PALETTE_CHECK_OUT_BRANCH, CHECK_OUT_BRANCH",
    ),
    // Force push.
    (r"Force Push branch", "labels::force_push_branch"),
    (r"Force Push Current Branch", "labels::PALETTE_FORCE_PUSH"),
    (r"Force with Lease", "labels::FORCE_PUSH_WITH_LEASE"),
    (
        r"Force Push \(with lease\)",
        "labels::FORCE_PUSH_WITH_LEASE, force_push_to",
    ),
    (r"Replace the Remote Branch", "labels::FORCE_PUSH_TITLE"),
    (r"Confirm Force Push", "labels::FORCE_PUSH_TITLE"),
    (
        r"Force Push Confirmation Required",
        "labels::FORCE_PUSH_TITLE",
    ),
    (r"^Force \(--force\)$", "labels::FORCE_PUSH_FORCE"),
    // Stash.
    (
        r"\(keep stash\)|\(keep in list\)|\(keep it\)",
        "labels::APPLY_STASH, APPLY_LATEST_STASH",
    ),
    (r"\(apply & (remove|delete)\)", "labels::POP_STASH"),
    (r"\(delete stash\)", "labels::DROP_STASH"),
    (
        r"[Qq]uick [Ss]tash (all|uncommitted)",
        "labels::QUICK_STASH",
    ),
    (
        r"(Apply|Pop) latest stash",
        "labels::APPLY_LATEST_STASH, POP_LATEST_STASH",
    ),
    (r"Stash with message", "labels::STASH_CHANGES"),
    (
        r"^Clear all stashes$|^Clear stashes$",
        "labels::CLEAR_ALL_STASHES",
    ),
    (r"Branch from stash", "labels::BRANCH_FROM_STASH"),
    (r"^Drop stash(es)?$", "Drop Stash, Drop Stashes"),
    // Reset.
    (
        r"^(Soft|Mixed|Hard) \(",
        "labels::SOFT_RESET, MIXED_RESET, HARD_RESET",
    ),
    (
        r"(Soft|Mixed|Hard) Reset \(--",
        "labels::SOFT_RESET, MIXED_RESET, HARD_RESET",
    ),
    (r"Reset current branch to this", "labels::reset_to_here"),
    (r"Reset to this Entry", "labels::reset_to_this_entry"),
    (r"^Hard reset$", "labels::HARD_RESET_TITLE"),
    // The file manager.
    (
        r"Open in Folder|Show in File Manager|' in Folder",
        "labels::REVEAL_IN_FILE_MANAGER",
    ),
    // The merge tool: CtrlGit's own is the merge tool, the program of Settings the external one.
    (
        r"Merge Editor|merge editor|[Cc]onflict editor",
        "labels::OPEN_IN_MERGE_TOOL (merge tool)",
    ),
    // LFS locks.
    (
        r"(Lock|Unlock) \(Git LFS\)",
        "labels::LOCK_LFS_FILE, UNLOCK_LFS_FILE",
    ),
    (r"View Locked Files", "labels::PALETTE_MANAGE_LFS_LOCKS"),
    (
        r"Manage LFS Locks\.\.\.|^Git LFS\.\.\.$",
        "labels::MANAGE_LFS_LOCKS, GIT_LFS_SUBMENU",
    ),
    // Hide in the graph: one word for one thing.
    (
        r"\((Un)?[Mm]ute\)|\b(Un)?[Mm]uted? (branch|all|tag|stash)",
        "labels::hide_in_graph (hide, show)",
    ),
];

#[test]
fn app_menu_bar__one_action_has_one_name_in_menus_buttons_and_the_palette() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let literal = Regex::new(r#""((?:[^"\\]|\\.)*)""#).unwrap();
    let names: Vec<(Regex, &str)> = OTHER_NAMES
        .iter()
        .map(|(pattern, use_instead)| (Regex::new(pattern).unwrap(), *use_instead))
        .collect();
    let mut found = Vec::new();
    for file in &files {
        let name = file
            .strip_prefix(&src)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        if test_only(&name) || name == "labels.rs" {
            continue;
        }
        let source = std::fs::read_to_string(file).unwrap();
        for (line_number, line) in code_lines(&source) {
            for text in literal
                .captures_iter(line)
                .map(|c| c.get(1).unwrap().as_str())
            {
                for (other, use_instead) in &names {
                    if other.is_match(text) {
                        found.push(format!(
                            "{name}:{line_number}: \"{text}\": use {use_instead}"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "{} texts name an action another way:\n{}",
        found.len(),
        found.join("\n")
    );
}

/// What deletes or discards is red where `labels.rs` names it; a force push is in the warning's
/// color (R10.13). A line that shows one of these names takes `danger_item` or `warning_item`
/// (or the color itself) within the lines of its call, or is a dialog's own title or button, or
/// the name of an icon button.
#[test]
fn app_menu_bar__what_asks_before_deleting_is_red_and_a_force_push_in_the_warnings_color() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let danger = [
        "labels::DROP_STASH",
        "labels::drop_stashes",
        "labels::CLEAR_ALL_STASHES",
        "labels::HARD_RESET,",
        "labels::HARD_RESET)",
    ];
    let warning = [
        "labels::FORCE_PUSH)",
        "labels::FORCE_PUSH,",
        "labels::force_push_branch",
        "labels::force_push_to",
    ];
    let mut wrong = Vec::new();
    for file in &files {
        let name = file
            .strip_prefix(&src)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        if test_only(&name) || name == "labels.rs" {
            continue;
        }
        let source = std::fs::read_to_string(file).unwrap();
        let lines = code_lines(&source);
        for (at, (line_number, line)) in lines.iter().enumerate() {
            let around = lines[at.saturating_sub(6)..(at + 3).min(lines.len())]
                .iter()
                .map(|(_, line)| *line)
                .collect::<Vec<_>>()
                .join("\n");
            // An icon button has no text to color: its name is what a screen reader says.
            // The name itself, not one that starts with it (`DROP_STASH_DOES`).
            let names = |name: &&str| {
                line.match_indices(*name).any(|(at, _)| {
                    !line[at + name.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
                })
            };
            if danger.iter().any(names)
                && !around.contains("danger_item")
                && !around.contains("danger()")
                && !around.contains("codicon_icon_button")
            {
                wrong.push(format!("{name}:{line_number}: not red: {}", line.trim()));
            }
            // The palette's own title and the command entry of a menu, which colors it.
            if warning.iter().any(|name| line.contains(name))
                && !around.contains("warning_item")
                && !around.contains("warning()")
                && !around.contains("command_entry")
                && !around.contains("PaletteCommand::ForcePush, crate::labels::FORCE_PUSH")
            {
                wrong.push(format!(
                    "{name}:{line_number}: not in the warning's color: {}",
                    line.trim()
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The words of `docs/spec/glossary.md`'s **Avoid** column, each with the term to use: the first
/// column of its row.
fn words_to_avoid() -> Vec<(String, String)> {
    let glossary = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/spec/glossary.md");
    let text = std::fs::read_to_string(glossary).unwrap();
    let mut avoid = Vec::new();
    let mut column = None;
    for line in text.lines() {
        if !line.starts_with('|') {
            column = None;
            continue;
        }
        let cells: Vec<&str> = line
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        let Some(at) = column else {
            column = Some(
                cells
                    .iter()
                    .position(|cell| cell.eq_ignore_ascii_case("avoid")),
            );
            continue;
        };
        let Some(at) = at else { continue };
        if at >= cells.len() || cells[0].chars().all(|c| "-: ".contains(c)) {
            continue;
        }
        let term = cells[0].trim_matches(['`', '*', '_', ' ']).to_string();
        for word in cells[at].split(',') {
            let word = word.trim_matches(['`', '*', '_', ' ', '.']);
            if !word.is_empty() && !["-", "—", "none"].contains(&word) {
                avoid.push((word.to_string(), term.clone()));
            }
        }
    }
    avoid
}

/// No text of the interface uses a word the glossary says to avoid (interface review 0.33, X16;
/// rule R7.1): "Git Console & Diagnostics", "Working Copy", "Repository Management" were left
/// in the code while the documents said otherwise. `docs/spec/check.sh` checks the same with
/// `catalog.py --strings`. A line that keeps an old name on purpose, as a word the search still
/// finds, says `glossary: old name` in a comment.
#[test]
fn app_menu_bar__no_text_of_the_interface_uses_a_word_the_glossary_avoids() {
    let avoid = words_to_avoid();
    assert!(avoid.len() > 20, "the glossary was read: {}", avoid.len());
    let patterns: Vec<(Regex, &str, &str)> = avoid
        .iter()
        .map(|(word, term)| {
            let escaped = regex::escape(word);
            let plural = match word.strip_suffix('y') {
                Some(stem) if word.len() > 2 && !stem.ends_with(['a', 'e', 'i', 'o', 'u']) => {
                    format!("{}(?:y|ies)", regex::escape(stem))
                }
                _ => format!("{escaped}(?:s|es)?"),
            };
            let pattern = format!(r"(?i)(?:^|[^\w-]){plural}(?:$|[^\w-])");
            (Regex::new(&pattern).unwrap(), word.as_str(), term.as_str())
        })
        .collect();
    let literal = Regex::new(r#""((?:[^"\\]|\\.)*)""#).unwrap();
    let mut found = Vec::new();
    for crate_dir in ["src", "../ctrlgit-core/src"] {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join(crate_dir);
        let mut files = Vec::new();
        rust_files(&src, &mut files);
        for file in &files {
            let name = file
                .strip_prefix(&src)
                .unwrap_or(file)
                .to_string_lossy()
                .replace('\\', "/");
            if test_only(&name) {
                continue;
            }
            let source = std::fs::read_to_string(file).unwrap();
            // A string continued with `\` is read whole: its words may be split across lines.
            let mut lines: Vec<(usize, String)> = Vec::new();
            let mut continued = false;
            for (line_number, line) in code_lines(&source) {
                let trimmed = line.trim_end();
                let joined = if continued {
                    let (_, last) = lines.last_mut().unwrap();
                    last.push_str(line.trim_start());
                    None
                } else {
                    Some((line_number, line.to_string()))
                };
                if let Some(line) = joined {
                    lines.push(line);
                }
                continued = trimmed.ends_with('\\') && !trimmed.ends_with("\\\\");
                if continued {
                    let (_, last) = lines.last_mut().unwrap();
                    let kept = last.trim_end().len() - 1;
                    last.truncate(kept);
                }
            }
            for (line_number, line) in &lines {
                let line = line.as_str();
                if line.contains("glossary: old name") {
                    continue;
                }
                for text in literal
                    .captures_iter(line)
                    .map(|c| c.get(1).unwrap().as_str())
                {
                    for (pattern, word, term) in &patterns {
                        if pattern.is_match(text) {
                            found.push(format!(
                                "{crate_dir}/{name}:{line_number}: \"{word}\": the glossary says {term}"
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "{} texts use a word the glossary avoids:\n{}",
        found.len(),
        found.join("\n")
    );
}
