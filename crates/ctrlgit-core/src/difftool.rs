//! External diff tools, run through `git difftool` as on the command line: the tool git is
//! set to (`diff.tool`, else `merge.tool`, with its `difftool.<name>.cmd` or `.path`), or one
//! chosen in CtrlGit's Settings, which git then runs as `difftool.ctrlgit.cmd` with `$LOCAL`
//! and `$REMOTE`. A file, the changes of a commit, or a whole folder (`--dir-diff`).

use crate::error::{AppError, AppResult};
use crate::mergetool::{merge_tool_program, split_command};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// The argument that makes the `ctrlgit` executable start a diff tool for `git difftool`
/// ([`run_as_tool_launcher`]) instead of opening a window.
pub const TOOL_LAUNCHER_ARG: &str = "--launch-diff-tool";

/// The program that starts a `.cmd` or `.bat` diff tool for git's shell: this executable, set
/// by the window ([`set_tool_launcher`]).
static TOOL_LAUNCHER: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Makes `git difftool` start a `.cmd` or `.bat` diff tool (VS Code's `code.cmd`) through
/// `program`, this executable run with [`TOOL_LAUNCHER_ARG`]. Without one such a tool is
/// refused on Windows: git's shell would start it unsafely.
pub fn set_tool_launcher(program: Option<PathBuf>) {
    *TOOL_LAUNCHER
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = program;
}

fn tool_launcher() -> Option<PathBuf> {
    TOOL_LAUNCHER
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Runs as the launcher of a `.cmd` or `.bat` diff tool when `git difftool` started this
/// executable with [`TOOL_LAUNCHER_ARG`], the tool and its arguments: starts the tool, waits
/// for it and returns its exit code. `None` when it was started otherwise.
///
/// git's shell (the MSYS bash of Git for Windows) starts a batch file through `cmd.exe` without
/// quoting its arguments for `cmd.exe`, so a file of the repository named `x&evil&.txt` ran the
/// repository's `evil.bat` when it was opened in VS Code (review 2026-11-18, W1). Rust's
/// `Command` quotes them as `cmd.exe` reads them, as for the merge tool and the editor.
pub fn run_as_tool_launcher() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != TOOL_LAUNCHER_ARG {
        return None;
    }
    let Some(program) = args.next() else {
        return Some(2);
    };
    let mut cmd = std::process::Command::new(&program);
    cmd.args(args);
    crate::git::exec::hide_console_window(&mut cmd);
    Some(match cmd.status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(error) => {
            use std::io::Write;
            let _ = writeln!(
                std::io::stderr(),
                "CtrlGit could not start {}: {error}",
                Path::new(&program).display()
            );
            1
        }
    })
}

/// A known diff tool and the command that compares two files (or folders) in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffToolPreset {
    pub name: &'static str,
    pub command: &'static str,
    /// Whether it compares two folders (`--dir-diff`); VS Code compares files only.
    pub folders: bool,
}

/// Presets in the order they are offered and auto-detected.
pub const DIFF_TOOL_PRESETS: &[DiffToolPreset] = &[
    DiffToolPreset {
        name: "VS Code",
        command: "code --wait --diff $LOCAL $REMOTE",
        folders: false,
    },
    DiffToolPreset {
        name: "VSCodium",
        command: "codium --wait --diff $LOCAL $REMOTE",
        folders: false,
    },
    DiffToolPreset {
        name: "Meld",
        command: "meld $LOCAL $REMOTE",
        folders: true,
    },
    DiffToolPreset {
        name: "KDiff3",
        command: "kdiff3 $LOCAL $REMOTE",
        folders: true,
    },
    DiffToolPreset {
        name: "Beyond Compare",
        command: "bcompare $LOCAL $REMOTE",
        folders: true,
    },
    DiffToolPreset {
        name: "WinMerge",
        command: "WinMergeU -u -e $LOCAL $REMOTE",
        folders: true,
    },
    DiffToolPreset {
        name: "P4Merge",
        command: "p4merge $LOCAL $REMOTE",
        folders: false,
    },
    DiffToolPreset {
        name: "Sublime Merge",
        command: "smerge mergetool $LOCAL $REMOTE",
        folders: false,
    },
    DiffToolPreset {
        name: "IntelliJ IDEA",
        command: "idea diff $LOCAL $REMOTE",
        folders: true,
    },
];

