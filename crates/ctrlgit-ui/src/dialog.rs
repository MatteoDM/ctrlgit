use crossbeam_channel::Sender;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether a system file dialog is open. One at a time: a second click on "Open" or "Browse"
/// while the first dialog is still up (perhaps behind the window) does not stack another.
static PICKER_OPEN: AtomicBool = AtomicBool::new(false);

/// Whether a system file dialog opened by CtrlGit is still open.
pub fn picker_open() -> bool {
    PICKER_OPEN.load(Ordering::Relaxed)
}

#[cfg(test)]
thread_local! {
    /// The dialogs asked for on this thread. Tests never open real ones: they would wait for
    /// someone to close them.
    pub static DIALOGS_REQUESTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Clears [`PICKER_OPEN`] when the picker thread ends, whichever way it ends.
struct PickerOpen;

impl PickerOpen {
    fn claim() -> Option<Self> {
        PICKER_OPEN
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
            .then_some(PickerOpen)
    }
}

impl Drop for PickerOpen {
    fn drop(&mut self) {
        PICKER_OPEN.store(false, Ordering::Release);
    }
}

/// Which system picker a dialog opened with its **Browse…**.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picker {
    /// A folder, answered on [`DialogPickers::folder_tx`].
    Folder,
    /// A file to open or to save, answered on [`DialogPickers::file_tx`].
    File,
}

/// The system pickers a dialog opens, and the one it opened on this frame: the app then knows
/// which dialog the answer is for (review 2026-11-26, R13: an answer went to whatever dialog of
/// the same kind was on screen when it came, in whatever repository).
pub struct DialogPickers<'a> {
    pub folder_tx: &'a Sender<PathBuf>,
    pub file_tx: &'a Sender<PathBuf>,
    pub opened: Option<Picker>,
}

impl DialogPickers<'_> {
    /// A folder picker, answered on `folder_tx`.
    pub fn folder(&mut self, starting_dir: Option<PathBuf>, title: &str) {
        if spawn_safe_folder_dialog_with_title(self.folder_tx.clone(), starting_dir, title) {
            self.opened = Some(Picker::Folder);
        }
    }

    /// A file picker, answered on `file_tx`.
    pub fn file(&mut self, starting_dir: Option<PathBuf>, title: &str) {
        if spawn_safe_file_dialog(self.file_tx.clone(), starting_dir, title) {
            self.opened = Some(Picker::File);
        }
    }

    /// A save-file picker, answered on `file_tx`.
    pub fn save_file(&mut self, starting_dir: Option<PathBuf>, default_name: &str, title: &str) {
        if spawn_safe_save_file_dialog(self.file_tx.clone(), starting_dir, default_name, title) {
            self.opened = Some(Picker::File);
        }
    }
}

enum FolderPickerResult {
    Selected(PathBuf),
    Cancelled,
    Unavailable,
}

// Zenity and kdialog answer on Linux; elsewhere only the tests read an answer.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_folder_picker_result(
    success: bool,
    exit_code: Option<i32>,
    stdout: &[u8],
) -> FolderPickerResult {
    if success {
        let path = String::from_utf8_lossy(stdout).trim().to_string();
        if path.is_empty() {
            FolderPickerResult::Cancelled
        } else {
            FolderPickerResult::Selected(PathBuf::from(path))
        }
    } else if exit_code == Some(1) {
        FolderPickerResult::Cancelled
    } else {
        FolderPickerResult::Unavailable
    }
}

/// Safely spawns a folder picker.
/// On Linux, prioritizes out-of-process `zenity` or `kdialog` to eliminate
/// any risk of in-process D-Bus / portal / GTK segfaults or connection drops
/// terminating the main process while scrolling directories.
pub fn spawn_safe_folder_dialog(tx: Sender<PathBuf>, starting_dir: Option<PathBuf>) -> bool {
    spawn_safe_folder_dialog_with_title(tx, starting_dir, "Open Git Repository")
}

