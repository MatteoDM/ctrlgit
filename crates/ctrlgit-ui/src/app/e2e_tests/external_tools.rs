//! The external tools: their page in Settings, *Open in Diff Tool* (`git difftool`) from the
//! files' and the commits' menus and the palette, and the external merge tool from a conflicted
//! file's menu.

use super::*;

/// A diff "tool" that writes what it was given to `calls.txt` beside it: two files' contents,
/// or two folders' files. Returns its command for Settings and that file.
#[cfg(unix)]
fn recording_diff_tool(area: &Path) -> (String, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let tools = area.join("my tools");
    fs::create_dir_all(&tools).unwrap();
    let script = tools.join("record.sh");
    let calls = tools.join("calls.txt");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\n\
             if [ -d \"$1\" ]; then\n\
               echo \"DIR $(cd \"$1\" && find . ! -type d | sort | tr '\\n' ' ')| $(cd \"$2\" && find . ! -type d | sort | tr '\\n' ' ')\" >> '{calls}'\n\
             else\n\
               echo \"FILE $(cat \"$1\")|$(cat \"$2\")\" >> '{calls}'\n\
             fi\n",
            calls = calls.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    (format!("\"{}\" $LOCAL $REMOTE", script.display()), calls)
}

#[cfg(unix)]
fn calls_in(calls: &Path) -> Vec<String> {
    fs::read_to_string(calls)
        .unwrap_or_default()
        .lines()
        .map(|line| line.trim().to_string())
        .collect()
}

/// The editor, the diff tool and the merge tool have a page of their own, with their presets
/// and what each will run; General no longer has them.
#[test]
fn e2e_settings_have_an_external_tools_page() {
    run_isolated!("e2e_settings_have_an_external_tools_page", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.key(Key::Comma, Modifiers::CTRL);
        d.settle();
        assert!(!d.has("External Merge Tool") && !d.has("External Editor"));
        d.click_label("External Tools");
        d.settle();
        for card in [
            "External Editor",
            "External Diff Tool",
            "External Merge Tool",
        ] {
            assert!(d.has(card), "{card}: {:?}", d.visible_labels());
        }
        // Git's own choice first, with what it resolves to once looked up on the thread.
        assert!(d.app.config.diff_tool_command.is_empty());
        crate::tool_probe::settle();
        d.settle();
        assert!(!d.has("Looking for it…"), "{:?}", d.visible_labels());

        let meld = d
            .texts
            .iter()
            .filter(|hit| hit.text.starts_with("Meld") && hit.clip.contains(hit.center))
            .map(|hit| hit.center)
            .next()
            .expect("the Meld preset of the diff tool");
        d.click(meld);
        assert_eq!(d.app.config.diff_tool_command, "meld $LOCAL $REMOTE");
        d.click_label("Git's diff.tool");
        assert!(d.app.config.diff_tool_command.is_empty());

        // The palette goes to the page.
        d.key(Key::Escape, Modifiers::NONE);
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::OpenExternalToolsSettings,
        );
        d.settle();
        assert_eq!(
            d.app.settings_state.active_category,
            crate::settings::SettingsCategory::ExternalTools
        );
    });
}