/// The tools git knows that run inside a terminal: CtrlGit starts git without one, so they
/// could never show anything.
const TERMINAL_TOOLS: &[&str] = &[
    "vimdiff",
    "vimdiff1",
    "vimdiff2",
    "vimdiff3",
    "nvimdiff",
    "nvimdiff1",
    "nvimdiff2",
    "nvimdiff3",
    "emerge",
];

/// A readable name for a diff tool command: the preset's name, or the program's file name
/// (`/opt/tools/mydiff` is "mydiff").
pub fn diff_tool_name(command: &str) -> String {
    DIFF_TOOL_PRESETS
        .iter()
        .find(|preset| preset.command == command.trim())
        .map(|preset| preset.name.to_string())
        .or_else(|| {
            let program = split_command(command).into_iter().next()?;
            let name = program.rsplit(['/', '\\']).next().unwrap_or(&program);
            Some(name.to_string()).filter(|name| !name.is_empty())
        })
        .unwrap_or_else(|| "diff tool".to_string())
}

/// The diff tool `git difftool` would run: the one of Settings, else the one git is set to,
/// else the first preset installed here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffTool {
    /// A command of Settings (or a preset), with `$LOCAL` and `$REMOTE`.
    Command { command: String, name: String },
    /// The tool named by git's `diff.tool` (or `merge.tool`), run as git runs it.
    Git { tool: String, key: &'static str },
}

impl DiffTool {
    /// Its name, as menus and messages say it.
    pub fn name(&self) -> String {
        match self {
            DiffTool::Command { name, .. } => name.clone(),
            DiffTool::Git { tool, .. } => tool.clone(),
        }
    }

    /// Whether it can compare two folders: unknown for a tool of git's, which is tried.
    pub fn compares_folders(&self) -> bool {
        match self {
            DiffTool::Command { command, .. } => DIFF_TOOL_PRESETS
                .iter()
                .find(|preset| preset.command == command.trim())
                .is_none_or(|preset| preset.folders),
            DiffTool::Git { .. } => true,
        }
    }
}

/// The tool git is set to compare with in `root`, and the key it was read from. One `git
/// config`. Without a repository (`root` empty), the user's global setting. CtrlGit is a window:
/// a GUI tool set apart (`diff.guitool`, else `merge.guitool`, what `git difftool --gui` and
/// `difftool.guiDefault` run) comes first, then `diff.tool`, else `merge.tool`, as `git difftool`
/// falls back. With `diff.tool=vimdiff` and `diff.guitool=meld` the terminal tool was refused
/// instead of Meld run (review 2026-11-18, M5).
pub fn git_diff_tool(root: &str) -> Option<(String, &'static str)> {
    git_tool_config(root).map(|config| (config.tool, config.key))
}

/// The tool git is set to compare with ([`git_diff_tool`]) and the program it starts, as git
/// difftool reads it.
struct GitToolConfig {
    tool: String,
    key: &'static str,
    /// The key and value of the tool's command line (`difftool.<tool>.cmd`, else
    /// `mergetool.<tool>.cmd`), or else of its program (`difftool.<tool>.path`, else
    /// `mergetool.<tool>.path`) for a tool git knows; `None` when none is set.
    program: Option<(String, String)>,
}

