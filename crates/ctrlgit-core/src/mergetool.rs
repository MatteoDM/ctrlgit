//! External 3-way merge tools: the popular presets, the command template with `$BASE`, `$LOCAL`,
//! `$REMOTE` and `$MERGED` placeholders (as in `git mergetool`), and running one on a conflict.

use crate::error::{AppError, AppResult};
use std::path::{Path, PathBuf};

/// A known merge tool and the command that opens a 3-way merge in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergeToolPreset {
    pub name: &'static str,
    pub command: &'static str,
}

/// Presets in the order they are offered and auto-detected.
pub const MERGE_TOOL_PRESETS: &[MergeToolPreset] = &[
    MergeToolPreset {
        name: "VS Code",
        command: "code --wait --merge $LOCAL $REMOTE $BASE $MERGED",
    },
    MergeToolPreset {
        name: "VSCodium",
        command: "codium --wait --merge $LOCAL $REMOTE $BASE $MERGED",
    },
    MergeToolPreset {
        name: "Meld",
        command: "meld $LOCAL $BASE $REMOTE --output $MERGED",
    },
    MergeToolPreset {
        name: "KDiff3",
        command: "kdiff3 $BASE $LOCAL $REMOTE -o $MERGED",
    },
    MergeToolPreset {
        name: "Beyond Compare",
        command: "bcompare $LOCAL $REMOTE $BASE $MERGED",
    },
    MergeToolPreset {
        name: "P4Merge",
        command: "p4merge $BASE $LOCAL $REMOTE $MERGED",
    },
    MergeToolPreset {
        name: "Sublime Merge",
        command: "smerge mergetool $BASE $LOCAL $REMOTE -o $MERGED",
    },
    MergeToolPreset {
        name: "IntelliJ IDEA",
        command: "idea merge $LOCAL $REMOTE $BASE $MERGED",
    },
    MergeToolPreset {
        name: "TortoiseGitMerge",
        command: "TortoiseGitMerge -base:$BASE -mine:$LOCAL -theirs:$REMOTE -merged:$MERGED",
    },
];

/// Splits a command line into words, honouring single and double quotes, without a shell.
pub fn split_command(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut in_word = false;
    for ch in command.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => current.push(ch),
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
                in_word = true;
            }
            None if ch.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            None => {
                current.push(ch);
                in_word = true;
            }
        }
    }
    if in_word {
        words.push(current);
    }
    words
}

/// The program of a command template, resolved on this system, or `None` if it is not installed.
pub fn merge_tool_program(command: &str) -> Option<PathBuf> {
    let program = split_command(command).into_iter().next()?;
    let path = Path::new(&program);
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    if let Ok(found) = which::which(&program) {
        return Some(found);
    }
    #[cfg(target_os = "windows")]
    for ext in [".cmd", ".exe", ".bat"] {
        if let Ok(found) = which::which(format!("{program}{ext}")) {
            return Some(found);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let bundled = match program.as_str() {
            "code" => Some("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code"),
            "codium" => Some("/Applications/VSCodium.app/Contents/Resources/app/bin/codium"),
            "smerge" => Some("/Applications/Sublime Merge.app/Contents/SharedSupport/bin/smerge"),
            "p4merge" => Some("/Applications/p4merge.app/Contents/MacOS/p4merge"),
            "meld" => Some("/Applications/Meld.app/Contents/MacOS/Meld"),
            _ => None,
        };
        if let Some(bundled) = bundled.filter(|path| Path::new(path).is_file()) {
            return Some(PathBuf::from(bundled));
        }
    }
    None
}

/// The command to use: the configured one, or else the first preset installed on this system.
pub fn effective_merge_tool(configured: &str) -> Option<String> {
    let configured = configured.trim();
    if !configured.is_empty() {
        return Some(configured.to_string());
    }
    installed_preset().map(str::to_string)
}

/// How long the detected preset is trusted before it is looked up again, in the background.
const PRESET_RECHECK: std::time::Duration = std::time::Duration::from_secs(30);

/// The first preset installed on this system. Finding it looks every preset up in every PATH
/// directory: hundreds of filesystem probes, each inspected by the antivirus on Windows, and
/// every conflict opened asks. So the first ask looks it up and later ones get the remembered
/// answer; once it is older than [`PRESET_RECHECK`] it is looked up again on a background
/// thread (a tool installed or removed meanwhile shows up a moment later).
fn installed_preset() -> Option<&'static str> {
    use std::sync::Mutex;
    use std::time::Instant;

    struct Known {
        command: Option<&'static str>,
        checked: Instant,
        rechecking: bool,
    }
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let detect = || {
        MERGE_TOOL_PRESETS
            .iter()
            .find(|preset| merge_tool_program(preset.command).is_some())
            .map(|preset| preset.command)
    };

    let mut known = KNOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match known.as_mut() {
        Some(entry) => {
            if !entry.rechecking && entry.checked.elapsed() >= PRESET_RECHECK {
                entry.rechecking = true;
                let spawned = std::thread::Builder::new()
                    .name("ctrlgit-merge-tool-lookup".into())
                    .spawn(move || {
                        let command = detect();
                        *KNOWN
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Known {
                            command,
                            checked: Instant::now(),
                            rechecking: false,
                        });
                    });
                if spawned.is_err() {
                    entry.rechecking = false;
                    entry.checked = Instant::now();
                }
            }
            entry.command
        }
        None => {
            let command = detect();
            *known = Some(Known {
                command,
                checked: Instant::now(),
                rechecking: false,
            });
            command
        }
    }
}

