//! Text the user writes is never lost without their deciding it (root R4 of the plan by root
//! causes, `docs/reviews/PIANO_PER_RADICI.md`, phase 7). Two rules, read in the sources:
//!
//! - **every text field says what becomes of its text** when the field goes (a tab closed, CtrlGit
//!   closed, a dialog answered): [`FIELDS`] lists each of them, and a new one fails here until it is
//!   listed. What it says is not checked: the test of each case does that
//!   (`src/app/e2e_tests/written_messages.rs` for the messages);
//! - **one file empties or replaces a commit message**, `src/inspector/message_box.rs`, which puts
//!   what the user wrote among the previous messages first. The lines elsewhere that hand the
//!   fields to the text editor are counted in [`WRITES_ELSEWHERE`].
//!
//! Test code (`#[cfg(test)]` items, `*tests.rs`, `e2e_tests/`) is not read.

mod source_scan;

use regex::Regex;
use source_scan::{code_lines, rust_files, test_only};
use std::collections::BTreeMap;
use std::path::Path;

/// What becomes of the text of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// Put among the repository's previous messages (`inspector/message_box.rs`).
    Kept,
    /// Leaving the repository or CtrlGit asks first (`CtrlGitApp::unsaved_work`).
    Asked,
    /// Saved as a setting, as it is typed or with its *Apply* button: the settings are a form the
    /// user sees through.
    Setting,
    /// Finds something: nothing of it is work.
    Search,
    /// A name, a path, an address, a revision, a secret: one short line of a form, written again in
    /// a moment. It goes with its dialog, which the user closes.
    Short,
    /// Sentences written in a dialog. It closes only when the user answers or cancels it, but when
    /// git refuses what it asked its text is gone: phase 15 of the plan brings the dialog back.
    Dialog,
    /// Read only: the text is not the user's.
    Shown,
    /// A helper that draws the field for its callers.
    Helper,
}
use Fate::*;