/// See [`GitToolConfig`]: one `git config` reads the tool and every tool's command and path.
fn git_tool_config(root: &str) -> Option<GitToolConfig> {
    let pattern = r"^((diff|merge)\.(gui)?tool|(diff|merge)tool\..+\.(cmd|path))$";
    let listing = if root.trim().is_empty() {
        crate::git::exec::git_exec(
            std::env::temp_dir(),
            &["config", "--global", "-z", "--get-regexp", pattern],
        )
    } else {
        crate::git::exec::git_exec(root, &["config", "-z", "--get-regexp", pattern])
    }
    .ok()?;
    let mut diff = None;
    let mut merge = None;
    let mut diff_gui = None;
    let mut merge_gui = None;
    // The tools' commands and paths, by key: the section and the name lowercase, the tool's name
    // as written, which git compares exactly.
    let mut tools = std::collections::HashMap::new();
    for entry in listing.split('\0').filter(|entry| !entry.is_empty()) {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match key.to_ascii_lowercase().as_str() {
            "diff.tool" => diff = Some(value.to_string()),
            "merge.tool" => merge = Some(value.to_string()),
            "diff.guitool" => diff_gui = Some(value.to_string()),
            "merge.guitool" => merge_gui = Some(value.to_string()),
            _ => {
                tools.insert(key.to_string(), value.to_string());
            }
        }
    }
    let (tool, key) = diff_gui
        .map(|tool| (tool, "diff.guitool"))
        .or_else(|| merge_gui.map(|tool| (tool, "merge.guitool")))
        .or_else(|| diff.map(|tool| (tool, "diff.tool")))
        .or_else(|| merge.map(|tool| (tool, "merge.tool")))?;
    // A command line comes first: git's `setup_user_tool` overrides a tool it knows with it.
    let program = ["cmd", "path"].iter().find_map(|name| {
        ["difftool", "mergetool"].iter().find_map(|section| {
            let key = format!("{section}.{tool}.{name}");
            tools.remove(&key).map(|value| (key, value))
        })
    });
    Some(GitToolConfig { tool, key, program })
}

/// The batch file (`.bat`, `.cmd`) git's shell would start for the tool of `config`, with the
/// key naming it: the program of its command line, or its path. git's shell (the MSYS bash of
/// Git for Windows) starts a batch file through `cmd.exe` without quoting its arguments for
/// `cmd.exe`, so a file of the repository named `x&evil&.txt` ran the repository's `evil.bat`
/// (review 2026-11-18, phase 12). Only on Windows.
fn batch_program(config: &GitToolConfig) -> Option<(&str, String)> {
    if !cfg!(windows) {
        return None;
    }
    let (key, value) = config.program.as_ref()?;
    let program = if key.ends_with(".cmd") {
        split_command(value).into_iter().next()?
    } else {
        value.trim().to_string()
    };
    crate::git::exec::runs_through_cmd(Path::new(&program)).then_some((key.as_str(), program))
}

/// Which diff tool would run in `root` with `configured` (Settings' command, empty for git's
/// own choice), or why none can. Runs `git config` and looks programs up on PATH: on a thread.
pub fn resolve_diff_tool(root: &str, configured: &str) -> Result<DiffTool, String> {
    let configured = configured.trim();
    if !configured.is_empty() {
        let name = diff_tool_name(configured);
        if merge_tool_program(configured).is_none() {
            return Err(format!(
                "The diff tool '{name}' was not found: choose another one in Settings → External Tools"
            ));
        }
        return Ok(DiffTool::Command {
            command: configured.to_string(),
            name,
        });
    }
    if let Some(config) = git_tool_config(root) {
        if let Some((program_key, program)) = batch_program(&config) {
            return Err(format!(
                "git's {program_key} starts the batch file '{program}', which git cannot start safely (a file name with & in it would run as a command): choose the tool in Settings → External Tools, where CtrlGit starts it"
            ));
        }
        let GitToolConfig { tool, key, .. } = config;
        if !is_tool_name(&tool) {
            return Err(format!(
                "git's {key} is '{tool}', which is not the name of a tool: git would run a file of that path. Choose a tool in Settings → External Tools"
            ));
        }
        if TERMINAL_TOOLS.contains(&tool.to_ascii_lowercase().as_str()) {
            return Err(format!(
                "git's {key} is '{tool}', which runs in a terminal: choose a windowed tool in Settings → External Tools"
            ));
        }
        return Ok(DiffTool::Git { tool, key });
    }
    DIFF_TOOL_PRESETS
        .iter()
        .find(|preset| merge_tool_program(preset.command).is_some())
        .map(|preset| DiffTool::Command {
            command: preset.command.to_string(),
            name: preset.name.to_string(),
        })
        .ok_or_else(|| {
            "No diff tool: choose one in Settings → External Tools, or set git's diff.tool"
                .to_string()
        })
}