/// *Open in Diff Tool* compares a changed file of the working tree, the file whose diff is
/// shown (palette) and a whole commit as two folders (the commit's menu), through
/// `git difftool`; a tool that is not installed greys the entry out and runs nothing.
#[cfg(unix)]
#[test]
fn e2e_open_in_diff_tool_from_the_menus_and_the_palette() {
    run_isolated!(
        "e2e_open_in_diff_tool_from_the_menus_and_the_palette",
        |area| {
            let repo = fixture_repo(area);
            let (command, calls) = recording_diff_tool(area);
            let mut d =
                Driver::open_with(&repo, |app| app.config.diff_tool_command = command.clone());
            d.settle();

            // A whole commit, as two folders: before it and after it.
            d.context_click_label("second");
            d.settle();
            d.click_label(crate::graph::canvas::OPEN_COMMIT_IN_DIFF_TOOL);
            d.run_until("the tool to compare the commit", |_| {
                calls_in(&calls).len() == 1
            });
            assert_eq!(calls_in(&calls)[0], "DIR ./a.txt | ./a.txt ./dir/c.txt");

            // The file's menu in the working changes.
            d.context_click_label("b.txt");
            d.settle();
            d.click_label(crate::external_editor::OPEN_IN_DIFF_TOOL);
            d.run_until("the tool to compare the file", |_| {
                calls_in(&calls).len() == 2
            });
            assert_eq!(calls_in(&calls)[1], "FILE bee|bee changed");

            // The palette, on the diff shown.
            d.click_label("b.txt");
            d.run_until("the diff of the file", |app| {
                app.inspector_state.diff_content.is_some()
            });
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::OpenFileInDiffTool,
            );
            d.run_until("the tool to compare it again", |_| {
                calls_in(&calls).len() == 3
            });
            assert_eq!(calls_in(&calls)[2], "FILE bee|bee changed");

            // Nothing was written in the repository.
            assert_eq!(
                git_stdout(&repo, &["status", "--porcelain"]),
                " M dir/b.txt\n"
            );

            // A tool that is not there: the entry says why and runs nothing.
            d.app.config.diff_tool_command = "no-such-diff-tool-ctrlgit $LOCAL $REMOTE".into();
            d.settle();
            d.run_until("the tool to be looked for", |app| {
                matches!(
                    crate::external_editor::diff_tool_state(&app.repaint),
                    Some(Err(why)) if why.contains("was not found")
                )
            });
            // Back to the graph: the diff's own header names the file too.
            d.click_label("Close diff (Esc)");
            d.settle();
            d.context_click_label("b.txt");
            d.settle();
            d.click_label(crate::external_editor::OPEN_IN_DIFF_TOOL);
            d.settle();
            assert_eq!(calls_in(&calls).len(), 3, "a disabled entry runs nothing");
            // The palette says it too (`switched_off_features_and_missing_tools_say_why`).
            assert!(d.app.palette_context().diff_tool_missing);
        }
    );
}

/// A conflicted file's menu offers CtrlGit's merge editor and the external merge tool by name;
/// the external one resolves the file when it closes, without the merge editor.
#[cfg(unix)]
#[test]
fn e2e_a_conflicted_file_menu_opens_the_external_merge_tool() {
    run_isolated!(
        "e2e_a_conflicted_file_menu_opens_the_external_merge_tool",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                // A "tool" that keeps the incoming version, like picking B in a real merge tool.
                app.config.merge_tool_command =
                    r#"sh -c 'cp "$1" "$2"' tool $REMOTE $MERGED"#.into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            crate::tool_probe::settle();
            d.settle();
            // The merge editor's own button, if it opened by itself, is not the menu's.
            let before: Vec<Pos2> = d
                .widgets
                .iter()
                .filter(|w| w.label == "Open in sh")
                .map(|w| w.center)
                .collect();
            d.context_click_label("C conflict.txt");
            d.settle();
            // The menu asks for the tool's name when it opens (`tool_probe`); until the lookup
            // answers, its entry reads "Open in External Merge Tool", and on a loaded machine
            // the answer came after the frames above.
            crate::tool_probe::settle();
            d.settle();
            assert!(d.has("Open in Merge Editor"), "{:?}", d.visible_labels());
            let entry = d
                .widgets
                .iter()
                .find(|w| w.label == "Open in sh" && !before.contains(&w.center))
                .map(|w| w.center)
                .unwrap_or_else(|| panic!("the menu's entry: {:?}", d.visible_labels()));
            d.click(entry);
            d.run_until("the tool to close and the file to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
            });
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "before\nincoming\nafter\n"
            );
            assert!(is_staged(&repo, "conflict.txt"));
        }
    );
}