/// `(file, what the field edits, how many, what becomes of it)`.
const FIELDS: &[(&str, &str, usize, Fate)] = &[
    // The messages.
    (
        "inspector/mod.rs",
        "&mut state.commit_message, &mut state.commit_description",
        1,
        Kept,
    ),
    (
        "inspector/operation_panel.rs",
        "&mut state.operation_summary, &mut state.operation_description",
        1,
        Kept,
    ),
    ("inspector/panel_kit.rs", "summary", 1, Helper),
    ("inspector/panel_kit.rs", "description", 1, Helper),
    // Files and plans.
    ("inspector/code_editor.rs", "&mut editor.text", 1, Asked),
    ("inspector/conflict_merge/render.rs", "text", 1, Asked),
    (
        "rebase_editor.rs",
        "&mut state.rows[index].message",
        1,
        Asked,
    ),
    ("rebase_editor.rs", "&mut state.rows[index].exec", 1, Asked),
    // Sentences in dialogs: a tag's message, a reword, a stash's, a squash's; a pull request.
    ("app/prompt_modal.rs", "message", 4, Dialog),
    (
        "modals/create_pull_request.rs",
        "&mut self.title",
        1,
        Dialog,
    ),
    ("modals/create_pull_request.rs", "&mut self.body", 1, Dialog),
    // Short lines of forms.
    ("app/prompt_modal.rs", "name", 3, Short),
    ("app/prompt_modal.rs", "new", 2, Short),
    ("app/prompt_modal.rs", "url", 3, Short),
    ("app/prompt_modal.rs", "push_url", 1, Short),
    ("app/prompt_modal.rs", "reason", 1, Short),
    ("app/prompt_modal.rs", "target", 1, Short),
    ("app/prompt_modal.rs", "branch", 2, Short),
    ("app/prompt_modal.rs", "branch_name", 1, Short),
    ("app/prompt_modal.rs", "path", 1, Short),
    ("app/prompt_modal.rs", "output_path", 2, Short),
    ("app/prompt_modal.rs", "patch_path", 1, Short),
    ("app/prompt_modal.rs", "tree_ish", 1, Short),
    ("app/prompt_modal.rs", "prefix", 1, Short),
    ("app/ref_picker.rs", "selected", 1, Short),
    ("app/submodules.rs", "text", 1, Helper),
    ("askpass_dialog.rs", "&mut self.input", 1, Short),
    (
        "inspector/conflict_merge/ai.rs",
        "&mut state.ai.hint",
        1,
        Short,
    ),
    ("modals/add_worktree.rs", "&mut form.reference", 1, Short),
    ("modals/add_worktree.rs", "&mut form.new_branch", 1, Short),
    ("modals/add_worktree.rs", "&mut form.path", 1, Short),
    ("modals/clone_repo.rs", "&mut self.url_input", 1, Short),
    (
        "modals/clone_repo.rs",
        "&mut self.parent_dir_input",
        1,
        Short,
    ),
    (
        "modals/clone_repo.rs",
        "&mut self.folder_name_input",
        1,
        Short,
    ),
    ("modals/init_repo.rs", "parent", 1, Short),
    ("modals/init_repo.rs", "&mut self.name", 1, Short),
    ("modals/init_repo.rs", "&mut self.description", 1, Short),
    ("modals/init_repo.rs", "&mut self.branch", 1, Short),
    ("modals/init_repo.rs", "&mut self.license_holder", 1, Short),
    ("modals/init_repo.rs", "&mut self.commit_message", 1, Short),
    ("modals/init_repo.rs", "&mut self.remote_url", 1, Short),
    ("modals/init_repo.rs", "&mut self.remote_name", 1, Short),
    ("modals/range_diff.rs", "value", 1, Short),
    // Searches and filters.
    ("app/graph_search.rs", "&mut self.search_query", 1, Search),
    ("app/prompt_modal.rs", "filter", 2, Search),
    ("inspector/code_view.rs", "&mut state.find.query", 1, Search),
    ("inspector/mod.rs", "&mut state.coauthor_query", 1, Search),
    ("modals/code_search.rs", "&mut self.query", 1, Search),
    ("modals/command_palette.rs", "&mut self.query", 1, Search),
    (
        "modals/create_pull_request.rs",
        "&mut self.base_filter",
        1,
        Search,
    ),
    ("modals/hosting_browser.rs", "&mut self.search", 1, Search),
    (
        "modals/init_repo.rs",
        "&mut self.gitignore_search",
        1,
        Search,
    ),
    ("modals/sparse_checkout.rs", "&mut self.filter", 1, Search),
    ("settings/ai.rs", "&mut state.ai_models_filter", 1, Search),
    ("sidebar/mod.rs", "text", 1, Search),
    ("toolbar.rs", "text", 1, Search),
    // Settings.
    ("settings/ai.rs", "&mut key_input", 1, Setting),
    (
        "settings/ai.rs",
        "&mut config.ai.conflict_instructions",
        1,
        Setting,
    ),
    ("settings/ai.rs", "&mut own", 1, Setting),
    ("settings/ai.rs", "value", 1, Setting),
    (
        "settings/general.rs",
        "&mut state.clone_folder_input",
        1,
        Setting,
    ),
    (
        "settings/general.rs",
        "&mut state.git_executable_input",
        1,
        Setting,
    ),
    (
        "settings/git.rs",
        "&mut state.signing_key_input",
        1,
        Setting,
    ),
    (
        "settings/git.rs",
        "&mut state.commit_template_input",
        1,
        Setting,
    ),
    ("settings/git.rs", "&mut state.git_name_input", 1, Setting),
    ("settings/git.rs", "&mut state.git_email_input", 1, Setting),
    ("settings/integrations.rs", "&mut account.token", 1, Setting),
    (
        "settings/integrations.rs",
        "&mut state.custom_host_input",
        1,
        Setting,
    ),
    (
        "settings/integrations.rs",
        "&mut state.custom_token_input",
        1,
        Setting,
    ),
    ("settings/integrations.rs", "&mut rule.prefix", 1, Setting),
    ("settings/integrations.rs", "&mut rule.url", 1, Setting),
    (
        "settings/lfs.rs",
        "&mut state.lfs_pattern_input",
        1,
        Setting,
    ),
    ("settings/ssh.rs", "input", 1, Setting),
    ("settings/ssh.rs", "text", 1, Setting),
    ("settings/ssh.rs", "&mut ssh.remove_input", 1, Setting),
    ("settings/widgets.rs", "value", 1, Helper),
    ("settings/widgets.rs", "&mut text", 1, Helper),
    ("theme_picker.rs", "&mut custom_name", 1, Setting),
    ("theme_picker.rs", "&mut text", 1, Setting),
    // What git said, in the console.
    ("console.rs", "&mut entry.stderr.as_str()", 1, Shown),
    ("console.rs", "&mut entry.stdout.as_str()", 1, Shown),
];

/// The one file that empties or replaces a commit message.
const MODULE: &str = "inspector/message_box.rs";

