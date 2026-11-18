//! External tools: git itself, the terminal and the editor.

/// The oldest git everything of CtrlGit works with: *Stash staged* needs 2.35 (README). An
/// older one runs, and what it lacks fails with a sentence naming the version needed.
pub const RECOMMENDED_GIT: (u32, u32) = (2, 35);

/// The git CtrlGit runs, as found when the window opens or its executable is changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitInstallation {
    /// Found and recent enough: `git --version`'s answer.
    Ready { version: String },
    /// Found but older than [`RECOMMENDED_GIT`].
    Old { version: String },
    /// Not found, or found but it does not run: why.
    Missing { reason: String },
}

/// The version `git --version` prints: "git version 2.47.1.windows.1" is (2, 47, 1).
pub fn parse_git_version(output: &str) -> Option<(u32, u32, u32)> {
    let version = output.trim().strip_prefix("git version ")?;
    let mut numbers = version
        .split(|c: char| !c.is_ascii_digit())
        .map(|part| part.parse::<u32>().ok());
    let major = numbers.next()??;
    let minor = numbers.next()??;
    let patch = numbers.next().flatten().unwrap_or(0);
    Some((major, minor, patch))
}

/// Looks for the git of Settings (or the one on PATH) and asks its version: one process, run
/// on a thread by the caller.
pub fn check_git_installation() -> GitInstallation {
    let git = match crate::git::exec::find_git() {
        Ok(git) => git,
        Err(error) => {
            return GitInstallation::Missing {
                reason: error.to_string(),
            };
        }
    };
    let mut command = std::process::Command::new(&git);
    command
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .current_dir(std::env::temp_dir());
    crate::git::exec::english_messages(&mut command);
    crate::git::exec::hide_console_window(&mut command);
    match command.output() {
        Ok(output) if output.status.success() => {
            let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
            super::remember_git_version(git.clone(), parse_git_version(&version));
            match parse_git_version(&version) {
                Some((major, minor, _)) if (major, minor) < RECOMMENDED_GIT => {
                    GitInstallation::Old { version }
                }
                _ => GitInstallation::Ready { version },
            }
        }
        Ok(output) => GitInstallation::Missing {
            reason: format!(
                "{} --version failed: {}",
                git.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        },
        Err(error) => GitInstallation::Missing {
            reason: format!("{} could not start: {error}", git.display()),
        },
    }
}

pub fn open_terminal(path: &str) -> Result<(), String> {
    let clean_path = if path.trim().is_empty() || !std::path::Path::new(path).exists() {
        "."
    } else {
        path
    };

    #[cfg(target_os = "windows")]
    {
        if std::process::Command::new("wt.exe")
            .arg("-d")
            .arg(clean_path)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
        // Hidden: `start` gives the new `cmd.exe` a console of its own, and this one would first
        // flash a window of its own (tried on Windows 11: one window less, the real one opens).
        let mut start = std::process::Command::new("cmd.exe");
        crate::git::exec::hide_console_window(&mut start);
        start
            .args(["/c", "start", "cmd.exe"])
            .current_dir(clean_path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-a", "Terminal", clean_path])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[cfg(target_os = "linux")]
    {
        #[cfg(unix)]
        use std::os::unix::process::CommandExt;
        use std::process::Stdio;

        let spawn_detached = |mut cmd: std::process::Command| -> bool {
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(unix)]
            cmd.process_group(0);
            cmd.spawn().is_ok()
        };

        if let Ok(term) = std::env::var("TERMINAL")
            && !term.trim().is_empty()
        {
            let mut cmd = std::process::Command::new(&term);
            cmd.current_dir(clean_path);
            if spawn_detached(cmd) {
                return Ok(());
            }
        }

        if which::which("xdg-terminal-exec").is_ok() {
            let mut cmd = std::process::Command::new("xdg-terminal-exec");
            cmd.current_dir(clean_path);
            cmd.arg(format!("--dir={}", clean_path));
            if spawn_detached(cmd) {
                return Ok(());
            }
        }

        let candidates = [
            "foot",
            "x-terminal-emulator",
            "gnome-terminal",
            "ptyxis",
            "alacritty",
            "kitty",
            "konsole",
            "wezterm",
            "xfce4-terminal",
            "xterm",
        ];

        for &cand in &candidates {
            if which::which(cand).is_ok() {
                let mut cmd = std::process::Command::new(cand);
                cmd.current_dir(clean_path);
                match cand {
                    "foot" => {
                        cmd.arg(format!("--working-directory={}", clean_path));
                    }
                    "gnome-terminal" | "xfce4-terminal" | "ptyxis" => {
                        cmd.arg(format!("--working-directory={}", clean_path));
                    }
                    "alacritty" => {
                        cmd.arg("--working-directory").arg(clean_path);
                    }
                    "kitty" => {
                        cmd.arg("--directory").arg(clean_path);
                    }
                    "konsole" => {
                        cmd.arg("--workdir").arg(clean_path);
                    }
                    _ => {}
                }
                if spawn_detached(cmd) {
                    return Ok(());
                }
            }
        }

        if open::that(clean_path).is_ok() {
            return Ok(());
        }

        Err("No terminal emulator found. Set $TERMINAL or install foot/xterm.".to_string())
    }
}

/// How old a cached answer of [`is_editor_available`] may get before it is checked again.
const EDITOR_RECHECK: std::time::Duration = std::time::Duration::from_secs(30);

/// Whether the editor command resolves to a program. The toolbar, the menus and the status bar ask
/// on every frame, and the PATH lookup behind the answer probes every PATH directory: tens of
/// milliseconds on Windows, where an antivirus inspects each probe. So a command is never looked
/// up on the caller's thread: the first ask starts its lookup on a background thread and answers
/// "available" until it is done (the menus offer the entry; a click on one that isn't there says
/// so), and later asks get the remembered answer; once it is older than [`EDITOR_RECHECK`] it is
/// looked up again on a background thread (an editor installed or removed meanwhile shows up a
/// moment later). Typing a command in Settings asked one new command per key, each looked up on
/// the frame (review 2026-11-18, M34).
pub fn is_editor_available(command: &str) -> bool {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Instant;

    struct Known {
        available: bool,
        /// When it was last looked up; `None` before its first lookup is done.
        checked: Option<Instant>,
        rechecking: bool,
    }
    /// Commands remembered: each key typed in Settings is one.
    const KEPT: usize = 64;
    static KNOWN: OnceLock<Arc<Mutex<HashMap<String, Known>>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);

    // Never the PATH lookup on the caller's thread: a poisoned map is still a map.
    let mut map = known
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !map.contains_key(command) && map.len() >= KEPT {
        map.retain(|_, entry| entry.rechecking);
    }
    let entry = map.entry(command.to_string()).or_insert(Known {
        available: true,
        checked: None,
        rechecking: false,
    });
    let due = entry
        .checked
        .is_none_or(|checked| checked.elapsed() >= EDITOR_RECHECK);
    if !entry.rechecking && due {
        entry.rechecking = true;
        let (known, command) = (Arc::clone(known), command.to_string());
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-editor-lookup".into())
            .spawn(move || {
                let available = get_editor_detected_path(&command).is_some();
                known
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert(
                        command,
                        Known {
                            available,
                            checked: Some(Instant::now()),
                            rechecking: false,
                        },
                    );
            });
        if spawned.is_err() {
            entry.rechecking = false;
            entry.checked = Some(Instant::now());
        }
    }
    entry.available
}

/// The program and the arguments of an editor command (*Settings → Editor*): the whole text when
/// it is a file (a path with spaces), else its words split as a shell would, quotes included
/// (`"C:\Program Files\Sublime Text\subl.exe" -n`), a `\` staying as written since it is
/// Windows' separator. "code" when empty, as [`open_in_editor`] runs.
pub fn editor_program_and_args(command: &str) -> (String, Vec<String>) {
    let command = command.trim();
    if command.is_empty() {
        return ("code".to_string(), Vec::new());
    }
    if std::path::Path::new(command).is_file() {
        return (command.to_string(), Vec::new());
    }
    let mut words = crate::mergetool::split_command(command).into_iter();
    match words.next() {
        Some(program) => (program, words.collect()),
        None => ("code".to_string(), Vec::new()),
    }
}

pub fn get_editor_detected_path(command: &str) -> Option<String> {
    let (program, _) = editor_program_and_args(command);
    let p = std::path::Path::new(&program);
    if p.is_file() {
        return Some(p.to_string_lossy().to_string());
    }

    let bin = program.as_str();

    if let Ok(p) = which::which(bin) {
        return Some(p.to_string_lossy().to_string());
    }

    #[cfg(target_os = "macos")]
    {
        if bin == "code" {
            for cand in &[
                "/Applications/Visual Studio Code.app",
                "/usr/local/bin/code",
                "/opt/homebrew/bin/code",
            ] {
                if std::path::Path::new(cand).exists() {
                    return Some(cand.to_string());
                }
            }
        } else if bin == "cursor" {
            if std::path::Path::new("/Applications/Cursor.app").exists() {
                return Some("/Applications/Cursor.app".to_string());
            }
        } else if bin == "subl" && std::path::Path::new("/Applications/Sublime Text.app").exists() {
            return Some("/Applications/Sublime Text.app".to_string());
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(p) = which::which(format!("{}.cmd", bin)) {
            return Some(p.to_string_lossy().to_string());
        }
        if let Ok(p) = which::which(format!("{}.exe", bin)) {
            return Some(p.to_string_lossy().to_string());
        }
    }

    None
}

pub fn build_editor_args(bin_name: &str, mut args: Vec<String>) -> Vec<String> {
    // Windows installs these as `code.cmd`, `cursor.cmd`, ... next to `.exe` variants.
    let stem = [".exe", ".cmd", ".bat"]
        .iter()
        .find_map(|ext| bin_name.strip_suffix(ext))
        .unwrap_or(bin_name);
    let is_vscode_family = matches!(
        stem,
        "code" | "code-insiders" | "cursor" | "vscodium" | "codium"
    );

    let has_window_flag = args
        .iter()
        .any(|arg| arg == "-n" || arg == "--new-window" || arg == "-r" || arg == "--reuse-window");

    // When launching VS Code / Cursor on a submodule or repository, passing -n forces VS Code
    // to open a dedicated workspace window with the submodule root, rather than ignoring it and focusing
    // an already-opened parent workspace.
    if is_vscode_family && !has_window_flag {
        args.push("-n".to_string());
    }

    args
}

/// The editor as menus and messages name it: the product's name for the programs of the
/// presets in Settings ("code" is "VS Code", `/usr/local/bin/subl -n` "Sublime Text"), else its
/// program without folders or arguments; "VS Code" when none is set, as [`open_in_editor`] runs
/// `code`.
///
/// The toolbar and the status bar ask every frame, and telling a path with spaces from a
/// command with arguments looks at the disk: the names of the last few commands are kept.
pub fn editor_display_name(command: &str) -> String {
    static KNOWN: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());
    let mut known = KNOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, name)) = known.iter().find(|(asked, _)| asked == command) {
        return name.clone();
    }
    let name = editor_name_of(command);
    if known.len() >= 8 {
        known.remove(0);
    }
    known.push((command.to_string(), name.clone()));
    name
}