/// Whether `tool`, a value of git's `diff.tool` or `merge.tool`, is a name: git looks a name up
/// in its own folder of tools (`$MERGE_TOOLS_DIR/<name>`) and sources the file it finds, so a
/// value with `/`, `\` or `..` makes it run a file of the working tree
/// (`../../proc/self/cwd/script.sh`). Letters, digits, `_`, `-`, `.` and `+`, not starting with
/// `-` or `.`.
pub fn is_tool_name(tool: &str) -> bool {
    !tool.is_empty()
        && !tool.starts_with(['-', '.'])
        && !tool.contains("..")
        && tool
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
}

/// What is compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffToolRange {
    /// The working tree against the index (`git difftool`).
    Unstaged,
    /// The index against `HEAD` (`git difftool --cached`).
    Staged,
    /// Two commits; `from` `None` is the empty tree (a first commit).
    Between { from: Option<String>, to: String },
    /// A commit and the working tree (`git difftool <rev>`); `reverse` when the working tree is
    /// the side compared from (`-R`): Compare with the working tree on either side. It used to
    /// give git "Working Tree" as a revision (review 2026-11-18, M3).
    WithWorkingTree { rev: String, reverse: bool },
}

/// `command`'s words as one line for git's shell (`difftool.<name>.cmd`): each word quoted,
/// with `$LOCAL`, `$REMOTE`, `$MERGED` (the file's name) and `$BASE` left for the shell to put
/// in, as git gives a `difftool.<name>.cmd`. The program is `program`, the path it was found at.
/// The tool reads nothing from git's input and writes nothing to its output: a tool that left a
/// process of its own running (a launcher) kept git's pipes open, and CtrlGit waited for it
/// after git was done (review 2026-11-18, B1). With `launcher` the line starts the program
/// through it ([`run_as_tool_launcher`]).
fn shell_command(command: &str, program: &str, launcher: Option<&str>) -> String {
    let quote = |word: &str| {
        let mut quoted = String::from("\"");
        let mut rest = word;
        while !rest.is_empty() {
            let next = ["$LOCAL", "$REMOTE", "$MERGED", "$BASE"]
                .iter()
                .filter_map(|name| rest.find(name).map(|at| (at, *name)))
                .min();
            let (plain, variable) = match next {
                Some((at, name)) => (&rest[..at], Some(name)),
                None => (rest, None),
            };
            for ch in plain.chars() {
                if matches!(ch, '"' | '\\' | '$' | '`') {
                    quoted.push('\\');
                }
                quoted.push(ch);
            }
            match variable {
                Some(name) => {
                    quoted.push_str(name);
                    rest = &rest[plain.len() + name.len()..];
                }
                None => rest = "",
            }
        }
        quoted.push('"');
        quoted
    };
    let words = split_command(command);
    let slashes = |path: &str| {
        if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path.to_string()
        }
    };
    let head = match launcher {
        Some(launcher) => vec![
            quote(&slashes(launcher)),
            quote(TOOL_LAUNCHER_ARG),
            quote(&slashes(program)),
        ],
        None => vec![quote(&slashes(program))],
    };
    let line = head
        .into_iter()
        .chain(words.iter().skip(1).map(|word| quote(word)))
        .collect::<Vec<_>>()
        .join(" ");
    format!("{line} </dev/null >/dev/null 2>&1")
}