/// Safely spawns a folder picker with custom title. `false` when it did not open (another
/// picker is open, or its thread did not start): its answer will not come.
pub fn spawn_safe_folder_dialog_with_title(
    tx: Sender<PathBuf>,
    starting_dir: Option<PathBuf>,
    title: &str,
) -> bool {
    #[cfg(test)]
    {
        let _ = (&tx, &starting_dir, title);
        DIALOGS_REQUESTED.with(|count| count.set(count.get() + 1));
        return true;
    }
    #[allow(unreachable_code)]
    let Some(guard) = PickerOpen::claim() else {
        return false;
    };
    let title_string = title.to_string();
    std::thread::Builder::new()
        .name("safe-folder-picker".into())
        .spawn(move || {
            let _guard = guard;
            let mut result = FolderPickerResult::Unavailable;

            #[cfg(target_os = "linux")]
            {
                // 1. Zenity subprocess: isolated process memory and Wayland/GTK context
                if which::which("zenity").is_ok() {
                    let mut cmd = std::process::Command::new("zenity");
                    cmd.args(["--file-selection", "--directory", "--title", &title_string]);
                    if let Some(ref d) = starting_dir {
                        cmd.arg(format!("--filename={}/", d.to_string_lossy()));
                    }
                    if let Ok(output) = cmd.output() {
                        result = parse_folder_picker_result(
                            output.status.success(),
                            output.status.code(),
                            &output.stdout,
                        );
                        if !matches!(&result, FolderPickerResult::Unavailable) {
                            if let FolderPickerResult::Selected(path) = &result {
                                let _ = tx.send(path.clone());
                            }
                            return;
                        }
                    }
                }

                // 2. Kdialog subprocess: KDE alternative
                if which::which("kdialog").is_ok() {
                    let mut cmd = std::process::Command::new("kdialog");
                    cmd.arg("--getexistingdirectory");
                    if let Some(ref d) = starting_dir {
                        cmd.arg(d.to_string_lossy().to_string());
                    }
                    cmd.args(["--title", &title_string]);
                    if let Ok(output) = cmd.output() {
                        result = parse_folder_picker_result(
                            output.status.success(),
                            output.status.code(),
                            &output.stdout,
                        );
                        if !matches!(&result, FolderPickerResult::Unavailable) {
                            if let FolderPickerResult::Selected(path) = &result {
                                let _ = tx.send(path.clone());
                            }
                            return;
                        }
                    }
                }
            }

            // 3. Fallback to rfd with panic protection
            if matches!(&result, FolderPickerResult::Unavailable) {
                let res = std::panic::catch_unwind(|| {
                    let mut dialog = rfd::FileDialog::new().set_title(&title_string);
                    if let Some(ref d) = starting_dir {
                        dialog = dialog.set_directory(d);
                    }
                    dialog.pick_folder()
                });
                if let Ok(opt) = res {
                    result = opt
                        .map(FolderPickerResult::Selected)
                        .unwrap_or(FolderPickerResult::Cancelled);
                }
            }

            if let FolderPickerResult::Selected(path) = result {
                let _ = tx.send(path);
            }
        })
        .is_ok()
}

/// Safely spawns a file picker. `false` when it did not open.
pub fn spawn_safe_file_dialog(
    tx: Sender<PathBuf>,
    starting_dir: Option<PathBuf>,
    title: &str,
) -> bool {
    #[cfg(test)]
    {
        let _ = (&tx, &starting_dir, title);
        DIALOGS_REQUESTED.with(|count| count.set(count.get() + 1));
        return true;
    }
    #[allow(unreachable_code)]
    let Some(guard) = PickerOpen::claim() else {
        return false;
    };
    let title_string = title.to_string();
    std::thread::Builder::new()
        .name("safe-file-picker".into())
        .spawn(move || {
            let _guard = guard;
            let mut picked = None;

            #[cfg(target_os = "linux")]
            {
                if which::which("zenity").is_ok() {
                    let mut cmd = std::process::Command::new("zenity");
                    cmd.args(["--file-selection", "--title", &title_string]);
                    if let Some(ref d) = starting_dir {
                        cmd.arg(format!("--filename={}/", d.to_string_lossy()));
                    }
                    if let Ok(output) = cmd.output()
                        && output.status.success()
                    {
                        let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
                        if !path_str.is_empty() {
                            picked = Some(PathBuf::from(path_str));
                        }
                    }
                }

                if picked.is_none() && which::which("kdialog").is_ok() {
                    let mut cmd = std::process::Command::new("kdialog");
                    cmd.arg("--getopenfilename");
                    if let Some(ref d) = starting_dir {
                        cmd.arg(d.to_string_lossy().to_string());
                    }
                    cmd.args(["--title", &title_string]);
                    if let Ok(output) = cmd.output()
                        && output.status.success()
                    {
                        let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
                        if !path_str.is_empty() {
                            picked = Some(PathBuf::from(path_str));
                        }
                    }
                }
            }

            if picked.is_none() {
                let res = std::panic::catch_unwind(|| {
                    let mut dialog = rfd::FileDialog::new().set_title(&title_string);
                    if let Some(ref d) = starting_dir {
                        dialog = dialog.set_directory(d);
                    }
                    dialog.pick_file()
                });
                if let Ok(opt) = res {
                    picked = opt;
                }
            }

            if let Some(path) = picked {
                let _ = tx.send(path);
            }
        })
        .is_ok()
}

