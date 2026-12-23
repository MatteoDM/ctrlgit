//! What depends on Windows or macOS, checked on every platform (docs/reviews/CODE_REVIEW_2026-11.md,
//! phase 7).
use super::*;

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit-platform-{name}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

/// Writes `script` to `path` as an executable that a test then starts directly.
///
/// A `cat` started by a separate `sh` writes it, never this process: the tests run on several
/// threads, and a process one of them starts holds a copy of every descriptor open at that moment
/// until its own exec. Linux refuses to start a file open for writing ("Text file busy"), so a
/// script this process wrote could fail to start while another test was starting git. Only that
/// `cat` ever opens the file for writing, and it has exited when this returns. A copy of the
/// integration tests' helper (`tests/common`): they cannot share code without a feature.
#[cfg(unix)]
fn write_executable(path: &std::path::Path, script: impl AsRef<[u8]>) {
    use std::io::Write;
    let mut shell = std::process::Command::new("sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start sh to write the script");
    // Dropped at the end of the statement: `cat` gets its end of file. A shell that could not
    // create the file stops reading, so its exit status is checked before the write's error.
    let sent = shell
        .stdin
        .take()
        .expect("the shell's standard input")
        .write_all(script.as_ref());
    let status = shell.wait().expect("wait for sh");
    assert!(status.success(), "write {}: {status}", path.display());
    sent.expect("send the script");
}

/// Git for Windows keeps `git-lfs.exe` in `mingw64\bin` (`ucrt64\bin` from 2.56, where it
/// moved its programs), off `PATH`; `PATH` alone took Git LFS for missing (7.1).
#[test]
fn git_lfs_is_found_where_git_for_windows_keeps_it() {
    let exe = |name: &str| format!("{name}{}", std::env::consts::EXE_SUFFIX);
    for tools in ["mingw64", "ucrt64"] {
        let installation = scratch(&format!("lfs-{tools}"));
        let tools_bin = format!("{tools}/bin");
        let git_dirs = ["cmd", "bin", tools_bin.as_str()];
        for dir in git_dirs {
            std::fs::create_dir_all(installation.join(dir)).expect("folder");
            std::fs::write(installation.join(dir).join(exe("git")), "").expect("git");
        }
        assert_eq!(
            lfs_next_to_git(&installation.join("cmd").join(exe("git"))),
            None
        );

        let lfs = installation.join(&tools_bin).join(exe("git-lfs"));
        std::fs::write(&lfs, "").expect("git-lfs");
        for git in git_dirs {
            assert_eq!(
                lfs_next_to_git(&installation.join(git).join(exe("git"))),
                Some(lfs.clone()),
                "git in {git}"
            );
        }
        std::fs::remove_dir_all(&installation).expect("remove scratch folder");
    }

    // Elsewhere, next to git.
    let dir = scratch("lfs-next");
    std::fs::write(dir.join(exe("git-lfs")), "").expect("git-lfs");
    assert_eq!(
        lfs_next_to_git(&dir.join(exe("git"))),
        Some(dir.join(exe("git-lfs")))
    );
    std::fs::remove_dir_all(&dir).expect("remove scratch folder");
}