/// `(file, piece of the line, lines, why)`: the writes of those fields anywhere else.
const WRITES_ELSEWHERE: &[(&str, &str, usize, &str)] = &[
    (
        "inspector/mod.rs",
        "&mut state.commit_",
        2,
        "the commit box: the user types in them",
    ),
    (
        "inspector/operation_panel.rs",
        "&mut state.operation_",
        2,
        "the panel of a stopped operation: the user types in them",
    ),
    (
        "app.rs",
        "InspectorState { message_history,",
        1,
        "the window as it starts",
    ),
    (
        "app/message_history.rs",
        ".take_commit_box()",
        2,
        "`leave_messages_of`: a tab closes, and what was in the box shown or kept goes to the history",
    ),
    (
        "app/message_history.rs",
        "inspector.take_operation_message()",
        1,
        "`leave_messages_of`: the same for the panel, kept two lines before",
    ),
    (
        "app/repo_tabs.rs",
        ".take_operation_message()",
        1,
        "another tab is shown: it goes to `operation_messages`",
    ),
    (
        "app/repo_tabs.rs",
        ".show_operation_message_kept(kept)",
        1,
        "and comes back from there",
    ),
    (
        "app/repo_view.rs",
        "inspector.take_commit_box()",
        1,
        "another tab is shown: the box goes to its `RepoView`",
    ),
    (
        "app/repo_view.rs",
        "inspector.show_commit_box(view.message)",
        1,
        "and comes back from there",
    ),
    (
        "modals/init_repo.rs",
        "self.commit_message",
        1,
        "another field: the first commit's message of *Create New Repository*",
    ),
];