/// A readable name for a command: the preset's name, or the program.
pub fn merge_tool_name(command: &str) -> String {
    MERGE_TOOL_PRESETS
        .iter()
        .find(|preset| preset.command == command.trim())
        .map(|preset| preset.name.to_string())
        .or_else(|| split_command(command).into_iter().next())
        .unwrap_or_else(|| "merge tool".to_string())
}

/// The files a merge tool works on: the three versions and the working file it writes.
#[derive(Debug, Clone)]
pub struct MergeFiles {
    pub base: PathBuf,
    pub local: PathBuf,
    pub remote: PathBuf,
    pub merged: PathBuf,
    dir: PathBuf,
}

impl MergeFiles {
    /// The command's words with the placeholders replaced by these files.
    pub fn arguments(&self, command: &str) -> Vec<String> {
        let replace = |word: &str| {
            word.replace("$BASE", &self.base.to_string_lossy())
                .replace("$LOCAL", &self.local.to_string_lossy())
                .replace("$REMOTE", &self.remote.to_string_lossy())
                .replace("$MERGED", &self.merged.to_string_lossy())
        };
        split_command(command)
            .iter()
            .map(|word| replace(word))
            .collect()
    }
}

impl Drop for MergeFiles {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A new folder in the temporary folder that only this user can open: the versions of a file
/// in conflict are the user's code, and on Linux `/tmp` is shared by every user of the machine.
/// Its name has random bytes, and `create` refuses one that is already there (planted by
/// someone else, or a link to elsewhere).
pub(crate) fn private_temp_dir(prefix: &str) -> AppResult<PathBuf> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes)
        .map_err(|error| AppError::General(format!("Could not get random bytes: {error}")))?;
    let dir = std::env::temp_dir().join(format!(
        "{prefix}-{}-{:016x}",
        std::process::id(),
        u64::from_ne_bytes(bytes)
    ));
    #[cfg_attr(not(unix), allow(unused_mut))] // Only Unix sets a mode.
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&dir)?;
    Ok(dir)
}

/// Writes the base, ours and theirs versions of a conflicted file to a temporary folder, named
/// after the file so tools show the right syntax highlighting. A missing stage is an empty file.
///
/// Each version is checked out as `git mergetool` does it (`git checkout-index --stage=N`),
/// through the repository's filters: a Git LFS file gives its content, not its pointer, and
/// line endings follow `core.autocrlf` and `eol` like the file being merged.
pub fn prepare_merge_files(root: &str, path: &str) -> AppResult<MergeFiles> {
    let stages = crate::ops::conflict_stage_entries(root, path)?;
    let dir = private_temp_dir("ctrlgit-merge")?;
    let file_name = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let (stem, ext) = match file_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_string(), format!(".{ext}")),
        _ => (file_name.clone(), String::new()),
    };
    let write_stage = |stage: u8, label: &str| -> AppResult<PathBuf> {
        let target = dir.join(format!("{stem}.{label}{ext}"));
        if !stages.contains_key(&stage) {
            std::fs::write(&target, b"")?;
            return Ok(target);
        }
        // `--prefix` puts the file at `<prefix><path>`, in a folder of its own for each stage
        // inside the private folder; then it gets its name next to the others.
        let staging = dir.join(format!("stage-{stage}"));
        // Made here: git creates the folders of `--prefix` only where it has a `/`, and a
        // Windows path has `\` ("unable to create file …\stage-1\a.txt").
        std::fs::create_dir(&staging)?;
        let mut prefix = staging.clone().into_os_string();
        prefix.push(std::path::MAIN_SEPARATOR_STR);
        let prefix_arg = format!("--prefix={}", prefix.to_string_lossy());
        let stage_arg = format!("--stage={stage}");
        crate::git::exec::git_exec(
            root,
            &[
                "checkout-index",
                stage_arg.as_str(),
                prefix_arg.as_str(),
                "--",
                path,
            ],
        )
        .map_err(|error| {
            AppError::GitError(format!(
                "Could not read the {label} version of '{path}': {error}"
            ))
        })?;
        std::fs::rename(staging.join(path), &target)?;
        let _ = std::fs::remove_dir_all(&staging);
        Ok(target)
    };
    let files = MergeFiles {
        base: write_stage(1, "BASE")?,
        local: write_stage(2, "LOCAL")?,
        remote: write_stage(3, "REMOTE")?,
        merged: Path::new(root).join(path),
        dir: dir.clone(),
    };
    Ok(files)
}

