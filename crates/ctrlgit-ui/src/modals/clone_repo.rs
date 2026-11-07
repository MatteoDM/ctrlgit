use crate::buttons::*;
use crate::icons::*;
use crate::theme::*;
use ctrlgit_core::{clone_progress_percent, extract_repo_name_from_url};
use egui::{Key, Sense, vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct CloneRepoModal {
    pub is_open: bool,
    pub url_input: String,
    pub parent_dir_input: String,
    pub folder_name_input: String,
    pub recurse_submodules: bool,
    pub is_cloning: bool,
    pub error_msg: Option<String>,
    pub request_system_picker: bool,
    /// The last line git printed for the clone in progress ("Receiving objects:  45% …").
    pub progress: Arc<Mutex<String>>,
    /// Set to stop the clone in progress; the clone thread watches it.
    pub cancel: Arc<AtomicBool>,
    /// Put the cursor in the URL field the next time the modal is drawn.
    focus_url: bool,
    last_derived_url: String,
    /// What [`Self::destination_problem`] said, and for which folder and name: the disk is
    /// looked at when they change, not on every frame (a network folder that doesn't answer
    /// would freeze the window while typing).
    destination_checked: Option<((String, String), Option<String>)>,
}

impl Default for CloneRepoModal {
    fn default() -> Self {
        Self::new(None, true)
    }
}

impl CloneRepoModal {
    pub fn new(default_dir: Option<PathBuf>, recurse_submodules: bool) -> Self {
        let dir = default_dir
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));
        Self {
            is_open: false,
            url_input: String::new(),
            parent_dir_input: dir.to_string_lossy().to_string(),
            folder_name_input: String::new(),
            recurse_submodules,
            is_cloning: false,
            error_msg: None,
            request_system_picker: false,
            progress: Arc::new(Mutex::new(String::new())),
            cancel: Arc::new(AtomicBool::new(false)),
            focus_url: false,
            last_derived_url: String::new(),
            destination_checked: None,
        }
    }
}