fn editor_name_of(command: &str) -> String {
    let (program, _) = editor_program_and_args(command);
    let stem = std::path::Path::new(&program)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or(&program);
    product_name(stem).unwrap_or(stem).to_string()
}

/// The name its maker gives the editor that `program` (a file name without extension) starts.
fn product_name(program: &str) -> Option<&'static str> {
    Some(match program.to_ascii_lowercase().as_str() {
        "code" => "VS Code",
        "code-insiders" => "VS Code Insiders",
        "codium" | "vscodium" => "VSCodium",
        "cursor" => "Cursor",
        "zed" | "zeditor" => "Zed",
        "subl" | "sublime_text" => "Sublime Text",
        "idea" | "idea64" => "IntelliJ IDEA",
        "windsurf" => "Windsurf",
        "fleet" => "Fleet",
        _ => return None,
    })
}

/// Opens `path`, a folder (a repository) or a file of one, in the editor of `command`. A file is
/// given to the editor from its folder: the editor started in the file itself failed ("Not a
/// directory", error 267 on Windows), so *Open in <editor>* of every file menu never opened
/// anything (review 2026-11-18, A12).
pub fn open_in_editor(path: &str, command: &str) -> Result<(), String> {
    let clean_path = if path.trim().is_empty() || !std::path::Path::new(path).exists() {
        return Err("Repository path does not exist".to_string());
    } else {
        path
    };
    let is_file = std::path::Path::new(clean_path).is_file();
    let work_dir = if is_file {
        std::path::Path::new(clean_path)
            .parent()
            .and_then(|dir| dir.to_str())
            .unwrap_or(clean_path)
    } else {
        clean_path
    };

    let (bin, mut args) = editor_program_and_args(command);

    let resolved_bin = which::which(&bin)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| bin.clone());

    let bin_name = std::path::Path::new(&resolved_bin)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&bin)
        .to_lowercase();

    if !is_file {
        // A file opens in the window the editor has; only a folder asks for a new one.
        args = build_editor_args(&bin_name, args);
    }

    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new(&resolved_bin);
        // Editors installed as `.cmd`/`.bat` shims (e.g. `code.cmd`) run through cmd.exe;
        // hide that console. Console editors shipped as `.exe` keep their window.
        if crate::git::exec::runs_through_cmd(std::path::Path::new(&resolved_bin)) {
            crate::git::exec::hide_console_window(&mut cmd);
        }
        cmd.current_dir(work_dir);
        for a in &args {
            cmd.arg(a);
        }
        cmd.arg(clean_path);
        let mut attempts = 0;
        loop {
            match cmd.spawn() {
                Ok(_) => break Ok(()),
                Err(e) if e.raw_os_error() == Some(26) && attempts < 10 => {
                    attempts += 1;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => break Err(format!("Failed to launch '{}': {}", resolved_bin, e)),
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if which::which(&bin).is_ok() || std::path::Path::new(&resolved_bin).is_file() {
            let mut cmd = std::process::Command::new(&resolved_bin);
            cmd.current_dir(work_dir);
            for a in &args {
                cmd.arg(a);
            }
            cmd.arg(clean_path);
            cmd.spawn()
                .map_err(|e| format!("Failed to launch '{}': {}", resolved_bin, e))?;
            return Ok(());
        }
        let app_name = match bin.as_str() {
            "code" => "Visual Studio Code",
            "cursor" => "Cursor",
            "subl" => "Sublime Text",
            "zed" => "Zed",
            "idea" => "IntelliJ IDEA",
            "charm" => "PyCharm",
            other => other,
        };
        std::process::Command::new("open")
            .args(["-a", app_name, clean_path])
            .spawn()
            .map_err(|e| format!("Failed to launch app '{}': {}", app_name, e))?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        #[cfg(unix)]
        use std::os::unix::process::CommandExt;
        use std::process::Stdio;

        let mut cmd = std::process::Command::new(&resolved_bin);
        cmd.current_dir(work_dir);
        for a in &args {
            cmd.arg(a);
        }
        cmd.arg(clean_path);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        cmd.process_group(0);

        cmd.spawn()
            .map_err(|e| format!("Failed to launch '{}': {}", resolved_bin, e))?;
        Ok(())
    }
}
