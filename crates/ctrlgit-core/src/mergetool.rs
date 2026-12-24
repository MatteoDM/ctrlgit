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

/// [`effective_merge_tool`] when it is known without looking for a preset on PATH: `None` when
/// nobody asked yet, or while the first ask still looks.
pub fn known_merge_tool(configured: &str) -> Option<Option<String>> {
    if !configured.trim().is_empty() {
        return Some(effective_merge_tool(configured));
    }
    let looked_up = match KNOWN_PRESET.try_lock() {
        Ok(known) => known.is_some(),
        Err(std::sync::TryLockError::Poisoned(known)) => known.into_inner().is_some(),
        Err(std::sync::TryLockError::WouldBlock) => false,
    };
    looked_up.then(|| effective_merge_tool(configured))
}

/// The preset found on this system, once it was looked for ([`installed_preset`]).
struct KnownPreset {
    command: Option<&'static str>,
    checked: std::time::Instant,
    rechecking: bool,
}

static KNOWN_PRESET: std::sync::Mutex<Option<KnownPreset>> = std::sync::Mutex::new(None);

/// How long the detected preset is trusted before it is looked up again, in the background.
const PRESET_RECHECK: std::time::Duration = std::time::Duration::from_secs(30);

/// The first preset installed on this system. Finding it looks every preset up in every PATH
/// directory: hundreds of filesystem probes, each inspected by the antivirus on Windows, and
/// every conflict opened asks. So the first ask looks it up and later ones get the remembered
/// answer; once it is older than [`PRESET_RECHECK`] it is looked up again on a background
/// thread (a tool installed or removed meanwhile shows up a moment later).
fn installed_preset() -> Option<&'static str> {
    use std::time::Instant;

    let detect = || {
        MERGE_TOOL_PRESETS
            .iter()
            .find(|preset| merge_tool_program(preset.command).is_some())
            .map(|preset| preset.command)
    };

    let mut known = KNOWN_PRESET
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
                        *KNOWN_PRESET
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) =
                            Some(KnownPreset {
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
            let command = crate::git::exec::disk_read("the merge tools installed (PATH)", detect);
            *known = Some(KnownPreset {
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
    prepare_merge_files_of(root, path, &stages)
}

/// [`prepare_merge_files`] with the conflict's stages already read.
fn prepare_merge_files_of(
    root: &str,
    path: &str,
    stages: &std::collections::HashMap<u8, (String, String)>,
) -> AppResult<MergeFiles> {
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
    /// Whether the working file was written since the tool started: closed without saving, the
    /// tool resolved nothing, whatever the file holds (`git mergetool` looks at its time too).
    pub changed: bool,
}

/// What tells that a file was written: its size and times, `None` when it is not there. Its
/// inode too, as an editor may save a new file in its place.
type Written = Option<(u64, Option<std::time::SystemTime>, (u64, i64, i64))>;

fn written(root: &str, path: &str) -> Written {
    let meta = std::fs::symlink_metadata(Path::new(root).join(path)).ok()?;
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt;
        (meta.ino(), meta.ctime(), meta.ctime_nsec())
    };
    #[cfg(not(unix))]
    let inode = (0, 0, 0);
    Some((meta.len(), meta.modified().ok(), inode))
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

/// Whether the working file `path` still has conflict markers of the size git writes in it
/// ([`working_file_markers`]; the `conflict-marker-size` attribute is read only when it has a
/// line that could be one). A symbolic link, or a file that is not looked at, has none.
pub fn file_has_conflict_markers(root: &str, path: &str) -> bool {
    match working_file_markers(root, path) {
        WorkingFileMarkers::Runs(runs) if !runs.is_empty() => {
            runs.contains(&conflict_marker_size(root, path))
        }
        _ => false,
    }
}

/// A file larger than this is never merged line by line by git (xdiff's `MAX_XDIFF_SIZE`, just
/// under 1 GiB): git keeps one side of it whole, so it has no conflict markers to look for.
const MAX_MERGED_TEXT_BYTES: u64 = 1023 * 1024 * 1024;

/// The bytes git looks at for a NUL to call a file binary (`FIRST_FEW_BYTES`).
const BINARY_HEAD_BYTES: u64 = 8000;

/// What a look for conflict markers found at a path of the working tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkingFileMarkers {
    /// Nothing at that path: the file was deleted.
    Missing,
    /// A symbolic link: `git add` stages the link, never what it leads to, so nothing is read.
    Link,
    /// Not looked at, or not past its first bytes: binary or larger than git merges as text
    /// (git leaves no markers in either), or behind a folder that is a link out of the
    /// repository (which `git add` refuses with its own message).
    NotLooked,
    /// The sizes of the lines that could be conflict markers in it (empty: none).
    Runs(std::collections::BTreeSet<usize>),
    /// Not a file to stage as it is: a folder, a device or FIFO, unreadable.
    Refused(crate::contained::Refusal),
}

/// Looks for conflict markers in the working file `path`, as [`marker_runs`] reads them in its
/// text decoded lossily (a file in another encoding still shows its markers). A symbolic link
/// is never followed out of the repository nor read in place of the link (`git add` stages the
/// link); the file is read in pieces, in memory that does not grow with it, and only up to the
/// size git merges as text (review 2026-11-25: a conflict linked to `/dev/zero` was read until
/// memory ran out).
pub fn working_file_markers(root: &str, path: &str) -> WorkingFileMarkers {
    use crate::contained::Refusal;
    use std::io::Read;
    match std::fs::symlink_metadata(Path::new(root).join(path)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return WorkingFileMarkers::Missing;
        }
        Ok(meta) if meta.file_type().is_symlink() => return WorkingFileMarkers::Link,
        _ => {}
    }
    let (file, len) = match crate::contained::open_regular_file_within(root, path) {
        Ok((_, meta)) if meta.len() > MAX_MERGED_TEXT_BYTES => {
            return WorkingFileMarkers::NotLooked;
        }
        Ok((file, meta)) => (file, meta.len()),
        Err(Refusal::Missing) => return WorkingFileMarkers::Missing,
        Err(Refusal::Outside) => return WorkingFileMarkers::NotLooked,
        Err(refusal) => return WorkingFileMarkers::Refused(refusal),
    };
    let mut reader = file.take(MAX_MERGED_TEXT_BYTES + 1);
    let mut scan = MarkerScan::default();
    // A small file in one read, a large one in pieces of 64 KB.
    let mut buffer = vec![0u8; len.saturating_add(1).min(64 * 1024) as usize];
    let mut read = 0u64;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                // A NUL in the first 8000 bytes makes the file binary to git
                // (`buffer_is_binary`), which it never merges line by line.
                let head = BINARY_HEAD_BYTES.saturating_sub(read).min(n as u64) as usize;
                if buffer[..head].contains(&0) {
                    return WorkingFileMarkers::NotLooked;
                }
                read += n as u64;
                scan.feed(&buffer[..n]);
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => {
                return WorkingFileMarkers::Refused(Refusal::Unreadable(error.to_string()));
            }
        }
    }
    if read > MAX_MERGED_TEXT_BYTES {
        // It grew past the limit while it was read.
        return WorkingFileMarkers::NotLooked;
    }
    WorkingFileMarkers::Runs(scan.finish())
}