/// `~` and `~/…` as the home folder, as a shell would read them.
fn expand_home(path: &str) -> PathBuf {
    let trimmed = path.trim();
    let home = || {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .filter(|home| !home.is_empty())
            .map(PathBuf::from)
    };
    if trimmed == "~" {
        if let Some(home) = home() {
            return home;
        }
    } else if let Some(rest) = trimmed.strip_prefix("~/")
        && let Some(home) = home()
    {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

impl CloneRepoModal {
    /// Shows the modal. While a clone runs it only shows again, with its progress: the
    /// clone is not forgotten, and a second one cannot start on top of it.
    pub fn open(&mut self, default_dir: Option<PathBuf>) {
        self.is_open = true;
        self.destination_checked = None;
        if self.is_cloning {
            return;
        }
        if let Some(d) = default_dir.filter(|p| p.is_dir()) {
            self.parent_dir_input = d.to_string_lossy().to_string();
        }
        self.error_msg = None;
        self.request_system_picker = false;
        self.focus_url = true;
    }

    /// Hides the modal; a clone in progress cannot be closed, only cancelled.
    pub fn close(&mut self) {
        if self.is_cloning {
            return;
        }
        self.is_open = false;
        self.request_system_picker = false;
        self.error_msg = None;
    }

    pub fn set_destination_dir(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.parent_dir_input = dir.to_string_lossy().to_string();
        }
    }

    pub fn target_directory(&self) -> PathBuf {
        expand_home(&self.parent_dir_input).join(self.folder_name_input.trim())
    }

    /// Marks the clone as started; returns the cancel flag and the progress line for its thread.
    pub fn begin_clone(&mut self) -> (Arc<AtomicBool>, Arc<Mutex<String>>) {
        self.is_cloning = true;
        self.error_msg = None;
        self.cancel = Arc::new(AtomicBool::new(false));
        self.progress = Arc::new(Mutex::new(String::new()));
        (self.cancel.clone(), self.progress.clone())
    }

    /// The clone is done: the next one starts from an empty form, in the same parent folder.
    pub fn finish_success(&mut self) {
        self.is_cloning = false;
        self.is_open = false;
        self.url_input.clear();
        self.folder_name_input.clear();
        self.last_derived_url.clear();
        self.error_msg = None;
    }

    /// The clone failed or was cancelled: the form stays as it was, to try again.
    pub fn finish_error(&mut self, error: Option<String>) {
        // The clone may have left the folder otherwise than it found it.
        self.destination_checked = None;
        self.is_cloning = false;
        self.error_msg = error;
        self.focus_url = self.is_open;
    }

    pub fn cancel_requested(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// [`Self::destination_problem`], found again only when the folder or the name changed,
    /// and not while cloning (git fills the folder meanwhile).
    fn checked_destination_problem(&mut self) -> Option<String> {
        let key = (
            self.parent_dir_input.clone(),
            self.folder_name_input.clone(),
        );
        match &self.destination_checked {
            Some((checked, problem)) if *checked == key || self.is_cloning => problem.clone(),
            _ => {
                let problem = self.destination_problem();
                self.destination_checked = Some((key, problem.clone()));
                problem
            }
        }
    }

    /// Why the clone cannot go into the destination, if it cannot.
    pub fn destination_problem(&self) -> Option<String> {
        let parent = expand_home(&self.parent_dir_input);
        if self.parent_dir_input.trim().is_empty() || !parent.is_dir() {
            return Some(format!("The folder {} does not exist", parent.display()));
        }
        // No name yet: the target is the parent itself, which is not where the clone will go.
        if self.folder_name_input.trim().is_empty() {
            return None;
        }
        let target = self.target_directory();
        if target.is_file() {
            return Some(format!("{} is a file", target.display()));
        }
        if target.is_dir()
            && std::fs::read_dir(&target).is_ok_and(|mut entries| entries.next().is_some())
        {
            return Some(format!(
                "{} already exists and is not empty: choose another folder name",
                target.display()
            ));
        }
        None
    }

    /// Renders the Clone Repository modal window.
    /// Returns Some((url, target_path, recurse_submodules)) when confirmed to start cloning.
    pub fn render(&mut self, ctx: &egui::Context) -> Option<(String, PathBuf, bool)> {
        if !self.is_open {
            return None;
        }

        let mut confirmed_action: Option<(String, PathBuf, bool)> = None;

        // Escape closes modal (if not actively cloning)
        if ctx.input(|i| i.key_pressed(Key::Escape)) && !self.is_cloning {
            self.close();
            return None;
        }

        let enter_pressed = ctx.input(|i| i.key_pressed(Key::Enter));

        // A fixed width: the window used to take the width of its widest line, so a long URL,
        // folder or error message (typed, or printed by git while cloning) kept widening it,
        // past the edge of the screen. Long lines wrap instead.
        let screen_rect = ctx.viewport_rect();
        let modal_w = (screen_rect.width() * 0.58)
            .clamp(460.0, 640.0)
            .min(screen_rect.width() - 32.0)
            .max(280.0);

        let mut is_open = self.is_open;
        let mut should_close = false;
        let cloning = self.is_cloning;

        let mut window = egui::Window::new("⬇ Clone Repository")
            .collapsible(false)
            .resizable(false)
            .default_width(modal_w)
            .min_width(modal_w)
            .max_width(modal_w)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0));
        // While cloning only "Cancel clone" ends it: the title bar has no ✕ to hide it by.
        if !cloning {
            window = window.open(&mut is_open);
        }

        window.show(ctx, |ui| {
            ui.set_width(modal_w - 2.0 * ui.spacing().window_margin.leftf());
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                paint_codicon(ui.painter(), icon_rect, Codicon::Cloud, info());
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Clone Remote Repository")
                            .font(font_heading())
                            .strong()
                            .color(text_bright()),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "Download a Git repository from GitHub, GitLab or any remote URL",
                            )
                            .font(font_small())
                            .color(text_muted()),
                        )
                        .wrap(),
                    );
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            let mut target_path = self.target_directory();
            let mut problem = None;
            ui.add_enabled_ui(!cloning, |ui| {
                // 1. Repository URL
                ui.label(
                    egui::RichText::new("Repository URL (HTTPS or SSH):")
                        .font(font_body())
                        .strong()
                        .color(text_primary()),
                );
                let url_edit = ui.add(
                    egui::TextEdit::singleline(&mut self.url_input)
                        .hint_text("https://github.com/owner/repository.git")
                        .desired_width(f32::INFINITY),
                );
                if self.focus_url {
                    url_edit.request_focus();
                    self.focus_url = false;
                }

                // The folder name follows the URL until it is edited by hand.
                if url_edit.changed() {
                    let derived = extract_repo_name_from_url(&self.url_input);
                    if self.folder_name_input.is_empty()
                        || self.folder_name_input == self.last_derived_url
                    {
                        self.folder_name_input = derived.clone();
                    }
                    self.last_derived_url = derived;
                }

                ui.add_space(8.0);

                // 2. Parent folder: typed, or picked with the system's folder dialog.
                ui.label(
                    egui::RichText::new("Clone into folder:")
                        .font(font_body())
                        .strong()
                        .color(text_primary()),
                );
                ui.horizontal(|ui| {
                    let browse_w = 96.0;
                    ui.add(
                        egui::TextEdit::singleline(&mut self.parent_dir_input)
                            .hint_text("~/Work")
                            .desired_width(
                                (ui.available_width() - browse_w - ui.spacing().item_spacing.x)
                                    .max(80.0),
                            ),
                    );
                    if ui
                        .add_sized(
                            vec2(browse_w, ui.spacing().interact_size.y),
                            egui::Button::new("Browse…"),
                        )
                        .on_hover_text("Choose the folder with the system file dialog")
                        .clicked()
                    {
                        self.request_system_picker = true;
                    }
                });

                ui.add_space(8.0);

                // 3. Name of the new folder
                ui.label(
                    egui::RichText::new("Repository folder name:")
                        .font(font_body())
                        .strong()
                        .color(text_primary()),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.folder_name_input)
                        .hint_text("repo-name")
                        .desired_width(f32::INFINITY),
                );

                ui.add_space(6.0);

                target_path = self.target_directory();
                problem = self.checked_destination_problem();
                ui.horizontal_top(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    let (icon, color, text) = match &problem {
                        Some(problem) => (Codicon::Warning, warning(), problem.clone()),
                        None if self.folder_name_input.trim().is_empty() => (
                            Codicon::Folder,
                            text_muted(),
                            "Enter the name of the folder to clone into".to_string(),
                        ),
                        None => (
                            Codicon::Folder,
                            success(),
                            format!("Will be cloned to {}", target_path.display()),
                        ),
                    };
                    paint_codicon(ui.painter(), icon_rect, icon, color);
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).font(font_small()).color(color))
                            .wrap(),
                    );
                });

                ui.add_space(8.0);
                ui.checkbox(
                    &mut self.recurse_submodules,
                    "Clone submodules too (--recurse-submodules)",
                )
                .on_hover_text("Clone and check out the submodules the repository has, and theirs");
            });

            // 4. Progress, or why the last attempt failed
            if cloning {
                ui.add_space(10.0);
                let line = self
                    .progress
                    .lock()
                    .map(|line| line.clone())
                    .unwrap_or_default();
                if self.cancel_requested() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("Cancelling…")
                                .font(font_body())
                                .color(warning())
                                .strong(),
                        );
                    });
                } else if let Some(percent) = clone_progress_percent(&line) {
                    let phase = line.split(':').next().unwrap_or("Cloning").trim();
                    ui.add(
                        egui::ProgressBar::new(f32::from(percent) / 100.0)
                            .text(format!("{phase}  {percent}%"))
                            .desired_width(ui.available_width()),
                    );
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("Connecting to the remote…")
                                .font(font_body())
                                .color(info())
                                .strong(),
                        );
                    });
                }
                if !line.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&line)
                                .font(font_small())
                                .color(text_muted()),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&line);
                }
                // The progress comes from another thread: draw it again as it changes.
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            } else if let Some(ref err) = self.error_msg {
                ui.add_space(8.0);
                ui.group(|ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::Error, danger());
                        ui.label(
                            egui::RichText::new("Clone failed:")
                                .font(font_small())
                                .strong()
                                .color(danger()),
                        );
                    });
                    ui.add_space(2.0);
                    egui::ScrollArea::vertical()
                        .max_height(90.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(err).font(font_small()).color(danger()),
                                )
                                .wrap(),
                            );
                        });
                });
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);

            // 5. Action buttons
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if cloning {
                    let cancelling = self.cancel_requested();
                    let cancel_btn =
                        ui.add_enabled(!cancelling, solid_button("Cancel clone", Tone::Danger));
                    if cancel_btn
                        .on_hover_text("Stop the clone and remove what it downloaded")
                        .clicked()
                    {
                        self.cancel.store(true, Ordering::Relaxed);
                    }
                    return;
                }
                let can_clone = !self.url_input.trim().is_empty()
                    && !self.folder_name_input.trim().is_empty()
                    && problem.is_none();

                let clone_btn = ui.add_enabled(can_clone, solid_button("⬇ Clone", Tone::Accent));
                if clone_btn.clicked() || (enter_pressed && can_clone) {
                    confirmed_action = Some((
                        self.url_input.trim().to_string(),
                        target_path.clone(),
                        self.recurse_submodules,
                    ));
                }

                if ui.button("Cancel").clicked() {
                    should_close = true;
                }
            });
        });

        if !is_open || should_close {
            self.close();
        }

        confirmed_action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Pos2, RawInput, Rect, vec2};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let id = NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("ctrlgit-clone-repo-{}-{id}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create test directory");
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).expect("remove test directory");
        }
    }

    fn render(
        modal: &mut CloneRepoModal,
        events: Vec<Event>,
    ) -> (Option<(String, PathBuf, bool)>, egui::FullOutput) {
        let ctx = egui::Context::default();
        let mut action = None;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
                events,
                ..Default::default()
            },
            |ui| action = modal.render(ui.ctx()),
        );
        output.textures_delta.clear();
        (action, output)
    }

    fn enter_event() -> Event {
        Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn destination_and_modal_state_use_existing_directories_only() {
        let root = TestDirectory::new();
        let child = root.0.join("child");
        std::fs::create_dir(&child).expect("create child directory");
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), false);

        modal.folder_name_input = "  project  ".into();
        assert_eq!(modal.target_directory(), root.0.join("project"));
        modal.set_destination_dir(root.0.join("missing"));
        assert_eq!(modal.parent_dir_input, root.0.to_string_lossy());

        modal.error_msg = Some("old error".into());
        modal.request_system_picker = true;
        modal.open(Some(child.clone()));
        assert!(modal.is_open);
        assert_eq!(modal.parent_dir_input, child.to_string_lossy());
        assert!(modal.error_msg.is_none());
        assert!(!modal.is_cloning);
        assert!(!modal.request_system_picker);

        modal.close();
        assert!(!modal.is_open);
        assert!(modal.error_msg.is_none());
    }

    #[test]
    fn rendering_confirms_valid_clone_and_closes_on_escape() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.is_open = true;
        modal.url_input = " https://example.test/owner/project.git ".into();
        modal.folder_name_input = "project".into();

        let (action, output) = render(&mut modal, vec![enter_event()]);
        assert!(!output.shapes.is_empty());
        assert_eq!(
            action,
            Some((
                "https://example.test/owner/project.git".into(),
                root.0.join("project"),
                true
            ))
        );

        modal.is_open = true;
        render(
            &mut modal,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        assert!(!modal.is_open);
    }

    #[test]
    fn a_clone_in_progress_survives_reopening_and_closing() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.open(None);
        modal.url_input = "https://example.test/owner/project.git".into();
        let (cancel, progress) = modal.begin_clone();
        *progress.lock().unwrap() = "Receiving objects:  45% (45/100)".into();

        modal.close();
        assert!(modal.is_open, "a running clone cannot be closed");
        modal.open(Some(root.0.clone()));
        assert!(
            modal.is_cloning,
            "opening again shows the clone, it does not forget it"
        );
        assert_eq!(modal.url_input, "https://example.test/owner/project.git");
        render(&mut modal, Vec::new());

        assert!(!cancel.load(Ordering::Relaxed));
        modal.cancel.store(true, Ordering::Relaxed);
        assert!(cancel.load(Ordering::Relaxed), "the thread sees the cancel");
        modal.finish_error(None);
        assert!(!modal.is_cloning);
        assert!(modal.is_open);
        assert_eq!(modal.url_input, "https://example.test/owner/project.git");

        modal.begin_clone();
        modal.finish_success();
        assert!(!modal.is_open);
        assert!(modal.url_input.is_empty() && modal.folder_name_input.is_empty());
    }

    #[test]
    fn a_non_empty_destination_is_refused_before_cloning() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), false);
        modal.is_open = true;
        modal.url_input = "https://example.test/owner/project.git".into();
        modal.folder_name_input = "project".into();
        std::fs::create_dir(root.0.join("project")).expect("create destination");
        assert!(
            modal.destination_problem().is_none(),
            "an empty folder is fine"
        );
        std::fs::write(root.0.join("project/file"), "x").expect("fill destination");
        assert!(modal.destination_problem().is_some());
        let (action, _) = render(&mut modal, vec![enter_event()]);
        assert!(action.is_none());
    }

    #[test]
    fn the_window_keeps_its_width_whatever_is_typed_or_printed() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.is_open = true;
        let ctx = egui::Context::default();
        let mut widths = Vec::new();
        for frame in 0..40 {
            match frame {
                10 => modal.folder_name_input = "a-very-long-folder-name-".repeat(10),
                20 => modal.error_msg = Some("fatal: ".to_string() + &"unreachable ".repeat(60)),
                30 => {
                    modal.error_msg = None;
                    let (_, progress) = modal.begin_clone();
                    *progress.lock().unwrap() =
                        "Receiving objects: 12% ".to_string() + &"x".repeat(400);
                }
                _ => {}
            }
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
                    ..Default::default()
                },
                |ui| {
                    modal.render(ui.ctx());
                },
            );
            output.textures_delta.clear();
            #[allow(deprecated)]
            let width = ctx.memory(|m| {
                m.areas()
                    .visible_layer_ids()
                    .into_iter()
                    .filter(|layer| layer.order == egui::Order::Middle)
                    .filter_map(|layer| m.area_rect(layer.id))
                    .map(|rect| rect.width())
                    .fold(0.0_f32, f32::max)
            });
            widths.push(width);
        }
        let first = widths[2];
        assert!(first > 0.0 && first <= 1200.0, "{widths:?}");
        assert!(
            widths[2..].iter().all(|w| (w - first).abs() < 1.0),
            "the window changed width: {widths:?}"
        );
    }

    #[test]
    fn rendering_exercises_destination_validation_error_and_clone_in_progress() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.is_open = true;
        modal.folder_name_input = "existing".into();
        std::fs::create_dir(root.0.join("existing")).expect("create existing destination");
        modal.error_msg = Some("remote rejected the request".into());
        let (action, output) = render(&mut modal, Vec::new());
        assert!(action.is_none());
        assert!(!output.shapes.is_empty());

        modal.is_cloning = true;
        modal.error_msg = None;
        let (_, output) = render(&mut modal, Vec::new());
        assert!(!output.shapes.is_empty());
        assert!(modal.is_open);
    }

    #[test]
    fn the_destination_is_looked_at_when_it_changes_not_every_frame() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.is_open = true;
        modal.folder_name_input = "repo".into();
        render(&mut modal, Vec::new());
        assert_eq!(
            modal.destination_checked.as_ref().and_then(|c| c.1.clone()),
            None
        );

        // The disk changes, the fields don't: the frames don't look again.
        std::fs::create_dir(root.0.join("repo")).unwrap();
        std::fs::write(root.0.join("repo").join("f"), "x").unwrap();
        for _ in 0..5 {
            render(&mut modal, Vec::new());
        }
        assert_eq!(
            modal.destination_checked.as_ref().and_then(|c| c.1.clone()),
            None
        );

        // Editing the name looks again.
        modal.folder_name_input = "repo ".into();
        render(&mut modal, Vec::new());
        modal.folder_name_input = "repo".into();
        render(&mut modal, Vec::new());
        let problem = modal.destination_checked.as_ref().and_then(|c| c.1.clone());
        assert!(problem.is_some_and(|p| p.contains("not empty")));
    }
}