/// The arguments of `git` that compare `range` (the `paths` only, if any; every file in two
/// folders with `folders`) in `tool`.
pub fn diff_tool_arguments(
    tool: &DiffTool,
    range: &DiffToolRange,
    paths: &[String],
    folders: bool,
) -> AppResult<Vec<String>> {
    let mut args: Vec<String> = Vec::new();
    match tool {
        DiffTool::Command { command, .. } => {
            let program = merge_tool_program(command).ok_or_else(|| {
                AppError::General(format!(
                    "The diff tool '{}' was not found: choose another one in Settings → External Tools",
                    diff_tool_name(command)
                ))
            })?;
            // A batch file goes through CtrlGit (`run_as_tool_launcher`), never straight from
            // git's shell to `cmd.exe` (review 2026-11-18, W1).
            let launcher = if cfg!(windows) && crate::git::exec::runs_through_cmd(&program) {
                Some(tool_launcher().ok_or_else(|| {
                    AppError::General(format!(
                        "The diff tool '{}' is a batch file, which git cannot start safely here: choose an .exe in Settings → External Tools",
                        diff_tool_name(command)
                    ))
                })?)
            } else {
                None
            };
            args.push("-c".into());
            args.push(format!(
                "difftool.ctrlgit.cmd={}",
                shell_command(
                    command,
                    &program.to_string_lossy(),
                    launcher.as_deref().map(Path::to_string_lossy).as_deref()
                )
            ));
            args.extend(["difftool".into(), "--tool=ctrlgit".into()]);
        }
        DiffTool::Git { key, .. } => {
            args.push("difftool".into());
            if key.ends_with("guitool") {
                args.push("--gui".into());
            }
        }
    }
    // Never "Launch 'meld' [Y/n]?": nobody could answer it.
    args.push("--no-prompt".into());
    if folders {
        args.push("--dir-diff".into());
    }
    match range {
        DiffToolRange::Unstaged => {}
        DiffToolRange::Staged => args.push("--cached".into()),
        DiffToolRange::Between { from, to } => {
            args.push(
                from.clone()
                    .unwrap_or_else(|| crate::types::EMPTY_TREE_SHA1.to_string()),
            );
            args.push(to.clone());
        }
        DiffToolRange::WithWorkingTree { rev, reverse } => {
            if *reverse {
                args.push("-R".into());
            }
            args.push(rev.clone());
        }
    }
    args.push("--".into());
    // Paths, not patterns: `f[1].txt` opened `f1.txt` too (review 2026-11-18, M6).
    args.extend(paths.iter().map(|path| format!(":(literal){path}")));
    Ok(args)
}