/// [`marker_runs`] over bytes that come in pieces: the same lines found, with the character
/// after a run decoded as `String::from_utf8_lossy` would (an invalid sequence is no space).
#[derive(Default)]
struct MarkerScan {
    state: ScanState,
    runs: std::collections::BTreeSet<usize>,
}

#[derive(Default, Clone, Copy)]
enum ScanState {
    #[default]
    LineStart,
    /// A run of `mark` at the start of the line, `len` long so far.
    Run { mark: u8, len: usize },
    /// After a run of `len`, a character of `need` bytes, `have` of them seen.
    Char {
        len: usize,
        bytes: [u8; 4],
        have: usize,
        need: usize,
    },
    /// The rest of a line that is not a marker.
    Rest,
}

impl MarkerScan {
    fn feed(&mut self, bytes: &[u8]) {
        let mut i = 0;
        while i < bytes.len() {
            let byte = bytes[i];
            match self.state {
                ScanState::Rest => match bytes[i..].iter().position(|b| *b == b'\n') {
                    Some(at) => {
                        i += at + 1;
                        self.state = ScanState::LineStart;
                    }
                    None => return,
                },
                ScanState::LineStart => {
                    self.state = match byte {
                        b'<' | b'>' => ScanState::Run { mark: byte, len: 1 },
                        b'\n' => ScanState::LineStart,
                        _ => ScanState::Rest,
                    };
                    i += 1;
                }
                ScanState::Run { mark, len } if byte == mark => {
                    self.state = ScanState::Run { mark, len: len + 1 };
                    i += 1;
                }
                ScanState::Run { len, .. } => {
                    let need = match byte {
                        0x00..=0x7F => 1,
                        0xC2..=0xDF => 2,
                        0xE0..=0xEF => 3,
                        0xF0..=0xF4 => 4,
                        _ => 0,
                    };
                    match need {
                        1 => {
                            self.end_run(len, char::from(byte).is_whitespace());
                            self.state = if byte == b'\n' {
                                ScanState::LineStart
                            } else {
                                ScanState::Rest
                            };
                        }
                        0 => {
                            self.end_run(len, false);
                            self.state = ScanState::Rest;
                        }
                        _ => {
                            self.state = ScanState::Char {
                                len,
                                bytes: [byte, 0, 0, 0],
                                have: 1,
                                need,
                            };
                        }
                    }
                    i += 1;
                }
                ScanState::Char {
                    len,
                    mut bytes,
                    have,
                    need,
                } => {
                    if !(0x80..=0xBF).contains(&byte) {
                        // Not a continuation: the character is invalid, and this byte (a line
                        // end, perhaps) is read again as the rest of the line.
                        self.end_run(len, false);
                        self.state = ScanState::Rest;
                        continue;
                    }
                    bytes[have] = byte;
                    i += 1;
                    if have + 1 == need {
                        let space = std::str::from_utf8(&bytes[..need])
                            .ok()
                            .and_then(|text| text.chars().next())
                            .is_some_and(char::is_whitespace);
                        self.end_run(len, space);
                        self.state = ScanState::Rest;
                    } else {
                        self.state = ScanState::Char {
                            len,
                            bytes,
                            have: have + 1,
                            need,
                        };
                    }
                }
            }
        }
    }

