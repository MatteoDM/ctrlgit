#[test]
fn an_editor_is_named_by_its_program() {
    assert_eq!(super::editor_display_name(""), "VS Code");
    assert_eq!(
        super::editor_display_name("/usr/local/bin/subl -n"),
        "Sublime Text"
    );
    assert_eq!(super::editor_display_name("code --wait"), "VS Code");
    assert_eq!(super::editor_display_name("cursor"), "Cursor");
    assert_eq!(super::editor_display_name("zed"), "Zed");
    assert_eq!(super::editor_display_name("idea"), "IntelliJ IDEA");
    assert_eq!(super::editor_display_name("/opt/bin/hx"), "hx");
}

/// Asked every frame, the name looks at the disk once per command: a command that is
/// the path of an existing file keeps the name it got while the command stays the same.
#[test]
fn an_editor_name_is_looked_up_once_per_command() {
    let dir = std::env::temp_dir().join(format!("ctrlgit-editor-name-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let program = dir.join("My Editor.exe");
    std::fs::write(&program, "").expect("write program");
    let command = program.to_string_lossy().to_string();
    assert_eq!(super::editor_display_name(&command), "My Editor");
    std::fs::remove_dir_all(&dir).expect("remove program");
    assert_eq!(
        super::editor_display_name(&command),
        "My Editor",
        "the disk is not looked at again for the same command"
    );
    let other = format!("{command} --wait");
    assert_ne!(
        super::editor_display_name(&other),
        "My Editor",
        "another command is looked up: no such file, so a program with arguments"
    );
}