/// Safely spawns a save-file dialog with a default file name. `false` when it did not open.
pub fn spawn_safe_save_file_dialog(
    tx: Sender<PathBuf>,
    starting_dir: Option<PathBuf>,
    default_name: &str,
    title: &str,
) -> bool {
    #[cfg(test)]
    {
        let _ = (&tx, &starting_dir, default_name, title);
        DIALOGS_REQUESTED.with(|count| count.set(count.get() + 1));
        return true;
    }
    #[allow(unreachable_code)]
    let Some(guard) = PickerOpen::claim() else {
        return false;
    };
    let title_string = title.to_string();
    let default_file_name = default_name.to_string();
    std::thread::Builder::new()
        .name("safe-save-file-picker".into())
        .spawn(move || {
            let _guard = guard;
            let mut picked = None;

            #[cfg(target_os = "linux")]
            {
                if which::which("zenity").is_ok() {
                    let mut cmd = std::process::Command::new("zenity");
                    cmd.args([
                        "--file-selection",
                        "--save",
                        "--confirm-overwrite",
                        "--title",
                        &title_string,
                    ]);
                    let initial = match &starting_dir {
                        Some(d) => d.join(&default_file_name).to_string_lossy().into_owned(),
                        None => default_file_name.clone(),
                    };
                    cmd.arg(format!("--filename={initial}"));
                    if let Ok(output) = cmd.output() {
                        if output.status.success() {
                            let path_str =
                                String::from_utf8_lossy(&output.stdout).trim().to_string();
                            if !path_str.is_empty() {
                                picked = Some(PathBuf::from(path_str));
                            }
                        } else if output.status.code() == Some(1) {
                            return;
                        }
                    }
                }

                if picked.is_none() && which::which("kdialog").is_ok() {
                    let mut cmd = std::process::Command::new("kdialog");
                    cmd.arg("--getsavefilename");
                    let initial = match &starting_dir {
                        Some(d) => d.join(&default_file_name).to_string_lossy().into_owned(),
                        None => default_file_name.clone(),
                    };
                    cmd.arg(initial);
                    cmd.args(["--title", &title_string]);
                    if let Ok(output) = cmd.output() {
                        if output.status.success() {
                            let path_str =
                                String::from_utf8_lossy(&output.stdout).trim().to_string();
                            if !path_str.is_empty() {
                                picked = Some(PathBuf::from(path_str));
                            }
                        } else if output.status.code() == Some(1) {
                            return;
                        }
                    }
                }
            }

            if picked.is_none() {
                let res = std::panic::catch_unwind(|| {
                    let mut dialog = rfd::FileDialog::new()
                        .set_title(&title_string)
                        .set_file_name(&default_file_name);
                    if let Some(ref d) = starting_dir {
                        dialog = dialog.set_directory(d);
                    }
                    dialog.save_file()
                });
                if let Ok(opt) = res {
                    picked = opt;
                }
            }

            if let Some(path) = picked {
                let _ = tx.send(path);
            }
        })
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_picker_cancellation_does_not_fall_back_to_another_dialog() {
        assert!(matches!(
            parse_folder_picker_result(false, Some(1), b""),
            FolderPickerResult::Cancelled
        ));
        assert!(matches!(
            parse_folder_picker_result(true, Some(0), b""),
            FolderPickerResult::Cancelled
        ));
    }

    #[test]
    fn folder_picker_uses_fallback_only_when_external_picker_is_unavailable() {
        assert!(matches!(
            parse_folder_picker_result(false, Some(127), b""),
            FolderPickerResult::Unavailable
        ));
        assert!(matches!(
            parse_folder_picker_result(true, Some(0), b"/tmp/repository\n"),
            FolderPickerResult::Selected(path) if path == *"/tmp/repository"
        ));
    }
}