/// An editor command was split at every space: a path with spaces and an argument, the
/// common case on Windows (`Program Files`) and macOS (`… .app/…`), did not start (7.3).
#[test]
fn an_editor_command_is_split_as_a_shell_would() {
    let split = |command: &str| editor_program_and_args(command);
    let words = |words: &[&str]| -> Vec<String> { words.iter().map(|w| w.to_string()).collect() };
    assert_eq!(split(""), ("code".to_string(), words(&[])));
    assert_eq!(
        split("code --wait"),
        ("code".to_string(), words(&["--wait"]))
    );
    assert_eq!(
        split(r#""C:\Program Files\Sublime Text\subl.exe" -n"#),
        (
            r"C:\Program Files\Sublime Text\subl.exe".to_string(),
            words(&["-n"])
        )
    );
    assert_eq!(
        split("'/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code' --wait"),
        (
            "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code".to_string(),
            words(&["--wait"])
        )
    );
    assert_eq!(
        split(r"C:\tools\edit.exe -n"),
        (r"C:\tools\edit.exe".to_string(), words(&["-n"])),
        "a Windows path keeps its backslashes"
    );

    // A path with spaces and no quotes, that is a file: the whole text.
    let dir = scratch("editor");
    std::fs::create_dir_all(dir.join("My Editor")).expect("folder");
    let program = dir.join("My Editor").join("edit");
    std::fs::write(&program, "").expect("program");
    let whole = program.to_string_lossy().to_string();
    assert_eq!(split(&whole), (whole.clone(), words(&[])));
    let quoted = format!("\"{whole}\" -n");
    assert_eq!(split(&quoted), (whole.clone(), words(&["-n"])));
    assert_eq!(editor_display_name(&quoted), "edit");
    assert_eq!(get_editor_detected_path(&quoted), Some(whole));
    std::fs::remove_dir_all(&dir).expect("remove scratch folder");
}

/// An editor for a test: it writes `print` (a `printf` and its arguments) to `marker`, under
/// another name first and then renamed. The shell makes a file it redirects to before it writes in
/// it: a test that waited for `marker` to be there could read it still empty.
#[cfg(unix)]
fn editor_that_says(print: &str, marker: &std::path::Path) -> String {
    let marker = marker.display();
    format!("#!/bin/sh\n{print} > '{marker}.part' && mv '{marker}.part' '{marker}'\n")
}

/// What the editor of [`editor_that_says`] wrote, once it did.
#[cfg(unix)]
fn said_by_the_editor(marker: &std::path::Path) -> String {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !marker.is_file() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::fs::read_to_string(marker).expect("the editor ran")
}

/// The editor with spaces in its path and an argument starts, and gets the argument.
#[cfg(unix)]
#[test]
fn an_editor_with_spaces_in_its_path_and_arguments_starts() {
    let dir = scratch("editor-run");
    std::fs::create_dir_all(dir.join("My Editor")).expect("folder");
    let program = dir.join("My Editor").join("edit");
    let marker = dir.join("ran");
    write_executable(&program, editor_that_says("printf '%s ' \"$@\"", &marker));
    let command = format!("'{}' --flag", program.display());
    open_in_editor(dir.to_str().expect("UTF-8"), &command).expect("the editor starts");
    let given = said_by_the_editor(&marker);
    assert!(given.starts_with("--flag "), "{given}");
    std::fs::remove_dir_all(&dir).expect("remove scratch folder");
}

/// A repository written as Windows writes it has no `/`: the folder was named after what
/// follows the drive's `:`, or the whole path (7.7).
#[test]
fn a_clone_from_a_windows_path_is_named_after_its_last_folder() {
    for (url, name) in [
        (r"C:\work\proj.git", "proj"),
        (r"C:\work\proj\", "proj"),
        (r"\\server\share\repo.git", "repo"),
        ("C:/work/proj", "proj"),
        ("file:///C:/work/proj.git", "proj"),
        ("git@host:group/example.git", "example"),
        ("git@host:example.git", "example"),
    ] {
        assert_eq!(extract_repo_name_from_url(url), name, "{url}");
    }
}

/// git takes `nul`, `aux.txt` or `fix|bug` as branch names; Windows cannot make those
/// folders (7.8).
#[test]
fn a_worktree_folder_has_a_name_windows_can_make() {
    for (branch, folder) in [
        ("feature/login", "feature-login"),
        ("fix|bug", "fix-bug"),
        ("a<b>", "a-b-"),
        ("q\"x", "q-x"),
        ("nul", "nul-"),
        ("aux.txt", "aux-.txt"),
        ("COM1", "COM1-"),
        ("lpt9.old", "lpt9-.old"),
        ("com0", "com0"),
        ("console", "console"),
        ("nullable", "nullable"),
        ("refs/heads/release/1.0", "release-1.0"),
    ] {
        assert_eq!(worktree_folder_name(branch), folder, "{branch}");
    }
    assert_eq!(
        default_worktree_path(Path::new("/w/app"), "", "nul"),
        Path::new("/w/app.worktrees").join("nul-")
    );
}

/// *Stash staged* passes `--staged`, which git knows from 2.35: an older git's refusal says
/// which version is needed (7.10).
#[test]
fn an_option_an_old_git_does_not_know_says_the_version_needed() {
    let refusal = AppError::GitError(
        "error: unknown option `staged'\nusage: git stash [push] [-p | --patch]".to_string(),
    );
    let here = std::env::temp_dir();
    let here = here.to_str().expect("UTF-8");
    let said = needs_newer_git(
        here,
        refusal,
        "staged",
        "2.35",
        "Stashing only the staged changes",
    )
    .to_string();
    assert!(
        said.contains("Stashing only the staged changes needs Git 2.35 or newer"),
        "{said}"
    );
    assert!(!said.contains("usage:"), "{said}");
    assert!(
        said.contains("this is git version"),
        "the git in use is named: {said}"
    );

    let other = AppError::GitError("error: unknown option `keep'".to_string());
    assert_eq!(
        needs_newer_git(here, other, "staged", "2.35", "x").to_string(),
        "Git error: error: unknown option `keep'",
        "any other error stays as git said it"
    );
}

/// `code.cmd` runs through `cmd.exe`, whose console is hidden for the editor and, now, the
/// merge tool too (7.4).
#[test]
fn shims_that_run_through_cmd_are_told_apart() {
    use crate::git::exec::runs_through_cmd;
    for program in [
        r"C:\Users\me\AppData\Local\Programs\Microsoft VS Code\bin\code.cmd",
        "code.CMD",
        "tool.bat",
    ] {
        assert!(runs_through_cmd(Path::new(program)), "{program}");
    }
    for program in ["code", "Code.exe", "/usr/bin/meld", "cmd"] {
        assert!(!runs_through_cmd(Path::new(program)), "{program}");
    }
}

/// Review 2026-11-18, A12: a file of a repository goes to the editor from its folder, as the
/// last argument; started in the file itself the editor never ran ("Not a directory").
#[cfg(unix)]
#[test]
fn an_editor_opens_a_file_from_its_folder() {
    let dir = scratch("editor-file");
    std::fs::create_dir_all(dir.join("tools")).expect("folder");
    std::fs::create_dir_all(dir.join("repo").join("dir")).expect("folder");
    let file = dir.join("repo").join("dir").join("b.txt");
    std::fs::write(&file, "bee\n").expect("file");
    let program = dir.join("tools").join("edit");
    let marker = dir.join("ran");
    write_executable(
        &program,
        editor_that_says("printf '%s|%s' \"$PWD\" \"$*\"", &marker),
    );
    open_in_editor(
        file.to_str().expect("UTF-8"),
        program.to_str().expect("UTF-8"),
    )
    .expect("the editor starts");
    let given = said_by_the_editor(&marker);
    let (cwd, args) = given.split_once('|').expect("cwd and arguments");
    assert!(cwd.ends_with("dir"), "started in {cwd}");
    assert!(args.ends_with("b.txt"), "{args}");
    assert!(
        !args.contains("-n"),
        "a file opens in the editor's window: {args}"
    );
    std::fs::remove_dir_all(&dir).expect("remove scratch folder");
}