    fn end_run(&mut self, len: usize, then_space: bool) {
        if len >= 3 && then_space {
            self.runs.insert(len);
        }
    }

    fn finish(mut self) -> std::collections::BTreeSet<usize> {
        match self.state {
            // The last line ends with the run.
            ScanState::Run { len, .. } => self.end_run(len, true),
            ScanState::Char { len, .. } => self.end_run(len, false),
            ScanState::LineStart | ScanState::Rest => {}
        }
        self.runs
    }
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
    let stages = crate::ops::conflict_stage_entries(root, path)?;
    refuse_symbolic_link_conflict(root, path, &stages)?;
    let files = prepare_merge_files_of(root, path, &stages)?;
    let arguments = files.arguments(command);
    let mut tool = std::process::Command::new(&program);
    // `code --wait` is `code.cmd`: its `cmd.exe` would keep a console open as long as the tool.
    if crate::git::exec::runs_through_cmd(&program) {
        crate::git::exec::hide_console_window(&mut tool);
    }
    let before = written(root, path);
    let status = tool
        .args(&arguments[1..])
        .current_dir(root)
        .status()
        .map_err(|error| {
            AppError::General(format!("Could not start {}: {error}", program.display()))
        })?;
    Ok(MergeToolOutcome {
        tool: merge_tool_name(command),
        exit_success: status.success(),
        markers_remain: file_has_conflict_markers(root, path),
        changed: written(root, path) != before,
    })
}

/// A conflict of symbolic links is not opened in a merge tool, as `git mergetool` asks for a
/// side instead: the tool would merge the links' targets as text and write the result through
/// the link in the working tree, to wherever it leads.
fn refuse_symbolic_link_conflict(
    root: &str,
    path: &str,
    stages: &std::collections::HashMap<u8, (String, String)>,
) -> AppResult<()> {
    if crate::ops::is_symbolic_link_conflict(root, path, stages) {
        return Err(AppError::General(format!(
            "'{path}' is a symbolic link in conflict: a merge tool cannot merge it. Use the current or the incoming version instead."
        )));
    }
    Ok(())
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

    /// The scan of a file in pieces finds the lines [`marker_runs`] finds in its text decoded
    /// lossily, wherever the pieces are cut.
    #[test]
    fn markers_read_in_pieces_are_those_of_the_whole_text() {
        let samples: [&[u8]; 14] = [
            b"a\n<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> topic\n",
            b"<<<<<<<",
            b"<<<<<<<\r\n>>>>>>>>>> ten\n",
            b"x\n>>>>>>> topic\r\n",
            b"    <<<<<<< HEAD\n<<<<<<<x\n<<<>\n",
            b"<<<<<<<\xc2\xa0nbsp\n",
            b"<<<<<<<\xe3\x80\x80ideographic space\n",
            b"<<<<<<<\xc2\n",
            b"<<<<<<<\xe3\x80",
            b"<<<<<<<\xff latin\n>>>>>>>\xe9t\xe9\n",
            b"\xe9t\xe9\n<<<<<<< ours \xe9\n>>>>>>> \n",
            b"\n\n<<<\n>>>",
            b"<<<<<<<\x0b\n<<<<<<<\x0c\n",
            b"",
        ];
        for sample in samples {
            let text = String::from_utf8_lossy(sample);
            let expected: std::collections::BTreeSet<usize> = marker_runs(&text).collect();
            for piece in 1..=sample.len().max(1) {
                let mut scan = MarkerScan::default();
                for chunk in sample.chunks(piece) {
                    scan.feed(chunk);
                }
                assert_eq!(scan.finish(), expected, "{text:?} in pieces of {piece}");
            }
        }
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
