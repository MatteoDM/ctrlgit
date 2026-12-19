//! Which external tools are installed, and what a command of Settings would run: looked up on a
//! thread of its own and remembered, never on a frame. Finding a program probes every PATH
//! directory (an antivirus inspects each probe on Windows) and git's own `diff.tool` takes a
//! `git config`: a page or a menu that asks gets "still looking" at first, and is drawn again
//! with the answer.
//!
//! An answer older than [`RECHECK`] is looked up again when it is next asked for (a tool
//! installed meanwhile shows up), the old one standing until then. Nothing is asked while no
//! page or menu shows a tool.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How long an answer stands before it is looked up again.
const RECHECK: Duration = Duration::from_secs(30);

/// What to look up.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Probe {
    /// The editor command of Settings.
    Editor(String),
    /// A merge tool command, empty for the first installed preset.
    MergeTool(String),
    /// The program of a command (a preset's): installed or not.
    Program(String),
    /// The diff tool `git difftool` would run in a repository with this command of Settings.
    DiffTool { root: String, command: String },
    /// The git on PATH.
    SystemGit,
    /// The AI's command-line programs (`claude`, `codex`, …): the answer says only that they
    /// were looked for, and `ctrlgit_core::ai` remembers which are here.
    AiPrograms,
}

/// A tool found: its name, and where its program is (or what runs it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub path: String,
    /// It can compare two folders (a diff tool): VS Code and a few others compare files only.
    pub folders: bool,
}

/// The answer: found, or why not.
pub type Answer = Result<Found, String>;

struct Entry {
    answer: Option<Answer>,
    at: Instant,
    asked: bool,
}

struct Shared {
    entries: Mutex<HashMap<Probe, Entry>>,
    queue: crossbeam_channel::Sender<(Probe, egui::Context)>,
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| {
        let (queue, jobs) = crossbeam_channel::unbounded::<(Probe, egui::Context)>();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-tool-probe".into())
            .spawn(move || {
                for (probe, ctx) in jobs {
                    let answer = look_up(&probe);
                    let shared = shared();
                    let mut entries = shared
                        .entries
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    entries.insert(
                        probe,
                        Entry {
                            answer: Some(answer),
                            at: Instant::now(),
                            asked: false,
                        },
                    );
                    drop(entries);
                    ctx.request_repaint();
                }
            });
        if spawned.is_err() {
            log::warn!("could not start the thread that looks for external tools");
        }
        Shared {
            entries: Mutex::new(HashMap::new()),
            queue,
        }
    })
}

/// The answer for `probe`, or `None` while it is being looked up; asks for it (on the thread)
/// when it was never asked or is older than [`RECHECK`].
pub fn get(ctx: &egui::Context, probe: &Probe) -> Option<Answer> {
    let shared = shared();
    let mut entries = shared
        .entries
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let entry = entries.entry(probe.clone()).or_insert(Entry {
        answer: None,
        at: Instant::now(),
        asked: false,
    });
    let stale = entry.answer.is_none() || entry.at.elapsed() >= RECHECK;
    if stale && !entry.asked {
        entry.asked = true;
        let _ = shared.queue.send((probe.clone(), ctx.clone()));
    }
    entry.answer.clone()
}

/// Forgets every answer: the next ask looks again (Settings opened, a tool installed).
pub fn forget_all() {
    shared()
        .entries
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .retain(|_, entry| entry.asked);
}

/// Waits until nothing is being looked up: for tests, which read the answers right after.
#[cfg(test)]
pub fn settle() {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        let busy = shared()
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .any(|entry| entry.asked);
        if !busy {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn look_up(probe: &Probe) -> Answer {
    use ctrlgit_core::mergetool::{effective_merge_tool, merge_tool_name, merge_tool_program};
    match probe {
        Probe::Editor(command) => ctrlgit_core::get_editor_detected_path(command)
            .map(|path| Found {
                name: ctrlgit_core::ops::editor_display_name(command),
                path,
                folders: true,
            })
            .ok_or_else(|| "Executable not detected in system PATH".to_string()),
        Probe::MergeTool(command) => match effective_merge_tool(command) {
            Some(command) => merge_tool_program(&command)
                .map(|path| Found {
                    name: merge_tool_name(&command),
                    path: path.display().to_string(),
                    folders: true,
                })
                .ok_or_else(|| {
                    format!(
                        "'{}' was not found in PATH: choose a merge tool in Settings → External Tools",
                        merge_tool_name(&command)
                    )
                }),
            None => Err(
                "No merge tool found: choose one in Settings → External Tools".to_string(),
            ),
        },
        Probe::Program(command) => merge_tool_program(command)
            .map(|path| Found {
                name: String::new(),
                path: path.display().to_string(),
                folders: true,
            })
            .ok_or_else(|| "not found".to_string()),
        Probe::SystemGit => ctrlgit_core::git::exec::find_system_git()
            .map(|path| Found {
                name: "git".to_string(),
                path: path.display().to_string(),
                folders: false,
            })
            .map_err(|error| error.to_string()),
        Probe::AiPrograms => {
            ctrlgit_core::ai::look_for_programs();
            Err(String::new())
        }
        Probe::DiffTool { root, command } => {
            use ctrlgit_core::difftool::{DiffTool, resolve_diff_tool};
            resolve_diff_tool(root, command).map(|tool| {
                let folders = tool.compares_folders();
                match &tool {
                    DiffTool::Command { command, name } => Found {
                        name: name.clone(),
                        path: merge_tool_program(command)
                            .map(|path| path.display().to_string())
                            .unwrap_or_default(),
                        folders,
                    },
                    DiffTool::Git { tool, key } => Found {
                        name: tool.clone(),
                        path: format!("git difftool, {key} = {tool}"),
                        folders,
                    },
                }
            })
        }
    }
}