/// What happened after the merge tool closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeToolOutcome {
    pub tool: String,
    pub exit_success: bool,
    /// Whether the working file still has conflict markers.
    pub markers_remain: bool,
}

/// [`has_conflict_markers_of_size`] with git's default marker size, 7.
pub fn has_conflict_markers(text: &str) -> bool {
    has_conflict_markers_of_size(text, 7)
}

/// Whether `text` still has a conflict as git writes one: a line that starts, at its first
/// column, with exactly `size` `<` or `>` followed by a space or the end of the line, as
/// `git diff --check` reads markers. The `=======` and `|||||||` lines between them are not
/// enough alone: seven `=` also underline a Markdown or reStructuredText heading, and an
/// indented marker is text (a diff or an example in documentation).
pub fn has_conflict_markers_of_size(text: &str, size: usize) -> bool {
    marker_runs(text).any(|run| run == size)
}

/// The length of each run of `<` or `>` that starts a line and is followed by a space or the end
/// of the line, at least 3 long: the lines that are conflict markers for some marker size.
fn marker_runs(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.lines().filter_map(|line| {
        let mark = line.chars().next().filter(|c| matches!(c, '<' | '>'))?;
        let run = line.chars().take_while(|c| *c == mark).count();
        (run >= 3 && line[run..].chars().next().is_none_or(char::is_whitespace)).then_some(run)
    })
}

/// Whether `text` has a line that is a conflict marker for some marker size: only then does
/// the `conflict-marker-size` attribute need to be read.
pub fn may_have_conflict_markers(text: &str) -> bool {
    marker_runs(text).next().is_some()
}

/// [`has_conflict_markers_of_size`] with the marker size git uses for `path`, read only when
/// `text` has a line that could be one.
pub fn file_has_conflict_markers(root: &str, path: &str, text: &str) -> bool {
    may_have_conflict_markers(text)
        && has_conflict_markers_of_size(text, conflict_marker_size(root, path))
}

/// The size of the conflict markers git writes in `path`: its `conflict-marker-size`
/// attribute, or 7.
pub fn conflict_marker_size(root: &str, path: &str) -> usize {
    conflict_marker_sizes(root, &[path])
        .get(path)
        .copied()
        .unwrap_or(7)
}

/// [`conflict_marker_size`] of each of `paths`, with one `git check-attr`; a path whose
/// attribute is unset is left out.
pub fn conflict_marker_sizes(
    root: &str,
    paths: &[&str],
) -> std::collections::HashMap<String, usize> {
    if paths.is_empty() {
        return Default::default();
    }
    let input: String = paths.iter().map(|path| format!("{path}\0")).collect();
    let output = crate::git::exec::git_exec_stdin(
        root,
        &["check-attr", "-z", "--stdin", "conflict-marker-size"],
        &input,
    )
    .unwrap_or_default();
    // `-z` prints `<path> NUL <attribute> NUL <value> NUL` for each path.
    let fields: Vec<&str> = output.split('\0').collect();
    fields
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|record| {
            Some((
                record[0].to_string(),
                record[2].parse().ok().filter(|size| *size > 0)?,
            ))
        })
        .collect()
}

