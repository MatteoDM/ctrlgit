use crossbeam_channel::Sender;
use std::path::PathBuf;

enum FolderPickerResult {
    Selected(PathBuf),
    Cancelled,
    Unavailable,
}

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
pub fn spawn_safe_folder_dialog(tx: Sender<PathBuf>, starting_dir: Option<PathBuf>) {
    spawn_safe_folder_dialog_with_title(tx, starting_dir, "Open Git Repository");
}

/// Safely spawns a folder picker with custom title.
pub fn spawn_safe_folder_dialog_with_title(
    tx: Sender<PathBuf>,
    starting_dir: Option<PathBuf>,
    title: &str,
) {
    let title_string = title.to_string();
    std::thread::Builder::new()
        .name("safe-folder-picker".into())
        .spawn(move || {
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
        .ok();
}

/// Safely spawns a file picker.
pub fn spawn_safe_file_dialog(tx: Sender<PathBuf>, starting_dir: Option<PathBuf>, title: &str) {
    let title_string = title.to_string();
    std::thread::Builder::new()
        .name("safe-file-picker".into())
        .spawn(move || {
            let mut picked = None;

            #[cfg(target_os = "linux")]
            {
                if which::which("zenity").is_ok() {
                    let mut cmd = std::process::Command::new("zenity");
                    cmd.args(["--file-selection", "--title", &title_string]);
                    if let Some(ref d) = starting_dir {
                        cmd.arg(format!("--filename={}/", d.to_string_lossy()));
                    }
                    if let Ok(output) = cmd.output() {
                        if output.status.success() {
                            let path_str =
                                String::from_utf8_lossy(&output.stdout).trim().to_string();
                            if !path_str.is_empty() {
                                picked = Some(PathBuf::from(path_str));
                            }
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
                    if let Ok(output) = cmd.output() {
                        if output.status.success() {
                            let path_str =
                                String::from_utf8_lossy(&output.stdout).trim().to_string();
                            if !path_str.is_empty() {
                                picked = Some(PathBuf::from(path_str));
                            }
                        }
                    }
                }
            }

            if picked.is_none() {
                let res = std::panic::catch_unwind(|| {
                    let mut dialog = rfd::FileDialog::new();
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
        .ok();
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
            FolderPickerResult::Selected(path) if path == PathBuf::from("/tmp/repository")
        ));
    }
}