/// A conflicted file that is a symbolic link (here to a file outside the repository) is not
/// merged in a tool, as `git mergetool` asks for a side instead: the merge editor's *Open in
/// <tool>* is off and says why, and the conflict's menu entry says so in the status bar without
/// running the tool, which wrote through the link.
#[cfg(unix)]
#[test]
fn e2e_a_conflicted_symbolic_link_is_not_opened_in_the_merge_tool() {
    run_isolated!(
        "e2e_a_conflicted_symbolic_link_is_not_opened_in_the_merge_tool",
        |area| {
            let repo = merge_conflict_repo(area);
            let outside = area.join("outside.txt");
            fs::write(&outside, "outside\n").unwrap();
            fs::remove_file(repo.join("conflict.txt")).unwrap();
            std::os::unix::fs::symlink(&outside, repo.join("conflict.txt")).unwrap();
            let mut d = Driver::open_with(&repo, |app| {
                app.config.merge_tool_command = r#"sh -c 'echo merged > "$1"' tool $MERGED"#.into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.click_label("C conflict.txt");
            d.run_until("the merge editor", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            crate::tool_probe::settle();
            d.settle();
            assert!(
                d.has("The working-tree entry is a symbolic link; text preview is disabled."),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.enabled("Open in sh"), Some(false), "the editor's button");

            d.context_click_label("C conflict.txt");
            d.settle();
            crate::tool_probe::settle();
            d.settle();
            let entry = d
                .widgets
                .iter()
                .find(|w| w.label == "Open in sh" && !w.disabled)
                .map(|w| w.center)
                .unwrap_or_else(|| panic!("the menu's entry: {:?}", d.visible_labels()));
            d.click(entry);
            d.run_until("the refusal", |app| {
                status_text(app).contains("symbolic link in conflict")
            });
            assert_eq!(fs::read_to_string(&outside).unwrap(), "outside\n");
            assert!(
                fs::symlink_metadata(repo.join("conflict.txt"))
                    .unwrap()
                    .file_type()
                    .is_symlink(),
                "the link is left as it was"
            );
        }
    );
}

/// Review 2026-11-18, M30: a diff tool installed while CtrlGit runs is found when Settings is
/// opened again: the tools were looked up again only the first time Settings opened in a session.
#[cfg(unix)]
#[test]
fn e2e_a_tool_installed_meanwhile_is_found_when_settings_opens_again() {
    run_isolated!(
        "e2e_a_tool_installed_meanwhile_is_found_when_settings_opens_again",
        |area| {
            let bin = area.join("bin");
            fs::create_dir_all(&bin).unwrap();
            let path = format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            );
            // SAFETY: the child test process, before the app and its threads start.
            unsafe { std::env::set_var("PATH", &path) };
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let open_tools_page = |d: &mut Driver| {
                if d.app.active_tab != AppTab::Settings {
                    d.key(Key::Comma, Modifiers::CTRL);
                }
                let tab = d
                    .widgets
                    .iter()
                    .find(|w| w.role == Role::Tab && w.label == "External Tools")
                    .map(|w| w.center)
                    .expect("the External Tools page");
                d.click(tab);
                d.settle_until_still();
            };
            open_tools_page(&mut d);
            let field = d
                .widgets
                .iter()
                .find(|w| w.label == "Diff tool command" && w.role == Role::TextInput)
                .map(|w| w.center)
                .expect("the diff tool's field");
            d.click(field);
            d.type_text("ctrlgit-test-diff $LOCAL $REMOTE");
            d.settle();
            crate::tool_probe::settle();
            d.settle();
            assert!(
                d.has("This program was not found in PATH"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_ne!(d.app.active_tab, AppTab::Settings);

            {
                use std::os::unix::fs::PermissionsExt;
                let tool = bin.join("ctrlgit-test-diff");
                fs::write(&tool, "#!/bin/sh\nexit 0\n").unwrap();
                fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
            }
            open_tools_page(&mut d);
            crate::tool_probe::settle();
            d.settle_until_still();
            assert!(
                !d.has("This program was not found in PATH"),
                "Settings opened again still says not found: {:?}",
                d.visible_labels()
            );
        }
    );
}