/// Opens `path`'s conflict in the merge tool `command` and waits until the tool is closed.
pub fn run_merge_tool(root: &str, path: &str, command: &str) -> AppResult<MergeToolOutcome> {
    let program = merge_tool_program(command).ok_or_else(|| {
        AppError::General(format!(
            "The merge tool '{}' is not installed or not in PATH. Choose another one in Settings → External Tools.",
            merge_tool_name(command)
        ))
    })?;
    let files = prepare_merge_files(root, path)?;
    let arguments = files.arguments(command);
    let mut tool = std::process::Command::new(&program);
    // `code --wait` is `code.cmd`: its `cmd.exe` would keep a console open as long as the tool.
    if crate::git::exec::runs_through_cmd(&program) {
        crate::git::exec::hide_console_window(&mut tool);
    }
    let status = tool
        .args(&arguments[1..])
        .current_dir(root)
        .status()
        .map_err(|error| {
            AppError::General(format!("Could not start {}: {error}", program.display()))
        })?;
    // Lossy: a file in another encoding still shows the markers left in it.
    let merged = std::fs::read(&files.merged)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    Ok(MergeToolOutcome {
        tool: merge_tool_name(command),
        exit_success: status.success(),
        markers_remain: file_has_conflict_markers(root, path, &merged),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_versions_in_conflict_go_to_a_new_folder_only_the_user_opens() {
        let first = private_temp_dir("ctrlgit-merge-test").expect("a folder");
        let second = private_temp_dir("ctrlgit-merge-test").expect("another folder");
        assert_ne!(first, second);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&first).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "{mode:o}");
        }
        let _ = std::fs::remove_dir(first);
        let _ = std::fs::remove_dir(second);
    }

    #[test]
    fn markers_are_read_as_git_diff_check_reads_them() {
        assert!(has_conflict_markers(
            "a\n<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> topic\n"
        ));
        assert!(
            has_conflict_markers("<<<<<<<\n"),
            "a marker without a label"
        );
        assert!(has_conflict_markers("x\n>>>>>>> topic\r\n"), "a CRLF file");
        assert!(
            !has_conflict_markers("Install\n=======\n"),
            "a heading underline"
        );
        assert!(
            !has_conflict_markers("    <<<<<<< HEAD\n    >>>>>>> topic\n"),
            "indented: an example"
        );
        assert!(
            !has_conflict_markers("<<<<<<<< eight\n<<<<<<<x\n"),
            "not seven followed by a space"
        );
        assert!(has_conflict_markers_of_size("<<<<<<<<<< HEAD\n", 10));
        assert!(!has_conflict_markers_of_size("<<<<<<< HEAD\n", 10));
        assert!(
            may_have_conflict_markers("<<<<<<<<<< HEAD\n")
                && !may_have_conflict_markers("=======\n")
        );
    }

    #[test]
    fn commands_split_like_a_shell_without_running_one() {
        assert_eq!(
            split_command(r#""C:\Program Files\Tool\tool.exe" -o "$MERGED" 'two words'"#),
            vec![
                r"C:\Program Files\Tool\tool.exe",
                "-o",
                "$MERGED",
                "two words"
            ]
        );
        assert_eq!(split_command("  code   --wait  "), vec!["code", "--wait"]);
        assert_eq!(split_command(r#"tool """#), vec!["tool", ""]);
    }

    #[test]
    fn placeholders_become_whole_arguments_even_with_spaces() {
        let files = MergeFiles {
            base: PathBuf::from("/tmp/a dir/f.BASE.c"),
            local: PathBuf::from("/tmp/a dir/f.LOCAL.c"),
            remote: PathBuf::from("/tmp/a dir/f.REMOTE.c"),
            merged: PathBuf::from("/repo/f.c"),
            dir: PathBuf::from("/nonexistent-ctrlgit-test-dir"),
        };
        assert_eq!(
            files.arguments("kdiff3 $BASE $LOCAL $REMOTE -o $MERGED"),
            vec![
                "kdiff3",
                "/tmp/a dir/f.BASE.c",
                "/tmp/a dir/f.LOCAL.c",
                "/tmp/a dir/f.REMOTE.c",
                "-o",
                "/repo/f.c"
            ]
        );
        assert_eq!(
            files.arguments("TortoiseGitMerge -merged:$MERGED"),
            vec!["TortoiseGitMerge", "-merged:/repo/f.c"]
        );
    }

    #[test]
    fn names_come_from_presets_or_the_program() {
        assert_eq!(merge_tool_name(MERGE_TOOL_PRESETS[0].command), "VS Code");
        assert_eq!(
            merge_tool_name("/opt/mytool/bin/mt $MERGED"),
            "/opt/mytool/bin/mt"
        );
        assert_eq!(
            effective_merge_tool("  custom $MERGED "),
            Some("custom $MERGED".into())
        );
    }
}