/// Opens `range` in the diff tool (`configured`, see [`resolve_diff_tool`]) and waits until it
/// is closed; with `folders`, two folders with every file changed, else one file after the
/// other. Returns the tool's name. Blocks: run it on a thread.
pub fn run_diff_tool(
    root: &str,
    configured: &str,
    range: &DiffToolRange,
    paths: &[String],
    folders: bool,
) -> AppResult<String> {
    let tool = resolve_diff_tool(root, configured).map_err(AppError::General)?;
    if folders && !tool.compares_folders() {
        return Err(AppError::General(format!(
            "{} compares files, not folders: choose a tool such as Meld or Beyond Compare in Settings → External Tools",
            tool.name()
        )));
    }
    let args = diff_tool_arguments(&tool, range, paths, folders)?;
    // The tool, and what it starts in turn, gets none of CtrlGit's answers for the user.
    crate::git::exec::git_exec_withholding_secrets(root, &args)?;
    Ok(tool.name())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_goes_to_git_quoted_with_the_files_left_to_the_shell() {
        assert_eq!(
            shell_command("meld $LOCAL $REMOTE", "/usr/bin/meld", None),
            r#""/usr/bin/meld" "$LOCAL" "$REMOTE" </dev/null >/dev/null 2>&1"#
        );
        assert_eq!(
            shell_command(
                r#"tool -o "a $b" --left=$LOCAL x`y`"#,
                "/opt/my tool/tool",
                None
            ),
            r#""/opt/my tool/tool" "-o" "a \$b" "--left=$LOCAL" "x\`y\`" </dev/null >/dev/null 2>&1"#
        );
        // Review 2026-11-18, B3: git gives a tool's command `$MERGED` and `$BASE` too.
        assert_eq!(
            shell_command(
                "bcompare $LOCAL $REMOTE -title1=$MERGED",
                "/usr/bin/bcompare",
                None
            ),
            r#""/usr/bin/bcompare" "$LOCAL" "$REMOTE" "-title1=$MERGED" </dev/null >/dev/null 2>&1"#
        );
        // Review 2026-11-18, W1: a batch file is started by CtrlGit, which quotes for cmd.exe.
        assert_eq!(
            shell_command(
                "code --wait --diff $LOCAL $REMOTE",
                "/opt/vs code/code.cmd",
                Some("/opt/ctrl git/ctrlgit")
            ),
            r#""/opt/ctrl git/ctrlgit" "--launch-diff-tool" "/opt/vs code/code.cmd" "--wait" "--diff" "$LOCAL" "$REMOTE" </dev/null >/dev/null 2>&1"#
        );
    }

    #[test]
    fn the_arguments_compare_what_was_asked() {
        let git = DiffTool::Git {
            tool: "meld".into(),
            key: "diff.tool",
        };
        let args = |range, paths: &[&str], folders| {
            let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
            diff_tool_arguments(&git, &range, &paths, folders).unwrap()
        };
        assert_eq!(
            args(DiffToolRange::Unstaged, &["a.txt"], false),
            ["difftool", "--no-prompt", "--", ":(literal)a.txt"]
        );
        assert_eq!(
            args(DiffToolRange::Staged, &["a.txt"], false),
            [
                "difftool",
                "--no-prompt",
                "--cached",
                "--",
                ":(literal)a.txt"
            ]
        );
        // Review 2026-11-18, M3: a comparison with the working tree, on either side.
        let with_tree = |reverse| DiffToolRange::WithWorkingTree {
            rev: "abc".into(),
            reverse,
        };
        assert_eq!(
            args(with_tree(false), &["a.txt"], false),
            ["difftool", "--no-prompt", "abc", "--", ":(literal)a.txt"]
        );
        assert_eq!(
            args(with_tree(true), &["a.txt"], false),
            [
                "difftool",
                "--no-prompt",
                "-R",
                "abc",
                "--",
                ":(literal)a.txt"
            ]
        );
        // Review 2026-11-18, M5: a GUI tool of git's runs as `git difftool --gui` does.
        let gui = DiffTool::Git {
            tool: "meld".into(),
            key: "diff.guitool",
        };
        assert_eq!(
            diff_tool_arguments(&gui, &DiffToolRange::Unstaged, &[], false).unwrap(),
            ["difftool", "--gui", "--no-prompt", "--"]
        );
        assert_eq!(
            args(
                DiffToolRange::Between {
                    from: None,
                    to: "abc".into()
                },
                &[],
                true
            ),
            [
                "difftool",
                "--no-prompt",
                "--dir-diff",
                crate::types::EMPTY_TREE_SHA1,
                "abc",
                "--"
            ]
        );
    }

    #[test]
    fn tools_are_named_and_vs_code_compares_no_folders() {
        assert_eq!(diff_tool_name(DIFF_TOOL_PRESETS[2].command), "Meld");
        assert_eq!(diff_tool_name("/opt/x/mydiff $LOCAL $REMOTE"), "mydiff");
        assert_eq!(
            diff_tool_name(r#""C:\Program Files\Tool\tool.exe" $LOCAL $REMOTE"#),
            "tool.exe"
        );
        let code = DiffTool::Command {
            command: DIFF_TOOL_PRESETS[0].command.into(),
            name: "VS Code".into(),
        };
        assert!(!code.compares_folders());
        let custom = DiffTool::Command {
            command: "mydiff $LOCAL $REMOTE".into(),
            name: "mydiff".into(),
        };
        assert!(custom.compares_folders());
    }
}