/// The code of `source`, comments and test items left out, as one text.
fn code_of(source: &str) -> String {
    code_lines(source)
        .into_iter()
        .map(|(_, line)| line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// What is between the parenthesis open at `from` and the one that closes it.
fn arguments(code: &str, from: usize) -> &str {
    let mut depth = 1;
    for (at, byte) in code.bytes().enumerate().skip(from) {
        match byte {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &code[from..at];
        }
    }
    &code[from..]
}

/// What each text field drawn in `code` edits.
fn fields_in(code: &str) -> Vec<String> {
    let drawn = Regex::new(
        r"(?:TextEdit::(?:singleline|multiline)|\.text_edit_(?:singleline|multiline)|\b(message_editor))\(",
    )
    .expect("the pattern");
    let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    drawn
        .captures_iter(code)
        .filter(|found| {
            let start = found.get(0).expect("the match").start();
            !code[..start].ends_with("fn ")
        })
        .map(|found| {
            let whole = found.get(0).expect("the match");
            let arguments = arguments(code, whole.end());
            if found.get(1).is_some() {
                // The two texts are its third and fourth arguments.
                let parts: Vec<String> = arguments.split(',').map(one_line).collect();
                return parts[2..4].join(", ");
            }
            one_line(arguments).trim_end_matches(',').to_string()
        })
        .collect()
}

/// Every source of the crate that is not only the tests', by its name under `src/`.
fn sources() -> Vec<(String, String)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    files
        .into_iter()
        .filter_map(|path| {
            let name = path
                .strip_prefix(&src)
                .expect("a file of the crate")
                .to_string_lossy()
                .replace('\\', "/");
            let source = std::fs::read_to_string(&path).expect("a source file");
            (!test_only(&name)).then(|| (name, code_of(&source)))
        })
        .collect()
}

#[test]
fn every_text_field_says_what_becomes_of_its_text() {
    let mut drawn: BTreeMap<(String, String), usize> = BTreeMap::new();
    for (name, code) in sources() {
        for field in fields_in(&code) {
            *drawn.entry((name.clone(), field)).or_default() += 1;
        }
    }
    let listed: BTreeMap<(String, String), usize> = FIELDS
        .iter()
        .map(|(file, field, count, _)| ((file.to_string(), field.to_string()), *count))
        .collect();
    assert_eq!(listed.len(), FIELDS.len(), "a field is listed twice");
    let mut problems = Vec::new();
    for ((file, field), count) in &drawn {
        let known = listed
            .get(&(file.clone(), field.clone()))
            .copied()
            .unwrap_or(0);
        if known != *count {
            problems.push(format!(
                "{file}: {count} text field(s) edit `{field}`, {known} listed: say in FIELDS what \
                 becomes of the text when the field goes. Text the user would have to think of again \
                 is kept or asked about"
            ));
        }
    }
    for (file, field) in listed.keys() {
        if !drawn.contains_key(&(file.clone(), field.clone())) {
            problems.push(format!("{file}: no text field edits `{field}` any more"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The texts the user wrote and nobody keeps yet are only those of the dialogs phase 15 is about.
#[test]
fn only_the_dialogs_of_phase_15_still_lose_a_text() {
    let lost: usize = FIELDS
        .iter()
        .filter(|(.., fate)| *fate == Dialog)
        .map(|(_, _, count, _)| count)
        .sum();
    assert_eq!(
        lost, 6,
        "a new text written in sentences is kept or asked about"
    );
}

/// The writes of the fields that hold a commit message in `code`, whatever its line breaks: each a
/// piece of the code from the write on.
fn writes(code: &str) -> Vec<String> {
    let fields = r"(?:commit_message|commit_description|operation_summary|operation_description|operation_prepared|operation_submitted|operation_message_key|history_draft|amend_prefill|template_prefill|ai_prefill)";
    let patterns = [
        // An assignment, of one or in a tuple.
        format!(r"\.{fields}\s*(?:\+?=[^=>]|,[^=;{{}}]*\)\s*=[^=]|\)\s*=[^=>])"),
        // A method that changes it.
        format!(
            r"\.{fields}\s*\.\s*(?:clear|push|push_str|pop|insert|insert_str|take|replace|replace_range|remove|truncate|retain|extend|drain|split_off|clone_from|get_or_insert\w*|as_mut|as_mut_string)\b"
        ),
        // Handed over to be changed, or bound by taking the state apart.
        format!(r"&mut [\w.]*\.{fields}\b"),
        r"InspectorState\s*\{[^}]*\.\.".to_string(),
        // The whole state at once.
        r"\binspector_state\s*=[^=]|(?:replace|take|swap)\(\s*&mut [\w.]*\binspector(?:_state)?\b\s*[,)]".to_string(),
        // What empties them without keeping what they held, for who moves it elsewhere.
        r"\.\s*(?:take_commit_box|show_commit_box|take_operation_message|show_operation_message_kept)\s*\(".to_string(),
    ];
    let code = code.split_whitespace().collect::<Vec<_>>().join(" ");
    // rustfmt breaks a chain before its dots.
    let code = code.replace(" .", ".");
    let mut found: Vec<(usize, String)> = Vec::new();
    for pattern in &patterns {
        for hit in Regex::new(pattern).expect("the pattern").find_iter(&code) {
            let from = code[..hit.start()]
                .rfind([' ', '(', ';'])
                .map_or(0, |at| at + 1);
            let piece: String = code[from..].chars().take(90).collect();
            if !found.iter().any(|(at, _)| *at == from) {
                found.push((from, piece));
            }
        }
    }
    found.sort();
    found.into_iter().map(|(_, piece)| piece).collect()
}

/// Whether `write`, which goes on past the write, starts with the one `piece` names.
fn write_is(write: &str, piece: &str) -> bool {
    write
        .find(piece)
        .is_some_and(|at| !write[..at].contains([' ', ';']) || write.starts_with("&mut "))
}

#[test]
fn one_file_empties_or_replaces_a_commit_message() {
    let mut allowed: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let mut problems = Vec::new();
    for (name, code) in sources() {
        if name == MODULE {
            continue;
        }
        for write in writes(&code) {
            match WRITES_ELSEWHERE
                .iter()
                .find(|(file, piece, ..)| *file == name && write_is(&write, piece))
            {
                Some((file, piece, ..)) => *allowed.entry((file, piece)).or_default() += 1,
                None => problems.push(format!("{name}: `{write}`")),
            }
        }
    }
    for (file, piece, count, why) in WRITES_ELSEWHERE {
        let found = allowed.get(&(*file, *piece)).copied().unwrap_or(0);
        if found != *count {
            problems.push(format!(
                "{file}: `{piece}` {found} times, {count} listed ({why})"
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "a commit message is written outside {MODULE}, which keeps what the user wrote:\n{}",
        problems.join("\n")
    );
}

#[test]
fn the_scans_see_what_they_look_for() {
    assert_eq!(
        fields_in(
            "ui.add(\n    egui::TextEdit::multiline(&mut self.notes)\n        .desired_rows(3),\n);"
        ),
        ["&mut self.notes"]
    );
    assert_eq!(
        fields_in("ui.text_edit_singleline(&mut name);"),
        ["&mut name"]
    );
    assert_eq!(
        fields_in("message_editor(ui, \"id\", &mut a.one, &mut a.two, hint(), false);"),
        ["&mut a.one, &mut a.two"]
    );
    assert!(fields_in("pub fn message_editor(ui: &mut Ui) {").is_empty());
    for line in [
        "state.commit_message.clear();",
        "self.inspector_state.commit_message = summary.clone();",
        "(state.operation_summary, state.operation_description) = split_message(&text);",
        "let text = std::mem::take(&mut inspector.commit_description);",
        "state.amend_prefill.take()",
        "state.operation_message_key = None;",
        "self.inspector_state\n    .commit_message\n    .clear();",
        "state.commit_description =\n    text;",
        "state.commit_message.clone_from(&other);",
        "self.inspector_state = InspectorState::new();",
        "inspector.take_commit_box();",
    ] {
        assert_eq!(writes(line).len(), 1, "{line}");
    }
    for line in [
        "if state.commit_message == summary {",
        "&state.commit_message,",
        "let message = state.operation_summary.trim();",
        "commit_message: String::new(),",
    ] {
        assert!(writes(line).is_empty(), "{line}");
    }
}
